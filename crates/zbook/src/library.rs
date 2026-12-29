//! [`LibraryService`] trên kho thật. Hàm của trait chỉ chuyển việc sang luồng nền; phần làm việc nằm ở [`Backend`].

pub use open_notes::StoreNotes;

mod clear;
pub(crate) mod covers;
mod files;
mod folders;
mod import;
mod items;
mod notes;
mod ocr;
mod open_notes;
pub(crate) mod quotes;
mod reading;
mod rows;
mod sink;

use crate::log::Log;
use crate::pdf::{BlockedPages, Pdfium};
use anyhow::{Context, Result, anyhow, bail};
use gpui::{App, RenderImage, SharedString, Task};
use rows::Rows;
use sink::StoreSink;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use zbook_core::anchor::{LinkTarget, TextPos};
use zbook_core::query::Query;
use zbook_core::reading::ReadEvent;
use zbook_core::{DocId, FolderId, NoteId, PageIx, ProjectId};
use zbook_ingest::{FileStamp, Ingest, IngestConfig, WorkerCommand};
use zbook_platform::dirs::Dirs;
use zbook_store::notes::fs::Trash;
use zbook_store::notes::{Config, NoteEvent, NoteService, ProjectWatch, Timing, real_fs::RealFs};
use zbook_store::{
    Fts5, Generation, OpenReport, Store, UserDb, doc, meta, note, now_ms, page, passage, progress,
    progress::DocView, project, project_file, search,
};
use zbook_ui::model::progress::ProgressData;
use zbook_ui::model::reading::ReadPlace;
use zbook_ui::model::search::{GroupKey, HitPos, SearchHit, SearchRequest, SearchResults};
use zbook_ui::service::*;
use zbook_ui::strings;

/// Số lần tìm gần đây hiện dưới ô tìm.
const RECENT_SHOWN: usize = 10;
/// Số trang mỗi đợt của `Ctrl+F`.
const FIND_PAGES: usize = 100;

pub struct Backend {
    pub store: Store,
    pub blocked: BlockedPages,
    rows: Rows,
    notes: NoteService,
    /// `None` sau khi đã đóng app.
    ingest: Mutex<Option<Ingest>>,
    events: flume::Sender<AppEvent>,
    dirs: Dirs,
    log: Arc<Log>,
    current: Mutex<Current>,
    /// Ghi chú đang mở trong giao diện.
    open_notes: open_notes::OpenNotes,
    turns: AtomicU64,
    /// Ai đang bắt OCR nhường máy: AI, nghe sách.
    busy: Mutex<(bool, bool)>,
    /// Một lượt tìm hoặc thay file của PDF mỗi lúc.
    files: Mutex<()>,
    checking: Mutex<import::Checking>,
    /// File PDF đã băm trong phiên này.
    hashed: Mutex<HashMap<PathBuf, FileStamp>>,
    /// Một lượt đối chiếu hoặc đổi tên file ghi chú mỗi lúc.
    sync: Mutex<()>,
    settings: Mutex<Settings>,
    /// Một lần ghi `config.json` mỗi lúc. Khác khóa của `settings` để luồng giao diện không phải chờ đĩa.
    settings_file: Mutex<Option<Settings>>,
    notice: Mutex<Option<String>>,
}

