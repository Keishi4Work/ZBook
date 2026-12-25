//! Chỗ trống trên đĩa.

use std::io;
use std::path::Path;

/// Số byte còn ghi được vào ổ chứa `dir`. `dir` phải có sẵn.
#[cfg(target_os = "linux")]
pub fn free(dir: &Path) -> io::Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes())?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` kết thúc bằng NUL, `stat` đủ chỗ cho kết quả
    if unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: trả về 0 là đã điền xong
    let stat = unsafe { stat.assume_init() };
    // `f_bavail`: không tính phần chỉ root dùng được
    Ok(stat.f_bavail * stat.f_frsize)
}

#[cfg(windows)]
pub fn free(dir: &Path) -> io::Result<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::HSTRING;
    let mut free = 0;
    // SAFETY: con trỏ trỏ tới biến còn sống
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(dir), Some(&mut free), None, None)? };
    Ok(free)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_room_left() {
        assert!(free(&std::env::temp_dir()).unwrap() > 0);
        assert!(free(Path::new("/không/có/ở/đây")).is_err());
    }
}
