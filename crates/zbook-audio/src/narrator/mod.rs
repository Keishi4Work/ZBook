//! Nghe một cuốn sách: nối luồng làm giọng với loa, quyết định lúc nào thì phát, và cho giao diện biết đang đọc tới đâu.
//!
//! Hai luồng: `audio-make` làm việc nặng, `audio-narrate` không bao giờ chờ nó nên bấm dừng hay nhảy câu có ngay.

mod maker;
pub mod pace;

pub use maker::{Line, News, STOPPED};

use crate::export::{Job, Report, Step};
use crate::player::{Place, Player, State};
use crate::script::{Chapter, Sentence, Span};
use crate::shelf::Shelf;
use crate::studio::{Studio, gap};
use crate::voice::{Mark, Speech, Voice};
use anyhow::Result;
use maker::{Desk, Maker, chars_by_page, holds};
use pace::{AHEAD, HUNGRY, PATIENCE, Speed, cushion, wait};
use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(25);
/// Đưa trước cho loa chừng này giây: đủ để một nhịp chậm không làm khựng, đủ ngắn để không giữ nhiều tiếng trong RAM.
const FEED: f64 = 6.0;
/// Dò xa nhất chừng này giây để tìm chỗ hết mục.
const SCOUT: f64 = 1200.0;

/// Nghe chừng này phần chữ của một trang thì coi như đã nghe trang đó.
const HEARD: f64 = 0.8;

/// Loa, hay thứ đóng vai loa trong test.
pub trait Output: Send {
    fn push(&mut self, index: usize, speech: Arc<Speech>, gap: usize);
    fn finish(&mut self);
    fn clear(&mut self);
    fn set_rate(&mut self, rate: f64);
    fn play(&mut self, on: bool);
    fn state(&mut self) -> State;
    fn take_fault(&mut self) -> Option<String>;
}

impl Output for Player {
    fn push(&mut self, index: usize, speech: Arc<Speech>, gap: usize) {
        Self::push(self, index, speech, gap);
    }
    fn finish(&mut self) {
        Self::finish(self);
    }
    fn clear(&mut self) {
        Self::clear(self);
    }
    fn set_rate(&mut self, rate: f64) {
        Self::set_rate(self, rate);
    }
    fn play(&mut self, on: bool) {
        Self::play(self, on);
    }
    fn state(&mut self) -> State {
        Self::state(self)
    }
    fn take_fault(&mut self) -> Option<String> {
        Self::take_fault(self)
    }
}

