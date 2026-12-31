//! D1 đến D13 (`docs/07` mục 8.5), chạy bằng hai luồng thật và hệ file thật.
//!
//! Nhịp lưu rút còn 1/5 cho nhanh, nên "2 giây" ở tài liệu thành 400 ms ở đây.

use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::drafts::{DraftFile, DraftInfo, draft_path};
use super::fs::NoteFs;
use super::real_fs::RealFs;
use super::service::{Config, NoteEditor, NoteService, wait};
use super::test_fs::TestFs;
use super::trash_bin::DirTrash;
use super::{
    Choice, DraftChoice, Durability, Inserted, NoteError, NoteEvent, NoteId, NoteRef, NoteState,
    Timing,
};

const BOUND: Duration = Duration::from_millis(400);

fn fast() -> Timing {
    let t = Timing::default();
    Timing {
        idle: t.idle / 5,
        max_wait: t.max_wait / 5,
        draft_after: t.draft_after / 5,
        retry_fast: t.retry_fast / 5,
        retry_slow: Duration::from_millis(200),
        watch_merge: t.watch_merge / 5,
        flush_wait: t.flush_wait / 5,
    }
}

struct App {
    fs: Arc<TestFs>,
    s: NoteService,
    ev: flume::Receiver<NoteEvent>,
    root: PathBuf,
}

fn config(root: &Path, fs: Arc<dyn NoteFs>) -> Config {
    for d in ["project", "drafts", "trash"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    Config {
        fs,
        trash: Arc::new(DirTrash {
            dir: root.join("trash"),
        }),
        drafts_dir: root.join("drafts"),
        timing: fast(),
    }
}

fn note(root: &Path, id: i64, name: &str) -> NoteRef {
    NoteRef {
        id: NoteId(id),
        project_uuid: "p".into(),
        project_dir: root.join("project"),
        rel_path: name.into(),
        fresh: true,
    }
}

impl App {
    fn new(root: &Path) -> Self {
        let fs = Arc::new(TestFs::new());
        let (s, ev) = NoteService::start(config(root, fs.clone()));
        Self {
            fs,
            s,
            ev,
            root: root.to_path_buf(),
        }
    }

    fn open(&self, id: i64, name: &str) -> (NoteEditor, Vec<DraftInfo>) {
        let o = wait(self.s.open(note(&self.root, id, name))).unwrap();
        (o.editor, o.drafts)
    }

    fn pending(&self) -> Vec<DraftInfo> {
        wait(self.s.open_project(self.root.join("project"), "p".into())).unwrap()
    }

    fn kill(self) {
        self.fs.kill();
    }

    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.root.join("project").join(name)).unwrap_or_default()
    }

    fn external(&self, name: &str, text: &str) {
        std::fs::write(self.root.join("project").join(name), text).unwrap();
    }

    fn until(&self, what: &str, mut f: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !f() {
            assert!(Instant::now() < end, "chờ quá lâu: {what}");
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    fn saved(&self, name: &str, text: &str) {
        self.until("file nhận chữ", || self.file(name) == text);
        self.until("sạch", || {
            self.s.flush().iter().all(|(_, d)| *d == Durability::File)
        });
    }

    fn reload(&self) -> Arc<super::Offer> {
        loop {
            match self.ev.recv_timeout(Duration::from_secs(5)).unwrap() {
                NoteEvent::Reload { offer, .. } => return offer,
                _ => continue,
            }
        }
    }
}

fn everything(dir: &Path) -> String {
    let mut out = String::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out += &everything(&p);
        } else {
            out += &String::from_utf8_lossy(&std::fs::read(p).unwrap_or_default());
            out.push('\n');
        }
    }
    out
}

fn has(dir: &Path, text: &str) -> bool {
    everything(dir).contains(text)
}

/// Chờ `BOUND` cho chữ xuống đĩa. Máy Windows của CI có lúc mất vài trăm mili giây cho mỗi file, nên ở đó chờ
/// thêm tới khi thấy chữ: hạn là chuyện của ổ đĩa, còn chữ không tới nơi thì vẫn là lỗi.
fn landed(what: &str, on_disk: impl Fn() -> bool) {
    std::thread::sleep(BOUND);
    let end = Instant::now() + Duration::from_secs(if cfg!(windows) { 15 } else { 0 });
    while !on_disk() {
        assert!(Instant::now() < end, "chữ chưa xuống đĩa: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn storage_full() -> Option<io::Error> {
    Some(io::ErrorKind::StorageFull.into())
}

// ---- Tiến trình con cho D1, D12, D13 ----

/// Không phải test: là thân của tiến trình con, chỉ chạy khi có biến môi trường.
#[test]
fn child_process() {
    let Ok(root) = std::env::var("ZBOOK_CHILD_ROOT") else {
        return;
    };
    let mode = std::env::var("ZBOOK_CHILD_MODE").unwrap();
    let root = PathBuf::from(root);
    // D1 đo đúng nhịp và đúng hạn 2 giây của bản thật.
    let timing = Timing::default();
    let (s, _ev) = NoteService::start(Config {
        timing,
        ..config(&root, Arc::new(RealFs))
    });
    s.install_panic_hook();
    let o = wait(s.open(note(&root, 1, "Ghi chú mới.md"))).unwrap();
    let mut e = o.editor;
    let mut out = io::stdout().lock();
    writeln!(out, "\nbegin").unwrap();
    let mut text = o.text.to_string();
    for n in 0..100_000 {
        // Một dòng dài không xuống dòng, cũng là D13.
        text.push_str(&format!("t{n}."));
        e.edit(text.as_str());
        writeln!(out, "t{n}.").unwrap();
        out.flush().unwrap();
        if mode == "panic" && n == 20 {
            panic!("luồng giao diện sập");
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn spawn_child(root: &Path, mode: &str) -> std::process::Child {
    Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "notes::durability::child_process",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("ZBOOK_CHILD_ROOT", root)
        .env("ZBOOK_CHILD_MODE", mode)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

/// Giết sau khi gõ được `after`, trả về các mã đã gõ và tuổi của chúng lúc chết, mới nhất trước.
fn kill_after(root: &Path, after: Duration) -> Vec<(Duration, String)> {
    let mut child = spawn_child(root, "type");
    let out = child.stdout.take().unwrap();
    let (begin, begun) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        BufReader::new(out)
            .lines()
            .map_while(Result::ok)
            .inspect(|l| {
                if l == "begin" {
                    let _ = begin.send(());
                }
            })
            .map(|l| (Instant::now(), l))
            .collect::<Vec<_>>()
    });
    // Tính từ lúc bắt đầu gõ: máy chậm có khi mở tiến trình mất cả giây
    begun.recv().unwrap();
    std::thread::sleep(after);
    let killed = Instant::now();
    child.kill().unwrap();
    child.wait().unwrap();
    let lines = reader.join().unwrap();
    lines
        .into_iter()
        .rev()
        .filter(|(t, l)| l.starts_with('t') && l.ends_with('.') && *t < killed)
        .map(|(t, l)| (killed - t, l))
        .collect()
}

#[test]
fn d1_d13_giet_tien_trinh_50_lan_khi_dang_go() {
    let next = std::sync::atomic::AtomicU64::new(0);
    let ages = std::sync::Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..10 {
            s.spawn(|| {
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    if n >= 50 {
                        return;
                    }
                    let dir = tempfile::tempdir().unwrap();
                    // Rải đều, có lẻ, để rơi vào mọi chỗ của chu kì lưu 1,5 giây.
                    let typed =
                        kill_after(dir.path(), Duration::from_micros(2_400_000 + n * 37_377));
                    let app = App::new(dir.path());
                    let _ = app.pending();
                    let all = everything(dir.path());
                    let (age, last) = typed
                        .iter()
                        .find(|(_, t)| all.contains(t.as_str()))
                        .expect("không còn chữ nào");
                    assert!(
                        *age < Duration::from_secs(2),
                        "lần {n}: chữ mới nhất còn lại là {last}, gõ {age:?} trước lúc chết"
                    );
                    ages.lock().unwrap().push(*age);
                    let left = std::fs::read_dir(dir.path().join("project"))
                        .unwrap()
                        .flatten()
                        .filter(|e| e.file_name().to_string_lossy().starts_with(".~zbook-"))
                        .count();
                    assert_eq!(left, 0, "còn file phụ sau khi mở lại");
                }
            });
        }
    });
    let ages = ages.into_inner().unwrap();
    assert_eq!(ages.len(), 50);
    println!("mất nhiều nhất {:?} chữ cuối", ages.iter().max().unwrap());
}

// ---- D2 ----

#[test]
fn d2_file_bi_khoa_roi_nha_hoac_bi_giet() {
    for die in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        let (mut e, _) = app.open(1, "a.md");
        e.edit("một");
        app.saved("a.md", "một");
        app.fs.fail_when(|op, p| {
            (op == "rename" && p.ends_with("a.md")).then(|| io::ErrorKind::PermissionDenied.into())
        });
        e.edit("một hai");
        landed("nháp", || has(&dir.path().join("drafts"), "một hai"));
        app.until("báo chưa lưu được", || {
            e.state() == NoteState::Blocked
        });
        if die {
            app.kill();
            let app = App::new(dir.path());
            let (_e, d) = app.open(9, "a.md");
            assert_eq!(d.len(), 1);
            assert_eq!(d[0].file.text, "một hai");
        } else {
            app.fs.heal();
            app.saved("a.md", "một hai");
            app.until("nháp tự hết", || app.pending().is_empty());
            app.until("xóa file nháp", || {
                std::fs::read_dir(dir.path().join("drafts"))
                    .unwrap()
                    .count()
                    == 0
            });
        }
    }
}

