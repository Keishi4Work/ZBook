//! Ghi chú: giữ danh sách trong kho khớp với các file `.md` trong thư mục project. Nội dung file do
//! [`NoteService`](zbook_store::notes::NoteService) lo; ở đây không bao giờ ghi đè file nào.

use super::{Backend, files, items, lock};
use anyhow::{Context, Result, anyhow};
use std::collections::VecDeque;
use std::fs::{OpenOptions, read_dir};
use std::io;
use std::path::{Path, PathBuf};
use zbook_core::{DocId, FolderId, NoteId, ProjectId};
use zbook_store::notes::NoteRef;
use zbook_store::notes::names::AUX_PREFIX;
use zbook_store::notes::service::wait;
use zbook_store::notes::text::{Hash, decode};
use zbook_store::project::Project;
use zbook_store::{Connection, Error, doc, folder, note, note_key, now_ms, project, project_file};
use zbook_ui::service::{AppEvent, NoteItem};
use zbook_ui::strings;

/// Không quét quá chừng này thư mục: người dùng có thể chọn cả thư mục nhà làm project.
const MAX_DIRS: usize = 1000;

/// Các file `.md` trong thư mục project và các thư mục con, tính từ thư mục project, theo thứ tự tên. Bỏ qua thư mục
/// ẩn, liên kết tới thư mục và project khác nằm lồng bên trong.
pub fn scan(dir: &Path) -> io::Result<Vec<String>> {
    let mut found = Vec::new();
    let mut dirs = VecDeque::from([None::<String>]);
    let mut seen = 0;
    while let Some(at) = dirs.pop_front() {
        let here = at.as_ref().map_or(dir.to_path_buf(), |rel| dir.join(rel));
        let entries = match read_dir(&here).and_then(Iterator::collect::<io::Result<Vec<_>>>) {
            Ok(entries) => entries,
            // Thư mục con không đọc được thì chỉ thiếu phần đó
            Err(_) if at.is_some() => continue,
            Err(e) => return Err(e),
        };
        if at.is_some() && entries.iter().any(|e| e.file_name() == ".zbook") {
            continue;
        }
        for entry in entries {
            // Tên không phải UTF-8 thì không link tới được: bỏ qua, file vẫn nguyên
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if name.starts_with('.') || name.starts_with(AUX_PREFIX) {
                continue;
            }
            let rel = folder::join(at.as_deref(), &name);
            let md = Path::new(&name)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("md"));
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                seen += 1;
                if seen <= MAX_DIRS && folder::is_valid(&rel) {
                    dirs.push_back(Some(rel));
                }
            } else if md && entry.path().is_file() {
                found.push(rel);
            }
        }
    }
    found.sort_by_cached_key(|n| (note_key(n), n.clone()));
    Ok(found)
}

/// Đường dẫn như trong kho, luôn ngăn bằng `/`, và tên hiển thị của một file note.
pub fn rel_and_title(rel: &Path) -> (String, String) {
    let parts: Vec<_> = rel.iter().map(|p| p.to_string_lossy()).collect();
    let title = rel.file_stem().unwrap_or_default();
    (parts.join("/"), title.to_string_lossy().into_owned())
}

fn file_name(rel: &str) -> &str {
    rel.rsplit_once('/').map_or(rel, |(_, name)| name)
}

impl Backend {
    /// Ghi chú vừa đóng. File của nó từng biến mất lúc đang mở thì quét lại để gỡ khỏi danh sách.
    pub(super) fn note_closed(&self, id: NoteId) -> Result<()> {
        let project = self.note_now(id)?.project;
        let folder = self.project_now(project)?.folder;
        self.folder_changed(&folder)
    }

    /// Tên file, dạng [`note_key`], của các ghi chú còn chữ trong nháp.
    pub(super) fn drafted(&self, p: &Project) -> Result<Vec<String>> {
        let (drafts, _) = wait(self.notes.all_drafts())?;
        Ok(drafts
            .iter()
            .filter(|d| d.file.project_uuid == p.uuid)
            .map(|d| note_key(&rel_and_title(&d.file.note_path).0))
            .collect())
    }

    pub(super) fn note_ref(p: &Project, n: &note::Note) -> NoteRef {
        NoteRef {
            id: zbook_store::notes::NoteId(n.id.0),
            project_uuid: p.uuid.clone(),
            project_dir: p.folder.clone(),
            rel_path: PathBuf::from(&n.rel_path),
            fresh: false,
        }
    }

    pub(super) fn project_now(&self, id: ProjectId) -> Result<Project> {
        self.store
            .read(move |c| project::get(c, id))
            .recv()?
            .context("không thấy project này")
    }