#[derive(Clone, Debug)]
pub enum Command {
    /// Nghe từ câu chứa ký tự này của trang này.
    Listen {
        page: u32,
        char: u32,
    },
    Play,
    Pause,
    /// Phát ngay dù chưa đủ phần dự trữ.
    PlayAnyway,
    /// Nhảy tới hoặc lui chừng này câu.
    Skip(i32),
    Rate(f64),
    Voice(Voice),
    Export(Arc<Job>),
    StopExport,
    /// AI đang trả lời: chỉ tạo tiếng cho chỗ sắp phát.
    Yield(bool),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    /// Đang xem qua cả cuốn sách, chỉ lần đầu mới lâu: số trang đã xem trên tổng số.
    Opening(u32, u32),
    #[default]
    Idle,
    /// Chưa đủ tiếng để phát. `seconds`: còn chờ khoảng bao lâu, `None` khi chưa ước được.
    Preparing {
        seconds: Option<f64>,
    },
    /// Đã đủ tiếng sau một lần chờ lâu, nên đợi người dùng bấm phát.
    Ready,
    Playing,
    Paused,
    Finished,
    Fault(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Exporting {
    Working(Step),
    Done(Report),
    Failed(String),
}

/// Mọi thứ giao diện cần vẽ.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub phase: Phase,
    /// Người dùng đang muốn nghe, kể cả khi còn phải chờ mở sách hay chờ tiếng.
    pub wanted: bool,
    /// Sách không mở được: phải bỏ đi và mở lại từ đầu.
    pub dead: bool,
    pub sentence: Option<Arc<Sentence>>,
    /// Các từ đang đọc trong `sentence`. `None`: chỉ biết tới câu.
    pub words: Option<RangeInclusive<usize>>,
    pub chapters: Arc<Vec<Chapter>>,
    /// Mục đang nghe, tính bằng giây ở 1×: đã nghe, đã có sẵn, và cả mục.
    pub section: (f64, f64, f64),
    pub section_title: Option<String>,
    pub rate: f64,
    /// Số giây tiếng máy này làm được trong một giây.
    pub speed: Option<f64>,
    /// Phần sẵn có sắp hết: OCR và việc AI không ai chờ phải nhường.
    pub hungry: bool,
    pub export: Option<Exporting>,
    pub skipped: HashMap<u32, Arc<Vec<Span>>>,
    /// Những trang đã nghe gần hết, theo thứ tự nghe.
    pub heard: Arc<Vec<u32>>,
}

impl View {
    /// Mọi chỗ trên trang của từ đang đọc.
    pub fn word_spans(&self) -> impl Iterator<Item = &Span> {
        let words = self.sentence.as_ref().zip(self.words.clone());
        let words = words.and_then(|(s, range)| s.words.get(range));
        words.into_iter().flatten().flat_map(|w| &w.spans)
    }
}

/// Tay cầm của giao diện. Bỏ đi là dừng cả hai luồng.
pub struct Narrator {
    commands: flume::Sender<Command>,
    view: Arc<Mutex<Shown>>,
    desk: Arc<Desk>,
    /// Có tin mỗi khi [`View`] đổi. Nhiều lần đổi có thể gộp thành một tin.
    pub changed: flume::Receiver<()>,
    ping: flume::Sender<()>,
}

/// Bản giao diện đọc được, và số lần đã nhờ xuất kể cả lần luồng phát chưa kịp nhận.
struct Shown {
    view: View,
    exports: u32,
}

/// Một việc xuất vừa nhờ xong.
fn begun(job: &Job) -> Exporting {
    Exporting::Working(Step::Pages(0, job.pages.len() as u32))
}

impl Narrator {
    /// `open` chạy trên luồng nền, vì lần đầu phải xem qua cả cuốn sách. Nó được đưa một hàm để báo tiến độ.
    pub fn start(
        open: impl FnOnce(&mut dyn FnMut(u32, u32)) -> Result<Studio> + Send + 'static,
        output: Box<dyn Output>,
        rate: f64,
    ) -> Result<Self> {
        let desk = Arc::new(Desk::default());
        let (news_tx, news) = flume::unbounded();
        let (commands, inbox) = flume::unbounded();
        let (ping, changed) = flume::bounded(1);
        let view = Arc::new(Mutex::new(Shown {
            view: View {
                phase: Phase::Opening(0, 0),
                rate,
                ..View::default()
            },
            exports: 0,
        }));
        let making = desk.clone();
        std::thread::Builder::new()
            .name("audio-make".into())
            .spawn(move || {
                let studio = open(&mut |done, total| {
                    let _ = news_tx.send(News::Opening(done, total));
                });
                match studio {
                    Ok(studio) => Maker::new(studio, making, news_tx).run(),
                    Err(e) => {
                        let _ = news_tx.send(News::Fault(format!("{e:#}")));
                    }
                }
            })?;
        let mut control = Control::new(desk.clone(), output, rate);
        let (shown, tell) = (view.clone(), ping.clone());
        std::thread::Builder::new()
            .name("audio-narrate".into())
            .spawn(move || {
                loop {
                    let gone = control.wait(&inbox, &news);
                    if gone {
                        return;
                    }
                    if control.turn() {
                        let mut shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
                        let old = std::mem::replace(&mut shown.view, control.view.clone());
                        if control.exports < shown.exports {
                            shown.view.export = old.export;
                        }
                        drop(shown);
                        let _ = tell.try_send(());
                    }
                }
            })?;
        Ok(Self {
            commands,
            view,
            desk,
            changed,
            ping,
        })
    }

    /// Nhờ xuất thì [`Narrator::view`] ghi "đang xuất" ngay, để người gọi không nhầm với chưa xuất hay lần trước.
    pub fn send(&self, command: Command) {
        if let Command::Export(job) = &command {
            let mut shown = self.view.lock().unwrap_or_else(PoisonError::into_inner);
            shown.view.export = Some(begun(job));
            shown.exports += 1;
        }
        let _ = self.commands.send(command);
    }

