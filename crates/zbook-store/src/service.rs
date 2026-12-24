//! Lớp luồng mỏng phía trên các hàm SQL (07 mục 4.2). Mỗi luồng giữ kết nối riêng và nhận lệnh qua `flume`.
//!
//! | Luồng | Kết nối | Gọi bằng |
//! |---|---|---|
//! | `db-user` | ghi `zbook.db` | [`Store::user`], [`Store::user_lazy`] |
//! | `db-text` | ghi `text.db` | [`Store::text`] |
//! | `db-read` × 2 | đọc cả hai | [`Store::read`] |
//! | `search` | đọc cả hai, hủy được | [`Store::search`] |
//! | `db-files` | không giữ kết nối | ghi `project.json`, sao lưu hằng ngày |

use crate::error::{Error, Result};
use crate::open::{OpenReport, Paths, mark_closed, open_connections};
use crate::project_file::{self, Change};
use crate::util::{atomic, now_ms};
use crate::{backup, index, schema};
use flume::{Receiver, RecvTimeoutError, Sender, TryRecvError};
use rusqlite::Connection;
use std::future::{Future, IntoFuture};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const USER_BATCH: Batch = Batch {
    max_jobs: 1_000,
    max_time: Duration::from_millis(50),
};
/// Mỗi lệnh ghi một trang.
const TEXT_BATCH: Batch = Batch {
    max_jobs: 32,
    max_time: Duration::from_millis(100),
};
const PROJECT_FILE_DELAY: Duration = Duration::from_secs(1);
const REBUILD_PAGES: usize = 32;
const READERS: usize = 2;
const READ_CACHE_KIB: u32 = 8 * 1024;
const SEARCH_CACHE_KIB: u32 = 32 * 1024;
/// Số lệnh máy ảo SQLite giữa hai lần hỏi "còn cần kết quả này không".
const CANCEL_CHECK_OPS: i32 = 500;
const BACKUP_CHECK_EVERY: Duration = Duration::from_secs(3600);

/// Kết quả sẽ tới của một lệnh. Chờ bằng `recv` trên luồng thường, `recv_async` hoặc `.await` trong task.
///
/// Bỏ `Reply` của lệnh ghi thì lệnh vẫn chạy; bỏ `Reply` của lệnh đọc chưa tới lượt thì lệnh đó bị bỏ qua.
#[must_use = "lệnh ghi vẫn chạy khi bỏ kết quả, nhưng lỗi sẽ không ai thấy"]
pub struct Reply<T>(Receiver<Result<T>>);

impl<T> Reply<T> {
    /// Chặn luồng hiện tại. Không dùng trên luồng UI.
    pub fn recv(self) -> Result<T> {
        self.0.recv().unwrap_or(Err(Error::Closed))
    }

    pub async fn recv_async(self) -> Result<T> {
        self.0.recv_async().await.unwrap_or(Err(Error::Closed))
    }
}

impl<T: Send + 'static> IntoFuture for Reply<T> {
    type Output = Result<T>;
    type IntoFuture = Pin<Box<dyn Future<Output = Result<T>> + Send>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.recv_async())
    }
}

/// Lượt tìm kiếm. Lượt mới làm mọi truy vấn của lượt cũ dừng lại với [`Error::Cancelled`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Generation(u64);

type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// Báo kết quả commit cho nơi gọi, sau khi cả lô đã commit hoặc hỏng.
type Finish = Box<dyn FnOnce(std::result::Result<(), &str>) + Send>;
/// Nhận kết nối đang trong giao dịch, hoặc lý do không mở được giao dịch.
type WriteFn = Box<dyn FnOnce(std::result::Result<&Connection, &str>) -> Finish + Send>;
type ReadFn = Box<dyn FnOnce(&Connection) + Send>;

enum WriteMsg {
    Job { run: WriteFn, lazy: bool },
    Stop,
}

enum ReadMsg {
    Job(ReadFn),
    Stop,
}

enum FileMsg {
    Projects(Vec<Change>),
    Backup(Sender<Result<PathBuf>>),
    Stop,
}

/// Kho đang mở. Nhân bản rẻ; mọi bản cùng dùng một bộ luồng.
#[derive(Clone)]
pub struct Store(Arc<Inner>);