#[derive(Default)]
struct Current {
    /// Lần gọi mở project; lần cũ xong sau không được giành chỗ của lần mới.
    turn: u64,
    project: Option<ProjectId>,
    /// PDF của project đang mở, để worker làm chúng trước các project khác.
    docs: Vec<DocId>,
    /// Theo dõi thư mục của project đang mở.
    _watch: Option<ProjectWatch>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Backend {
    /// Mở kho và chạy các luồng nền. Phải đang giữ khóa của `data_dir`
    /// ([`claim`](zbook_platform::single::claim)).
    pub fn open(
        dirs: Dirs,
        worker: WorkerCommand,
        trash: Arc<dyn Trash>,
        log: Arc<Log>,
    ) -> Result<(Arc<Self>, flume::Receiver<AppEvent>)> {
        let store_log = log.clone();
        let (store, report) = Store::open(&dirs.data, move |line| store_log.line(line))?;
        let drafts_dir = dirs.data.join("drafts");
        std::fs::create_dir_all(&drafts_dir).with_context(|| drafts_dir.display().to_string())?;
        let (notes, note_events) = NoteService::start(Config {
            fs: Arc::new(RealFs),
            trash,
            drafts_dir,
            timing: Timing::default(),
        });
        notes.install_panic_hook();
        let (events, events_rx) = flume::unbounded();
        let rows = Rows::new(store.clone());
        let blocked = BlockedPages::default();
        let sink = StoreSink::new(
            store.clone(),
            rows.clone(),
            events.clone(),
            log.clone(),
            blocked.clone(),
        );
        let ingest = Ingest::start(IngestConfig::new(worker), Box::new(sink))?;
        if std::thread::available_parallelism().is_ok_and(|n| n.get() >= 8) {
            ingest.set_parallel(2);
        }
        let settings = files::read_settings(&dirs.config, &log);
        let (open_notes, closed) = open_notes::OpenNotes::new();
        let backend = Arc::new(Self {
            store,
            blocked,
            rows,
            notes,
            ingest: Mutex::new(Some(ingest)),
            events,
            settings_file: Mutex::new(Some(settings.clone())),
            settings: Mutex::new(settings),
            dirs,
            log,
            current: Mutex::default(),
            open_notes,
            turns: AtomicU64::new(0),
            busy: Mutex::default(),
            files: Mutex::default(),
            checking: Mutex::default(),
            hashed: Mutex::default(),
            sync: Mutex::default(),
            notice: Mutex::new(notice(&report)),
        });
        let weak = Arc::downgrade(&backend);
        std::thread::Builder::new()
            .name("note-events".into())
            .spawn(move || {
                loop {
                    let next = flume::Selector::new()
                        .recv(&note_events, |e| e.map(NoteNews::Event))
                        .recv(&closed, |id| id.map(NoteNews::Closed))
                        .wait();
                    let (Ok(news), Some(backend)) = (next, weak.upgrade()) else {
                        return;
                    };
                    let done = match news {
                        NoteNews::Event(event) => backend.note_event(event),
                        NoteNews::Closed(note) => backend.note_closed(note),
                    };
                    if let Err(e) = done {
                        backend.log.line(&format!("ghi chú: {e:#}"));
                    }
                }
            })?;
        // Đọc trước khi ai kịp thêm file: file thêm ở lần chạy này không phải là việc dở
        let left = backend.store.read(import::pending).recv()?;
        let resume = backend.clone();
        std::thread::Builder::new()
            .name("resume".into())
            .spawn(move || {
                if let Err(e) = resume.resume_work(left) {
                    resume.log.line(&format!("làm tiếp việc dở: {e:#}"));
                }
            })?;
        Ok((backend, events_rx))
    }

    /// Dừng theo thứ tự: chữ của ghi chú, cài đặt, worker, rồi kho. Gọi một lần, ngay trước khi thoát.
    pub fn close(&self) {
        self.notes.flush();
        if let Err(e) = self.write_settings() {
            self.log.line(&format!("ghi cài đặt: {e:#}"));
        }
        drop(lock(&self.ingest).take());
        self.store.close();
    }

    fn write_settings(&self) -> Result<()> {
        let mut written = lock(&self.settings_file);
        let settings = lock(&self.settings).clone();
        if written.as_ref() != Some(&settings) {
            files::write_settings(&self.dirs.config, &settings)?;
            *written = Some(settings);
        }
        Ok(())
    }

    pub(crate) fn store(&self) -> &Store {
        &self.store
    }

    /// File ghi trang đang vẽ, cho [`Pdfium::start`](crate::pdf::Pdfium::start).
    pub fn draw_marker(&self) -> PathBuf {
        self.dirs.data.join("pdf-render.mark")
    }

    /// AI đang nạp hoặc đang trả lời: chưa OCR trang mới.
    pub fn set_ai_busy(&self, busy: bool) {
        self.set_busy(|now| now.0 = busy);
    }

    /// Tiếng đọc sắp hết phần sẵn có: chưa OCR trang mới.
    pub fn set_voice_busy(&self, busy: bool) {
        self.set_busy(|now| now.1 = busy);
    }

    fn set_busy(&self, change: impl FnOnce(&mut (bool, bool))) {
        // Giữ khóa tới khi gửi xong, để hai bên báo cùng lúc không tới sai thứ tự
        let mut now = lock(&self.busy);
        let was = now.0 || now.1;
        change(&mut now);
        let busy = now.0 || now.1;
        if busy != was {
            self.with_ingest(|i| i.set_ai_busy(busy));
        }
    }

    fn with_ingest(&self, f: impl FnOnce(&Ingest)) {
        if let Some(ingest) = &*lock(&self.ingest) {
            f(ingest);
        }
    }

    fn send(&self, event: AppEvent) {
        let _ = self.events.send(event);
    }

    /// Số thứ tự cho [`enter`](Self::enter). Lấy ngay lúc người dùng bấm.
    fn turn(&self) -> u64 {
        self.turns.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn set_current(&self, next: Current) {
        let mut current = lock(&self.current);
        if current.turn <= next.turn {
            *current = next;
        }
    }

    async fn projects(&self) -> Result<Vec<ProjectSummary>> {
        let projects = self
            .store
            .read(|c| {
                (project::list(c)?.into_iter())
                    .map(|p| items::summary(c, p))
                    .collect::<zbook_store::Result<Vec<_>>>()
            })
            .await?;
        Ok(projects.into_iter().map(files::check_folder).collect())
    }

    async fn startup(self: Arc<Self>) -> Result<Startup> {
        Ok(Startup {
            projects: self.projects().await?,
            settings: lock(&self.settings).clone(),
            // Hàng đợi tự báo ngay khi nhận được việc còn dở
            jobs: Jobs::default(),
            notice: lock(&self.notice).take().map(Into::into),
        })
    }

    async fn open_project(self: Arc<Self>, id: ProjectId, turn: u64) -> Result<ProjectData> {
        let p = self.project(id).await?;
        match project_file::read(&p.folder) {
            Ok(on_disk) => {
                let now = now_ms();
                self.store
                    .user(move |c| project_file::refresh(c, id, on_disk.as_ref(), now))
                    .await?;
            }
            // Vẫn mở được bằng kho; lần ghi sau tự giữ lại file lạ.
            Err(e) => self.log.line(&format!("project.json: {e}")),
        }
        self.enter(id, turn).await
    }

    /// Phần chung của mở, tạo và nhận project: note trên đĩa, việc nền, rồi dữ liệu để hiện.
    async fn enter(self: Arc<Self>, id: ProjectId, turn: u64) -> Result<ProjectData> {
        let p = self.project(id).await?;
        let mut tidied = None;
        if p.folder.is_dir() {
            // Theo dõi trước rồi mới quét, để không sót thay đổi nào ở giữa
            let watch = self.notes.watch(&p.folder);
            if let Err(e) = &watch {
                self.log.line(&format!("theo dõi thư mục: {e}"));
            }
            self.set_current(Current {
                turn,
                project: Some(id),
                docs: Vec::new(),
                _watch: watch.ok(),
            });
            if let Err(e) = self.sync_notes(&p) {
                self.log.line(&format!("quét ghi chú: {e:#}"));
            }
            // File phụ còn sót từ lần thoát ngang. Nháp cần hỏi thì `NoteView` hỏi khi mở note.
            drop(
                self.notes
                    .open_project(p.folder.clone(), p.uuid.clone())
                    .recv_async()
                    .await,
            );
            // Ổ chưa gắn thì chưa biết có những ghi chú nào
            if !project_file::looks_unmounted(&p.folder) || self.rows.project(id)?.notes.is_empty()
            {
                match self.tidy(&p) {
                    Ok(done) => tidied = done,
                    Err(e) => self.log.line(&format!("xếp lại project: {e:#}")),
                }
            }
        } else {
            self.set_current(Current {
                turn,
                project: Some(id),
                ..Current::default()
            });
        }
        let now = now_ms();
        self.store
            .user(move |c| project::mark_opened(c, id, now))
            .await?;
        let mut data = self.rows.project(id)?;
        if let Some((homes, said)) = tidied {
            data.layout
                .open_folders
                .extend([homes.pdf, homes.note].into_iter().flatten());
            data.notice = said.map(Into::into);
        }
        let docs: Vec<DocId> = data.pdfs.iter().map(|d| d.id).collect();
        if let current = &mut *lock(&self.current)
            && current.project == Some(id)
        {
            current.docs.clone_from(&docs);
        }
        // PDF nằm trên ổ vừa cắm lại, hoặc vừa trở về chỗ cũ.
        self.queue(docs).await?;
        // PDF đọc xong rồi vẫn có thể đã đổi nội dung
        self.check_files()?;
        Ok(data)
    }

    async fn project(&self, id: ProjectId) -> Result<project::Project> {
        self.store
            .read(move |c| project::get(c, id))
            .await?
            .context("không thấy project này")
    }

    async fn create_project(self: Arc<Self>, new: NewProject, turn: u64) -> Result<ProjectData> {
        let folder = new.folder.clone();
        let taken = self
            .store
            .read(move |c| project::find_by_folder(c, &folder))
            .await?
            .filter(|p| p.removed_at.is_none());
        if let Some(p) = taken {
            bail!("thư mục này đã là project “{}”", p.name);
        }
        std::fs::create_dir_all(&new.folder)
            .with_context(|| format!("không tạo được {}", new.folder.display()))?;
        let (name, folder) = (new.name, new.folder);
        let (id, revived) = self
            .store
            .user(move |c| project::create(c, &name, &folder))
            .await?;
        if !revived {
            self.furnish_or_log(&self.project(id).await?);
        }
        // Project đã có rồi: file nào không vào được thì báo riêng, không coi như chưa tạo được project
        if !new.pdfs.is_empty()
            && let Err(e) = self.clone().add_pdfs(id, new.pdfs, None).await
        {
            self.log.line(&format!("nhập PDF: {e:#}"));
            self.send(AppEvent::Failed(strings::failed(&format!("{e:#}")).into()));
        }
        self.enter(id, turn).await
    }

    /// Project đã nằm trong kho: thiếu hai thư mục có sẵn thì vẫn dùng được, và lần mở sau thử lại.
    fn furnish_or_log(&self, p: &project::Project) {
        if let Err(e) = self.furnish(p) {
            self.log.line(&format!("tạo thư mục có sẵn: {e:#}"));
        }
    }

    async fn adopt_project(self: Arc<Self>, folder: PathBuf, turn: u64) -> Result<ProjectData> {
        let file = project_file::read(&folder)?;
        let now = now_ms();
        let (id, opened) = self
            .store
            .user(move |c| {
                project_file::open_folder(c, &folder, file.as_ref(), |old| old.is_dir(), now)
            })
            .await?;
        if opened == project_file::FolderOpened::New {
            self.furnish_or_log(&self.project(id).await?);
        }
        self.enter(id, turn).await
    }

    /// PDF không còn ở project nào thì thôi xử lý.
    async fn drop_unused(&self, docs: Vec<DocId>) -> Result<()> {
        let gone = self
            .store
            .read(move |c| {
                let mut gone = Vec::new();
                for d in docs {
                    if doc::projects_of(c, d)?.is_empty() {
                        gone.push(d);
                    }
                }
                Ok(gone)
            })
            .await?;
        self.with_ingest(|i| gone.into_iter().for_each(|d| i.remove(d)));
        Ok(())
    }

    fn pdf(&self, project: ProjectId, id: DocId) -> Result<PdfItem> {
        let item = self.rows.pdf(project, id)?;
        item.context("PDF không còn trong project")
    }

    /// Báo hàng mới của một PDF tới mọi project đang có nó.
    fn tell_pdf(&self, id: DocId) -> Result<()> {
        for (project, item) in self.rows.everywhere(id)? {
            self.send(AppEvent::Pdf { project, item });
        }
        Ok(())
    }

    async fn relocate_pdf(
        self: Arc<Self>,
        project: ProjectId,
        id: DocId,
        path: PathBuf,
    ) -> Result<PdfItem> {
        if self.point_to(id, path)? {
            self.queue(vec![id]).await?;
        }
        self.tell_pdf(id)?;
        self.pdf(project, id)
    }

    /// Hàng mới của các PDF vừa đổi, sau khi đã ghi xong. Vì đã ghi nên đọc lại hỏng thì không báo lỗi: nơi gọi
    /// sẽ tưởng chưa ghi và ghi thêm lần nữa.
    fn changed(&self, project: ProjectId, docs: Vec<DocId>) -> Vec<PdfItem> {
        let mut out = Vec::new();
        for id in docs {
            match self.rows.pdf(project, id) {
                Ok(item) => out.extend(item),
                Err(e) => self.log.line(&format!("đọc lại PDF {}: {e}", id.0)),
            }
        }
        out
    }

    fn note_event(&self, event: NoteEvent) -> Result<()> {
        // Giao diện biết trước: kho hỏng thì người đang viết vẫn phải thấy đúng tình trạng của file
        self.open_notes.tell(&event);
        match event {
            NoteEvent::Saved {
                note, hash, text, ..
            } => {
                let id = NoteId(note.0);
                self.store
                    .user(move |c| note::set_content_hash(c, id, hash.0))
                    .recv()?;
                self.index_note(id, hash.0, text.to_string())?;
                self.tell_note(id)
            }
            NoteEvent::Renamed { note, rel_path } => self.note_renamed(NoteId(note.0), &rel_path),
            NoteEvent::Folder { project_dir } => self.folder_changed(&project_dir),
            NoteEvent::OnDisk {
                error: Some(why), ..
            } => bail!("chưa ghi được nháp: {why}"),
            // Chỉ giao diện cần
            NoteEvent::State { .. }
            | NoteEvent::Reload { .. }
            | NoteEvent::OnDisk { .. }
            | NoteEvent::Restarted => Ok(()),
        }
    }
}

enum NoteNews {
    Event(NoteEvent),
    /// Giao diện vừa đóng ghi chú.
    Closed(NoteId),
}

fn notice(report: &OpenReport) -> Option<String> {
    match &report.user {
        UserDb::Opened | UserDb::Created => None,
        UserDb::Restored { taken_at, .. } => {
            let when = taken_at.and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok());
            let when = when.map(|t| {
                t.to_zoned(jiff::tz::TimeZone::system())
                    .strftime("%H:%M ngày %d/%m/%Y")
                    .to_string()
            });
            Some(strings::restored(when.as_deref()))
        }
        UserDb::Lost { .. } => Some(strings::DATA_LOST.into()),
    }
}

/// Bản dùng trên luồng giao diện.
pub struct StoreLibrary {
    backend: Arc<Backend>,
    events: RefCell<Option<flume::Receiver<AppEvent>>>,
    searches: Generation,
    /// Xong khi lần đổi cây vừa gọi gần nhất đã xong.
    last_tree: RefCell<flume::Receiver<()>>,
    /// Luồng vẽ bìa sách. `None`: kệ sách dùng bìa chữ.
    covers: Option<Rc<Pdfium>>,
}

impl StoreLibrary {
    pub fn new(backend: Arc<Backend>, events: flume::Receiver<AppEvent>) -> Self {
        Self {
            searches: backend.store.new_search(),
            backend,
            events: RefCell::new(Some(events)),
            last_tree: RefCell::new(flume::bounded(0).1),
            covers: None,
        }
    }