// ---- D3 ----

#[test]
fn d3_app_khac_ghi_xen_vao_moi_buoc_cua_mot_lan_luu() {
    for no_exchange in [false, true] {
        for step in 0..14 {
            for die in [false, true] {
                let dir = tempfile::tempdir().unwrap();
                let app = App::new(dir.path());
                app.fs.no_exchange.store(no_exchange, Ordering::SeqCst);
                let (mut e, _) = app.open(1, "a.md");
                e.edit("gốc");
                app.saved("a.md", "gốc");
                let path = dir.path().join("project/a.md");
                let now = app.fs.steps.load(Ordering::SeqCst);
                // App khác đè lên bản đã lưu xong thì chính nó bỏ chữ đó, không phải Zbook.
                let after_save = Arc::new(std::sync::atomic::AtomicBool::new(false));
                let seen = after_save.clone();
                let ran = Arc::new(std::sync::atomic::AtomicBool::new(false));
                let done = ran.clone();
                app.fs.before_step(now + step, move || {
                    let there = std::fs::read_to_string(&path).unwrap_or_default();
                    seen.store(there == "bản của tôi", Ordering::SeqCst);
                    // Như Obsidian: ghi file mới rồi đổi tên đè lên.
                    let tmp = path.with_extension("obs");
                    std::fs::write(&tmp, "bản của app khác").unwrap();
                    std::fs::rename(tmp, path).unwrap();
                    done.store(true, Ordering::SeqCst);
                });
                e.edit("bản của tôi");
                let ctx = format!("bước {step}, đóng {die}, không tráo {no_exchange}");
                landed(&ctx, || {
                    let there = after_save.load(Ordering::SeqCst) || has(dir.path(), "bản của tôi");
                    // Một lần lưu luôn có đủ 10 bước đầu
                    there && (step >= 10 || ran.load(Ordering::SeqCst))
                });
                if die {
                    app.kill();
                } else {
                    drop(e);
                    app.s.flush();
                    app.s.stop();
                }
                // Lấy kết quả sau khi mở lại, vì đó là lúc dễ dọn nhầm nhất.
                let app = App::new(dir.path());
                let asked = app.pending();
                let mine = !after_save.load(Ordering::SeqCst);
                assert!(!mine || has(dir.path(), "bản của tôi"), "{ctx}");
                if step < 10 {
                    assert!(has(dir.path(), "bản của app khác"), "{ctx}");
                    assert!(
                        !asked.is_empty() || app.file("a.md") != "gốc",
                        "{ctx}: không ai được hỏi"
                    );
                }
                for d in asked {
                    wait(app.s.resolve_draft(
                        note(dir.path(), 1, "a.md"),
                        d,
                        DraftChoice::KeepBoth,
                    ))
                    .unwrap();
                }
                assert!(
                    !mine || has(&dir.path().join("project"), "bản của tôi"),
                    "{ctx}"
                );
                if step < 10 {
                    assert!(
                        has(&dir.path().join("project"), "bản của app khác"),
                        "{ctx}"
                    );
                }
                assert!(app.pending().is_empty(), "{ctx}");
            }
        }
    }
}

// ---- D4 ----

#[test]
fn d4_go_mot_chu_truoc_khi_ban_moi_nap_xong() {
    for choice in [Choice::KeepBoth, Choice::KeepMine, Choice::KeepOther] {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        let (mut e, _) = app.open(1, "a.md");
        e.edit("gốc");
        app.saved("a.md", "gốc");
        app.external("a.md", "ngoài");
        wait(app.s.check_disk()).unwrap();
        let offer = app.reload();
        e.edit("gốc x");
        assert!(!e.accept_reload(&offer));
        app.until("xung đột", || e.state() == NoteState::Conflict);
        assert_eq!(app.file("a.md"), "ngoài");
        assert_eq!(&*wait(app.s.other(NoteId(1))).unwrap(), "ngoài");
        app.until("nháp", || has(&dir.path().join("drafts"), "gốc x"));

        wait(app.s.resolve(NoteId(1), choice)).unwrap();
        match choice {
            Choice::KeepBoth => {
                assert_eq!(app.file("a.md"), "gốc x");
                assert_eq!(app.file("a (2).md"), "ngoài");
            }
            Choice::KeepMine => {
                assert_eq!(app.file("a.md"), "gốc x");
                assert!(has(&dir.path().join("trash"), "ngoài"));
            }
            Choice::KeepOther => {
                assert_eq!(app.file("a.md"), "ngoài");
                assert!(has(&dir.path().join("trash"), "gốc x"));
                assert!(e.accept_reload(&app.reload()));
                assert_eq!(&*e.text(), "ngoài");
                e.edit("ngoài y");
                app.saved("a.md", "ngoài y");
            }
        }
        assert_eq!(e.state(), NoteState::Ok);
    }
}

#[test]
fn nap_lai_khi_chua_sua_thi_khong_hoi() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let (mut e, _) = app.open(1, "a.md");
    e.edit("gốc");
    app.saved("a.md", "gốc");
    app.external("a.md", "ngoài\r\n");
    wait(app.s.check_disk()).unwrap();
    assert!(e.accept_reload(&app.reload()));
    assert_eq!(&*e.text(), "ngoài\n");
    e.edit("ngoài\nthêm\n");
    app.saved("a.md", "ngoài\r\nthêm\r\n");
}

#[test]
fn watcher_tu_nap_lai_va_khong_tu_kich_hoat() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let project = dir.path().join("project");
    let _w = app.s.watch(&project).unwrap();
    let (mut e, _) = app.open(1, "a.md");
    e.edit("gốc");
    app.saved("a.md", "gốc");
    app.external("a.md", "ngoài");
    assert!(e.accept_reload(&app.reload()));
    assert_eq!(&*e.text(), "ngoài");
    std::fs::rename(project.join("a.md"), project.join("mới.md")).unwrap();
    app.until("nhận ra tên mới", || {
        app.ev.drain().any(
            |x| matches!(x, NoteEvent::Renamed { rel_path, .. } if rel_path == Path::new("mới.md")),
        )
    });
    // Mỗi lần kiểm đều đọc file; việc đọc đó không được làm watcher báo tiếp.
    std::thread::sleep(BOUND * 2);
    app.ev.drain();
    std::thread::sleep(BOUND * 2);
    let extra = app.ev.drain().count();
    assert_eq!(extra, 0, "watcher tự kích hoạt mãi");
}

// ---- D5 ----

#[test]
fn d5_bo_qua_loi_hoi_go_tiep_roi_sap_lan_nua() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let (mut e, _) = app.open(1, "a.md");
    e.edit("gốc");
    app.saved("a.md", "gốc");
    app.fs.fail_when(|op, p| {
        (op != "read" && p.ends_with("project/a.md"))
            .then(|| io::ErrorKind::PermissionDenied.into())
    });
    e.edit("phiên một");
    app.until("nháp", || has(&dir.path().join("drafts"), "phiên một"));
    app.kill();

    let app = App::new(dir.path());
    let (mut e, d) = app.open(1, "a.md");
    assert_eq!(d.len(), 1);
    e.edit("phiên hai");
    app.saved("a.md", "phiên hai");
    e.edit("phiên hai nữa");
    std::thread::sleep(BOUND);
    app.kill();
    assert!(has(dir.path(), "phiên một"));
    assert!(has(dir.path(), "phiên hai nữa"));
}

#[test]
fn d5_dong_tab_dang_xung_dot_roi_mo_lai_trong_cung_phien() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let (mut e, _) = app.open(1, "a.md");
    e.edit("gốc");
    app.saved("a.md", "gốc");
    app.external("a.md", "ngoài");
    e.edit("của tôi");
    app.until("xung đột", || e.state() == NoteState::Conflict);
    drop(e);
    let (mut e, d) = app.open(1, "a.md");
    assert_eq!(d.len(), 1, "phải hỏi lại ngay");
    assert_eq!(d[0].file.text, "của tôi");
    e.edit("ngoài, gõ tiếp");
    app.saved("a.md", "ngoài, gõ tiếp");
    assert!(has(&dir.path().join("drafts"), "của tôi"));
    // Khôi phục khi editor đang mở: bản đang ở file vào Thùng rác, editor được mời nạp lại.
    wait(app.s.resolve_draft(
        note(dir.path(), 1, "a.md"),
        d[0].clone(),
        DraftChoice::Restore,
    ))
    .unwrap();
    assert_eq!(app.file("a.md"), "của tôi");
    assert!(has(&dir.path().join("trash"), "ngoài, gõ tiếp"));
    assert!(e.accept_reload(&app.reload()));
    assert!(app.pending().is_empty());
}

