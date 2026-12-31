//! Tải file model (07 mục 9, `ui/system.md` mục Model). Đây là chỗ duy nhất trong app nối ra ngoài máy, và chỉ
//! khi người dùng bấm "Tải".
//!
//! Đang tải thì chữ nằm ở `<file>.part`. Dừng, mất mạng hay tắt app thì lần sau nối tiếp từ đó. Tải đủ và đúng
//! SHA-256 rồi mới đổi thành tên thật.

use crate::model::{ModelProfile, sha256_hex};
use reqwest::header::{CONTENT_RANGE, RANGE};
use reqwest::{Client, Response, StatusCode};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::oneshot::{Receiver, error::TryRecvError};
use tokio::time::MissedTickBehavior;

/// Một file tải được: nằm ở đâu trên mạng và phải khớp với gì.
pub trait Remote: Sync {
    /// Tên file khi đã tải xong.
    fn file(&self) -> &str;
    fn url(&self) -> &str;
    fn size(&self) -> u64;
    /// Chữ thường, dạng hex.
    fn sha256(&self) -> &str;
}

impl Remote for ModelProfile {
    fn file(&self) -> &str {
        &self.file
    }
    fn url(&self) -> &str {
        &self.url
    }
    fn size(&self) -> u64 {
        self.size
    }
    fn sha256(&self) -> &str {
        &self.sha256
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Loading,
    /// Đang chờ để tự thử lại, kèm lý do để ghi nhật ký.
    Offline(String),
    /// Đã tải đủ, đang so SHA-256.
    Checking,
}

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("đã dừng")]
    Stopped,
    /// Tính bằng byte, gồm cả phần chừa lại cho ghi chú và dữ liệu.
    #[error("cần {need} byte, ổ đĩa còn {free}")]
    NoSpace { need: u64, free: u64 },
    /// File đã tải đã bị xóa.
    #[error("file tải về không khớp bản gốc")]
    Damaged,
    #[error("trang tải trả lời {0}")]
    Refused(StatusCode),
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Clone, Debug)]
pub struct Limits {
    /// Chờ trước lần thử lại đầu tiên; mỗi lần hỏng liền nhau thì chờ gấp đôi, tới `retry_most`.
    pub retry_first: Duration,
    pub retry_most: Duration,
    /// Khoảng cách giữa hai lần báo tiến độ và xem lại chỗ trống.
    pub tick: Duration,
    /// Chỗ luôn chừa lại trên đĩa: ghi chú phải lưu được dù model tải dở.
    pub spare: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            retry_first: Duration::from_secs(2),
            retry_most: Duration::from_secs(30),
            tick: Duration::from_millis(500),
            spare: 1_000_000_000,
        }
    }
}

/// Chỉ nhận HTTPS, kể cả sau khi được chuyển hướng.
#[expect(
    deprecated,
    reason = "`ring` không có khóa hậu lượng tử; file công khai và đã khóa mã băm nên không cần giấu"
)]
pub fn client() -> reqwest::Result<Client> {
    // Đã có nơi khác đặt rồi thì dùng của nơi đó
    let _ = rustls::crypto::ring::default_provider().install_default();
    Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .build()
}

pub fn part_path(dir: &Path, model: &dyn Remote) -> PathBuf {
    dir.join(format!("{}.part", model.file()))
}

/// Phần đã tải, tính bằng byte.
pub fn done(dir: &Path, model: &dyn Remote) -> u64 {
    fs::metadata(part_path(dir, model)).map_or(0, |m| m.len())
}

/// Vì sao một lần nối không đi tới cuối file.
enum Cut {
    /// Có thể tự hết: thử lại từ chỗ đang dở.
    Lost(String),
    For(DownloadError),
}

impl<E: Into<DownloadError>> From<E> for Cut {
    fn from(error: E) -> Self {
        Self::For(error.into())
    }
}

