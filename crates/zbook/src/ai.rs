//! AI trong app: tìm `llama-server` và model đã chọn, nối [`Tutor`] với kho (07 mục 9).

mod around;
mod config;
pub(crate) mod downloads;
mod section;
mod source;

pub use downloads::Site;

use crate::library::Backend;
use crate::library::quotes::capture;
use crate::log::Log;
use anyhow::{Context, Result};
use config::{Chosen, Config};
use downloads::Downloads;
use gpui::{App, Task};
use source::StoreSource;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::runtime::{Builder, Handle};
use zbook_ai::backend::LlmBackend;
use zbook_ai::model::{ModelProfile, identify_file};
use zbook_ai::retrieve::PassageSource;
use zbook_ai::server::{
    Limits, LlamaServer, LoadedModel, Remembered, ServerConfig, ServerState, ServerStatus,
};
use zbook_ai::tutor::{OutlineItem, SummaryTarget, Tutor};
use zbook_core::anchor::TextPos;
use zbook_core::gate::{Passage, PassageSet, SourceRef};
use zbook_core::text::lines::join_lines;
use zbook_core::{DocId, PageIx, ProjectId};
use zbook_pdf::runtime::{Found, locate};
use zbook_store::{Connection, doc, now_ms, page, progress, turn};
use zbook_ui::ai::{AiInfo, AiService, AiState, ModelFile, Section, Selected, Speed, TurnLog};
use zbook_ui::strings;

/// Trỏ tới `llama-server` khác, để thử.
const SERVER_ENV: &str = "ZBOOK_LLAMA_SERVER";
const SERVER: &str = if cfg!(windows) {
    "llama-server.exe"
} else {
    "llama-server"
};

/// Chờ tiến trình AI thoát chừng này rồi mới xóa file của nó.
const STOP_WITHIN: Duration = Duration::from_secs(10);

/// Để cửa sổ và trang đang đọc hiện trước, rồi mới đọc vài GB từ cùng ổ đĩa.
const WARM_AFTER: Duration = Duration::from_secs(2);

fn find_server() -> Found {
    locate(SERVER_ENV, "llama", SERVER)
}

/// `llama-server` của app, nếu bản cài có.
pub(crate) fn server_binary() -> Option<PathBuf> {
    match find_server() {
        Found::At(path) => Some(path),
        _ => None,
    }
}

struct State {
    config: Config,
    /// Cửa sổ đang được dùng.
    active: bool,
    model: Option<&'static ModelProfile>,
    /// Lần chọn file mới nhất; lần cũ kiểm xong sau thì bỏ.
    turn: u64,
    /// File đang được kiểm.
    checking: Option<PathBuf>,
    tutor: Tutor,
    /// `id` của các file trong `config.files` còn nguyên trên máy.
    ready: Vec<String>,
    downloads: Downloads,
}

impl State {
    /// File vừa kiểm xong, để lần sau dùng ngay.
    fn keep(&mut self, chosen: Chosen) {
        if !self.ready.contains(&chosen.id) {
            self.ready.push(chosen.id.clone());
        }
        // Một chỗ chỉ có một file: model từng nằm ở đó đã bị ghi đè
        let files = &mut self.config.files;
        files.retain(|_, file| file.path != chosen.path);
        files.insert(chosen.id.clone(), chosen);
        self.ready.retain(|id| self.config.files.contains_key(id));
    }

    fn forget(&mut self, id: &str) {
        self.ready.retain(|ready| ready != id);
        self.config.files.remove(id);
    }
}

struct Inner {
    backend: Arc<Backend>,
    log: Arc<Log>,
    dir: PathBuf,
    models_dir: PathBuf,
    site: Site,
    server: Arc<LlamaServer>,
    has_runtime: bool,
    net: Handle,
    state: Mutex<State>,
    tell: flume::Sender<()>,
}

pub struct StoreAi {
    inner: Arc<Inner>,
    changes: RefCell<Option<flume::Receiver<()>>>,
    net: Net,
}

