//! Đưa file vào project và vào hàng đợi của worker (07 mục 5, N1, N7).

use super::rows::Trouble;
use super::{Backend, lock};
use crate::pdf::Reading;
use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{Metadata, read_dir};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};
use zbook_core::{DocHash, DocId, FolderId, ProjectId};
use zbook_ingest::{DocJob, FileStamp, HashRun, KnownPage, Picked, View, hash_file, pick};
use zbook_store::doc::{Added, Doc, DocPath, DocState, NewDoc};
use zbook_store::{Connection, Error, doc, folder, meta, now_ms, page};
use zbook_ui::service::{AddReport, AppEvent, ImportFile, ImportPreview, PdfItem};
use zbook_ui::strings;

/// Chờ băm chừng này rồi trả kết quả; file xong sau đó tới qua [`AppEvent::PdfAdded`]. Đủ cho vài chục file thường
/// mà chưa thành "app đứng".
const WINDOW: Duration = Duration::from_millis(400);
/// Thêm đúng một file thì không có gì để hiện dần, mà bên gọi còn chờ để mở nó.
const WINDOW_FOR_ONE: Duration = Duration::from_secs(10);

/// Một file người dùng đã thả nhưng chưa vào kho.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Pending {
    project: i64,
    path: PathBuf,
    /// Thư mục trong project mà file được thả vào.
    #[serde(default)]
    folder: Option<i64>,
}

impl Pending {
    fn is(&self, project: ProjectId, path: &Path) -> bool {
        self.project == project.0 && self.path == path
    }
}

/// PDF trong những gì vừa thả, kể cả trong thư mục, và các file bỏ qua: file lẻ không phải PDF, và PDF có tên không
/// phải UTF-8 (kho không ghi lại được đường dẫn đó).
fn collect(paths: Vec<PathBuf>) -> (Vec<Picked>, Vec<PathBuf>) {
    let (mut found, mut skipped) = (Vec::new(), Vec::new());
    for path in paths {
        // Tính từ thư mục hiện tại thì lần mở sau không tìm lại được
        let path = std::path::absolute(&path).unwrap_or(path);
        if path.is_dir() {
            walk(&path, &mut found);
        } else if pick([path.clone()]).is_empty() {
            skipped.push(path);
        } else {
            found.push(path);
        }
    }
    let (found, odd): (Vec<_>, Vec<_>) = found.into_iter().partition(|p| p.to_str().is_some());
    skipped.extend(odd.into_iter().filter(|p| !pick([p.clone()]).is_empty()));
    (pick(found), skipped)
}

/// Bỏ qua thư mục ẩn, liên kết tới thư mục và thư mục không đọc được.
fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
    for e in entries {
        let hidden = e.file_name().to_string_lossy().starts_with('.');
        let Ok(kind) = e.file_type() else { continue };
        if hidden {
            continue;
        }
        if kind.is_dir() {
            walk(&e.path(), found);
        } else {
            found.push(e.path());
        }
    }
}

pub fn preview(paths: Vec<PathBuf>) -> ImportPreview {
    let only_dir = match &paths[..] {
        [one] if one.is_dir() => Some(one.clone()),
        _ => None,
    };
    let (found, skipped) = collect(paths);
    let parent = |p: &Picked| p.path.parent().map(Path::to_path_buf);
    let shared = found
        .first()
        .and_then(parent)
        .filter(|dir| found.iter().all(|p| parent(p).as_ref() == Some(dir)));
    ImportPreview {
        suggested_name: only_dir
            .or(shared)
            .and_then(|d| Some(d.file_name()?.to_string_lossy().into_owned().into())),
        pdfs: found
            .into_iter()
            .map(|p| ImportFile {
                path: p.path,
                title: p.title.into(),
                page_count: None,
            })
            .collect(),
        skipped,
    }
}

