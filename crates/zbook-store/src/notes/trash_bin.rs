//! Thùng rác của hệ, kèm thư mục dự phòng của app.
//!
//! Luật chung: trước khi bản ở chỗ cũ mất, luôn có một bản đã fsync ở nơi khác.

use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use super::fs::{NoteFs, Trash};
use super::real_fs::{RealFs, fill_new};

/// Thùng rác của hệ; không dùng được thì chuyển vào `fallback_dir`.
#[derive(Clone, Debug)]
pub struct OsTrash {
    fallback_dir: PathBuf,
}

impl OsTrash {
    pub fn new(fallback_dir: PathBuf) -> Self {
        Self { fallback_dir }
    }
}

impl Trash for OsTrash {
    fn trash_file(&self, path: &Path) -> io::Result<()> {
        if !os_trash_is_safe(path) {
            return trash_to_dir(path, &self.fallback_dir);
        }
        trash_with(path, &self.fallback_dir, os_delete)
    }

    fn trash_bytes(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        trash_bytes_with(name, bytes, &self.fallback_dir, |path| {
            if !os_trash_is_safe(path) {
                return Err(io::ErrorKind::Unsupported.into());
            }
            os_delete(path)
        })
    }
}

/// Thùng rác chỉ là một thư mục.
#[derive(Clone, Debug)]
pub struct DirTrash {
    pub dir: PathBuf,
}

impl Trash for DirTrash {
    fn trash_file(&self, path: &Path) -> io::Result<()> {
        trash_to_dir(path, &self.dir)
    }

    fn trash_bytes(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        write_unique(&self.dir, &safe_name(name), bytes).map(drop)
    }
}

fn os_delete(path: &Path) -> io::Result<()> {
    trash::delete(path).map_err(io::Error::other)?;
    sync_after_trash(path)
}

/// Gọi `delete` với một bản giữ hộ nằm sẵn trong `dir`; bản đó chỉ bị gỡ khi `delete` đã xong hẳn.
///
/// Cần bản giữ hộ vì khi Thùng rác ở ổ khác, crate `trash` chép sang rồi xóa bản gốc mà không
/// fsync: mất điện đúng lúc đó là mất chữ.
fn trash_with(
    path: &Path,
    dir: &Path,
    delete: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let name = file_name(path)?;
    let bytes = RealFs.read(path)?;
    let kept = write_unique(dir, name, &bytes)?;
    let deleted = delete(path);
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            // Báo lỗi mà file đã biến mất: không biết nó ở đâu, nên giữ bản của mình.
            if deleted.is_ok() {
                let _ = fs::remove_file(&kept);
            }
            Ok(())
        }
        // Báo xong mà vẫn có file: app khác vừa tạo lại. Không đụng vào nếu nội dung đã khác.
        Ok(_) if deleted.is_ok() && !RealFs.read(path).is_ok_and(|now| now == bytes) => Ok(()),
        _ => remove_original(path, &bytes, &kept),
    }
}

/// Ghi vào `dir` trước, rồi mới thử `delete`. Từ lúc ghi xong là chữ đã an toàn, nên `delete`
/// thất bại vẫn là thành công.
fn trash_bytes_with(
    name: &str,
    bytes: &[u8],
    dir: &Path,
    delete: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let name = safe_name(name);
    let kept = write_unique(dir, &name, bytes)?;
    // Bản giữ hộ, cùng lý do như ở `trash_with`.
    let Ok(spare) = write_unique(dir, &name, bytes) else {
        return Ok(());
    };
    if delete(&kept).is_ok() || RealFs.read(&kept).is_ok_and(|now| now == bytes) {
        let _ = fs::remove_file(&spare);
    }
    Ok(())
}

/// Chuyển `path` vào `dir` dưới một tên chưa ai dùng. Lỗi thì file còn nguyên chỗ cũ.
fn trash_to_dir(path: &Path, dir: &Path) -> io::Result<()> {
    let name = file_name(path)?;
    let bytes = RealFs.read(path)?;
    let kept = write_unique(dir, name, &bytes)?;
    remove_original(path, &bytes, &kept)
}

/// Gỡ bản gốc khi nó vẫn đúng là thứ đã chép vào `kept`. App khác vừa ghi thêm thì để nguyên
/// và giữ cả hai bản.
fn remove_original(path: &Path, bytes: &[u8], kept: &Path) -> io::Result<()> {
    if RealFs.read(path)? != bytes {
        return Err(io::Error::new(
            io::ErrorKind::ResourceBusy,
            "file vừa bị app khác sửa",
        ));
    }
    let removed = fs::remove_file(path);
    // Không xóa được: bản gốc còn nguyên thì bỏ bản chép, để thử lại không sinh bản trùng.
    if removed.is_err() && RealFs.read(path).is_ok_and(|now| now == bytes) {
        let _ = fs::remove_file(kept);
    }
    removed
}

