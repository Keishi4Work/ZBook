//! File `.~zbook-*` còn sót khi app chết giữa một lần ghi.

use std::io;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use super::Result;
use super::drafts::{self, DraftFile};
use super::engine::{Engine, NoteRef, Sidecar, read_opt};
use super::names::AUX_PREFIX;
use super::text::{Hash, decode};

/// Bản của Zbook luôn là UTF-8; ghi dở thì chỉ hỏng ở đúng ký tự cuối.
fn foreign(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).is_err()
}

impl Engine {
    /// Dọn cả project, khi mở project.
    pub(super) fn recover_project(&mut self, project_dir: &Path, project_uuid: &str) -> Result<()> {
        self.recover_under(project_dir, project_dir, project_uuid);
        Ok(())
    }

    /// Dọn thư mục này và mọi thư mục con.
    pub(super) fn recover_under(&mut self, project_dir: &Path, dir: &Path, project_uuid: &str) {
        let mut stack = vec![dir.to_path_buf()];
        while let Some(dir) = stack.pop() {
            // Một thư mục con hỏng không được cản phần còn lại.
            let Ok(items) = self.fs.list(&dir) else {
                continue;
            };
            stack.extend(
                items
                    .iter()
                    .filter(|(n, is_dir)| *is_dir && !n.to_string_lossy().starts_with('.'))
                    .map(|(n, _)| dir.join(n)),
            );
            let _ = self.recover_dir(project_dir, &dir, project_uuid, false);
            for (n, _) in items.iter().filter(|(_, is_dir)| !is_dir) {
                self.recover_link(project_dir, &dir.join(n), project_uuid);
            }
        }
    }

    /// Trước khi mở một note.
    pub(super) fn recover_note(&mut self, note: &NoteRef) {
        let path = note.path();
        if let Some(dir) = path.parent() {
            let _ = self.recover_dir(&note.project_dir, dir, &note.project_uuid, false);
        }
        self.recover_link(&note.project_dir, &path, &note.project_uuid);
    }

    /// Note là symlink thì file phụ nằm cạnh file thật, có thể ở ngoài project.
    fn recover_link(&mut self, project_dir: &Path, path: &Path, project_uuid: &str) {
        let mut at = path.to_path_buf();
        for _ in 0..40 {
            let Some(next) = self.fs.link_target(&at) else {
                break;
            };
            if let Some(dir) = next.parent() {
                let _ = self.recover_dir(project_dir, dir, project_uuid, true);
            }
            at = next;
        }
    }

    pub(super) fn recover_dir(
        &mut self,
        project_dir: &Path,
        dir: &Path,
        project_uuid: &str,
        outside: bool,
    ) -> Result<()> {
        let names: Vec<PathBuf> = self.fs.list(dir)?.into_iter().map(|x| x.0).collect();
        let sides = names.iter().filter(|n| {
            n.to_string_lossy().starts_with(AUX_PREFIX)
                && n.extension().is_some_and(|e| e == "json")
        });
        let (known, _) = drafts::list(&*self.fs, &self.drafts_dir)?;
        for name in sides {
            let side = dir.join(name);
            let in_use = |p: &PathBuf| {
                self.registry
                    .all()
                    .iter()
                    .any(|s| s.persist.load().others.contains(p))
                    || known.iter().any(|d| d.file.others.contains(p))
            };
            let (tmp, bak) = (side.with_extension("tmp"), side.with_extension("bak"));
            if in_use(&tmp) || in_use(&bak) {
                continue;
            }
            // Lỗi ở một file thì để nguyên nó cho lần sau.
            let _ = self.recover_one(project_dir, project_uuid, &side, outside);
        }
        Ok(())
    }

