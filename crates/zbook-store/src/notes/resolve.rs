//! Người dùng chọn bản nào khi có xung đột hoặc còn nháp cũ.
//!
//! Thứ tự luôn là: cất bản không được chọn, ghi bản được chọn, rồi mới xóa nháp và file phụ.
//! Sập ở giữa thì chỉ thừa bản, không thiếu bản.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use super::drafts::{self, DraftInfo};
use super::engine::{Choice, DraftChoice, Engine, NoteRef, Put, read_opt};
use super::shared::{NoteId, NoteState};
use super::text::{Hash, decode};
use super::{NoteError, Result};

/// Cách cất một bản không được chọn.
#[derive(Clone, Copy, PartialEq)]
enum Aside {
    Copy,
    Trash,
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl Engine {
    fn put_aside(&self, note: &NoteRef, bytes: &[u8], how: Aside) -> Result<()> {
        match how {
            Aside::Copy => {
                self.put_new(note, &note.path(), 2, bytes)?;
            }
            Aside::Trash => self.trash.trash_bytes(&file_name(&note.rel_path), bytes)?,
        }
        Ok(())
    }

    /// Đọc các bản đang nằm ở file phụ. Bản đã bị xóa mất thì bỏ qua; đọc lỗi thì dừng.
    fn read_others(&self, paths: &[PathBuf]) -> Result<Vec<Vec<u8>>> {
        let mut out = vec![];
        for p in paths {
            out.extend(read_opt(&*self.fs, p)?);
        }
        Ok(out)
    }

    /// Các bản của app khác, từ cũ tới mới: bản bị ghi xen trước, rồi bản đang ở file nếu không phải của ta.
    fn theirs(&self, i: usize, ours: &[u8], disk: Option<&Vec<u8>>) -> Result<Vec<Vec<u8>>> {
        let b = &self.bufs[i];
        let mut theirs = self.read_others(&b.p.others)?;
        if let Some(d) = disk {
            let h = Hash::of(d);
            if h != Hash::of(ours) && !b.is_ours(h) {
                theirs.push(d.clone());
            }
        }
        theirs.retain(|b| *b != ours);
        theirs.dedup();
        Ok(theirs)
    }

    /// Bản mà [`Choice::KeepOther`] sẽ lấy, để hiện cạnh bản trong Zbook. Không phải chữ thì `NotText`.
    pub(super) fn other(&mut self, id: NoteId) -> Result<Arc<str>> {
        let i = self.find(id).ok_or(NoteError::NotOpen)?;
        let snap = self.bufs[i].sync();
        let ours = self.bufs[i].encode(&snap);
        let disk = read_opt(&*self.fs, &self.bufs[i].p.note.path())?;
        let other = self.theirs(i, &ours, disk.as_ref())?.pop();
        let bytes = other.ok_or(NoteError::Missing)?;
        let (text, _) = decode(&bytes).ok_or(NoteError::NotText)?;
        Ok(text.into())
    }

    /// Đặt nội dung file, từ đúng bản vừa đọc. App khác ghi xen thì bản đó thành `<tên> (2).md`.
    fn put_over(&mut self, i: usize, bytes: &[u8], disk: Option<&Vec<u8>>) -> Result<()> {
        let note = &self.bufs[i].p.note.clone();
        let Some(disk) = disk else {
            // Tên cũ có thể vừa bị chiếm, kể cả bởi một tên chỉ khác hoa thường: note theo tên mới.
            let path = note.path();
            if let Some(dir) = note.rel_path.parent() {
                self.ensure_dir(&note.project_dir, dir)?;
            }
            let got = self.put_new(note, &path, 1, bytes)?;
            if got != path {
                self.moved_to(i, &got);
            }
            return Ok(());
        };
        if disk == bytes {
            return Ok(());
        }
        match self.put(note, bytes, Hash::of(disk))? {
            Put::Done => Ok(()),
            Put::Moved => Err(NoteError::ChangedAgain),
            Put::Raced(old) => {
                let raced = self.fs.read(&old)?;
                self.put_aside(note, &raced, Aside::Copy)?;
                self.drop_other(&old);
                Ok(())
            }
        }
    }

    pub(super) fn resolve(&mut self, id: NoteId, choice: Choice, now: Duration) -> Result<()> {
        let i = self.find(id).ok_or(NoteError::NotOpen)?;
        let snap = self.bufs[i].sync();
        let state = self.bufs[i].p.state;
        if !matches!(state, NoteState::Conflict | NoteState::Missing) {
            return Ok(());
        }
        let ours = self.bufs[i].encode(&snap);
        let ours_hash = Hash::of(&ours);
        let note = self.bufs[i].p.note.clone();
        let files = self.bufs[i].p.others.clone();
        let disk = read_opt(&*self.fs, &note.path())?;

        let mut theirs = self.theirs(i, &ours, disk.as_ref())?;

        let picked = match choice {
            Choice::KeepOther => theirs.pop(),
            _ => None,
        };
        let how = match choice {
            Choice::KeepBoth => Aside::Copy,
            _ => Aside::Trash,
        };
        for b in &theirs {
            self.put_aside(&note, b, how)?;
        }
        if picked.is_some() {
            self.put_aside(&note, &ours, Aside::Trash)?;
        }
        self.put_over(i, picked.as_ref().unwrap_or(&ours), disk.as_ref())?;

        let b = &mut self.bufs[i];
        // Khi chọn bản kia, editor vẫn đang hiện bản của ta: `base` giữ hash của ta để lần kiểm
        // ngay sau thấy file khác đi và mời editor nạp lại.
        b.p.base = Some(ours_hash);
        b.p.attempted = None;
        b.p.saved_rev = b.p.saved_rev.max(snap.rev);
        b.p.others.clear();
        b.p.note.fresh = false;
        self.set_state(i, NoteState::Ok);
        for p in &files {
            self.drop_other(p);
        }
        self.check_clean(i, now);
        Ok(())
    }

    pub(super) fn resolve_draft(
        &mut self,
        note: &NoteRef,
        draft: &DraftInfo,
        choice: DraftChoice,
        now: Duration,
    ) -> Result<()> {
        // Đọc lại từ đĩa: bản trong tay giao diện có thể đã cũ hoặc đã được xử lý.
        let (all, _) = drafts::list(&*self.fs, &self.drafts_dir)?;
        let d = all
            .into_iter()
            .find(|d| d.file.buffer == draft.file.buffer)
            .ok_or(NoteError::BadDraft)?
            .file;
        if self.bufs.iter().any(|b| b.shared.uuid == d.buffer) {
            return Err(NoteError::BadDraft);
        }
        let target = NoteRef {
            fresh: true,
            ..note.clone()
        };
        let i = self.ensure(&target, now)?;
        self.save(i, now);
        let r = self.apply_draft(i, &d, choice);
        if r.is_ok() {
            self.check_clean(i, now);
        }
        if !self.bufs[i].has_editor() {
            self.drop_buf(i);
        }
        r
    }

    fn apply_draft(&mut self, i: usize, d: &drafts::DraftFile, choice: DraftChoice) -> Result<()> {
        let snap = self.bufs[i].sync();
        let b = &self.bufs[i];
        if b.p.state != NoteState::Ok || snap.rev > b.p.saved_rev {
            return Err(NoteError::Unsaved(b.p.state));
        }
        let note = b.p.note.clone();
        let disk = read_opt(&*self.fs, &note.path())?;
        let format = b.p.format.rebase(&b.p.format_text, &d.text);
        let text = format.encode(&d.text);
        let mut others = self.read_others(&d.others)?;
        others.dedup();
        let same = |x: &Vec<u8>| Some(x) == disk.as_ref();

        let chosen = match choice {
            DraftChoice::Restore => Some(text.clone()),
            DraftChoice::UseOther => Some(others.pop().ok_or(NoteError::BadDraft)?),
            DraftChoice::KeepBoth | DraftChoice::Discard => None,
        };
        let how = match choice {
            DraftChoice::KeepBoth => Aside::Copy,
            _ => Aside::Trash,
        };
        let mut rest = others;
        rest.push(text);
        if chosen.is_some() {
            rest.extend(disk.clone());
        }
        rest.retain(|x| Some(x) != chosen.as_ref() && (chosen.is_some() || !same(x)));
        rest.dedup();
        for x in &rest {
            self.put_aside(&note, x, how)?;
        }
        if let Some(c) = &chosen {
            self.put_over(i, c, disk.as_ref())?;
            if disk.is_none() {
                // Note chưa có file: từ giờ có, và editor (nếu có) vẫn đang hiện bản rỗng.
                self.bufs[i].p.base = Some(Hash::of(b""));
                self.bufs[i].publish();
            }
        }
        for p in &d.others {
            self.drop_other(p);
        }
        drafts::remove(&*self.fs, &self.drafts_dir, d.buffer)?;
        Ok(())
    }
}
