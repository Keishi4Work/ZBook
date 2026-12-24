//! D1 đến D13 (`docs/07` mục 8.5), chạy bằng hai luồng thật và hệ file thật.
//!
//! Nhịp lưu rút còn 1/5 cho nhanh, nên "2 giây" ở tài liệu thành 400 ms ở đây.

use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::drafts::DraftInfo;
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
        (self.s.editor(&o), o.drafts)
    }

    fn pending(&self) -> Vec<DraftInfo> {
        wait(self.s.open_project(self.root.join("project"), "p".into())).unwrap()
    }

    /// Như giết tiến trình: từ đây không gì chạm đĩa nữa.
    fn kill(self) {
        self.fs.dead.store(true, Ordering::SeqCst);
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
    let (s, _ev) = NoteService::start(config(&root, Arc::new(RealFs)));
    s.install_panic_hook();
    let o = wait(s.open(note(&root, 1, "Ghi chú mới.md"))).unwrap();
    let mut e = s.editor(&o);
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

/// Giết sau `after`, trả về mã cuối cùng đã gõ trước lúc chết hơn 400 ms.
fn kill_after(root: &Path, after: Duration) -> Option<String> {
    let mut child = spawn_child(root, "type");
    let out = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        BufReader::new(out)
            .lines()
            .map_while(Result::ok)
            .map(|l| (Instant::now(), l))
            .collect::<Vec<_>>()
    });
    std::thread::sleep(after);
    let killed = Instant::now();
    child.kill().unwrap();
    child.wait().unwrap();
    let lines = reader.join().unwrap();
    lines
        .into_iter()
        .rev()
        .find(|(t, l)| l.starts_with('t') && l.ends_with('.') && *t + BOUND < killed)
        .map(|x| x.1)
}

#[test]
fn d1_d13_giet_tien_trinh_50_lan_khi_dang_go() {
    let next = std::sync::atomic::AtomicU64::new(0);
    let checked = std::sync::atomic::AtomicU64::new(0);
    std::thread::scope(|s| {
        for _ in 0..5 {
            s.spawn(|| {
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    if n >= 50 {
                        return;
                    }
                    let dir = tempfile::tempdir().unwrap();
                    // Rải đều, có lẻ, để rơi vào mọi chỗ của chu kì lưu 300 ms.
                    let after = Duration::from_micros(500_000 + n * 17_377);
                    let last = kill_after(dir.path(), after);
                    let app = App::new(dir.path());
                    let _ = app.pending();
                    if let Some(t) = last {
                        assert!(has(dir.path(), &t), "lần {n}: mất {t}");
                        checked.fetch_add(1, Ordering::Relaxed);
                    }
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
    assert!(checked.load(Ordering::Relaxed) >= 40);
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
        std::thread::sleep(BOUND);
        assert!(has(&dir.path().join("drafts"), "một hai"));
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
                app.fs.before_step(now + step, move || {
                    let there = std::fs::read_to_string(&path).unwrap_or_default();
                    seen.store(there == "bản của tôi", Ordering::SeqCst);
                    // Như Obsidian: ghi file mới rồi đổi tên đè lên.
                    let tmp = path.with_extension("obs");
                    std::fs::write(&tmp, "bản của app khác").unwrap();
                    std::fs::rename(tmp, path).unwrap();
                });
                e.edit("bản của tôi");
                std::thread::sleep(BOUND);
                let ctx = format!("bước {step}, đóng {die}, không tráo {no_exchange}");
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
    assert_eq!(&*e.text(), "> một\n");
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
