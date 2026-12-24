//! `io-drafts`: chữ nào chưa vào được file `.md` thì vào `drafts\<uuid>.json`.
//!
//! Luồng này tự canh giờ, không chờ `io-notes` báo, nên ổ chứa note treo cũng không cản được nó.

use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Timing;
use super::engine::NoteEvent;
use super::fs::NoteFs;
use super::shared::{NoteState, Registry, Shared, Snapshot};
use super::text::Hash;

/// Nội dung một file nháp. Nối về note bằng project và đường dẫn, vì `NoteId` có thể bị cấp lại.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DraftFile {
    pub version: u32,
    /// Buffer đã tạo ra nháp. `rev` chỉ so được trong cùng một buffer.
    pub buffer: Uuid,
    pub rev: u64,
    pub project_uuid: String,
    pub project_dir: PathBuf,
    pub note_path: PathBuf,
    pub base_hash: Option<Hash>,
    /// Bản của app khác, còn nằm ở file phụ cạnh note.
    pub others: Vec<PathBuf>,
    pub reason: String,
    pub saved_at_ms: u64,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct DraftInfo {
    pub path: PathBuf,
    pub file: DraftFile,
}

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub fn draft_path(dir: &Path, uuid: Uuid, panic: bool) -> PathBuf {
    dir.join(if panic {
        format!("{uuid}-panic.json")
    } else {
        format!("{uuid}.json")
    })
}

/// Ghi ra file tạm rồi đổi tên, nên nháp cũ còn nguyên cho tới khi nháp mới đã nằm trên đĩa.
pub(super) fn store(fs: &dyn NoteFs, dir: &Path, to: &Path, file: &DraftFile) -> io::Result<()> {
    let bytes = serde_json::to_vec(file).map_err(io::Error::other)?;
    let tmp = dir.join(format!("{}.part", Uuid::new_v4()));
    let done = fs
        .write_new(&tmp, &bytes)
        .and_then(|()| fs.rename_replace(&tmp, to));
    if done.is_err() {
        let _ = fs.remove(&tmp);
    }
    done?;
    fs.sync_dir(dir)
}

pub(super) fn write_draft(
    fs: &dyn NoteFs,
    dir: &Path,
    s: &Shared,
    snap: &Snapshot,
    panic: bool,
) -> io::Result<()> {
    let p = s.persist.load();
    let file = DraftFile {
        version: 1,
        buffer: s.uuid,
        rev: snap.rev,
        project_uuid: p.note.project_uuid.clone(),
        project_dir: p.note.project_dir.clone(),
        note_path: p.note.rel_path.clone(),
        base_hash: p.base,
        others: p.others.clone(),
        reason: if panic {
            "Panic".into()
        } else {
            format!("{:?}", p.state)
        },
        saved_at_ms: now_ms(),
        text: snap.text.to_string(),
    };
    store(fs, dir, &draft_path(dir, s.uuid, panic), &file)
}

fn is_draft(name: &Path) -> bool {
    name.extension().is_some_and(|e| e == "json")
}