    /// Để nơi giữ [`Narrator`] tự báo rằng nó có gì mới cho giao diện.
    pub fn ping(&self) -> flume::Sender<()> {
        self.ping.clone()
    }

    /// Còn nâng lên được nghĩa là các luồng chưa buông tệp của cuốn sách ra.
    pub fn trace(&self) -> Weak<dyn Send + Sync> {
        let desk: Arc<dyn Send + Sync> = self.desk.clone();
        Arc::downgrade(&desk)
    }

    pub fn view(&self) -> View {
        self.view
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .view
            .clone()
    }
}

impl Drop for Narrator {
    fn drop(&mut self) {
        self.desk.set(|g| g.close = true);
    }
}

struct Control {
    /// Số lần nhờ xuất đã nhận.
    exports: u32,
    /// Việc xuất đang chạy.
    job: Option<Arc<Job>>,
    desk: Arc<Desk>,
    output: Box<dyn Output>,
    shelf_path: PathBuf,
    shelf: Option<Shelf>,
    view: View,
    opened: bool,
    /// Mỗi lần nhảy ra ngoài dãy đang có thì số này tăng.
    reel: u64,
    /// Chỗ bắt đầu dãy đang có, và có phải là đúng chỗ đó không (xem [`maker::Goal`]).
    start: ((u32, u32), bool),
    lines: Vec<Line>,
    end: bool,
    current: usize,
    /// Đã nghe chừng này giây của câu đó.
    within: f64,
    /// Câu kế tiếp chưa đưa cho loa.
    fed: usize,
    finished: bool,
    speed: Speed,
    /// Người dùng muốn nghe, dù có thể đang phải chờ.
    wanted: bool,
    /// Đang chờ đủ tiếng, từ lúc nào. Bắt đầu nghe hay hết tiếng giữa chừng đều vào đây.
    waiting: Option<Instant>,
    anyway: bool,
    yielding: bool,
    marks: Option<(usize, Vec<Mark>)>,
    /// Số ký tự sẽ được đọc của từng trang, và số ký tự đã nghe.
    sizes: HashMap<u32, u32>,
    heard: HashMap<u32, u32>,
    /// Chỗ bắt đầu của những câu đã kể, để nghe lại một câu không thành nghe hai câu.
    counted: HashSet<(u32, u32)>,
    /// Bản giao diện đang có.
    shown: Option<Seen>,
    /// Điều đã nhờ luồng làm giọng: câu đang nghe, số giây cần sẵn, số giây cần biết trước.
    asked: (usize, f64, f64),
}

impl Control {
    fn new(desk: Arc<Desk>, output: Box<dyn Output>, rate: f64) -> Self {
        Self {
            desk,
            output,
            shelf_path: PathBuf::new(),
            shelf: None,
            view: View {
                phase: Phase::Opening(0, 0),
                rate,
                ..View::default()
            },
            opened: false,
            reel: 0,
            start: ((0, 0), false),
            lines: Vec::new(),
            end: false,
            current: 0,
            within: 0.0,
            fed: 0,
            finished: false,
            speed: Speed::default(),
            wanted: false,
            waiting: None,
            anyway: false,
            yielding: false,
            marks: None,
            exports: 0,
            job: None,
            sizes: HashMap::new(),
            heard: HashMap::new(),
            counted: HashSet::new(),
            shown: None,
            asked: (0, 0.0, 0.0),
        }
    }

    /// Chờ tin tới hết một nhịp. `true`: giao diện đã bỏ tay cầm.
    fn wait(&mut self, inbox: &flume::Receiver<Command>, news: &flume::Receiver<News>) -> bool {
        enum Got {
            Command(Result<Command, flume::RecvError>),
            News(Result<News, flume::RecvError>),
        }
        // Đứng yên thì không cần nhịp
        let limit = if self.wanted {
            TICK
        } else {
            Duration::from_secs(1)
        };
        let mut select = flume::Selector::new().recv(inbox, Got::Command);
        if !news.is_disconnected() || !news.is_empty() {
            select = select.recv(news, Got::News);
        }
        match select.wait_timeout(limit) {
            Ok(Got::Command(Err(_))) => return true,
            Ok(Got::Command(Ok(c))) => self.obey(c),
            Ok(Got::News(Ok(n))) => self.hear(n),
            Ok(Got::News(Err(_))) | Err(_) => {}
        }
        while let Ok(c) = inbox.try_recv() {
            self.obey(c);
        }
        while let Ok(n) = news.try_recv() {
            self.hear(n);
        }
        false
    }

