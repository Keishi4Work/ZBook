//! [`NoteFs`] chạy trên đĩa thật.
//!
//! Luật chung: không hàm nào ghi đè một tên đang có (trừ `rename_replace`), và bản nguồn chỉ bị
//! gỡ khi bản đích đã nằm trên đĩa.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use super::fs::{FileId, NoteFs};

#[cfg(windows)]
pub(super) use sys::wide;

#[derive(Clone, Copy, Debug, Default)]
pub struct RealFs;

impl NoteFs for RealFs {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        // Mở một FIFO sẽ treo mãi, nên phải hỏi loại file trước khi mở.
        if !fs::metadata(path)?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "không phải file thường",
            ));
        }
        fs::read(path)
    }

    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let file = OpenOptions::new().write(true).create_new(true).open(path)?;
        fill_new(file, path, bytes)
    }

    fn exchange(&self, a: &Path, b: &Path) -> io::Result<()> {
        sys::exchange(a, b)
    }

    fn replace_with_backup(&self, tmp: &Path, target: &Path, backup: &Path) -> io::Result<()> {
        sys::replace_with_backup(tmp, target, backup)
    }

    fn rename_noreplace(&self, from: &Path, to: &Path) -> io::Result<()> {
        sys::rename_noreplace(from, to)
    }

    fn rename_replace(&self, from: &Path, to: &Path) -> io::Result<()> {
        sys::rename_replace(from, to)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }

    fn create_dir(&self, path: &Path) -> io::Result<()> {
        fs::create_dir(path)
    }

    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        fs::remove_dir(path)
    }

    fn sync_dir(&self, dir: &Path) -> io::Result<()> {
        sys::sync_dir(dir)
    }

    fn list(&self, dir: &Path) -> io::Result<Vec<(PathBuf, bool)>> {
        fs::read_dir(dir)?
            .map(|entry| {
                let entry = entry?;
                // Không theo symlink: thư mục trỏ vòng sẽ làm lượt quét chạy mãi.
                let is_dir = entry.file_type()?.is_dir();
                Ok((PathBuf::from(entry.file_name()), is_dir))
            })
            .collect()
    }

    fn file_id(&self, path: &Path) -> io::Result<FileId> {
        sys::file_id(path)
    }

    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        fs::canonicalize(path)
    }

    fn link_target(&self, path: &Path) -> Option<PathBuf> {
        let to = fs::read_link(path).ok()?;
        Some(path.parent()?.join(to))
    }

    fn is_readonly(&self, path: &Path) -> io::Result<bool> {
        Ok(fs::metadata(path)?.permissions().readonly())
    }

    fn copy_permissions(&self, from: &Path, to: &Path) -> io::Result<()> {
        sys::copy_permissions(from, to)
    }
}

/// Ghi hết và fsync vào file vừa được chính mình tạo bằng `create_new`; lỗi thì gỡ file dở.
pub(super) fn fill_new(mut file: File, path: &Path, bytes: &[u8]) -> io::Result<()> {
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    if written.is_err() {
        drop(file);
        let _ = fs::remove_file(path);
    }
    written
}

#[cfg(unix)]
mod sys {
    use std::os::unix::fs::MetadataExt;

    use super::*;

    #[cfg(target_os = "linux")]
    fn rename_with(from: &Path, to: &Path, flags: rustix::fs::RenameFlags) -> io::Result<()> {
        use rustix::fs::{CWD, renameat_with};
        use rustix::io::Errno;

        renameat_with(CWD, from, CWD, to, flags).map_err(|errno| match errno {
            Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP => {
                io::Error::new(io::ErrorKind::Unsupported, io::Error::from(errno))
            }
            other => other.into(),
        })
    }

    #[cfg(target_os = "linux")]
    pub fn exchange(a: &Path, b: &Path) -> io::Result<()> {
        rename_with(a, b, rustix::fs::RenameFlags::EXCHANGE)
    }