struct Inner {
    user: Sender<WriteMsg>,
    text: Sender<WriteMsg>,
    read: Sender<ReadMsg>,
    search: Sender<ReadMsg>,
    files: Sender<FileMsg>,
    latest: Arc<AtomicU64>,
    running: Arc<AtomicU64>,
    /// Đã ra lệnh dựng lại chỉ mục trong phiên này.
    repairing: Arc<AtomicBool>,
    log: Log,
    /// Theo thứ tự phải dừng.
    threads: Mutex<Vec<JoinHandle<()>>>,
}

impl Store {
    /// Mở kho và chạy các luồng. Chặn cho tới khi nâng cấp và đối chiếu xong, nên gọi ngoài luồng UI.
    ///
    /// `log` nhận các lỗi việc nền (sao lưu, `project.json`, dựng chỉ mục); không bao giờ có nội dung tài liệu.
    pub fn open(
        data_dir: &Path,
        log: impl Fn(&str) + Send + Sync + 'static,
    ) -> Result<(Self, OpenReport)> {
        let log: Log = Arc::new(log);
        let paths = Paths::new(data_dir);
        let (user_conn, text_conn, report) = open_connections(&paths, now_ms())?;
        project_file::track_changes(&user_conn)?;
        let readers = (0..READERS)
            .map(|_| schema::connect_read(&paths.text_db, &paths.user_db, READ_CACHE_KIB))
            .collect::<Result<Vec<_>>>()?;
        let mut search_conn =
            schema::connect_read(&paths.text_db, &paths.user_db, SEARCH_CACHE_KIB)?;
        let latest = Arc::new(AtomicU64::new(0));
        let running = Arc::new(AtomicU64::new(0));
        {
            let (latest, running) = (latest.clone(), running.clone());
            search_conn.progress_handler(
                CANCEL_CHECK_OPS,
                Some(move || latest.load(Ordering::Relaxed) != running.load(Ordering::Relaxed)),
            )?;
        }

        let (user, user_rx) = flume::unbounded();
        let (text, text_rx) = flume::unbounded();
        let (read, read_rx) = flume::unbounded();
        let (search, search_rx) = flume::unbounded();
        let (files, files_rx) = flume::unbounded();

        // Luồng đọc dừng trước để luồng ghi là kết nối cuối, dọn được file WAL; `db-files` dừng sau cùng vì
        // `db-user` còn gửi `project.json` lần chót.
        let mut threads = vec![spawn("search", move || {
            read_loop(&search_conn, &search_rx)
        })?];
        for conn in readers {
            let rx = read_rx.clone();
            threads.push(spawn("db-read", move || read_loop(&conn, &rx))?);
        }
        let chores = ProjectFiles {
            out: files.clone(),
            due: None,
            log: log.clone(),
        };
        threads.push(spawn("db-user", move || {
            write_loop(&user_conn, &user_rx, USER_BATCH, chores);
        })?);
        let repairing = Arc::new(AtomicBool::new(false));
        let chores = IndexRebuild::new(&text_conn, repairing.clone(), log.clone());
        threads.push(spawn("db-text", move || {
            write_loop(&text_conn, &text_rx, TEXT_BATCH, chores);
        })?);
        let file_log = log.clone();
        threads.push(spawn("db-files", move || {
            file_loop(&files_rx, &paths, &file_log)
        })?);

        let store = Self(Arc::new(Inner {
            user,
            text,
            read,
            search,
            files,
            latest,
            running,
            repairing,
            log,
            threads: Mutex::new(threads),
        }));
        Ok((store, report))
    }