    pub fn with_covers(mut self, pdf: Rc<Pdfium>) -> Self {
        self.covers = Some(pdf);
        self
    }

    fn go<T, F>(&self, cx: &App, work: impl FnOnce(Arc<Backend>) -> F) -> Task<Result<T>>
    where
        T: Send + 'static,
        F: Future<Output = Result<T>> + Send + 'static,
    {
        cx.background_executor().spawn(work(self.backend.clone()))
    }

    /// Như [`Self::go`], cho việc đổi cây thư mục: làm đúng thứ tự gọi, vì giữ phím dời thì lần sau tính từ kết quả của
    /// lần trước.
    fn go_in_line<T: Send + 'static>(
        &self,
        cx: &App,
        work: impl FnOnce(&Backend) -> Result<T> + Send + 'static,
    ) -> Task<Result<T>> {
        let (done, next) = flume::bounded(0);
        let before = self.last_tree.replace(next);
        self.go(cx, move |b| async move {
            // Không ai gửi gì: việc trước xong hay bị bỏ thì đầu kia đóng
            let _done: flume::Sender<()> = done;
            let _ = before.recv_async().await;
            work(&b)
        })
    }

    /// Lệnh ghi ngắn: xếp hàng ngay lúc gọi, nên hai lần bấm liền nhau không bị đảo thứ tự, và lệnh cuối trước khi
    /// thoát app vẫn kịp vào hàng.
    fn write<T: Send + 'static>(
        &self,
        cx: &App,
        f: impl FnOnce(&zbook_store::Connection) -> zbook_store::Result<T> + Send + 'static,
    ) -> Task<Result<T>> {
        let reply = self.backend.store.user(f);
        cx.background_executor()
            .spawn(async move { Ok(reply.await?) })
    }
}

