//! Hai luồng `io-notes`, `io-drafts` và phần giao diện được dùng.
//!
//! Luồng giao diện: [`NoteEditor::edit`] và [`NoteEditor::accept_reload`] không bao giờ chờ. Mọi hàm
//! khác trả về [`Reply`], chờ được bằng `recv_async` hoặc, ngoài luồng giao diện, bằng [`wait`].

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use flume::RecvTimeoutError;

use super::drafts::{self, DraftEngine, DraftInfo, DraftMsg};
use super::engine::{Choice, Deleted, DraftChoice, Engine, Inserted, NoteEvent, NoteRef, Offer};
use super::fs::{NoteFs, Trash};
use super::shared::{Base, NoteId, NoteState, Registry, Shared, Snapshot};
use super::watch::{self, ProjectWatch};
use super::{NoteError, Result, Timing};

pub type Reply<T> = flume::Receiver<Result<T>>;

/// Chờ một [`Reply`]. Luồng sập giữa lệnh thì trả `Interrupted`.
pub fn wait<T>(r: Reply<T>) -> Result<T> {
    r.recv().unwrap_or(Err(NoteError::Interrupted))
}

pub struct Config {
    pub fs: Arc<dyn NoteFs>,
    pub trash: Arc<dyn Trash>,
    /// `<data_dir>/drafts`, phải có sẵn.
    pub drafts_dir: PathBuf,
    pub timing: Timing,
}

/// Chữ của một note đang nằm ở đâu, khi đóng.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Durability {
    File,
    Draft,
    /// Người dùng đã "Lưu nơi khác" hoặc tự chọn bỏ.
    Elsewhere,
    /// Chưa ở đâu trên đĩa: không được đóng.
    Nowhere,
}

type Cmd = Box<dyn FnOnce(&mut Engine, Duration) + Send>;

enum NoteMsg {
    Wake,
    Run(Cmd),
    /// Watcher báo thư mục này có thay đổi.
    Disk(PathBuf),
    Stop,
}

pub struct NoteService {
    notes: flume::Sender<NoteMsg>,
    drafts: flume::Sender<DraftMsg>,
    registry: Registry,
    fs: Arc<dyn NoteFs>,
    drafts_dir: PathBuf,
    timing: Timing,
    threads: Vec<JoinHandle<()>>,
}

/// Đầu của editor. Mỗi note có tối đa một; hai tab cùng note dùng chung nó.
pub struct NoteEditor {
    note: NoteId,
    token: u64,
    shared: Arc<Shared>,
    notes: flume::Sender<NoteMsg>,
    drafts: flume::Sender<DraftMsg>,
}

impl NoteEditor {
    pub fn note(&self) -> NoteId {
        self.note
    }

    pub fn rev(&self) -> u64 {
        self.shared.latest.load().rev
    }

    /// Gọi sau **mỗi** lần sửa, với toàn bộ nội dung, gồm cả phần bộ gõ đang ghép.
    pub fn edit(&mut self, text: impl Into<Arc<str>>) {
        let old = self.shared.latest.load_full();
        self.shared.latest.store(Arc::new(Snapshot {
            rev: old.rev + 1,
            text: text.into(),
            base: old.base.clone(),
        }));
        self.wake();
    }

    /// Nhận bản nạp lại. `false`: người dùng đã gõ thêm sau khi file được đọc, editor phải giữ chữ
    /// đang có; lần lưu tới sẽ thành xung đột và hỏi. Không gọi [`Self::edit`] cho lần thay chữ này.
    #[must_use]
    pub fn accept_reload(&mut self, offer: &Offer) -> bool {
        let old = self.shared.latest.load_full();
        if offer.buffer != self.shared.uuid || old.rev != offer.at_rev {
            return false;
        }
        let rev = old.rev + 1;
        self.shared.latest.store(Arc::new(Snapshot {
            rev,
            text: offer.text.clone(),
            base: Arc::new(Base {
                generation: old.base.generation + 1,
                hash: Some(offer.hash),
                format: offer.format.clone(),
                text: offer.text.clone(),
                clean_rev: rev,
            }),
        }));
        self.wake();
        true
    }

