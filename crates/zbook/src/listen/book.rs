//! Mở một cuốn sách để nghe: chữ từ kho, bố cục và giọng từ hai tiến trình con.

use crate::library::covers::{hex, unchanged};
use anyhow::{Context as _, Result, ensure};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};
use zbook_audio::narrator::Narrator;
use zbook_audio::player::Player;
use zbook_audio::shelf::Shelf;
use zbook_audio::studio::{PageText, Reader, Studio};
use zbook_audio::voice::{Cast, EnglishFiles, Files};
use zbook_audio::worker::{Cards, Launch, LayoutFiles, RemoteEyes, RemoteMouth};
use zbook_core::{DocId, PageIx};
use zbook_pdf::OutlineItem;
use zbook_store::{Store, doc, page};
use zbook_ui::listen::{Command, Exporting, Phase, Talk, View};
use zbook_ui::strings;

/// Sách vừa thêm thì chữ còn đang được trích, thường xong trong vài giây.
const TEXT_WITHIN: Duration = Duration::from_secs(60);
const LOOK_AGAIN: Duration = Duration::from_millis(300);

/// Mọi thứ cần để mở sách, chụp lại lúc bấm.
pub struct Plan {
    pub store: Store,
    pub doc: DocId,
    pub password: Option<String>,
    /// Thư mục giữ tiếng đã tạo.
    pub audio_dir: PathBuf,
    pub launch: Launch,
    pub voice_files: Files,
    /// `None`: chưa tải gói tiếng Anh, giọng chính đọc hết.
    pub english_files: Option<EnglishFiles>,
    pub layout_files: LayoutFiles,
    pub cast: Cast,
    pub threads: usize,
    pub cards: Option<Box<dyn Cards>>,
    pub rate: f64,
}

/// Tệp giữ tiếng đã tạo của một cuốn, theo nội dung PDF: chuyển chỗ hay đổi tên file thì tiếng vẫn còn.
pub fn shelf_path(dir: &Path, hash: &[u8]) -> PathBuf {
    dir.join(format!("{}.db", hex(hash)))
}

struct Text {
    path: PathBuf,
    hash: Vec<u8>,
    pages: Vec<PageText>,
    outline: Vec<OutlineItem>,
    /// Trang quét còn chờ nhận dạng chữ.
    waiting: u32,
}

fn read(store: &Store, id: DocId) -> Result<Text> {
    let since = Instant::now();
    let counts = loop {
        let counts = store.read(move |c| page::counts(c, id)).recv()?;
        let left = counts.pending > 0 || counts.need_ocr + counts.ready + counts.failed == 0;
        if !left || since.elapsed() > TEXT_WITHIN {
            break counts;
        }
        std::thread::sleep(LOOK_AGAIN);
    };
    let waiting = counts.pending + counts.need_ocr;
    ensure!(
        counts.ready > 0 || waiting == 0,
        strings::listen_ocr(waiting)
    );
    ensure!(counts.ready > 0, strings::LISTEN_NO_TEXT);
    let read = store.read(move |c| {
        let Some(doc) = doc::get(c, id)? else {
            return Ok(None);
        };
        let total = doc.page_count.unwrap_or(0);
        let mut pages = Vec::with_capacity(total as usize);
        for p in 0..total {
            let found = page::text_and_geom(c, id, PageIx(p))?;
            pages.push(
                found.map_or_else(PageText::default, |(text, geom)| PageText {
                    text: text.text,
                    geom,
                }),
            );
        }
        let hash = doc.hash.0.to_vec();
        Ok(Some((
            hash,
            pages,
            page::outline(c, id)?,
            doc::paths(c, id)?,
        )))
    });
    let (hash, pages, outline, paths) = read.recv()?.context(strings::LISTEN_NO_FILE)?;
    let outline = outline.and_then(|json| serde_json::from_str(&json).ok());
    Ok(Text {
        path: unchanged(paths).context(strings::LISTEN_NO_FILE)?,
        hash,
        pages,
        outline: outline.unwrap_or_default(),
        waiting,
    })
}

/// Một cuốn đang mở.
pub struct Book {
    narrator: Result<Narrator, String>,
    changed: flume::Receiver<()>,
    ping: flume::Sender<()>,
    waiting: Arc<AtomicU32>,
    /// Vì sao lần xuất vừa rồi bị từ chối.
    refused: Mutex<Option<String>>,
}

impl Book {
    pub fn open(plan: Plan) -> Self {
        let waiting = Arc::new(AtomicU32::new(0));
        let narrator = start(plan, waiting.clone()).map_err(|e| format!("{e:#}"));
        let (ping, own) = flume::bounded(1);
        let changed = narrator.as_ref().map_or(own.clone(), |n| n.changed.clone());
        // Hỏng ngay từ đầu thì không ai báo gì nữa: tự báo một lần để giao diện đọc lý do
        let ping = match &narrator {
            Ok(n) => n.ping(),
            Err(_) => ping,
        };
        let _ = ping.try_send(());
        Self {
            narrator,
            changed,
            ping,
            waiting,
            refused: Mutex::default(),
        }
    }

    pub fn trace(&self) -> Option<Weak<dyn Send + Sync>> {
        self.narrator.as_ref().ok().map(Narrator::trace)
    }

    fn refuse(&self, why: Option<String>) {
        *self.refused.lock().unwrap_or_else(PoisonError::into_inner) = why;
        let _ = self.ping.try_send(());
    }
}

fn start(plan: Plan, waiting: Arc<AtomicU32>) -> Result<Narrator> {
    let rate = plan.rate;
    let open = move |progress: &mut dyn FnMut(u32, u32)| {
        let text = read(&plan.store, plan.doc)?;
        waiting.store(text.waiting, Ordering::Relaxed);
        let launch = plan.launch;
        let eyes = RemoteEyes::new(
            launch.clone(),
            text.path,
            plan.password,
            plan.layout_files,
            plan.threads,
        );
        let aligns = plan.voice_files.aligner.is_some();
        let english = plan.english_files.is_some();
        let mouth = RemoteMouth::new(
            launch,
            plan.voice_files,
            plan.english_files,
            plan.threads,
            plan.cards,
        );
        Studio::open(
            &text.pages,
            &text.outline,
            Shelf::open(&shelf_path(&plan.audio_dir, &text.hash))?,
            Box::new(eyes),
            Reader {
                mouth: Box::new(mouth),
                cast: plan.cast,
                english,
                aligns,
            },
            progress,
        )
    };
    Narrator::start(open, Box::new(Player::start(rate)?), rate)
}

impl Talk for Book {
    fn send(&self, command: Command) {
        let Ok(narrator) = &self.narrator else {
            return;
        };
        if let Command::Export(_) = &command {
            // Xuất lúc này thì file thiếu trang mà không ai biết
            let left = self.waiting.load(Ordering::Relaxed);
            let why = (left > 0).then(|| strings::export_ocr(left));
            let stop = why.is_some();
            self.refuse(why);
            if stop {
                return;
            }
        }
        narrator.send(command);
    }

    fn view(&self) -> View {
        let mut view = match &self.narrator {
            Ok(narrator) => narrator.view(),
            Err(why) => View {
                phase: Phase::Fault(why.clone()),
                dead: true,
                ..View::default()
            },
        };
        let refused = self.refused.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(why) = &*refused {
            view.export = Some(Exporting::Failed(why.clone()));
        }
        view
    }

    fn changes(&self) -> flume::Receiver<()> {
        self.changed.clone()
    }
}