pub(super) fn pending(c: &Connection) -> zbook_store::Result<Vec<Pending>> {
    // Không đọc được thì coi như không còn việc dở: cùng lắm người dùng thả lại file
    Ok(meta::get(c, meta::PENDING_IMPORT)?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default())
}

fn set_pending(c: &Connection, list: &[Pending]) -> zbook_store::Result<()> {
    let json = (!list.is_empty()).then(|| serde_json::to_string(list));
    meta::set(c, meta::PENDING_IMPORT, json.transpose()?.as_deref())
}

/// File đã xong. Trả về thư mục mà nó được thả vào.
fn finish(
    c: &Connection,
    project: ProjectId,
    path: &Path,
) -> zbook_store::Result<Option<FolderId>> {
    let mut list = pending(c)?;
    let mine = list.iter().find(|p| p.is(project, path));
    let folder = mine.and_then(|p| p.folder).map(FolderId);
    list.retain(|p| !p.is(project, path));
    set_pending(c, &list)?;
    Ok(folder)
}

/// Thư mục có thể vừa bị gỡ trong lúc băm file, hoặc người dùng không chọn thư mục nào: khi đó PDF vào nơi nhận PDF
/// mới.
fn put(
    c: &Connection,
    project: ProjectId,
    doc: DocId,
    folder: Option<FolderId>,
) -> zbook_store::Result<()> {
    let chosen = match folder {
        Some(id) => folder::get(c, id)?.filter(|f| f.project == project),
        None => None,
    };
    let to = match chosen {
        Some(f) => Some(f.id),
        None => folder::homes(c, project)?.pdf,
    };
    folder::put_doc(c, project, doc, to, None)
}

/// PDF còn việc phải làm hoặc còn trang lỗi để thử lại, theo thứ tự project rồi thứ tự người dùng xếp.
pub fn unfinished(c: &Connection) -> zbook_store::Result<Vec<DocId>> {
    let mut docs = page::docs_to_open(c)?;
    use page::PageState::{Failed, NeedOcr, Pending};
    for state in [Pending, NeedOcr, Failed] {
        for (doc, _) in page::queue(c, state)? {
            if !docs.contains(&doc) {
                docs.push(doc);
            }
        }
    }
    Ok(docs)
}

fn known(state: page::PageState) -> zbook_ingest::PageState {
    match state {
        page::PageState::Pending => zbook_ingest::PageState::Pending,
        page::PageState::NeedOcr => zbook_ingest::PageState::NeedOcr,
        page::PageState::Ready => zbook_ingest::PageState::Ready,
        page::PageState::Failed => zbook_ingest::PageState::Failed,
    }
}

/// Việc của một PDF, cùng mọi nơi có thể có file. `None` khi mọi trang đã có chữ. `again`: người dùng vừa xin mở lại
/// file hỏng.
fn job(
    c: &Connection,
    id: DocId,
    again: bool,
) -> zbook_store::Result<Option<(doc::Doc, Vec<DocPath>, DocJob)>> {
    let Some(d) = doc::get(c, id)? else {
        return Ok(None);
    };
    // Khóa hoặc hỏng thì chờ người dùng
    let recheck = again && d.state == DocState::Broken;
    let waits = matches!(d.state, DocState::Locked | DocState::Broken) && !recheck;
    if waits || doc::projects_of(c, id)?.is_empty() {
        return Ok(None);
    }
    let mut pages: Vec<KnownPage> = page::list(c, id)?
        .into_iter()
        .map(|p| KnownPage {
            state: known(p.state),
            tries: p.tries,
        })
        .collect();
    let opened = d.state != DocState::Checking && d.page_count == Some(pages.len() as u32);
    if !opened {
        pages.clear();
    }
    let done = |p: &KnownPage| p.state == zbook_ingest::PageState::Ready;
    if opened && pages.iter().all(done) && !recheck {
        return Ok(None);
    }
    let job = DocJob {
        doc: id,
        path: PathBuf::new(),
        password: None,
        pages,
        want_outline: page::outline(c, id)?.is_none(),
        want_language: page::lang(c, id)?.is_none(),
        recheck,
    };
    Ok(Some((d, doc::paths(c, id)?, job)))
}

