//! Hai tiến trình con của phần nghe sách, cùng một chương trình `zbook --audio-worker`: một lần đọc PDF và nhìn bố
//! cục, một lần làm giọng. Thư viện nào sập thì chỉ mất tiến trình đó.
//!
//! Mỗi câu hỏi có đúng một câu trả lời. Khung: `u32` độ dài JSON, `u32` độ dài dữ liệu thô, JSON, rồi dữ liệu thô.

use crate::layout::{LayoutModel, PAGE_WIDTH};
use crate::script::Layout;
use crate::voice::aac::Frames;
use crate::voice::{EnglishFiles, EnglishSpeaker, Files, Gpu, Mark, Speaker, Voice};
use anyhow::{Context as _, Result as Outcome, anyhow, bail, ensure};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::ops::Range;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, ExitCode, Stdio};
use std::time::{Duration, Instant};
use zbook_core::PageIx;
use zbook_pdf::{OutlineItem, PdfFile, StyleRun};
use zbook_platform::proc::{self, Priority};

/// Câu dài nhất cũng chỉ vài trăm KB; quá mức này là luồng byte đã lệch khung.
const MAX_FRAME: u32 = 64 << 20;
/// Im quá lâu nghĩa là treo. Câu dài trên máy đang bận mất vài chục giây.
const PATIENCE: Duration = Duration::from_secs(180);

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Ask {
    OpenBook {
        path: PathBuf,
        password: Option<String>,
    },
    /// Cỡ chữ và độ đậm của các trang.
    Look {
        pages: Range<u32>,
    },
    LoadLayout {
        library: PathBuf,
        model: PathBuf,
        threads: usize,
    },
    Layout {
        page: u32,
    },
    LoadVoice {
        files: Files,
        threads: usize,
        /// Tên card phải gặp, vì thứ tự card do chương trình khác liệt kê. Rỗng: card nào cũng được.
        card: String,
    },
    /// Giọng chuyên tiếng Anh, ở một tiến trình riêng.
    LoadEnglish {
        files: EnglishFiles,
        threads: usize,
    },
    /// Tiếng nằm ở dữ liệu thô của câu trả lời.
    Speak {
        words: Vec<String>,
        voice: Voice,
    },
    /// Lấy mốc từng từ cho tiếng đã có, gửi kèm làm dữ liệu thô.
    Align {
        words: Vec<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Told {
    Done,
    Book {
        pages: u32,
        outline: Vec<OutlineItem>,
    },
    Looks {
        looks: Vec<Look>,
    },
    Layout {
        layout: Layout,
    },
    Voice {
        device: String,
    },
    Marks {
        marks: Option<Vec<Mark>>,
    },
    Failed {
        why: String,
    },
}

/// Kiểu chữ của một trang, đúng với chữ có mã `text`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub text: String,
    pub styles: Vec<StyleRun>,
    pub height: f32,
}

pub fn text_hash(text: &str) -> String {
    blake3::hash(text.as_bytes()).to_hex().to_string()
}

pub fn write_frame(out: &mut impl Write, msg: &impl Serialize, blob: &[u8]) -> io::Result<()> {
    let json = serde_json::to_vec(msg)?;
    for part in [json.len(), blob.len()] {
        let len = u32::try_from(part).ok().filter(|&n| n <= MAX_FRAME);
        let len = len.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "khung quá lớn"))?;
        out.write_all(&len.to_le_bytes())?;
    }
    out.write_all(&json)?;
    out.write_all(blob)?;
    out.flush()
}

/// `None`: đầu kia đã đóng, đúng ở ranh giới giữa hai khung.
pub fn read_frame<T: DeserializeOwned>(input: &mut impl Read) -> io::Result<Option<(T, Vec<u8>)>> {
    let mut head = [0; 8];
    match input.read(&mut head)? {
        0 => return Ok(None),
        n => input.read_exact(&mut head[n..])?,
    }
    let (json, blob) = head.split_at(4);
    let mut part = |len: &[u8]| -> io::Result<Vec<u8>> {
        let len = len.iter().rev().fold(0u32, |n, &b| n << 8 | u32::from(b));
        if len > MAX_FRAME {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "khung quá lớn"));
        }
        let mut body = Vec::new();
        if input.by_ref().take(u64::from(len)).read_to_end(&mut body)? < len as usize {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(body)
    };
    let (json, blob) = (part(json)?, part(blob)?);
    Ok(Some((serde_json::from_slice(&json)?, blob)))
}

