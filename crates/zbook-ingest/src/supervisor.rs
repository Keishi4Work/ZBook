//! Phía tiến trình chính: luồng `ingest` chạy, giám sát và khởi động lại worker (07 mục 5.1).

use crate::board::{Board, DocJob, Job};
use crate::process::WorkerCommand;
use crate::protocol::{
    FromWorker, OpenProblem, PageFault, Stage, ToWorker, read_frame, write_frame,
};
use crate::schedule::{OcrGate, View};
use crate::sink::{Activity, IngestSink, PageState, SinkResult, Status};
use std::collections::HashSet;
use std::io::BufReader;
use std::process::{Child, ChildStdin};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use zbook_core::text::quality::guess_lang;
use zbook_core::tuning::{OCR_DPI, WORKER_SILENCE_MS};
use zbook_core::{DocId, PageIx};
use zbook_platform::proc;

/// Nhịp kiểm tra khi đang có việc; cũng là khoảng tối thiểu giữa hai lần báo tiến độ (4 lần mỗi giây).
const TICK: Duration = Duration::from_millis(250);
/// Lý do ghi cho trang mà worker chết hoặc treo khi đang làm.
pub const DIED: &str = "tiến trình nhận dạng dừng đột ngột";
pub const SILENT: &str = "quá lâu không phản hồi";
const MAX_WORKERS: usize = 2;
/// Số lần worker chết liên tiếp mà không quy được cho trang hay file nào thì thôi, chờ người dùng.
const MAX_BLIND_DEATHS: u32 = 5;

#[derive(Clone, Debug)]
pub struct IngestConfig {
    pub worker: WorkerCommand,
    /// Worker im lặng quá chừng này khi đang làm việc thì bị coi là treo.
    pub silence: Duration,
    /// Chờ thêm sau khi AI xong rồi mới OCR tiếp.
    pub resume_after_ai: Duration,
    /// Hết việc chừng này thì tắt worker, để trả bộ nhớ và nhả file.
    pub idle_exit: Duration,
}

impl IngestConfig {
    pub fn new(worker: WorkerCommand) -> Self {
        Self {
            worker,
            silence: Duration::from_millis(WORKER_SILENCE_MS),
            resume_after_ai: Duration::from_secs(2),
            idle_exit: Duration::from_secs(20),
        }
    }
}

enum Event {
    Add(Vec<DocJob>),
    Remove(DocId),
    Views(Vec<View>),
    Order(Vec<DocId>),
    AiBusy(bool),
    Pause,
    Resume,
    Unblock,
    Parallel(usize),
    Retry(DocId, Option<PageIx>),
    Worker(u64, FromWorker),
    WorkerGone(u64),
    Stop,
}

/// Dịch vụ nhập file. Mọi hàm trả về ngay; kết quả tới qua [`IngestSink`]. Bỏ đối tượng này là dừng worker.
pub struct Ingest {
    tx: flume::Sender<Event>,
    join: Option<JoinHandle<()>>,
}

impl Ingest {
    pub fn start(config: IngestConfig, sink: Box<dyn IngestSink>) -> std::io::Result<Self> {
        let (tx, rx) = flume::unbounded();
        let supervisor = Supervisor {
            gate: OcrGate::new(config.resume_after_ai),
            config,
            sink,
            tx: tx.clone(),
            board: Board::default(),
            slots: std::iter::repeat_with(Slot::default)
                .take(MAX_WORKERS)
                .collect(),
            parallel: 1,
            next_id: 0,
            fault: None,
            ocr_fault: None,
            reported: None,
            reported_at: None,
            dirty: true,
        };
        let join = std::thread::Builder::new()
            .name("ingest".into())
            .spawn(move || supervisor.run(&rx))?;
        Ok(Self {
            tx,
            join: Some(join),
        })
    }

    fn send(&self, e: Event) {
        let _ = self.tx.send(e);
    }

    /// Thêm file, hoặc đổi đường dẫn và mật khẩu của file đang có.
    pub fn add(&self, docs: Vec<DocJob>) {
        self.send(Event::Add(docs));
    }

    /// Gỡ file: bỏ cả trang đang làm dở. Kết quả đang trên đường về bị bỏ qua.
    pub fn remove(&self, doc: DocId) {
        self.send(Event::Remove(doc));
    }

    /// Trang đang xem ở mỗi pane, pane focus đứng trước.
    pub fn set_views(&self, views: Vec<View>) {
        self.send(Event::Views(views));
    }

    /// Thứ tự file trong project.
    pub fn set_order(&self, docs: Vec<DocId>) {
        self.send(Event::Order(docs));
    }