fn file_name(path: &Path) -> io::Result<&OsStr> {
    path.file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "đường dẫn không có tên file"))
}

/// Tên do app đặt: bỏ ký tự tách thư mục và ký tự Windows cấm (`:` sẽ ghi vào luồng ẩn của file).
fn safe_name(name: &str) -> OsString {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"/\:*?"<>|"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    if clean.trim_matches(['.', ' ']).is_empty() {
        "ghi chú.md".into()
    } else {
        clean.into()
    }
}

/// Ghi `bytes` vào một tên mới trong `dir` rồi fsync cả file lẫn thư mục.
fn write_unique(dir: &Path, name: &OsStr, bytes: &[u8]) -> io::Result<PathBuf> {
    let is_new = !dir.exists();
    fs::create_dir_all(dir)?;
    if is_new && let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        RealFs.sync_dir(parent)?;
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    // Note có thể đang riêng tư; bản chép không được mở rộng hơn.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);

    for n in 1..=10_000 {
        let path = dir.join(numbered(name, n));
        match options.open(&path) {
            Ok(file) => {
                fill_new(file, &path, bytes)?;
                if let Err(e) = RealFs.sync_dir(dir) {
                    let _ = fs::remove_file(&path);
                    return Err(e);
                }
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            // Windows trả "từ chối truy cập" khi tên đó đang là một thư mục.
            Err(_) if fs::symlink_metadata(&path).is_ok() => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// `a.md`, `a (2).md`, `a (3).md`...
fn numbered(name: &OsStr, n: u32) -> OsString {
    // Hệ file giới hạn 255 byte một tên; chừa chỗ cho phần đánh số.
    const MAX: usize = 240;
    if n == 1 && name.len() <= MAX {
        return name.to_owned();
    }
    let path = Path::new(name);
    let mut out = path.file_stem().unwrap_or(name).to_owned();
    let ext = path.extension().filter(|ext| ext.len() < 32);
    let room = MAX - ext.map_or(0, |ext| ext.len() + 1);
    if out.len() > room {
        let text = out.to_string_lossy();
        out = text[..text.floor_char_boundary(room)].into();
    }
    if n > 1 {
        out.push(format!(" ({n})"));
    }
    if let Some(ext) = ext {
        out.push(".");
        out.push(ext);
    }
    out
}

/// Đẩy xuống đĩa bản mà crate `trash` có thể đã chép sang ổ chứa Thùng rác nhà.
#[cfg(target_os = "linux")]
fn sync_after_trash(path: &Path) -> io::Result<()> {
    let env = |key| std::env::var_os(key).filter(|v| !v.is_empty());
    let home_trash = env("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env("HOME").map(|home| Path::new(&home).join(".local/share")))
        .map(|data| data.join("Trash/files"));
    for dir in path.parent().into_iter().chain(home_trash.as_deref()) {
        match fs::File::open(dir) {
            Ok(handle) => rustix::fs::syncfs(handle)?,
            // Chưa có Thùng rác nhà nghĩa là file không nằm ở đó.
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn sync_after_trash(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(not(windows))]
fn os_trash_is_safe(_path: &Path) -> bool {
    true
}

/// USB và ổ mạng trên Windows không có Thùng rác; "xóa" ở đó có thể là xóa hẳn.
#[cfg(windows)]
fn os_trash_is_safe(path: &Path) -> bool {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumePathNameW};
    const DRIVE_FIXED: u32 = 3;

    // Thư mục cha có thể là junction sang ổ khác.
    let Some(parent) = path.parent().and_then(|p| fs::canonicalize(p).ok()) else {
        return false;
    };
    let Ok(wide) = super::real_fs::wide(&parent) else {
        return false;
    };
    let mut root = vec![0u16; wide.len() + 8];
    // SAFETY: `wide` kết thúc bằng NUL; `root` ghi được đúng số phần tử đã báo.
    unsafe {
        GetVolumePathNameW(wide.as_ptr(), root.as_mut_ptr(), root.len() as u32) != 0
            && GetDriveTypeW(root.as_ptr()) == DRIVE_FIXED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let note = d.path().join("ghi chú.md");
        fs::write(&note, "chữ").unwrap();
        let bin = d.path().join("app/trash");
        (d, note, bin)
    }

    #[test]
    fn dir_trash_never_overwrites() {
        let (_d, note, dir) = setup();
        let bin = DirTrash { dir };
        bin.trash_file(&note).unwrap();
        assert!(!note.exists());
        fs::write(&note, "hai").unwrap();
        bin.trash_file(&note).unwrap();
        bin.trash_bytes("ghi chú.md", b"ba").unwrap();
        assert_eq!(
            names(&bin.dir),
            ["ghi chú (2).md", "ghi chú (3).md", "ghi chú.md"]
        );
        assert_eq!(
            fs::read(bin.dir.join("ghi chú.md")).unwrap(),
            "chữ".as_bytes()
        );
        assert_eq!(fs::read(bin.dir.join("ghi chú (2).md")).unwrap(), b"hai");
        assert_eq!(fs::read(bin.dir.join("ghi chú (3).md")).unwrap(), b"ba");
    }

    #[test]
    fn failure_leaves_original() {
        let (d, note, _) = setup();
        let blocked = d.path().join("là file");
        fs::write(&blocked, "").unwrap();
        let bin = DirTrash { dir: blocked };
        assert!(bin.trash_file(&note).is_err());
        assert_eq!(fs::read(&note).unwrap(), "chữ".as_bytes());
        assert!(bin.trash_file(&d.path().join("thiếu.md")).is_err());
        assert!(bin.trash_file(d.path()).is_err());
    }

    #[test]
    fn os_trash_outcomes_never_lose_text() {
        // Hệ chuyển được: không để lại bản giữ hộ.
        let (d, note, dir) = setup();
        let moved = d.path().join("thùng rác hệ.md");
        trash_with(&note, &dir, |p| fs::rename(p, &moved)).unwrap();
        assert!(!note.exists() && moved.exists());
        assert!(names(&dir).is_empty());

        // Hệ từ chối: vào thư mục dự phòng.
        let (_d, note, dir) = setup();
        trash_with(&note, &dir, |_| Err(io::ErrorKind::Unsupported.into())).unwrap();
        assert!(!note.exists());
        assert_eq!(names(&dir), ["ghi chú.md"]);

        // Báo lỗi mà file đã mất: giữ bản của mình.
        let (_d, note, dir) = setup();
        trash_with(&note, &dir, |p| {
            fs::remove_file(p)?;
            Err(io::ErrorKind::Other.into())
        })
        .unwrap();
        assert_eq!(fs::read(dir.join("ghi chú.md")).unwrap(), "chữ".as_bytes());

        // Báo xong mà file vẫn y nguyên: tự chuyển.
        let (_d, note, dir) = setup();
        trash_with(&note, &dir, |_| Ok(())).unwrap();
        assert!(!note.exists());
        assert_eq!(names(&dir), ["ghi chú.md"]);

        // App khác ghi xen: không xóa chữ mới, vẫn còn chữ cũ.
        for ok in [true, false] {
            let (_d, note, dir) = setup();
            let result = trash_with(&note, &dir, |p| {
                fs::write(p, "mới")?;
                if ok {
                    Ok(())
                } else {
                    Err(io::ErrorKind::Other.into())
                }
            });
            assert_eq!(result.is_ok(), ok);
            assert_eq!(fs::read(&note).unwrap(), "mới".as_bytes());
            assert_eq!(names(&dir), ["ghi chú.md"]);
        }
    }

    #[test]
    fn trash_bytes_always_leaves_one_copy() {
        let d = tempfile::tempdir().unwrap();
        let (dir, moved) = (d.path().join("bin"), d.path().join("hệ.md"));
        trash_bytes_with("a.md", b"x", &dir, |p| fs::rename(p, &moved)).unwrap();
        assert!(names(&dir).is_empty());
        assert_eq!(fs::read(&moved).unwrap(), b"x");
        trash_bytes_with("a.md", b"x", &dir, |_| Err(io::ErrorKind::Other.into())).unwrap();
        assert_eq!(names(&dir), ["a.md"]);
        fs::remove_file(dir.join("a.md")).unwrap();
        // Báo lỗi mà bản đó đã mất.
        trash_bytes_with("a.md", b"x", &dir, |p| {
            fs::remove_file(p)?;
            Err(io::ErrorKind::Other.into())
        })
        .unwrap();
        assert_eq!(names(&dir).len(), 1);
    }

    #[test]
    fn names_are_safe_and_short() {
        assert_eq!(safe_name("../a:b.md"), ".._a_b.md");
        assert_eq!(safe_name(".."), "ghi chú.md");
        let d = tempfile::tempdir().unwrap();
        let long = format!("{}.md", "ế".repeat(84));
        for _ in 0..2 {
            let path = write_unique(d.path(), OsStr::new(&long), b"x").unwrap();
            assert_eq!(path.extension().unwrap(), "md");
        }
        assert_eq!(names(d.path()).len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_target_survives() {
        let (d, note, dir) = setup();
        let link = d.path().join("link.md");
        std::os::unix::fs::symlink(&note, &link).unwrap();
        trash_to_dir(&link, &dir).unwrap();
        assert!(fs::symlink_metadata(&link).is_err());
        assert!(note.exists());
        assert_eq!(fs::read(dir.join("link.md")).unwrap(), "chữ".as_bytes());
    }
}