    fn obey(&mut self, command: Command) {
        match command {
            Command::Listen { page, char } => {
                let at = (page, char);
                // Ký tự 0 là đầu trang, không phải câu chứa ký tự đó
                let inside = self.lines.iter().position(|l| holds(&l.sentence, at));
                match inside.filter(|_| char > 0) {
                    Some(i) => self.jump(i),
                    None => self.restart(at, char > 0),
                }
                self.want(true);
            }
            Command::Play => {
                if matches!(self.view.phase, Phase::Finished) {
                    self.jump(0);
                }
                if matches!(self.view.phase, Phase::Fault(_)) {
                    self.again();
                }
                // Đã báo "Nghe được rồi" thì bấm là phát
                self.anyway |= matches!(self.view.phase, Phase::Ready);
                self.want(true);
            }
            Command::PlayAnyway => {
                self.want(true);
                self.anyway = true;
            }
            Command::Pause => self.want(false),
            Command::Skip(by) => {
                if !self.lines.is_empty() {
                    let to = self.current as i64 + i64::from(by);
                    self.jump(to.clamp(0, self.lines.len() as i64 - 1) as usize);
                }
            }
            Command::Rate(rate) => {
                self.view.rate = rate;
                self.output.set_rate(rate);
            }
            Command::Voice(voice) => {
                self.desk.set(|g| g.voice = Some(voice));
                // Chưa có câu nào cũng phải làm lại: dãy câu đang trên đường tới mang khóa của giọng cũ
                if self.reel > 0 {
                    self.again();
                }
            }
            Command::Export(job) => {
                self.view.export = Some(begun(&job));
                self.exports += 1;
                self.job = Some(job.clone());
                self.desk.set(|g| g.export = Some(job));
            }
            Command::StopExport => {
                self.view.export = None;
                self.job = None;
                self.desk.set(|g| g.export = None);
            }
            Command::Yield(on) => {
                self.yielding = on;
                self.desk.set(|g| g.yielding = on);
            }
        }
    }

    fn want(&mut self, on: bool) {
        self.wanted = on;
        self.view.wanted = on;
        self.anyway &= on;
        if on {
            self.waiting.get_or_insert_with(Instant::now);
            // Lỗi lúc mở sách thì luồng làm giọng đã dừng, chỉ mở lại được từ đầu
            if self.opened && matches!(self.view.phase, Phase::Fault(_)) {
                self.view.phase = Phase::Preparing { seconds: None };
            }
        } else {
            self.waiting = None;
        }
    }

    /// Nghe từ câu khác trong dãy đã có.
    fn jump(&mut self, to: usize) {
        self.output.clear();
        (self.current, self.fed, self.finished) = (to, to, false);
        self.within = 0.0;
        self.view.sentence = self.lines.get(to).map(|l| l.sentence.clone());
        self.view.words = None;
        if self.wanted {
            self.waiting = Some(Instant::now());
        }
    }

    /// Làm lại từ đầu câu đang dở, chưa có câu nào thì từ chỗ đã bấm.
    fn again(&mut self) {
        let line = self.lines.get(self.current);
        let (at, exact) = line.map_or(self.start, |l| (l.sentence.start(), true));
        self.restart(at, exact);
    }

    fn restart(&mut self, start: (u32, u32), exact: bool) {
        self.start = (start, exact);
        self.lines.clear();
        self.end = false;
        self.reel += 1;
        self.jump(0);
        let reel = self.reel;
        self.asked = (0, 0.0, 0.0);
        self.desk.set(|g| {
            (g.reel, g.start, g.exact, g.current) = (reel, start, exact, 0);
        });
    }