    pub(super) fn note_now(&self, id: NoteId) -> Result<note::Note> {
        self.store
            .read(move |c| note::get(c, id))
            .recv()?
            .context("không thấy ghi chú này")
    }

    /// Đọc lại thư mục: thêm note mới, nhận ra note bị đổi tên ngoài app, gỡ mềm note đã mất file, và lập chỉ mục các
    /// note có nội dung mới.
    pub(super) fn sync_notes(&self, p: &Project) -> Result<()> {
        let _one = lock(&self.sync);
        self.sync_rows(p)?;
        if !project_file::looks_unmounted(&p.folder) {
            self.settle_folders(p)?;
        }
        Ok(())
    }

    fn sync_rows(&self, p: &Project) -> Result<()> {
        let names = scan(&p.folder).with_context(|| p.folder.display().to_string())?;
        let id = p.id;
        self.folders_moved(p, &names)?;
        let mut rows = self.store.read(move |c| note::list(c, id)).recv()?;
        let mut new = Vec::new();
        for (name, row) in self.pair(p, names, &mut rows)? {
            match (std::fs::read(p.folder.join(&name)), row) {
                (Ok(bytes), Some(n)) => self.note_text(id, &n, &bytes)?,
                (Ok(bytes), None) => new.push((name, bytes)),
                // Vừa bị xóa thì chính lần xóa đó gây ra lượt quét sau; không đọc được thì giữ như đang có
                (Err(e), _) => self.log.line(&format!("đọc ghi chú: {e}")),
            }
        }
        // Còn lại trong `rows` là note không còn file ở chỗ cũ
        for (name, bytes) in new {
            let hash = Hash::of(&bytes).0;
            // File trống giống nhau hết nên không nói lên điều gì
            let same = |n: &note::Note| !bytes.is_empty() && n.content_hash == Some(hash);
            let kept_name = |n: &note::Note| file_name(&n.rel_path) == file_name(&name);
            let moved = (rows.iter().position(|n| same(n) && kept_name(n)))
                .or_else(|| rows.iter().position(same));
            let n = match moved {
                Some(i) => self.note_moved(p, rows.swap_remove(i).id, &name)?,
                None => {
                    let (rel, title) = rel_and_title(Path::new(&name));
                    let add = move |c: &Connection| {
                        let id = match note::revive(c, id, &rel, hash)? {
                            Some(old) => old,
                            None => note::create(c, id, &rel, &title)?,
                        };
                        note::get(c, id)?.ok_or(Error::NotFound("note"))
                    };
                    self.store.user(add).recv()?
                }
            };
            self.note_text(id, &n, &bytes)?;
        }
        if !rows.is_empty() && project_file::looks_unmounted(&p.folder) {
            self.log.line("thư mục project trống, chưa gỡ ghi chú nào");
            return Ok(());
        }
        // Nằm ở chỗ lượt quét không tới, như một thư mục con không đọc được: file còn thì ghi chú còn
        rows.retain(|gone| !p.folder.join(&gone.rel_path).is_file());
        // Đang mở thì người dùng còn chữ trong tay và được hỏi phải làm gì; đóng rồi mới gỡ
        rows.retain(|gone| !self.open_notes.keep(gone.id));
        if rows.is_empty() {
            return Ok(());
        }
        // Còn nháp thì phải giữ lối vào để lấy lại chữ. Ghi chú vừa đóng xong có thể còn chữ chưa kịp vào nháp
        self.notes.flush();
        let drafted = self.drafted(p)?;
        for gone in rows {
            let id = gone.id;
            if drafted.contains(&note_key(&gone.rel_path)) {
                continue;
            }
            self.store
                .user(move |c| note::remove(c, id, now_ms()))
                .recv()?;
            self.store.text(move |c| note::unindex(c, id)).recv()?;
        }
        Ok(())
    }

    /// Ghép tên file với dòng trong kho, lấy các dòng ghép được ra khỏi `rows`. Tên y hệt đi trước: trên Linux
    /// `Bài.md` và `bài.md` là hai file, còn kho chỉ giữ được một.
    fn pair(
        &self,
        p: &Project,
        names: Vec<String>,
        rows: &mut Vec<note::Note>,
    ) -> Result<Vec<(String, Option<note::Note>)>> {
        let mut pairs: Vec<_> = names
            .into_iter()
            .map(|name| {
                let same = rows.iter().position(|n| n.rel_path == name);
                (name, same.map(|i| rows.swap_remove(i)))
            })
            .collect();
        let taken: Vec<String> = pairs
            .iter()
            .filter(|(_, row)| row.is_some())
            .map(|(name, _)| note_key(name))
            .collect();
        pairs.retain(|(name, row)| row.is_some() || !taken.contains(&note_key(name)));
        pairs.dedup_by_key(|(name, _)| note_key(name));
        for (name, row) in &mut pairs {
            let key = note_key(name);
            let renamed = || rows.iter().position(|n| note_key(&n.rel_path) == key);
            if row.is_none()
                && let Some(i) = renamed()
            {
                *row = Some(self.note_moved(p, rows.swap_remove(i).id, name)?);
            }
        }
        Ok(pairs)
    }