/// Tải `model` vào `dir`, trả về đường dẫn file đã kiểm. Mất mạng thì tự thử lại mãi, tới khi `stop` có tin hoặc bị bỏ.
///
/// Ghi và đọc đĩa ngay trên luồng gọi, nên phải chạy ở luồng riêng.
pub async fn download(
    client: &Client,
    model: &dyn Remote,
    dir: &Path,
    limits: &Limits,
    mut stop: Receiver<()>,
    mut tell: impl FnMut(Phase, u64),
) -> Result<PathBuf, DownloadError> {
    fs::create_dir_all(dir)?;
    let part = part_path(dir, model);
    // Đã có sẵn file đúng, như ổ ngoài vừa cắm lại, thì khỏi tải
    let here = dir.join(model.file());
    if fs::metadata(&here).is_ok_and(|m| m.is_file() && m.len() == model.size()) {
        tell(Phase::Checking, model.size());
        if matches(&here, model, &mut stop)? {
            return Ok(here);
        }
    }
    if done(dir, model) > model.size() {
        fs::remove_file(&part)?;
    }
    let mut wait = limits.retry_first;
    tell(Phase::Loading, done(dir, model));
    loop {
        let from = done(dir, model);
        if from == model.size() {
            break;
        }
        room(dir, model.size().saturating_sub(from), limits.spare)?;
        let mut pull = Pull {
            client,
            model,
            dir,
            limits,
            stop: &mut stop,
            tell: &mut tell,
        };
        match pull.run(&part, from).await {
            Ok(()) => break,
            Err(Cut::For(error)) => return Err(error),
            Err(Cut::Lost(why)) => {
                let now = done(dir, model);
                if now > from {
                    wait = limits.retry_first;
                }
                tell(Phase::Offline(why), now);
                tokio::select! {
                    _ = &mut stop => return Err(DownloadError::Stopped),
                    () = tokio::time::sleep(wait) => {}
                }
                wait = (wait * 2).min(limits.retry_most);
            }
        }
    }
    tell(Phase::Checking, model.size());
    if !matches(&part, model, &mut stop)? {
        fs::remove_file(&part)?;
        return Err(DownloadError::Damaged);
    }
    let file = free_name(here);
    fs::rename(&part, &file)?;
    Ok(file)
}

/// File có đúng SHA-256 của `model` không. Đọc vài GB mất vài chục giây nên `stop` có tin thì thôi.
fn matches(
    path: &Path,
    model: &dyn Remote,
    stop: &mut Receiver<()>,
) -> Result<bool, DownloadError> {
    let mut stopped = false;
    let file = Watched {
        file: File::open(path)?,
        stop,
        stopped: &mut stopped,
    };
    let sum = sha256_hex(file);
    if stopped {
        return Err(DownloadError::Stopped);
    }
    Ok(sum? == model.sha256())
}

/// `model.gguf`, hoặc `model (2).gguf` khi tên đó đang là một file khác: có thể là file của người dùng.
fn free_name(wanted: PathBuf) -> PathBuf {
    let stem = wanted.file_stem().unwrap_or_default().to_string_lossy();
    let ext = wanted.extension().unwrap_or_default().to_string_lossy();
    let others = (2..).map(|n| wanted.with_file_name(format!("{stem} ({n}).{ext}")));
    std::iter::once(wanted.clone())
        .chain(others)
        .find(|path| fs::symlink_metadata(path).is_err())
        .unwrap_or(wanted)
}

fn room(dir: &Path, left: u64, spare: u64) -> Result<(), DownloadError> {
    // Không hỏi được thì cứ tải: đầy đĩa vẫn có lỗi ghi báo lại
    let Ok(free) = zbook_platform::disk::free(dir) else {
        return Ok(());
    };
    let need = left + spare;
    if free < need {
        return Err(DownloadError::NoSpace { need, free });
    }
    Ok(())
}

/// Một lần nối tới trang tải.
struct Pull<'a, T> {
    client: &'a Client,
    model: &'a dyn Remote,
    dir: &'a Path,
    limits: &'a Limits,
    stop: &'a mut Receiver<()>,
    tell: &'a mut T,
}