impl StoreLibrary {
    /// Câu đọc ngắn trên một bản chụp của kho.
    fn read<T: Send + 'static>(
        &self,
        cx: &App,
        f: impl FnOnce(&zbook_store::Connection) -> zbook_store::Result<T> + Send + 'static,
    ) -> Task<Result<T>> {
        let reply = self.backend.store.read(f);
        cx.background_executor()
            .spawn(async move { Ok(reply.await?) })
    }
}

impl LibraryService for StoreLibrary {
    fn startup(&self, cx: &App) -> Task<Result<Startup>> {
        self.go(cx, Backend::startup)
    }

    fn projects(&self, cx: &App) -> Task<Result<Vec<ProjectSummary>>> {
        self.go(cx, |b| async move { b.projects().await })
    }

    fn cover(&self, doc: DocId, cx: &App) -> Task<Result<Option<Arc<RenderImage>>>> {
        match &self.covers {
            Some(pdf) => covers::load(self.backend.clone(), pdf, doc, cx),
            None => Task::ready(Ok(None)),
        }
    }

    fn check_ocr(&self, cx: &App) -> Task<OcrSetup> {
        cx.background_executor().spawn(async { ocr::check() })
    }

    fn events(&self) -> Option<flume::Receiver<AppEvent>> {
        self.events.borrow_mut().take()
    }