    #[cfg(not(target_os = "linux"))]
    pub fn exchange(_a: &Path, _b: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn replace_with_backup(_tmp: &Path, _target: &Path, _backup: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
        #[cfg(target_os = "linux")]
        let result = match rename_with(from, to, rustix::fs::RenameFlags::NOREPLACE) {
            Err(e) if e.kind() == io::ErrorKind::Unsupported => rename_by_link(from, to),
            other => other,
        };
        #[cfg(not(target_os = "linux"))]
        let result = rename_by_link(from, to);

        match result {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && is_case_only(from, to) => {
                fs::rename(from, to)
            }
            other => other,
        }
    }

    /// `a.md` -> `A.md` trên ổ không phân biệt hoa thường (USB): "đích đã có" chính là nguồn.
    /// Phải đòi `nlink == 1`, nếu không hai hard link thật sẽ lọt vào đây.
    fn is_case_only(from: &Path, to: &Path) -> bool {
        let lower = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
        let (Ok(a), Ok(b)) = (fs::symlink_metadata(from), fs::symlink_metadata(to)) else {
            return false;
        };
        from.parent() == to.parent()
            && from.file_name() != to.file_name()
            && lower(from) == lower(to)
            && (a.dev(), a.ino()) == (b.dev(), b.ino())
            && (a.is_dir() || a.nlink() == 1)
    }

    pub(super) fn rename_by_link(from: &Path, to: &Path) -> io::Result<()> {
        if fs::symlink_metadata(from)?.is_dir() {
            // `rename` thư mục không bao giờ đè file hay thư mục có nội dung.
            if fs::symlink_metadata(to).is_ok() {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            return fs::rename(from, to);
        }
        match fs::hard_link(from, to) {
            Ok(()) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::AlreadyExists
                        | io::ErrorKind::NotFound
                        | io::ErrorKind::CrossesDevices
                        | io::ErrorKind::StorageFull
                        | io::ErrorKind::ReadOnlyFilesystem
                ) =>
            {
                return Err(e);
            }
            Err(_) => return rename_by_copy(from, to),
        }
        let removed = sync_parent(to).and_then(|()| unlink_same(from, to));
        if removed.is_err() {
            // Chỉ lùi khi `to` vẫn là hard link mình vừa tạo, không phải file app khác mới đặt vào.
            if let (Ok(a), Ok(b)) = (file_id(from), file_id(to))
                && a == b
            {
                let _ = fs::remove_file(to);
            }
        }
        removed
    }

    /// Bỏ tên `from`, chỉ khi nó vẫn là chính file đã có tên `to`. App khác có thể vừa đổi tên một
    /// file mới đè lên `from`, nên dời nó sang tên riêng rồi mới xét, không xóa thẳng.
    fn unlink_same(from: &Path, to: &Path) -> io::Result<()> {
        let aside = from.with_file_name(format!(".~zbook-{}.old", uuid::Uuid::new_v4()));
        fs::rename(from, &aside)?;
        if file_id(&aside)? == file_id(to)? {
            return fs::remove_file(&aside);
        }
        fs::hard_link(&aside, from)?;
        fs::remove_file(&aside)?;
        Err(io::Error::new(
            io::ErrorKind::ResourceBusy,
            "file nguồn vừa bị thay",
        ))
    }

    pub(super) fn rename_by_copy(from: &Path, to: &Path) -> io::Result<()> {
        let bytes = RealFs.read(from)?;
        RealFs.write_new(to, &bytes)?;
        let _ = copy_permissions(from, to);
        let removed = sync_parent(to).and_then(|()| {
            // App khác có thể vừa ghi vào nguồn trong lúc chép.
            if fs::read(from)? != bytes {
                return Err(io::Error::new(
                    io::ErrorKind::ResourceBusy,
                    "file nguồn đổi trong lúc chép",
                ));
            }
            fs::remove_file(from)
        });
        // Nguồn không còn thì bản chép là bản duy nhất, phải giữ.
        if removed.is_err()
            && fs::symlink_metadata(from).is_ok()
            && fs::read(to).is_ok_and(|now| now == bytes)
        {
            let _ = fs::remove_file(to);
        }
        removed
    }

    fn sync_parent(path: &Path) -> io::Result<()> {
        match path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => sync_dir(dir),
            _ => sync_dir(Path::new(".")),
        }
    }

