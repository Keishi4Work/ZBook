//! Trạng thái một note mà giao diện, `io-notes`, `io-drafts` và panic hook cùng nhìn thấy.
//!
//! Giao diện chỉ thay con trỏ (`ArcSwap`), không chờ khóa.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, TryLockError};
use std::time::{Duration, Instant};

use arc_swap::{ArcSwap, ArcSwapOption};
use uuid::Uuid;

use super::fs::NoteFs;
use super::text::{Format, Hash};
use super::{drafts, engine::NoteRef};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NoteId(pub i64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteState {
    /// Đang khớp file, hoặc đang chờ tới nhịp lưu.
    Ok,
    /// Hai bên cùng sửa. Không ghi file cho tới khi người dùng chọn.
    Conflict,
    /// File đã bị dời hoặc xóa. Không tự tạo lại.
    Missing,
    /// Không ghi được; tự thử lại.
    Blocked,
    /// Người dùng đã xóa note. Chữ gõ sau đó chỉ còn vào nháp.
    Deleted,
}

/// Bản trên đĩa mà editor đang dựa vào. Chỉ đổi khi editor nhận một bản nạp lại.
#[derive(Debug)]
pub struct Base {
    /// Tăng mỗi lần editor nhận bản nạp lại.
    pub generation: u64,
    /// `None`: note mới, chưa có file.
    pub hash: Option<Hash>,
    pub format: Format,
    pub text: Arc<str>,
    /// `rev` mà ở đó chữ trong editor đúng bằng bản này.
    pub clean_rev: u64,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub rev: u64,
    pub text: Arc<str>,
    pub base: Arc<Base>,
}

/// Phần `io-notes` biết chắc. Được công bố sau mỗi bước, trước khi đụng file, để luồng khởi động
/// lại sau khi sập dựng lại đúng chỗ.
#[derive(Clone, Debug)]
pub struct Persist {
    pub note: NoteRef,
    pub generation: u64,
    /// Hash file mà chuỗi lưu hiện tại dựa vào.
    pub base: Option<Hash>,
    /// Hash sắp ghi. File mang hash này là do chính app ghi, dù chưa kịp ghi nhận.
    pub attempted: Option<Hash>,
    pub saved_rev: u64,
    pub format: Format,
    /// Chữ mà `format` đang ứng với.
    pub format_text: Arc<str>,
    pub state: NoteState,
    /// Bản của app khác đang nằm ở file phụ `.~zbook-*`, chờ người dùng chọn.
    pub others: Vec<PathBuf>,
}

#[derive(Debug)]
pub struct Shared {
    pub uuid: Uuid,
    pub latest: ArcSwap<Snapshot>,
    pub persist: ArcSwap<Persist>,
    /// `rev` cao nhất đã nằm trong nháp thường, và trong nháp do panic hook ghi.
    pub draft_rev: AtomicU64,
    pub panic_rev: AtomicU64,
    /// `rev` cao nhất đã "Lưu nơi khác" hoặc người dùng tự chọn bỏ.
    pub elsewhere_rev: AtomicU64,
    /// Số hiệu của editor đang giữ note này, kể cả ở tab khuất; 0 là không có. Có số hiệu để một
    /// editor đã đóng không nhả nhầm editor mở sau nó.
    pub editor: AtomicU64,
    /// `io-notes` đã bỏ buffer; chỉ còn chờ `io-drafts` dọn.
    pub closed: AtomicBool,
    /// Giữ trong lúc ghi hoặc xóa nháp thường, kể từ trước khi đọc `latest`: nếu không, `io-drafts`
    /// có thể đè hoặc xóa bản nháp cuối mà `io-notes` vừa ghi lúc đóng. Panic hook không chờ khóa này.
    pub draft_io: Mutex<()>,
    /// `io-notes` đã ghi nháp cuối; `io-drafts` không được đụng vào nữa.
    pub handed_over: AtomicBool,
    /// Vì sao nháp không ghi được. `None`: không có lỗi.
    pub draft_error: ArcSwapOption<String>,
}

impl Shared {
    pub fn new(persist: Persist, snapshot: Snapshot) -> Self {
        Self {
            uuid: Uuid::new_v4(),
            latest: ArcSwap::from_pointee(snapshot),
            persist: ArcSwap::from_pointee(persist),
            draft_rev: AtomicU64::new(0),
            panic_rev: AtomicU64::new(0),
            elsewhere_rev: AtomicU64::new(0),
            editor: AtomicU64::new(0),
            closed: AtomicBool::new(false),
            draft_io: Mutex::new(()),
            handed_over: AtomicBool::new(false),
            draft_error: ArcSwapOption::empty(),
        }
    }

    /// Editor số `token` không còn. Gọi được từ mọi luồng.
    pub fn release_editor(&self, token: u64) {
        let _ = self
            .editor
            .compare_exchange(token, 0, Ordering::AcqRel, Ordering::Acquire);
    }

    /// `rev` cao nhất đã chắc chắn nằm trong file (hoặc Thùng rác, sau khi người dùng chọn).
    pub fn saved_rev(&self) -> u64 {
        let snap = self.latest.load();
        let p = self.persist.load();
        if snap.base.generation > p.generation {
            p.saved_rev.max(snap.base.clean_rev)
        } else {
            p.saved_rev
        }
    }

    pub fn in_file(&self) -> bool {
        let rev = self.latest.load().rev;
        self.saved_rev() >= rev && self.persist.load().state != NoteState::Conflict
    }

    pub fn in_draft(&self) -> bool {
        let rev = self.latest.load().rev;
        self.draft_rev
            .load(Ordering::Acquire)
            .max(self.panic_rev.load(Ordering::Acquire))
            >= rev
    }
}

/// Mọi note đang có buffer. Khóa chỉ được giữ trong lúc thêm bớt.
#[derive(Clone, Debug, Default)]
pub struct Registry(Arc<Mutex<Vec<Arc<Shared>>>>);

impl Registry {
    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Arc<Shared>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn add(&self, s: Arc<Shared>) {
        self.lock().push(s);
    }

    pub fn remove(&self, uuid: Uuid) {
        self.lock().retain(|s| s.uuid != uuid);
    }

    pub fn all(&self) -> Vec<Arc<Shared>> {
        self.lock().clone()
    }

    /// Chạy `f` trong khi luồng khác giữ khóa thêm `busy`.
    #[cfg(test)]
    pub fn hold(&self, busy: Duration, f: impl FnOnce()) {
        let (held, wait) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let _own = self.lock();
                held.send(()).unwrap();
                std::thread::sleep(busy);
            });
            wait.recv().unwrap();
            f();
        });
    }

    /// Cho panic hook: ghi mọi chữ chưa nằm trên đĩa ra nháp. Không đụng SQLite. Khóa đang bận
    /// thì chỉ chờ một lát: luồng khác giữ nó rất ngắn, còn nếu chính luồng đang sập giữ thì chờ mãi cũng không được.
    /// Ghi sang tên riêng để không tranh với `io-drafts` đang ghi cùng note.
    pub fn emergency_dump(&self, fs: &dyn NoteFs, drafts_dir: &Path) {
        let end = Instant::now() + Duration::from_millis(500);
        let list = loop {
            match self.0.try_lock() {
                Ok(g) => break g.clone(),
                Err(TryLockError::Poisoned(e)) => break e.into_inner().clone(),
                Err(TryLockError::WouldBlock) if Instant::now() < end => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(TryLockError::WouldBlock) => return,
            }
        };
        for s in list {
            if (s.saved_rev() >= s.latest.load().rev) || s.in_draft() {
                continue;
            }
            let snap = s.latest.load_full();
            if drafts::write_draft(fs, drafts_dir, &s, &snap, true).is_ok() {
                s.panic_rev.fetch_max(snap.rev, Ordering::AcqRel);
            }
        }
    }
}