// ---- D6 ----

#[test]
fn d6_trich_vao_note_kem() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let n = note(dir.path(), 1, "kèm.md");
    assert_eq!(
        wait(app.s.append(n.clone(), "> một\n".into())).unwrap(),
        Inserted::Written
    );
    let (mut e, _) = app.open(1, "kèm.md");
    assert_eq!(
        &*e.text(),
        "> một\n\n",
        "gõ tiếp ở cuối thì không dính vào trích dẫn"
    );
    e.edit("> một\n\nchưa lưu");
    // Tab khuất vẫn có editor: bên gọi phải chèn vào đó, không ai được nối thẳng vào file.
    assert_eq!(
        wait(app.s.append(n.clone(), "> hai".into())).unwrap(),
        Inserted::UseEditor
    );
    let t = format!("{}\n\n> hai\n", e.text());
    e.edit(t.as_str());
    drop(e);
    let (mut e, _) = app.open(1, "kèm.md");
    assert_eq!(*e.text(), *t);
    e.edit(format!("{t}gõ tiếp"));
    app.saved("kèm.md", &format!("{t}gõ tiếp"));

    // Trích khi ổ đang lỗi: không mất, và mở note ra là thấy.
    drop(e);
    app.s.flush();
    app.fs.fail_when(|op, p| {
        (op != "read" && p.to_string_lossy().contains("project"))
            .then(|| io::ErrorKind::PermissionDenied.into())
    });
    wait(app.s.append(n, "> ba".into())).unwrap();
    app.until("nháp", || has(&dir.path().join("drafts"), "> ba"));
    let (e, _) = app.open(1, "kèm.md");
    assert!(e.text().contains("> ba"));
}

// ---- D7 ----

#[test]
fn d7_xoa_va_doi_ten_khi_dang_go() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    app.external("Có sẵn.md", "đừng đè");
    let (mut e, _) = app.open(1, "A.md");
    e.edit("chưa lưu");
    let r =
        |id, name: &str, to: &str| wait(app.s.rename(note(dir.path(), id, name), to.to_owned()));
    assert!(matches!(r(1, "A.md", "có SẴN"), Err(NoteError::NameTaken)));
    assert_eq!(app.file("Có sẵn.md"), "đừng đè");
    assert_eq!(r(1, "A.md", "a").unwrap(), PathBuf::from("a.md"));
    assert_eq!(app.file("a.md"), "chưa lưu");
    e.edit("chưa lưu 2");
    assert_eq!(r(1, "a.md", "b?").unwrap(), PathBuf::from("b.md"));
    assert_eq!(app.file("b.md"), "chưa lưu 2");
    assert_eq!(app.file("a.md"), "");

    e.edit("chưa lưu 3");
    let d = wait(app.s.delete(note(dir.path(), 1, "b.md"))).unwrap();
    assert!(has(&dir.path().join("trash"), "chưa lưu 3"));
    // Phím còn sót sau khi xóa không được dựng lại file, cũng không được mất.
    e.edit("chưa lưu 3 và phím sót");
    std::thread::sleep(BOUND);
    assert!(!dir.path().join("project/b.md").exists());
    assert!(has(&dir.path().join("drafts"), "và phím sót"));
    drop(e);

    // Tạo lại note cùng tên rồi mới hoàn tác: không cái nào đè cái nào.
    let (mut e2, _) = app.open(2, "b.md");
    e2.edit("note mới cùng tên");
    app.until("lưu", || app.file("b.md") == "note mới cùng tên");
    let back = wait(app.s.undelete(d)).unwrap();
    assert_eq!(back, PathBuf::from("b (2).md"));
    assert_eq!(app.file("b (2).md"), "chưa lưu 3");
    assert_eq!(app.file("b.md"), "note mới cùng tên");
}

#[test]
fn d7_app_khac_doi_ten_hoac_xoa() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let (mut e, _) = app.open(1, "a.md");
    e.edit("một");
    app.saved("a.md", "một");
    let p = dir.path().join("project");
    std::fs::rename(p.join("a.md"), p.join("mới.md")).unwrap();
    e.edit("một hai");
    app.saved("mới.md", "một hai");
    assert!(!p.join("a.md").exists());

    std::fs::remove_file(p.join("mới.md")).unwrap();
    e.edit("một hai ba");
    app.until("mất file", || e.state() == NoteState::Missing);
    std::thread::sleep(BOUND);
    assert!(!p.join("mới.md").exists(), "không âm thầm tạo lại");
    assert!(has(&dir.path().join("drafts"), "một hai ba"));
    wait(app.s.resolve(NoteId(1), Choice::KeepMine)).unwrap();
    app.saved("mới.md", "một hai ba");
}

// ---- D8 ----

#[test]
fn d8_rut_o_dia_roi_cam_lai() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let (mut e, _) = app.open(1, "a.md");
    e.edit("một");
    app.saved("a.md", "một");
    let (p, away) = (dir.path().join("project"), dir.path().join("rút"));
    std::fs::rename(&p, &away).unwrap();
    e.edit("một hai");
    app.until("báo chưa lưu được", || {
        e.state() == NoteState::Blocked
    });
    app.until("nháp", || has(&dir.path().join("drafts"), "một hai"));
    assert!(!p.exists(), "không tự tạo lại thư mục");
    std::fs::rename(&away, &p).unwrap();
    app.saved("a.md", "một hai");
}

#[test]
fn d8_o_treo_moi_lan_ghi() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let (mut e, _) = app.open(1, "a.md");
    e.edit("một");
    app.saved("a.md", "một");
    *app.fs.slow.lock().unwrap() = Some(("project".into(), Duration::from_secs(2)));
    for n in 0..40 {
        e.edit(format!("một, treo {n}."));
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(BOUND);
    assert!(has(&dir.path().join("drafts"), "treo 39."));
    // Đóng app lúc đang treo: không chờ quá hạn, và chữ đã ở nháp.
    let t = Instant::now();
    assert_eq!(app.s.flush(), vec![(NoteId(1), Durability::Draft)]);
    assert!(t.elapsed() < Duration::from_secs(1));
    app.kill();
    assert!(has(dir.path(), "treo 39."));
}

// ---- D9 ----

#[test]
fn d9_het_dia() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let (mut e, _) = app.open(1, "a.md");
    e.edit("một");
    app.saved("a.md", "một");
    app.fs.fail_when(
        |op, p| match op == "write" && p.to_string_lossy().contains("project") {
            true => storage_full(),
            false => None,
        },
    );
    e.edit("một hai");
    assert_eq!(app.s.flush(), vec![(NoteId(1), Durability::Draft)]);

    app.fs
        .fail_when(|op, _| if op == "write" { storage_full() } else { None });
    e.edit("một hai ba");
    assert_eq!(app.s.flush(), vec![(NoteId(1), Durability::Nowhere)]);
    app.until("nói rõ chữ chưa nằm trên đĩa", || {
        app.ev
            .drain()
            .any(|x| matches!(x, NoteEvent::OnDisk { error: Some(_), .. }))
    });
    assert_eq!(app.file("a.md"), "một", "file cũ còn nguyên");

    app.fs.fail_when(|op, p| {
        if op == "write" && !p.to_string_lossy().contains("nơi khác") {
            storage_full()
        } else {
            None
        }
    });
    let other = dir.path().join("nơi khác.md");
    wait(app.s.save_as(NoteId(1), other.clone())).unwrap();
    assert_eq!(std::fs::read_to_string(other).unwrap(), "một hai ba");
    assert_eq!(app.s.flush(), vec![(NoteId(1), Durability::Elsewhere)]);

    app.fs.heal();
    app.saved("a.md", "một hai ba");
}

// ---- D10 ----

#[test]
fn d10_db_khoi_phuc_tu_sao_luu_khi_dang_co_nhap() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let (mut e, _) = app.open(7, "a.md");
    e.edit("một");
    app.saved("a.md", "một");
    app.external("a.md", "ngoài");
    e.edit("chỉ có trong nháp");
    app.until("nháp", || has(&dir.path().join("drafts"), "chỉ có"));
    app.kill();

    // Sau khôi phục, id của note này đã thành id khác, và id 7 là của note khác.
    let app = App::new(dir.path());
    let (_other, d) = app.open(7, "khác.md");
    assert!(d.is_empty(), "không được gắn nhầm nháp");
    assert_eq!(app.pending().len(), 1);
    assert_eq!(wait(app.s.all_drafts()).unwrap().0.len(), 1);
    let (_e, d) = app.open(3, "a.md");
    assert_eq!(d[0].file.text, "chỉ có trong nháp");
}

// ---- D11 ----

#[test]
fn d11_dong_khi_bo_go_dang_ghep_dau() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let (mut e, _) = app.open(1, "a.md");
    e.edit("tiê");
    // Giao diện gửi cả phần đang ghép trong bản chụp cuối, rồi mới đóng.
    e.edit("tiến");
    drop(e);
    assert!(app.s.flush().iter().all(|x| x.1 == Durability::File));
    assert_eq!(app.file("a.md"), "tiến");

    let (mut e, _) = app.open(1, "a.md");
    e.edit("tiếng Việ");
    assert_eq!(app.s.flush(), vec![(NoteId(1), Durability::File)]);
    assert_eq!(app.file("a.md"), "tiếng Việ");
}