    fn open_project(&self, id: ProjectId, cx: &App) -> Task<Result<ProjectData>> {
        let turn = self.backend.turn();
        self.go(cx, move |b| b.open_project(id, turn))
    }

    fn note_folder(
        &self,
        project_name: &str,
        chosen: Option<PathBuf>,
        cx: &App,
    ) -> Task<Result<NoteFolder>> {
        let name = project_name.to_owned();
        self.go(cx, move |b| async move {
            let documents = &b.dirs.documents;
            Ok(files::note_folder(documents, &name, chosen))
        })
    }

    fn preview_import(&self, paths: Vec<PathBuf>, cx: &App) -> Task<Result<ImportPreview>> {
        self.go(cx, move |_| async move { Ok(import::preview(paths)) })
    }

    fn create_project(&self, new: NewProject, cx: &App) -> Task<Result<ProjectData>> {
        let turn = self.backend.turn();
        self.go(cx, move |b| b.create_project(new, turn))
    }

    fn adopt_project(&self, folder: PathBuf, cx: &App) -> Task<Result<ProjectData>> {
        let turn = self.backend.turn();
        self.go(cx, move |b| b.adopt_project(folder, turn))
    }

    fn rename_project(&self, id: ProjectId, name: String, cx: &App) -> Task<Result<()>> {
        self.write(cx, move |c| project::rename(c, id, &name))
    }