    fn hear(&mut self, news: News) {
        match news {
            News::Opening(done, total) => self.view.phase = Phase::Opening(done, total),
            News::Opened {
                chapters, shelf, ..
            } => {
                self.shelf_path = shelf;
                self.opened = true;
                self.view.chapters = chapters;
                self.view.phase = Phase::Idle;
            }
            News::Lines { reel, lines, end } if reel == self.reel => {
                self.lines.extend(lines);
                self.end = end;
            }
            News::Made {
                reel,
                index,
                frames,
                speed,
            } => {
                self.speed = speed;
                if reel == self.reel {
                    self.lines[index].frames = Some(frames);
                }
            }
            News::Broken { reel, index } if reel == self.reel => {
                self.lines[index].frames = Some(0);
            }
            News::Lines { .. } | News::Broken { .. } => {}
            News::Sizes(sizes) => {
                for (page, size) in sizes {
                    // Câu vắt sang trang sau chỉ được kể đủ khi đã nhìn tới trang đó
                    let known = self.sizes.entry(page).or_default();
                    *known = size.max(*known);
                }
            }
            News::Skipped(page, spans) => {
                self.view.skipped.insert(page, spans);
            }
            News::Export(job, step) => {
                if self.exports_now(&job) {
                    self.view.export = Some(Exporting::Working(step));
                }
            }
            News::Exported(job, result) => {
                if !self.exports_now(&job) {
                    return;
                }
                self.job = None;
                self.view.export = match result {
                    Ok(report) => Some(Exporting::Done(report)),
                    Err(why) if why == STOPPED => None,
                    Err(why) => Some(Exporting::Failed(why)),
                };
            }
            News::Fault(why) => self.fail(why),
        }
    }

    fn exports_now(&self, job: &Arc<Job>) -> bool {
        self.job.as_ref().is_some_and(|j| Arc::ptr_eq(j, job))
    }

    fn fail(&mut self, why: String) {
        self.want(false);
        self.view.dead = !self.opened;
        self.view.hungry = false;
        // Luồng làm giọng đã bỏ mục tiêu cũ, nên lần thử sau phải nhờ lại dù y như trước
        self.asked = (0, 0.0, 0.0);
        self.output.play(false);
        self.view.phase = Phase::Fault(why);
    }

    /// Số giây có sẵn liền nhau từ câu đang nghe, và phần còn lại của mục.
    fn supply(&self) -> (f64, f64) {
        let rest = self.lines.get(self.current..).unwrap_or_default();
        let ready = rest
            .iter()
            .take_while(|l| l.frames.is_some())
            .map(Line::seconds)
            .sum();
        let end = self.section().end.max(self.current);
        let left = self.lines[self.current..end]
            .iter()
            .map(Line::seconds)
            .sum();
        (ready, left)
    }

    /// Mục đang nghe: từ tiêu đề gần nhất phía trên tới ngay trước tiêu đề kế tiếp.
    fn section(&self) -> std::ops::Range<usize> {
        let head = |l: &Line| l.sentence.head > 0;
        let at = self.current.min(self.lines.len());
        let before = self.lines[..(at + 1).min(self.lines.len())]
            .iter()
            .rposition(head)
            .unwrap_or(0);
        // Vài tiêu đề đứng liền nhau thì thuộc cùng một mục
        let body = (at + 1..self.lines.len())
            .find(|&i| !head(&self.lines[i]))
            .unwrap_or(self.lines.len());
        let end = (body..self.lines.len())
            .find(|&i| head(&self.lines[i]))
            .unwrap_or(self.lines.len());
        before..end
    }

    /// Một nhịp. `true`: có gì đó để vẽ lại.
    fn turn(&mut self) -> bool {
        if self.opened && !matches!(self.view.phase, Phase::Fault(_)) {
            self.drive();
        }
        let now = Seen::of(&self.view);
        let changed = self.shown.as_ref() != Some(&now);
        self.shown = Some(now);
        changed
    }