// ---- D12 ----

#[test]
fn d12_luong_giao_dien_sap() {
    let dir = tempfile::tempdir().unwrap();
    let mut child = spawn_child(dir.path(), "panic");
    child.wait().unwrap();
    // Chết sau chữ đầu tiên khoảng 40 ms, sớm hơn mọi nhịp lưu: chỉ panic hook cứu được.
    assert!(has(dir.path(), "t20."));
    let app = App::new(dir.path());
    let (_e, d) = app.open(1, "Ghi chú mới.md");
    assert!(app.file("Ghi chú mới.md").contains("t20.") || d[0].file.text.contains("t20."));
}

/// Sập đúng lúc luồng khác đang mở hoặc đóng một note: chờ nó xong chứ không bỏ cuộc.
#[test]
fn d12_sap_khi_danh_sach_note_dang_ban() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let (mut e, _) = app.open(1, "a.md");
    e.edit("chưa kịp lưu");
    app.s.dump_while_busy(Duration::from_millis(50));
    assert!(has(&dir.path().join("drafts"), "chưa kịp lưu"));
}

#[test]
fn d12_io_notes_sap_ke_ca_khi_dang_xung_dot() {
    for conflict in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        let (mut e, _) = app.open(1, "a.md");
        e.edit("gốc");
        app.saved("a.md", "gốc");
        if conflict {
            app.external("a.md", "ngoài");
            e.edit("của tôi");
            app.until("xung đột", || e.state() == NoteState::Conflict);
        }
        e.edit("của tôi, chưa lưu");
        assert!(matches!(
            app.s.crash_io_notes(),
            Err(NoteError::Interrupted)
        ));
        app.until("báo đã dựng lại", || {
            app.ev.drain().any(|x| matches!(x, NoteEvent::Restarted))
        });
        e.edit("của tôi, sau khi sập");
        if conflict {
            std::thread::sleep(BOUND);
            assert_eq!(e.state(), NoteState::Conflict, "không được quên xung đột");
            assert_eq!(app.file("a.md"), "ngoài");
            assert!(has(&dir.path().join("drafts"), "sau khi sập"));
            wait(app.s.resolve(NoteId(1), Choice::KeepBoth)).unwrap();
            assert_eq!(app.file("a (2).md"), "ngoài");
        }
        app.saved("a.md", "của tôi, sau khi sập");
    }
}

// ---- Khác ----

#[cfg(unix)]
#[test]
fn giu_quyen_symlink_va_file_chi_doc() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let real = dir.path().join("thật.md");
    std::fs::write(&real, "một").unwrap();
    std::fs::set_permissions(&real, PermissionsExt::from_mode(0o640)).unwrap();
    let link = dir.path().join("project/a.md");
    symlink(&real, &link).unwrap();
    let (mut e, _) = app.open(1, "a.md");
    e.edit("một hai");
    app.saved("a.md", "một hai");
    assert!(link.symlink_metadata().unwrap().is_symlink());
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "một hai");
    assert_eq!(real.metadata().unwrap().permissions().mode() & 0o777, 0o640);

    std::fs::set_permissions(&real, PermissionsExt::from_mode(0o440)).unwrap();
    e.edit("không được ghi");
    app.until("chỉ đọc", || e.state() == NoteState::Blocked);
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "một hai");
    app.until("nháp", || {
        has(&dir.path().join("drafts"), "không được ghi")
    });
}

#[test]
fn file_khong_phai_utf8_khong_bi_dung_toi() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let raw = [0xffu8, 0xfe, 0x41, 0x00];
    std::fs::write(dir.path().join("project/a.md"), raw).unwrap();
    assert!(matches!(
        wait(app.s.open(note(dir.path(), 1, "a.md"))),
        Err(NoteError::NotText)
    ));
    // Đang mở mà app khác đổi file sang mã khác: byte đó phải sống sót qua mọi lựa chọn.
    let (mut e, _) = app.open(2, "b.md");
    e.edit("một");
    app.saved("b.md", "một");
    std::fs::write(dir.path().join("project/b.md"), raw).unwrap();
    e.edit("một hai");
    app.until("xung đột", || e.state() == NoteState::Conflict);
    wait(app.s.resolve(NoteId(2), Choice::KeepBoth)).unwrap();
    assert_eq!(
        std::fs::read(dir.path().join("project/b (2).md")).unwrap(),
        raw
    );
}

#[test]
fn mot_note_chi_co_mot_editor() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let (_e, _) = app.open(1, "a.md");
    assert!(matches!(
        wait(app.s.open(note(dir.path(), 1, "a.md"))),
        Err(NoteError::AlreadyOpen)
    ));
}

/// Các chuỗi mà lượt soát độc lập đã dựng được ở bản đầu; mỗi chuỗi giữ lại một test.
mod review {
    use super::super::drafts::{DraftEngine, DraftMsg};
    use super::super::engine::Engine;
    use super::super::shared::{Registry, Shared, Snapshot};
    use super::*;
    use std::sync::Mutex;