/// Điểm vào của `zbook --audio-worker`. Trả về khi tiến trình chính đóng stdin.
pub fn run_worker() -> ExitCode {
    let mut input = BufReader::new(io::stdin().lock());
    let mut output = BufWriter::new(io::stdout().lock());
    let mut hands = Hands::default();
    loop {
        let (ask, blob) = match read_frame::<Ask>(&mut input) {
            Ok(Some(got)) => got,
            Ok(None) => return ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("tiến trình nghe sách không đọc được tin nhắn: {e}");
                return ExitCode::FAILURE;
            }
        };
        let (told, blob) = hands.answer(ask, &blob).unwrap_or_else(|e| {
            let why = format!("{e:#}");
            (Told::Failed { why }, Vec::new())
        });
        if write_frame(&mut output, &told, &blob).is_err() {
            return ExitCode::SUCCESS;
        }
    }
}

#[derive(Default)]
struct Hands {
    book: Option<PdfFile>,
    layout: Option<LayoutModel>,
    speaker: Option<Speaker>,
    english: Option<EnglishSpeaker>,
}

impl Hands {
    fn answer(&mut self, ask: Ask, blob: &[u8]) -> Outcome<(Told, Vec<u8>)> {
        let plain = |told| Ok((told, Vec::new()));
        match ask {
            Ask::OpenBook { path, password } => {
                let file = PdfFile::open(&path, password.as_deref())?;
                let told = Told::Book {
                    pages: file.page_count(),
                    outline: file.outline(),
                };
                self.book = Some(file);
                plain(told)
            }
            Ask::Look { pages } => {
                let book = self.book.as_ref().context("chưa mở sách")?;
                let sizes = book.page_sizes();
                let looks = pages
                    .map(|p| {
                        let size = sizes.get(p as usize).context("trang không có")?;
                        // Trang hỏng thì coi như không biết kiểu chữ, phần còn lại của sách vẫn đọc được
                        let (text, styles) = book
                            .extract_styled(PageIx(p))
                            .map(|(e, styles)| (text_hash(&e.text), styles))
                            .unwrap_or_default();
                        Ok(Look {
                            text,
                            styles,
                            height: size.height,
                        })
                    })
                    .collect::<Outcome<_>>()?;
                plain(Told::Looks { looks })
            }
            Ask::LoadLayout {
                library,
                model,
                threads,
            } => {
                self.layout = Some(LayoutModel::load(&library, &model, threads)?);
                plain(Told::Done)
            }
            Ask::Layout { page } => {
                let book = self.book.as_ref().context("chưa mở sách")?;
                let model = self.layout.as_mut().context("chưa nạp model bố cục")?;
                let image = book.render(PageIx(page), PAGE_WIDTH)?;
                plain(Told::Layout {
                    layout: model.find(&image)?,
                })
            }
            Ask::LoadVoice {
                files,
                threads,
                card,
            } => {
                // Buông model cũ trước, để không có lúc nào giữ hai bản
                self.speaker = None;
                let speaker = Speaker::load(&files, threads)?;
                let device = speaker.device();
                ensure!(device.contains(&card), "gặp {device}, cần {card}");
                self.speaker = Some(speaker);
                plain(Told::Voice { device })
            }
            Ask::LoadEnglish { files, threads } => {
                self.english = Some(EnglishSpeaker::load(files, threads)?);
                plain(Told::Done)
            }
            Ask::Speak { words, voice } => {
                let words: Vec<&str> = words.iter().map(String::as_str).collect();
                let frames = match &mut self.english {
                    Some(english) => english.speak(&words, &voice)?,
                    None => self.speaker()?.speak(&words, &voice)?,
                };
                Ok((Told::Done, frames.to_bytes()))
            }
            Ask::Align { words } => {
                let words: Vec<&str> = words.iter().map(String::as_str).collect();
                let frames = Frames::from_bytes(blob)?;
                let marks = match &mut self.english {
                    Some(english) => english.align(&words, &frames)?,
                    None => self.speaker()?.align(&words, &frames)?,
                };
                plain(Told::Marks { marks })
            }
        }
    }

