//! `io-notes`: chủ duy nhất của mọi file `.md`. Mọi lệnh chạy lần lượt trên một luồng.
//!
//! Lõi này không tự đọc đồng hồ và không tự ngủ: luồng bọc ngoài đưa `now` vào, nên test dựng được
//! đúng chuỗi sự kiện cần thử.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::drafts::{self, DraftInfo, DraftMsg};
use super::fs::{FileId, NoteFs, Trash};
use super::names::{self, AUX_PREFIX};
use super::shared::{Base, NoteId, NoteState, Persist, Registry, Shared, Snapshot};
use super::text::{Format, Hash, decode};
use super::{NoteError, Result, Timing};

/// Một note, đủ để tìm file của nó mà không cần DB.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteRef {
    pub id: NoteId,
    pub project_uuid: String,
    pub project_dir: PathBuf,
    pub rel_path: PathBuf,
    /// Note vừa tạo, chưa từng có file.
    pub fresh: bool,
}

impl NoteRef {
    pub fn path(&self) -> PathBuf {
        self.project_dir.join(&self.rel_path)
    }
}

/// Bản mới từ đĩa. Editor chỉ nhận khi `rev` của nó vẫn bằng `at_rev`.
#[derive(Clone, Debug)]
pub struct Offer {
    /// Lần mở mà lời mời này dành cho: `rev` không so được giữa hai buffer.
    pub buffer: Uuid,
    pub at_rev: u64,
    pub text: Arc<str>,
    pub hash: Hash,
    pub format: Format,
}

#[derive(Clone, Debug)]
pub enum NoteEvent {
    State {
        note: NoteId,
        state: NoteState,
    },
    Saved {
        note: NoteId,
        rel_path: PathBuf,
        hash: Hash,
        text: Arc<str>,
    },
    Reload {
        note: NoteId,
        offer: Arc<Offer>,
    },
    Renamed {
        note: NoteId,
        rel_path: PathBuf,
    },
    /// Có lỗi: chữ chưa nằm ở đâu trên đĩa. `None`: đã ổn lại.
    OnDisk {
        note: NoteId,
        error: Option<String>,
    },
    /// Trong thư mục project có file đổi, thêm hoặc mất: quét lại danh sách note.
    Folder {
        project_dir: PathBuf,
    },
    /// Một luồng lưu note vừa sập và đã được dựng lại.
    Restarted,
}

pub(super) struct Opened {
    pub token: u64,
    pub shared: Arc<Shared>,
    pub text: Arc<str>,
    pub drafts: Vec<DraftInfo>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Bản của app khác ra `<tên> (2).md`, bản trong Zbook ở lại file gốc. Nút chính.
    KeepBoth,
    /// Bản trong Zbook; bản kia vào Thùng rác. Với `Missing`: tạo lại file.
    KeepMine,
    /// Bản của app khác; bản trong Zbook vào Thùng rác.
    KeepOther,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftChoice {
    /// Nháp thành nội dung file; bản đang ở file vào Thùng rác.
    Restore,
    /// Nháp ra `<tên> (2).md`.
    KeepBoth,
    /// Bản của app khác kèm trong nháp thành nội dung file.
    UseOther,
    /// Nháp vào Thùng rác.
    Discard,
}

/// Đủ để Hoàn tác việc xóa note.
#[derive(Clone, Debug)]
pub struct Deleted {
    pub note: NoteRef,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inserted {
    /// Không có editor nào mở note này; khối đã nằm trong file hoặc trong nháp.
    Written,
    /// Note đang có editor, kể cả ở tab khuất: bên gọi chèn vào đó.
    UseEditor,
}

/// File kèm, ghi trước mọi file phụ khác, để lần mở sau biết chúng là gì.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Sidecar {
    pub project_uuid: String,
    pub note_path: PathBuf,
    pub target: PathBuf,
    pub base: Option<Hash>,
    pub new: Hash,
}

pub(super) enum Put {
    Done,
    /// Đã ghi, nhưng app khác vừa ghi xen: bản đó đang ở file phụ này.
    Raced(PathBuf),
    /// Chưa ghi: đích vừa mất, hoặc vừa có file mới.
    Moved,
}

pub(super) struct Buf {
    pub shared: Arc<Shared>,
    pub p: Persist,
    seen_rev: u64,
    last_edit: Duration,
    first_dirty: Option<Duration>,
    next_try: Option<Duration>,
    tries: u32,
    offered: Option<(Hash, u64)>,
    file_id: Option<FileId>,
}

impl Buf {
    fn new(shared: Arc<Shared>, now: Duration) -> Self {
        let p = Persist::clone(&shared.persist.load());
        Self {
            seen_rev: p.saved_rev,
            p,
            shared,
            last_edit: now,
            first_dirty: None,
            next_try: None,
            tries: 0,
            offered: None,
            file_id: None,
        }
    }

    pub fn has_editor(&self) -> bool {
        self.shared.editor.load(Ordering::Acquire) != 0
    }