    /// Ghi `zbook.db`. Kết quả về **sau khi đã commit**; các lệnh đang chờ được gộp vào một giao dịch, lệnh lỗi
    /// chỉ hoàn lại phần của nó.
    pub fn user<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T> + Send + 'static,
    ) -> Reply<T> {
        write(&self.0.user, false, f)
    }

    /// Như [`user`](Self::user) nhưng chịu chờ tối đa 50 ms để gộp thêm. Cho việc ghi dày và không gấp: thời
    /// gian xem trang, vị trí cuộn, bố cục.
    pub fn user_lazy<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T> + Send + 'static,
    ) -> Reply<T> {
        write(&self.0.user, true, f)
    }

    /// Ghi `text.db`. Mỗi lệnh nên chỉ ghi một trang, để giao dịch gộp không quá dài.
    pub fn text<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T> + Send + 'static,
    ) -> Reply<T> {
        write(&self.0.text, false, f)
    }

    /// Đọc. Cả lệnh thấy một bản chụp nhất quán của mỗi DB.
    pub fn read<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T> + Send + 'static,
    ) -> Reply<T> {
        let (tx, rx) = flume::bounded(1);
        let run: ReadFn = Box::new(move |conn| {
            if !tx.is_disconnected() {
                let _ = tx.send(guarded(|| snapshot(conn, f)));
            }
        });
        let _ = self.0.read.send(ReadMsg::Job(run));
        Reply(rx)
    }

    /// Bắt đầu lượt tìm mới, hủy mọi truy vấn của lượt trước. Gọi ở mỗi phím gõ, và khi đóng ô tìm.
    pub fn new_search(&self) -> Generation {
        Generation(self.0.latest.fetch_add(1, Ordering::Relaxed) + 1)
    }

    /// Chạy một truy vấn của lượt `generation` trên luồng `search`. Lượt đã cũ thì trả [`Error::Cancelled`],
    /// kể cả khi truy vấn đang chạy dở.
    pub fn search<T: Send + 'static>(
        &self,
        generation: Generation,
        f: impl FnOnce(&Connection) -> Result<T> + Send + 'static,
    ) -> Reply<T> {
        let (tx, rx) = flume::bounded(1);
        let (latest, running) = (self.0.latest.clone(), self.0.running.clone());
        let (text, repairing, log) = (
            self.0.text.clone(),
            self.0.repairing.clone(),
            self.0.log.clone(),
        );
        let run: ReadFn = Box::new(move |conn| {
            let stale = || latest.load(Ordering::Relaxed) != generation.0;
            if stale() || tx.is_disconnected() {
                let _ = tx.send(Err(Error::Cancelled));
                return;
            }
            running.store(generation.0, Ordering::Relaxed);
            let out = guarded(|| snapshot(conn, f));
            if let Err(Error::Corrupt(e)) = &out {
                log(&format!("tìm kiếm gặp dữ liệu hỏng: {e}"));
                start_repair(&text, &repairing);
            }
            let _ = tx.send(if stale() { Err(Error::Cancelled) } else { out });
        });
        let _ = self.0.search.send(ReadMsg::Job(run));
        Reply(rx)
    }

    /// Dựng lại chỉ mục tìm kiếm ở nền, từ chữ đã trích. Mỗi phiên chỉ chạy một lần.
    pub fn repair_index(&self) {
        start_repair(&self.0.text, &self.0.repairing);
    }

    /// Sao lưu `zbook.db` ngay, ngoài lịch hằng ngày.
    pub fn backup_now(&self) -> Reply<PathBuf> {
        let (tx, rx) = flume::bounded(1);
        let _ = self.0.files.send(FileMsg::Backup(tx));
        Reply(rx)
    }

    /// Làm nốt mọi lệnh đã gửi, ghi `project.json` lần chót, đóng DB. Lệnh gửi sau đó nhận [`Error::Closed`].
    pub fn close(&self) {
        self.0.close();
    }
}

impl Inner {
    fn close(&self) {
        let mut threads = self.threads.lock().unwrap_or_else(PoisonError::into_inner);
        if threads.is_empty() {
            return;
        }
        let me = thread::current().id();
        let mut threads = std::mem::take(&mut *threads).into_iter();
        let mut join = |n: usize| {
            for t in threads.by_ref().take(n) {
                if t.thread().id() != me {
                    let _ = t.join();
                }
            }
        };
        let _ = self.search.send(ReadMsg::Stop);
        for _ in 0..READERS {
            let _ = self.read.send(ReadMsg::Stop);
        }
        join(1 + READERS);
        let _ = self.user.send(WriteMsg::Stop);
        let _ = self.text.send(WriteMsg::Stop);
        join(2);
        let _ = self.files.send(FileMsg::Stop);
        join(1);
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.close();
    }
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) -> Result<JoinHandle<()>> {
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(f)
        .map_err(Error::io(name))
}

