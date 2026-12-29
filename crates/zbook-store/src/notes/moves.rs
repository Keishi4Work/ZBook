//! Dời note giữa các thư mục trong project, và đổi tên hay dời cả thư mục (`docs/07` mục 8.6).
//!
//! Mọi bước đều là đổi tên không đè, nên chết ở giữa thì file vẫn nguyên ở một trong hai chỗ, và lần quét thư mục
//! sau tự nhận ra. Chữ phải vào file xong mới dời; bản nháp ghi theo đường dẫn, nên còn nháp thì không dời.

use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use super::engine::{Engine, NoteRef, read_opt, same_note};
use super::shared::NoteState;
use super::text::Hash;
use super::{NoteError, Result};
use super::{drafts, names};

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn taken(e: io::Error) -> NoteError {
    match e.kind() {
        io::ErrorKind::AlreadyExists | io::ErrorKind::DirectoryNotEmpty => NoteError::NameTaken,
        io::ErrorKind::NotFound => NoteError::Missing,
        _ => e.into(),
    }
}

/// `path` nằm trong `dir`, ở bất kì cấp nào.
fn inside(path: &Path, dir: &Path) -> bool {
    path != dir && path.starts_with(dir)
}

impl Engine {
    /// Bảo đảm thư mục con `rel` của project đã có trên đĩa. Có sẵn đúng tên đó thì dùng nó; khác hoa thường, là file
    /// hoặc là liên kết thì báo [`NoteError::NameTaken`]. Thư mục project phải có sẵn: nó mất nghĩa là ổ đĩa vừa
    /// rút, không phải lúc tạo lại.
    pub(super) fn ensure_dir(&self, project_dir: &Path, rel: &Path) -> Result<()> {
        let mut at = project_dir.to_path_buf();
        for part in rel.components() {
            let Component::Normal(part) = part else {
                return Err(NoteError::BadName);
            };
            let items = self.fs.list(&at)?;
            let next = at.join(part);
            match items.iter().find(|(n, _)| n.as_os_str() == part) {
                Some((_, true)) => {}
                // Trùng với một file, hoặc một liên kết dẫn ra chỗ khác
                Some((_, false)) => return Err(NoteError::NameTaken),
                None if names::taken(&*self.fs, &at, &part.to_string_lossy())? => {
                    return Err(NoteError::NameTaken);
                }
                None => {
                    self.fs.create_dir(&next)?;
                    self.fs.sync_dir(&at)?;
                }
            }
            at = next;
        }
        Ok(())
    }

    /// Xóa thư mục nếu nó trống. Còn gì bên trong thì để nguyên: đó là file của người dùng mà app không quản.
    pub(super) fn drop_dir(&self, project_dir: &Path, rel: &Path) -> Result<bool> {
        if rel.as_os_str().is_empty() {
            return Err(NoteError::BadName);
        }
        let dir = project_dir.join(rel);
        match self.fs.list(&dir) {
            Ok(items) if items.is_empty() => {}
            Ok(_) => return Ok(false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(true),
            Err(e) => return Err(e.into()),
        }
        match self.fs.remove_dir(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => return Ok(false),
            Err(e) => return Err(e.into()),
        }
        if let Some(up) = dir.parent() {
            let _ = self.fs.sync_dir(up);
        }
        Ok(true)
    }

    fn no_drafts(&mut self, uuid: &str, at: impl Fn(&Path) -> bool) -> Result<()> {
        let drafts = self.pending_drafts(uuid)?;
        match drafts.iter().any(|d| at(&d.file.note_path)) {
            true => Err(NoteError::HasDraft),
            false => Ok(()),
        }
    }

    /// Mọi chữ của buffer đã nằm trong file, và file còn đúng là bản đó.
    fn settled(&mut self, i: usize, now: Duration) -> Result<()> {
        self.save(i, now);
        let b = &self.bufs[i];
        if b.p.state != NoteState::Ok || b.shared.latest.load().rev > b.p.saved_rev {
            return Err(NoteError::Unsaved(b.p.state));
        }
        Ok(())
    }

    /// Dời note vào thư mục `to` (rỗng: thư mục project). Tên đã có ở đó thì thêm số. Trả về đường dẫn mới.
    pub(super) fn move_note(
        &mut self,
        note: &NoteRef,
        to: &Path,
        now: Duration,
    ) -> Result<PathBuf> {
        self.recover_note(note);
        let i = self.ensure(note, now)?;
        let r = self.move_buf(i, to, now);
        self.settle(i);
        r
    }

    fn move_buf(&mut self, i: usize, to: &Path, now: Duration) -> Result<PathBuf> {
        self.settled(i, now)?;
        let note = self.bufs[i].p.note.clone();
        let old = note.path();
        let dir = note.project_dir.join(to);
        if old.parent() == Some(&dir) {
            return Ok(note.rel_path);
        }
        // Đích của liên kết có thể tính từ chỗ nó đang nằm
        if self.fs.link_target(&old).is_some() {
            return Err(NoteError::Linked);
        }
        self.no_drafts(&note.project_uuid, |p| same_note(p, &note.rel_path))?;
        self.ensure_dir(&note.project_dir, to)?;
        let want = dir.join(name_of(&old));
        for path in std::iter::once(want.clone()).chain(names::candidates(&want, 2)) {
            let rel = to.join(name_of(&path));
            if self.is_open(&note.project_dir, &rel)
                || names::taken(&*self.fs, &dir, &name_of(&path))?
            {
                continue;
            }
            // Note mới chưa có chữ nào thì chưa có file để dời
            if self.bufs[i].p.base.is_some() {
                match self.fs.rename_noreplace(&old, &path) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(taken(e)),
                }
                let _ = self.fs.sync_dir(&dir);
                if let Some(from) = old.parent() {
                    let _ = self.fs.sync_dir(from);
                }
            }
            self.moved_to(i, &path);
            return Ok(rel);
        }
        Err(NoteError::NameTaken)
    }

