//! Chạy ngẫu nhiên hàng nghìn chuỗi: gõ, app khác ghi hoặc dời file, ổ lỗi, đổi tên, xóa, chọn bản,
//! giết app giữa hai bước đĩa bất kì. Mỗi chữ là một mã riêng, nên hỏi được thẳng: mã này còn ở đâu
//! trên đĩa không?
//!
//! Chạy lâu hơn: `ZBOOK_SIM_SEEDS=20000 cargo test -p zbook-store --release sim`.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::drafts::{DraftEngine, DraftInfo, DraftMsg};
use super::engine::{Choice, DraftChoice, Engine, NoteEvent, NoteRef, Offer};
use super::fs::Trash;
use super::shared::{Base, NoteId, NoteState, Registry, Shared, Snapshot};
use super::test_fs::TestFs;
use super::trash_bin::DirTrash;
use super::{Timing, names};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 33) % n
    }
}

/// Thùng rác cũng chết cùng tiến trình.
struct SimTrash(DirTrash, Arc<TestFs>);
impl Trash for SimTrash {
    fn trash_file(&self, p: &Path) -> io::Result<()> {
        use super::fs::NoteFs;
        self.1.file_id(p)?;
        self.0.trash_file(p)
    }
    fn trash_bytes(&self, n: &str, b: &[u8]) -> io::Result<()> {
        use super::fs::NoteFs;
        self.1.sync_dir(&self.0.dir)?;
        self.0.trash_bytes(n, b)
    }
}

struct Live {
    fs: Arc<TestFs>,
    engine: Engine,
    drafts: DraftEngine,
    drafts_rx: flume::Receiver<DraftMsg>,
    events: flume::Receiver<NoteEvent>,
}

struct World {
    root: tempfile::TempDir,
    rng: Rng,
    now: Duration,
    live: Live,
    note: NoteRef,
    editor: Option<Arc<Shared>>,
    offer: Option<Arc<Offer>>,
    pending: Vec<DraftInfo>,
    /// Mã -> lúc nó phải nằm trên đĩa.
    tokens: Arc<Mutex<BTreeMap<String, Duration>>>,
    next_token: u32,
    log: Vec<String>,
    no_exchange: bool,
    /// `now` cho các hàm chèn vào giữa bước đĩa, tính bằng mili giây.
    clock: Arc<AtomicU64>,
}

fn start(root: &Path, now: Duration, no_exchange: bool) -> Live {
    let fs = Arc::new(TestFs::new());
    fs.no_exchange.store(no_exchange, Ordering::SeqCst);
    let registry = Registry::default();
    let (ev_tx, events) = flume::unbounded();
    let (dtx, drafts_rx) = flume::unbounded();
    let trash = Arc::new(SimTrash(
        DirTrash {
            dir: root.join("trash"),
        },
        fs.clone(),
    ));
    let dir = root.join("drafts");
    Live {
        engine: Engine::new(
            fs.clone(),
            trash,
            dir.clone(),
            Timing::default(),
            registry.clone(),
            ev_tx.clone(),
            dtx,
            now,
        ),
        drafts: DraftEngine::new(fs.clone(), dir, Timing::default(), registry, ev_tx),
        drafts_rx,
        events,
        fs,
    }
}

fn collect(dir: &Path, out: &mut String) {
    let Ok(items) = std::fs::read_dir(dir) else {
        return;
    };
    for e in items.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(&p, out);
        } else if let Ok(b) = std::fs::read(&p) {
            out.push_str(&String::from_utf8_lossy(&b));
            out.push('\n');
        }
    }
}

impl World {
    fn new(seed: u64) -> Self {
        let root = tempfile::tempdir().unwrap();
        for d in ["project", "drafts", "trash", "away"] {
            std::fs::create_dir(root.path().join(d)).unwrap();
        }
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        for _ in 0..4 {
            rng.next();
        }
        let no_exchange = rng.below(3) == 0;
        let live = start(root.path(), Duration::ZERO, no_exchange);
        let note = NoteRef {
            id: NoteId(1),
            project_uuid: "p".into(),
            project_dir: root.path().join("project"),
            rel_path: "a.md".into(),
            fresh: true,
        };
        Self {
            root,
            rng,
            now: Duration::from_secs(1),
            live,
            note,
            editor: None,
            offer: None,
            pending: vec![],
            tokens: Arc::default(),
            next_token: 0,
            log: vec![],
            no_exchange,
            clock: Arc::default(),
        }
    }