    pub fn text(&self) -> Arc<str> {
        self.shared.latest.load().text.clone()
    }

    pub fn state(&self) -> NoteState {
        self.shared.persist.load().state
    }

    /// Lý do chữ chưa nằm ở đâu trên đĩa, kể cả nháp.
    pub fn draft_error(&self) -> Option<Arc<String>> {
        self.shared.draft_error.load_full()
    }

    /// Mọi chữ đang có trong editor đã nằm trong file.
    pub fn in_file(&self) -> bool {
        self.shared.in_file()
    }

    /// Người dùng tự chọn bỏ chữ chưa lưu được, để đóng app.
    pub fn give_up(&self) {
        self.shared
            .elsewhere_rev
            .fetch_max(self.rev(), Ordering::AcqRel);
    }

    fn wake(&self) {
        let _ = self.notes.send(NoteMsg::Wake);
        let _ = self.drafts.send(DraftMsg::Wake);
    }
}

impl Drop for NoteEditor {
    /// Đóng tab. Việc ghi thuộc về `io-notes`, nên bỏ editor không làm mất gì.
    fn drop(&mut self) {
        self.shared.release_editor(self.token);
        let id = self.note;
        let _ = self
            .notes
            .send(NoteMsg::Run(Box::new(move |e, now| e.close(id, now))));
    }
}

pub struct OpenNote {
    pub editor: NoteEditor,
    pub text: Arc<str>,
    /// Nháp còn treo của note này, để hỏi "Có bản chưa lưu của …".
    pub drafts: Vec<DraftInfo>,
}

fn next_msg<T>(rx: &flume::Receiver<T>, start: Instant, due: Option<Duration>) -> Option<T> {
    match due {
        None => rx.recv().ok(),
        Some(t) => match rx.recv_deadline(start + t) {
            Ok(msg) => Some(msg),
            Err(RecvTimeoutError::Timeout) => None,
            // Không còn ai gửi mà vẫn còn chữ chờ ghi lại: chờ tới hạn, đừng quay vòng chiếm hết một nhân CPU
            Err(RecvTimeoutError::Disconnected) => {
                thread::sleep((start + t).saturating_duration_since(Instant::now()));
                None
            }
        },
    }
}

#[test]
fn waits_for_the_due_time_when_nobody_can_send() {
    let (tx, rx) = flume::unbounded::<()>();
    drop(tx);
    let start = Instant::now();
    let due = Duration::from_millis(60);
    assert!(next_msg(&rx, start, Some(due)).is_none());
    assert!(start.elapsed() >= due);
}

/// Chạy `body` cho tới khi nó tự dừng; sập thì báo rồi chạy lại từ trạng thái trong `registry`.
fn guarded(
    name: &str,
    events: flume::Sender<NoteEvent>,
    mut body: impl FnMut() + Send + 'static,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            while catch_unwind(AssertUnwindSafe(&mut body)).is_err() {
                let _ = events.send(NoteEvent::Restarted);
                thread::sleep(Duration::from_millis(50));
            }
        })
        .expect("không tạo được luồng")
}