    // 1
    #[test]
    fn r1_offer_nuot_chu_go_trong_luc_doc_file() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        let (mut e, _) = app.open(1, "a.md");
        e.edit("gốc");
        app.saved("a.md", "gốc");
        std::thread::sleep(BOUND);
        app.external("a.md", "ngoài");
        let e = Arc::new(Mutex::new(e));
        let e2 = e.clone();
        let drafts = dir.path().join("drafts");
        // ổ chậm: lần đọc a.md treo, người dùng gõ trong lúc đó, nháp kịp ghi
        app.fs
            .before_step(app.fs.steps.load(Ordering::SeqCst), move || {
                e2.lock().unwrap().edit("gốc CHỮ MỚI");
                let end = Instant::now() + Duration::from_secs(3);
                while !has(&drafts, "CHỮ MỚI") && Instant::now() < end {
                    std::thread::sleep(Duration::from_millis(5));
                }
                assert!(has(&drafts, "CHỮ MỚI"));
            });
        wait(app.s.check_disk()).unwrap();
        let offer = app.reload();
        let took = e.lock().unwrap().accept_reload(&offer);
        std::thread::sleep(BOUND * 2);
        assert!(has(dir.path(), "CHỮ MỚI"), "mất chữ; accept_reload={took}");
    }

    struct Two {
        fs: Arc<TestFs>,
        e: Arc<Mutex<Engine>>,
        d: DraftEngine,
        rx: flume::Receiver<DraftMsg>,
        _ev: flume::Receiver<NoteEvent>,
    }
    fn two(root: &Path) -> Two {
        let fs = Arc::new(TestFs::new());
        let c = config(root, fs.clone());
        let reg = Registry::default();
        let (etx, ev) = flume::unbounded();
        let (dtx, rx) = flume::unbounded();
        let t = Timing::default();
        Two {
            e: Arc::new(Mutex::new(Engine::new(
                fs.clone(),
                c.trash.clone(),
                c.drafts_dir.clone(),
                t,
                reg.clone(),
                etx.clone(),
                dtx,
                Duration::ZERO,
            ))),
            d: DraftEngine::new(fs.clone(), c.drafts_dir, t, reg, etx),
            rx,
            fs,
            _ev: ev,
        }
    }
    fn pump(t: &mut Two) {
        while let Ok(m) = t.rx.try_recv() {
            match m {
                DraftMsg::Attach(s) => t.d.attach(s),
                DraftMsg::Forget(u) => t.d.forget(u),
                _ => {}
            }
        }
    }
    fn type_(s: &Arc<Shared>, text: &str) {
        let old = s.latest.load_full();
        s.latest.store(Arc::new(Snapshot {
            rev: old.rev + 1,
            text: text.into(),
            base: old.base.clone(),
        }));
    }

    // 2: io-drafts đang ghi bản cũ, io-notes đóng buffer và ghi bản mới; bản cũ đè lên bản mới
    #[test]
    fn r2_nhap_cu_de_nhap_moi_khi_dong_tab() {
        for step in 0..3u64 {
            let dir = tempfile::tempdir().unwrap();
            let mut t = two(dir.path());
            let sec = Duration::from_secs;
            let s =
                t.e.lock()
                    .unwrap()
                    .open(note(dir.path(), 1, "a.md"), sec(0))
                    .unwrap()
                    .shared;
            type_(&s, "gốc");
            t.e.lock().unwrap().poll(sec(1));
            t.e.lock().unwrap().poll(sec(2));
            pump(&mut t);
            t.d.poll(sec(2), false);
            std::fs::write(dir.path().join("project/a.md"), "ngoài").unwrap();
            type_(&s, "gốc một");
            t.e.lock().unwrap().poll(sec(3));
            t.e.lock().unwrap().poll(sec(5));
            assert_eq!(s.persist.load().state, NoteState::Conflict);
            let (e, s2) = (t.e.clone(), s.clone());
            t.fs.before_step(t.fs.steps.load(Ordering::SeqCst) + step, move || {
                type_(&s2, "gốc một hai");
                s2.editor.store(0, Ordering::SeqCst);
                std::thread::spawn(move || {
                    e.lock().unwrap().close(NoteId(1), Duration::from_secs(5))
                });
                std::thread::sleep(Duration::from_millis(100));
            });
            t.d.poll(sec(5), true);
            std::thread::sleep(Duration::from_millis(100));
            pump(&mut t);
            t.d.poll(sec(20), true);
            println!("step {step}: {}", has(dir.path(), "gốc một hai"));
            assert!(
                has(dir.path(), "gốc một hai"),
                "bước {step}: mất chữ vĩnh viễn"
            );
        }
    }

    // 2b: io-drafts xóa nháp (bản cũ đã lưu) đúng sau khi io-notes ghi nháp cuối
    #[test]
    fn r2b_xoa_nham_nhap_cuoi() {
        let dir = tempfile::tempdir().unwrap();
        let mut t = two(dir.path());
        let sec = Duration::from_secs;
        let s =
            t.e.lock()
                .unwrap()
                .open(note(dir.path(), 1, "a.md"), sec(0))
                .unwrap()
                .shared;
        type_(&s, "gốc");
        pump(&mut t);
        t.d.poll(sec(0), true); // có nháp
        t.e.lock().unwrap().poll(sec(1));
        t.e.lock().unwrap().poll(sec(2)); // đã vào file
        let (e, s2) = (t.e.clone(), s.clone());
        let p = dir.path().join("project/a.md");
        t.fs.before_step(t.fs.steps.load(Ordering::SeqCst), move || {
            std::fs::write(p, "ngoài").unwrap();
            type_(&s2, "gốc hai");
            s2.editor.store(0, Ordering::SeqCst);
            std::thread::spawn(move || e.lock().unwrap().close(NoteId(1), Duration::from_secs(5)));
            std::thread::sleep(Duration::from_millis(100));
        });
        t.d.poll(sec(5), false);
        std::thread::sleep(Duration::from_millis(100));
        pump(&mut t);
        t.d.poll(sec(20), true);
        assert!(has(dir.path(), "gốc hai"), "mất chữ vĩnh viễn");
    }

    // 4
    #[test]
    fn r4a_open_loi_o_thu_muc_nhap_roi_khoa_note() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        app.external("a.md", "gốc");
        app.fs.fail_when(|op, p| {
            (op == "read" && p.ends_with("drafts")).then(|| io::ErrorKind::PermissionDenied.into())
        });
        assert!(wait(app.s.open(note(dir.path(), 1, "a.md"))).is_err());
        app.fs.heal();
        let r = wait(app.s.open(note(dir.path(), 1, "a.md")));
        assert!(r.is_ok(), "{:?}", r.err());
    }
    #[test]
    fn r4b_bo_reply_cua_open_roi_khoa_note() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        app.external("a.md", "gốc");
        drop(app.s.open(note(dir.path(), 1, "a.md")));
        std::thread::sleep(BOUND);
        let r = wait(app.s.open(note(dir.path(), 1, "a.md")));
        assert!(r.is_ok(), "{:?}", r.err());
    }

    /// Windows CI bắt được: đóng rồi mở lại khi ổ còn chậm, lệnh đóng xếp sau lệnh mở.
    #[test]
    fn r4c_dong_roi_mo_lai_ngay_khi_o_cham() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        app.external("a.md", "gốc");
        let steps = app.fs.steps.load(Ordering::SeqCst);
        app.fs
            .before_step(steps, || std::thread::sleep(Duration::from_millis(300)));
        let first = app.s.open(note(dir.path(), 1, "a.md"));
        std::thread::sleep(Duration::from_millis(50));
        drop(first);
        let mut e = wait(app.s.open(note(dir.path(), 1, "a.md")))
            .unwrap()
            .editor;
        // Lệnh đóng của lần mở đầu tới sau không được nhả editor này.
        std::thread::sleep(BOUND);
        assert!(matches!(
            wait(app.s.open(note(dir.path(), 1, "a.md"))),
            Err(NoteError::AlreadyOpen)
        ));
        e.edit("gốc thêm");
        app.saved("a.md", "gốc thêm");
    }

    // 5
    #[test]
    fn r5_missing_ma_co_ten_khac_hoa_thuong() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        let (mut e, _) = app.open(1, "a.md");
        e.edit("gốc");
        app.saved("a.md", "gốc");
        std::fs::remove_file(dir.path().join("project/a.md")).unwrap();
        app.external("A.md", "ngoài");
        e.edit("gốc hai");
        // Windows coi hai tên là một, nên ở đó là xung đột chứ không phải mất file.
        app.until("phải hỏi", || e.state() != NoteState::Ok);
        let mut rs = vec![];
        for c in [
            Choice::KeepMine,
            Choice::KeepBoth,
            Choice::KeepOther,
            Choice::KeepMine,
        ] {
            rs.push(format!("{:?}", wait(app.s.resolve(NoteId(1), c))));
        }
        let mut n: Vec<_> = std::fs::read_dir(dir.path().join("project"))
            .unwrap()
            .flatten()
            .map(|x| x.file_name())
            .collect();
        n.sort();
        assert_eq!(e.state(), NoteState::Ok, "{rs:?} {n:?}");
    }

    // 6
    #[cfg(unix)]
    #[test]
    fn r6_symlink_ra_ngoai_project_khong_duoc_phuc_hoi() {
        let mut bad = 0;
        for no_exchange in [true, false] {
            for step in 0..14 {
                let dir = tempfile::tempdir().unwrap();
                std::fs::create_dir(dir.path().join("ngoai")).unwrap();
                let app = App::new(dir.path());
                app.fs.no_exchange.store(no_exchange, Ordering::SeqCst);
                let real = dir.path().join("ngoai/that.md");
                std::fs::write(&real, "gốc").unwrap();
                std::os::unix::fs::symlink(&real, dir.path().join("project/a.md")).unwrap();
                let (mut e, _) = app.open(1, "a.md");
                std::thread::sleep(Duration::from_millis(30));
                let now = app.fs.steps.load(Ordering::SeqCst);
                let r2 = real.clone();
                // app khác ghi ngay trước lúc tráo, rồi tiến trình chết ở `step`
                let fs2 = app.fs.clone();
                app.fs.fail_when(move |op, p| {
                    if op == "rename"
                        && (p.ends_with("that.md") || p.extension().is_some_and(|x| x == "bak"))
                        && fs2.steps.load(Ordering::SeqCst) < u64::MAX
                    {
                        let _ = &r2;
                    }
                    None
                });
                app.fs.die_at.store(now + step, Ordering::SeqCst);
                e.edit("gốc hai");
                std::thread::sleep(BOUND);
                app.kill();
                let app = App::new(dir.path());
                let asked = app.pending();
                let r = wait(app.s.open(NoteRef {
                    fresh: false,
                    ..note(dir.path(), 1, "a.md")
                }));
                let left: Vec<_> = std::fs::read_dir(dir.path().join("ngoai"))
                    .unwrap()
                    .flatten()
                    .map(|x| x.file_name())
                    .collect();
                println!(
                    "noex {no_exchange} step {step}: open={:?} asked={} left={left:?}",
                    r.as_ref()
                        .map(|o| o.text.clone())
                        .map_err(|e| e.to_string()),
                    asked.len()
                );
                if r.is_err() || left.len() != 1 {
                    bad += 1;
                }
            }
        }
        assert_eq!(bad, 0);
    }

    // 7
    #[test]
    fn r7_ban_khong_utf8_trong_file_phu_bi_lam_hong() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        let raw = [0x41u8, 0xff, 0xfe, 0x42];
        app.external("a.md", "gốc");
        let (mut e, _) = app.open(1, "a.md");
        std::thread::sleep(Duration::from_millis(30));
        let p = dir.path().join("project/a.md");
        // ghi xen ngay trước lúc tráo, rồi `sync_dir` lỗi một lần; người dùng gõ tiếp
        let done = std::sync::atomic::AtomicU64::new(0);
        app.fs.fail_when(move |op, q| {
            if op == "rename" && q.ends_with("a.md") && done.fetch_add(1, Ordering::SeqCst) == 0 {
                std::fs::write(&p, raw).unwrap();
            }
            if op == "sync" && q.ends_with("project") && done.fetch_add(1, Ordering::SeqCst) == 1 {
                return Some(io::ErrorKind::Other.into());
            }
            None
        });
        e.edit("của tôi");
        app.until("xung đột", || e.state() == NoteState::Conflict);
        e.edit("của tôi hai");
        let find = || {
            fn walk(d: &Path, raw: &[u8]) -> io::Result<bool> {
                for x in std::fs::read_dir(d)? {
                    let path = x?.path();
                    let found = if path.is_dir() {
                        walk(&path, raw)?
                    } else {
                        std::fs::read(path)? == raw
                    };
                    if found {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            // app đang lưu nên file tạm có thể đổi tên giữa lúc duyệt: duyệt lại từ đầu
            let end = Instant::now() + Duration::from_secs(5);
            loop {
                match walk(dir.path(), &raw) {
                    Ok(found) => return found,
                    Err(e) => assert!(Instant::now() < end, "{e}"),
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        assert!(find(), "chưa dọn mà đã mất");
        drop(e);
        app.s.flush();
        app.kill();
        let app = App::new(dir.path());
        let asked = app.pending();
        assert!(
            find(),
            "byte của app khác bị xóa; nháp {:?}",
            asked
                .iter()
                .map(|d| (&d.file.text, &d.file.others))
                .collect::<Vec<_>>()
        );
    }

    /// File phụ do bản app cũ hoặc ổ lỗi để lại, không còn khớp với file nào.
    #[test]
    fn r7b_byte_la_con_sot_khong_bi_doi_thanh_chu() {
        use super::super::engine::Sidecar;
        use super::super::text::Hash;
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        app.external("a.md", "đã sửa thêm");
        let raw = [0x41u8, 0xff, 0xfe, 0x42];
        let project = dir.path().join("project");
        std::fs::write(project.join(".~zbook-x.tmp"), raw).unwrap();
        let side = Sidecar {
            project_uuid: "p".into(),
            note_path: "a.md".into(),
            target: project.join("a.md"),
            base: Some(Hash::of(b"goc")),
            new: Hash::of(b"moi"),
        };
        let side = serde_json::to_vec(&side).unwrap();
        std::fs::write(project.join(".~zbook-x.json"), side).unwrap();
        let d = app.pending();
        assert_eq!(d.len(), 1);
        wait(app.s.resolve_draft(
            note(dir.path(), 1, "a.md"),
            d[0].clone(),
            DraftChoice::KeepBoth,
        ))
        .unwrap();
        assert_eq!(std::fs::read(project.join("a (2).md")).unwrap(), raw);
        assert_eq!(app.file("a.md"), "đã sửa thêm");
        assert_eq!(std::fs::read_dir(&project).unwrap().count(), 2);
    }

    // 8
    #[test]
    fn r8_buffer_khong_editor_thanh_conflict_ma_khong_hoi() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        let (mut e, _) = app.open(1, "a.md");
        e.edit("gốc");
        app.saved("a.md", "gốc");
        app.fs.fail_when(|op, p| {
            (p.to_string_lossy().contains("project") && op != "zz")
                .then(|| io::ErrorKind::PermissionDenied.into())
        });
        e.edit("gốc hai");
        app.until("blocked", || e.state() == NoteState::Blocked);
        drop(e);
        app.external("a.md", "ngoài");
        std::thread::sleep(Duration::from_millis(20));
        app.fs.heal();
        wait(app.s.check_disk()).unwrap();
        std::thread::sleep(BOUND * 2);
        assert_eq!(
            app.pending().len(),
            1,
            "note đã đóng, có bản chưa lưu mà mở project không hỏi"
        );
    }

    // 9
    #[test]
    fn r9_id_dung_lai_tro_toi_file_khac() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        app.external("b.md", "nội dung b");
        let (mut e, _) = app.open(1, "a.md");
        e.edit("gốc");
        app.saved("a.md", "gốc");
        app.fs.fail_when(|op, p| {
            (op == "rename" && p.ends_with("a.md")).then(|| io::ErrorKind::PermissionDenied.into())
        });
        e.edit("gốc hai");
        app.until("blocked", || e.state() == NoteState::Blocked);
        drop(e);
        let (e, _) = app.open(1, "b.md");
        assert_eq!(&*e.text(), "nội dung b");
    }

    // 10
    #[test]
    fn r10_project_duoc_chep_sang_cho_khac() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        app.fs.no_exchange.store(true, Ordering::SeqCst);
        let (mut e, _) = app.open(1, "a.md");
        e.edit("gốc");
        app.saved("a.md", "gốc");
        // chết giữa hai bước đổi tên
        app.fs.fail_when({
            let fs = app.fs.clone();
            move |op, p| {
                if op == "rename" && p.ends_with("project/a.md") {
                    fs.dead.store(true, Ordering::SeqCst);
                    return Some(io::ErrorKind::Other.into());
                }
                None
            }
        });
        e.edit("gốc hai");
        std::thread::sleep(BOUND);
        assert!(!dir.path().join("project/a.md").exists());
        let copy = dir.path().join("copy");
        std::fs::create_dir(&copy).unwrap();
        for f in std::fs::read_dir(dir.path().join("project"))
            .unwrap()
            .flatten()
        {
            std::fs::copy(f.path(), copy.join(f.file_name())).unwrap();
        }
        let app = App::new(dir.path());
        app.pending(); // bản gốc tự phục hồi
        assert_eq!(app.file("a.md"), "gốc");
        wait(app.s.open_project(copy.clone(), "q".into())).unwrap();
        assert!(
            copy.join("a.md").exists(),
            "bản trong project chép sang bị xóa: {:?}",
            std::fs::read_dir(&copy)
                .unwrap()
                .flatten()
                .map(|x| x.file_name())
                .collect::<Vec<_>>()
        );
    }

    // 11
    #[test]
    fn r11_hoan_tac_xoa_khi_editor_con_mo() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        let (mut e, _) = app.open(1, "a.md");
        e.edit("gốc");
        app.saved("a.md", "gốc");
        let d = wait(app.s.delete(note(dir.path(), 1, "a.md"))).unwrap();
        wait(app.s.undelete(d)).unwrap();
        e.edit("gốc hai");
        std::thread::sleep(BOUND * 2);
        assert_eq!(app.file("a.md"), "gốc hai", "{:?}", e.state());
    }

    // 1b: resolve(KeepOther) trong lúc người dùng gõ
    #[test]
    fn r1b_keep_other_nuot_chu_go_trong_luc_xu_ly() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        let (mut e, _) = app.open(1, "a.md");
        e.edit("gốc");
        app.saved("a.md", "gốc");
        app.external("a.md", "ngoài");
        e.edit("gốc x");
        app.until("xung đột", || e.state() == NoteState::Conflict);
        app.until("nháp", || has(&dir.path().join("drafts"), "gốc x"));
        std::thread::sleep(BOUND);
        let e = Arc::new(Mutex::new(e));
        let e2 = e.clone();
        let drafts = dir.path().join("drafts");
        app.fs
            .before_step(app.fs.steps.load(Ordering::SeqCst) + 1, move || {
                e2.lock().unwrap().edit("gốc x CHỮ MỚI");
                let end = Instant::now() + Duration::from_secs(3);
                // `io-drafts` cũng có thể tới bước này trước; khi đó đợi nháp là nó tự đợi mình.
                let own = std::thread::current().name() == Some("io-drafts");
                while !own && !has(&drafts, "CHỮ MỚI") && Instant::now() < end {
                    std::thread::sleep(Duration::from_millis(5));
                }
            });
        app.ev.drain();
        wait(app.s.resolve(NoteId(1), Choice::KeepOther)).unwrap();
        // Chữ mới tới sau lần kiểm cuối thì engine mời nạp lại; tới trước thì nó báo xung đột lần
        // nữa. Cả hai đều đúng, miễn chữ mới còn nguyên.
        let took = loop {
            match app.ev.recv_timeout(Duration::from_secs(5)).unwrap() {
                NoteEvent::Reload { offer, .. } => break e.lock().unwrap().accept_reload(&offer),
                NoteEvent::State {
                    state: NoteState::Conflict,
                    ..
                } => break false,
                _ => continue,
            }
        };
        assert!(!took, "đã nạp bản khác đè lên chữ vừa gõ");
        std::thread::sleep(BOUND * 2);
        assert!(has(dir.path(), "CHỮ MỚI"), "mất chữ trên đĩa");
        assert!(e.lock().unwrap().text().contains("CHỮ MỚI"));
    }

    // 8b: buffer không editor không bao giờ được bỏ, mở lại thấy chữ cũ
    #[test]
    fn r8b_mo_lai_thay_ban_cu() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path());
        let (mut e, _) = app.open(1, "a.md");
        e.edit("gốc");
        app.saved("a.md", "gốc");
        app.fs.fail_when(|_, p| {
            p.to_string_lossy()
                .contains("project")
                .then(|| io::ErrorKind::PermissionDenied.into())
        });
        e.edit("gốc hai");
        app.until("blocked", || e.state() == NoteState::Blocked);
        drop(e);
        app.s.flush();
        app.fs.heal();
        wait(app.s.check_disk()).unwrap();
        app.until("lưu", || app.file("a.md") == "gốc hai");
        std::thread::sleep(BOUND);
        app.external("a.md", "ngoài mới");
        let (e, _) = app.open(1, "a.md");
        assert_eq!(&*e.text(), "ngoài mới");
    }
}