    fn speaker(&mut self) -> Outcome<&mut Speaker> {
        self.speaker.as_mut().context("chưa nạp giọng đọc")
    }
}

/// Cách chạy tiến trình con. App dùng [`Launch::this_exe`]; ví dụ và test thay bằng chương trình của nó.
#[derive(Clone, Debug)]
pub struct Launch {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// Nơi ghi stderr. `None`: dùng chung với app.
    pub log: Option<PathBuf>,
}

impl Launch {
    pub fn this_exe() -> io::Result<Self> {
        Ok(Self {
            program: std::env::current_exe()?,
            args: vec!["--audio-worker".into()],
            log: None,
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Fault {
    /// Tiến trình con vẫn sống và nói rõ lý do.
    #[error("{0}")]
    Refused(String),
    /// Sập, treo hoặc không chạy được: phải mở tiến trình khác.
    #[error("tiến trình nghe sách dừng: {0}")]
    Gone(String),
}

/// `None`: tiến trình con đã đóng ống ra.
type Reply = io::Result<Option<(Told, Vec<u8>)>>;

/// Một tiến trình con đang chạy. Bỏ đi là tắt nó.
pub struct Worker {
    child: Child,
    input: Option<BufWriter<ChildStdin>>,
    replies: flume::Receiver<Reply>,
}

impl Worker {
    pub fn start(launch: &Launch, priority: Priority) -> Result<Self, Fault> {
        let gone = |e: io::Error| Fault::Gone(e.to_string());
        let mut cmd = Command::new(&launch.program);
        cmd.args(&launch.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // Luồng tính toán xoay vòng chờ nhau lâu thì khi máy bận tốc độ tụt nhiều lần. Mức này gần như không
            // mất gì lúc rảnh (đo trên 4 nhân: rảnh 1,7 s, bận 4,0 s cho 4,5 s tiếng; mặc định bận quá 20 s).
            .env("GOMP_SPINCOUNT", "10000");
        if let Some(log) = &launch.log {
            let log = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(log)
                .map_err(gone)?;
            cmd.stderr(log);
        }
        let mut child = proc::spawn(cmd, priority).map_err(gone)?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(Fault::Gone("thiếu ống nối".into()));
        };
        let (tx, replies) = flume::unbounded();
        std::thread::Builder::new()
            .name("audio-worker-out".into())
            .spawn(move || {
                let mut output = BufReader::new(output);
                loop {
                    let got = read_frame(&mut output);
                    let end = !matches!(got, Ok(Some(_)));
                    if tx.send(got).is_err() || end {
                        break;
                    }
                }
            })
            .map_err(gone)?;
        Ok(Self {
            child,
            input: Some(BufWriter::new(input)),
            replies,
        })
    }

    pub fn ask(&mut self, ask: &Ask, blob: &[u8]) -> Result<(Told, Vec<u8>), Fault> {
        let gone = |e: String| Fault::Gone(e);
        let input = self.input.as_mut().ok_or_else(|| gone("đã đóng".into()))?;
        write_frame(input, ask, blob).map_err(|e| gone(e.to_string()))?;
        match self.replies.recv_timeout(PATIENCE) {
            Ok(Ok(Some((Told::Failed { why }, _)))) => Err(Fault::Refused(why)),
            Ok(Ok(Some(got))) => Ok(got),
            Ok(Ok(None)) => {
                let how = self.child.wait().map(|s| s.to_string());
                Err(gone(how.unwrap_or_default()))
            }
            Ok(Err(e)) => Err(gone(e.to_string())),
            Err(_) => Err(gone(format!("im quá {} giây", PATIENCE.as_secs()))),
        }
    }
}

/// Đầu bên này của một tiến trình con. Tách ra để test không cần tiến trình thật.
trait Hand: Send {
    fn ask(&mut self, ask: &Ask, blob: &[u8]) -> Result<(Told, Vec<u8>), Fault>;
}

impl Hand for Worker {
    fn ask(&mut self, ask: &Ask, blob: &[u8]) -> Result<(Told, Vec<u8>), Fault> {
        Worker::ask(self, ask, blob)
    }
}

type Open = Box<dyn FnMut() -> Result<Box<dyn Hand>, Fault> + Send>;

fn opens(launch: Launch) -> Open {
    Box::new(move || Ok(Box::new(Worker::start(&launch, Priority::Normal)?)))
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.input = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn odd(told: Told) -> anyhow::Error {
    anyhow!("câu trả lời lạc: {told:?}")
}

/// Đọc PDF và nhìn bố cục. Tách khỏi tiến trình con để test không cần model.
pub trait Eyes: Send {
    fn look(&mut self, pages: Range<u32>) -> Outcome<Vec<Look>>;
    fn layout(&mut self, page: u32) -> Outcome<Layout>;
}

/// Làm giọng.
pub trait Mouth: Send {
    fn speak(&mut self, words: &[&str], voice: &Voice) -> Outcome<Frames>;
    /// `voice`: giọng đã đọc `frames`. `None` khi không có model căn chữ.
    fn align(
        &mut self,
        words: &[&str],
        voice: &Voice,
        frames: &Frames,
    ) -> Outcome<Option<Vec<Mark>>>;
}

/// Model bố cục và thư viện chạy nó.
#[derive(Clone, Debug)]
pub struct LayoutFiles {
    pub library: PathBuf,
    pub model: PathBuf,
}

/// Mở tiến trình con khi cần, và mở lại khi nó sập.
struct Kept {
    open: Open,
    /// Hỏi những câu này ngay sau khi mở.
    warm: Vec<Ask>,
    worker: Option<Box<dyn Hand>>,
}

impl Kept {
    fn ask(&mut self, ask: &Ask, blob: &[u8]) -> Result<(Told, Vec<u8>), Fault> {
        if self.worker.is_none() {
            let mut worker = (self.open)()?;
            for ask in &self.warm {
                worker.ask(ask, &[])?;
            }
            self.worker = Some(worker);
        }
        let Some(worker) = &mut self.worker else {
            return Err(Fault::Gone("chưa mở".into()));
        };
        let got = worker.ask(ask, blob);
        if matches!(got, Err(Fault::Gone(_))) {
            self.worker = None;
        }
        got
    }

    /// Sập thì thử lại đúng một lần bằng tiến trình mới.
    fn insist(&mut self, ask: &Ask, blob: &[u8]) -> Outcome<(Told, Vec<u8>)> {
        match self.ask(ask, blob) {
            Err(Fault::Gone(why)) => {
                eprintln!("nghe sách: mở lại tiến trình con, vì {why}");
                Ok(self.ask(ask, blob)?)
            }
            got => Ok(got?),
        }
    }
}

pub struct RemoteEyes {
    kept: Kept,
    model: Option<LayoutFiles>,
    threads: usize,
}

impl RemoteEyes {
    pub fn new(
        launch: Launch,
        path: PathBuf,
        password: Option<String>,
        model: LayoutFiles,
        threads: usize,
    ) -> Self {
        Self {
            kept: Kept {
                open: opens(launch),
                warm: vec![Ask::OpenBook { path, password }],
                worker: None,
            },
            model: Some(model),
            threads,
        }
    }
}

impl Eyes for RemoteEyes {
    fn look(&mut self, pages: Range<u32>) -> Outcome<Vec<Look>> {
        match self.kept.insist(&Ask::Look { pages }, &[])?.0 {
            Told::Looks { looks } => Ok(looks),
            other => bail!(odd(other)),
        }
    }

    fn layout(&mut self, page: u32) -> Outcome<Layout> {
        if let Some(files) = self.model.take() {
            // Chỉ nạp model khi thật sự có trang phải nhìn. Tiến trình mở lại sẽ tự nạp
            let load = Ask::LoadLayout {
                library: files.library.clone(),
                model: files.model.clone(),
                threads: self.threads,
            };
            if let Err(e) = self.kept.insist(&load, &[]) {
                self.model = Some(files);
                return Err(e);
            }
            self.kept.warm.push(load);
        }
        match self.kept.insist(&Ask::Layout { page }, &[])?.0 {
            Told::Layout { layout } => Ok(layout),
            other => bail!(odd(other)),
        }
    }
}

/// Một card đồ họa để làm giọng.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub gpu: Gpu,
    /// Rỗng: không cần đúng card nào.
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Room {
    On(Card),
    /// Card đang hết chỗ: lát nữa hỏi lại.
    Later,
    /// Máy không có card nào đáng dùng.
    Never,
}

/// Nơi biết card nào dùng được. Được hỏi trên luồng làm giọng, nên chờ một chút cũng được.
pub trait Cards: Send {
    fn find(&mut self) -> Room;
    /// Hỏi trước mỗi câu khi đang ở trên card, nên phải nhanh. `false`: có việc khác vừa cần chỗ, tìm lại từ đầu.
    fn keep(&mut self) -> bool;
    /// Vừa phải bỏ card để về CPU.
    fn lost(&mut self, why: &str);
}

/// Đang chạy CPU vì card hết chỗ thì chừng này hỏi lại một lần: AI rảnh lâu sẽ trả VRAM.
const LOOK_EVERY: Duration = Duration::from_secs(60);
/// Phải bỏ card chừng này lần thì thôi hẳn, tới lần mở sách sau.
const MAX_LOST: u32 = 3;

pub struct RemoteMouth {
    kept: Kept,
    /// Tiến trình đọc tiếng Anh. Sách tiếng Anh thì chỉ có nó chạy, nên không nạp VieNeu và không đụng tới card.
    english: Option<Kept>,
    files: Files,
    threads: usize,
    /// `None`: chỉ dùng CPU.
    cards: Option<Box<dyn Cards>>,
    looked: Option<Instant>,
    lost: u32,
    /// Đang làm giọng trên card.
    on_card: bool,
}

impl RemoteMouth {
    /// `cards`: `None` thì chỉ chạy bằng CPU.
    pub fn new(
        launch: Launch,
        files: Files,
        english: Option<EnglishFiles>,
        threads: usize,
        cards: Option<Box<dyn Cards>>,
    ) -> Self {
        let kept = |files| Kept {
            open: opens(launch.clone()),
            warm: vec![Ask::LoadEnglish { files, threads }],
            worker: None,
        };
        let english = english.map(kept);
        Self {
            english,
            ..Self::with(opens(launch), files, threads, cards)
        }
    }

    fn with(open: Open, files: Files, threads: usize, cards: Option<Box<dyn Cards>>) -> Self {
        let mut mouth = Self {
            kept: Kept {
                open,
                warm: Vec::new(),
                worker: None,
            },
            english: None,
            files,
            threads,
            cards,
            looked: None,
            lost: 0,
            on_card: false,
        };
        mouth.run_on(None);
        mouth
    }

    fn run_on(&mut self, card: Option<Card>) {
        self.on_card = card.is_some();
        self.kept.worker = None;
        self.kept.warm = vec![Ask::LoadVoice {
            files: Files {
                gpu: card.as_ref().map(|c| c.gpu),
                ..self.files.clone()
            },
            threads: self.threads,
            card: card.map_or(String::new(), |c| c.name),
        }];
    }

    fn look(&mut self) {
        let Some(cards) = &mut self.cards else {
            return;
        };
        if self.on_card {
            if cards.keep() {
                return;
            }
            // Buông trước rồi mới đo, để chỗ của chính mình cũng tính là trống
            self.run_on(None);
            self.looked = None;
        }
        if self.looked.is_some_and(|at| at.elapsed() < LOOK_EVERY) {
            return;
        }
        let Some(cards) = &mut self.cards else {
            return;
        };
        let room = cards.find();
        self.looked = Some(Instant::now());
        match room {
            Room::On(card) => self.run_on(Some(card)),
            Room::Later => {}
            Room::Never => self.cards = None,
        }
    }

    fn ask(&mut self, voice: &Voice, ask: &Ask, blob: &[u8]) -> Outcome<(Told, Vec<u8>)> {
        if matches!(voice, Voice::English { .. }) {
            // Giọng chính đang rảnh mà AI cần chỗ thì trả card, đừng chờ tới câu tiếng Việt kế tiếp
            if self.on_card && self.cards.as_mut().is_some_and(|cards| !cards.keep()) {
                self.run_on(None);
                self.looked = None;
            }
            let english = self.english.as_mut().context("chưa có giọng tiếng Anh")?;
            return english.insist(ask, blob);
        }
        self.look();
        if !self.on_card {
            return self.kept.insist(ask, blob);
        }
        // Máy ngủ dậy là driver có thể bỏ mất card của tiến trình cũ: mở lại một lần rồi mới thôi
        let mut why = String::new();
        for _ in 0..2 {
            let since = Instant::now();
            match self.kept.ask(ask, blob) {
                // Căn chữ chạy bằng CPU: bị từ chối là do câu, không do card
                Err(e @ Fault::Refused(_))
                    if self.kept.worker.is_some() && matches!(ask, Ask::Align { .. }) =>
                {
                    return Err(e.into());
                }
                Err(e) => {
                    why = e.to_string();
                    eprintln!("nghe sách: card đồ họa không làm được: {why}");
                    self.kept.worker = None;
                    if since.elapsed() >= PATIENCE {
                        // Card treo: chờ thêm một lượt nữa cũng vậy
                        break;
                    }
                }
                got => return Ok(got?),
            }
        }
        self.run_on(None);
        // CPU cũng chịu thì là lỗi của câu: câu sau quay lại card ngay
        self.looked = None;
        let got = self.kept.insist(ask, blob)?;
        self.looked = Some(Instant::now());
        // CPU làm được câu mà card không làm được thì lỗi mới là của card
        self.lost += 1;
        if let Some(cards) = &mut self.cards {
            cards.lost(&why);
        }
        if self.lost >= MAX_LOST {
            self.cards = None;
        }
        Ok(got)
    }
}

fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| (*w).to_owned()).collect()
}

impl Mouth for RemoteMouth {
    fn speak(&mut self, words: &[&str], voice: &Voice) -> Outcome<Frames> {
        let ask = Ask::Speak {
            words: owned(words),
            voice: voice.clone(),
        };
        match self.ask(voice, &ask, &[])? {
            (Told::Done, blob) => Ok(Frames::from_bytes(&blob)?),
            (other, _) => bail!(odd(other)),
        }
    }

    fn align(
        &mut self,
        words: &[&str],
        voice: &Voice,
        frames: &Frames,
    ) -> Outcome<Option<Vec<Mark>>> {
        let ask = Ask::Align {
            words: owned(words),
        };
        match self.ask(voice, &ask, &frames.to_bytes())?.0 {
            Told::Marks { marks } => Ok(marks),
            other => bail!(odd(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip_and_damage_is_an_error() {
        let sent = Told::Marks {
            marks: Some(vec![Mark {
                first: 0,
                last: 2,
                start_ms: 40,
                end_ms: 900,
            }]),
        };
        let mut buf = Vec::new();
        write_frame(&mut buf, &sent, b"tieng").unwrap();
        write_frame(&mut buf, &Told::Done, &[]).unwrap();
        let mut input = buf.as_slice();
        assert_eq!(
            read_frame::<Told>(&mut input).unwrap(),
            Some((sent, b"tieng".to_vec()))
        );
        assert_eq!(
            read_frame::<Told>(&mut input).unwrap(),
            Some((Told::Done, Vec::new()))
        );
        assert_eq!(read_frame::<Told>(&mut input).unwrap(), None);
        for cut in 1..20 {
            assert!(read_frame::<Told>(&mut &buf[..cut]).is_err(), "cắt ở {cut}");
        }
        assert!(read_frame::<Told>(&mut &[255u8; 16][..]).is_err());
    }

    #[test]
    fn a_worker_that_dies_is_reported_not_waited_for() {
        let launch = |program: &str| Launch {
            program: program.into(),
            args: Vec::new(),
            log: None,
        };
        assert!(matches!(
            Worker::start(&launch("/khong/co"), Priority::Normal),
            Err(Fault::Gone(_))
        ));
        // Chương trình thoát ngay, không trả lời gì
        let exe = std::env::current_exe().unwrap();
        let mut worker = Worker::start(
            &Launch {
                args: vec!["--list".into(), "khong-co-test-nay".into()],
                ..launch(exe.to_str().unwrap())
            },
            Priority::Normal,
        )
        .unwrap();
        assert!(matches!(
            worker.ask(&Ask::Layout { page: 0 }, &[]),
            Err(Fault::Gone(_))
        ));
    }

    /// Card giả: `fails` là số lần liền nhau câu bị hỏng khi chạy trên card.
    #[derive(Default)]
    struct Desk {
        log: Vec<String>,
        fails: u32,
        /// Câu hỏng ở mọi nơi.
        bad: bool,
        rooms: Vec<Room>,
        /// AI vừa cần chỗ.
        crowded: bool,
    }

    type Shared = std::sync::Arc<std::sync::Mutex<Desk>>;

    struct FakeHand {
        desk: Shared,
        card: bool,
    }

    impl Hand for FakeHand {
        fn ask(&mut self, ask: &Ask, _: &[u8]) -> Result<(Told, Vec<u8>), Fault> {
            let mut desk = self.desk.lock().unwrap();
            match ask {
                Ask::LoadVoice { files, card, .. } => {
                    self.card = files.gpu.is_some();
                    desk.log.push(format!("nạp {card}"));
                    let device = card.clone();
                    Ok((Told::Voice { device }, Vec::new()))
                }
                Ask::LoadEnglish { .. } => {
                    desk.log.push("nạp tiếng Anh".into());
                    Ok((Told::Done, Vec::new()))
                }
                Ask::Align { .. } => Err(Fault::Refused("lệch số từ".into())),
                _ if desk.bad => Err(Fault::Refused("câu hỏng".into())),
                _ if self.card && desk.fails > 0 => {
                    desk.fails -= 1;
                    Err(Fault::Gone("mất card".into()))
                }
                _ => Ok((Told::Done, Frames::default().to_bytes())),
            }
        }
    }

    impl Cards for Shared {
        fn find(&mut self) -> Room {
            let mut desk = self.lock().unwrap();
            desk.log.push("tìm".into());
            desk.rooms.pop().unwrap_or(Room::Later)
        }

        fn keep(&mut self) -> bool {
            !std::mem::take(&mut self.lock().unwrap().crowded)
        }

        fn lost(&mut self, why: &str) {
            self.lock().unwrap().log.push(format!("bỏ: {why}"));
        }
    }

    fn opens_fake(desk: &Shared) -> Open {
        let desk = desk.clone();
        Box::new(move || {
            let desk = desk.clone();
            Ok(Box::new(FakeHand { desk, card: false }))
        })
    }

    fn mouth(fails: u32, bad: bool, room: Room) -> (RemoteMouth, Shared) {
        let desk = Shared::default();
        *desk.lock().unwrap() = Desk {
            fails,
            bad,
            rooms: vec![room],
            ..Desk::default()
        };
        let files = Files {
            library: PathBuf::new(),
            model: PathBuf::new(),
            dictionary: PathBuf::new(),
            aligner: None,
            gpu: None,
        };
        let open = opens_fake(&desk);
        let cards = Box::new(desk.clone());
        (RemoteMouth::with(open, files, 4, Some(cards)), desk)
    }

    fn nvidia() -> Room {
        Room::On(Card {
            gpu: "gpu1+cpu".parse().unwrap(),
            name: "NVIDIA".into(),
        })
    }

    #[test]
    fn an_english_book_never_loads_the_main_voice_or_takes_the_card() {
        let voice = Voice::English {
            file: "en".to_owned(),
        };
        let (mut m, desk) = mouth(0, false, nvidia());
        assert!(m.speak(&["hello"], &voice).is_err());
        let files = EnglishFiles {
            model: PathBuf::new(),
            tokenizer: PathBuf::new(),
            voices: PathBuf::new(),
            aligner: None,
        };
        m.english = Some(Kept {
            open: opens_fake(&desk),
            warm: vec![Ask::LoadEnglish { files, threads: 4 }],
            worker: None,
        });
        for _ in 0..2 {
            assert!(m.speak(&["hello"], &voice).is_ok());
        }
        assert_eq!(desk.lock().unwrap().log, ["nạp tiếng Anh"]);
        assert!(say(&mut m));
        let log = desk.lock().unwrap().log.join(", ");
        assert_eq!(log, "nạp tiếng Anh, tìm, nạp NVIDIA");
        // AI cần chỗ giữa một đoạn tiếng Anh dài: trả card ngay
        desk.lock().unwrap().crowded = true;
        assert!(m.speak(&["hello"], &voice).is_ok());
        assert!(!m.on_card && m.kept.worker.is_none());
    }

    fn viet() -> Voice {
        Voice::Viet {
            codes: String::new(),
            speaker: String::new(),
        }
    }

    fn say(mouth: &mut RemoteMouth) -> bool {
        mouth.speak(&["chào"], &viet()).is_ok()
    }

    fn took(desk: &Shared) -> Vec<String> {
        std::mem::take(&mut desk.lock().unwrap().log)
    }

    #[test]
    fn a_card_that_fails_twice_gives_the_sentence_to_the_cpu() {
        let (mut m, desk) = mouth(1, false, nvidia());
        assert!(say(&mut m) && say(&mut m));
        assert_eq!(took(&desk), ["tìm", "nạp NVIDIA", "nạp NVIDIA"]);
        // Căn chữ không được thì không phải lỗi của card
        assert!(m.align(&["chào"], &viet(), &Frames::default()).is_err());
        assert_eq!(took(&desk), [""; 0]);
        desk.lock().unwrap().fails = 2;
        assert!(say(&mut m) && say(&mut m));
        let lost = "bỏ: tiến trình nghe sách dừng: mất card";
        assert_eq!(took(&desk), ["nạp NVIDIA", "nạp ", lost]);
    }

    #[test]
    fn a_broken_sentence_is_not_blamed_on_the_card() {
        let (mut m, desk) = mouth(0, true, nvidia());
        assert!(!say(&mut m));
        assert_eq!(took(&desk), ["tìm", "nạp NVIDIA", "nạp NVIDIA", "nạp "]);
        assert_eq!(m.lost, 0);
        let mut good = desk.lock().unwrap();
        (good.bad, good.rooms) = (false, vec![nvidia()]);
        drop(good);
        assert!(say(&mut m));
        assert_eq!(took(&desk), ["tìm", "nạp NVIDIA"]);
    }

    #[test]
    fn a_full_card_is_asked_again_later_and_a_missing_one_never() {
        let (mut m, desk) = mouth(0, false, Room::Later);
        assert!(say(&mut m) && say(&mut m));
        assert_eq!(took(&desk), ["tìm", "nạp "]);
        // Tới hẹn và AI đã trả chỗ
        m.looked = None;
        desk.lock().unwrap().rooms = vec![nvidia()];
        assert!(say(&mut m));
        assert_eq!(took(&desk), ["tìm", "nạp NVIDIA"]);

        // AI vừa được bật lại và cần hết chỗ còn trống
        desk.lock().unwrap().crowded = true;
        assert!(say(&mut m));
        assert_eq!(took(&desk), ["tìm", "nạp "]);

        let (mut m, desk) = mouth(0, false, Room::Never);
        assert!(say(&mut m));
        m.looked = None;
        assert!(say(&mut m));
        assert_eq!(took(&desk), ["tìm", "nạp "]);
    }
}