    pub fn set_ai_busy(&self, busy: bool) {
        self.send(Event::AiBusy(busy));
    }

    /// Người dùng tạm dừng OCR. Trang đang làm được làm nốt; trích chữ vẫn chạy.
    pub fn pause(&self) {
        self.send(Event::Pause);
    }

    /// Chạy tiếp sau khi tạm dừng.
    pub fn resume(&self) {
        self.send(Event::Resume);
    }

    /// Thử lại sau khi bị chặn ([`Activity::Blocked`], [`Activity::OcrBlocked`]). Đang tạm dừng thì vẫn tạm dừng.
    pub fn unblock(&self) {
        self.send(Event::Unblock);
    }

    /// Số trang OCR cùng lúc, 1 hoặc 2 (2 khi máy rảnh và cắm điện).
    pub fn set_parallel(&self, pages: usize) {
        self.send(Event::Parallel(pages));
    }

    /// "Thử lại" một trang lỗi, hoặc mọi trang lỗi và cả việc mở file khi `page` là `None`.
    pub fn retry(&self, doc: DocId, page: Option<PageIx>) {
        self.send(Event::Retry(doc, page));
    }
}

impl Drop for Ingest {
    fn drop(&mut self) {
        self.send(Event::Stop);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

struct Running {
    job: Job,
    /// Bước cuối worker báo. `None`: worker chưa kịp bắt đầu.
    at: Option<(Option<PageIx>, Stage)>,
    /// Đã biết cỡ trang (chỉ với [`Job::Open`]).
    opened: bool,
    /// File đã bị gỡ hoặc đổi đường dẫn, mật khẩu trong lúc làm: bỏ mọi kết quả còn lại.
    forgotten: bool,
}

struct Process {
    id: u64,
    child: Child,
    stdin: ChildStdin,
    /// File worker này đã được giao đường dẫn.
    open: HashSet<DocId>,
}

impl Process {
    /// Đóng stdin để worker tự dọn Tesseract, rồi mới giết nếu nó không thoát.
    fn stop(self, grace: Duration) {
        let Self {
            mut child, stdin, ..
        } = self;
        drop(stdin);
        let deadline = Instant::now() + grace;
        while Instant::now() < deadline {
            if !matches!(child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[derive(Default)]
struct Slot {
    process: Option<Process>,
    running: Option<Running>,
    /// Số nhịp chưa nghe gì, hoặc số nhịp đã rảnh. Đếm nhịp chứ không đo giờ: máy ngủ dậy không bị tính là treo.
    ticks: u32,
    blind_deaths: u32,
    not_before: Option<Instant>,
}

struct Supervisor {
    config: IngestConfig,
    sink: Box<dyn IngestSink>,
    tx: flume::Sender<Event>,
    board: Board,
    slots: Vec<Slot>,
    parallel: usize,
    next_id: u64,
    gate: OcrGate,
    /// Dừng hẳn: hết đĩa, thiếu PDFium, worker không chạy.
    fault: Option<String>,
    /// Chỉ dừng OCR: thiếu Tesseract.
    ocr_fault: Option<String>,
    /// `None` thì lần tới báo cả khi các con số không đổi: trạng thái của một file vừa đổi trong kho.
    reported: Option<Status>,
    reported_at: Option<Instant>,
    /// Có gì đó đã xảy ra từ lần xem lại tiến độ gần nhất.
    dirty: bool,
}

impl Supervisor {
    fn run(mut self, rx: &flume::Receiver<Event>) {
        let mut last_tick = Instant::now();
        loop {
            // Không có gì chờ theo giờ thì ngủ hẳn, để app rảnh không đánh thức CPU.
            let event = if self.waiting_on_time() {
                rx.recv_timeout(TICK)
                    .map_err(|e| e == flume::RecvTimeoutError::Disconnected)
            } else {
                rx.recv().map_err(|_| true)
            };
            match event {
                Ok(Event::Stop) | Err(true) => break,
                Ok(e) => {
                    self.handle(e);
                    self.dirty = true;
                }
                Err(false) => {}
            }
            if last_tick.elapsed() >= TICK {
                last_tick = Instant::now();
                self.tick();
            }
            // Cổng OCR tự mở lại theo giờ sau khi AI xong, nên cũng phải xem lại tiến độ lúc đó.
            self.dirty |= self.gate.yielding(Instant::now());
            self.dispatch();
            self.report();
        }
        for process in self.slots.iter_mut().filter_map(|s| s.process.take()) {
            process.stop(Duration::from_millis(500));
        }
    }

    fn waiting_on_time(&self) -> bool {
        self.slots
            .iter()
            .any(|s| s.process.is_some() || s.not_before.is_some())
            || self.gate.yielding(Instant::now())
            || self.dirty
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Add(docs) => {
                for job in docs {
                    // Mở thêm tab của file khóa: trang đang nhận dạng dở được làm nốt
                    if !self.board.has(&job) {
                        self.forget(job.doc);
                    }
                    self.board.add(job);
                }
            }
            Event::Remove(doc) => {
                self.forget(doc);
                self.board.remove(doc);
            }
            Event::Views(views) => self.board.set_views(views),
            Event::Order(order) => self.board.set_order(&order),
            Event::AiBusy(busy) => self.gate.set_ai_busy(busy, Instant::now()),
            Event::Pause => {
                self.gate.set_paused(true);
                self.reported_at = None;
            }
            Event::Resume => {
                self.gate.set_paused(false);
                self.reported_at = None;
            }
            Event::Unblock => {
                self.reported_at = None;
                self.fault = None;
                self.ocr_fault = None;
                for s in &mut self.slots {
                    s.blind_deaths = 0;
                    s.not_before = None;
                }
            }
            Event::Parallel(n) => self.parallel = n.clamp(1, MAX_WORKERS),
            Event::Retry(doc, page) => {
                self.reported_at = None;
                if page.is_none() {
                    self.forget(doc);
                }
                if let Some(e) = self.board.get_mut(doc) {
                    e.retry(page);
                    if page.is_none() {
                        e.unblock();
                    }
                }
            }
            Event::Worker(id, msg) => {
                if let Some(slot) = self.slot_of(id) {
                    self.slots[slot].ticks = 0;
                    if let Err(e) = self.receive(slot, msg) {
                        self.fault = Some(e.to_string());
                    }
                }
            }
            Event::WorkerGone(id) => {
                if let Some(slot) = self.slot_of(id) {
                    self.lost(slot, DIED, false);
                }
            }
            Event::Stop => {}
        }
    }

    fn slot_of(&self, id: u64) -> Option<usize> {
        self.slots
            .iter()
            .position(|s| s.process.as_ref().is_some_and(|p| p.id == id))
    }

    /// Rút mọi việc của file khỏi các worker và cho chúng đóng file.
    fn forget(&mut self, doc: DocId) {
        for s in &mut self.slots {
            let Some(p) = &mut s.process else { continue };
            let running = s.running.as_mut().filter(|r| r.job.doc() == doc);
            let busy = running.map(|r| r.forgotten = true).is_some();
            if p.open.remove(&doc) || busy {
                // Ghi hỏng nghĩa là worker đã chết; luồng đọc sẽ báo.
                let _ = write_frame(&mut p.stdin, &ToWorker::Cancel { doc });
            }
        }
    }

    fn receive(&mut self, slot: usize, msg: FromWorker) -> SinkResult {
        let Self {
            slots,
            board,
            sink,
            reported,
            ..
        } = self;
        let Some(running) = slots[slot].running.as_mut() else {
            return Ok(());
        };
        let known = board
            .get_mut(running.job.doc())
            .filter(|_| !running.forgotten);
        match msg {
            FromWorker::Progress {
                doc,
                stage: Stage::Idle,
                ..
            } => {
                let Running {
                    job,
                    opened,
                    forgotten,
                    ..
                } = slots[slot].running.take().expect("vừa kiểm");
                board.end(&job);
                slots[slot].blind_deaths = 0;
                if opened
                    && !forgotten
                    && let Some(p) = &mut slots[slot].process
                {
                    p.open.insert(doc);
                }
            }
            FromWorker::Progress { page, stage, .. } => running.at = Some((page, stage)),
            FromWorker::DocInfo {
                doc,
                pages,
                outline,
            } => {
                running.opened = true;
                let Some(entry) = known else { return Ok(()) };
                if !entry.knows(pages.len()) {
                    sink.opened(doc, &pages)?;
                    *reported = None;
                }
                entry.opened(pages.len());
                if let Some(items) = outline {
                    sink.outline(doc, &items)?;
                    entry.want_outline = false;
                }
            }
            FromWorker::PageText { doc, page, content } => {
                running.at = None;
                let Some(entry) = known else { return Ok(()) };
                let text = content.text.clone();
                sink.page_ready(doc, page, content)?;
                entry.set_state(page, PageState::Ready);
                if let Some(lang) = entry.sample(&text).and_then(|s| guess_lang(&s)) {
                    sink.language(doc, lang)?;
                }
            }
            FromWorker::PageNeedsOcr { doc, page, reason } => {
                running.at = None;
                let Some(entry) = known else { return Ok(()) };
                sink.page_needs_ocr(doc, page, reason)?;
                entry.set_state(page, PageState::NeedOcr);
            }
            FromWorker::PageFailed {
                fault: PageFault::Runtime(reason),
                ..
            } => {
                running.at = None;
                self.ocr_fault = Some(reason);
            }
            FromWorker::PageFailed {
                doc,
                page,
                fault: PageFault::Page(error),
            } => {
                running.at = None;
                let Some(entry) = known else { return Ok(()) };
                sink.page_attempt_failed(doc, page, &error, entry.would_give_up(page))?;
                entry.attempt_failed(page);
            }
            FromWorker::Broken {
                problem: OpenProblem::Runtime(reason),
                ..
            } => self.fault = Some(reason),
            FromWorker::Broken { doc, problem } => {
                running.at = None;
                let Some(entry) = known else { return Ok(()) };
                // Mật khẩu tới trong lúc worker đang thử mở không có nó: mở lại, không báo là khóa
                if problem == OpenProblem::PasswordRequired && entry.password.is_some() {
                    return Ok(());
                }
                sink.problem(doc, &problem)?;
                *reported = None;
                entry.block(problem);
            }
        }
        Ok(())
    }

    /// Worker chết hoặc bị giết vì treo: tính lỗi cho đúng trang đang làm, rồi cho khởi động lại.
    fn lost(&mut self, slot: usize, why: &str, hung: bool) {
        let mut crashed = hung;
        if let Some(mut p) = self.slots[slot].process.take() {
            let _ = p.child.kill();
            crashed |= p.child.wait().is_ok_and(proc::crashed);
        }
        self.slots[slot].ticks = 0;
        let Some(running) = self.slots[slot].running.take() else {
            return;
        };
        self.board.end(&running.job);
        match self.blame(&running, why, crashed) {
            Ok(true) => self.slots[slot].blind_deaths = 0,
            Ok(false) => self.back_off(slot, why),
            Err(e) => self.fault = Some(e.to_string()),
        }
    }

    /// `false`: không biết lỗi do trang hay file nào. `crashed`: worker tự sập hoặc treo, không phải bị hệ điều
    /// hành tắt vì hết bộ nhớ; chỉ khi đó trang mới bị coi là làm sập PDFium.
    fn blame(
        &mut self,
        running: &Running,
        why: &str,
        crashed: bool,
    ) -> Result<bool, crate::SinkError> {
        let doc = running.job.doc();
        let Some((page, stage)) = running.at else {
            return Ok(false);
        };
        let Some(entry) = self.board.get_mut(doc).filter(|_| !running.forgotten) else {
            return Ok(true);
        };
        match (page, stage) {
            (Some(page), stage) => {
                self.sink
                    .page_attempt_failed(doc, page, why, entry.would_give_up(page))?;
                entry.attempt_failed(page);
                if crashed && stage == Stage::Pdfium {
                    self.sink.page_crashed(doc, page)?;
                }
            }
            // Mở được rồi mới chết: chỉ còn việc đọc mục lục, lần sau bỏ qua bước đó.
            (None, _) if running.opened => entry.want_outline = false,
            (None, _) => {
                if entry.died_opening() {
                    let problem = OpenProblem::Broken(why.into());
                    self.sink.problem(doc, &problem)?;
                    self.reported = None;
                    entry.block(problem);
                }
            }
        }
        Ok(true)
    }

    fn back_off(&mut self, slot: usize, why: &str) {
        let s = &mut self.slots[slot];
        s.blind_deaths += 1;
        self.dirty = true;
        s.not_before = Some(Instant::now() + Duration::from_millis(250 << s.blind_deaths.min(6)));
        if s.blind_deaths >= MAX_BLIND_DEATHS {
            s.not_before = None;
            self.fault = Some(why.to_owned());
        }
    }

    fn tick(&mut self) {
        let limit = |d: Duration| {
            u32::try_from(d.as_millis() / TICK.as_millis())
                .unwrap_or(u32::MAX)
                .max(1)
        };
        for slot in 0..self.slots.len() {
            let s = &mut self.slots[slot];
            if s.process.is_none() {
                continue;
            }
            s.ticks += 1;
            if s.running.is_some() {
                if s.ticks >= limit(self.config.silence) {
                    self.lost(slot, SILENT, true);
                    self.dirty = true;
                }
            } else if s.ticks >= limit(self.config.idle_exit)
                && let Some(p) = s.process.take()
            {
                p.stop(Duration::from_millis(500));
            }
        }
    }

    fn dispatch(&mut self) {
        let now = Instant::now();
        for slot in 0..self.parallel {
            if self.fault.is_some() {
                return;
            }
            let s = &mut self.slots[slot];
            if s.running.is_some() || s.not_before.is_some_and(|t| now < t) {
                continue;
            }
            s.not_before = None;
            let can_ocr = self.gate.open(now) && self.ocr_fault.is_none();
            let Some(job) = self.board.next_job(can_ocr) else {
                return;
            };
            if let Err(e) = self.give(slot, job) {
                self.back_off(slot, &format!("không chạy được tiến trình nhận dạng: {e}"));
            }
        }
    }

    fn give(&mut self, slot: usize, job: Job) -> std::io::Result<()> {
        if self.slots[slot].process.is_none() {
            self.slots[slot].process = Some(self.spawn()?);
        }
        let s = &mut self.slots[slot];
        let p = s.process.as_mut().expect("vừa khởi động");
        let doc = job.doc();
        // Worker này chưa biết file ở đâu: mở trước, việc kia tới lượt sau.
        let job = if p.open.contains(&doc) {
            job
        } else {
            Job::Open(doc)
        };
        let entry = self.board.get(doc).expect("việc lấy từ chính bảng này");
        let msg = match &job {
            Job::Open(_) => ToWorker::OpenDoc {
                doc,
                path: entry.path.clone(),
                password: entry.password.clone(),
                outline: entry.want_outline,
            },
            Job::Extract(_, pages) => ToWorker::Extract {
                doc,
                pages: pages.clone(),
            },
            Job::Ocr(_, page) => ToWorker::Ocr {
                doc,
                page: *page,
                dpi: OCR_DPI,
            },
        };
        match write_frame(&mut p.stdin, &msg) {
            // Đường dẫn không viết được thành JSON (không phải Unicode).
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
                let problem = OpenProblem::Unreadable(e.to_string());
                match self.sink.problem(doc, &problem) {
                    Ok(()) => self
                        .board
                        .get_mut(doc)
                        .expect("vừa lấy ở trên")
                        .block(problem),
                    Err(e) => self.fault = Some(e.to_string()),
                }
                self.reported = None;
                self.dirty = true;
                return Ok(());
            }
            // Đường ống hỏng thì luồng đọc cũng thấy và báo `WorkerGone`, nên cứ coi như đã giao.
            _ => {}
        }
        s.ticks = 0;
        self.board.begin(&job);
        self.dirty = true;
        s.running = Some(Running {
            job,
            at: None,
            opened: false,
            forgotten: false,
        });
        Ok(())
    }

    fn spawn(&mut self) -> std::io::Result<Process> {
        let mut child = self.config.worker.spawn()?;
        self.next_id += 1;
        let id = self.next_id;
        let stdin = child.stdin.take().expect("vừa mở ống");
        let mut stdout = BufReader::new(child.stdout.take().expect("vừa mở ống"));
        let tx = self.tx.clone();
        std::thread::Builder::new()
            .name("ingest-read".into())
            .spawn(move || {
                while let Ok(Some(msg)) = read_frame(&mut stdout) {
                    if tx.send(Event::Worker(id, msg)).is_err() {
                        return;
                    }
                }
                let _ = tx.send(Event::WorkerGone(id));
            })?;
        Ok(Process {
            id,
            child,
            stdin,
            open: HashSet::new(),
        })
    }

    fn status(&self) -> Status {
        let ocr: Vec<_> = self
            .slots
            .iter()
            .filter_map(|s| match &s.running.as_ref()?.job {
                Job::Ocr(doc, page) => Some((*doc, *page)),
                _ => None,
            })
            .collect();
        let busy = self.slots.iter().any(|s| s.running.is_some());
        let activity = if let Some(why) = &self.fault {
            Activity::Blocked(why.clone())
        } else if !ocr.is_empty() {
            Activity::Ocr
        } else if busy {
            Activity::Checking
        } else if !self.board.ocr_left() {
            Activity::Idle
        } else if let Some(why) = &self.ocr_fault {
            Activity::OcrBlocked(why.clone())
        } else if self.gate.paused() {
            Activity::Paused
        } else if self.gate.yielding(Instant::now()) {
            Activity::WaitingForAi
        } else {
            Activity::Ocr
        };
        Status {
            activity,
            ocr,
            paused: self.gate.paused(),
            docs: self.board.progress(),
        }
    }

    fn report(&mut self) {
        if !self.dirty || self.reported_at.is_some_and(|t| t.elapsed() < TICK) {
            return;
        }
        self.dirty = false;
        let status = self.status();
        if self.reported.as_ref() != Some(&status) {
            self.sink.status(&status);
            self.reported = Some(status);
            self.reported_at = Some(Instant::now());
        }
    }
}