#[test]
fn rv_foreign_cuoi_file() {
    use super::engine::Sidecar;
    use super::text::Hash;
    let t = tempfile::tempdir().unwrap();
    let a = App::new(t.path());
    let p = t.path().join("project");
    let ext = b"b\xe0i gi\xe0"; // Latin-1, byte cuối là byte đầu của chuỗi 3 byte
    let side = Sidecar {
        project_uuid: "p".into(),
        note_path: "a.md".into(),
        target: p.join("a.md"),
        base: Some(Hash::of(b"goc")),
        new: Hash::of(b"cua zbook"),
    };
    for (n, x) in [("1", &ext[..]), ("2", &b"m\xe0"[..])] {
        std::fs::write(
            p.join(format!(".~zbook-{n}.json")),
            serde_json::to_vec(&side).unwrap(),
        )
        .unwrap();
        std::fs::write(p.join(format!(".~zbook-{n}.tmp")), x).unwrap();
    }
    std::fs::write(p.join("a.md"), "ghi lan nua").unwrap();
    let _ = a.pending();
    let mut found = vec![];
    for n in ["1", "2"] {
        found.push(p.join(format!(".~zbook-{n}.tmp")).exists());
    }
    println!("{found:?}\n{}", everything(t.path()));
    assert_eq!(found, [true, true]);
}