    fn grant_editor(&self) -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let token = NEXT.fetch_add(1, Ordering::Relaxed);
        self.shared.editor.store(token, Ordering::Release);
        token
    }

    /// Bản chụp mới nhất; nếu editor vừa nhận bản nạp lại thì dựa theo bản đó.
    pub fn sync(&mut self) -> Arc<Snapshot> {
        let snap = self.shared.latest.load_full();
        if snap.base.generation > self.p.generation {
            let b = &snap.base;
            self.p.generation = b.generation;
            self.p.base = b.hash;
            self.p.attempted = None;
            self.p.saved_rev = self.p.saved_rev.max(b.clean_rev);
            self.p.format = b.format.clone();
            self.p.format_text = b.text.clone();
            self.offered = None;
            self.publish();
        }
        snap
    }

    pub fn publish(&self) {
        self.shared.persist.store(Arc::new(self.p.clone()));
    }

    /// Byte sẽ ghi cho bản chụp này, giữ kiểu xuống dòng của file gốc.
    pub fn encode(&mut self, snap: &Snapshot) -> Vec<u8> {
        self.p.format = self.p.format.rebase(&self.p.format_text, &snap.text);
        self.p.format_text = snap.text.clone();
        self.p.format.encode(&snap.text)
    }

    pub fn is_ours(&self, h: Hash) -> bool {
        self.p.base == Some(h) || self.p.attempted == Some(h)
    }
}

pub struct Engine {
    pub(super) fs: Arc<dyn NoteFs>,
    pub(super) trash: Arc<dyn Trash>,
    pub(super) drafts_dir: PathBuf,
    pub(super) timing: Timing,
    pub(super) registry: Registry,
    pub(super) events: flume::Sender<NoteEvent>,
    pub(super) drafts_tx: flume::Sender<DraftMsg>,
    pub(super) bufs: Vec<Buf>,
    /// Buffer đã đóng sạch; nháp của chúng (nếu `io-drafts` chưa kịp xóa) không cần hỏi lại.
    finished: Vec<Uuid>,
}