    fn drive(&mut self) {
        if let Some(why) = self.output.take_fault() {
            return self.fail(why);
        }
        let state = self.output.state();
        if let Some(Place { index, ms }) = state.place
            && self.fed > index
            && index >= self.current
        {
            for past in self.current..index {
                self.count(past);
            }
            self.current = index;
            self.within = f64::from(ms) / 1000.0;
            self.follow(index, ms);
        }
        let (ready, rest) = self.supply();
        let rate = self.view.rate;
        let speed = self.speed.or_guess();
        let need = cushion(speed, rate, rest);
        // Máy chậm thì mức chờ tính theo cả mục, nên phải biết mục dài tới đâu đã
        let open_end = self.section().end == self.lines.len() && !self.end;
        let scouting = open_end && speed / rate < 1.5 && rest < SCOUT;
        // Dãy câu hiện có hết sẵn sàng và không còn trang nào nữa
        let all = self.end
            && self.lines[self.current..]
                .iter()
                .all(|l| l.frames.is_some());

        if state.starved && self.waiting.is_none() && !all {
            self.waiting = Some(Instant::now());
        }
        if let Some(since) = self.waiting {
            let first = self
                .lines
                .get(self.current)
                .is_some_and(|l| l.frames.is_some());
            let enough = all || first && (self.anyway || ready >= need && !scouting);
            let late = since.elapsed().as_secs_f64() > PATIENCE;
            if enough && late && !self.anyway {
                self.want(false);
                self.view.phase = Phase::Ready;
            } else if enough {
                self.waiting = None;
                self.anyway = false;
            }
        }
        let playing = self.wanted && self.waiting.is_none();
        if playing {
            self.feed(state.left);
            if matches!(self.view.phase, Phase::Fault(_)) {
                return;
            }
        }
        self.output.play(playing);

        let done = state.done && self.finished && all;
        if done && playing {
            // Câu ngắn ở cuối có thể phát trọn giữa hai nhịp
            for past in self.current..self.lines.len() {
                self.count(past);
            }
            self.want(false);
            self.output.play(false);
            self.view.phase = Phase::Finished;
            self.view.words = None;
        } else if self.waiting.is_some() {
            let known = !self.lines.is_empty() && self.speed.known().is_some() && !scouting;
            let seconds = known.then(|| wait(speed, ready, need));
            self.view.phase = Phase::Preparing { seconds };
        } else if playing {
            self.view.phase = Phase::Playing;
        } else if self.wanted
            || !matches!(
                self.view.phase,
                Phase::Ready | Phase::Finished | Phase::Idle
            )
        {
            self.view.phase = Phase::Paused;
        }
        if self.view.sentence.is_none()
            && let Some(line) = self.lines.get(self.current)
        {
            self.view.sentence = Some(line.sentence.clone());
        }

        self.view.speed = self.speed.known();
        self.view.hungry = self.wanted && !all && ready < HUNGRY * rate;
        self.describe();
        let ahead = if self.reel == 0 {
            0.0
        } else if self.yielding && self.wanted {
            need.max(HUNGRY * rate)
        } else if self.yielding {
            0.0
        } else {
            AHEAD.max((need * 0.12).ceil() * 10.0)
        };
        let known = if scouting && self.wanted { SCOUT } else { 0.0 };
        let now = (self.current, ahead, known);
        // Mỗi lần đặt là một lần đánh thức luồng làm giọng
        if now != self.asked {
            self.asked = now;
            self.desk.set(|g| (g.current, g.ahead, g.known) = now);
        }
    }

    fn feed(&mut self, left: f64) {
        let mut left = left;
        while left < FEED {
            let Some(line) = self.lines.get(self.fed) else {
                if self.end && !self.finished {
                    self.finished = true;
                    self.output.finish();
                }
                return;
            };
            let Some(frames) = line.frames else {
                return;
            };
            left += line.seconds();
            let key = line.key;
            let quiet = gap(line.sentence.pause);
            let speech = if frames == 0 {
                Arc::default()
            } else {
                match self.speech(&key) {
                    Ok(Some(speech)) => speech,
                    // Kho bị xóa ngay lúc đang nghe
                    Ok(None) => return self.fail("tiếng đã tạo không còn trên đĩa".into()),
                    Err(e) => return self.fail(format!("{e:#}")),
                }
            };
            self.output.push(self.fed, speech, quiet);
            self.fed += 1;
        }
    }

    fn speech(&mut self, key: &crate::shelf::Key) -> Result<Option<Arc<Speech>>> {
        let shelf = match &self.shelf {
            Some(shelf) => shelf,
            None => self.shelf.insert(Shelf::open(&self.shelf_path)?),
        };
        Ok(shelf.speech(key)?.map(Arc::new))
    }

