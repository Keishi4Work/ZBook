//! Phần của thư viện nhìn vào đĩa: file còn hay mất, thư mục ghi chú, `config.json`.

use crate::log::Log;
use anyhow::{Context, Result};
use gpui::SharedString;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;
use zbook_store::notes::names;
use zbook_store::write_atomic;
use zbook_ui::service::*;

pub fn check_folder(mut s: ProjectSummary) -> ProjectSummary {
    s.folder_missing = !s.folder.is_dir();
    s
}

pub fn check_project(mut data: ProjectData) -> ProjectData {
    data.summary = check_folder(data.summary);
    data.pdfs = data.pdfs.into_iter().map(check_pdf).collect();
    data.notes = data.notes.into_iter().map(check_note).collect();
    data
}

pub fn check_pdf(mut item: PdfItem) -> PdfItem {
    if !item.path.is_file() {
        item.status = match drive_off(&item.path) {
            Some(name) => DocStatus::DriveOff(name),
            None => DocStatus::Missing,
        };
    }
    item
}

pub fn check_note(mut item: NoteItem) -> NoteItem {
    let modified = std::fs::metadata(&item.path).and_then(|m| m.modified());
    if let Some(at) = modified
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
    {
        item.modified_ms = at.as_millis() as i64;
    }
    item
}

/// Tên ổ khi cả ổ không có: `E:` trên Windows, tên ổ gắn ngoài trên Linux.
fn drive_off(path: &Path) -> Option<SharedString> {
    let mut parts = path.components();
    match parts.next()? {
        Component::Prefix(drive) => {
            let root: PathBuf = [Component::Prefix(drive), Component::RootDir]
                .iter()
                .collect();
            (!root.exists()).then(|| drive.as_os_str().to_string_lossy().into_owned().into())
        }
        Component::RootDir => {
            // `/run/media/<người dùng>/<ổ>`, `/media/<người dùng>/<ổ>`, `/mnt/<ổ>`
            let depth = match parts.next()?.as_os_str().to_str()? {
                "run" if parts.next()?.as_os_str() == "media" => 5,
                "media" => 4,
                "mnt" => 3,
                _ => return None,
            };
            let root: PathBuf = path.components().take(depth).collect();
            // File nằm thẳng trong đó thì không phải trên ổ gắn ngoài.
            if root == path || root.is_dir() {
                return None;
            }
            Some(root.file_name()?.to_string_lossy().into_owned().into())
        }
        _ => None,
    }
}

/// Thư mục ghi chú cho project mới: `<Tài liệu>/Zbook/<tên>`, hoặc chỗ người dùng chọn.
pub fn note_folder(documents: &Path, project: &str, chosen: Option<PathBuf>) -> NoteFolder {
    let path = chosen.unwrap_or_else(|| {
        let name = names::sanitize(project).unwrap_or_else(|| "Project".into());
        documents.join("Zbook").join(name)
    });
    // `Documents/Zbook/…` thay cho cả đường dẫn tuyệt đối
    let short = documents
        .parent()
        .and_then(|home| path.strip_prefix(home).ok())
        .unwrap_or(&path);
    NoteFolder {
        display: short.display().to_string().into(),
        existing_notes: super::notes::scan(&path).map_or(0, |n| n.len()),
        path,
    }
}

fn config_file(dir: &Path) -> PathBuf {
    dir.join("config.json")
}

/// File hỏng thì dùng mặc định và giữ lại bản cũ cạnh đó.
pub fn read_settings(dir: &Path, log: &Log) -> Settings {
    let path = config_file(dir);
    let Ok(bytes) = std::fs::read(&path) else {
        return Settings::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        log.line(&format!("config.json: {e}"));
        let _ = std::fs::rename(&path, path.with_extension("json.hong"));
        Settings::default()
    })
}

pub fn write_settings(dir: &Path, settings: &Settings) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| dir.display().to_string())?;
    write_atomic(&config_file(dir), &serde_json::to_vec_pretty(settings)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_drive_is_named() {
        let off = |p| drive_off(Path::new(p)).map(|s| s.to_string());
        if cfg!(windows) {
            assert_eq!(off(r"C:\a.pdf"), None);
            return;
        }
        assert_eq!(
            off("/run/media/an/USB SACH/a/b.pdf").as_deref(),
            Some("USB SACH")
        );
        assert_eq!(off("/media/an/USB/b.pdf").as_deref(), Some("USB"));
        assert_eq!(
            off("/mnt/du-lieu-khong-co/b.pdf").as_deref(),
            Some("du-lieu-khong-co")
        );
        assert_eq!(off("/mnt/b.pdf"), None);
        assert_eq!(off("/home/an/b.pdf"), None);
        assert_eq!(off(""), None);
    }

    #[test]
    fn note_folder_follows_the_project_name() {
        let home = tempfile::tempdir().unwrap();
        let documents = home.path().join("Tài liệu");
        let f = note_folder(&documents, "Xác suất: kỳ 1", None);
        assert_eq!(f.path, documents.join("Zbook/Xác suất kỳ 1"));
        assert_eq!(
            f.display.as_ref(),
            Path::new("Tài liệu/Zbook/Xác suất kỳ 1")
                .display()
                .to_string()
        );
        assert_eq!(f.existing_notes, 0);
        std::fs::create_dir_all(&f.path).unwrap();
        std::fs::write(f.path.join("a.md"), "").unwrap();
        assert_eq!(note_folder(&documents, "x", Some(f.path)).existing_notes, 1);
    }
}