impl<T: FnMut(Phase, u64)> Pull<'_, T> {
    async fn run(&mut self, part: &Path, from: u64) -> Result<(), Cut> {
        let mut request = self.client.get(self.model.url());
        if from > 0 {
            request = request.header(RANGE, format!("bytes={from}-"));
        }
        let reply = tokio::select! {
            _ = &mut *self.stop => return Err(DownloadError::Stopped.into()),
            reply = request.send() => reply,
        };
        let mut reply = reply.map_err(|e| Cut::Lost(chain(&e)))?;
        // Không dùng `append`: Windows khi đó không cho `set_len`
        let mut file = (OpenOptions::new().create(true).truncate(false).write(true)).open(part)?;
        file.seek(SeekFrom::End(0))?;
        let mut got = match reply.status() {
            StatusCode::PARTIAL_CONTENT if starts_at(&reply) == Some(from) => from,
            // Không phải file này: đừng nhận, và đừng xóa phần đang có
            StatusCode::OK if (reply.content_length()).is_some_and(|n| n != self.model.size()) => {
                return Err(match from {
                    0 => DownloadError::Damaged.into(),
                    _ => Cut::Lost("trang tải gửi thứ khác".into()),
                });
            }
            // Máy chủ gửi lại từ đầu
            StatusCode::OK => {
                file.set_len(0)?;
                file.rewind()?;
                0
            }
            // Phần đang có không nối được với file ở đó
            code @ (StatusCode::PARTIAL_CONTENT | StatusCode::RANGE_NOT_SATISFIABLE) => {
                file.set_len(0)?;
                return Err(Cut::Lost(format!("{code} cho phần sau byte {from}")));
            }
            code if may_pass(code) => return Err(Cut::Lost(code.to_string())),
            code => return Err(DownloadError::Refused(code).into()),
        };
        // Nối được rồi mới thôi báo mất mạng
        (self.tell)(Phase::Loading, got);
        let mut tick = tokio::time::interval(self.limits.tick);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        tick.reset();
        while got < self.model.size() {
            let left = self.model.size() - got;
            let chunk = tokio::select! {
                _ = &mut *self.stop => return Err(DownloadError::Stopped.into()),
                // Cả khi không có gì tới, để tốc độ đang hiện không đứng ở số cũ
                _ = tick.tick() => {
                    (self.tell)(Phase::Loading, got);
                    room(self.dir, left, self.limits.spare)?;
                    continue;
                }
                chunk = reply.chunk() => chunk,
            };
            let Some(chunk) = chunk.map_err(|e| Cut::Lost(chain(&e)))? else {
                return Err(Cut::Lost(format!("đứt ở byte {got}")));
            };
            got += chunk.len() as u64;
            (file.write_all(&chunk)).map_err(|e| match e.kind() {
                ErrorKind::StorageFull | ErrorKind::QuotaExceeded => DownloadError::NoSpace {
                    need: left + self.limits.spare,
                    free: 0,
                },
                _ => e.into(),
            })?;
        }
        file.sync_all()?;
        if got > self.model.size() {
            drop(file);
            fs::remove_file(part)?;
            return Err(DownloadError::Damaged.into());
        }
        Ok(())
    }
}

/// Byte đầu tiên trong `Content-Range: bytes 100-199/200`.
fn starts_at(reply: &Response) -> Option<u64> {
    let range = reply.headers().get(CONTENT_RANGE)?.to_str().ok()?;
    let (start, _) = range.strip_prefix("bytes ")?.split_once('-')?;
    start.parse().ok()
}

fn may_pass(code: StatusCode) -> bool {
    code.is_server_error()
        || matches!(
            code,
            StatusCode::REQUEST_TIMEOUT | StatusCode::TOO_MANY_REQUESTS
        )
}

/// `reqwest` giấu lý do thật ở lỗi bên trong.
fn chain(error: &reqwest::Error) -> String {
    let mut out = error.to_string();
    let mut inner = std::error::Error::source(error);
    while let Some(error) = inner {
        out = format!("{out}: {error}");
        inner = error.source();
    }
    out
}

struct Watched<'a> {
    file: File,
    stop: &'a mut Receiver<()>,
    stopped: &'a mut bool,
}

impl Read for Watched<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.stop.try_recv() != Err(TryRecvError::Empty) {
            *self.stopped = true;
            return Err(io::Error::other("đã dừng"));
        }
        self.file.read(buf)
    }
}