    fn token(&mut self, kind: char, due: Duration) -> String {
        self.next_token += 1;
        let t = format!("{kind}{}.", self.next_token);
        self.tokens.lock().unwrap().insert(t.clone(), due);
        t
    }

    fn pump(&mut self) {
        while let Ok(m) = self.live.drafts_rx.try_recv() {
            match m {
                DraftMsg::Attach(s) => self.live.drafts.attach(s),
                DraftMsg::Forget(u) => self.live.drafts.forget(u),
                _ => {}
            }
        }
        while let Ok(e) = self.live.events.try_recv() {
            match e {
                NoteEvent::Reload { offer, .. } => self.offer = Some(offer),
                NoteEvent::Renamed { rel_path, .. } => self.note.rel_path = rel_path,
                _ => {}
            }
        }
    }

    /// Cho hai luồng chạy tới `until`, đúng hẹn của chúng.
    fn run_until(&mut self, until: Duration) {
        let rev = |w: &Self| w.editor.as_ref().map(|s| s.latest.load().rev);
        for _ in 0..500 {
            self.tick();
            let before = rev(self);
            let a = self.live.engine.poll(self.now);
            self.pump();
            let b = self.live.drafts.poll(self.now, false);
            self.pump();
            if rev(self) != before {
                continue; // gõ ngay trong lúc chạy: ở bản thật, `edit` đánh thức cả hai luồng
            }
            let next = [a, b].into_iter().flatten().min().unwrap_or(until);
            if next >= until {
                break;
            }
            self.now = self.now.max(next);
        }
        self.now = until;
    }

    fn tick(&self) {
        let ms = self.now.as_millis() as u64;
        self.clock.store(ms, Ordering::SeqCst);
    }

    fn dead(&self) -> bool {
        self.live.fs.dead.load(Ordering::SeqCst)
    }

    fn check(&self, seed: u64, slack: Duration) {
        let mut all = String::new();
        collect(self.root.path(), &mut all);
        for (t, due) in self.tokens.lock().unwrap().iter() {
            assert!(
                *due + slack > self.now || all.contains(t.as_str()),
                "seed {seed}: mất chữ {t:?} lúc {:?} (hạn {due:?})\n{}",
                self.now,
                self.log.join("\n")
            );
        }
    }

    fn open(&mut self) {
        let r = self.live.engine.open(self.note.clone(), self.now);
        self.pump();
        if let Ok(o) = r {
            self.editor = Some(o.shared.clone());
            self.pending = o.drafts;
        } else if !self.dead() {
            // File đã bị dời: như người dùng tạo lại note cùng tên.
            self.note.fresh = true;
        }
        self.offer = None;
    }

    fn edit(&mut self, s: &Arc<Shared>, text: String) {
        let old = s.latest.load_full();
        s.latest.store(Arc::new(Snapshot {
            rev: old.rev + 1,
            text: text.into(),
            base: old.base.clone(),
        }));
    }

    fn accept(&mut self) {
        let (Some(s), Some(o)) = (self.editor.clone(), self.offer.take()) else {
            return;
        };
        let old = s.latest.load_full();
        if old.rev != o.at_rev {
            return;
        }
        s.latest.store(Arc::new(Snapshot {
            rev: old.rev + 1,
            text: o.text.clone(),
            base: Arc::new(Base {
                generation: old.base.generation + 1,
                hash: Some(o.hash),
                format: o.format.clone(),
                text: o.text.clone(),
                clean_rev: old.rev + 1,
            }),
        }));
    }