impl NoteService {
    pub fn start(cfg: Config) -> (Self, flume::Receiver<NoteEvent>) {
        let (ev_tx, ev_rx) = flume::unbounded();
        let (notes_tx, notes_rx) = flume::unbounded::<NoteMsg>();
        let (drafts_tx, drafts_rx) = flume::unbounded::<DraftMsg>();
        let registry = Registry::default();
        let start = Instant::now();
        let Config {
            fs,
            trash,
            drafts_dir,
            timing,
        } = cfg;

        let io_notes = {
            let (fs, dir, reg, dtx, ev) = (
                fs.clone(),
                drafts_dir.clone(),
                registry.clone(),
                drafts_tx.clone(),
                ev_tx.clone(),
            );
            guarded("io-notes", ev_tx.clone(), move || {
                let mut e = Engine::new(
                    fs.clone(),
                    trash.clone(),
                    dir.clone(),
                    timing,
                    reg.clone(),
                    ev.clone(),
                    dtx.clone(),
                    start.elapsed(),
                );
                // Hạn xử lý và các thư mục vừa có thay đổi. Tính từ sự kiện đầu, để một app ghi liên
                // tục không đẩy lùi việc kiểm mãi.
                let mut changed: Option<(Duration, Vec<PathBuf>)> = None;
                loop {
                    let now = start.elapsed();
                    if let Some((_, dirs)) = changed.take_if(|c| c.0 <= now) {
                        e.external_change(now);
                        for project_dir in dirs {
                            let _ = ev.send(NoteEvent::Folder { project_dir });
                        }
                    }
                    let due = [e.poll(start.elapsed()), changed.as_ref().map(|c| c.0)]
                        .into_iter()
                        .flatten()
                        .min();
                    let mut msg = next_msg(&notes_rx, start, due);
                    if msg.is_none() && due.is_none() {
                        return;
                    }
                    while let Some(m) = msg {
                        match m {
                            NoteMsg::Wake => {}
                            NoteMsg::Run(f) => f(&mut e, start.elapsed()),
                            NoteMsg::Disk(dir) => {
                                let at = start.elapsed() + timing.watch_merge;
                                let (_, dirs) = changed.get_or_insert((at, vec![]));
                                if !dirs.contains(&dir) {
                                    dirs.push(dir);
                                }
                            }
                            NoteMsg::Stop => return,
                        }
                        msg = notes_rx.try_recv().ok();
                    }
                }
            })
        };
        let io_drafts = {
            let (fs, dir, reg) = (fs.clone(), drafts_dir.clone(), registry.clone());
            guarded("io-drafts", ev_tx.clone(), move || {
                let mut e =
                    DraftEngine::new(fs.clone(), dir.clone(), timing, reg.clone(), ev_tx.clone());
                loop {
                    let due = e.poll(start.elapsed(), false);
                    let mut msg = next_msg(&drafts_rx, start, due);
                    if msg.is_none() && due.is_none() {
                        return;
                    }
                    let mut waiting = vec![];
                    while let Some(m) = msg {
                        match m {
                            DraftMsg::Wake | DraftMsg::Detach => {}
                            DraftMsg::Attach(s) => e.attach(s),
                            DraftMsg::Forget(id) => e.forget(id),
                            DraftMsg::Flush(tx) => waiting.push(tx),
                            DraftMsg::Stop => return,
                        }
                        msg = drafts_rx.try_recv().ok();
                    }
                    if !waiting.is_empty() {
                        e.poll(start.elapsed(), true);
                        for tx in waiting {
                            let _ = tx.send(());
                        }
                    }
                }
            })
        };
        let me = Self {
            notes: notes_tx,
            drafts: drafts_tx,
            registry,
            fs,
            drafts_dir,
            timing,
            threads: vec![io_notes, io_drafts],
        };
        (me, ev_rx)
    }

