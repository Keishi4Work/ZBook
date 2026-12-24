//! Một phiên bản app cho mỗi `data_dir` (07 mục 2). Đây là điều kiện an toàn dữ liệu: hai tiến trình sẽ dọn nhầm file
//! phụ và nháp của nhau, nên phải có [`Instance`] trước khi mở DB.

use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

/// Thứ lần mở app sau nhờ bản đang chạy làm.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    /// Đường dẫn tuyệt đối hoặc link `zbook://`. Trống: chỉ đưa cửa sổ lên trước.
    pub open: Vec<String>,
    /// `XDG_ACTIVATION_TOKEN` của lần mở sau: thiếu nó thì Wayland không cho app tự lên trước.
    pub token: Option<String>,
}

impl Request {
    /// Từ tham số dòng lệnh. Đường dẫn tương đối tính từ thư mục hiện tại của tiến trình này.
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Self {
        let absolute = |a: String| match std::path::absolute(&a) {
            Ok(p) if !a.starts_with("zbook:") => p.to_string_lossy().into_owned(),
            _ => a,
        };
        Self {
            open: args.into_iter().map(absolute).collect(),
            token: std::env::var("XDG_ACTIVATION_TOKEN").ok(),
        }
    }
}

pub enum Claim {
    Owner(Instance),
    /// Đã có bản khác chạy và nó đã nhận yêu cầu.
    Sent,
}

/// Giữ khóa tới khi tiến trình kết thúc.
pub struct Instance {
    lock: File,
    requests: flume::Receiver<Request>,
}

impl Instance {
    /// Yêu cầu từ các lần mở sau.
    pub fn requests(&self) -> &flume::Receiver<Request> {
        &self.requests
    }
}

/// Mở khóa hẳn chứ không chỉ đóng file: tiến trình con đang ở giữa `fork` và `exec` còn giữ một bản của handle.
impl Drop for Instance {
    fn drop(&mut self) {
        let _ = self.lock.unlock();
    }
}

/// Lấy khóa của `data_dir`, hoặc gửi `request` cho bản đang giữ khóa.
pub fn claim(data_dir: &Path, request: &Request) -> io::Result<Claim> {
    std::fs::create_dir_all(data_dir)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(data_dir.join("zbook.lock"))?;
    match lock.try_lock() {
        Ok(()) => Ok(Claim::Owner(Instance {
            requests: channel::listen(data_dir)?,
            lock,
        })),
        Err(TryLockError::WouldBlock) => {
            channel::send(data_dir, request)?;
            Ok(Claim::Sent)
        }
        Err(TryLockError::Error(e)) => Err(e),
    }
}

#[cfg(unix)]
mod channel {
    use super::Request;
    use std::io::{self, Read, Write};
    use std::os::unix::fs::DirBuilderExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    const TIMEOUT: Duration = Duration::from_secs(2);
    const MAX_BYTES: u64 = 1 << 20;

    /// Trong `$XDG_RUNTIME_DIR/zbook/`, tên theo `data_dir`. Đường dẫn socket chỉ dài được 108 byte.
    fn socket(data_dir: &Path) -> io::Result<PathBuf> {
        let run = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty());
        let Some(run) = run else {
            return Ok(data_dir.join("zbook.sock"));
        };
        let dir = PathBuf::from(run).join("zbook");
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
        let data_dir = data_dir.canonicalize()?;
        let id = blake3::hash(data_dir.as_os_str().as_encoded_bytes()).to_hex();
        Ok(dir.join(format!("{}.sock", &id[..16])))
    }

    pub fn listen(data_dir: &Path) -> io::Result<flume::Receiver<Request>> {
        let path = socket(data_dir)?;
        // Đang giữ khóa nên socket còn sót là của phiên đã chết.
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let listener = UnixListener::bind(&path)?;
        let (tx, rx) = flume::unbounded();
        std::thread::Builder::new()
            .name("single".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    let request = stream.and_then(|s| receive(&s));
                    if let Ok(request) = request
                        && tx.send(request).is_err()
                    {
                        return;
                    }
                }
            })?;
        Ok(rx)
    }

    fn receive(stream: &UnixStream) -> io::Result<Request> {
        stream.set_read_timeout(Some(TIMEOUT))?;
        let mut bytes = Vec::new();
        stream.take(MAX_BYTES).read_to_end(&mut bytes)?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub fn send(data_dir: &Path, request: &Request) -> io::Result<()> {
        let path = socket(data_dir)?;
        // Bản kia có thể vừa lấy khóa mà chưa mở socket.
        let end = Instant::now() + TIMEOUT;
        let mut stream = loop {
            match UnixStream::connect(&path) {
                Ok(s) => break s,
                Err(e) if Instant::now() >= end => return Err(e),
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        stream.set_write_timeout(Some(TIMEOUT))?;
        stream.write_all(&serde_json::to_vec(request)?)
    }
}

/// Windows: có khóa, chưa chuyển được yêu cầu sang bản đang chạy (M8).
#[cfg(not(unix))]
mod channel {
    use super::Request;
    use std::io;
    use std::path::Path;

    pub fn listen(_: &Path) -> io::Result<flume::Receiver<Request>> {
        Ok(flume::unbounded().1)
    }

    pub fn send(_: &Path, _: &Request) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_instance_hands_over_and_the_lock_is_released() {
        let dir = tempfile::tempdir().unwrap();
        let none = Request::default();
        let Claim::Owner(first) = claim(dir.path(), &none).unwrap() else {
            panic!("chưa ai giữ khóa");
        };
        let want = Request {
            open: vec!["/sach/Giải tích.pdf".into()],
            token: Some("t".into()),
        };
        assert!(matches!(claim(dir.path(), &want).unwrap(), Claim::Sent));
        if cfg!(unix) {
            let wait = std::time::Duration::from_secs(5);
            assert_eq!(first.requests().recv_timeout(wait).unwrap(), want);
        }
        drop(first);
        assert!(matches!(claim(dir.path(), &none).unwrap(), Claim::Owner(_)));
    }

    #[test]
    fn relative_paths_become_absolute_and_links_stay() {
        let r = Request::from_args(["a.pdf".into(), "zbook://doc/1".into()]);
        assert!(Path::new(&r.open[0]).is_absolute() && r.open[0].ends_with("a.pdf"));
        assert_eq!(r.open[1], "zbook://doc/1");
    }
}