#[test]
fn rv_go_ngay_sau_undelete() {
    let t = tempfile::tempdir().unwrap();
    let a = App::new(t.path());
    let (mut e, _) = a.open(1, "a.md");
    e.edit("mot");
    a.saved("a.md", "mot");
    a.external("a.md", "ngoai");
    let d = wait(a.s.delete(note(t.path(), 1, "a.md"))).unwrap();
    e.edit("mot hai");
    std::thread::sleep(BOUND);
    wait(a.s.undelete(d)).unwrap();
    std::thread::sleep(BOUND * 2);
    println!("{:?} {}", e.state(), everything(t.path()));
    assert!(has(t.path(), "ngoai") && has(t.path(), "mot hai"));
}

#[test]
fn rv_retain_bo_note_vua_dong() {
    let t = tempfile::tempdir().unwrap();
    let a = App::new(t.path());
    let (mut e1, _) = a.open(1, "a.md");
    let (mut e2, _) = a.open(2, "b.md");
    e1.edit("goc a");
    e2.edit("goc b");
    a.saved("a.md", "goc a");
    a.saved("b.md", "goc b");
    a.external("a.md", "ngoai a");
    a.external("b.md", "ngoai b");
    std::thread::sleep(BOUND);
    *a.fs.slow.lock().unwrap() = Some(("drafts".into(), Duration::from_millis(500)));
    e2.edit("goc b them");
    a.until("b xung dot", || e2.state() == NoteState::Conflict);
    std::thread::sleep(Duration::from_millis(100)); // io-drafts dang ghi nhap b
    a.fs.fail_when(|_, p| {
        p.to_string_lossy()
            .contains("drafts")
            .then(|| io::ErrorKind::StorageFull.into())
    });
    e1.edit("CHU MOI GO");
    drop(e1);
    std::thread::sleep(Duration::from_millis(3000));
    let f = a.s.flush();
    println!("flush {f:?}");
    a.fs.heal();
    *a.fs.slow.lock().unwrap() = None;
    std::thread::sleep(Duration::from_millis(1500));
    println!("{}", everything(t.path()));
    assert!(has(t.path(), "CHU MOI GO"), "{f:?}");
}

#[test]
fn rv_xoa_note_file_da_mat() {
    let t = tempfile::tempdir().unwrap();
    let a = App::new(t.path());
    let (mut e, _) = a.open(1, "a.md");
    e.edit("BAN DUY NHAT");
    a.saved("a.md", "BAN DUY NHAT");
    std::fs::remove_file(t.path().join("project/a.md")).unwrap();
    wait(a.s.delete(note(t.path(), 1, "a.md"))).unwrap();
    assert!(has(t.path(), "BAN DUY NHAT"));
}

#[cfg(unix)]
#[test]
fn rv_symlink_hai_chang() {
    use super::engine::Sidecar;
    use super::text::Hash;
    let t = tempfile::tempdir().unwrap();
    let a = App::new(t.path());
    let p = t.path().join("project");
    for d in ["x", "y"] {
        std::fs::create_dir(t.path().join(d)).unwrap();
    }
    let real = t.path().join("y/c.md");
    std::fs::write(&real, "moi").unwrap();
    std::os::unix::fs::symlink(&real, t.path().join("x/b.md")).unwrap();
    std::os::unix::fs::symlink(t.path().join("x/b.md"), p.join("a.md")).unwrap();
    let side = Sidecar {
        project_uuid: "p".into(),
        note_path: "a.md".into(),
        target: real.clone(),
        base: Some(Hash::of(b"goc")),
        new: Hash::of(b"moi"),
    };
    std::fs::write(
        t.path().join("y/.~zbook-1.json"),
        serde_json::to_vec(&side).unwrap(),
    )
    .unwrap();
    std::fs::write(t.path().join("y/.~zbook-1.tmp"), "app khac ghi xen").unwrap();
    assert_eq!(a.pending().len(), 1);
    let (_e, d) = a.open(1, "a.md");
    assert_eq!(d.len(), 1);
}

/// Lời mời nạp lại của lần mở trước tới trễ, đúng lúc lần mở sau có cùng số lần sửa.
#[test]
fn rv_loi_moi_cua_lan_mo_truoc_khong_duoc_nhan() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let (mut e, _) = app.open(1, "a.md");
    e.edit("gốc");
    app.saved("a.md", "gốc");
    app.external("a.md", "ngoài");
    wait(app.s.check_disk()).unwrap();
    let old = app.reload();
    drop(e);

    let (mut e, _) = app.open(1, "a.md");
    assert_eq!(&*e.text(), "ngoài");
    e.edit("ngoài, và một đoạn vừa gõ");
    let took = e.accept_reload(&old);
    app.until("yên", || e.in_file());
    drop(e);
    let kept = everything(dir.path());
    assert!(
        !took && kept.contains("một đoạn vừa gõ"),
        "nhận: {took}; còn trên đĩa: {kept:?}"
    );
}

// ---- D14: dời note và thư mục ----

fn moved(app: &App, id: i64, from: &str, to: &str) -> super::Result<PathBuf> {
    wait(app.s.move_note(note(&app.root, id, from), to.into()))
}

fn dir_moved(app: &App, from: &str, to: &str) -> super::Result<()> {
    let project = app.root.join("project");
    wait((app.s).rename_dir(project, "p".into(), from.into(), to.into()))
}

/// Dời note đang gõ dở: chữ đi theo, và gõ tiếp thì vào chỗ mới.
#[test]
fn d14_doi_note_dang_go() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let (mut e, _) = app.open(1, "a.md");
    e.edit("chưa lưu");
    assert_eq!(moved(&app, 1, "a.md", "Chương 1/Bài 2").unwrap(), {
        PathBuf::from("Chương 1/Bài 2/a.md")
    });
    assert_eq!(app.file("Chương 1/Bài 2/a.md"), "chưa lưu");
    assert!(!dir.path().join("project/a.md").exists());
    e.edit("gõ tiếp");
    app.saved("Chương 1/Bài 2/a.md", "gõ tiếp");

    // Trùng tên, kể cả chỉ khác hoa thường: thêm số, không đè
    app.external("A.md", "của người khác");
    assert_eq!(
        moved(&app, 1, "Chương 1/Bài 2/a.md", "").unwrap(),
        PathBuf::from("a (2).md")
    );
    assert_eq!(app.file("A.md"), "của người khác");
    e.edit("gõ nữa");
    app.saved("a (2).md", "gõ nữa");
    assert!(moved(&app, 1, "a (2).md", "../ngoài").is_err());
    assert_eq!(app.file("a (2).md"), "gõ nữa");
}

#[test]
fn d14_doi_ca_thu_muc_khi_dang_go() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let project = dir.path().join("project");
    // Không đặt tên "con": Windows dành riêng tên đó
    std::fs::create_dir_all(project.join("A/nhánh")).unwrap();
    app.external("A/hình.png", "ảnh");
    app.external("A/đóng.md", "note đang đóng");
    let (mut e, _) = app.open(1, "A/nhánh/a.md");
    let (mut other, _) = app.open(2, "Ab.md");
    e.edit("chưa lưu");
    other.edit("tên thư mục là phần đầu của tên này");

    assert!(matches!(
        dir_moved(&app, "A", "A/nhánh/A"),
        Err(NoteError::BadName)
    ));
    std::fs::create_dir(project.join("có sẵn")).unwrap();
    assert!(matches!(
        dir_moved(&app, "A", "Có Sẵn"),
        Err(NoteError::NameTaken)
    ));
    dir_moved(&app, "A", "B/A mới").unwrap();
    assert_eq!(app.file("B/A mới/nhánh/a.md"), "chưa lưu");
    assert_eq!(app.file("B/A mới/hình.png"), "ảnh");
    assert_eq!(app.file("B/A mới/đóng.md"), "note đang đóng");
    assert!(!project.join("A").exists());
    e.edit("gõ tiếp");
    app.saved("B/A mới/nhánh/a.md", "gõ tiếp");
    assert_eq!(app.file("Ab.md"), "tên thư mục là phần đầu của tên này");

    // Chỉ đổi hoa thường, rồi thư mục chưa từng có trên đĩa
    dir_moved(&app, "B/A mới", "B/a Mới").unwrap();
    assert_eq!(app.file("B/a Mới/nhánh/a.md"), "gõ tiếp");
    dir_moved(&app, "không có", "C").unwrap();
    assert!(project.join("C").is_dir());
}