pub(super) fn mtime(m: &Metadata) -> i64 {
    let since = m.modified().map(|t| t.duration_since(UNIX_EPOCH));
    since.map_or(0, |t| match t {
        Ok(d) => d.as_millis() as i64,
        Err(before) => -(before.duration().as_millis() as i64),
    })
}

impl Reading for Backend {
    fn set_views(&self, views: Vec<View>) {
        self.with_ingest(|i| i.set_views(views));
    }

    fn reopen(self: Arc<Self>, doc: DocId, password: Option<String>) {
        let backend = self.clone();
        let run = move || {
            if let Err(e) = backend.read_again(doc, password) {
                backend.log.line(&format!("mở lại PDF {}: {e:#}", doc.0));
            }
        };
        let started = std::thread::Builder::new().name("reopen".into()).spawn(run);
        if let Err(e) = started {
            self.log.line(&format!("mở lại PDF {}: {e}", doc.0));
        }
    }
}

impl Backend {
    pub(super) async fn add_pdfs(
        self: Arc<Self>,
        project: ProjectId,
        paths: Vec<PathBuf>,
        folder: Option<FolderId>,
    ) -> Result<AddReport> {
        let (files, skipped) = collect(paths);
        let window = if files.len() == 1 {
            WINDOW_FOR_ONE
        } else {
            WINDOW
        };
        let new: Vec<Pending> = files
            .iter()
            .map(|p| Pending {
                project: project.0,
                path: p.path.clone(),
                folder: folder.map(|f| f.0),
            })
            .collect();
        // Ghi lại trước khi băm: app tắt giữa chừng thì lần mở sau làm tiếp
        self.store
            .user(move |c| {
                let mut list = pending(c)?;
                for p in new {
                    list.retain(|old| !old.is(project, &p.path));
                    list.push(p);
                }
                set_pending(c, &list)
            })
            .await?;
        let report = Arc::new(Mutex::new(Some(AddReport {
            skipped,
            ..AddReport::default()
        })));
        // `done` đóng khi luồng nhập kết thúc
        let (alive, done) = flume::bounded::<()>(0);
        let (backend, open) = (self.clone(), report.clone());
        std::thread::Builder::new()
            .name("import".into())
            .spawn(move || {
                let _alive = alive;
                backend.import(project, files, &open);
            })?;
        let _ = done.recv_timeout(window);
        let mut report = lock(&report).take().unwrap_or_default();
        // File nhỏ có thể đã trích chữ xong trong lúc chờ
        for item in &mut report.added {
            *item = self.pdf(project, item.id)?;
        }
        Ok(report)
    }

    /// Thêm nốt các file bị bỏ dở ở lần chạy trước.
    pub(super) fn resume_import(self: &Arc<Self>, mut left: Vec<Pending>) -> Result<()> {
        while let Some(first) = left.first().map(|p| p.project) {
            let (mine, rest) = left.into_iter().partition(|p| p.project == first);
            left = rest;
            let files = pick(mine.into_iter().map(|p: Pending| p.path));
            self.import(ProjectId(first), files, &Mutex::new(None));
        }
        Ok(())
    }

    /// Băm và thêm theo đúng thứ tự đã thả. `report` còn mở thì ghi vào đó, đã lấy đi thì báo bằng sự kiện.
    fn import(
        self: &Arc<Self>,
        project: ProjectId,
        files: Vec<Picked>,
        report: &Mutex<Option<AddReport>>,
    ) {
        let mut failed = Vec::new();
        if let Err(e) = self.import_all(project, &files, report, &mut failed) {
            self.log.line(&format!("nhập PDF: {e:#}"));
            // Đang đóng app: danh sách dở còn trong kho, lần mở sau làm tiếp
            if !matches!(e.downcast_ref(), Some(Error::Closed)) {
                self.send(AppEvent::Failed(strings::failed(&format!("{e:#}")).into()));
            }
        }
        if !failed.is_empty() {
            self.send(AppEvent::Failed(strings::unreadable(&failed).into()));
        }
    }

