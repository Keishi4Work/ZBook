//! Hệ file thật, cộng lỗi, độ trễ, ghi xen và "sập" do test chọn.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use super::fs::{FileId, NoteFs};
use super::real_fs::RealFs;

type Hook = Box<dyn FnOnce() + Send>;
type Rule = Box<dyn Fn(&str, &Path) -> Option<io::Error> + Send>;

/// Mỗi lời gọi là một "bước". Test chọn được chuyện gì xảy ra ngay trước bước thứ n.
#[derive(Default)]
pub struct TestFs {
    pub steps: AtomicU64,
    /// Từ bước này trở đi tiến trình coi như đã chết: không gì chạm đĩa nữa.
    pub die_at: AtomicU64,
    pub dead: AtomicBool,
    /// Ép đi đường không có `exchange`, như Windows hoặc ổ mạng.
    pub no_exchange: AtomicBool,
    pub hooks: Mutex<Vec<(u64, Hook)>>,
    /// Trả lỗi cho phép ghi nào khớp.
    pub rule: Mutex<Option<Rule>>,
    /// Đường dẫn có chữ này thì mỗi lần ghi chậm chừng này.
    pub slow: Mutex<Option<(String, Duration)>>,
}

impl TestFs {
    pub fn new() -> Self {
        let s = Self::default();
        s.die_at.store(u64::MAX, Ordering::SeqCst);
        s
    }

    pub fn fail_when(&self, f: impl Fn(&str, &Path) -> Option<io::Error> + Send + 'static) {
        *self.rule.lock().unwrap() = Some(Box::new(f));
    }

    pub fn heal(&self) {
        *self.rule.lock().unwrap() = None;
    }

    pub fn before_step(&self, n: u64, f: impl FnOnce() + Send + 'static) {
        self.hooks.lock().unwrap().push((n, Box::new(f)));
    }

    /// `Ok(true)`: chết đúng ở bước này, phép ghi có thể dở dang.
    fn step(&self, op: &str, path: &Path) -> io::Result<bool> {
        if self.dead.load(Ordering::SeqCst) {
            return Err(io::Error::other("đã chết"));
        }
        let n = self.steps.fetch_add(1, Ordering::SeqCst);
        let ready: Vec<Hook> = {
            let mut h = self.hooks.lock().unwrap();
            let (now, later) = h.drain(..).partition(|(at, _)| *at <= n);
            *h = later;
            now.into_iter().map(|x: (u64, Hook)| x.1).collect()
        };
        for f in ready {
            f();
        }
        let slow = self.slow.lock().unwrap().clone();
        if let Some((part, d)) = slow
            && op != "read"
            && path.to_string_lossy().contains(&part)
        {
            std::thread::sleep(d);
        }
        if let Some(f) = &*self.rule.lock().unwrap()
            && let Some(e) = f(op, path)
        {
            return Err(e);
        }
        if n >= self.die_at.load(Ordering::SeqCst) {
            self.dead.store(true, Ordering::SeqCst);
            return Ok(true);
        }
        Ok(false)
    }

    fn whole(&self, op: &str, path: &Path) -> io::Result<()> {
        match self.step(op, path)? {
            true => Err(io::Error::other("đã chết")),
            false => Ok(()),
        }
    }
}

impl NoteFs for TestFs {
    fn read(&self, p: &Path) -> io::Result<Vec<u8>> {
        self.whole("read", p)?;
        RealFs.read(p)
    }
    fn write_new(&self, p: &Path, b: &[u8]) -> io::Result<()> {
        if self.step("write", p)? {
            let _ = std::fs::write(p, &b[..b.len() / 2]);
            return Err(io::Error::other("đã chết"));
        }
        use std::io::Write;
        // Không `fsync` trong test: ở đây chỉ xét tiến trình chết, không xét mất điện.
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(p)?
            .write_all(b)
    }
    fn exchange(&self, a: &Path, b: &Path) -> io::Result<()> {
        if self.no_exchange.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        self.whole("rename", b)?;
        RealFs.exchange(a, b)
    }
    fn replace_with_backup(&self, t: &Path, target: &Path, b: &Path) -> io::Result<()> {
        if self.no_exchange.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        self.whole("rename", target)?;
        RealFs.replace_with_backup(t, target, b)
    }
    fn rename_noreplace(&self, a: &Path, b: &Path) -> io::Result<()> {
        self.whole("rename", b)?;
        RealFs.rename_noreplace(a, b)
    }
    fn rename_replace(&self, a: &Path, b: &Path) -> io::Result<()> {
        self.whole("rename", b)?;
        RealFs.rename_replace(a, b)
    }
    fn remove(&self, p: &Path) -> io::Result<()> {
        self.whole("remove", p)?;
        RealFs.remove(p)
    }
    fn sync_dir(&self, d: &Path) -> io::Result<()> {
        self.whole("sync", d)
    }
    fn list(&self, d: &Path) -> io::Result<Vec<(PathBuf, bool)>> {
        self.whole("read", d)?;
        RealFs.list(d)
    }
    fn file_id(&self, p: &Path) -> io::Result<FileId> {
        self.whole("read", p)?;
        RealFs.file_id(p)
    }
    fn resolve(&self, p: &Path) -> io::Result<PathBuf> {
        self.whole("read", p)?;
        RealFs.resolve(p)
    }
    fn link_target(&self, p: &Path) -> Option<PathBuf> {
        RealFs.link_target(p)
    }
    fn is_readonly(&self, p: &Path) -> io::Result<bool> {
        RealFs.is_readonly(p)
    }
    fn copy_permissions(&self, a: &Path, b: &Path) -> io::Result<()> {
        RealFs.copy_permissions(a, b)
    }
}