    fn recover_one(
        &mut self,
        project_dir: &Path,
        project_uuid: &str,
        side: &Path,
        outside: bool,
    ) -> Result<()> {
        let (tmp, bak) = (&side.with_extension("tmp"), &side.with_extension("bak"));
        let info: Option<Sidecar> = serde_json::from_slice(&self.fs.read(side)?).ok();
        let Some(mut info) = info else {
            // File kèm ghi dở nghĩa là chưa tới bước ghi file tạm.
            if read_opt(&*self.fs, tmp)?.is_none() && read_opt(&*self.fs, bak)?.is_none() {
                self.fs.remove(side)?;
            }
            return Ok(());
        };
        if outside && info.project_uuid != project_uuid {
            return Ok(());
        }
        // File phụ luôn nằm cạnh file thật. Không tin đường dẫn tuyệt đối đã ghi: project có thể là
        // bản chép của một project khác vẫn còn trên máy.
        let target = side.with_file_name(info.target.file_name().unwrap_or_default());
        // Thư mục chứa note có thể đã đổi tên từ lúc đó: nháp phải mang tên hiện nay thì mới còn được hỏi
        let at = project_dir.join(&info.note_path);
        if let Ok(rel) = target.strip_prefix(project_dir)
            && self.fs.link_target(&at).is_none()
            && read_opt(&*self.fs, &at)?.is_none()
        {
            info.note_path = rel.to_path_buf();
        }

        if let Some(old) = read_opt(&*self.fs, bak)? {
            match read_opt(&*self.fs, &target)? {
                // Chết giữa hai bước đổi tên: trả bản cũ về đúng chỗ.
                None => self.fs.rename_noreplace(bak, &target)?,
                Some(_) if info.base == Some(Hash::of(&old)) => self.fs.remove(bak)?,
                Some(now) if now == old => self.fs.remove(bak)?,
                Some(now) => self.adopt(project_dir, project_uuid, &info, &now, Some(bak))?,
            }
        }
        if let Some(left) = read_opt(&*self.fs, tmp)? {
            let hash = Hash::of(&left);
            let now = read_opt(&*self.fs, &target)?;
            match now {
                Some(now) if now == left => self.fs.remove(tmp)?,
                // Bản cũ sau khi tráo xong, app chết trước khi dọn.
                Some(_) if info.base == Some(hash) => self.fs.remove(tmp)?,
                // Tráo xong mới lộ ra app khác đã ghi xen.
                Some(now) if Hash::of(&now) == info.new => {
                    self.adopt(project_dir, project_uuid, &info, &now, Some(tmp))?;
                }
                // Ghi dở, và phần đã ghi đều có trong file hiện tại.
                Some(now) if hash != info.new && now.starts_with(&left) => self.fs.remove(tmp)?,
                // Không phải chữ do Zbook ghi: giữ nguyên từng byte, không đổi sang chữ.
                now if foreign(&left) => {
                    let now = now.unwrap_or_default();
                    self.adopt(project_dir, project_uuid, &info, &now, Some(tmp))?;
                }
                _ => {
                    self.adopt(project_dir, project_uuid, &info, &left, None)?;
                    self.fs.remove(tmp)?;
                }
            }
        }
        let gone = |p: &Path| matches!(read_opt(&*self.fs, p), Ok(None));
        if gone(tmp) && gone(bak) {
            self.fs.remove(side)?;
        }
        Ok(())
    }

    /// Biến phần còn sót thành nháp, để người dùng được hỏi như mọi nháp khác.
    fn adopt(
        &self,
        project_dir: &Path,
        project_uuid: &str,
        info: &Sidecar,
        text: &[u8],
        other: Option<&Path>,
    ) -> Result<()> {
        let text = match decode(text) {
            Some((t, _)) => t,
            // Cắt giữa một ký tự nhiều byte: giữ phần đọc được.
            None => String::from_utf8_lossy(text).into_owned(),
        };
        let (known, _) = drafts::list(&*self.fs, &self.drafts_dir)?;
        if other.is_none()
            && known
                .iter()
                .any(|d| d.file.note_path == info.note_path && d.file.text == text)
        {
            return Ok(());
        }
        let buffer = Uuid::new_v4();
        let file = DraftFile {
            version: 1,
            buffer,
            rev: 0,
            project_uuid: project_uuid.to_owned(),
            project_dir: project_dir.to_path_buf(),
            note_path: info.note_path.clone(),
            base_hash: info.base,
            others: other.iter().map(|p| p.to_path_buf()).collect(),
            reason: "Interrupted".into(),
            saved_at_ms: drafts::now_ms(),
            text,
        };
        let to = drafts::draft_path(&self.drafts_dir, buffer, false);
        drafts::store(&*self.fs, &self.drafts_dir, &to, &file).map_err(io::Error::into)
    }
}