    fn import_all(
        self: &Arc<Self>,
        project: ProjectId,
        files: &[Picked],
        report: &Mutex<Option<AddReport>>,
        failed: &mut Vec<String>,
    ) -> Result<()> {
        let run = HashRun::start(files.iter().map(|p| p.path.clone()).collect())?;
        let (mut early, mut next) = (BTreeMap::new(), 0);
        for hashed in run.results() {
            early.insert(hashed.index, hashed.stamp);
            while let Some(stamp) = early.remove(&next) {
                let file = &files[next];
                next += 1;
                match stamp {
                    Ok(stamp) => self.import_one(project, file, stamp, report)?,
                    Err(e) => {
                        self.log.line(&format!("không đọc được file vừa thêm: {e}"));
                        failed.push(file.title.clone());
                        let path = file.path.clone();
                        (self.store.user(move |c| finish(c, project, &path))).recv()?;
                    }
                }
            }
        }
        Ok(())
    }

    fn import_one(
        self: &Arc<Self>,
        project: ProjectId,
        file: &Picked,
        stamp: FileStamp,
        report: &Mutex<Option<AddReport>>,
    ) -> Result<()> {
        let new = NewDoc {
            hash: stamp.hash,
            title: file.title.clone(),
            path: file.path.clone(),
            size: stamp.size,
            mtime: stamp.mtime,
        };
        let (id, added) = self
            .store
            .user(move |c| {
                let folder = finish(c, project, &new.path)?;
                let (id, added) = doc::add(c, project, &new, now_ms())?;
                // PDF từng gỡ mà không chỉ chỗ mới thì về đúng chỗ cũ
                let placed = match added {
                    Added::AlreadyInProject => true,
                    Added::Restored => folder.is_none(),
                    Added::New | Added::Known => false,
                };
                if !placed {
                    put(c, project, id, folder)?;
                }
                Ok((id, added))
            })
            .recv()?;
        if added == Added::AlreadyInProject {
            if let Some(r) = &mut *lock(report)
                && !r.duplicates.contains(&id)
            {
                r.duplicates.push(id);
            }
            // Có thể vừa thả lại từ chỗ mới, sau khi chỗ cũ mất
            self.queue_now(vec![id])?;
            self.tell_pdf(id)?;
            return Ok(());
        }
        let item = self.pdf(project, id)?;
        if let current = &mut *lock(&self.current)
            && current.project == Some(project)
        {
            current.docs.push(id);
        }
        match &mut *lock(report) {
            Some(r) => r.added.push(item),
            None => self.send(AppEvent::PdfAdded { project, item }),
        }
        self.queue_now(vec![id])
    }

    pub(super) async fn queue(self: &Arc<Self>, docs: Vec<DocId>) -> Result<()> {
        // Có thể phải băm lại file lớn, nên không giữ luồng của giao diện lại chờ
        let backend = self.clone();
        std::thread::Builder::new()
            .name("queue".into())
            .spawn(move || {
                if let Err(e) = backend.queue_now(docs) {
                    backend.log.line(&format!("xếp hàng PDF: {e:#}"));
                }
            })?;
        Ok(())
    }

    /// Đưa các PDF còn việc vào hàng đợi. File không thấy thì thôi: hàng ở sidebar đã ghi "Thiếu file".
    pub(super) fn queue_now(&self, docs: Vec<DocId>) -> Result<()> {
        self.queue_with(docs, None, false)?;
        Ok(())
    }

