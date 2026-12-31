//! Nghe sách trong app: gói giọng đã tải, giọng đang chọn, và các cuốn đang mở (`docs/11-nghe-sach.md`).

mod bench;
mod book;
mod card;
mod config;
mod kits;
mod sample;

pub use bench::bench;
pub use kits::Site;

use crate::library::Backend;
use crate::library::covers::{png, unchanged};
use crate::log::Log;
use crate::pdf::Pdfium;
use anyhow::{Result, bail};
use book::{Book, Plan, shelf_path};
use config::Config;
use gpui::{App, AppContext, Task};
use kits::Kits;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};
use zbook_audio::kit;
use zbook_audio::shelf::Shelf;
use zbook_audio::voice::{EnglishFiles, Files, Gpu};
use zbook_audio::worker::{Cards, Launch, LayoutFiles, RemoteMouth};
use zbook_core::DocId;
use zbook_pdf::runtime::{Found, locate};
use zbook_platform::dirs::Dirs;
use zbook_store::doc;
use zbook_ui::listen::{Kit, ListenService, Paint, Talk, VoiceInfo, VoiceState, any_reader, cast};
use zbook_ui::strings;

/// Trỏ tới thư viện hoặc file model khác, để thử.
const VOICE_LIB: (&str, &str) = ("ZBOOK_AUDIOCPP", "audiocpp");
const LAYOUT_LIB: (&str, &str) = ("ZBOOK_ONNXRUNTIME", "onnxruntime");
const VOICE_ENV: [&str; 3] = ["ZBOOK_VOICE_MODEL", "ZBOOK_SEA_G2P", "ZBOOK_LAYOUT_MODEL"];
const WORDS_ENV: &str = "ZBOOK_ALIGNER";
/// Thư mục chứa đủ các file của gói tiếng Anh, theo tên trong [`kit`].
const ENGLISH_ENV: &str = "ZBOOK_ENGLISH";
/// "cpu", hoặc một card như "gpu0" hay "gpu1+cpu". Không đặt thì app tự chọn (`card.rs`).
const DEVICE_ENV: &str = "ZBOOK_VOICE_DEVICE";

/// Chờ các luồng buông file chừng này rồi mới xóa. Câu đang tạo dở phải xong đã.
const LET_GO: Duration = Duration::from_secs(30);
/// Bìa file xuất: app sách nói hiện nó to gần hết màn hình điện thoại.
const COVER_WIDTH: u32 = 800;
const COVER_TALLEST: f32 = 3.0;

struct Libraries {
    voice: PathBuf,
    layout: PathBuf,
}

#[derive(Default)]
struct Sampling {
    say: Option<flume::Sender<sample::Say>>,
    /// Luồng đang chạy có giọng tiếng Anh. Gói có thể vừa tải xong sau khi nó mở.
    english: bool,
    playing: Option<String>,
    problem: Option<String>,
}

struct Inner {
    log: Arc<Log>,
    data: PathBuf,
    config_dir: PathBuf,
    /// `None`: bản cài thiếu thư viện.
    libraries: Option<Libraries>,
    launch: Launch,
    site: Site,
    config: Mutex<Config>,
    /// Bản đã ghi ra đĩa. Khóa riêng để luồng giao diện không phải chờ đĩa.
    saved: Mutex<Option<Config>>,
    kits: Mutex<Kits>,
    sampling: Mutex<Sampling>,
    /// Các cuốn còn giữ file, kể cả cuốn vừa đóng.
    open: Mutex<Vec<(DocId, Weak<dyn Send + Sync>)>>,
    running: Mutex<card::Running>,
    /// VRAM (MiB) AI sắp cần.
    vram_to_come: OnceLock<Box<dyn Fn() -> u64 + Send + Sync>>,
    tell: flume::Sender<()>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn env(name: &str) -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os(name)?);
    path.is_file().then_some(path)
}

fn library((env, name): (&str, &str)) -> Found {
    use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
    locate(env, name, &format!("{DLL_PREFIX}{name}{DLL_SUFFIX}"))
}