    fn external(&mut self) -> impl FnOnce() + Send + 'static {
        self.next_token += 1;
        let t = format!("x{}.", self.next_token);
        let tokens = self.tokens.clone();
        // Chỉ tính là đã ghi nếu file có ở đó lúc ghi; không thì viết sang chỗ khác.
        let path = self.note.path();
        let away = self.root.path().join("away").join(&t);
        let atomic = self.rng.below(2) == 0;
        move || {
            let Ok(mut b) = std::fs::read(&path) else {
                std::fs::write(away, t).unwrap();
                return;
            };
            b.extend_from_slice(t.as_bytes());
            tokens.lock().unwrap().insert(t, Duration::ZERO);
            if atomic {
                let tmp = path.with_extension("ext");
                std::fs::write(&tmp, b).unwrap();
                std::fs::rename(tmp, path).unwrap();
            } else {
                std::fs::write(path, b).unwrap();
            }
        }
    }

    fn step(&mut self) {
        self.tick();
        let k = self.rng.below(100);
        self.log.push(format!(
            "{:?} op {k} state {:?} rel {:?}",
            self.now,
            self.editor.as_ref().map(|s| s.persist.load().state),
            self.note.rel_path
        ));
        match k {
            0..=39 => {
                if self.editor.is_none() {
                    self.open();
                }
                let Some(s) = self.editor.clone() else { return };
                if s.persist.load().state == NoteState::Deleted {
                    return;
                }
                let t = self.token('u', self.now + Duration::from_secs(2));
                let mut text = s.latest.load().text.to_string();
                text.push_str(&t);
                if self.rng.below(6) == 0 {
                    text.push('\n');
                }
                self.edit(&s, text);
            }
            40..=49 => self.external()(),
            // Người dùng gõ đúng lúc một lệnh đang đọc hoặc ghi đĩa.
            50..=52 if self.editor.is_some() => {
                let Some(s) = self.editor.clone() else { return };
                self.next_token += 1;
                let (t, clock) = (format!("v{}.", self.next_token), self.clock.clone());
                let tokens = self.tokens.clone();
                let at = self.live.fs.steps.load(Ordering::SeqCst) + self.rng.below(14);
                self.live.fs.before_step(at, move || {
                    if s.closed.load(Ordering::SeqCst) || s.editor.load(Ordering::SeqCst) == 0 {
                        return;
                    }
                    let old = s.latest.load_full();
                    let due = Duration::from_millis(clock.load(Ordering::SeqCst) + 2001);
                    tokens.lock().unwrap().insert(t.clone(), due);
                    s.latest.store(Arc::new(Snapshot {
                        rev: old.rev + 1,
                        text: format!("{}{t}", old.text).into(),
                        base: old.base.clone(),
                    }));
                });
            }
            50..=57 => {
                let f = self.external();
                let at = self.live.fs.steps.load(Ordering::SeqCst) + self.rng.below(14);
                self.live.fs.before_step(at, f);
            }
            58..=60 => {
                let to = self
                    .root
                    .path()
                    .join("project")
                    .join(format!("m{}.md", self.log.len()));
                let _ = std::fs::rename(self.note.path(), to);
            }
            61..=62 => {
                let to = self
                    .root
                    .path()
                    .join("away")
                    .join(format!("d{}", self.log.len()));
                let _ = std::fs::rename(self.note.path(), to);
            }
            63..=70 => self.accept(),
            71..=74 => self.live.engine.external_change(self.now),
            75..=79 => {
                if let Some(s) = self.editor.take() {
                    s.editor.store(0, Ordering::SeqCst);
                    self.live.engine.close(self.note.id, self.now);
                }
            }
            80..=84 => {
                let c = [Choice::KeepBoth, Choice::KeepMine, Choice::KeepOther]
                    [self.rng.below(3) as usize];
                let _ = self.live.engine.resolve(self.note.id, c, self.now);
            }
            85..=88 => {
                if let Some(d) = self.pending.pop() {
                    let c = [
                        DraftChoice::Restore,
                        DraftChoice::KeepBoth,
                        DraftChoice::UseOther,
                        DraftChoice::Discard,
                    ][self.rng.below(4) as usize];
                    let _ = self
                        .live
                        .engine
                        .resolve_draft(&self.note.clone(), &d, c, self.now);
                }
            }
            89..=90 => {
                let title = ["a", "A", "b", "con", "Ghi chú"][self.rng.below(5) as usize];
                let _ = self.live.engine.rename(&self.note.clone(), title, self.now);
            }
            91 => {
                if let Ok(d) = self.live.engine.delete(&self.note.clone(), self.now) {
                    if let Some(s) = self.editor.take() {
                        s.editor.store(0, Ordering::SeqCst);
                        self.live.engine.close(self.note.id, self.now);
                    }
                    if self.rng.below(2) == 0 {
                        let _ = self.live.engine.undelete(&d, self.now);
                    }
                    self.note.fresh = true;
                }
            }
            92..=93 => {
                if self.editor.is_none() {
                    let t = self.token('q', self.now + Duration::from_secs(2));
                    let r = self.live.engine.append(&self.note.clone(), &t, self.now);
                    if r.is_err() {
                        self.tokens.lock().unwrap().remove(&t);
                    }
                }
            }
            94..=96 => {
                let project = self.root.path().join("project");
                let kind = [
                    io::ErrorKind::PermissionDenied,
                    io::ErrorKind::StorageFull,
                    io::ErrorKind::NotFound,
                ][self.rng.below(3) as usize];
                let all = self.rng.below(2) == 0;
                self.live.fs.fail_when(move |op, p| {
                    (p.starts_with(&project) && (all || op != "read")).then(|| kind.into())
                });
            }
            _ => self.live.fs.heal(),
        }
        self.pump();
    }

    fn restart(&mut self) {
        self.live = start(self.root.path(), self.now, self.no_exchange);
        self.editor = None;
        self.offer = None;
        // DB có thể chưa kịp ghi tên mới; khi đó note cũ thành "chưa có file".
        self.note.fresh = true;
        let (dir, uuid) = (self.note.project_dir.clone(), "p");
        let _ = self.live.engine.recover_project(&dir, uuid);
        self.pending = self.live.engine.pending_drafts(uuid).unwrap_or_default();
        self.pump();
    }
}