    fn remove_project(&self, id: ProjectId, cx: &App) -> Task<Result<()>> {
        let docs = self.write(cx, move |c| {
            let docs = doc::list(c, id)?.into_iter().map(|d| d.doc.id).collect();
            project::remove(c, id, now_ms())?;
            Ok(docs)
        });
        self.go(cx, |b| async move { b.drop_unused(docs.await?).await })
    }

    fn add_pdfs(
        &self,
        project: ProjectId,
        paths: Vec<PathBuf>,
        folder: Option<FolderId>,
        cx: &App,
    ) -> Task<Result<AddReport>> {
        self.go(cx, move |b| b.add_pdfs(project, paths, folder))
    }

    fn remove_pdf(&self, project: ProjectId, id: DocId, cx: &App) -> Task<Result<()>> {
        let done = self.write(cx, move |c| doc::remove(c, project, id, now_ms()));
        self.go(cx, move |b| async move {
            done.await?;
            b.drop_unused(vec![id]).await
        })
    }

    fn restore_pdf(&self, project: ProjectId, id: DocId, cx: &App) -> Task<Result<()>> {
        let done = self.write(cx, move |c| doc::restore(c, project, id));
        self.go(cx, move |b| async move {
            done.await?;
            // Trạng thái có thể đã đổi trong lúc hàng này bị gỡ
            b.tell_pdf(id)?;
            b.queue(vec![id]).await
        })
    }

    fn relocate_pdf(
        &self,
        project: ProjectId,
        id: DocId,
        path: PathBuf,
        cx: &App,
    ) -> Task<Result<PdfItem>> {
        self.go(cx, |b| b.relocate_pdf(project, id, path))
    }

    fn replace_pdf(&self, project: ProjectId, id: DocId, cx: &App) -> Task<Result<PdfItem>> {
        self.go(cx, move |b| b.replace_pdf(project, id))
    }

    fn check_files(&self) {
        if let Err(e) = self.backend.check_files() {
            self.backend.log.line(&format!("so file PDF: {e:#}"));
        }
    }

    fn mark_pages(
        &self,
        project: ProjectId,
        marks: Vec<Mark>,
        cx: &App,
    ) -> Task<Result<Vec<PdfItem>>> {
        let done = self.write(cx, move |c| reading::mark_pages(c, &marks, now_ms()));
        self.go(
            cx,
            move |b| async move { Ok(b.changed(project, done.await?)) },
        )
    }

    fn dwell(&self, id: DocId, cx: &App) -> Task<Result<Vec<(PageIx, u64)>>> {
        self.read(cx, move |c| reading::dwell(c, id))
    }

    fn record_reading(
        &self,
        project: ProjectId,
        events: Vec<ReadEvent>,
        cx: &App,
    ) -> Task<Result<Vec<PdfItem>>> {
        let done = self.write(cx, move |c| reading::record_reading(c, &events, now_ms()));
        self.go(
            cx,
            move |b| async move { Ok(b.changed(project, done.await?)) },
        )
    }

    fn save_place(
        &self,
        project: ProjectId,
        place: ReadPlace,
        cx: &App,
    ) -> Task<Result<Vec<PdfItem>>> {
        let view = DocView {
            page: place.page,
            y_frac: place.top.into(),
            zoom: place.zoom.unwrap_or(1.0).into(),
            fit: if place.zoom.is_none() {
                items::FIT_WIDTH
            } else {
                items::FIT_NONE
            }
            .into(),
        };
        let doc = place.doc;
        let done = self.write(cx, move |c| progress::save_view(c, doc, &view, now_ms()));
        self.go(cx, move |b| async move {
            done.await?;
            Ok(b.changed(project, vec![doc]))
        })
    }

    fn mark_finished(
        &self,
        project: ProjectId,
        id: DocId,
        finished: bool,
        cx: &App,
    ) -> Task<Result<Vec<PdfItem>>> {
        let done = self.write(cx, move |c| doc::set_finished(c, id, finished.then(now_ms)));
        self.go(cx, move |b| async move {
            done.await?;
            Ok(b.changed(project, vec![id]))
        })
    }

    fn create_note(
        &self,
        project: ProjectId,
        title: String,
        folder: Option<FolderId>,
        cx: &App,
    ) -> Task<Result<NoteItem>> {
        self.go(cx, move |b| async move {
            b.create_note(project, title, folder).await
        })
    }