    /// Ghi nhận tên file mới của một note đã có. Editor đang mở nó, nếu có, ghi tiếp vào chỗ mới.
    fn note_moved(&self, p: &Project, id: NoteId, name: &str) -> Result<note::Note> {
        let (rel, title) = rel_and_title(Path::new(name));
        let was = self.note_now(id)?.rel_path;
        let row = self.store.user(move |c| {
            note::rename(c, id, &rel, &title)?;
            note::get(c, id)?.ok_or(Error::NotFound("note"))
        });
        let row = row.recv()?;
        if let Err(e) = wait(self.notes.follow(Self::note_ref(p, &row), was.into())) {
            self.log.line(&format!("theo ghi chú vừa dời: {e}"));
        }
        Ok(row)
    }

    /// Đường lưu báo note đang ở `rel_path`. Tin tới chậm có thể nói về một chỗ cũ, nên đối chiếu với đĩa.
    pub(super) fn note_renamed(&self, id: NoteId, rel_path: &Path) -> Result<()> {
        {
            let _one = lock(&self.sync);
            let n = self.note_now(id)?;
            let p = self.project_now(n.project)?;
            let there = |rel: &Path| p.folder.join(rel).is_file();
            let (rel, title) = rel_and_title(rel_path);
            if n.rel_path != rel && (there(rel_path) || !there(Path::new(&n.rel_path))) {
                let project = n.project;
                self.store
                    .user(move |c| {
                        note::rename(c, id, &rel, &title)?;
                        match folder::parent(&rel) {
                            Some(dir) => folder::ensure(c, project, dir).map(drop),
                            None => Ok(()),
                        }
                    })
                    .recv()?;
            }
        }
        self.tell_note(id)
    }

    /// Ghi nhận nội dung đang có trên đĩa, nếu khác lần trước hoặc chưa có trong chỉ mục.
    fn note_text(&self, project: ProjectId, n: &note::Note, bytes: &[u8]) -> Result<()> {
        let (id, hash) = (n.id, Hash::of(bytes).0);
        if n.content_hash != Some(hash) {
            self.store
                .user(move |c| note::set_content_hash(c, id, hash))
                .recv()?;
        }
        let indexed = self.store.read(move |c| note::indexed(c, id)).recv()?;
        if indexed == Some(hash) {
            return Ok(());
        }
        // Không phải chữ thì vẫn hiện trong danh sách, chỉ không tìm được bên trong
        let text = decode(bytes).map(|(text, _)| text).unwrap_or_default();
        self.store
            .text(move |c| note::index(c, id, project, hash, &text))
            .recv()?;
        Ok(())
    }

    pub(super) fn index_note(&self, id: NoteId, hash: [u8; 32], text: String) -> Result<()> {
        let n = self.note_now(id)?;
        self.store
            .text(move |c| note::index(c, id, n.project, hash, &text))
            .recv()?;
        Ok(())
    }

    fn note_item(&self, id: NoteId) -> Result<(ProjectId, NoteItem)> {
        let n = self.note_now(id)?;
        let p = self.project_now(n.project)?;
        Ok((p.id, self.item_of(&p, n)?))
    }

    fn item_of(&self, p: &Project, n: note::Note) -> Result<NoteItem> {
        let id = p.id;
        let folders = self.store.read(move |c| folder::list(c, id)).recv()?;
        let tree = items::Tree::new(&folders);
        Ok(files::check_note(items::note_item(&p.folder, &tree, n)))
    }

    pub(super) fn tell_note(&self, id: NoteId) -> Result<()> {
        let (project, item) = self.note_item(id)?;
        self.send(AppEvent::Note { project, item });
        Ok(())
    }

    pub(super) fn folder_changed(&self, dir: &Path) -> Result<()> {
        let Some(id) = lock(&self.current).project else {
            return Ok(());
        };
        let p = self.project_now(id)?;
        // Cả thư mục biến mất (rút ổ, đổi tên) thì không được coi là mọi note đã bị xóa
        if p.folder != dir || !p.folder.is_dir() {
            return Ok(());
        }
        self.sync_notes(&p)?;
        let now = self.arrangement(&p, Vec::new())?;
        self.send(AppEvent::Notes {
            project: id,
            items: now.notes,
            folders: now.folders,
            rev: now.rev,
        });
        Ok(())
    }