    fn run<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Engine, Duration) -> Result<T> + Send + 'static,
    ) -> Reply<T> {
        let (tx, rx) = flume::bounded(1);
        let _ = self.notes.send(NoteMsg::Run(Box::new(move |e, now| {
            let _ = tx.send(f(e, now));
        })));
        rx
    }

    /// Bỏ [`Reply`] giữa chừng cũng được: `NoteEditor` nằm trong đó tự đóng note.
    pub fn open(&self, note: NoteRef) -> Reply<OpenNote> {
        let (notes, drafts) = (self.notes.clone(), self.drafts.clone());
        self.run(move |e, now| {
            let id = note.id;
            let o = e.open(note, now)?;
            Ok(OpenNote {
                editor: NoteEditor {
                    note: id,
                    token: o.token,
                    shared: o.shared,
                    notes,
                    drafts,
                },
                text: o.text,
                drafts: o.drafts,
            })
        })
    }

    /// Gọi khi mở project: xử lý file phụ còn sót rồi trả về mọi nháp cần hỏi, kể cả của note đã gỡ.
    pub fn open_project(&self, dir: PathBuf, uuid: String) -> Reply<Vec<DraftInfo>> {
        self.run(move |e, _| {
            e.recover_project(&dir, &uuid)?;
            e.pending_drafts(&uuid)
        })
    }

    /// Mọi nháp trên máy và các file nháp không đọc được, không cần DB.
    pub fn all_drafts(&self) -> Reply<(Vec<DraftInfo>, Vec<PathBuf>)> {
        self.run(|e, _| Ok(drafts::list(&*e.fs, &e.drafts_dir)?))
    }

    /// Tên cho note mới trong thư mục con `dir`. Thư mục chưa có thì được tạo.
    pub fn free_name(&self, project_dir: PathBuf, dir: PathBuf, title: String) -> Reply<PathBuf> {
        self.run(move |e, _| e.free_name(&project_dir, &dir, &title))
    }

    /// Dời note vào thư mục con `to` (rỗng: ra ngoài). Trả về đường dẫn mới, tính từ thư mục project.
    pub fn move_note(&self, note: NoteRef, to: PathBuf) -> Reply<PathBuf> {
        self.run(move |e, now| e.move_note(&note, &to, now))
    }

    /// App khác vừa dời file của note từ `was` tới `note.rel_path`: editor đang mở nó, nếu có, ghi tiếp vào chỗ mới, và
    /// nháp còn lại đi theo.
    pub fn follow(&self, note: NoteRef, was: PathBuf) -> Reply<()> {
        self.run(move |e, now| e.follow(&note, &was, now))
    }

    /// Tạo thư mục con, có sẵn rồi thì thôi.
    pub fn new_dir(&self, project_dir: PathBuf, rel: PathBuf) -> Reply<()> {
        self.run(move |e, _| e.ensure_dir(&project_dir, &rel))
    }

    /// Đổi tên hoặc dời cả thư mục, kéo theo note đang mở bên trong.
    pub fn rename_dir(
        &self,
        project_dir: PathBuf,
        project_uuid: String,
        from: PathBuf,
        to: PathBuf,
    ) -> Reply<()> {
        self.run(move |e, now| e.rename_dir(&project_dir, &project_uuid, &from, &to, now))
    }

    /// Xóa thư mục nếu trống. `false`: còn file khác bên trong nên vẫn để đó.
    pub fn drop_dir(&self, project_dir: PathBuf, rel: PathBuf) -> Reply<bool> {
        self.run(move |e, _| e.drop_dir(&project_dir, &rel))
    }

    pub fn rename(&self, note: NoteRef, title: String) -> Reply<PathBuf> {
        self.run(move |e, now| e.rename(&note, &title, now))
    }

    pub fn delete(&self, note: NoteRef) -> Reply<Deleted> {
        self.run(move |e, now| e.delete(&note, now))
    }

    pub fn undelete(&self, d: Deleted) -> Reply<PathBuf> {
        self.run(move |e, now| e.undelete(&d, now))
    }

    pub fn append(&self, note: NoteRef, block: String) -> Reply<Inserted> {
        self.run(move |e, now| e.append(&note, &block, now))
    }

    /// Bản của app khác khi đang `Conflict`: đúng bản mà [`Choice::KeepOther`] sẽ lấy.
    pub fn other(&self, id: NoteId) -> Reply<Arc<str>> {
        self.run(move |e, _| e.other(id))
    }

    pub fn resolve(&self, id: NoteId, choice: Choice) -> Reply<()> {
        self.run(move |e, now| e.resolve(id, choice, now))
    }

    pub fn resolve_draft(&self, note: NoteRef, d: DraftInfo, choice: DraftChoice) -> Reply<()> {
        self.run(move |e, now| e.resolve_draft(&note, &d, choice, now))
    }

    pub fn save_as(&self, id: NoteId, path: PathBuf) -> Reply<()> {
        self.run(move |e, _| e.save_as(id, &path))
    }

    /// Theo dõi thư mục project cho tới khi bỏ giá trị trả về. Hàm này đi hết các thư mục con, nên
    /// gọi ngoài luồng giao diện. Lỗi (ổ mạng, hết hạn mức inotify) thì app vẫn an toàn vì mỗi lần
    /// ghi đều đọc lại file trước; chỉ không tự nạp lại cho tới khi [`Self::check_disk`].
    pub fn watch(&self, project_dir: &Path) -> notify::Result<ProjectWatch> {
        let (tx, dir) = (self.notes.clone(), project_dir.to_path_buf());
        watch::start(project_dir, move || {
            let _ = tx.send(NoteMsg::Disk(dir.clone()));
        })
    }

    /// "Thử lại", và khi cửa sổ lấy focus.
    pub fn check_disk(&self) -> Reply<()> {
        self.run(|e, now| {
            e.external_change(now);
            Ok(())
        })
    }

    /// Đưa mọi chữ chưa lưu xuống đĩa và chờ: file trước, quá hạn thì nháp. Đây là chỗ duy nhất luồng
    /// giao diện được chờ đĩa, và chỉ lúc thoát app. Lấy bản chụp cuối (gồm phần đang ghép dấu)
    /// trước khi gọi. Còn `Nowhere` thì không được thoát.
    pub fn flush(&self) -> Vec<(NoteId, Durability)> {
        let done = self.run(|e, now| {
            for i in 0..e.bufs.len() {
                e.save(i, now);
            }
            Ok(())
        });
        let _ = done.recv_timeout(self.timing.flush_wait);
        let list = self.registry.all();
        if list.iter().any(|s| !s.in_file()) {
            let (tx, rx) = flume::bounded(1);
            let _ = self.drafts.send(DraftMsg::Flush(tx));
            let _ = rx.recv_timeout(self.timing.flush_wait);
        }
        // Bản đã đóng mà chữ đã vào file thì không còn gì để nói; nó chỉ đang chờ `io-drafts` gỡ khỏi danh sách
        let done = |s: &Shared| s.closed.load(Ordering::Acquire) && s.in_file();
        list.iter()
            .filter(|s| !done(s))
            .map(|s| {
                let rev = s.latest.load().rev;
                let at = if s.in_file() {
                    Durability::File
                } else if s.in_draft() {
                    Durability::Draft
                } else if s.elsewhere_rev.load(Ordering::Acquire) >= rev {
                    Durability::Elsewhere
                } else {
                    Durability::Nowhere
                };
                (s.persist.load().note.id, at)
            })
            .collect()
    }

    /// Panic ở bất kì luồng nào cũng ghi ngay chữ chưa lưu ra nháp. Gọi một lần lúc khởi động.
    pub fn install_panic_hook(&self) {
        let (reg, fs, dir) = (
            self.registry.clone(),
            self.fs.clone(),
            self.drafts_dir.clone(),
        );
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            reg.emergency_dump(&*fs, &dir);
            before(info);
        }));
    }

    /// Dừng hai luồng sau khi [`Self::flush`] đã xong. Luồng đang treo thì bỏ mặc.
    pub fn stop(mut self) {
        let _ = self.notes.send(NoteMsg::Stop);
        let _ = self.drafts.send(DraftMsg::Stop);
        let end = Instant::now() + self.timing.flush_wait;
        for t in self.threads.drain(..) {
            while !t.is_finished() && Instant::now() < end {
                thread::sleep(Duration::from_millis(5));
            }
            if t.is_finished() {
                let _ = t.join();
            }
        }
    }

    #[cfg(test)]
    pub(super) fn crash_io_notes(&self) -> Result<()> {
        wait(self.run(|_, _| panic!("test làm sập io-notes")))
    }

    /// Như panic hook, lúc luồng khác đang giữ danh sách note thêm `busy` nữa.
    #[cfg(test)]
    pub(super) fn dump_while_busy(&self, busy: Duration) {
        self.registry.hold(busy, || {
            self.registry.emergency_dump(&*self.fs, &self.drafts_dir);
        });
    }

    pub fn drafts_dir(&self) -> &Path {
        &self.drafts_dir
    }
}