fn run(seed: u64) {
    let mut w = World::new(seed);
    for _life in 0..4 {
        let steps = 5 + w.rng.below(40);
        if w.rng.below(4) != 0 {
            let at = w.rng.below(steps * 14);
            w.live.fs.die_at.store(at, Ordering::SeqCst);
        }
        for _ in 0..steps {
            w.step();
            let dt = [0, 20, 150, 600, 1700, 6000][w.rng.below(6) as usize];
            let until = w.now + Duration::from_millis(dt);
            w.run_until(until);
            if w.dead() {
                break;
            }
            w.check(seed, Duration::ZERO);
        }
        // Chết ở đây, dù là giữa hai bước đĩa hay lúc đang rảnh.
        if w.dead() {
            // Đồng hồ mô phỏng chạy quá lúc chết: chỉ xét chữ đã tới hạn trước bước cuối.
            w.log.push("chết giữa chừng".into());
        }
        let at_death = w.now;
        w.now = w.now.saturating_sub(Duration::from_secs(6));
        w.check(seed, Duration::ZERO);
        w.now = at_death;
        w.restart();
        w.log.push(format!("mở lại, {} nháp", w.pending.len()));
        w.now = at_death.saturating_sub(Duration::from_secs(6));
        w.check(seed, Duration::ZERO);
        w.now = at_death;
        let now = w.now;
        // Chữ chưa tới hạn lúc chết có thể mất thật; chữ đã sống sót thì từ nay phải còn mãi.
        let mut all = String::new();
        collect(w.root.path(), &mut all);
        let mut tokens = w.tokens.lock().unwrap();
        tokens.retain(|t, _| all.contains(t.as_str()));
        for due in tokens.values_mut() {
            *due = (*due).min(now);
        }
    }
}

#[test]
fn khong_chuoi_su_kien_nao_lam_mat_chu() {
    let seeds: u64 = std::env::var("ZBOOK_SIM_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        // NTFS trên CI chậm hơn nhiều lần; 400 chuỗi mất gần 4 phút.
        .unwrap_or(if cfg!(windows) { 120 } else { 400 });
    let from: u64 = std::env::var("ZBOOK_SIM_FROM")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    let next = AtomicU64::new(from);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed >= from + seeds {
                        return;
                    }
                    run(seed);
                }
            });
        }
    });
    assert!(names::path_key("A") == "a");
}