    fn companion_note(&self, project: ProjectId, doc: DocId, cx: &App) -> Task<Result<NoteItem>> {
        self.go(
            cx,
            move |b| async move { b.companion_note(project, doc).await },
        )
    }

    fn excerpt(
        &self,
        project: ProjectId,
        doc: DocId,
        span: (TextPos, TextPos),
        cx: &App,
    ) -> Task<Result<Excerpt>> {
        self.go(
            cx,
            move |b| async move { b.excerpt(project, doc, span).await },
        )
    }

    fn quote_to_companion(
        &self,
        project: ProjectId,
        doc: DocId,
        block: String,
        cx: &App,
    ) -> Task<Result<Quoted>> {
        self.go(cx, move |b| async move {
            b.quote_to_companion(project, doc, block).await
        })
    }

    fn quote_source(
        &self,
        link: LinkTarget,
        quote: String,
        cx: &App,
    ) -> Task<Result<Option<QuoteSource>>> {
        self.go(
            cx,
            move |b| async move { b.quote_source(link, quote).await },
        )
    }

    fn book_data(&self, project: ProjectId, doc: DocId, cx: &App) -> Task<Result<BookData>> {
        self.go(cx, move |b| async move { b.book_data(project, doc).await })
    }

    fn clear_book(
        &self,
        project: ProjectId,
        doc: DocId,
        what: BookClear,
        cx: &App,
    ) -> Task<Result<BookCleared>> {
        self.go(cx, move |b| async move {
            b.clear_book(project, doc, what).await
        })
    }

    fn trash_note(&self, project: ProjectId, id: NoteId, cx: &App) -> Task<Result<()>> {
        self.go(cx, move |b| async move { b.trash_note(project, id).await })
    }

    fn rename_item(
        &self,
        project: ProjectId,
        item: ItemId,
        name: String,
        cx: &App,
    ) -> Task<Result<()>> {
        match item {
            ItemId::Pdf(id) => self.write(cx, move |c| doc::set_title(c, id, &name)),
            ItemId::Note(id) => self.go(cx, move |b| async move {
                b.rename_note(project, id, name).await
            }),
        }
    }

    fn create_folder(
        &self,
        project: ProjectId,
        new: NewFolder,
        cx: &App,
    ) -> Task<Result<(FolderId, Arrangement)>> {
        self.go_in_line(cx, move |b| b.create_folder(project, new))
    }

    fn rename_folder(
        &self,
        project: ProjectId,
        id: FolderId,
        name: String,
        cx: &App,
    ) -> Task<Result<Arrangement>> {
        self.go_in_line(cx, move |b| b.rename_folder(project, id, &name))
    }

    fn move_entries(
        &self,
        project: ProjectId,
        moves: Vec<Move>,
        drop: Option<FolderId>,
        cx: &App,
    ) -> Task<Result<Arrangement>> {
        self.go_in_line(cx, move |b| b.move_entries(project, moves, drop))
    }

    fn progress(&self, project: ProjectId, cx: &App) -> Task<Result<ProgressData>> {
        self.read(cx, move |c| reading::progress(c, project))
    }

    fn set_stuck(&self, id: i64, stuck: bool, cx: &App) -> Task<Result<()>> {
        self.write(cx, move |c| passage::set_stuck(c, id, stuck, now_ms()))
    }

    fn mark_stuck(
        &self,
        doc: DocId,
        span: (TextPos, TextPos),
        quote: String,
        cx: &App,
    ) -> Task<Result<i64>> {
        self.go(
            cx,
            move |b| async move { b.mark_stuck(doc, span, quote).await },
        )
    }

    fn stuck(&self, doc: DocId, cx: &App) -> Task<Result<Vec<StuckMark>>> {
        self.read(cx, move |c| reading::stuck(c, doc))
    }

    fn save_attempt(
        &self,
        project: ProjectId,
        attempt: Attempt,
        cx: &App,
    ) -> Task<Result<SavedAttempt>> {
        self.go(cx, move |b| async move {
            b.save_attempt(project, attempt).await
        })
    }

    /// Bảng tìm và `Ctrl+F` cùng gọi hàm này, nên lượt mới không được hủy lượt của bên kia: mọi lượt dùng chung một
    /// `Generation`. Bỏ [`Task`] thì truy vấn còn xếp hàng không chạy nữa.
    fn search(&self, request: SearchRequest, cx: &App) -> Task<Result<SearchResults>> {
        let store = &self.backend.store;
        let reply = store.search(self.searches, move |c| reading::search(c, &request));
        cx.background_executor()
            .spawn(async move { Ok(reply.await?) })
    }

    fn search_more(
        &self,
        request: SearchRequest,
        group: GroupKey,
        offset: usize,
        cx: &App,
    ) -> Task<Result<Vec<SearchHit>>> {
        self.read(cx, move |c| {
            reading::search_more(c, &request, group, offset)
        })
    }