/// Mọi nháp đọc được. Cùng một buffer thì chỉ lấy bản có `rev` cao nhất.
/// File không đọc được thì để nguyên, trả trong phần thứ hai để giao diện nói ra.
pub fn list(fs: &dyn NoteFs, dir: &Path) -> io::Result<(Vec<DraftInfo>, Vec<PathBuf>)> {
    let names = match fs.list(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((vec![], vec![])),
        r => r?,
    };
    let mut good: Vec<DraftInfo> = vec![];
    let mut bad = vec![];
    for (name, is_dir) in names {
        if is_dir || !is_draft(&name) {
            continue;
        }
        let path = dir.join(name);
        let parsed = match fs.read(&path) {
            Ok(b) => serde_json::from_slice::<DraftFile>(&b).ok(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => None,
        };
        match parsed {
            None => bad.push(path),
            Some(file) => match good.iter_mut().find(|d| d.file.buffer == file.buffer) {
                Some(d) if d.file.rev >= file.rev => {}
                Some(d) => *d = DraftInfo { path, file },
                None => good.push(DraftInfo { path, file }),
            },
        }
    }
    good.sort_by_key(|d| std::cmp::Reverse(d.file.saved_at_ms));
    Ok((good, bad))
}

/// Xóa nháp của một buffer, cả bản do panic hook ghi.
pub(super) fn remove(fs: &dyn NoteFs, dir: &Path, buffer: Uuid) -> io::Result<()> {
    for panic in [false, true] {
        match fs.remove(&draft_path(dir, buffer, panic)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

pub(super) enum DraftMsg {
    /// Có gì đó đổi: xét lại mọi note.
    Wake,
    Attach(Arc<Shared>),
    /// Buffer đã đóng (`Shared::closed`). Nháp còn cần thì ghi nốt rồi để lại, không thì xóa.
    Detach,
    /// Nháp cuối đã được `io-notes` ghi; bỏ note này mà không đụng file.
    Forget(Uuid),
    /// Ghi ngay mọi chữ chưa nằm trên đĩa, rồi báo xong.
    Flush(flume::Sender<()>),
    Stop,
}

struct Slot {
    shared: Arc<Shared>,
    /// Lúc luồng này thấy từng `rev` chưa nằm ở đâu trên đĩa.
    marks: VecDeque<(u64, Duration)>,
    /// Trạng thái và các bản khác đã ghi trong nháp hiện tại.
    written: Option<(NoteState, Vec<PathBuf>, PathBuf)>,
    has_file: bool,
    retry_at: Option<Duration>,
    seen_closed: bool,
}

impl Slot {
    fn new(shared: Arc<Shared>) -> Self {
        let has_file = shared.draft_rev.load(Ordering::Acquire) > 0
            || shared.panic_rev.load(Ordering::Acquire) > 0;
        Self {
            shared,
            marks: VecDeque::new(),
            written: None,
            has_file,
            retry_at: None,
            seen_closed: false,
        }
    }
}

pub struct DraftEngine {
    fs: Arc<dyn NoteFs>,
    dir: PathBuf,
    timing: Timing,
    registry: Registry,
    events: flume::Sender<NoteEvent>,
    slots: Vec<Slot>,
}

impl DraftEngine {
    /// Dựng từ `registry`, nên khởi động lại sau khi sập vẫn thấy đủ các note.
    pub fn new(
        fs: Arc<dyn NoteFs>,
        dir: PathBuf,
        timing: Timing,
        registry: Registry,
        events: flume::Sender<NoteEvent>,
    ) -> Self {
        let slots = registry.all().into_iter().map(Slot::new).collect();
        Self {
            fs,
            dir,
            timing,
            registry,
            events,
            slots,
        }
    }

    pub fn attach(&mut self, s: Arc<Shared>) {
        if !self.slots.iter().any(|x| x.shared.uuid == s.uuid) {
            self.slots.push(Slot::new(s));
        }
    }

    pub fn forget(&mut self, uuid: Uuid) {
        self.slots.retain(|s| s.shared.uuid != uuid);
    }

    /// Làm mọi việc tới hạn, trả về lúc cần gọi lại. `force`: không đợi tới hạn.
    pub fn poll(&mut self, now: Duration, force: bool) -> Option<Duration> {
        let mut next = None;
        for i in 0..self.slots.len() {
            let closed = self.slots[i].shared.closed.load(Ordering::Acquire);
            let at = self.poll_slot(i, now, force);
            self.slots[i].seen_closed = closed;
            next = [next, at].into_iter().flatten().min();
        }
        let registry = &self.registry;
        self.slots.retain(|s| {
            let done = s.seen_closed && s.retry_at.is_none() && s.marks.is_empty();
            if done {
                registry.remove(s.shared.uuid);
            }
            !done
        });
        next
    }

    fn poll_slot(&mut self, i: usize, now: Duration, force: bool) -> Option<Duration> {
        let slot = &mut self.slots[i];
        let shared = slot.shared.clone();
        let _own = shared.draft_io.lock().unwrap_or_else(|e| e.into_inner());
        if shared.handed_over.load(Ordering::Acquire) {
            slot.marks.clear();
            slot.retry_at = None;
            return None;
        }
        let snap = shared.latest.load_full();
        let p = shared.persist.load_full();
        let saved = shared.saved_rev();
        let hold = p.state == NoteState::Conflict;
        let covered = saved.max(shared.draft_rev.load(Ordering::Acquire));
        if snap.rev > covered && slot.marks.back().is_none_or(|m| m.0 < snap.rev) {
            slot.marks.push_back((snap.rev, now));
        }
        while slot.marks.front().is_some_and(|m| m.0 <= covered) {
            slot.marks.pop_front();
        }

        if saved >= snap.rev && !hold {
            slot.marks.clear();
            slot.retry_at = None;
            if slot.has_file || shared.panic_rev.load(Ordering::Acquire) > 0 {
                match remove(&*self.fs, &self.dir, shared.uuid) {
                    Ok(()) => {
                        slot.has_file = false;
                        slot.written = None;
                        shared.draft_rev.store(0, Ordering::Release);
                        shared.panic_rev.store(0, Ordering::Release);
                    }
                    Err(_) => {
                        slot.retry_at = Some(now + self.timing.retry_slow);
                    }
                }
            }
            self.set_failing(i, None);
            return self.slots[i].retry_at;
        }

        let tag = (p.state, p.others.clone(), p.note.rel_path.clone());
        let stale = hold && slot.written.as_ref() != Some(&tag);
        if slot.marks.is_empty() && !stale {
            slot.retry_at = None;
            return None;
        }
        let due = if force || stale || shared.closed.load(Ordering::Acquire) {
            now
        } else {
            slot.marks
                .front()
                .map_or(now, |m| m.1 + self.timing.draft_after)
        };
        let due = match slot.retry_at {
            Some(r) if !force => due.max(r),
            _ => due,
        };
        if due > now {
            return Some(due);
        }
        match write_draft(&*self.fs, &self.dir, &shared, &snap, false) {
            Ok(()) => {
                slot.has_file = true;
                slot.written = Some(tag);
                slot.retry_at = None;
                shared.draft_rev.fetch_max(snap.rev, Ordering::AcqRel);
                while slot.marks.front().is_some_and(|m| m.0 <= snap.rev) {
                    slot.marks.pop_front();
                }
                self.set_failing(i, None);
                None
            }
            Err(e) => {
                let at = now + self.timing.retry_fast;
                slot.retry_at = Some(at);
                self.set_failing(i, Some(e.to_string()));
                Some(at)
            }
        }
    }

    fn set_failing(&mut self, i: usize, error: Option<String>) {
        let slot = &self.slots[i];
        if slot.shared.draft_error.load().is_some() != error.is_some() {
            slot.shared.draft_error.store(error.clone().map(Arc::new));
            let note = slot.shared.persist.load().note.id;
            let _ = self.events.send(NoteEvent::OnDisk { note, error });
        }
    }
}