    /// Đổi tên hoặc dời cả thư mục `from` thành `to`, kéo theo mọi thứ bên trong. Thư mục chưa có trên đĩa thì chỉ
    /// tạo `to`.
    pub(super) fn rename_dir(
        &mut self,
        project_dir: &Path,
        uuid: &str,
        from: &Path,
        to: &Path,
        now: Duration,
    ) -> Result<()> {
        if from == to {
            return Ok(());
        }
        if from.as_os_str().is_empty() || to.as_os_str().is_empty() || inside(to, from) {
            return Err(NoteError::BadName);
        }
        let (old, new) = (project_dir.join(from), project_dir.join(to));
        self.recover_under(project_dir, &old, uuid);
        let open: Vec<_> = self
            .bufs
            .iter()
            .filter(|b| b.p.note.project_dir == project_dir && inside(&b.p.note.rel_path, from))
            .map(|b| b.p.note.id)
            .collect();
        for id in &open {
            if let Some(i) = self.find(*id) {
                self.settled(i, now)?;
            }
        }
        self.no_drafts(uuid, |p| inside(p, from))?;
        let parent = to.parent().unwrap_or(Path::new(""));
        self.ensure_dir(project_dir, parent)?;
        let only_case = from.parent() == to.parent() && same_note(from, to);
        if !only_case && names::taken(&*self.fs, &project_dir.join(parent), &name_of(to))? {
            return Err(NoteError::NameTaken);
        }
        match self.fs.list(&old) {
            Ok(_) => self.fs.rename_noreplace(&old, &new).map_err(taken)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => self.fs.create_dir(&new)?,
            Err(e) => return Err(e.into()),
        }
        for dir in [new.parent(), old.parent()].into_iter().flatten() {
            let _ = self.fs.sync_dir(dir);
        }
        for id in open {
            let Some(i) = self.find(id) else { continue };
            if let Ok(tail) = self.bufs[i].p.note.rel_path.strip_prefix(from) {
                let path = new.join(tail);
                self.moved_to(i, &path);
            }
        }
        Ok(())
    }

    /// Bên gọi vừa thấy file của note này đã sang chỗ khác, do app khác dời. Chỉ theo khi chỗ cũ không còn gì và
    /// chỗ mới đúng là bản của buffer.
    ///
    /// `was`: đường dẫn cũ. Nháp nối về note bằng đường dẫn, nên nháp của lần mở trước cũng phải theo; không thì chữ
    /// trong đó không còn lối vào.
    pub(super) fn follow(&mut self, note: &NoteRef, was: &Path, now: Duration) -> Result<()> {
        self.follow_open(note, now);
        match read_opt(&*self.fs, &note.project_dir.join(was)) {
            Ok(None) => self.carry_drafts(note, was),
            // Chỗ cũ còn file: nháp là của file đó
            _ => Ok(()),
        }
    }

    /// Nháp của các lần mở trước đi theo note từ `was` sang `note.rel_path`.
    pub(super) fn carry_drafts(&mut self, note: &NoteRef, was: &Path) -> Result<()> {
        if same_note(was, &note.rel_path) {
            return Ok(());
        }
        let dir = note.path().parent().map(Path::to_path_buf);
        let mut failed = None;
        for mut d in self.pending_drafts(&note.project_uuid)? {
            if !same_note(&d.file.note_path, was) {
                continue;
            }
            d.file.note_path = note.rel_path.clone();
            // Bản của app khác nằm cạnh note, nên đổi tên cả thư mục thì nó cũng sang chỗ mới
            for other in &mut d.file.others {
                let moved = dir.as_ref().map(|dir| dir.join(name_of(other)));
                if let Some(moved) = moved
                    && matches!(read_opt(&*self.fs, other), Ok(None))
                    && matches!(read_opt(&*self.fs, &moved), Ok(Some(_)))
                {
                    *other = moved;
                }
            }
            // Một nháp không ghi được thì các nháp sau vẫn phải theo
            if let Err(e) = drafts::store(&*self.fs, &self.drafts_dir, &d.path, &d.file) {
                failed = Some(e);
            }
        }
        failed.map_or(Ok(()), |e| Err(e.into()))
    }

    fn follow_open(&mut self, note: &NoteRef, now: Duration) {
        let Some(i) = self.find(note.id) else { return };
        let at = self.bufs[i].p.note.clone();
        if at.rel_path == note.rel_path || at.project_dir != note.project_dir {
            return;
        }
        let gone = matches!(read_opt(&*self.fs, &at.path()), Ok(None));
        let ours = |b: Vec<u8>| self.bufs[i].is_ours(Hash::of(&b));
        if gone
            && !self.is_open(&note.project_dir, &note.rel_path)
            && self.fs.read(&note.path()).is_ok_and(ours)
        {
            self.moved_to(i, &note.path());
            self.save(i, now);
            self.settle(i);
        }
    }

    pub(super) fn is_open(&self, project_dir: &Path, rel: &Path) -> bool {
        self.bufs
            .iter()
            .any(|b| b.p.note.project_dir == project_dir && same_note(&b.p.note.rel_path, rel))
    }
}
