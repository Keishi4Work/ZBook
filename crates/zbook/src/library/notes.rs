//! Ghi chú: giữ danh sách trong kho khớp với các file `.md` trong thư mục project. Nội dung file do
//! [`NoteService`](zbook_store::notes::NoteService) lo; ở đây không bao giờ ghi đè file nào.

use super::{Backend, files, items, lock};
use anyhow::{Context, Result, anyhow};
use std::fs::{OpenOptions, read_dir};
use std::io;
use std::path::{Path, PathBuf};
use zbook_core::{DocId, NoteId, ProjectId};
use zbook_store::notes::NoteRef;
use zbook_store::notes::names::AUX_PREFIX;
use zbook_store::notes::service::wait;
use zbook_store::notes::text::{Hash, decode};
use zbook_store::project::Project;
use zbook_store::{doc, note, note_key, now_ms, project};
use zbook_ui::service::{AppEvent, NoteItem};
use zbook_ui::strings;

/// Tên các file `.md` nằm ngay trong thư mục, theo thứ tự tên.
pub fn scan(dir: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in read_dir(dir)? {
        let entry = entry?;
        // Tên không phải UTF-8 thì không link tới được: bỏ qua, file vẫn nguyên
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let md = Path::new(&name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("md"));
        if md && !name.starts_with('.') && !name.starts_with(AUX_PREFIX) && entry.path().is_file() {
            names.push(name);
        }
    }
    names.sort_by_cached_key(|n| (note_key(n), n.clone()));
    // Hai file chỉ khác hoa thường: Windows coi là một nên kho cũng vậy, file sau không hiện
    names.dedup_by_key(|n| note_key(n));
    Ok(names)
}

/// Đường dẫn như trong kho và tên hiển thị của một file note.
pub fn rel_and_title(rel: &Path) -> (String, String) {
    let title = rel.file_stem().unwrap_or_default();
    (
        rel.to_string_lossy().into_owned(),
        title.to_string_lossy().into_owned(),
    )
}

impl Backend {
    fn note_ref(p: &Project, n: &note::Note) -> NoteRef {
        NoteRef {
            id: zbook_store::notes::NoteId(n.id.0),
            project_uuid: p.uuid.clone(),
            project_dir: p.folder.clone(),
            rel_path: PathBuf::from(&n.rel_path),
            fresh: false,
        }
    }

    fn project_now(&self, id: ProjectId) -> Result<Project> {
        self.store
            .read(move |c| project::get(c, id))
            .recv()?
            .context("không thấy project này")
    }

    fn note_now(&self, id: NoteId) -> Result<note::Note> {
        self.store
            .read(move |c| note::get(c, id))
            .recv()?
            .context("không thấy ghi chú này")
    }

    /// Đọc lại thư mục: thêm note mới, nhận ra note bị đổi tên ngoài app, gỡ mềm note đã mất file, và lập chỉ mục các
    /// note có nội dung mới. `true` khi danh sách đổi.
    pub(super) fn sync_notes(&self, p: &Project) -> Result<bool> {
        let _one = lock(&self.sync);
        let names = scan(&p.folder).with_context(|| p.folder.display().to_string())?;
        let id = p.id;
        let mut rows = self.store.read(move |c| note::list(c, id)).recv()?;
        let mut new = Vec::new();
        let mut changed = false;
        for name in names {
            let key = note_key(&name);
            let row = rows.iter().position(|n| note_key(&n.rel_path) == key);
            match std::fs::read(p.folder.join(&name)) {
                Ok(bytes) => {
                    let row = row.map(|i| rows.swap_remove(i));
                    match row {
                        Some(n) => self.note_text(id, &n, &bytes)?,
                        None => new.push((name, bytes)),
                    }
                }
                // Vừa bị xóa thì để dòng đó xuống dưới; không đọc được thì giữ nguyên như đang có
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => {
                    if let Some(i) = row {
                        rows.swap_remove(i);
                    }
                    self.log.line(&format!("đọc ghi chú: {e}"));
                }
            }
        }
        // Còn lại trong `rows` là note không còn file ở chỗ cũ
        for (name, bytes) in new {
            changed = true;
            let hash = Hash::of(&bytes).0;
            let (rel, title) = rel_and_title(Path::new(&name));
            // File trống giống nhau hết nên không nói lên điều gì
            let moved = rows
                .iter()
                .position(|n| !bytes.is_empty() && n.content_hash == Some(hash));
            let row = match moved {
                Some(i) => {
                    let old = rows.swap_remove(i);
                    self.store
                        .user(move |c| {
                            note::rename(c, old.id, &rel, &title)?;
                            note::get(c, old.id)
                        })
                        .recv()?
                }
                None => self
                    .store
                    .user(move |c| {
                        let new = note::create(c, id, &rel, &title)?;
                        note::get(c, new)
                    })
                    .recv()?,
            };
            if let Some(n) = row {
                self.note_text(id, &n, &bytes)?;
            }
        }
        for gone in rows {
            changed = true;
            let id = gone.id;
            self.store
                .user(move |c| note::remove(c, id, now_ms()))
                .recv()?;
            self.store.text(move |c| note::unindex(c, id)).recv()?;
        }
        Ok(changed)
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
        Ok((p.id, files::check_note(items::note_item(&p.folder, n))))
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
        let rows = self.store.read(move |c| note::list(c, id)).recv()?;
        let items = rows
            .into_iter()
            .map(|n| files::check_note(items::note_item(&p.folder, n)))
            .collect();
        self.send(AppEvent::Notes { project: id, items });
        Ok(())
    }

    pub(super) async fn create_note(&self, project: ProjectId, title: String) -> Result<NoteItem> {
        self.new_note(project, &title)
    }

    fn new_note(&self, project: ProjectId, title: &str) -> Result<NoteItem> {
        let p = self.project_now(project)?;
        std::fs::create_dir_all(&p.folder)
            .with_context(|| format!("không tạo được {}", p.folder.display()))?;
        // Watcher không được thấy file trước khi có dòng trong kho
        let _one = lock(&self.sync);
        let rel = wait(self.notes.free_name(p.folder.clone(), title.to_owned()))?;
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
        Ok(files::check_note(items::note_item(&p.folder, n)))
    }

    pub(super) async fn companion_note(&self, project: ProjectId, id: DocId) -> Result<NoteItem> {
        let d = self
            .store
            .read(move |c| Ok(doc::list(c, project)?.into_iter().find(|d| d.doc.id == id)))
            .recv()?
            .context("PDF không còn trong project")?;
        if let Some(n) = d.companion_note {
            return Ok(self.note_item(n)?.1);
        }
        let item = self.new_note(project, &strings::companion_title(&d.doc.title))?;
        let n = item.id;
        self.store
            .user(move |c| doc::set_companion(c, project, id, Some(n)))
            .recv()?;
        Ok(item)
    }

    pub(super) async fn trash_note(&self, project: ProjectId, id: NoteId) -> Result<()> {
        let p = self.project_now(project)?;
        let n = self.note_now(id)?;
        let _one = lock(&self.sync);
        wait(self.notes.delete(Self::note_ref(&p, &n))).map_err(|e| anyhow!("{e}"))?;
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
        let p = self.project_now(project)?;
        let n = self.note_now(id)?;
        let _one = lock(&self.sync);
        let rel = wait(self.notes.rename(Self::note_ref(&p, &n), name))?;
        let (rel, title) = rel_and_title(&rel);
        self.store
            .user(move |c| note::rename(c, id, &rel, &title))
            .recv()?;
        Ok(())
    }
}