    /// File khóa vừa có mật khẩu thì làm tiếp phần còn lại. File hỏng thì vẫn là hỏng tới khi worker mở được: app
    /// không được mở nó trước worker (07 mục 5.1).
    fn read_again(&self, id: DocId, password: Option<String>) -> Result<()> {
        self.store
            .user(move |c| match doc::get(c, id)? {
                Some(d) if d.state == DocState::Locked => {
                    // Biết số trang rồi thì trang đã đọc xong vẫn dùng được
                    let known = d.page_count.map_or(DocState::Checking, |_| DocState::Ok);
                    doc::set_state(c, id, known, None)
                }
                _ => Ok(()),
            })
            .recv()?;
        self.tell_pdf(id)?;
        if !self.queue_with(vec![id], password, true)? {
            // Không có gì để làm, như khi file vừa biến mất: hàng tự nói
            self.tell_pdf(id)?;
        }
        Ok(())
    }

    /// `false`: không file nào có việc.
    fn queue_with(&self, docs: Vec<DocId>, password: Option<String>, again: bool) -> Result<bool> {
        let _one = lock(&self.files);
        let found = self
            .store
            .read(move |c| {
                docs.into_iter()
                    .filter_map(|id| job(c, id, again).transpose())
                    .collect::<zbook_store::Result<Vec<_>>>()
            })
            .recv()?;
        let mut queued = false;
        for (d, paths, mut job) in found {
            if let Some(path) = self.find_file(&d, &paths)? {
                job.path = path;
                job.password.clone_from(&password);
                // Chỉ còn trang lỗi thì file nằm chờ người dùng bấm thử lại
                let failed = |p: &KnownPage| p.state == zbook_ingest::PageState::Failed;
                let idle = |p: &KnownPage| failed(p) || p.state == zbook_ingest::PageState::Ready;
                queued |= job.recheck || job.pages.is_empty() || !job.pages.iter().all(idle);
                self.with_ingest(|i| i.add(vec![job]));
            }
        }
        // File mới vào nằm cuối hàng, nên xếp lại mỗi lần thêm
        let order = lock(&self.current).docs.clone();
        self.with_ingest(|i| i.set_order(order));
        Ok(queued)
    }

    /// So file trên đĩa của project đang mở với kho: file đã đổi nội dung thì hỏi, file vừa trở về chỗ cũ thì làm
    /// tiếp. Chạy ở nền, một lượt mỗi lúc; hỏi giữa lượt đang chạy thì có thêm đúng một lượt sau nó.
    pub(super) fn check_files(self: &Arc<Self>) -> Result<()> {
        let asked = &mut *lock(&self.checking);
        if let Checking::Once | Checking::Again = asked {
            *asked = Checking::Again;
            return Ok(());
        }
        let backend = self.clone();
        std::thread::Builder::new()
            .name("check-files".into())
            .spawn(move || {
                loop {
                    let docs = lock(&backend.current).docs.clone();
                    if let Err(e) = backend.check_docs(docs) {
                        backend.log.line(&format!("so file PDF: {e:#}"));
                    }
                    let asked = &mut *lock(&backend.checking);
                    match asked {
                        Checking::Again => *asked = Checking::Once,
                        _ => {
                            *asked = Checking::No;
                            return;
                        }
                    }
                }
            })?;
        *asked = Checking::Once;
        Ok(())
    }

    fn check_docs(&self, docs: Vec<DocId>) -> Result<()> {
        let mut back = Vec::new();
        for id in docs {
            let _one = lock(&self.files);
            let read = move |c: &Connection| Ok(doc::get(c, id)?.zip(Some(doc::paths(c, id)?)));
            let Some((d, paths)) = self.store.read(read).recv()? else {
                continue;
            };
            if self.rows.has_retry(id) {
                // Tự thử mỗi lần đổi cửa sổ thì hàng của nó nhấp nháy mãi
                continue;
            }
            let idle = self.rows.trouble(id).is_some() || self.rows.was_absent(id);
            if self.find_file(&d, &paths)?.is_some() && idle {
                back.push(id);
            }
        }
        if back.is_empty() {
            return Ok(());
        }
        self.queue_now(back)
    }