/// Panic trong một lệnh thành lỗi của riêng lệnh đó.
fn guarded<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|p| {
        let msg = p
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| p.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        Err(Error::Panicked(msg))
    })
}

fn snapshot<T>(conn: &Connection, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
    // Tự hoàn lại khi ra khỏi hàm, kể cả khi panic.
    let _tx = conn.unchecked_transaction()?;
    f(conn)
}

fn read_loop(conn: &Connection, rx: &Receiver<ReadMsg>) {
    while let Ok(ReadMsg::Job(run)) = rx.recv() {
        run(conn);
    }
}

fn start_repair(text: &Sender<WriteMsg>, repairing: &AtomicBool) {
    if !repairing.swap(true, Ordering::Relaxed) {
        let _ = write(text, false, index::start_rebuild);
    }
}

// --- Luồng ghi ---

#[derive(Clone, Copy)]
struct Batch {
    max_jobs: usize,
    max_time: Duration,
}

/// Việc nền xen giữa các lô ghi.
trait Chores {
    fn after_batch(&mut self, conn: &Connection);
    /// Lúc cần chạy; `None` khi không có việc.
    fn due(&self) -> Option<Instant>;
    fn run(&mut self, conn: &Connection);
    /// Trước khi luồng dừng.
    fn finish(&mut self, conn: &Connection);
}

fn write<T: Send + 'static>(
    to: &Sender<WriteMsg>,
    lazy: bool,
    f: impl FnOnce(&Connection) -> Result<T> + Send + 'static,
) -> Reply<T> {
    let (tx, rx) = flume::bounded(1);
    let run: WriteFn = Box::new(move |conn| {
        let out = match conn {
            Ok(conn) => guarded(|| atomic(conn, || f(conn))),
            Err(why) => Err(Error::CommitFailed(why.to_owned())),
        };
        Box::new(move |commit| {
            let _ = tx.send(match commit {
                Ok(()) => out,
                Err(why) => out.and(Err(Error::CommitFailed(why.to_owned()))),
            });
        })
    });
    let _ = to.send(WriteMsg::Job { run, lazy });
    Reply(rx)
}