/// Luồng `net`: mọi kết nối tới `llama-server` và việc trông tiến trình của nó.
struct Net {
    handle: Handle,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Net {
    fn start() -> Result<Self> {
        let runtime = Builder::new_current_thread().enable_all().build()?;
        let handle = runtime.handle().clone();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let run = move || {
            let _ = runtime.block_on(stopped);
        };
        let thread = std::thread::Builder::new().name("net".into()).spawn(run)?;
        Ok(Self {
            handle,
            stop: Some(stop),
            thread: Some(thread),
        })
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn file(profile: &ModelProfile, chosen: &Chosen) -> ModelFile {
    ModelFile {
        id: profile.id.clone(),
        name: profile.name.clone(),
        path: chosen.path.clone(),
    }
}

fn tutor(server: &Arc<LlamaServer>, model: Option<&ModelProfile>) -> Tutor {
    Tutor::new(server.clone(), model.is_some_and(|m| m.paraphrase_judge))
}

/// Đọc hết vài GB hay chờ tiến trình AI thoát: làm ở luồng riêng, không chiếm luồng nền chung của giao diện.
fn apart(cx: &App, work: impl FnOnce() -> Result<()> + Send + 'static) -> Task<Result<()>> {
    let (done, wait) = flume::bounded(1);
    let run = move || {
        let _ = done.send(work());
    };
    let started = std::thread::Builder::new()
        .name("model-file".into())
        .spawn(run);
    cx.background_executor().spawn(async move {
        started?;
        wait.recv_async().await?
    })
}

fn read_pages(conn: &Connection, doc: DocId) -> zbook_store::Result<Vec<PageIx>> {
    let pages = progress::pages(conn, doc)?.into_iter();
    Ok(pages.filter(|p| p.read).map(|p| p.page).collect())
}

impl StoreAi {
    pub fn start(
        backend: Arc<Backend>,
        dirs: &zbook_platform::dirs::Dirs,
        log: Arc<Log>,
        site: Site,
    ) -> Result<Self> {
        let binary = match find_server() {
            Found::At(path) => Some(path),
            Found::BadOverride(path) => {
                log.line(&format!("{SERVER_ENV}: không có {}", path.display()));
                None
            }
            Found::Nowhere => None,
        };
        let net = Net::start().context("không chạy được luồng AI")?;
        let mut config = Config::read(&dirs.config, &log);
        if let Some(chosen) = &config.model {
            (config.files.entry(chosen.id.clone())).or_insert_with(|| chosen.clone());
        }
        let ready = config.files.values().filter(|file| file.unchanged());
        let ready = ready.map(|file| file.id.clone()).collect();
        // File đổi từ lần trước thì phải kiểm lại, không nạp bừa vài GB vào GPU
        let chosen = config.model.as_ref().filter(|m| m.unchanged());
        let model = chosen.and_then(|m| site.find(&m.id));
        let loaded = model.zip(chosen).map(|(profile, m)| LoadedModel {
            profile: profile.clone(),
            path: m.path.clone(),
        });
        let logs = dirs.data.join("logs");
        let server = Arc::new(LlamaServer::new(
            ServerConfig {
                binary: binary.clone().unwrap_or_default(),
                model: loaded,
                enabled: config.enabled,
                remembered: model.map(|m| config.remembered(&m.id)).unwrap_or_default(),
                limits: Limits::default(),
                log_dir: std::fs::create_dir_all(&logs).is_ok().then_some(logs),
            },
            net.handle.clone(),
        ));
        let (tell, changes) = flume::bounded(1);
        let recheck = (model.is_none()).then(|| config.model.as_ref().map(|m| m.path.clone()));
        let inner = Arc::new(Inner {
            backend,
            log,
            dir: dirs.config.clone(),
            models_dir: dirs.data.join("models"),
            site,
            has_runtime: binary.is_some(),
            net: net.handle.clone(),
            state: Mutex::new(State {
                tutor: tutor(&server, model),
                config,
                active: true,
                model,
                turn: 0,
                checking: None,
                ready,
                downloads: Downloads::default(),
            }),
            server,
            tell,
        });
        inner.find_unfinished();
        net.handle.spawn(follow(inner.clone()));
        let later = Arc::downgrade(&inner);
        net.handle.spawn(async move {
            tokio::time::sleep(WARM_AFTER).await;
            if let Some(inner) = later.upgrade() {
                inner.warm();
            }
        });
        if let Some(path) = recheck.flatten() {
            let inner = inner.clone();
            std::thread::Builder::new()
                .name("model-check".into())
                .spawn(move || inner.choose(path))?;
        }
        Ok(Self {
            inner,
            changes: RefCell::new(Some(changes)),
            net,
        })
    }

    /// VRAM (MiB) model còn sẽ chiếm khi nạp, để phần khác dùng card biết chừa ra.
    pub fn vram_to_come(&self) -> impl Fn() -> u64 + Send + Sync + 'static {
        let (server, has_runtime) = (Arc::downgrade(&self.inner.server), self.inner.has_runtime);
        move || {
            let server = server.upgrade().filter(|_| has_runtime);
            server.map_or(0, |s| s.vram_to_come())
        }
    }

    /// Dừng model và chờ nó thoát, để không còn tiến trình nào giữ VRAM sau khi app đóng.
    pub fn close(&self) {
        // Phần đã tải nằm sẵn trên đĩa, lần sau tải tiếp
        self.inner.pause_download();
        let server = self.inner.server.clone();
        let (done, wait) = flume::bounded(1);
        self.net.handle.spawn(async move {
            server.shutdown().await;
            let _ = done.send(());
        });
        // Server không chịu thoát thì `zbook-platform` vẫn giết nó khi app chết
        let _ = wait.recv_timeout(Duration::from_secs(3));
        self.inner.save();
    }
}

/// Nhớ bậc chạy được, bắt OCR nhường máy, và báo giao diện mỗi khi trạng thái server đổi.
async fn follow(inner: Arc<Inner>) {
    let mut status = inner.server.status();
    let inner = {
        let weak = Arc::downgrade(&inner);
        drop(inner);
        weak
    };
    let mut busy = false;
    while status.changed().await.is_ok() {
        let now: ServerStatus = status.borrow_and_update().clone();
        let Some(inner) = inner.upgrade() else { return };
        let works = matches!(
            now.state,
            ServerState::Starting { .. } | ServerState::Busy { .. }
        );
        if std::mem::replace(&mut busy, works) != works {
            inner.backend.set_ai_busy(works);
        }
        let changed = {
            let mut state = lock(&inner.state);
            let id = state.model.map(|m| m.id.clone());
            id.is_some_and(|id| state.config.remember(&id, now.remembered))
        };
        if changed {
            let inner = inner.clone();
            tokio::task::spawn_blocking(move || inner.save());
        }
        inner.changed();
    }
}

impl Inner {
    fn changed(&self) {
        // Đầy là đã có tin chưa đọc: nơi nghe sẽ đọc trạng thái mới nhất
        let _ = self.tell.try_send(());
    }

    /// Nạp model ngay để câu hỏi đầu tiên không phải chờ, và giữ nó trong lúc cửa sổ còn được dùng.
    fn warm(&self) {
        let wanted = {
            let state = lock(&self.state);
            let ready = state.config.enabled && state.model.is_some() && self.has_runtime;
            ready && state.config.preload && state.active
        };
        self.server.keep(wanted);
        if wanted && self.server.status().borrow().state == ServerState::Stopped {
            let server = self.server.clone();
            self.net.spawn(async move {
                // Không chạy được thì trạng thái của server đã nói
                let _ = server.ensure_ready().await;
            });
        }
    }

    fn save(&self) {
        let config = lock(&self.state).config.clone();
        if let Err(e) = config.write(&self.dir) {
            self.log.line(&format!("ghi cài đặt AI: {e:#}"));
        }
    }

    fn info(&self) -> AiInfo {
        let state = lock(&self.state);
        let status = self.server.status().borrow().clone();
        let model = state.model.zip(state.config.model.as_ref());
        let rung = match status.state {
            ServerState::Starting { rung }
            | ServerState::Ready { rung }
            | ServerState::Busy { rung } => state.model.and_then(|m| m.ladder.get(rung)),
            _ => None,
        };
        let speed = match rung {
            Some(rung) if rung.is_cpu() => Speed::Cpu,
            _ if status.slower => Speed::Partly,
            _ => Speed::Full,
        };
        AiInfo {
            preload: state.config.preload,
            state: match status.state {
                _ if !state.config.enabled => AiState::Off,
                _ if !self.has_runtime => AiState::NoRuntime,
                _ if state.checking.is_some() => AiState::Checking,
                ServerState::Off => AiState::Off,
                ServerState::NoModel | ServerState::Downloading => AiState::NoModel,
                ServerState::Stopped => AiState::Idle,
                ServerState::Starting { .. } => AiState::Starting,
                ServerState::Ready { .. } => AiState::Ready,
                ServerState::Busy { .. } => AiState::Busy,
                ServerState::Failed => AiState::Failed,
            },
            model: model.map(|(profile, chosen)| file(profile, chosen)),
            speed,
            downloads: state.downloads.list.clone(),
            ready: (state.ready.iter())
                .filter_map(|id| Some(file(self.site.find(id)?, state.config.files.get(id)?)))
                .collect(),
        }
    }

    /// Nạp file đã kiểm cho các câu hỏi từ giờ.
    fn adopt(&self, state: &mut State, profile: &'static ModelProfile, chosen: Chosen) {
        let loaded = LoadedModel {
            profile: profile.clone(),
            path: chosen.path.clone(),
        };
        state.config.model = Some(chosen);
        state.model = Some(profile);
        state.tutor = tutor(&self.server, Some(profile));
        let remembered = state.config.remembered(&profile.id);
        self.server.set_model(Some(loaded), remembered);
    }

    /// Xóa file của một model. `net`: nơi chờ tiến trình AI thoát.
    fn remove_model(&self, id: &str, net: &Handle) -> Result<()> {
        let file = lock(&self.state).config.files.get(id).cloned();
        let file = file.context("chưa có file này")?;
        let place = std::fs::symlink_metadata(&file.path);
        // Xóa lối tắt thì vài GB kia vẫn còn, còn xóa đích của nó là đụng tới chỗ người dùng không chỉ
        if place.as_ref().is_ok_and(|m| m.is_symlink()) {
            anyhow::bail!(strings::MODEL_IS_LINK);
        }
        // Quên trước khi xóa: tắt máy giữa chừng thì cùng lắm còn một file thừa, không phải một lựa chọn hỏng
        let mut state = lock(&self.state);
        state.forget(id);
        // Đang kiểm lại chính file này thì thôi. File khác đang được kiểm thì vẫn là lựa chọn mới nhất
        if state.checking.as_ref() == Some(&file.path) {
            state.turn += 1;
            state.checking = None;
        }
        let used = (state.config.model.as_ref()).is_some_and(|m| m.id == id);
        if used {
            (state.config.model, state.model) = (None, None);
            state.tutor = tutor(&self.server, None);
            self.server.set_model(None, Remembered::default());
        }
        drop(state);
        self.save();
        self.changed();
        if used {
            let server = self.server.clone();
            let (gone, wait) = flume::bounded(1);
            net.spawn(async move {
                server.gone().await;
                let _ = gone.send(());
            });
            let _ = wait.recv_timeout(STOP_WITHIN);
        }
        if place.is_err() {
            anyhow::bail!(strings::MODEL_NOT_THERE);
        }
        // Chỗ đó giờ có thể là file khác của người dùng
        if !file.unchanged() {
            anyhow::bail!(strings::MODEL_CHANGED);
        }
        match std::fs::remove_file(&file.path) {
            Ok(()) => Ok(()),
            Err(e) => {
                self.log
                    .line(&format!("xóa model {}: {e}", file.path.display()));
                // File vẫn còn đó thì vẫn dùng được
                let mut state = lock(&self.state);
                state.keep(file.clone());
                if let Some(profile) = self.site.find(id)
                    && used
                    && state.model.is_none()
                {
                    self.adopt(&mut state, profile, file);
                }
                drop(state);
                self.save();
                self.changed();
                Err(anyhow::anyhow!(strings::model_not_removed(&e.to_string())))
            }
        }
    }

    /// Đổi sang file đã có. Nó khác đi từ lần trước thì kiểm lại.
    fn use_ready(self: &Arc<Self>, id: &str) -> Result<()> {
        let file = lock(&self.state).config.files.get(id).cloned();
        let (file, profile) = file.zip(self.site.find(id)).context("chưa có file này")?;
        if !file.unchanged() {
            let checked = self.choose(file.path);
            if checked.is_err() {
                lock(&self.state).forget(id);
                self.save();
                self.changed();
            }
            return checked;
        }
        let mut state = lock(&self.state);
        // Đang kiểm file khác thì lựa chọn này mới hơn
        state.turn += 1;
        state.checking = None;
        self.adopt(&mut state, profile, file);
        drop(state);
        self.save();
        self.changed();
        self.warm();
        Ok(())
    }

    /// Kiểm rồi dùng một file model. Đọc hết file nên phải chạy ở luồng nền.
    fn choose(self: &Arc<Self>, path: PathBuf) -> Result<()> {
        let turn = {
            let mut state = lock(&self.state);
            state.turn += 1;
            state.checking = Some(path.clone());
            state.turn
        };
        self.changed();
        let found = identify_file(&path, self.site.models)
            .and_then(|m| Ok((m, Chosen::new(&m.id, &path)?)));
        let mut state = lock(&self.state);
        if state.turn != turn {
            return Ok(());
        }
        state.checking = None;
        let result = match found {
            Ok((profile, chosen)) => {
                state.keep(chosen.clone());
                self.adopt(&mut state, profile, chosen);
                // Đã có file thì không cần phần đang tải nữa
                self.drop_part(&mut state, profile, Some(&path));
                Ok(())
            }
            Err(e) => Err(anyhow::Error::from(e)),
        };
        drop(state);
        if let Err(e) = &result {
            self.log.line(&format!("model {}: {e}", path.display()));
        }
        self.save();
        self.changed();
        self.warm();
        result
    }
}

impl AiService for StoreAi {
    fn info(&self) -> AiInfo {
        self.inner.info()
    }

    fn changes(&self) -> Option<flume::Receiver<()>> {
        self.changes.borrow_mut().take()
    }

    fn tutor(&self) -> Tutor {
        lock(&self.inner.state).tutor.clone()
    }

    fn library(&self, project: ProjectId) -> Arc<dyn PassageSource> {
        Arc::new(StoreSource {
            store: self.inner.backend.store.clone(),
            project,
        })
    }

    fn selected(
        &self,
        doc: DocId,
        (start, end): (TextPos, TextPos),
        cx: &App,
    ) -> Task<Result<Selected>> {
        let reply = self.inner.backend.store.read(move |c| {
            let read = read_pages(c, doc)?;
            let (mut passages, mut exact, mut term) = (Vec::new(), Vec::new(), Vec::new());
            let (mut room, mut cut) = (around::MOST, false);
            for ix in (start.page.0..=end.page.0).map(PageIx) {
                let Some(page) = page::text(c, doc, ix)? else {
                    continue;
                };
                let text = join_lines(&page.text);
                let from = if ix == start.page { start.ch } else { 0 };
                let to = if ix == end.page { end.ch } else { u32::MAX };
                let chosen = around::bytes(&text, from, to);
                if room == 0 {
                    cut |= !text[chosen].trim().is_empty();
                    if cut {
                        break;
                    }
                    continue;
                }
                term.extend(text[chosen.clone()].split_whitespace().map(str::to_owned));
                let source = SourceRef {
                    doc,
                    page: ix,
                    is_read: read.contains(&ix),
                };
                let part = |range: std::ops::Range<usize>| Passage {
                    source,
                    text: text[range].to_owned(),
                };
                let whole = around::sentences(&text, chosen.clone(), room);
                cut |= around::is_cut(&text, &chosen, &whole);
                passages.push(part(around::context(&text, chosen, room)));
                room = match cut {
                    true => 0,
                    false => room.saturating_sub(text[whole.clone()].chars().count()),
                };
                exact.push(part(whole));
            }
            Ok(Selected {
                passages: PassageSet::from_selections(passages),
                exact: PassageSet::from_selections(exact),
                term: term.join(" "),
                cut,
            })
        });
        cx.background_executor()
            .spawn(async move { Ok(reply.await?) })
    }

    fn section(
        &self,
        id: DocId,
        here: (PageIx, f32),
        question: String,
        cx: &App,
    ) -> Task<Result<Section>> {
        let reply = self.inner.backend.store.read(move |c| {
            let outline = page::outline(c, id)?;
            // Mục lục hỏng thì như không có
            let outline = outline.and_then(|json| serde_json::from_str::<Vec<_>>(&json).ok());
            let count = doc::get(c, id)?.and_then(|d| d.page_count);
            let count = count.unwrap_or(here.0.0 + 1);
            let section = section::find(&question, &outline.unwrap_or_default(), here, count);
            let read = read_pages(c, id)?;
            let source = |page: PageIx| SourceRef {
                doc: id,
                page,
                is_read: read.contains(&page),
            };
            let mut pages = Vec::new();
            for page in section.pages.clone().map(PageIx) {
                let Some(text) = page::text(c, id, page)? else {
                    continue;
                };
                let text = join_lines(section.trim(page.0, &text.text));
                if !text.trim().is_empty() {
                    let source = source(page);
                    pages.push(Passage { source, text });
                }
            }
            let item = |(title, page)| OutlineItem {
                title,
                source: source(page),
            };
            Ok(Section {
                title: section.title,
                pages: section.pages,
                target: SummaryTarget {
                    outline: section.items.into_iter().map(item).collect(),
                    pages,
                },
            })
        });
        cx.background_executor()
            .spawn(async move { Ok(reply.await?) })
    }

    fn log(&self, t: TurnLog) {
        let model = lock(&self.inner.state).model.map(|m| m.id.clone());
        let inner = self.inner.clone();
        self.net.handle.spawn(async move {
            let store = &inner.backend.store;
            let anchor = match t.span {
                // File vừa đổi nội dung thì chỗ đó có thể không còn
                Some(span) => store.read(move |c| capture(c, t.doc, span)).await.ok(),
                None => None,
            };
            let row = turn::Turn {
                project: t.project,
                op: t.op,
                session: t.session,
                turn: t.turn,
                trigger: t.trigger,
                attempt: t.attempt,
                doc: t.doc,
                page: t.span.map(|(start, _)| start.page),
                anchor,
                input: t.input,
                output: t.output,
                outcome: t.outcome,
                pages: t.pages,
                model,
                prompt: zbook_ai::prompt::VERSION,
                took_ms: t.took_ms,
            };
            if let Err(e) = store.user(move |c| turn::log(c, &row, now_ms())).await {
                inner.log.line(&format!("nhật ký AI: {e}"));
            }
        });
    }

    fn choose_model(&self, path: PathBuf, cx: &App) -> Task<Result<()>> {
        let inner = self.inner.clone();
        apart(cx, move || inner.choose(path))
    }

    fn download(&self, id: &str, to: Option<PathBuf>) {
        self.inner.download(id, to);
    }

    fn pause_download(&self) {
        self.inner.pause_download();
    }

    fn drop_download(&self, id: &str) {
        self.inner.drop_download(id);
    }

    fn use_model(&self, id: &str, cx: &App) -> Task<Result<()>> {
        let (inner, id) = (self.inner.clone(), id.to_owned());
        apart(cx, move || inner.use_ready(&id))
    }

    fn set_enabled(&self, on: bool) {
        if !on {
            self.inner.pause_download();
        }
        lock(&self.inner.state).config.enabled = on;
        self.inner.server.set_enabled(on);
        let inner = self.inner.clone();
        self.net.handle.spawn_blocking(move || inner.save());
        self.inner.changed();
        self.inner.warm();
    }

    fn set_preload(&self, on: bool) {
        lock(&self.inner.state).config.preload = on;
        let inner = self.inner.clone();
        self.net.handle.spawn_blocking(move || inner.save());
        self.inner.changed();
        self.inner.warm();
    }

    fn set_active(&self, active: bool) {
        if std::mem::replace(&mut lock(&self.inner.state).active, active) != active {
            self.inner.warm();
        }
    }

    fn retry(&self) {
        self.inner.server.retry();
    }

    fn remove_model(&self, id: &str, cx: &App) -> Task<Result<()>> {
        let (inner, id, net) = (self.inner.clone(), id.to_owned(), self.net.handle.clone());
        apart(cx, move || inner.remove_model(&id, &net))
    }

    fn restart(&self) {
        let state = lock(&self.inner.state);
        let Some((profile, chosen)) = state.model.zip(state.config.model.as_ref()) else {
            return;
        };
        let loaded = LoadedModel {
            profile: profile.clone(),
            path: chosen.path.clone(),
        };
        let server = self.inner.server.clone();
        server.set_model(Some(loaded), Remembered::default());
        drop(state);
        self.net.handle.spawn(async move {
            // Không chạy được thì trạng thái của server đã nói
            let _ = server.ensure_ready().await;
        });
    }
}