    pub(super) async fn create_note(
        &self,
        project: ProjectId,
        title: String,
        folder: Option<FolderId>,
    ) -> Result<NoteItem> {
        // Watcher không được thấy file trước khi có dòng trong kho
        let _one = lock(&self.sync);
        self.new_note(project, &title, folder)
    }

    /// `folder` là `None` thì vào nơi nhận ghi chú mới. Bên gọi phải đang giữ `sync`.
    fn new_note(
        &self,
        project: ProjectId,
        title: &str,
        folder: Option<FolderId>,
    ) -> Result<NoteItem> {
        let p = self.project_now(project)?;
        let folder = match folder {
            Some(id) => Some(id),
            None => {
                let homes = self.store.read(move |c| folder::homes(c, project));
                homes.recv()?.note
            }
        };
        let dir = self.dir_of(project, folder)?.unwrap_or_default();
        std::fs::create_dir_all(&p.folder)
            .with_context(|| format!("không tạo được {}", p.folder.display()))?;
        let rel = wait(
            self.notes
                .free_name(p.folder.clone(), dir.into(), title.to_owned()),
        )?;
        let path = p.folder.join(&rel);
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .with_context(|| format!("không tạo được {}", path.display()))?;
        let (rel, title) = rel_and_title(&rel);
        let n = self
            .store
            .user(move |c| {
                let id = note::create(c, project, &rel, &title)?;
                note::get(c, id)
            })
            .recv()?
            .context("không thấy ghi chú vừa tạo")?;
        self.note_text(project, &n, &[])?;
        self.item_of(&p, n)
    }

    pub(super) async fn companion_note(&self, project: ProjectId, id: DocId) -> Result<NoteItem> {
        // Bấm hai lần liền nhau vẫn chỉ ra một ghi chú
        let _one = lock(&self.sync);
        let d = self
            .store
            .read(move |c| Ok(doc::list(c, project)?.into_iter().find(|d| d.doc.id == id)))
            .recv()?
            .context("PDF không còn trong project")?;
        if let Some(n) = d.companion_note {
            return Ok(self.note_item(n)?.1);
        }
        // PDF được xếp theo chủ đề thì ghi chú kèm nằm cùng chỗ; còn trong nơi chỉ chứa PDF thì về nơi của ghi chú
        let beside = self
            .store
            .read(move |c| {
                let Some(at) = d.folder else { return Ok(None) };
                let home = match folder::homes(c, project)?.pdf {
                    Some(home) => folder::get(c, home)?,
                    None => None,
                };
                let at = folder::get(c, at)?;
                let shelved = home.zip(at.as_ref()).is_some_and(|(home, at)| {
                    at.id == home.id || folder::is_inside(&at.rel_path, &home.rel_path)
                });
                Ok(at.filter(|_| !shelved).map(|f| f.id))
            })
            .recv()?;
        let item = self.new_note(project, &strings::companion_title(&d.doc.title), beside)?;
        let n = item.id;
        self.store
            .user(move |c| doc::set_companion(c, project, id, Some(n)))
            .recv()?;
        Ok(item)
    }

    pub(super) async fn trash_note(&self, project: ProjectId, id: NoteId) -> Result<()> {
        let _one = lock(&self.sync);
        let p = self.project_now(project)?;
        let n = self.note_now(id)?;
        self.trash(&p, &n)
    }

    /// Bên gọi phải đang giữ `sync`.
    pub(super) fn trash(&self, p: &Project, n: &note::Note) -> Result<()> {
        let id = n.id;
        wait(self.notes.delete(Self::note_ref(p, n))).map_err(|e| anyhow!("{e}"))?;
        self.store
            .user(move |c| note::remove(c, id, now_ms()))
            .recv()?;
        self.store.text(move |c| note::unindex(c, id)).recv()?;
        Ok(())
    }

    pub(super) async fn rename_note(
        &self,
        project: ProjectId,
        id: NoteId,
        name: String,
    ) -> Result<()> {
        let _one = lock(&self.sync);
        let p = self.project_now(project)?;
        let n = self.note_now(id)?;
        let rel = wait(self.notes.rename(Self::note_ref(&p, &n), name))?;
        let (rel, title) = rel_and_title(&rel);
        self.store
            .user(move |c| note::rename(c, id, &rel, &title))
            .recv()?;
        Ok(())
    }
}