    /// Đọc từng đợt trang, để file dài không chiếm luồng đọc và bỏ [`Task`] là dừng ở đợt đang chạy.
    fn find_in_file(&self, item: ItemId, query: Query, cx: &App) -> Task<Result<Vec<HitPos>>> {
        let id = match item {
            ItemId::Pdf(id) => id,
            ItemId::Note(id) => {
                return self.read(cx, move |c| reading::find_in_note(c, id, &query));
            }
        };
        self.go(cx, move |b| async move {
            let query = Arc::new(query);
            let words = query.clone();
            let found = move |c: &_| search::pages_in_doc(&Fts5(c), &words, id);
            let pages: Vec<PageIx> = (b.store.read(found).await?.iter())
                .map(|hit| hit.page)
                .collect();
            let mut out = Vec::new();
            for part in pages.chunks(FIND_PAGES) {
                let (part, words) = (part.to_vec(), query.clone());
                let read = move |c: &_| reading::find_on_pages(c, id, &part, &words);
                out.extend(b.store.read(read).await?);
            }
            Ok(out)
        })
    }

    fn recent_searches(&self, cx: &App) -> Task<Result<Vec<SharedString>>> {
        self.read(cx, |c| {
            let recent = search::recent(c, RECENT_SHOWN)?;
            Ok(recent.into_iter().map(Into::into).collect())
        })
    }

    fn remember_search(&self, query: String, cx: &App) -> Task<Result<()>> {
        self.write(cx, move |c| search::remember(c, &query, now_ms()))
    }

    fn forget_search(&self, query: Option<String>, cx: &App) -> Task<Result<()>> {
        self.write(cx, move |c| search::forget(c, query.as_deref()))
    }

    fn pause_ocr(&self, paused: bool, cx: &App) -> Task<Result<()>> {
        self.backend.with_ingest(|i| match paused {
            true => i.pause(),
            false => i.resume(),
        });
        self.write(cx, move |c| meta::set_ocr_paused(c, paused))
    }

    fn retry_jobs(&self) {
        self.backend.with_ingest(Ingest::unblock);
    }

    fn retry_pages(&self, doc: DocId, cx: &App) -> Task<Result<()>> {
        self.go(cx, move |b| async move {
            b.store
                .text(move |c| page::retry_failed(c, doc, None))
                .await?;
            b.with_ingest(|i| i.retry(doc, None));
            Ok(())
        })
    }

    fn failed_pages(&self, doc: DocId, cx: &App) -> Task<Result<Vec<FailedPage>>> {
        self.read(cx, move |c| {
            let failed = page::failed(c, doc)?.into_iter();
            Ok(failed
                .map(|(page, why)| FailedPage {
                    page,
                    why: items::page_reason(&why).into(),
                })
                .collect())
        })
    }

    fn save_layout(&self, project: ProjectId, layout: SavedLayout, cx: &App) -> Task<Result<()>> {
        match serde_json::to_string(&layout) {
            Ok(json) => self.write(cx, move |c| project::set_layout(c, project, Some(&json))),
            Err(e) => Task::ready(Err(anyhow!(e))),
        }
    }

    fn save_settings(&self, settings: Settings, cx: &App) -> Task<Result<()>> {
        *lock(&self.backend.settings) = settings;
        self.go(cx, |b| async move { b.write_settings() })
    }
}

/// Hàng đợi việc nền: xem [`import`]. Tạm dừng OCR còn hiệu lực qua lần mở sau.
impl Backend {
    /// `left`: các file nhập dở của lần chạy trước.
    fn resume_work(self: &Arc<Self>, left: Vec<import::Pending>) -> Result<()> {
        if self.store.read(meta::ocr_paused).recv()? {
            self.with_ingest(Ingest::pause);
        }
        let kept = (self.store.read(|c| {
            let mut kept = HashSet::new();
            for p in project::list(c)? {
                kept.extend(
                    doc::list(c, p.id)?
                        .into_iter()
                        .map(|d| d.doc.hash.0.to_vec()),
                );
            }
            Ok(kept)
        }))
        .recv()?;
        if let Err(e) = covers::prune(self, &kept) {
            self.log.line(&format!("dọn bìa sách: {e:#}"));
        }
        let docs = self.store.read(import::unfinished).recv()?;
        self.queue_now(docs)?;
        self.resume_import(left)?;
        // Ghi chú có thể đã được sửa bằng app khác trong lúc Zbook tắt
        for p in self.store.read(project::list).recv()? {
            if p.folder.is_dir()
                && let Err(e) = self.sync_notes(&p)
            {
                self.log.line(&format!("quét ghi chú: {e:#}"));
            }
        }
        Ok(())
    }
}