    /// Nơi đọc được PDF này, nếu có. Khác lần trước thì báo giao diện.
    fn find_file(&self, d: &Doc, paths: &[DocPath]) -> Result<Option<PathBuf>> {
        let was_absent = self.rows.was_absent(d.id);
        let (path, trouble) = match self.locate(d, paths)? {
            Located::At(path) => (Some(path), None),
            Located::Nowhere => (None, None),
            Located::Unusable(why) => (None, Some(why)),
        };
        let absent = path.is_none() && trouble.is_none();
        if let Some(trouble) = &trouble
            && self.rows.trouble(d.id).as_ref() != Some(trouble)
        {
            // Log ghi số hiệu chứ không ghi tên file, vì có thể được gửi đi
            self.log.line(&match trouble {
                Trouble::Changed(_) => format!("file của PDF {} đã đổi nội dung", d.id.0),
                Trouble::Unreadable(why) => format!("không đọc được PDF {}: {why}", d.id.0),
            });
        }
        if let Some(Trouble::Changed(_)) = trouble {
            // Chữ của bản mới không được lẫn vào bản cũ
            self.with_ingest(|i| i.remove(d.id));
        }
        if self.rows.set_trouble(d.id, trouble) || absent != was_absent {
            self.tell_pdf(d.id)?;
        }
        Ok(path)
    }

    /// Nơi đang có đúng nội dung này. Giờ sửa hoặc kích thước khác thì băm lại rồi mới tin.
    fn locate(&self, d: &Doc, paths: &[DocPath]) -> Result<Located> {
        // Khác nội dung thì hỏi, nên nó thắng lỗi đọc ở chỗ khác
        let (mut changed, mut unread) = (None, None);
        for p in paths {
            let Ok(m) = std::fs::metadata(&p.path) else {
                continue;
            };
            let (size, mtime) = (m.len(), mtime(&m));
            let moved = (size, mtime) != (p.size, p.mtime);
            if moved {
                match self.hash_now(&p.path, size, mtime) {
                    Ok(hash) if hash == d.hash => {}
                    Ok(_) => {
                        changed.get_or_insert(p.path.clone());
                        continue;
                    }
                    Err(e) => {
                        unread = Some(e.to_string());
                        continue;
                    }
                }
            }
            if moved || changed.is_some() || unread.is_some() {
                // Hàng của PDF lấy chỗ thấy gần nhất, nên chỗ này phải mới hơn các chỗ vừa bỏ qua
                let (id, path) = (d.id, p.path.clone());
                self.store
                    .user(move |c| doc::add_path(c, id, &path, size, mtime, now_ms()))
                    .recv()?;
            }
            return Ok(Located::At(p.path.clone()));
        }
        // File người dùng vừa chỉ vào không nằm trong kho
        if changed.is_none()
            && let Some(Trouble::Changed(picked)) = self.rows.trouble(d.id)
            && picked.is_file()
        {
            changed = Some(picked);
        }
        Ok(match (changed, unread) {
            (Some(path), _) => Located::Unusable(Trouble::Changed(path)),
            (None, Some(why)) => Located::Unusable(Trouble::Unreadable(why)),
            (None, None) => Located::Nowhere,
        })
    }

    /// Hash của file đang có kích thước và giờ sửa này. Mỗi lần cửa sổ được chọn lại hỏi, nên không băm lại từ đầu.
    fn hash_now(&self, path: &Path, size: u64, mtime: i64) -> std::io::Result<DocHash> {
        if let Some(old) = lock(&self.hashed).get(path)
            && (old.size, old.mtime) == (size, mtime)
        {
            return Ok(old.hash);
        }
        let now = hash_file(path, &AtomicBool::new(false))?;
        let hash = now.hash;
        lock(&self.hashed).insert(path.to_owned(), now);
        Ok(hash)
    }