pub(super) fn read_opt(fs: &dyn NoteFs, path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs.read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

impl Engine {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        fs: Arc<dyn NoteFs>,
        trash: Arc<dyn Trash>,
        drafts_dir: PathBuf,
        timing: Timing,
        registry: Registry,
        events: flume::Sender<NoteEvent>,
        drafts_tx: flume::Sender<DraftMsg>,
        now: Duration,
    ) -> Self {
        // Khởi động lại sau khi sập: mọi thứ cần thiết đều nằm trong `registry`.
        let bufs = registry
            .all()
            .into_iter()
            .filter(|s| !s.closed.load(Ordering::Acquire))
            .map(|s| Buf::new(s, now))
            .collect();
        Self {
            fs,
            trash,
            drafts_dir,
            timing,
            registry,
            events,
            drafts_tx,
            bufs,
            finished: vec![],
        }
    }

    pub(super) fn find(&self, id: NoteId) -> Option<usize> {
        self.bufs.iter().position(|b| b.p.note.id == id)
    }

    pub(super) fn emit(&self, e: NoteEvent) {
        let _ = self.events.send(e);
    }

    pub(super) fn set_state(&mut self, i: usize, state: NoteState) {
        let b = &mut self.bufs[i];
        let changed = b.p.state != state;
        b.p.state = state;
        b.publish();
        let note = b.p.note.id;
        let _ = self.drafts_tx.send(DraftMsg::Wake);
        if changed {
            self.emit(NoteEvent::State { note, state });
        }
    }

    // ---- Mở, đóng ----

    fn new_buf(&mut self, note: NoteRef, now: Duration) -> Result<usize> {
        let path = note.path();
        let bytes = read_opt(&*self.fs, &path)?;
        let (base, text, format, fresh) = match &bytes {
            Some(b) => {
                let (t, f) = decode(b).ok_or(NoteError::NotText)?;
                (Some(Hash::of(b)), t, f, false)
            }
            None if note.fresh => (None, String::new(), Format::default(), true),
            None => return Err(NoteError::Missing),
        };
        let text: Arc<str> = text.into();
        let persist = Persist {
            note: NoteRef { fresh, ..note },
            generation: 0,
            base,
            attempted: None,
            saved_rev: 0,
            format: format.clone(),
            format_text: text.clone(),
            state: NoteState::Ok,
            others: vec![],
        };
        let snapshot = Snapshot {
            rev: 0,
            text: text.clone(),
            base: Arc::new(Base {
                generation: 0,
                hash: base,
                format,
                text,
                clean_rev: 0,
            }),
        };
        let shared = Arc::new(Shared::new(persist, snapshot));
        self.registry.add(shared.clone());
        // `io-drafts` phải biết note này trước khi người dùng gõ được chữ nào.
        let _ = self.drafts_tx.send(DraftMsg::Attach(shared.clone()));
        let mut buf = Buf::new(shared, now);
        buf.file_id = self.fs.file_id(&path).ok();
        self.bufs.push(buf);
        Ok(self.bufs.len() - 1)
    }

    pub(super) fn open(&mut self, note: NoteRef, now: Duration) -> Result<Opened> {
        if self
            .find(note.id)
            .is_some_and(|i| self.bufs[i].has_editor())
        {
            return Err(NoteError::AlreadyOpen);
        }
        self.recover_note(&note);
        let i = self.ensure(&note, now)?;
        let shared = self.bufs[i].shared.clone();
        let text = shared.latest.load().text.clone();
        let p = self.bufs[i].p.note.clone();
        let drafts = match self.pending_drafts(&p.project_uuid) {
            Ok(d) => d,
            Err(e) => {
                self.settle(i);
                return Err(e);
            }
        };
        let drafts = drafts
            .into_iter()
            .filter(|d| same_note(&d.file.note_path, &p.rel_path))
            .collect();
        // Chỉ nhận là có editor khi chắc chắn trả được kết quả; nếu không note kẹt ở `AlreadyOpen`.
        let token = self.bufs[i].grant_editor();
        Ok(Opened {
            token,
            shared,
            text,
            drafts,
        })
    }

    /// Nháp cần hỏi người dùng. Nháp trùng file và không kèm bản nào khác thì xóa im lặng.
    pub(super) fn pending_drafts(&mut self, project_uuid: &str) -> Result<Vec<DraftInfo>> {
        let (all, _) = drafts::list(&*self.fs, &self.drafts_dir)?;
        let mut out = vec![];
        for d in all {
            let live = self.bufs.iter().any(|b| b.shared.uuid == d.file.buffer)
                || self.registry.all().iter().any(|s| s.uuid == d.file.buffer);
            if d.file.project_uuid != project_uuid || live {
                continue;
            }
            let on_disk = read_opt(&*self.fs, &d.file.project_dir.join(&d.file.note_path));
            let same = matches!(&on_disk, Ok(Some(b))
                if decode(b).is_some_and(|(t, _)| t == d.file.text.replace("\r\n", "\n")));
            let others_left = d
                .file
                .others
                .iter()
                .any(|p| !matches!(read_opt(&*self.fs, p), Ok(None)));
            if (same && !others_left) || self.finished.contains(&d.file.buffer) {
                let _ = drafts::remove(&*self.fs, &self.drafts_dir, d.file.buffer);
                continue;
            }
            out.push(d);
        }
        Ok(out)
    }

    /// Editor đã đóng. Chữ chưa vào file thì đã hoặc sẽ nằm trong nháp.
    pub(super) fn close(&mut self, id: NoteId, now: Duration) {
        let Some(i) = self.find(id) else { return };
        // Một editor khác có thể đã mở lại note này trong lúc lệnh đóng còn xếp hàng.
        if self.bufs[i].has_editor() {
            return;
        }
        self.save(i, now);
        self.settle(i);
    }

    /// Bỏ buffer không còn editor khi không còn gì để chờ. File đang bị khóa thì giữ lại để thử tiếp.
    pub(super) fn settle(&mut self, i: usize) {
        let b = &self.bufs[i];
        if b.has_editor() || (b.p.state == NoteState::Blocked) || self.waiting_retry(i) {
            return;
        }
        self.drop_buf(i);
    }

    fn waiting_retry(&self, i: usize) -> bool {
        let b = &self.bufs[i];
        b.p.state == NoteState::Ok && b.shared.latest.load().rev > b.p.saved_rev
    }

    pub(super) fn drop_buf(&mut self, i: usize) {
        let b = self.bufs.remove(i);
        let uuid = b.shared.uuid;
        b.shared.closed.store(true, Ordering::Release);
        if b.shared.in_file() {
            self.finished.push(uuid);
        } else {
            let _own = b.shared.draft_io.lock().unwrap_or_else(|e| e.into_inner());
            // Ghi nháp ngay tại đây, để mở lại note liền sau đó đã thấy nháp mà hỏi.
            let snap = b.shared.latest.load_full();
            let dir = &self.drafts_dir;
            if drafts::write_draft(&*self.fs, dir, &b.shared, &snap, false).is_ok() {
                b.shared.handed_over.store(true, Ordering::Release);
                self.registry.remove(uuid);
                let _ = self.drafts_tx.send(DraftMsg::Forget(uuid));
                return;
            }
        }
        let _ = self.drafts_tx.send(DraftMsg::Detach);
    }

    // ---- Nhịp ----

    /// Làm mọi việc tới hạn, trả về lúc cần gọi lại.
    pub fn poll(&mut self, now: Duration) -> Option<Duration> {
        let mut next: Option<Duration> = None;
        let ids: Vec<NoteId> = self.bufs.iter().map(|b| b.p.note.id).collect();
        for id in ids {
            let Some(i) = self.find(id) else { continue };
            if self.due(i, now).is_some_and(|t| t <= now) {
                self.save(i, now);
                self.settle(i);
            }
            let Some(i) = self.find(id) else { continue };
            next = [next, self.due(i, now)].into_iter().flatten().min();
        }
        next
    }

    fn due(&mut self, i: usize, now: Duration) -> Option<Duration> {
        let timing = self.timing;
        let b = &mut self.bufs[i];
        let snap = b.sync();
        if snap.rev > b.seen_rev {
            b.seen_rev = snap.rev;
            b.last_edit = now;
            if snap.rev > b.p.saved_rev {
                b.first_dirty.get_or_insert(now);
            }
        }
        match b.p.state {
            NoteState::Conflict | NoteState::Deleted => None,
            NoteState::Missing | NoteState::Blocked => {
                Some(*b.next_try.get_or_insert(now + timing.retry_slow))
            }
            NoteState::Ok if snap.rev > b.p.saved_rev => {
                let first = *b.first_dirty.get_or_insert(now);
                let t = (b.last_edit + timing.idle).min(first + timing.max_wait);
                Some(b.next_try.map_or(t, |r| t.max(r)))
            }
            NoteState::Ok => None,
        }
    }

    // ---- Lưu ----

    /// Thử đưa bản chụp mới nhất vào file. Kết quả nằm ở `state` và `saved_rev`.
    pub(super) fn save(&mut self, i: usize, now: Duration) {
        let snap = self.bufs[i].sync();
        if matches!(
            self.bufs[i].p.state,
            NoteState::Conflict | NoteState::Deleted
        ) {
            return;
        }
        let dirty = snap.rev > self.bufs[i].p.saved_rev;
        if !dirty {
            self.check_clean(i, now);
            return;
        }
        match self.save_dirty(i, &snap) {
            Ok(()) => {
                let b = &mut self.bufs[i];
                b.first_dirty = None;
                b.next_try = None;
                b.tries = 0;
                if b.p.state == NoteState::Missing {
                    b.next_try = Some(now + self.timing.retry_slow);
                }
            }
            Err(_) => {
                let b = &mut self.bufs[i];
                b.tries += 1;
                if b.tries < 3 {
                    b.next_try = Some(now + self.timing.retry_fast);
                } else {
                    b.next_try = Some(now + self.timing.retry_slow);
                    self.set_state(i, NoteState::Blocked);
                }
            }
        }
    }

    fn save_dirty(&mut self, i: usize, snap: &Snapshot) -> Result<()> {
        let bytes = self.bufs[i].encode(snap);
        let new = Hash::of(&bytes);
        for _ in 0..3 {
            let path = self.bufs[i].p.note.path();
            let disk = read_opt(&*self.fs, &path)?;
            let Some(disk) = disk else {
                if self.bufs[i].p.base.is_none() {
                    return self.create(i, snap, &bytes, new);
                }
                // Cả thư mục project không còn nghĩa là ổ đĩa vừa rút, không phải note bị xóa.
                self.fs.list(&self.bufs[i].p.note.project_dir)?;
                if self.follow_rename(i)? {
                    continue;
                }
                self.set_state(i, NoteState::Missing);
                return Ok(());
            };
            let disk_hash = Hash::of(&disk);
            if disk_hash == new {
                self.saved(i, snap, new);
                return Ok(());
            }
            if !self.bufs[i].is_ours(disk_hash) {
                if self.bufs[i].p.base.is_none() {
                    // Note mới mà tên vừa bị chiếm: chọn tên khác, không coi là xung đột.
                    return self.create(i, snap, &bytes, new);
                }
                self.set_state(i, NoteState::Conflict);
                return Ok(());
            }
            self.bufs[i].p.base = Some(disk_hash);
            self.bufs[i].p.attempted = Some(new);
            self.bufs[i].publish();
            let note = self.bufs[i].p.note.clone();
            match self.put(&note, &bytes, disk_hash)? {
                Put::Done => {
                    self.saved(i, snap, new);
                    return Ok(());
                }
                Put::Raced(old) => {
                    let b = &mut self.bufs[i];
                    b.p.others.push(old);
                    b.p.base = Some(new);
                    b.p.attempted = None;
                    b.p.saved_rev = snap.rev;
                    self.set_state(i, NoteState::Conflict);
                    return Ok(());
                }
                Put::Moved => {}
            }
        }
        Err(NoteError::ChangedAgain)
    }

    fn create(&mut self, i: usize, snap: &Snapshot, bytes: &[u8], new: Hash) -> Result<()> {
        let note = self.bufs[i].p.note.clone();
        let want = note.path();
        self.bufs[i].p.attempted = Some(new);
        self.bufs[i].publish();
        if let Some(dir) = note.rel_path.parent() {
            self.ensure_dir(&note.project_dir, dir)?;
        }
        let got = self.put_new(&note, &want, 1, bytes)?;
        if got != want {
            self.moved_to(i, &got);
        }
        self.saved(i, snap, new);
        Ok(())
    }

    pub(super) fn moved_to(&mut self, i: usize, path: &Path) {
        let b = &mut self.bufs[i];
        if let Ok(rel) = path.strip_prefix(&b.p.note.project_dir) {
            b.p.note.rel_path = rel.to_path_buf();
        }
        b.publish();
        let (note, rel_path) = (b.p.note.id, b.p.note.rel_path.clone());
        self.emit(NoteEvent::Renamed { note, rel_path });
    }

    fn saved(&mut self, i: usize, snap: &Snapshot, hash: Hash) {
        let fs = self.fs.clone();
        let b = &mut self.bufs[i];
        b.p.base = Some(hash);
        b.p.attempted = None;
        b.p.saved_rev = b.p.saved_rev.max(snap.rev);
        b.p.note.fresh = false;
        b.file_id = fs.file_id(&b.p.note.path()).ok();
        let (note, rel_path) = (b.p.note.id, b.p.note.rel_path.clone());
        self.set_state(i, NoteState::Ok);
        self.emit(NoteEvent::Saved {
            note,
            rel_path,
            hash,
            text: snap.text.clone(),
        });
    }

    /// Thay nội dung `target`, chỉ khi nó còn đúng là bản có hash `expected`. Bản cũ không bao giờ bị
    /// xóa trước khi đã đọc lại và thấy đúng hash đó.
    pub(super) fn put(&self, note: &NoteRef, bytes: &[u8], expected: Hash) -> Result<Put> {
        let target = self.fs.resolve(&note.path())?;
        if self.fs.is_readonly(&target)? {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied).into());
        }
        let (tmp, bak, side) = self.write_tmp(note, &target, Some(expected), bytes)?;
        let _ = self.fs.copy_permissions(&target, &tmp);
        let new = Hash::of(bytes);
        // Có hệ file báo lỗi sau khi đã làm: chỉ xóa file tạm khi nó còn đúng là bản mới của ta.
        let drop_tmp = || {
            if self.fs.read(&tmp).is_ok_and(|b| Hash::of(&b) == new) {
                self.drop_aux(&tmp, &side);
            }
        };
        let old = match self.fs.exchange(&tmp, &target) {
            Ok(()) => tmp.clone(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                drop_tmp();
                return Ok(Put::Moved);
            }
            Err(e) if e.kind() != io::ErrorKind::Unsupported => {
                drop_tmp();
                return Err(e.into());
            }
            Err(_) => match self.fs.replace_with_backup(&tmp, &target, &bak) {
                Ok(()) => bak.clone(),
                Err(e) if e.kind() != io::ErrorKind::Unsupported => {
                    // Có thể đích đang mang tên bản sao lưu: chỉ dọn khi đích còn đó.
                    if self.fs.read(&target).is_ok()
                        && matches!(read_opt(&*self.fs, &bak), Ok(None))
                    {
                        drop_tmp();
                    } else {
                        let _ = self.fs.rename_noreplace(&bak, &target);
                    }
                    return Err(e.into());
                }
                Err(_) => {
                    // `bak` là tên chưa ai dùng, nên đổi tên thường là đủ, và nó dời đúng bản đang có.
                    if let Err(e) = self.fs.rename_replace(&target, &bak) {
                        drop_tmp();
                        return match e.kind() {
                            io::ErrorKind::NotFound => Ok(Put::Moved),
                            _ => Err(e.into()),
                        };
                    }
                    if let Err(e) = self.fs.rename_noreplace(&tmp, &target) {
                        // App khác vừa tạo file mới ở đó thì để nguyên; `leftovers` xét bản sao lưu sau.
                        if self.fs.rename_noreplace(&bak, &target).is_ok() {
                            drop_tmp();
                        }
                        return Err(e.into());
                    }
                    bak.clone()
                }
            },
        };
        // Tên mới phải chắc trên đĩa trước khi xóa bản cũ.
        let synced = target.parent().map_or(Ok(()), |d| self.fs.sync_dir(d));
        match self.fs.read(&old) {
            Ok(b) if Hash::of(&b) == expected => {
                synced?;
                self.drop_aux(&old, &side);
                Ok(Put::Done)
            }
            Ok(_) => Ok(Put::Raced(old)),
            // Không đọc lại được thì không dám xóa: để `leftovers` xét ở lần mở sau.
            Err(_) => Ok(Put::Done),
        }
    }

    /// Tạo file mới, không bao giờ đè; tên đã có thì thêm số. Trả về tên thật sự dùng.
    pub(super) fn put_new(
        &self,
        note: &NoteRef,
        want: &Path,
        first: u32,
        bytes: &[u8],
    ) -> Result<PathBuf> {
        let dir = want.parent().unwrap_or(&note.project_dir).to_path_buf();
        let mut aux = None;
        for path in names::candidates(want, first) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if names::taken(&*self.fs, &dir, &name)? {
                continue;
            }
            let (tmp, side) = match &aux {
                Some(a) => a,
                None => {
                    let (tmp, _, side) = self.write_tmp(note, &path, None, bytes)?;
                    aux.insert((tmp, side))
                }
            };
            match self.fs.rename_noreplace(tmp, &path) {
                Ok(()) => {
                    self.fs.sync_dir(&dir)?;
                    let _ = self.fs.remove(side);
                    return Ok(path);
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => {
                    self.drop_aux(tmp, side);
                    return Err(e.into());
                }
            }
        }
        Err(NoteError::NameTaken)
    }

    fn write_tmp(
        &self,
        note: &NoteRef,
        target: &Path,
        base: Option<Hash>,
        bytes: &[u8],
    ) -> Result<(PathBuf, PathBuf, PathBuf)> {
        let dir = target.parent().unwrap_or(&note.project_dir);
        let stem = format!("{AUX_PREFIX}{}", Uuid::new_v4());
        let [tmp, bak, side] = ["tmp", "bak", "json"].map(|e| dir.join(format!("{stem}.{e}")));
        let info = Sidecar {
            project_uuid: note.project_uuid.clone(),
            note_path: note.rel_path.clone(),
            target: target.to_path_buf(),
            base,
            new: Hash::of(bytes),
        };
        let json = serde_json::to_vec(&info).map_err(io::Error::other)?;
        if let Err(e) = self
            .fs
            .write_new(&side, &json)
            .and_then(|()| self.fs.write_new(&tmp, bytes))
        {
            self.drop_aux(&tmp, &side);
            return Err(e.into());
        }
        Ok((tmp, bak, side))
    }

    /// Xóa file phụ, rồi tới file kèm. File phụ không xóa được thì giữ file kèm để còn nhận ra nó.
    pub(super) fn drop_aux(&self, aux: &Path, side: &Path) {
        match self.fs.remove(aux) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {}
            _ => {
                let _ = self.fs.remove(side);
            }
        }
    }

    // ---- Sửa từ bên ngoài ----

    /// Watcher báo có thay đổi, hoặc cửa sổ vừa lấy focus.
    pub(super) fn external_change(&mut self, now: Duration) {
        let ids: Vec<NoteId> = self.bufs.iter().map(|b| b.p.note.id).collect();
        for id in ids {
            let Some(i) = self.find(id) else { continue };
            let snap = self.bufs[i].sync();
            match self.bufs[i].p.state {
                NoteState::Deleted => {}
                NoteState::Conflict => self.recheck_conflict(i),
                // Đang sửa dở: để nhịp lưu xét, nó luôn đọc lại file trước khi ghi.
                _ if snap.rev > self.bufs[i].p.saved_rev => {
                    if self.bufs[i].p.state != NoteState::Ok {
                        self.save(i, now);
                    }
                }
                _ => self.check_clean(i, now),
            }
            self.settle(i);
        }
    }

    /// App khác trả file về đúng bản cũ thì không còn gì để hỏi.
    fn recheck_conflict(&mut self, i: usize) {
        if !self.bufs[i].p.others.is_empty() {
            return;
        }
        if let Ok(Some(b)) = read_opt(&*self.fs, &self.bufs[i].p.note.path())
            && self.bufs[i].is_ours(Hash::of(&b))
        {
            self.set_state(i, NoteState::Ok);
        }
    }

    pub(super) fn check_clean(&mut self, i: usize, now: Duration) {
        self.bufs[i].next_try = None;
        let rev = self.bufs[i].sync().rev;
        if self.bufs[i].p.base.is_none() || rev > self.bufs[i].p.saved_rev {
            return;
        }
        let path = self.bufs[i].p.note.path();
        let bytes = match read_opt(&*self.fs, &path) {
            Ok(Some(b)) => b,
            Ok(None) => {
                if !matches!(self.follow_rename(i), Ok(true)) {
                    self.bufs[i].next_try = Some(now + self.timing.retry_slow);
                    self.set_state(i, NoteState::Missing);
                }
                return;
            }
            Err(_) => return,
        };
        let hash = Hash::of(&bytes);
        self.set_state(i, NoteState::Ok);
        let b = &mut self.bufs[i];
        if b.is_ours(hash) {
            return;
        }
        if b.offered == Some((hash, rev)) {
            return;
        }
        // Không phải UTF-8 thì không nạp; gõ tiếp sẽ thành xung đột, byte của app kia vẫn còn.
        let Some((text, format)) = decode(&bytes) else {
            return;
        };
        b.offered = Some((hash, rev));
        let note = b.p.note.id;
        let offer = Arc::new(Offer {
            buffer: self.bufs[i].shared.uuid,
            at_rev: rev,
            text: text.into(),
            hash,
            format,
        });
        self.emit(NoteEvent::Reload { note, offer });
    }

    /// Tìm file vừa bị app khác đổi tên, theo định danh file và cả nội dung: Linux cấp lại số inode
    /// ngay, nên chỉ định danh thì có thể nhận nhầm một file khác.
    fn follow_rename(&mut self, i: usize) -> Result<bool> {
        let b = &self.bufs[i];
        let (Some(id), Some(dir)) = (b.file_id, b.p.note.path().parent().map(Path::to_path_buf))
        else {
            return Ok(false);
        };
        let items = match self.fs.list(&dir) {
            // Chỉ mất thư mục con chứa note
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            r => r?,
        };
        for (name, is_dir) in items {
            let path = dir.join(&name);
            let hidden = name.to_string_lossy().starts_with(AUX_PREFIX);
            if is_dir || hidden || self.fs.file_id(&path).ok() != Some(id) {
                continue;
            }
            let ours = self.fs.read(&path).is_ok_and(|x| b.is_ours(Hash::of(&x)));
            let owned = self
                .bufs
                .iter()
                .enumerate()
                .any(|(j, o)| j != i && o.p.note.path() == path);
            if ours && !owned && path.extension().is_some_and(|e| e == "md") {
                self.moved_to(i, &path);
                return Ok(true);
            }
        }
        Ok(false)
    }

    // ---- Đổi tên, xóa, chèn ----

    /// Buffer sẵn có, hoặc một buffer không editor cho note đang đóng.
    pub(super) fn ensure(&mut self, note: &NoteRef, now: Duration) -> Result<usize> {
        if let Some(i) = self.find(note.id) {
            let b = &self.bufs[i];
            // Buffer không editor chỉ dùng tiếp khi còn chữ chưa vào đúng file này. Sạch thì đọc lại
            // file; id bị cấp lại cho note khác thì không được đưa nhầm chữ.
            let same = b.p.note.rel_path == note.rel_path
                && b.p.note.project_dir == note.project_dir
                && b.p.state != NoteState::Deleted
                && !b.shared.in_file();
            if b.has_editor() || same {
                return Ok(i);
            }
            self.drop_buf(i);
        }
        self.new_buf(note.clone(), now)
    }

    pub(super) fn rename(&mut self, note: &NoteRef, title: &str, now: Duration) -> Result<PathBuf> {
        let stem = names::sanitize(title).ok_or(NoteError::BadName)?;
        let i = self.ensure(note, now)?;
        let r = self.rename_buf(i, &format!("{stem}.md"), now);
        self.settle(i);
        r
    }

    fn rename_buf(&mut self, i: usize, name: &str, now: Duration) -> Result<PathBuf> {
        self.save(i, now);
        let b = &self.bufs[i];
        let snap = b.shared.latest.load_full();
        let old = b.p.note.path();
        let new = old.with_file_name(name);
        if b.p.state != NoteState::Ok || (snap.rev > b.p.saved_rev) {
            return Err(NoteError::Unsaved(b.p.state));
        }
        if new == old {
            return Ok(b.p.note.rel_path.clone());
        }
        let old_name = old.file_name().unwrap_or_default().to_string_lossy();
        let dir = old.parent().unwrap_or(&b.p.note.project_dir).to_path_buf();
        // Chỉ đổi hoa thường thì "đã có" chính là file này.
        let only_case = names::path_key(&old_name) == names::path_key(name);
        if !only_case && names::taken(&*self.fs, &dir, name)? {
            return Err(NoteError::NameTaken);
        }
        if b.p.base.is_some() {
            self.fs
                .rename_noreplace(&old, &new)
                .map_err(|e| match e.kind() {
                    io::ErrorKind::AlreadyExists => NoteError::NameTaken,
                    io::ErrorKind::NotFound => NoteError::Missing,
                    _ => e.into(),
                })?;
            let _ = self.fs.sync_dir(&dir);
        }
        let was = self.bufs[i].p.note.rel_path.clone();
        self.moved_to(i, &new);
        let note = self.bufs[i].p.note.clone();
        // File đã đổi tên xong: nháp không theo được thì nó vẫn còn nguyên trên đĩa
        let _ = self.carry_drafts(&note, &was);
        Ok(note.rel_path)
    }

    /// Xóa note: mọi bản còn lại đều vào Thùng rác, kể cả chữ chưa kịp lưu và bản của app khác.
    pub(super) fn delete(&mut self, note: &NoteRef, now: Duration) -> Result<Deleted> {
        let i = match self.ensure(note, now) {
            Err(NoteError::NotText) => {
                let bytes = self.fs.read(&note.path())?;
                self.trash.trash_file(&note.path())?;
                return Ok(Deleted {
                    note: note.clone(),
                    bytes,
                });
            }
            r => r?,
        };
        let r = self.delete_buf(i, now);
        self.settle(i);
        r
    }

    fn delete_buf(&mut self, i: usize, now: Duration) -> Result<Deleted> {
        self.save(i, now);
        let snap = self.bufs[i].sync();
        let note = self.bufs[i].p.note.clone();
        let name = note
            .rel_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let ours = self.bufs[i].encode(&snap);
        let unsaved = snap.rev > self.bufs[i].p.saved_rev;
        let disk = read_opt(&*self.fs, &note.path())?;
        if (unsaved || (disk.is_none() && !ours.is_empty())) && disk.as_ref() != Some(&ours) {
            self.trash.trash_bytes(&name, &ours)?;
        }
        for other in self.bufs[i].p.others.clone() {
            if let Some(b) = read_opt(&*self.fs, &other)? {
                self.trash.trash_bytes(&name, &b)?;
            }
            self.drop_other(&other);
        }
        if disk.is_some() {
            self.trash.trash_file(&note.path())?;
        }
        let b = &mut self.bufs[i];
        b.p.others.clear();
        b.p.saved_rev = b.p.saved_rev.max(snap.rev);
        // Để khi hoàn tác, lần kiểm đầu tiên thấy được file có khác bản trong editor hay không.
        b.p.base = Some(Hash::of(&ours));
        b.p.attempted = None;
        self.set_state(i, NoteState::Deleted);
        let bytes = match disk {
            Some(d) if !unsaved => d,
            _ => ours,
        };
        Ok(Deleted { note, bytes })
    }

    /// Tên chưa ai dùng cho note mới trong thư mục con `dir` (rỗng: ngay trong thư mục project), tính cả note đang mở
    /// mà chưa có file.
    pub(super) fn free_name(&self, project_dir: &Path, dir: &Path, title: &str) -> Result<PathBuf> {
        let stem = names::sanitize(title).ok_or(NoteError::BadName)?;
        self.ensure_dir(project_dir, dir)?;
        let at = project_dir.join(dir);
        let want = at.join(format!("{stem}.md"));
        for path in names::candidates(&want, 1) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let rel = dir.join(&*name);
            if !self.is_open(project_dir, &rel) && !names::taken(&*self.fs, &at, &name)? {
                return Ok(rel);
            }
        }
        Err(NoteError::NameTaken)
    }

    /// Hoàn tác xóa. Không đè: tên đã có thì thêm số.
    pub(super) fn undelete(&mut self, d: &Deleted, now: Duration) -> Result<PathBuf> {
        // Thư mục chứa nó có thể đã bị gỡ sau đó
        if let Some(dir) = d.note.rel_path.parent() {
            self.ensure_dir(&d.note.project_dir, dir)?;
        }
        let got = self.put_new(&d.note, &d.note.path(), 1, &d.bytes)?;
        if let Some(i) = self.find(d.note.id)
            && self.bufs[i].p.state == NoteState::Deleted
        {
            self.moved_to(i, &got);
            self.set_state(i, NoteState::Ok);
            self.check_clean(i, now);
        }
        Ok(got
            .strip_prefix(&d.note.project_dir)
            .map(Path::to_path_buf)
            .unwrap_or(got))
    }

    pub(super) fn drop_other(&self, path: &Path) {
        self.drop_aux(path, &path.with_extension("json"));
    }

    /// Chèn khối trích dẫn vào cuối note không có editor.
    pub(super) fn append(
        &mut self,
        note: &NoteRef,
        block: &str,
        now: Duration,
    ) -> Result<Inserted> {
        let i = self.ensure(note, now)?;
        if self.bufs[i].has_editor() {
            return Ok(Inserted::UseEditor);
        }
        let snap = self.bufs[i].sync();
        let old = snap.text.trim_end_matches('\n');
        let sep = if old.is_empty() { "" } else { "\n\n" };
        let text = format!("{old}{sep}{}\n\n", block.trim_matches('\n'));
        self.bufs[i].shared.latest.store(Arc::new(Snapshot {
            rev: snap.rev + 1,
            text: text.into(),
            base: snap.base.clone(),
        }));
        let _ = self.drafts_tx.send(DraftMsg::Wake);
        self.save(i, now);
        self.settle(i);
        Ok(Inserted::Written)
    }

    /// "Lưu nơi khác". Không đè file có sẵn.
    pub(super) fn save_as(&mut self, id: NoteId, path: &Path) -> Result<()> {
        let i = self.find(id).ok_or(NoteError::NotOpen)?;
        let snap = self.bufs[i].sync();
        let bytes = self.bufs[i].encode(&snap);
        self.fs.write_new(path, &bytes)?;
        if let Some(dir) = path.parent() {
            self.fs.sync_dir(dir)?;
        }
        self.bufs[i]
            .shared
            .elsewhere_rev
            .fetch_max(snap.rev, Ordering::AcqRel);
        Ok(())
    }
}

/// Đường dẫn trong nháp có trỏ tới note này không.
pub(super) fn same_note(a: &Path, b: &Path) -> bool {
    // Trên Windows, đường dẫn đọc từ kho ngăn bằng `/` còn đường dẫn vừa ghép ngăn bằng `\`
    let mut parts = [a, b].map(|p| {
        p.components()
            .map(|c| names::path_key(&c.as_os_str().to_string_lossy()))
    });
    let [a, b] = &mut parts;
    a.eq(b)
}
