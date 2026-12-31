//! Một phiên bản app cho mỗi `data_dir` (07 mục 2). Đây là điều kiện an toàn dữ liệu: hai tiến trình sẽ dọn nhầm file
//! phụ và nháp của nhau, nên phải có [`Instance`] trước khi mở DB.

use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Bản đang chạy có chừng này để nhận yêu cầu, hoặc để đóng xong.
const PATIENCE: Duration = Duration::from_secs(10);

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
    pub fn from_args(args: impl IntoIterator<Item = OsString>) -> Self {
        // Tên không phải UTF-8 thành đường dẫn sai, và app sẽ báo không đọc được file đó
        let absolute = |a: OsString| match std::path::absolute(&a) {
            Ok(p) if !a.to_string_lossy().starts_with("zbook:") => p.to_string_lossy().into_owned(),
            _ => a.to_string_lossy().into_owned(),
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
    data_dir: PathBuf,
    requests: flume::Receiver<Request>,
    closing: Arc<AtomicBool>,
}

impl Instance {
    /// Yêu cầu từ các lần mở sau.
    pub fn requests(&self) -> &flume::Receiver<Request> {
        &self.requests
    }

    /// Gọi khi bắt đầu đóng app: từ đây lần mở sau phải chờ khóa rồi tự chạy, thay vì gửi yêu cầu vào chỗ không còn
    /// ai đọc.
    pub fn stop_listening(&self) {
        self.closing.store(true, Ordering::Release);
    }
}

/// Mở khóa hẳn chứ không chỉ đóng file: tiến trình con đang ở giữa `fork` và `exec` còn giữ một bản của handle.
impl Drop for Instance {
    fn drop(&mut self) {
        self.stop_listening();
        channel::close(&self.data_dir);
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
    let end = Instant::now() + PATIENCE;
    loop {
        match lock.try_lock() {
            Ok(()) => {
                let closing = Arc::new(AtomicBool::new(false));
                return Ok(Claim::Owner(Instance {
                    // Không mở được cổng nhận thì chỉ mất việc chuyển file từ lần mở sau, app vẫn phải chạy
                    requests: channel::listen(data_dir, closing.clone())
                        .unwrap_or_else(|_| flume::unbounded().1),
                    lock,
                    data_dir: data_dir.to_owned(),
                    closing,
                }));
            }
            Err(TryLockError::WouldBlock) => {
                // Không ai nhận: bản kia đang mở hoặc đang đóng dở, thử lại cho tới khi nó xong
                if channel::send(data_dir, request).is_ok() {
                    return Ok(Claim::Sent);
                }
            }
            Err(TryLockError::Error(e)) => return Err(e),
        }
        if Instant::now() >= end {
            let why = "Zbook đang chạy nhưng không trả lời";
            return Err(io::Error::new(io::ErrorKind::TimedOut, why));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(unix)]
mod channel {
    use super::Request;
    use std::io::{self, Read, Write};
    use std::net::Shutdown;
    use std::os::unix::fs::DirBuilderExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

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

    pub fn listen(
        data_dir: &Path,
        closing: Arc<AtomicBool>,
    ) -> io::Result<flume::Receiver<Request>> {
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
                for mut stream in listener.incoming().flatten() {
                    let request = receive(&stream);
                    if closing.load(Ordering::Acquire) {
                        return;
                    }
                    if let Ok(request) = request
                        && tx.send(request).is_ok()
                    {
                        // Bên kia chỉ thoát khi thấy byte này
                        let _ = stream.write_all(b"+");
                    }
                }
            })?;
        Ok(rx)
    }

    /// Bản sau tự xóa socket rồi mở lại, nên không phải trả tên.
    pub fn close(_data_dir: &Path) {}

    fn receive(stream: &UnixStream) -> io::Result<Request> {
        stream.set_read_timeout(Some(TIMEOUT))?;
        let mut bytes = Vec::new();
        stream.take(MAX_BYTES).read_to_end(&mut bytes)?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub fn send(data_dir: &Path, request: &Request) -> io::Result<()> {
        let mut stream = UnixStream::connect(socket(data_dir)?)?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.write_all(&serde_json::to_vec(request)?)?;
        stream.shutdown(Shutdown::Write)?;
        stream.read_exact(&mut [0])
    }
}

/// Windows: named pipe, vì khóa file ở đây không kèm kênh nào để chuyển yêu cầu.
#[cfg(windows)]
mod channel {
    use super::Request;
    use std::fs::{File, OpenOptions};
    use std::io::{self, Read, Write};
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;
    use windows::Win32::Foundation::{ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAGS_AND_ATTRIBUTES, PIPE_ACCESS_DUPLEX,
        SECURITY_IDENTIFICATION,
    };
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
        PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    use windows::core::HSTRING;

    const TIMEOUT: Duration = Duration::from_secs(2);
    const MAX_BYTES: u32 = 1 << 20;
    const BUFFER: u32 = 4096;

    fn name(data_dir: &Path) -> io::Result<String> {
        let data_dir = data_dir.canonicalize()?;
        let id = blake3::hash(data_dir.as_os_str().as_encoded_bytes()).to_hex();
        Ok(format!(r"\\.\pipe\zbook-{}", &id[..16]))
    }

    /// Một đầu nhận, chờ sẵn một lần nối. `first`: tên này phải chưa có ai dùng, để không nhận nhầm kênh của
    /// chương trình khác.
    fn pipe(name: &str, first: bool) -> io::Result<File> {
        let mut mode = PIPE_ACCESS_DUPLEX;
        if first {
            mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        // SAFETY: tên sống qua lời gọi; handle trả về chưa ai giữ nên `File` là chủ duy nhất.
        unsafe {
            let handle = CreateNamedPipeW(
                &HSTRING::from(name),
                FILE_FLAGS_AND_ATTRIBUTES(mode.0),
                PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                BUFFER,
                BUFFER,
                0,
                None,
            );
            if handle.is_invalid() {
                return Err(io::Error::last_os_error());
            }
            Ok(File::from_raw_handle(handle.0))
        }
    }

    fn connect(pipe: &File) -> io::Result<()> {
        // SAFETY: `pipe` giữ handle sống qua lời gọi.
        match unsafe { ConnectNamedPipe(HANDLE(pipe.as_raw_handle()), None) } {
            Err(e) if e.code() != ERROR_PIPE_CONNECTED.to_hresult() => Err(e.into()),
            _ => Ok(()),
        }
    }

    pub fn listen(
        data_dir: &Path,
        closing: Arc<AtomicBool>,
    ) -> io::Result<flume::Receiver<Request>> {
        let name = name(data_dir)?;
        let mut stream = pipe(&name, true)?;
        let (tx, rx) = flume::unbounded();
        std::thread::Builder::new()
            .name("single".into())
            .spawn(move || {
                loop {
                    let connected = connect(&stream);
                    if closing.load(Ordering::Acquire) {
                        return;
                    }
                    // Đầu nhận mới có trước khi đầu cũ đóng, nên tên không lúc nào trống
                    let Ok(next) = pipe(&name, false) else {
                        return;
                    };
                    let stream = std::mem::replace(&mut stream, next);
                    if connected.is_ok() {
                        let (tx, closing) = (tx.clone(), closing.clone());
                        // Đọc pipe không đặt hạn được: một lần mở bị treo chỉ treo luồng của nó
                        let _ = std::thread::Builder::new()
                            .name("single-request".into())
                            .spawn(move || answer(stream, &tx, &closing));
                    }
                }
            })?;
        Ok(rx)
    }

    fn answer(mut stream: File, tx: &flume::Sender<Request>, closing: &AtomicBool) {
        let Ok(request) = receive(&stream) else {
            return;
        };
        if !closing.load(Ordering::Acquire)
            && tx.send(request).is_ok()
            && stream.write_all(b"+").is_ok()
        {
            // Bên kia đọc xong thì đóng, và lần đọc này hết chờ. Đóng trước thì byte trả lời có thể mất
            let _ = stream.read(&mut [0]);
        }
    }

    /// Đánh thức luồng nhận để nó thấy app đang đóng và trả tên pipe: còn giữ thì bản sau không nhận được yêu cầu.
    pub fn close(data_dir: &Path) {
        let Ok(name) = name(data_dir) else {
            return;
        };
        for _ in 0..20 {
            match open(&name) {
                // Luồng nhận đóng đầu của nó thì lần đọc này hết chờ
                Ok(mut stream) => {
                    // Độ dài sai: lỡ pipe này của ai khác thì họ cũng đóng ngay
                    let _ = stream.write_all(&u32::MAX.to_le_bytes());
                    let _ = stream.read(&mut [0]);
                    return;
                }
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0.cast_signed()) => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => return,
            }
        }
    }

    fn open(name: &str) -> io::Result<File> {
        OpenOptions::new()
            .read(true)
            .write(true)
            // Bên nhận không được mượn quyền của tiến trình này
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .open(name)
    }

    /// Độ dài trong 4 byte rồi tới nội dung: pipe không đóng riêng được chiều gửi.
    fn receive(mut stream: &File) -> io::Result<Request> {
        let mut len = [0; 4];
        stream.read_exact(&mut len)?;
        let len = u32::from_le_bytes(len);
        if len > MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut bytes = vec![0; len as usize];
        stream.read_exact(&mut bytes)?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub fn send(data_dir: &Path, request: &Request) -> io::Result<()> {
        let mut stream = open(&name(data_dir)?)?;
        // Windows chỉ cho app đang ở trước nhường chỗ. Không được thì yêu cầu vẫn tới, chỉ là cửa sổ không tự lên.
        // SAFETY: không có con trỏ nào.
        let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        let bytes = serde_json::to_vec(request)?;
        let len = u32::try_from(bytes.len()).map_err(io::Error::other)?;
        // Đọc ghi pipe không đặt hạn được: bản kia treo thì bỏ luồng này lại rồi thử tiếp hoặc báo lỗi
        let (done, wait) = flume::bounded(1);
        std::thread::spawn(move || {
            let sent = stream
                .write_all(&len.to_le_bytes())
                .and_then(|()| stream.write_all(&bytes))
                .and_then(|()| stream.read_exact(&mut [0]));
            let _ = done.send(sent);
        });
        wait.recv_timeout(TIMEOUT)
            .unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into()))
    }
}

#[cfg(not(any(unix, windows)))]
mod channel {
    use super::Request;
    use std::io;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    pub fn listen(_: &Path, _: Arc<AtomicBool>) -> io::Result<flume::Receiver<Request>> {
        Ok(flume::unbounded().1)
    }

    pub fn send(_: &Path, _: &Request) -> io::Result<()> {
        Ok(())
    }

    pub fn close(_: &Path) {}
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
        let wait = Duration::from_secs(5);
        assert_eq!(first.requests().recv_timeout(wait).unwrap(), want);
        // Đầu nhận phải mở lại sau mỗi lần
        assert!(matches!(claim(dir.path(), &none).unwrap(), Claim::Sent));
        assert_eq!(first.requests().recv_timeout(wait).unwrap(), none);
        drop(first);
        // Bản sau phải nhận được yêu cầu, dù tiến trình cũ còn sống (đang hiện màn hình lỗi)
        let Claim::Owner(second) = claim(dir.path(), &none).unwrap() else {
            panic!("khóa chưa được trả");
        };
        assert!(matches!(claim(dir.path(), &want).unwrap(), Claim::Sent));
        assert_eq!(second.requests().recv_timeout(wait).unwrap(), want);
    }

    /// Mở lại ngay khi bản cũ đang ghi nốt: phải chờ rồi tự chạy, không được im lặng thoát.
    #[test]
    fn launching_while_the_old_one_closes_waits_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let none = Request::default();
        let Claim::Owner(old) = claim(dir.path(), &none).unwrap() else {
            panic!("chưa ai giữ khóa");
        };
        old.stop_listening();
        let closing = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(old);
        });
        assert!(matches!(claim(dir.path(), &none).unwrap(), Claim::Owner(_)));
        closing.join().unwrap();
    }

    #[test]
    fn relative_paths_become_absolute_and_links_stay() {
        let r = Request::from_args(["a.pdf".into(), "zbook://doc/1".into()]);
        assert!(Path::new(&r.open[0]).is_absolute() && r.open[0].ends_with("a.pdf"));
        assert_eq!(r.open[1], "zbook://doc/1");
    }
}