/// Chữ chưa vào được file, đang xung đột, hoặc còn nháp chờ hỏi: không dời, không mất.
#[test]
fn d14_khong_doi_khi_chu_chua_yen() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    std::fs::create_dir(dir.path().join("project/A")).unwrap();
    let (mut e, _) = app.open(1, "A/a.md");
    e.edit("một");
    app.saved("A/a.md", "một");
    app.external("A/a.md", "bản khác");
    e.edit("một hai");
    let r = moved(&app, 1, "A/a.md", "B");
    assert!(matches!(r, Err(NoteError::Unsaved(NoteState::Conflict))));
    assert!(matches!(
        dir_moved(&app, "A", "B"),
        Err(NoteError::Unsaved(NoteState::Conflict))
    ));
    app.until("nháp", || has(&dir.path().join("drafts"), "một hai"));
    app.kill();

    let app = App::new(dir.path());
    let r = moved(&app, 1, "A/a.md", "B");
    assert!(matches!(r, Err(NoteError::HasDraft)), "{r:?}");
    assert!(matches!(
        dir_moved(&app, "A", "B"),
        Err(NoteError::HasDraft)
    ));
    let (_e, drafts) = app.open(1, "A/a.md");
    assert_eq!(drafts.len(), 1);
    assert_eq!(app.file("A/a.md"), "bản khác");
}

/// Chết ở từng bước của lần dời: lần mở sau, chữ vẫn nằm ở đúng một chỗ hoặc trong nháp.
#[test]
fn d14_chet_o_tung_buoc() {
    for whole_dir in [false, true] {
        for at in 0..60 {
            let dir = tempfile::tempdir().unwrap();
            let app = App::new(dir.path());
            std::fs::create_dir(dir.path().join("project/A")).unwrap();
            let (mut e, _) = app.open(1, "A/a.md");
            e.edit("gốc");
            app.saved("A/a.md", "gốc");
            e.edit("gốc và thêm");
            let now = app.fs.steps.load(Ordering::SeqCst);
            app.fs.die_at.store(now + at, Ordering::SeqCst);
            let ok = match whole_dir {
                true => dir_moved(&app, "A", "B").is_ok(),
                false => moved(&app, 1, "A/a.md", "B").is_ok(),
            };
            // Chỉ xét trong một thư mục mỗi lúc, chữ có thể còn ở nháp
            app.until("nháp hoặc file", || {
                app.fs.dead.load(Ordering::SeqCst) || e.in_file()
            });
            let alive = !app.fs.dead.load(Ordering::SeqCst);
            app.kill();
            let app = App::new(dir.path());
            app.pending();
            let (a, b) = (app.file("A/a.md"), app.file("B/a.md"));
            assert!(a.is_empty() != b.is_empty(), "bước {at}: {a:?} {b:?}");
            assert!(format!("{a}{b}").starts_with("gốc"), "bước {at}");
            if ok {
                assert_eq!(b, "gốc và thêm", "bước {at}");
            }
            drop(e);
            if alive {
                break;
            }
            assert!(at < 59, "chưa đi hết các bước");
        }
    }
}

/// App khác dời file sang thư mục khác: lượt quét báo cho đường lưu, gõ tiếp vào chỗ mới.
#[test]
fn d14_theo_file_app_khac_doi() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let (mut e, _) = app.open(1, "a.md");
    e.edit("một");
    app.saved("a.md", "một");
    let p = dir.path().join("project");
    std::fs::create_dir(p.join("A")).unwrap();
    std::fs::rename(p.join("a.md"), p.join("A/a.md")).unwrap();
    wait(app.s.follow(note(dir.path(), 1, "A/a.md"), "a.md".into())).unwrap();
    e.edit("một hai");
    app.saved("A/a.md", "một hai");

    // Cả thư mục con mất: không phải rút ổ, nên hỏi như khi mất file, và tạo lại được
    std::fs::remove_dir_all(p.join("A")).unwrap();
    e.edit("một hai ba");
    app.until("mất file", || e.state() == NoteState::Missing);
    wait(app.s.resolve(NoteId(1), Choice::KeepMine)).unwrap();
    app.saved("A/a.md", "một hai ba");
}

/// Nháp của lần mở trước vẫn được hỏi sau khi app khác đổi tên thư mục chứa note.
#[test]
fn d14_nhap_cu_theo_thu_muc_app_khac_doi() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let p = dir.path().join("project");
    std::fs::create_dir(p.join("X")).unwrap();
    std::fs::write(p.join("X/a.md"), "trên đĩa").unwrap();
    let file = DraftFile {
        version: 1,
        buffer: uuid::Uuid::new_v4(),
        rev: 3,
        project_uuid: "p".into(),
        project_dir: p.clone(),
        note_path: "X/a.md".into(),
        base_hash: None,
        others: vec![],
        reason: "Conflict".into(),
        saved_at_ms: 1,
        text: "chữ chỉ có trong nháp".into(),
    };
    let to = draft_path(&dir.path().join("drafts"), file.buffer, false);
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::write(to, serde_json::to_vec(&file).unwrap()).unwrap();

    let follow = || wait(app.s.follow(note(dir.path(), 1, "Y/a.md"), "X/a.md".into())).unwrap();
    // Chỗ cũ còn file thì nháp là của file đó
    follow();
    assert_eq!(app.pending()[0].file.note_path, Path::new("X/a.md"));
    std::fs::rename(p.join("X"), p.join("Y")).unwrap();
    follow();
    let (e, drafts) = app.open(1, "Y/a.md");
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].file.text, "chữ chỉ có trong nháp");
    drop(e);

    // Đổi tên ngay trong app khi chưa trả lời nháp
    wait(app.s.rename(note(dir.path(), 1, "Y/a.md"), "b".into())).unwrap();
    let (_e, drafts) = app.open(1, "Y/b.md");
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].file.text, "chữ chỉ có trong nháp");
}

/// App chết giữa lúc ghi, rồi app khác đổi tên thư mục: phần ghi dở vẫn được hỏi ở chỗ mới.
#[test]
fn d14_phan_ghi_do_theo_thu_muc_moi() {
    use super::engine::Sidecar;
    use super::text::Hash;
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let p = dir.path().join("project");
    std::fs::create_dir(p.join("Y")).unwrap();
    std::fs::write(p.join("Y/a.md"), "cũ").unwrap();
    let side = Sidecar {
        project_uuid: "p".into(),
        note_path: "X/a.md".into(),
        target: p.join("X/a.md"),
        base: Some(Hash::of("cũ".as_bytes())),
        new: Hash::of("mới".as_bytes()),
    };
    std::fs::write(
        p.join("Y/.~zbook-1.json"),
        serde_json::to_vec(&side).unwrap(),
    )
    .unwrap();
    std::fs::write(p.join("Y/.~zbook-1.tmp"), "mới").unwrap();
    let (_e, drafts) = app.open(1, "Y/a.md");
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].file.text, "mới");
}

#[test]
fn d14_xoa_thu_muc_chi_khi_trong_va_hoan_tac_xoa_note() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let p = dir.path().join("project");
    let make = |rel: &str| wait(app.s.new_dir(p.clone(), rel.into()));
    let drop_dir = |rel: &str| wait(app.s.drop_dir(p.clone(), rel.into()));
    make("A/B").unwrap();
    assert!(matches!(make("a"), Err(NoteError::NameTaken)));
    assert!(make("../x").is_err());
    assert!(!drop_dir("A").unwrap());
    app.external("A/B/a.md", "chữ");
    assert!(!drop_dir("A/B").unwrap());
    let d = wait(app.s.delete(note(dir.path(), 1, "A/B/a.md"))).unwrap();
    assert!(drop_dir("A/B").unwrap() && drop_dir("A").unwrap());
    assert!(!p.join("A").exists());
    wait(app.s.undelete(d)).unwrap();
    assert_eq!(app.file("A/B/a.md"), "chữ");
}

#[cfg(unix)]
#[test]
fn d14_khong_di_qua_lien_ket() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::new(dir.path());
    let p = dir.path().join("project");
    let out = dir.path().join("ngoài");
    std::fs::create_dir(&out).unwrap();
    std::fs::write(out.join("thật.md"), "chữ thật").unwrap();
    std::os::unix::fs::symlink(&out, p.join("L")).unwrap();
    std::os::unix::fs::symlink("../ngoài/thật.md", p.join("l.md")).unwrap();
    app.external("a.md", "chữ");
    let into = moved(&app, 1, "a.md", "L");
    assert!(matches!(into, Err(NoteError::NameTaken)));
    assert!(matches!(
        moved(&app, 2, "l.md", "A"),
        Err(NoteError::Linked)
    ));
    assert_eq!(
        (app.file("a.md"), app.file("l.md")),
        ("chữ".into(), "chữ thật".into())
    );
}