    pub fn rename_replace(from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)
    }

    pub fn sync_dir(dir: &Path) -> io::Result<()> {
        match File::open(dir)?.sync_all() {
            // Vài hệ file (FUSE, mạng) không cho fsync thư mục.
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::InvalidInput | io::ErrorKind::Unsupported
                ) =>
            {
                Ok(())
            }
            other => other,
        }
    }

    pub fn file_id(path: &Path) -> io::Result<FileId> {
        let meta = fs::metadata(path)?;
        Ok(FileId {
            volume: meta.dev(),
            index: meta.ino().into(),
        })
    }

    pub fn copy_permissions(from: &Path, to: &Path) -> io::Result<()> {
        fs::set_permissions(to, fs::metadata(from)?.permissions())
    }
}

#[cfg(windows)]
mod sys {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::{Component, Prefix};
    use std::ptr;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{ERROR_INVALID_FUNCTION, ERROR_NOT_SUPPORTED};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_INFO, FileIdInfo,
        GetFileInformationByHandle, GetFileInformationByHandleEx, MOVEFILE_REPLACE_EXISTING,
        MOVEFILE_WRITE_THROUGH, MoveFileExW, REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW,
    };

    use super::*;

    /// Đường dẫn cho API `...W`. Dài quá giới hạn 260 thì phải có tiền tố `\\?\`.
    pub fn wide(path: &Path) -> io::Result<Vec<u16>> {
        const LONG: usize = 248;
        let path = std::path::absolute(path)?;
        let plain: Vec<u16> = path.as_os_str().encode_wide().collect();
        if plain.contains(&0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "đường dẫn có ký tự NUL",
            ));
        }
        let mut out: Vec<u16> = Vec::with_capacity(plain.len() + 8);
        let kind = match path.components().next() {
            Some(Component::Prefix(prefix)) if plain.len() >= LONG => Some(prefix.kind()),
            _ => None,
        };
        match kind {
            Some(Prefix::Disk(_)) => {
                out.extend(r"\\?\".encode_utf16());
                out.extend(&plain);
            }
            Some(Prefix::UNC(..)) => {
                out.extend(r"\\?\UNC\".encode_utf16());
                out.extend(&plain[2..]);
            }
            _ => out.extend(&plain),
        }
        out.push(0);
        Ok(out)
    }

    fn last_error() -> io::Error {
        let error = io::Error::last_os_error();
        match error.raw_os_error().map(|code| code as u32) {
            Some(ERROR_INVALID_FUNCTION | ERROR_NOT_SUPPORTED) => {
                io::Error::new(io::ErrorKind::Unsupported, error)
            }
            _ => error,
        }
    }

    fn move_file(from: &Path, to: &Path, flags: u32) -> io::Result<()> {
        let (from, to) = (wide(from)?, wide(to)?);
        // SAFETY: hai chuỗi UTF-16 kết thúc bằng NUL, sống tới hết lời gọi.
        if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), flags) } == 0 {
            return Err(last_error());
        }
        Ok(())
    }

    pub fn exchange(_a: &Path, _b: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn replace_with_backup(tmp: &Path, target: &Path, backup: &Path) -> io::Result<()> {
        // `ReplaceFileW` đè luôn bản lưu cùng tên đang có.
        match fs::symlink_metadata(backup) {
            Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let (target_w, tmp_w, backup_w) = (wide(target)?, wide(tmp)?, wide(backup)?);
        // SAFETY: ba chuỗi UTF-16 kết thúc bằng NUL; hai con trỏ cuối là tham số dành riêng.
        let ok = unsafe {
            ReplaceFileW(
                target_w.as_ptr(),
                tmp_w.as_ptr(),
                backup_w.as_ptr(),
                REPLACEFILE_IGNORE_MERGE_ERRORS,
                ptr::null(),
                ptr::null(),
            )
        };
        if ok != 0 {
            // Không có cờ ghi thẳng, nên đẩy phần đổi tên xuống đĩa bằng cách flush file.
            if let Ok(file) = OpenOptions::new().write(true).open(target) {
                let _ = file.sync_all();
            }
            return Ok(());
        }
        let error = last_error();
        // 1175 và 1176 (có tên bản lưu): không đổi gì. 1177: `target` đang mang tên `backup`.
        // Xét theo thứ có trên đĩa thay vì theo mã lỗi, để lỗi lạ cũng được đưa về.
        for attempt in 0..10 {
            if fs::symlink_metadata(target).is_ok() || fs::symlink_metadata(backup).is_err() {
                return Err(error);
            }
            // Trình quét virus hay giữ file vài chục ms.
            std::thread::sleep(Duration::from_millis(10 * attempt));
            if rename_noreplace(backup, target).is_ok() {
                return Err(error);
            }
        }
        Err(io::Error::other(format!(
            "{error}; bản cũ còn ở {}",
            backup.display()
        )))
    }

    pub fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
        move_file(from, to, MOVEFILE_WRITE_THROUGH)
    }

    pub fn rename_replace(from: &Path, to: &Path) -> io::Result<()> {
        move_file(from, to, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)
    }

    pub fn sync_dir(_dir: &Path) -> io::Result<()> {
        Ok(())
    }

    pub fn file_id(path: &Path) -> io::Result<FileId> {
        // Quyền 0 đủ để hỏi định danh, kể cả khi app khác đang giữ file.
        let file = OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)?;
        let handle = file.as_raw_handle();
        let mut info = FILE_ID_INFO::default();
        // SAFETY: `handle` còn mở, bộ đệm đúng kiểu và đúng cỡ của `FileIdInfo`.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                handle,
                FileIdInfo,
                ptr::from_mut(&mut info).cast(),
                size_of::<FILE_ID_INFO>() as u32,
            )
        };
        if ok != 0 {
            return Ok(FileId {
                volume: info.VolumeSerialNumber,
                index: u128::from_le_bytes(info.FileId.Identifier),
            });
        }
        // FAT và vài ổ mạng không có `FileIdInfo`.
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: `handle` còn mở, `info` ghi được.
        if unsafe { GetFileInformationByHandle(handle, &mut info) } == 0 {
            return Err(last_error());
        }
        Ok(FileId {
            volume: info.dwVolumeSerialNumber.into(),
            index: (u128::from(info.nFileIndexHigh) << 32) | u128::from(info.nFileIndexLow),
        })
    }

    pub fn copy_permissions(_from: &Path, _to: &Path) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn kind<T: std::fmt::Debug>(result: io::Result<T>) -> io::ErrorKind {
        result.unwrap_err().kind()
    }

    #[test]
    fn write_new_never_overwrites() {
        let d = dir();
        let p = d.path().join("ghi chú.md");
        RealFs.write_new(&p, "chữ".as_bytes()).unwrap();
        assert_eq!(
            kind(RealFs.write_new(&p, b"khac")),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(RealFs.read(&p).unwrap(), "chữ".as_bytes());
    }

    #[test]
    fn read_rejects_non_regular() {
        assert!(RealFs.read(dir().path()).is_err());
    }

    fn check_noreplace(rename: fn(&Path, &Path) -> io::Result<()>) {
        let d = dir();
        let p = |name: &str| d.path().join(name);
        fs::write(p("a"), "A").unwrap();
        fs::write(p("b"), "B").unwrap();
        assert_eq!(kind(rename(&p("a"), &p("b"))), io::ErrorKind::AlreadyExists);
        assert_eq!(kind(rename(&p("thiếu"), &p("x"))), io::ErrorKind::NotFound);
        assert_eq!(fs::read(p("a")).unwrap(), b"A");
        assert_eq!(fs::read(p("b")).unwrap(), b"B");
        fs::remove_file(p("b")).unwrap();
        rename(&p("a"), &p("b")).unwrap();
        assert!(!p("a").exists());
        assert_eq!(fs::read(p("b")).unwrap(), b"A");
    }

    #[test]
    fn rename_noreplace_keeps_both() {
        check_noreplace(|a, b| RealFs.rename_noreplace(a, b));
    }

    #[cfg(unix)]
    #[test]
    fn rename_fallbacks_keep_both() {
        check_noreplace(sys::rename_by_link);
        check_noreplace(sys::rename_by_copy);
    }

    #[cfg(unix)]
    #[test]
    fn r3_rename_by_link_xoa_ban_app_khac_vua_thay() {
        let mut lost = 0;
        for n in 0..300 {
            let d = dir();
            let (t, b, o) = (
                d.path().join("a.md"),
                d.path().join("x.bak"),
                d.path().join("other"),
            );
            fs::write(&t, "goc").unwrap();
            fs::write(&o, "ngoai").unwrap();
            let (t2, b2, o2) = (t.clone(), b.clone(), o.clone());
            let h = std::thread::spawn(move || {
                while fs::symlink_metadata(&b2).is_err() {
                    std::hint::spin_loop();
                }
                // app khac luu kieu ghi-tam-roi-doi-ten
                fs::rename(o2, t2).unwrap();
            });
            let r = sys::rename_by_link(&t, &b);
            h.join().unwrap();
            if r.is_ok() && !t.exists() && fs::read(&b).unwrap() == b"goc" {
                lost += 1;
                let _ = n;
            }
        }
        assert_eq!(lost, 0, "ban cua app khac bi xoa {lost}/300 lan");
    }

    #[test]
    fn rename_case_only_and_replace() {
        let d = dir();
        let (a, b) = (d.path().join("a.md"), d.path().join("A.md"));
        fs::write(&a, "x").unwrap();
        RealFs.rename_noreplace(&a, &b).unwrap();
        assert_eq!(
            RealFs.list(d.path()).unwrap(),
            [(PathBuf::from("A.md"), false)]
        );
        let c = d.path().join("c.md");
        fs::write(&c, "y").unwrap();
        RealFs.rename_replace(&c, &b).unwrap();
        assert_eq!(fs::read(&b).unwrap(), b"y");
    }

    #[cfg(unix)]
    #[test]
    fn hard_links_are_not_case_only() {
        let d = dir();
        let (a, b) = (d.path().join("a.md"), d.path().join("A.md"));
        fs::write(&a, "x").unwrap();
        // Ổ phân biệt hoa thường thì đây là hai tên thật của một file.
        if fs::hard_link(&a, &b).is_ok() {
            assert_eq!(
                kind(RealFs.rename_noreplace(&a, &b)),
                io::ErrorKind::AlreadyExists
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn exchange_swaps_contents() {
        let d = dir();
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        fs::write(&a, "A").unwrap();
        fs::write(&b, "B").unwrap();
        let id = RealFs.file_id(&a).unwrap();
        match RealFs.exchange(&a, &b) {
            Ok(()) => {
                assert_eq!(fs::read(&a).unwrap(), b"B");
                assert_eq!(fs::read(&b).unwrap(), b"A");
                assert_eq!(RealFs.file_id(&b).unwrap(), id);
                assert_eq!(
                    kind(RealFs.exchange(&a, &d.path().join("thiếu"))),
                    io::ErrorKind::NotFound
                );
            }
            Err(e) => {
                assert_eq!(e.kind(), io::ErrorKind::Unsupported);
                assert_eq!(fs::read(&a).unwrap(), b"A");
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn replace_with_backup_keeps_old() {
        let d = dir();
        let p = |name: &str| d.path().join(name);
        fs::write(p("t"), "cũ").unwrap();
        fs::write(p("tmp"), "mới").unwrap();
        fs::write(p("đã có"), "z").unwrap();
        assert_eq!(
            kind(RealFs.replace_with_backup(&p("tmp"), &p("t"), &p("đã có"))),
            io::ErrorKind::AlreadyExists
        );
        RealFs
            .replace_with_backup(&p("tmp"), &p("t"), &p("bak"))
            .unwrap();
        assert_eq!(fs::read(p("t")).unwrap(), "mới".as_bytes());
        assert_eq!(fs::read(p("bak")).unwrap(), "cũ".as_bytes());
        assert!(!p("tmp").exists());
    }

    #[cfg(unix)]
    #[test]
    fn permissions_symlink_and_sync() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir();
        let p = |name: &str| d.path().join(name);
        fs::write(p("a"), "A").unwrap();
        fs::write(p("b"), "B").unwrap();
        fs::set_permissions(p("a"), fs::Permissions::from_mode(0o440)).unwrap();
        assert!(RealFs.is_readonly(&p("a")).unwrap());
        assert!(!RealFs.is_readonly(&p("b")).unwrap());
        RealFs.copy_permissions(&p("a"), &p("b")).unwrap();
        let mode = fs::metadata(p("b")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o440);
        std::os::unix::fs::symlink(p("a"), p("link")).unwrap();
        assert_eq!(
            RealFs.resolve(&p("link")).unwrap(),
            RealFs.resolve(&p("a")).unwrap()
        );
        assert_eq!(kind(RealFs.resolve(&p("thiếu"))), io::ErrorKind::NotFound);
        RealFs.sync_dir(d.path()).unwrap();
    }
}