fn write_loop(conn: &Connection, rx: &Receiver<WriteMsg>, limits: Batch, mut chores: impl Chores) {
    loop {
        let msg = match chores.due() {
            Some(t) if t <= Instant::now() => {
                chores.run(conn);
                match rx.try_recv() {
                    Ok(m) => m,
                    Err(TryRecvError::Empty) => continue,
                    Err(TryRecvError::Disconnected) => break,
                }
            }
            Some(t) => match rx.recv_deadline(t) {
                Ok(m) => m,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match rx.recv() {
                Ok(m) => m,
                Err(_) => break,
            },
        };
        let WriteMsg::Job { run, lazy } = msg else {
            break;
        };
        let stop = run_batch(conn, rx, limits, run, lazy);
        chores.after_batch(conn);
        if stop {
            break;
        }
    }
    chores.finish(conn);
}

/// Chạy một lô trong một giao dịch, rồi báo kết quả cho từng lệnh. `true` khi gặp lệnh dừng.
fn run_batch(
    conn: &Connection,
    rx: &Receiver<WriteMsg>,
    limits: Batch,
    first: WriteFn,
    lazy: bool,
) -> bool {
    if let Err(e) = conn.execute_batch("BEGIN IMMEDIATE") {
        let why = e.to_string();
        first(Err(&why))(Err(&why));
        return false;
    }
    let deadline = Instant::now() + limits.max_time;
    let mut finish = vec![first(Ok(conn))];
    let mut wait = lazy;
    let mut stop = false;
    // Hết đĩa hay lỗi ổ có thể làm SQLite tự hoàn lại cả giao dịch; khi đó không nhận thêm lệnh vào lô này.
    while finish.len() < limits.max_jobs && !conn.is_autocommit() {
        let msg = if Instant::now() >= deadline {
            break;
        } else if wait {
            rx.recv_deadline(deadline).ok()
        } else {
            rx.try_recv().ok()
        };
        match msg {
            Some(WriteMsg::Job { run, lazy }) => {
                wait &= lazy;
                finish.push(run(Ok(conn)));
            }
            Some(WriteMsg::Stop) => {
                stop = true;
                break;
            }
            None => break,
        }
    }
    let failed = if conn.is_autocommit() {
        Some("SQLite đã hoàn lại cả giao dịch".to_owned())
    } else {
        conn.execute_batch("COMMIT").err().map(|e| {
            let _ = conn.execute_batch("ROLLBACK");
            e.to_string()
        })
    };
    for f in finish {
        f(failed.as_deref().map_or(Ok(()), Err));
    }
    stop
}

/// `db-user`: gửi `project.json` mới cho `db-files`, gộp 1 giây kể từ thay đổi đầu.
struct ProjectFiles {
    out: Sender<FileMsg>,
    due: Option<Instant>,
    log: Log,
}

impl Chores for ProjectFiles {
    fn after_batch(&mut self, conn: &Connection) {
        if self.due.is_none() && project_file::has_changes(conn).unwrap_or(false) {
            self.due = Some(Instant::now() + PROJECT_FILE_DELAY);
        }
    }

    fn due(&self) -> Option<Instant> {
        self.due
    }

    fn run(&mut self, conn: &Connection) {
        self.due = None;
        match project_file::take_changes(conn) {
            Ok(files) if files.is_empty() => {}
            Ok(files) => {
                let _ = self.out.send(FileMsg::Projects(files));
            }
            Err(e) => (self.log)(&format!("không dựng được project.json: {e}")),
        }
    }

    fn finish(&mut self, conn: &Connection) {
        self.run(conn);
    }
}

/// `db-text`: dựng lại chỉ mục từng ít một khi rảnh.
struct IndexRebuild {
    due: Option<Instant>,
    repairing: Arc<AtomicBool>,
    log: Log,
}

impl IndexRebuild {
    fn new(conn: &Connection, repairing: Arc<AtomicBool>, log: Log) -> Self {
        let mut me = Self {
            due: None,
            repairing,
            log,
        };
        me.after_batch(conn);
        me
    }
}

impl Chores for IndexRebuild {
    fn after_batch(&mut self, conn: &Connection) {
        if self.due.is_none() && index::rebuild_pending(conn).unwrap_or(false) {
            self.due = Some(Instant::now());
        }
    }

    fn due(&self) -> Option<Instant> {
        self.due
    }

    fn run(&mut self, conn: &Connection) {
        match index::rebuild_step(conn, REBUILD_PAGES) {
            Ok(true) => {}
            Ok(false) => self.due = None,
            Err(e) => {
                (self.log)(&format!("dừng dựng lại chỉ mục: {e}"));
                // Thử lại sau, đừng quay vòng liên tục trên ổ đang lỗi.
                self.due = Some(Instant::now() + Duration::from_secs(60));
            }
        }
    }

    fn finish(&mut self, conn: &Connection) {
        // Phiên này từng gặp dữ liệu hỏng thì để lần mở sau kiểm cả file.
        if !self.repairing.load(Ordering::Relaxed)
            && let Err(e) = mark_closed(conn)
        {
            (self.log)(&format!("không ghi được dấu đóng êm: {e}"));
        }
    }
}

// --- Luồng file ---

fn file_loop(rx: &Receiver<FileMsg>, paths: &Paths, log: &Log) {
    let daily = || {
        if let Err(e) = guarded(|| backup::run_daily(&paths.user_db, &paths.backups)) {
            log(&format!("sao lưu hằng ngày: {e}"));
        }
    };
    daily();
    loop {
        match rx.recv_timeout(BACKUP_CHECK_EVERY) {
            Ok(FileMsg::Projects(files)) => {
                for c in files {
                    if c.has_notes && project_file::looks_unmounted(&c.folder) {
                        continue;
                    }
                    let write = || project_file::write(&c.folder, &c.file, &c.removed);
                    if let Err(e) = guarded(write) {
                        log(&format!("không ghi được project.json: {e}"));
                    }
                }
            }
            Ok(FileMsg::Backup(tx)) => {
                let _ = tx.send(guarded(|| {
                    let conn = backup::open_source(&paths.user_db)?;
                    backup::create(&conn, &paths.backups, backup::BackupKind::Daily, now_ms())
                }));
            }
            Ok(FileMsg::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => daily(),
        }
    }
}