    /// Câu này vừa phát xong.
    fn count(&mut self, index: usize) {
        let sentence = &self.lines[index].sentence;
        if !self.counted.insert(sentence.start()) {
            return;
        }
        for (page, chars) in chars_by_page(sentence) {
            let heard = self.heard.entry(page).or_default();
            *heard += chars;
            let size = self.sizes.get(&page).copied().unwrap_or(u32::MAX);
            let whole = f64::from(*heard) >= HEARD * f64::from(size);
            if whole && !self.view.heard.contains(&page) {
                Arc::make_mut(&mut self.view.heard).push(page);
            }
        }
    }

    /// Tìm từ đang đọc ở mili giây này của câu.
    fn follow(&mut self, index: usize, ms: u32) {
        let line = &self.lines[index];
        let same = self
            .view
            .sentence
            .as_ref()
            .is_some_and(|s| Arc::ptr_eq(s, &line.sentence));
        if !same {
            self.view.sentence = Some(line.sentence.clone());
        }
        if self.marks.as_ref().is_none_or(|(i, _)| *i != index) || !same {
            let key = line.key;
            let marks = match self.speech(&key) {
                Ok(Some(speech)) => speech.marks.clone().unwrap_or_default(),
                _ => Vec::new(),
            };
            self.marks = Some((index, marks));
        }
        let marks = self.marks.as_ref().map_or(&[][..], |(_, m)| m.as_slice());
        self.view.words = at(marks, ms);
    }

    fn describe(&mut self) {
        let section = self.section();
        let sum = |r: &[Line]| r.iter().map(Line::seconds).sum::<f64>();
        let lines = &self.lines[section.clone()];
        let done = self.current.saturating_sub(section.start).min(lines.len());
        let past = sum(&lines[..done]);
        let now = lines
            .get(done)
            .map_or(0.0, |l| l.seconds().min(self.within));
        let ready = lines[done..]
            .iter()
            .take_while(|l| l.frames.is_some())
            .map(Line::seconds)
            .sum::<f64>();
        let total = sum(lines);
        self.view.section = if matches!(self.view.phase, Phase::Finished) {
            (total, total, total)
        } else {
            (past + now, past + ready, total)
        };
        self.view.section_title = lines
            .first()
            .filter(|l| l.sentence.head > 0)
            .map(|l| l.sentence.text());
    }
}

/// Mốc chứa mili giây này. Giữa hai từ thì vẫn là từ trước, tới khi quãng nghỉ dài quá.
fn at(marks: &[Mark], ms: u32) -> Option<RangeInclusive<usize>> {
    const LINGER_MS: u32 = 250;
    let i = marks.partition_point(|m| m.start_ms <= ms).checked_sub(1)?;
    let m = marks[i];
    (ms < m.end_ms + LINGER_MS).then(|| usize::from(m.first)..=usize::from(m.last))
}

/// Phần của [`View`] mà đổi thì phải vẽ lại.
#[derive(PartialEq)]
struct Seen {
    phase: Phase,
    wanted: bool,
    /// Địa chỉ của câu, chỉ để so khác nhau.
    sentence: Option<usize>,
    words: Option<RangeInclusive<usize>>,
    section: [i64; 3],
    rate: f64,
    hungry: bool,
    export: Option<Exporting>,
    skipped: usize,
    heard: usize,
    chapters: usize,
}

impl Seen {
    fn of(v: &View) -> Self {
        let phase = match &v.phase {
            // Đổi theo giây là đủ
            Phase::Preparing { seconds } => Phase::Preparing {
                seconds: seconds.map(f64::ceil),
            },
            other => other.clone(),
        };
        let (a, b, c) = v.section;
        Self {
            phase,
            wanted: v.wanted,
            sentence: v.sentence.as_ref().map(|s| Arc::as_ptr(s).addr()),
            words: v.words.clone(),
            section: [a, b, c].map(|s| s as i64),
            rate: v.rate,
            hungry: v.hungry,
            export: v.export.clone(),
            skipped: v.skipped.len(),
            heard: v.heard.len(),
            chapters: v.chapters.len(),
        }
    }
}

#[cfg(test)]
mod tests;