    /// Người dùng nhận file đã đổi nội dung làm bản mới của `id`. Trả về hàng của PDF giữ nội dung ấy, xem
    /// [`doc::replace`].
    pub(super) async fn replace_pdf(
        self: Arc<Self>,
        project: ProjectId,
        id: DocId,
    ) -> Result<PdfItem> {
        let kept = self.swap_file(id)?;
        self.tell_pdf(kept)?;
        self.queue(vec![kept]).await?;
        self.pdf(project, kept)
    }

    fn swap_file(&self, id: DocId) -> Result<DocId> {
        let _one = lock(&self.files);
        let Some(Trouble::Changed(path)) = self.rows.trouble(id) else {
            // Bản cũ vừa trở lại
            return Ok(id);
        };
        let new = hash_file(&path, &AtomicBool::new(false))
            .with_context(|| format!("không đọc được {}", path.display()))?;
        let (kept, same) = self
            .store
            .user(move |c| {
                let old = doc::get(c, id)?.ok_or(Error::NotFound("PDF"))?;
                let kept = doc::replace(c, id, &new.hash, &path, new.size, new.mtime, now_ms())?;
                Ok((kept, old.hash == new.hash))
            })
            .recv()?;
        self.rows.set_trouble(id, None);
        if !same {
            self.blocked.clear(id);
            self.with_ingest(|i| i.remove(id));
            self.store.text(move |c| page::drop_doc(c, id)).recv()?;
        }
        if kept != id {
            let current = &mut *lock(&self.current);
            current.docs.retain(|d| *d != kept);
            for d in &mut current.docs {
                if *d == id {
                    *d = kept;
                }
            }
        }
        Ok(kept)
    }

    /// Người dùng chỉ vào `path` là file của PDF này. `false`: nội dung khác, hàng của nó giờ hỏi có thay không.
    pub(super) fn point_to(&self, id: DocId, path: PathBuf) -> Result<bool> {
        let _one = lock(&self.files);
        let now = hash_file(&path, &AtomicBool::new(false))
            .with_context(|| format!("không đọc được {}", path.display()))?;
        let at = path.clone();
        let same = self
            .store
            .user(move |c| {
                let d = doc::get(c, id)?.ok_or(Error::NotFound("PDF"))?;
                if d.hash != now.hash {
                    return Ok(false);
                }
                doc::add_path(c, id, &at, now.size, now.mtime, now_ms())?;
                Ok(true)
            })
            .recv()?;
        let trouble = (!same).then_some(Trouble::Changed(path));
        self.rows.set_trouble(id, trouble);
        Ok(same)
    }
}

/// Lượt so file trên đĩa với kho.
#[derive(Default)]
pub(super) enum Checking {
    #[default]
    No,
    Once,
    /// Vừa hỏi lại giữa lượt đang chạy.
    Again,
}

enum Located {
    At(PathBuf),
    Nowhere,
    /// Có file ở chỗ đó nhưng không lấy chữ từ nó được.
    Unusable(Trouble),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_opened_and_other_files_are_listed() {
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| dir.path().join(p);
        std::fs::create_dir_all(at("Sách/b")).unwrap();
        std::fs::create_dir_all(at("Sách/.git")).unwrap();
        for f in [
            "Sách/b/2.pdf",
            "Sách/1.PDF",
            "Sách/anh.png",
            "Sách/.git/x.pdf",
            "ghi.txt",
        ] {
            std::fs::write(at(f), "").unwrap();
        }
        let p = preview(vec![at("Sách")]);
        let titles: Vec<_> = p.pdfs.iter().map(|f| f.title.as_ref()).collect();
        assert_eq!(titles, ["1", "2"]);
        assert_eq!(p.suggested_name.as_deref(), Some("Sách"));
        assert!(p.skipped.is_empty(), "file lạ trong thư mục không cần nhắc");

        let p = preview(vec![at("Sách/1.PDF"), at("ghi.txt")]);
        assert_eq!(p.suggested_name.as_deref(), Some("Sách"));
        assert_eq!(p.skipped, [at("ghi.txt")]);
    }
}