/// Nhân thật, không tính luồng ảo: hai luồng chung một nhân chỉ tranh nhau.
fn threads() -> usize {
    match std::thread::available_parallelism().map_or(4, |n| n.get()) {
        n @ ..=4 => n,
        n => (n / 2).clamp(4, 6),
    }
}

/// `voices`: thư mục có đủ gói tiếng Anh. `aligner`: thư viện và model căn chữ.
fn english_files(voices: PathBuf, aligner: Option<(PathBuf, PathBuf)>) -> EnglishFiles {
    EnglishFiles {
        model: voices.join(kit::ENGLISH.file),
        tokenizer: voices.join(kit::ENGLISH_TOKENS.file),
        voices,
        aligner,
    }
}

impl Inner {
    fn changed(&self) {
        // Đầy là đã có tin chưa đọc: nơi nghe sẽ đọc trạng thái mới nhất
        let _ = self.tell.try_send(());
    }

    fn kits(&self) -> MutexGuard<'_, Kits> {
        lock(&self.kits)
    }

    fn audio_dir(&self) -> PathBuf {
        self.data.join("audio")
    }

    fn part(&self, part: &kit::Part) -> PathBuf {
        self.kit_dir().join(part.file)
    }

    /// Thư viện và file của gói giọng, khi đã có đủ.
    fn files(&self) -> Option<(Files, LayoutFiles)> {
        let libraries = self.libraries.as_ref()?;
        let kits = self.kits();
        let own = VOICE_ENV.map(env);
        if !kits.ready.contains(&Kit::Voice) && own.iter().any(Option::is_none) {
            return None;
        }
        let [model, dictionary, layout] = own;
        let words = kits.ready.contains(&Kit::Words);
        let words = words.then(|| self.part(&kit::ALIGNER));
        let voice = Files {
            library: libraries.voice.clone(),
            model: model.unwrap_or_else(|| self.part(&kit::SPEAKER)),
            dictionary: dictionary.unwrap_or_else(|| self.part(&kit::DICTIONARY)),
            aligner: env(WORDS_ENV).or(words),
            gpu: None,
        };
        let layout = LayoutFiles {
            library: libraries.layout.clone(),
            model: layout.unwrap_or_else(|| self.part(&kit::LAYOUT)),
        };
        Some((voice, layout))
    }

    /// Nơi có đủ gói tiếng Anh.
    fn english_dir(&self) -> Option<PathBuf> {
        let own = std::env::var_os(ENGLISH_ENV).map(PathBuf::from);
        let ready = self.kits().ready.contains(&Kit::English);
        own.or_else(|| ready.then(|| self.kit_dir()))
    }

    /// `voice`: các file của giọng chính.
    fn english_files(&self, voice: &Files) -> Option<EnglishFiles> {
        let voices = self.english_dir()?;
        let aligner = voice.aligner.clone();
        let aligner = aligner.map(|model| (voice.library.clone(), model));
        Some(english_files(voices, aligner))
    }

    /// Nơi chọn card cho một miệng mới. `None`: chỉ dùng CPU.
    fn cards(self: &Arc<Self>) -> Option<Box<dyn Cards>> {
        match std::env::var(DEVICE_ENV) {
            Ok(device) => {
                let gpu: Gpu = device.parse().ok()?;
                Some(Box::new(card::Fixed(gpu)))
            }
            Err(_) => Some(Box::new(card::Finder::new(self.clone()))),
        }
    }

    fn info(&self) -> VoiceInfo {
        let files = self.files();
        let state = match (&self.libraries, &files) {
            (None, _) => VoiceState::NoRuntime,
            (_, None) => VoiceState::NoVoice,
            _ => VoiceState::Ready,
        };
        let config = lock(&self.config).clone();
        let sampling = lock(&self.sampling);
        VoiceInfo {
            state,
            words: files.is_some_and(|(voice, _)| voice.aligner.is_some()),
            english: self.english_dir().is_some(),
            downloads: self.kits().list.clone(),
            reader: config.reader,
            english_reader: config.english_reader,
            rate: config.rate,
            paint: config.paint,
            runs: lock(&self.running).0.clone(),
            sample: sampling.playing.clone(),
            problem: sampling.problem.clone(),
        }
    }

    fn save(&self) {
        let mut saved = lock(&self.saved);
        let config = lock(&self.config).clone();
        if saved.as_ref() == Some(&config) {
            return;
        }
        match config.write(&self.config_dir) {
            Ok(()) => *saved = Some(config),
            Err(e) => self.log.line(&format!("ghi cài đặt giọng đọc: {e:#}")),
        }
    }

    /// Chờ các cuốn vừa đóng buông file của chúng ra. `None`: mọi cuốn, và cả tiến trình đọc thử.
    fn wait_gone(&self, doc: Option<DocId>) {
        if doc.is_none() {
            lock(&self.sampling).say = None;
        }
        let since = Instant::now();
        loop {
            let mut open = lock(&self.open);
            open.retain(|(_, trace)| trace.strong_count() > 0);
            let held = open.iter().any(|(d, _)| doc.is_none_or(|doc| doc == *d));
            drop(open);
            if !held || since.elapsed() > LET_GO {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn sample(self: &Arc<Self>, id: &str) {
        let Some((files, _)) = self.files() else {
            return;
        };
        let english = self.english_files(&files);
        let mut sampling = lock(&self.sampling);
        if any_reader(id).is_english() && !sampling.english {
            sampling.say = None;
        }
        (sampling.playing, sampling.problem) = (Some(id.to_owned()), None);
        let mut say = sample::Say::Read(id.to_owned());
        if let Some(to) = &sampling.say {
            match to.send(say) {
                Ok(()) => return,
                // Luồng cũ đã nghỉ: gửi lại cho luồng mới
                Err(flume::SendError(back)) => say = back,
            }
        }
        let (to, inbox) = flume::unbounded();
        let _ = to.send(say);
        (sampling.say, sampling.english) = (Some(to), english.is_some());
        drop(sampling);
        let (inner, launch) = (self.clone(), self.launch.clone());
        let tell: sample::Tell = Box::new(move |playing, problem| {
            let mut sampling = lock(&inner.sampling);
            sampling.playing = playing.map(ToOwned::to_owned);
            if let Some(why) = problem {
                inner.log.line(&format!("đọc thử: {why}"));
                sampling.problem = Some(strings::sample_failed(&why));
            }
            drop(sampling);
            inner.changed();
        });
        // Đọc thử không cần mốc từng từ
        let files = Files {
            aligner: None,
            ..files
        };
        let cards = self.cards();
        let run = move || {
            let mouth = || RemoteMouth::new(launch, files, english, threads(), cards);
            sample::run(&inbox, mouth, &tell);
        };
        let thread = std::thread::Builder::new().name("voice-sample".into());
        if let Err(e) = thread.spawn(run) {
            self.log.line(&format!("đọc thử: {e}"));
        }
    }
}

pub struct StoreListen {
    inner: Arc<Inner>,
    backend: Arc<Backend>,
    pdf: Rc<Pdfium>,
    changes: RefCell<Option<flume::Receiver<()>>>,
}

/// Một sách không mở được ngay từ đầu vẫn trả về được: [`Talk::view`] nói vì sao.
fn no_voice() -> Files {
    Files {
        library: PathBuf::new(),
        model: PathBuf::new(),
        dictionary: PathBuf::new(),
        aligner: None,
        gpu: None,
    }
}

impl StoreListen {
    pub fn start(
        backend: Arc<Backend>,
        pdf: Rc<Pdfium>,
        dirs: &Dirs,
        log: Arc<Log>,
        site: Site,
    ) -> Result<Self> {
        let find = |which: (&str, &str)| match library(which) {
            Found::At(path) => Some(path),
            Found::BadOverride(path) => {
                log.line(&format!("{}: không có {}", which.0, path.display()));
                None
            }
            Found::Nowhere => None,
        };
        let libraries = find(VOICE_LIB).zip(find(LAYOUT_LIB));
        let logs = dirs.data.join("logs");
        let launch = Launch {
            log: std::fs::create_dir_all(&logs)
                .is_ok()
                .then(|| logs.join("audio-worker.log")),
            ..Launch::this_exe()?
        };
        if let Some(old) = &launch.log {
            // Chỉ giữ nhật ký của lần chạy này
            let _ = std::fs::remove_file(old);
        }
        let config = Config::read(&dirs.config, &log);
        let (tell, changes) = flume::bounded(1);
        let inner = Arc::new(Inner {
            log,
            data: dirs.data.clone(),
            config_dir: dirs.config.clone(),
            libraries: libraries.map(|(voice, layout)| Libraries { voice, layout }),
            launch,
            site,
            saved: Mutex::new(Some(config.clone())),
            config: Mutex::new(config),
            kits: Mutex::default(),
            sampling: Mutex::default(),
            open: Mutex::default(),
            running: Mutex::default(),
            vram_to_come: OnceLock::new(),
            tell,
        });
        inner.look_for_kits();
        Ok(Self {
            inner,
            backend,
            pdf,
            changes: RefCell::new(Some(changes)),
        })
    }

    /// Dùng chung card với AI: hỏi `vram_to_come` (MiB) trước khi chiếm chỗ.
    pub fn share_card(&self, vram_to_come: impl Fn() -> u64 + Send + Sync + 'static) {
        let _ = self.inner.vram_to_come.set(Box::new(vram_to_come));
    }

    /// Dừng tải và ghi nốt cài đặt. Gọi trước khi đóng kho.
    pub fn close(&self) {
        self.inner.stop_kits();
        lock(&self.inner.sampling).say = None;
        self.inner.save();
    }

    fn change(&self, change: impl FnOnce(&mut Config)) {
        change(&mut lock(&self.inner.config));
        let inner = self.inner.clone();
        let thread = std::thread::Builder::new().name("listen-save".into());
        if let Err(e) = thread.spawn(move || inner.save()) {
            self.inner.log.line(&format!("ghi cài đặt giọng đọc: {e}"));
        }
        self.inner.changed();
    }

    /// Tệp tiếng của một cuốn, hoặc của mọi cuốn.
    async fn shelves(inner: &Inner, backend: &Backend, doc: Option<DocId>) -> Result<Vec<PathBuf>> {
        let dir = inner.audio_dir();
        if let Some(id) = doc {
            let found = backend.store().read(move |c| doc::get(c, id)).await?;
            return Ok(found.iter().map(|d| shelf_path(&dir, &d.hash.0)).collect());
        }
        let Ok(files) = std::fs::read_dir(&dir) else {
            return Ok(Vec::new());
        };
        let files = files.filter_map(|f| Some(f.ok()?.path()));
        Ok(files
            .filter(|p| p.extension().is_some_and(|e| e == "db"))
            .collect())
    }
}

impl ListenService for StoreListen {
    fn info(&self) -> VoiceInfo {
        self.inner.info()
    }

    fn changes(&self) -> Option<flume::Receiver<()>> {
        self.changes.borrow_mut().take()
    }

    fn open(&self, doc: DocId) -> Arc<dyn Talk + Send + Sync> {
        let inner = &self.inner;
        let config = lock(&inner.config).clone();
        let (voice_files, layout_files) = inner.files().unwrap_or_else(|| {
            let layout = LayoutFiles {
                library: PathBuf::new(),
                model: PathBuf::new(),
            };
            (no_voice(), layout)
        });
        let english_files = inner.english_files(&voice_files);
        let book = Book::open(Plan {
            store: self.backend.store().clone(),
            doc,
            password: self.pdf.password(doc),
            audio_dir: inner.audio_dir(),
            launch: inner.launch.clone(),
            voice_files,
            english_files,
            layout_files,
            cast: cast(&config.reader, &config.english_reader),
            threads: threads(),
            cards: inner.cards(),
            rate: config.rate,
        });
        if let Some(trace) = book.trace() {
            lock(&inner.open).push((doc, trace));
        }
        Arc::new(book)
    }

    fn download(&self, kit: Kit) {
        self.inner.download(kit);
    }

    fn pause_download(&self) {
        self.inner.pause_download();
    }

    fn drop_download(&self, kit: Kit) {
        self.inner.drop_download(kit);
    }

    fn remove(&self, kit: Kit, cx: &App) -> Task<Result<()>> {
        let done = self.inner.remove_kit(kit);
        cx.background_spawn(async move { Ok(done.recv_async().await??) })
    }

    fn set_reader(&self, id: &str) {
        let reader = any_reader(id);
        self.change(|c| match reader.is_english() {
            true => c.english_reader = reader.id.clone(),
            false => c.reader = reader.id.clone(),
        });
    }

    fn set_rate(&self, rate: f64) {
        self.change(|c| c.rate = rate);
    }

    fn set_paint(&self, paint: Paint) {
        self.change(|c| c.paint = paint);
    }

    fn sample(&self, id: Option<&str>) {
        match id {
            Some(id) => self.inner.sample(id),
            None => {
                let mut sampling = lock(&self.inner.sampling);
                sampling.playing = None;
                if let Some(say) = &sampling.say {
                    let _ = say.send(sample::Say::Stop);
                }
            }
        }
        self.inner.changed();
    }

    fn set_hungry(&self, on: bool) {
        self.backend.set_voice_busy(on);
    }

    fn cover(&self, id: DocId, cx: &App) -> Task<Option<Vec<u8>>> {
        let read = self.backend.store().read(move |c| doc::paths(c, id));
        let (pdf, log) = (self.pdf.clone(), self.inner.log.clone());
        cx.spawn(async move |cx| {
            let find = async move { Ok::<_, anyhow::Error>(unchanged(read.await?)) };
            let made: Result<_> = async {
                let Some(path) = cx.background_spawn(find).await? else {
                    return Ok(None);
                };
                let drawn = pdf.first_page(id, path, COVER_WIDTH, COVER_TALLEST).await?;
                let encoded =
                    cx.background_spawn(async move { drawn.map(|d| png(&d)).transpose() });
                encoded.await
            }
            .await;
            made.unwrap_or_else(|e| {
                log.line(&format!("bìa sách nói: {e:#}"));
                None
            })
        })
    }

    fn space(&self, doc: Option<DocId>, cx: &App) -> Task<u64> {
        let (inner, backend) = (self.inner.clone(), self.backend.clone());
        cx.background_spawn(async move {
            let shelves = Self::shelves(&inner, &backend, doc).await;
            let size = |path: PathBuf| std::fs::metadata(path).map_or(0, |m| m.len());
            (shelves.unwrap_or_default().into_iter())
                .flat_map(|db| [db.with_extension("db-wal"), db])
                .map(size)
                .sum()
        })
    }

    fn clear(&self, doc: Option<DocId>, cx: &App) -> Task<Result<()>> {
        let (inner, backend) = (self.inner.clone(), self.backend.clone());
        let (tell, done) = flume::bounded(1);
        // Chờ câu đang tạo dở có thể mất nhiều giây: không chiếm luồng nền chung của giao diện
        let run = move || {
            let clear = || {
                inner.wait_gone(doc);
                let shelves = gpui::block_on(Self::shelves(&inner, &backend, doc))?;
                shelves.iter().try_for_each(|path| Shelf::remove(path))
            };
            let _ = tell.send(clear());
        };
        let started = std::thread::Builder::new()
            .name("listen-clear".into())
            .spawn(run);
        cx.background_spawn(async move {
            if let Err(e) = started {
                bail!(e);
            }
            done.recv_async().await?
        })
    }
}
