//! Phía worker: `zbook --worker` nhận việc qua stdin, trả kết quả qua stdout (07 mục 5.1).
//!
//! Một luồng đọc tin nhắn, một luồng làm việc. Mọi lời gọi PDFium nằm ở luồng làm việc, và luôn được báo trước bằng
//! [`FromWorker::Progress`] để tiến trình chính biết worker chết ở trang nào.

use crate::ocr::{Cancel, OcrError, Tesseract, Word, place_words};
use crate::protocol::{
    FromWorker, OpenProblem, PageFault, Stage, ToWorker, read_frame, write_frame,
};
use crate::sink::{OcrReason, PageContent, TextSource};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::io::{self, BufWriter, Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use zbook_core::text::quality::{TextLayer, classify, ocr_quality};
use zbook_core::tuning::{OCR_RETRY_BELOW, OCR_RETRY_DPI, PAGES_PER_DOC, WORKER_SILENCE_MS};
use zbook_core::{DocId, PageIx};
use zbook_pdf::{Error as PdfError, GrayImage, OutlineItem, PageExtract, PageSize, PdfFile};

/// Hạn cho mỗi lần chạy Tesseract, tính theo CPU nó dùng.
const OCR_LIMIT: Duration = Duration::from_secs(50);
/// Trong lúc chờ Tesseract, cứ chừng này báo còn sống một lần để tiến trình chính khỏi tưởng worker treo.
const HEARTBEAT: Duration = Duration::from_millis(WORKER_SILENCE_MS / 6);
/// Worker chỉ đi qua lại giữa vài file.
const OPEN_DOCS: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct OpenedDoc {
    pub pages: Vec<PageSize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackendError {
    Page(String),
    /// Cả file không dùng được nữa, ví dụ đã bị dời đi.
    Doc(OpenProblem),
}

/// Phần chạm vào PDFium và Tesseract, tách ra để test giả được việc sập, treo và lỗi.
pub trait Backend {
    fn open(
        &mut self,
        doc: DocId,
        path: &Path,
        password: Option<&str>,
    ) -> Result<OpenedDoc, OpenProblem>;
    fn outline(&mut self, doc: DocId) -> Vec<OutlineItem>;
    fn close(&mut self, doc: DocId);
    fn extract(&mut self, doc: DocId, page: PageIx) -> Result<PageExtract, BackendError>;
    fn gray(&mut self, doc: DocId, page: PageIx, dpi: u32) -> Result<GrayImage, BackendError>;
    fn recognize(
        &mut self,
        image: &GrayImage,
        dpi: u32,
        limit: Duration,
        cancel: Cancel<'_>,
    ) -> Result<Vec<Word>, OcrError>;
}

/// Điểm vào của `zbook --worker`. Trả về khi tiến trình chính đóng stdin.
pub fn run_worker() -> ExitCode {
    let orphaned = || {
        // Luồng làm việc tự dừng khi thấy stdin đóng; nếu nó kẹt trong PDFium thì không chờ.
        std::thread::sleep(Duration::from_secs(3));
        std::process::exit(0);
    };
    match serve(io::stdin(), io::stdout(), PdfBackend::default(), orphaned) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("worker dừng: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Vòng lặp worker. `orphaned` chạy trên luồng đọc sau khi `input` đóng.
pub fn serve<B: Backend>(
    mut input: impl Read + Send + 'static,
    output: impl Write,
    backend: B,
    orphaned: impl FnOnce() + Send + 'static,
) -> io::Result<()> {
    let inbox = Arc::new(Inbox::default());
    let reader = inbox.clone();
    std::thread::Builder::new()
        .name("worker-stdin".into())
        .spawn(move || {
            loop {
                match read_frame(&mut input) {
                    Ok(Some(msg)) => reader.put(msg),
                    Ok(None) => break,
                    Err(e) => {
                        eprintln!("worker không đọc được tin nhắn: {e}");
                        break;
                    }
                }
            }
            reader.close();
            orphaned();
        })?;
    let mut worker = Worker {
        inbox,
        out: BufWriter::new(output),
        backend,
    };
    while let Some(job) = worker.inbox.take() {
        worker.run(job)?;
    }
    Ok(())
}

enum Job {
    Do(ToWorker),
    /// Việc đã bị rút trước khi kịp làm: vẫn phải báo xong, vì tiến trình chính đang đếm.
    Skipped(DocId),
    Close(DocId),
}

#[derive(Default)]
struct Inbox {
    state: Mutex<InboxState>,
    wake: Condvar,
}

#[derive(Default)]
struct InboxState {
    jobs: VecDeque<Job>,
    paused: bool,
    closed: bool,
    current: Option<DocId>,
    cancel_current: bool,
}

impl Inbox {
    fn lock(&self) -> MutexGuard<'_, InboxState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn put(&self, msg: ToWorker) {
        let mut s = self.lock();
        match msg {
            ToWorker::Pause => s.paused = true,
            ToWorker::Resume => s.paused = false,
            ToWorker::Cancel { doc } => {
                for job in &mut s.jobs {
                    if matches!(job, Job::Do(m) if doc_of(m) == Some(doc)) {
                        *job = Job::Skipped(doc);
                    }
                }
                s.cancel_current |= s.current == Some(doc);
                s.jobs.push_back(Job::Close(doc));
            }
            work => s.jobs.push_back(Job::Do(work)),
        }
        self.wake.notify_one();
    }

    fn close(&self) {
        self.lock().closed = true;
        self.wake.notify_one();
    }

    fn take(&self) -> Option<Job> {
        let mut s = self.lock();
        s.current = None;
        s.cancel_current = false;
        loop {
            if s.closed {
                return None;
            }
            let paused = s.paused;
            let ready = s
                .jobs
                .iter()
                .position(|j| !(paused && matches!(j, Job::Do(ToWorker::Ocr { .. }))));
            if let Some(job) = ready.and_then(|i| s.jobs.remove(i)) {
                if let Job::Do(msg) = &job {
                    s.current = doc_of(msg);
                }
                return Some(job);
            }
            s = self.wake.wait(s).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn cancelled(&self) -> bool {
        let s = self.lock();
        s.closed || s.cancel_current
    }
}

fn doc_of(msg: &ToWorker) -> Option<DocId> {
    match msg {
        ToWorker::OpenDoc { doc, .. }
        | ToWorker::Extract { doc, .. }
        | ToWorker::Ocr { doc, .. }
        | ToWorker::Cancel { doc } => Some(*doc),
        ToWorker::Pause | ToWorker::Resume => None,
    }
}

/// Lý do một trang không ra kết quả.
enum Stop {
    Fault(PageFault),
    Doc(OpenProblem),
    /// Bị rút, hoặc app đã tắt: không báo gì về trang này.
    Cancelled,
    Io(io::Error),
}

impl From<BackendError> for Stop {
    fn from(e: BackendError) -> Self {
        match e {
            BackendError::Page(m) => Self::Fault(PageFault::Page(m)),
            BackendError::Doc(p) => Self::Doc(p),
        }
    }
}

impl From<OcrError> for Stop {
    fn from(e: OcrError) -> Self {
        match e {
            OcrError::Cancelled => Self::Cancelled,
            OcrError::Unavailable(m) => Self::Fault(PageFault::Runtime(m)),
            e => Self::Fault(PageFault::Page(e.to_string())),
        }
    }
}

struct Worker<B, W: Write> {
    inbox: Arc<Inbox>,
    out: BufWriter<W>,
    backend: B,
}

impl<B: Backend, W: Write> Worker<B, W> {
    fn send(&mut self, msg: FromWorker) -> io::Result<()> {
        write_frame(&mut self.out, &msg)
    }

    fn stage(
        &mut self,
        doc: DocId,
        page: impl Into<Option<PageIx>>,
        stage: Stage,
    ) -> io::Result<()> {
        self.send(FromWorker::Progress {
            doc,
            page: page.into(),
            stage,
        })
    }

    fn run(&mut self, job: Job) -> io::Result<()> {
        let doc = match job {
            Job::Close(doc) => {
                self.backend.close(doc);
                return Ok(());
            }
            Job::Skipped(doc) => doc,
            Job::Do(ToWorker::OpenDoc {
                doc,
                path,
                password,
                outline,
            }) => {
                self.open(doc, &path, password.as_deref(), outline)?;
                doc
            }
            Job::Do(ToWorker::Extract { doc, pages }) => {
                self.each_page(doc, pages, Self::extract)?;
                doc
            }
            Job::Do(ToWorker::Ocr { doc, page, dpi }) => {
                self.each_page(doc, vec![page], |w, doc, page| w.ocr(doc, page, dpi))?;
                doc
            }
            Job::Do(ToWorker::Pause | ToWorker::Resume | ToWorker::Cancel { .. }) => return Ok(()),
        };
        self.stage(doc, None, Stage::Idle)
    }

    fn open(
        &mut self,
        doc: DocId,
        path: &Path,
        password: Option<&str>,
        outline: bool,
    ) -> io::Result<()> {
        self.stage(doc, None, Stage::Pdfium)?;
        let backend = &mut self.backend;
        let opened = catch_unwind(AssertUnwindSafe(|| backend.open(doc, path, password)))
            .unwrap_or_else(|_| Err(OpenProblem::Broken("lỗi bất ngờ khi mở".into())));
        // `page_id` của kho chỉ chứa được chừng này trang mỗi file.
        let opened = opened.and_then(|o| match o.pages.len() {
            n if n as i64 <= PAGES_PER_DOC => Ok(o),
            n => Err(OpenProblem::Broken(format!("file có {n} trang"))),
        });
        match opened {
            Err(problem) => self.send(FromWorker::Broken { doc, problem }),
            Ok(OpenedDoc { pages }) => {
                self.send(FromWorker::DocInfo {
                    doc,
                    pages: pages.clone(),
                    outline: None,
                })?;
                if !outline {
                    return Ok(());
                }
                let backend = &mut self.backend;
                let items =
                    catch_unwind(AssertUnwindSafe(|| backend.outline(doc))).unwrap_or_default();
                self.send(FromWorker::DocInfo {
                    doc,
                    pages,
                    outline: Some(items),
                })
            }
        }
    }

    fn each_page(
        &mut self,
        doc: DocId,
        pages: Vec<PageIx>,
        mut work: impl FnMut(&mut Self, DocId, PageIx) -> Result<FromWorker, Stop>,
    ) -> io::Result<()> {
        for page in pages {
            if self.inbox.cancelled() {
                break;
            }
            let done = catch_unwind(AssertUnwindSafe(|| work(self, doc, page)))
                .unwrap_or_else(|_| Err(Stop::Fault(PageFault::Page("lỗi bất ngờ".into()))));
            match done {
                Ok(msg) => self.send(msg)?,
                Err(Stop::Fault(fault)) => {
                    self.send(FromWorker::PageFailed { doc, page, fault })?
                }
                Err(Stop::Doc(problem)) => return self.send(FromWorker::Broken { doc, problem }),
                Err(Stop::Cancelled) => break,
                Err(Stop::Io(e)) => return Err(e),
            }
        }
        Ok(())
    }

    fn extract(&mut self, doc: DocId, page: PageIx) -> Result<FromWorker, Stop> {
        self.stage(doc, page, Stage::Pdfium).map_err(Stop::Io)?;
        let got = self.backend.extract(doc, page)?;
        let reason = match classify(&got.facts()) {
            TextLayer::Usable => {
                let PageExtract { text, geom, .. } = got;
                let content = PageContent {
                    source: TextSource::Native,
                    text,
                    geom,
                    quality: None,
                };
                return Ok(FromWorker::PageText { doc, page, content });
            }
            TextLayer::NoText => OcrReason::NoText,
            TextLayer::Broken => OcrReason::BrokenText,
        };
        Ok(FromWorker::PageNeedsOcr { doc, page, reason })
    }

    fn ocr(&mut self, doc: DocId, page: PageIx, dpi: u32) -> Result<FromWorker, Stop> {
        let mut best = self.ocr_at(doc, page, dpi)?;
        // Trang không ra từ nào thường là hình vẽ hoặc trang trắng: chạy lại chỉ tốn gấp đôi thời gian.
        if best.quality.is_some_and(|q| q < OCR_RETRY_BELOW) && dpi < OCR_RETRY_DPI {
            match self.ocr_at(doc, page, OCR_RETRY_DPI) {
                Ok(again) if again.quality > best.quality => best = again,
                Err(stop @ (Stop::Cancelled | Stop::Io(_))) => return Err(stop),
                _ => {}
            }
        }
        Ok(FromWorker::PageText {
            doc,
            page,
            content: best,
        })
    }

    fn ocr_at(&mut self, doc: DocId, page: PageIx, dpi: u32) -> Result<PageContent, Stop> {
        self.stage(doc, page, Stage::Pdfium).map_err(Stop::Io)?;
        let image = self.backend.gray(doc, page, dpi)?;
        self.stage(doc, page, Stage::Tesseract).map_err(Stop::Io)?;
        let (inbox, out) = (&self.inbox, RefCell::new(&mut self.out));
        let told = Cell::new(Instant::now());
        let cancel = || {
            if told.get().elapsed() >= HEARTBEAT {
                told.set(Instant::now());
                let alive = FromWorker::Progress {
                    doc,
                    page: Some(page),
                    stage: Stage::Tesseract,
                };
                // Đầu kia đã đóng thì lần gửi kết quả sẽ báo lỗi
                let _ = write_frame(&mut **out.borrow_mut(), &alive);
            }
            inbox.cancelled()
        };
        let words = self.backend.recognize(&image, dpi, OCR_LIMIT, &cancel)?;
        let (text, geom) = place_words(&words, image.width, image.height);
        let scored: Vec<(String, f32)> =
            words.into_iter().map(|w| (w.text, w.confidence)).collect();
        let quality = (!scored.is_empty()).then(|| ocr_quality(&scored));
        Ok(PageContent {
            source: TextSource::Ocr,
            text,
            geom,
            quality,
        })
    }
}

/// Bản thật: PDFium trong tiến trình này, Tesseract là tiến trình con.
#[derive(Default)]
pub struct PdfBackend {
    sources: HashMap<DocId, (PathBuf, Option<String>)>,
    /// Mới dùng nằm cuối.
    open: Vec<(DocId, PdfFile)>,
    tesseract: Option<Tesseract>,
}

impl PdfBackend {
    fn file(&mut self, doc: DocId) -> Result<&PdfFile, OpenProblem> {
        if let Some(at) = self.open.iter().position(|(d, _)| *d == doc) {
            self.open[at..].rotate_left(1);
        } else {
            let (path, password) = self.sources.get(&doc).ok_or(OpenProblem::NotFound)?;
            let file = PdfFile::open(path, password.as_deref()).map_err(open_problem)?;
            if self.open.len() == OPEN_DOCS {
                self.open.remove(0);
            }
            self.open.push((doc, file));
        }
        Ok(&self.open.last().expect("vừa thêm hoặc vừa đưa về cuối").1)
    }
}

impl Backend for PdfBackend {
    fn open(
        &mut self,
        doc: DocId,
        path: &Path,
        password: Option<&str>,
    ) -> Result<OpenedDoc, OpenProblem> {
        self.close(doc);
        self.sources
            .insert(doc, (path.to_owned(), password.map(str::to_owned)));
        Ok(OpenedDoc {
            pages: self.file(doc)?.page_sizes(),
        })
    }

    fn outline(&mut self, doc: DocId) -> Vec<OutlineItem> {
        self.file(doc).map(PdfFile::outline).unwrap_or_default()
    }

    fn close(&mut self, doc: DocId) {
        self.sources.remove(&doc);
        self.open.retain(|(d, _)| *d != doc);
    }

    fn extract(&mut self, doc: DocId, page: PageIx) -> Result<PageExtract, BackendError> {
        self.file(doc)
            .map_err(BackendError::Doc)?
            .extract(page)
            .map_err(|e| BackendError::Page(e.to_string()))
    }

    fn gray(&mut self, doc: DocId, page: PageIx, dpi: u32) -> Result<GrayImage, BackendError> {
        self.file(doc)
            .map_err(BackendError::Doc)?
            .render_gray(page, dpi)
            .map_err(|e| BackendError::Page(e.to_string()))
    }

    fn recognize(
        &mut self,
        image: &GrayImage,
        dpi: u32,
        limit: Duration,
        cancel: Cancel<'_>,
    ) -> Result<Vec<Word>, OcrError> {
        if self.tesseract.is_none() {
            self.tesseract = Some(Tesseract::locate()?);
        }
        let result = self
            .tesseract
            .as_ref()
            .expect("vừa đặt")
            .recognize(image, dpi, limit, cancel);
        if matches!(result, Err(OcrError::Unavailable(_))) {
            // Tìm lại ở lần sau: người dùng có thể vừa cài lại.
            self.tesseract = None;
        }
        result
    }
}

fn open_problem(e: PdfError) -> OpenProblem {
    match e {
        PdfError::NotFound => OpenProblem::NotFound,
        PdfError::Io(e) => OpenProblem::Unreadable(e.to_string()),
        PdfError::PasswordRequired => OpenProblem::PasswordRequired,
        PdfError::WrongPassword => OpenProblem::WrongPassword,
        PdfError::Unsupported => OpenProblem::Unsupported,
        PdfError::Library(m) => OpenProblem::Runtime(m),
        PdfError::Broken(m) => OpenProblem::Broken(m),
        e => OpenProblem::Broken(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{PipeReader, PipeWriter, pipe};

    /// Trang 0: chữ rõ. Trang 1: mờ ở 200 dpi, rõ hơn ở 300. Trang 2: chạy tới khi bị rút. Trang 3: panic.
    #[derive(Default)]
    struct Fake {
        page: u32,
    }

    impl Backend for Fake {
        fn open(&mut self, _: DocId, _: &Path, _: Option<&str>) -> Result<OpenedDoc, OpenProblem> {
            Ok(OpenedDoc { pages: vec![] })
        }
        fn outline(&mut self, _: DocId) -> Vec<OutlineItem> {
            vec![]
        }
        fn close(&mut self, _: DocId) {}
        fn extract(&mut self, _: DocId, _: PageIx) -> Result<PageExtract, BackendError> {
            Err(BackendError::Page("không dùng".into()))
        }
        fn gray(&mut self, _: DocId, page: PageIx, _: u32) -> Result<GrayImage, BackendError> {
            assert_ne!(page.0, 3, "cố ý");
            self.page = page.0;
            Ok(GrayImage {
                width: 10,
                height: 10,
                data: vec![255; 100],
            })
        }
        fn recognize(
            &mut self,
            _: &GrayImage,
            dpi: u32,
            _: Duration,
            cancel: Cancel<'_>,
        ) -> Result<Vec<Word>, OcrError> {
            if self.page == 2 {
                while !cancel() {
                    std::thread::sleep(Duration::from_millis(1));
                }
                return Err(OcrError::Cancelled);
            }
            let confidence = if self.page == 1 && dpi == 200 {
                40.0
            } else {
                90.0
            };
            let text = format!("chữ{dpi}");
            Ok(vec![Word {
                line: (1, 1, 1),
                left: 0,
                top: 0,
                width: 5,
                height: 5,
                confidence,
                text,
            }])
        }
    }

    struct Talk {
        to: PipeWriter,
        from: PipeReader,
        worker: std::thread::JoinHandle<io::Result<()>>,
    }

    impl Talk {
        fn start() -> Self {
            let (input, to) = pipe().unwrap();
            let (from, output) = pipe().unwrap();
            let worker = std::thread::spawn(move || serve(input, output, Fake::default(), || {}));
            Self { to, from, worker }
        }

        fn say(&mut self, msg: ToWorker) {
            write_frame(&mut self.to, &msg).unwrap();
        }

        /// Tin nhắn kế tiếp, bỏ qua các báo bước trừ `Idle`.
        fn hear(&mut self) -> FromWorker {
            loop {
                match read_frame(&mut self.from).unwrap().unwrap() {
                    FromWorker::Progress {
                        stage: Stage::Pdfium | Stage::Tesseract,
                        ..
                    } => {}
                    msg => return msg,
                }
            }
        }

        fn end(self) {
            drop(self.to);
            self.worker.join().unwrap().unwrap();
        }
    }

    const DOC: DocId = DocId(1);
    const IDLE: FromWorker = FromWorker::Progress {
        doc: DOC,
        page: None,
        stage: Stage::Idle,
    };

    fn ocr(page: u32) -> ToWorker {
        ToWorker::Ocr {
            doc: DOC,
            page: PageIx(page),
            dpi: 200,
        }
    }

    fn text_of(msg: FromWorker) -> String {
        match msg {
            FromWorker::PageText { content, .. } => content.text,
            m => panic!("chờ chữ của trang, nhận {m:?}"),
        }
    }

    #[test]
    fn blurry_page_is_read_again_at_higher_dpi() {
        let mut t = Talk::start();
        t.say(ocr(0));
        assert_eq!(text_of(t.hear()), "chữ200\n");
        assert_eq!(t.hear(), IDLE);
        t.say(ocr(1));
        assert_eq!(text_of(t.hear()), "chữ300\n");
        assert_eq!(t.hear(), IDLE);
        t.end();
    }

    #[test]
    fn pause_holds_ocr_but_not_opening() {
        let mut t = Talk::start();
        t.say(ToWorker::Pause);
        t.say(ocr(0));
        t.say(ToWorker::OpenDoc {
            doc: DOC,
            path: "x".into(),
            password: None,
            outline: false,
        });
        assert!(matches!(t.hear(), FromWorker::DocInfo { .. }));
        assert_eq!(t.hear(), IDLE);
        t.say(ToWorker::Resume);
        assert_eq!(text_of(t.hear()), "chữ200\n");
        t.end();
    }

    #[test]
    fn cancel_drops_running_and_queued_pages_but_still_reports_idle() {
        let mut t = Talk::start();
        t.say(ocr(2));
        t.say(ocr(0));
        // Đợi tới lúc trang 2 thực sự đang chạy.
        while !matches!(
            read_frame(&mut t.from).unwrap().unwrap(),
            FromWorker::Progress {
                stage: Stage::Tesseract,
                ..
            }
        ) {}
        t.say(ToWorker::Cancel { doc: DOC });
        assert_eq!(t.hear(), IDLE);
        assert_eq!(t.hear(), IDLE);
        t.say(ocr(0));
        assert_eq!(text_of(t.hear()), "chữ200\n");
        t.end();
    }

    #[test]
    fn panic_fails_one_page_only() {
        let mut t = Talk::start();
        t.say(ocr(3));
        assert!(matches!(
            t.hear(),
            FromWorker::PageFailed {
                fault: PageFault::Page(_),
                ..
            }
        ));
        assert_eq!(t.hear(), IDLE);
        t.say(ocr(0));
        assert_eq!(text_of(t.hear()), "chữ200\n");
        t.end();
    }

    #[test]
    fn closing_stdin_stops_a_running_page() {
        let mut t = Talk::start();
        t.say(ocr(2));
        t.end();
    }
}
