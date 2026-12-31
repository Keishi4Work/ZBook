//! Thư viện thật từ đầu tới cuối: kho trên đĩa, worker là chính `zbook --worker`, PDF mẫu trong `tests/fixtures`.

#![allow(
    clippy::single_range_in_vec_init,
    reason = "các trang đã đọc đúng là danh sách khoảng"
)]

use gpui::TestAppContext;
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use zbook::ai::{Site, StoreAi};
use zbook::library::{Backend, StoreLibrary, StoreNotes};
use zbook::listen::{self, StoreListen};
use zbook::log::Log;
use zbook::pdf::Pdfium;
use zbook_ai::model::{ModelProfile, default_model};
use zbook_ai::scripted::Scripted;
use zbook_ai::tutor::{Opened, Tutor};
use zbook_audio::kit::Part;
use zbook_core::anchor::{LinkTarget, TextPos, scan_note};
use zbook_core::gate::{AskAnyway, ReadScope};
use zbook_core::query::Query;
use zbook_core::reading::ReadEvent;
use zbook_core::{DocId, FolderId, NoteId, PageIx};
use zbook_ingest::WorkerCommand;
use zbook_platform::dirs::Dirs;
use zbook_store::doc::DocState;
use zbook_store::index::Match;
use zbook_store::notes::trash_bin::DirTrash;
use zbook_store::{Fts5, Scope, doc, meta, page, search};
use zbook_ui::ai::{AiInfo, AiService, Loading, TurnLog};
use zbook_ui::listen::{Kit, ListenService, Paint, VoiceInfo};
use zbook_ui::model::reading::ReadPlace;
use zbook_ui::model::search::{KindFilter, SearchRequest, SearchScope, SearchStep};
use zbook_ui::service::*;
use zbook_ui::views::note::{
    Choice, DraftChoice, NoteChange, NoteSource, OpenError, OpenNote, SaveState,
};
use zbook_ui::views::pdf::PdfSource;

struct Home {
    dir: tempfile::TempDir,
}

struct Zbook {
    backend: Arc<Backend>,
    library: StoreLibrary,
    events: flume::Receiver<AppEvent>,
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

/// Thiếu PDFium thì bỏ qua test, trừ khi CI đòi phải có.
fn runtime_ready() -> bool {
    match zbook_pdf::check_library() {
        Ok(()) => true,
        Err(e) if std::env::var_os("ZBOOK_REQUIRE_RUNTIME").is_some_and(|v| v == "1") => {
            panic!("{e}")
        }
        Err(e) => {
            eprintln!("bỏ qua: {e}");
            false
        }
    }
}

impl Home {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["pdf", "Tài liệu", "thùng rác"] {
            std::fs::create_dir(dir.path().join(sub)).unwrap();
        }
        Self { dir }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    fn dirs(&self) -> Dirs {
        Dirs {
            config: self.path("config"),
            data: self.path("data"),
            documents: self.path("Tài liệu"),
        }
    }

    /// Chép một PDF mẫu vào `pdf/`.
    fn pdf(&self, name: &str) -> PathBuf {
        let to = self.path("pdf").join(name);
        std::fs::copy(fixture(name), &to).unwrap();
        to
    }

    fn open(&self, cx: &TestAppContext) -> Zbook {
        // Kết quả tới từ luồng thật, nên test phải được phép chờ
        cx.executor().allow_parking();
        let dirs = self.dirs();
        std::fs::create_dir_all(&dirs.data).unwrap();
        let worker = WorkerCommand {
            program: env!("CARGO_BIN_EXE_zbook").into(),
            args: vec!["--worker".into()],
            envs: Vec::new(),
            log: None,
        };
        let trash = Arc::new(DirTrash {
            dir: self.path("thùng rác"),
        });
        let log = Arc::new(Log::open(&dirs.data));
        let (backend, events) = Backend::open(dirs, worker, trash, log).unwrap();
        let library = StoreLibrary::new(backend.clone(), events);
        let events = library.events().unwrap();
        Zbook {
            backend,
            library,
            events,
        }
    }

    fn project(&self, name: &str, pdfs: Vec<PathBuf>) -> NewProject {
        NewProject {
            name: name.into(),
            folder: self.path("Tài liệu/Zbook").join(name),
            pdfs,
        }
    }
}

impl Zbook {
    /// Chờ sự kiện cho tới khi `done`.
    #[track_caller]
    fn until<T>(&self, what: &str, mut done: impl FnMut(AppEvent) -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            match self.events.recv_deadline(end) {
                Ok(event) => {
                    if let Some(v) = done(event) {
                        return v;
                    }
                }
                Err(_) => panic!("chờ quá lâu: {what}"),
            }
        }
    }

    #[track_caller]
    fn until_pdf(&self, id: DocId, want: &DocStatus) -> PdfItem {
        self.until(&format!("{id:?} thành {want:?}"), |e| match e {
            AppEvent::Pdf { item, .. } if item.id == id && item.status == *want => Some(item),
            _ => None,
        })
    }

    fn pages_with(&self, text: &str) -> Vec<(DocId, PageIx)> {
        let query = Query::parse(text);
        let read =
            move |c: &zbook_store::Connection| search::first_hits(&Fts5(c), &query, Scope::All);
        let hits = self.backend.store.read(read).recv().unwrap();
        hits.into_iter().map(|h| (h.doc, h.page)).collect()
    }

    fn notes_with(&self, text: &str) -> usize {
        let query = Query::parse(text);
        let read = move |c: &zbook_store::Connection| {
            search::notes(c, &query, Match::Phrase, Scope::All, None, 10)
        };
        self.backend.store.read(read).recv().unwrap().len()
    }
}

/// Hàng của PDF có tên này.
fn row<'a>(p: &'a ProjectData, title: &str) -> &'a PdfItem {
    p.pdfs
        .iter()
        .find(|d| d.title.as_ref() == title)
        .unwrap_or_else(|| panic!("không thấy {title}"))
}

fn titles(p: &ProjectData) -> Vec<&str> {
    p.notes.iter().map(|n| n.title.as_ref()).collect()
}

/// Khoảng trang duy nhất.
fn only(ranges: &[Range<u32>]) -> Range<u32> {
    assert_eq!(ranges.len(), 1, "{ranges:?}");
    ranges[0].clone()
}

macro_rules! ask {
    ($cx:ident, $app:expr, $method:ident($($arg:expr),*)) => {
        $cx.update(|cx| $app.library.$method($($arg,)* cx)).await
    };
}

#[gpui::test]
async fn a_new_project_becomes_searchable_and_survives_a_restart(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let start = ask!(cx, app, startup()).unwrap();
    assert!(start.projects.is_empty() && start.notice.is_none());

    let files = ["chu-viet.pdf", "scan.pdf", "hong.pdf", "mat-khau.pdf"].map(|f| home.pdf(f));
    let before: Vec<_> = files.iter().map(|f| std::fs::read(f).unwrap()).collect();
    let made = ask!(
        cx,
        app,
        create_project(home.project("Xác suất", files.to_vec()))
    )
    .unwrap();
    let names: Vec<_> = made.pdfs.iter().map(|p| p.title.as_ref()).collect();
    assert_eq!(names, ["chu-viet", "scan", "hong", "mat-khau"]);

    let id = |title| row(&made, title).id;
    // Các file xong theo thứ tự bất kỳ
    let mut left = vec![id("chu-viet"), id("scan"), id("hong"), id("mat-khau")];
    let mut seen_ocr = false;
    app.until("mọi file có kết quả", |e| {
        if let AppEvent::Pdf { item, .. } = e {
            seen_ocr |= matches!(item.status, DocStatus::Ocr { .. } | DocStatus::Queued);
            let end = match item.status {
                DocStatus::Ready => item.id == id("chu-viet") || item.id == id("scan"),
                DocStatus::Broken(_) => item.id == id("hong"),
                DocStatus::Locked => item.id == id("mat-khau"),
                _ => false,
            };
            if end {
                left.retain(|d| *d != item.id);
            }
        }
        left.is_empty().then_some(())
    });
    assert!(seen_ocr, "bản quét phải đi qua OCR");
    assert_eq!(app.pages_with("ky vong co dieu kien")[0].0, id("chu-viet"));
    let scanned = app.pages_with("vị trí cân bằng");
    assert!(scanned.iter().any(|(d, _)| *d == id("scan")), "{scanned:?}");
    let after: Vec<_> = files.iter().map(|f| std::fs::read(f).unwrap()).collect();
    assert_eq!(before, after, "PDF gốc phải còn nguyên");

    let mut layout = SavedLayout {
        split: 0.3,
        ..SavedLayout::default()
    };
    layout.recent.push(ItemId::Pdf(id("scan")));
    let project = made.summary.id;
    ask!(cx, app, save_layout(project, layout.clone())).unwrap();
    let settings = Settings {
        note_serif: true,
        ..Settings::default()
    };
    ask!(cx, app, save_settings(settings.clone())).unwrap();
    ask!(cx, app, mark_finished(project, id("scan"), true)).unwrap();
    app.backend.close();
    drop(app);

    let app = home.open(cx);
    let start = ask!(cx, app, startup()).unwrap();
    assert_eq!(start.settings, settings);
    assert_eq!(start.projects[0].id, project);
    let current = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(current.layout, layout);
    assert_eq!(row(&current, "chu-viet").status, DocStatus::Ready);
    assert_eq!(row(&current, "scan").status, DocStatus::Ready);
    assert!(row(&current, "scan").finished);
    assert_eq!(row(&current, "mat-khau").status, DocStatus::Locked);
    // Lý do hiện cho người đọc, không phải tên lỗi của PDFium
    let broken = |why: &str| why.starts_with("đây không phải PDF");
    assert!(matches!(&row(&current, "hong").status, DocStatus::Broken(why) if broken(why)));
    assert!(row(&current, "scan").page_count > Some(0));
    app.backend.close();
}

impl Zbook {
    #[track_caller]
    fn until_jobs(&self, what: &str, done: impl Fn(&Jobs) -> bool) -> Jobs {
        self.until(what, |e| match e {
            AppEvent::Jobs(jobs) if done(&jobs) => Some(jobs),
            _ => None,
        })
    }
}

/// Tạm dừng còn hiệu lực qua lần mở sau, và chỉ dừng việc nhận dạng chữ.
#[gpui::test]
async fn a_pause_outlives_the_app(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    ask!(cx, app, startup()).unwrap();
    ask!(cx, app, pause_ocr(true)).unwrap();
    let files = ["scan.pdf", "chu-viet.pdf"].map(|f| home.pdf(f)).to_vec();
    let made = ask!(cx, app, create_project(home.project("Sách", files))).unwrap();
    let scan = row(&made, "scan").id;
    let held = |jobs: &Jobs| {
        let [job] = &jobs.docs[..] else { return false };
        jobs.paused && jobs.state == JobState::Ocr && job.id == scan && job.ocr.0 == 0
    };
    let jobs = app.until_jobs("chỉ còn bản quét, đang dừng", held);
    assert!(!jobs.docs[0].busy && jobs.docs[0].ocr.1 > 0, "{jobs:?}");
    assert_eq!(app.pages_with("ky vong co dieu kien").len(), 1);
    app.backend.close();
    drop(app);

    let app = home.open(cx);
    ask!(cx, app, startup()).unwrap();
    let pages = app.until_jobs("vẫn dừng", held).docs[0].ocr.1;
    ask!(cx, app, pause_ocr(false)).unwrap();
    let jobs = app.until_jobs("nhận dạng xong", |jobs| jobs.state == JobState::Idle);
    assert!(!jobs.paused && jobs.docs.is_empty() && jobs.failures == 0);
    assert_eq!(jobs.last_done, Some(("scan".into(), pages)));
    app.backend.close();
}

/// Trang lỗi từ phiên trước vẫn nằm trong bảng, không báo lại như lỗi mới, và thử lại được.
#[gpui::test]
async fn old_failed_pages_can_be_tried_again(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    ask!(cx, app, startup()).unwrap();
    let files = vec![home.pdf("scan.pdf")];
    let made = ask!(cx, app, create_project(home.project("Sách", files))).unwrap();
    let scan = row(&made, "scan").id;
    app.until_pdf(scan, &DocStatus::Ready);
    let slow = zbook_ingest::OcrError::TimedOut.to_string();
    let fail = move |c: &zbook_store::Connection| {
        page::need_ocr(c, scan, PageIx(0), page::OcrReason::NoText)?;
        page::record_failure(c, scan, PageIx(0), &slow)?;
        page::record_failure(c, scan, PageIx(0), &slow)
    };
    app.backend.store.text(fail).recv().unwrap();
    app.backend.close();
    drop(app);

    let app = home.open(cx);
    ask!(cx, app, startup()).unwrap();
    let jobs = app.until_jobs(
        "có trang lỗi",
        |jobs| matches!(&jobs.docs[..], [job] if job.failed == 1 && !job.is_waiting()),
    );
    assert_eq!((jobs.state, jobs.failures), (JobState::Idle, 0));
    let failed = ask!(cx, app, failed_pages(scan)).unwrap();
    let why = zbook_ui::strings::PAGE_TOO_SLOW.into();
    assert_eq!(
        failed,
        [FailedPage {
            page: PageIx(0),
            why
        }]
    );
    ask!(cx, app, retry_pages(scan)).unwrap();
    let jobs = app.until_jobs("hết trang lỗi", |jobs| jobs.docs.is_empty());
    assert_eq!(jobs.last_done, Some(("scan".into(), 1)));
    assert!(ask!(cx, app, failed_pages(scan)).unwrap().is_empty());
    app.backend.close();
}

/// Từ worker đọc file, qua kho, tới bảng mục lục cạnh trang.
#[gpui::test]
async fn the_outline_of_a_file_reaches_its_panel(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let files = ["muc-luc.pdf", "chu-viet.pdf"].map(|f| home.pdf(f));
    let made = ask!(
        cx,
        app,
        create_project(home.project("Sách", files.to_vec()))
    )
    .unwrap();
    let [book, plain] = ["muc-luc", "chu-viet"].map(|title| row(&made, title).id);
    let mut left = vec![book, plain];
    app.until("hai file đọc xong", |e| {
        if let AppEvent::Pdf { item, .. } = e
            && item.status == DocStatus::Ready
        {
            left.retain(|d| *d != item.id);
        }
        left.is_empty().then_some(())
    });
    let backend = &app.backend;
    let pdf = Pdfium::start(
        &backend.draw_marker(),
        backend.store.clone(),
        backend.blocked.clone(),
        &Log::open(&home.dirs().data),
        backend.clone(),
    );
    let items = cx.update(|cx| pdf.outline(book, cx)).await.unwrap();
    let items = items.expect("đã đọc file");
    let got: Vec<_> = (items.iter())
        .map(|h| (h.title.as_ref(), h.level, h.page.map(|p| p.0)))
        .collect();
    let want = [
        ("Chương 1. Mở đầu", 0, Some(0)),
        ("1.1 Biến cố", 1, Some(0)),
        ("1.2 Xác suất", 1, Some(1)),
        ("Chương 2. Kỳ vọng", 0, Some(2)),
    ];
    assert_eq!(got, want);
    assert!((items[3].y - 0.5).abs() < 1e-3);
    let none = cx.update(|cx| pdf.outline(plain, cx)).await.unwrap();
    assert_eq!(none, Some(Vec::new()), "đọc rồi, file không có mục lục");
    let unread = cx.update(|cx| pdf.outline(DocId(99), cx)).await.unwrap();
    assert_eq!(unread, None);
    pdf.close();
    app.backend.close();
}

/// Kệ sách ở trang chủ: có sách trong tóm tắt project, bìa vẽ một lần rồi đọc lại từ đĩa.
#[gpui::test]
async fn the_shelf_has_books_with_covers(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let mut app = home.open(cx);
    ask!(cx, app, startup()).unwrap();
    let files = ["chu-viet", "scan", "muc-luc", "nfd", "xoay", "mat-khau"];
    let files = files.map(|f| home.pdf(&format!("{f}.pdf")));
    let made = home.project("Kệ", files.to_vec());
    let made = ask!(cx, app, create_project(made)).unwrap();
    let [book, locked] = ["chu-viet", "mat-khau"].map(|title| row(&made, title).id);
    app.until_pdf(locked, &DocStatus::Locked);

    let shelf = ask!(cx, app, projects()).unwrap();
    let titles: Vec<_> = shelf[0].books.iter().map(|b| b.title.as_ref()).collect();
    assert_eq!(titles, ["chu-viet", "scan", "muc-luc", "nfd"]);
    assert_eq!(shelf[0].pdf_count, 6);
    assert!(
        ask!(cx, app, cover(book)).unwrap().is_none(),
        "chưa có PDFium"
    );

    let backend = app.backend.clone();
    let pdf = std::rc::Rc::new(Pdfium::start(
        &backend.draw_marker(),
        backend.store.clone(),
        backend.blocked.clone(),
        &Log::open(&home.dirs().data),
        backend.clone(),
    ));
    app.library = app.library.with_covers(pdf.clone());
    let drawn = ask!(cx, app, cover(book)).unwrap().expect("có bìa");
    assert_eq!(drawn.size(0).width.0, 224);
    assert!(ask!(cx, app, cover(locked)).unwrap().is_none());
    let saved: Vec<_> = (std::fs::read_dir(home.path("data/covers")).unwrap())
        .map(|f| f.unwrap().path())
        .collect();
    assert_eq!(saved.len(), 1);

    // PDFium đã tắt và file gốc không còn: bìa vẫn lấy được từ đĩa
    pdf.close();
    std::fs::remove_file(home.path("pdf/chu-viet.pdf")).unwrap();
    let again = ask!(cx, app, cover(book)).unwrap().expect("bìa đã lưu");
    assert_eq!(again.size(0), drawn.size(0));

    // Gỡ project thì lần mở sau dọn bìa
    ask!(cx, app, remove_project(made.summary.id)).unwrap();
    backend.close();
    drop((app, backend));
    let app = home.open(cx);
    ask!(cx, app, startup()).unwrap();
    let start = Instant::now();
    while saved[0].exists() {
        assert!(start.elapsed() < Duration::from_secs(10), "bìa còn nằm lại");
        std::thread::sleep(Duration::from_millis(20));
    }
    app.backend.close();
}

/// Gõ đúng mật khẩu thì trang mở, việc nền cũng đọc được chữ, và mật khẩu không nằm lại trên đĩa.
#[gpui::test]
async fn a_locked_file_opens_with_its_password(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let path = home.pdf("mat-khau.pdf");
    let made = ask!(
        cx,
        app,
        create_project(home.project("Khóa", vec![path.clone()]))
    )
    .unwrap();
    let id = made.pdfs[0].id;
    app.until_pdf(id, &DocStatus::Locked);
    let backend = &app.backend;
    let start = || {
        Pdfium::start(
            &backend.draw_marker(),
            backend.store.clone(),
            backend.blocked.clone(),
            &Log::open(&home.dirs().data),
            backend.clone(),
        )
    };
    let pdf = start();
    let open = async |pdf: &Pdfium, password: Option<&str>, cx: &mut TestAppContext| {
        let password = password.map(str::to_owned);
        let sizes = cx.update(|cx| pdf.open(id, path.clone(), password, cx));
        sizes.await.map(|pages| pages.len())
    };
    use zbook_ui::views::pdf::OpenError::{NeedsPassword, WrongPassword};
    assert_eq!(open(&pdf, None, cx).await, Err(NeedsPassword));
    assert_eq!(open(&pdf, Some("sai"), cx).await, Err(WrongPassword));
    assert!(open(&pdf, Some("zbook"), cx).await.is_ok());
    app.until_pdf(id, &DocStatus::Ready);
    let text = cx.update(|cx| pdf.text(id, PageIx(0), cx)).await.unwrap();
    assert!(!text.expect("đã đọc chữ").chars.is_empty());
    // Gỡ rồi hoàn tác: việc nền quên mật khẩu, tab mở lại không hỏi nữa và nhắc nó
    let project = made.summary.id;
    let unread = move |c: &zbook_store::Connection| {
        c.execute(
            "UPDATE page SET state = 'pending' WHERE doc_id = ?1",
            [id.0],
        )?;
        Ok(())
    };
    ask!(cx, app, remove_pdf(project, id)).unwrap();
    backend.store.text(unread).recv().unwrap();
    ask!(cx, app, restore_pdf(project, id)).unwrap();
    app.until_pdf(id, &DocStatus::Locked);
    assert!(open(&pdf, None, cx).await.is_ok());
    app.until_pdf(id, &DocStatus::Ready);

    // Lần trước đã đọc xong mọi trang: có mật khẩu là xong, không đọc lại từ đầu
    let marked = move |c: &zbook_store::Connection| {
        c.execute("UPDATE page SET tries = 7 WHERE doc_id = ?1", [id.0])?;
        Ok(())
    };
    backend.store.text(marked).recv().unwrap();
    let lock = move |c: &zbook_store::Connection| doc::set_state(c, id, DocState::Locked, None);
    backend.store.user(lock).recv().unwrap();
    assert!(open(&pdf, None, cx).await.is_ok());
    app.until_pdf(id, &DocStatus::Ready);
    let tries = move |c: &zbook_store::Connection| Ok(page::list(c, id)?[0].tries);
    assert_eq!(backend.store.read(tries).recv().unwrap(), 7);

    // "Thử mở lại" một file từng làm sập việc nền: vẫn là hỏng tới khi việc nền mở được
    let break_it = move |c: &zbook_store::Connection| {
        doc::set_state(c, id, DocState::Broken, Some("sập lúc mở"))
    };
    backend.store.user(break_it).recv().unwrap();
    pdf.reopen(id);
    app.until_pdf(id, &DocStatus::Broken("sập lúc mở".into()));
    app.until_pdf(id, &DocStatus::Ready);
    assert_eq!(backend.store.read(tries).recv().unwrap(), 7);
    // Tắt app rồi mở lại thì hỏi
    pdf.close();
    let pdf = start();
    assert_eq!(open(&pdf, None, cx).await, Err(NeedsPassword));
    pdf.close();
    app.backend.close();
}

#[gpui::test]
async fn adding_reports_duplicates_and_skipped_files(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let made = ask!(
        cx,
        app,
        create_project(home.project("A", vec![home.pdf("tron.pdf")]))
    )
    .unwrap();
    let project = made.summary.id;
    let copy = home.path("pdf/bản sao.pdf");
    std::fs::copy(fixture("tron.pdf"), &copy).unwrap();
    std::fs::write(home.path("pdf/ghi.txt"), "").unwrap();
    let paths = vec![copy, home.path("pdf/ghi.txt"), home.pdf("nfd.pdf")];
    let report = ask!(cx, app, add_pdfs(project, paths, None)).unwrap();
    assert_eq!(report.duplicates, [made.pdfs[0].id]);
    assert_eq!(report.skipped, [home.path("pdf/ghi.txt")]);
    let added: Vec<_> = report.added.iter().map(|p| p.title.as_ref()).collect();
    assert_eq!(added, ["nfd"]);
    app.until_pdf(report.added[0].id, &DocStatus::Ready);

    // Gỡ rồi thêm lại: về chỗ cũ, không phải trích chữ lần nữa
    let id = made.pdfs[0].id;
    ask!(cx, app, remove_pdf(project, id)).unwrap();
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(now.pdfs.len(), 1);
    ask!(cx, app, restore_pdf(project, id)).unwrap();
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(now.pdfs[0].id, id);

    let missing = home.path("pdf/không có.pdf");
    let report = ask!(cx, app, add_pdfs(project, vec![missing], None)).unwrap();
    assert_eq!(report, AddReport::default());
    let why = app.until("báo file không đọc được", |e| match e {
        AppEvent::Failed(why) => Some(why),
        _ => None,
    });
    assert!(why.contains("không có"), "{why}");
    let left = app
        .backend
        .store
        .read(|c| meta::get(c, meta::PENDING_IMPORT));
    assert_eq!(left.recv().unwrap(), None);
    app.backend.close();
}

/// N1: tắt app khi đang băm thì lần mở sau thêm nốt.
#[gpui::test]
async fn an_import_cut_short_is_finished_next_time(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let made = ask!(cx, app, create_project(home.project("A", Vec::new()))).unwrap();
    let project = made.summary.id;
    let left = serde_json::json!([{ "project": project.0, "path": home.pdf("nfd.pdf") }]);
    let set = move |c: &zbook_store::Connection| {
        meta::set(c, meta::PENDING_IMPORT, Some(&left.to_string()))
    };
    app.backend.store.user(set).recv().unwrap();
    app.backend.close();
    drop(app);

    let app = home.open(cx);
    let item = app.until("file còn dở", |e| match e {
        AppEvent::PdfAdded { project: p, item } if p == project => Some(item),
        _ => None,
    });
    assert_eq!(item.title.as_ref(), "nfd");
    app.until_pdf(item.id, &DocStatus::Ready);
    app.backend.close();
}

/// Trang chưa làm xong của lần chạy trước được làm nốt, trang đã xong giữ nguyên (N7).
#[gpui::test]
async fn unfinished_pages_continue_after_a_restart(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let made = ask!(
        cx,
        app,
        create_project(home.project("A", vec![home.pdf("chu-viet.pdf")]))
    );
    let id = made.unwrap().pdfs[0].id;
    app.until_pdf(id, &DocStatus::Ready);
    let undo = move |c: &zbook_store::Connection| {
        c.execute_batch(&format!(
            "UPDATE page SET state = 'pending', text = NULL WHERE doc_id = {} AND page = 0;
             UPDATE page SET text_rev = 41 WHERE doc_id = {} AND page = 1;",
            id.0, id.0
        ))?;
        Ok(())
    };
    app.backend.store.text(undo).recv().unwrap();
    app.backend.close();
    drop(app);

    let app = home.open(cx);
    app.until_pdf(id, &DocStatus::Ready);
    let text = |n| {
        let read = app
            .backend
            .store
            .read(move |c| page::text(c, id, PageIx(n)));
        read.recv().unwrap().expect("trang có chữ")
    };
    assert!(text(0).text.contains("Kỳ vọng"));
    assert_eq!(text(1).text_rev, 41, "trang đã xong không được làm lại");
    app.backend.close();
}

#[gpui::test]
async fn a_moved_pdf_is_found_again_only_if_it_is_the_same_file(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let old = home.pdf("nfd.pdf");
    let made = ask!(
        cx,
        app,
        create_project(home.project("A", vec![old.clone()]))
    )
    .unwrap();
    let (project, id) = (made.summary.id, made.pdfs[0].id);
    app.until_pdf(id, &DocStatus::Ready);

    let new = home.path("chỗ mới.pdf");
    explorer::rename(&old, &new).unwrap();
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(now.pdfs[0].status, DocStatus::Missing);
    // File khác thì chưa nối vào đâu cả, chỉ hỏi
    let other = home.pdf("tron.pdf");
    let asks = ask!(cx, app, relocate_pdf(project, id, other.clone())).unwrap();
    assert_eq!((asks.path, asks.status), (other, DocStatus::Changed));
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(now.pdfs[0].status, DocStatus::Changed);
    let back = ask!(cx, app, relocate_pdf(project, id, new.clone())).unwrap();
    assert_eq!((back.path, back.status), (new, DocStatus::Ready));
    app.backend.close();
}

#[gpui::test]
async fn notes_follow_the_files_in_the_folder(cx: &mut TestAppContext) {
    let home = Home::new();
    let new = home.project("Ghi", Vec::new());
    std::fs::create_dir_all(&new.folder).unwrap();
    let file = |name: &str| new.folder.join(name);
    std::fs::write(file("có sẵn.md"), "nội dung từ trước").unwrap();
    let app = home.open(cx);
    let folder = ask!(cx, app, note_folder("Ghi", None)).unwrap();
    assert_eq!(
        (folder.path, folder.existing_notes),
        (new.folder.clone(), 1)
    );
    let made = ask!(cx, app, create_project(new.clone())).unwrap();
    let project = made.summary.id;
    assert_eq!(titles(&made), ["có sẵn"]);
    assert_eq!(app.notes_with("noi dung tu truoc"), 1);

    let note = ask!(cx, app, create_note(project, "Kỳ vọng".into(), None)).unwrap();
    assert_eq!(note.path, file("Kỳ vọng.md"));
    assert_eq!(std::fs::read(&note.path).unwrap(), b"");
    let second = ask!(cx, app, create_note(project, "Kỳ vọng".into(), None)).unwrap();
    assert_eq!(second.title.as_ref(), "Kỳ vọng (2)");

    // Sửa, đổi tên và thêm bằng app khác
    std::fs::write(&note.path, "phép chiếu trực giao").unwrap();
    let renamed = app.until("nội dung mới", |e| match e {
        AppEvent::Notes { items, .. } => (app.notes_with("trực giao") == 1).then_some(items),
        _ => None,
    });
    assert_eq!(renamed.len(), 3);
    explorer::rename(&note.path, file("Đổi ngoài.md")).unwrap();
    std::fs::remove_file(&second.path).unwrap();
    let items = app.until("đổi tên ngoài app", |e| match e {
        AppEvent::Notes { items, .. } if items.len() == 2 => Some(items),
        _ => None,
    });
    let same = items
        .iter()
        .find(|n| n.id == note.id)
        .expect("vẫn là note cũ");
    assert_eq!(same.title.as_ref(), "Đổi ngoài");

    // Đổi tên trong app
    let taken = ask!(
        cx,
        app,
        rename_item(project, ItemId::Note(note.id), "có sẵn".into())
    );
    assert!(taken.is_err());
    ask!(
        cx,
        app,
        rename_item(project, ItemId::Note(note.id), "Chiếu".into())
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(file("Chiếu.md")).unwrap(),
        "phép chiếu trực giao"
    );

    ask!(cx, app, trash_note(project, note.id)).unwrap();
    assert!(!file("Chiếu.md").exists());
    assert_eq!(
        std::fs::read_dir(home.path("thùng rác")).unwrap().count(),
        1
    );
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(titles(&now), ["có sẵn"]);
    assert_eq!(app.notes_with("trực giao"), 0);
    app.backend.close();
}

#[gpui::test]
async fn a_lost_folder_does_not_delete_the_notes(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let new = home.project("Ổ rời", Vec::new());
    let made = ask!(cx, app, create_project(new.clone())).unwrap();
    let project = made.summary.id;
    let note = ask!(cx, app, create_note(project, "Một".into(), None)).unwrap();
    let away = home.path("tạm");
    explorer::rename(&new.folder, &away).unwrap();
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert!(now.summary.folder_missing);
    assert_eq!(titles(&now), ["Một"]);
    explorer::rename(&away, &new.folder).unwrap();
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(now.notes[0].id, note.id);
    app.backend.close();
}

#[gpui::test]
async fn an_unmounted_folder_does_not_delete_the_notes(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let new = home.project("Ổ gắn", Vec::new());
    let made = ask!(cx, app, create_project(new.clone())).unwrap();
    let project = made.summary.id;
    let note = ask!(cx, app, create_note(project, "Một".into(), None)).unwrap();
    std::fs::write(&note.path, "vẫn còn").unwrap();
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(titles(&now), ["Một"]);

    // `project.json` được ghi sau một giây
    let end = Instant::now() + Duration::from_secs(20);
    while !new.folder.join(".zbook/project.json").is_file() {
        assert!(Instant::now() < end, "project.json chưa được ghi");
        std::thread::sleep(Duration::from_millis(50));
    }

    // Điểm gắn của ổ đã tháo: thư mục có đó nhưng rỗng
    let away = home.path("tạm");
    explorer::rename(&new.folder, &away).unwrap();
    std::fs::create_dir(&new.folder).unwrap();
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(titles(&now), ["Một"]);
    // Qua cả lần tự ghi `project.json`: nó không được làm thư mục trống trông như thật
    std::thread::sleep(Duration::from_millis(1500));
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(titles(&now), ["Một"]);
    assert_eq!(std::fs::read_dir(&new.folder).unwrap().count(), 0);

    explorer::remove_dir(&new.folder).unwrap();
    explorer::rename(&away, &new.folder).unwrap();
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(now.notes[0].id, note.id);

    // Xóa ngoài app rồi lấy lại từ Thùng rác: vẫn là note cũ
    explorer::rename(&note.path, home.path("Một.md")).unwrap();
    assert!(titles(&ask!(cx, app, open_project(project)).unwrap()).is_empty());
    explorer::rename(home.path("Một.md"), &note.path).unwrap();
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(now.notes[0].id, note.id);
    assert_eq!(app.notes_with("vẫn còn"), 1);
    app.backend.close();
}

/// Windows và macOS không phân biệt hoa thường nên không dựng được cảnh này ở đó.
#[cfg(unix)]
#[gpui::test]
async fn names_that_differ_only_in_case_stay_with_their_note(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let new = home.project("Hoa", Vec::new());
    let file = |name: &str| new.folder.join("Ghi chú").join(name);
    let project = ask!(cx, app, create_project(new.clone()))
        .unwrap()
        .summary
        .id;
    let note = ask!(cx, app, create_note(project, "bài".into(), None)).unwrap();
    std::fs::write(&note.path, "của bài").unwrap();

    // File khác tên hoa thường xuất hiện cạnh note đang có và đứng trước nó theo tên
    std::fs::write(file("Bài.md"), "của file kia").unwrap();
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(titles(&now), ["bài"]);
    assert_eq!(app.notes_with("của bài"), 1);

    std::fs::remove_file(file("Bài.md")).unwrap();
    explorer::rename(file("bài.md"), file("BÀI.md")).unwrap();
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(titles(&now), ["BÀI"]);
    assert_eq!(now.notes[0].id, note.id);
    assert_eq!(now.notes[0].path, file("BÀI.md"));
    assert_eq!(std::fs::read_to_string(file("BÀI.md")).unwrap(), "của bài");
    app.backend.close();
}

#[cfg(unix)]
#[gpui::test]
async fn a_pdf_whose_name_is_not_text_is_skipped(cx: &mut TestAppContext) {
    use std::os::unix::ffi::OsStrExt;
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let good = home.pdf("chu-viet.pdf");
    let odd = home
        .path("pdf")
        .join(std::ffi::OsStr::from_bytes(b"s\xe1ch.pdf"));
    std::fs::copy(&good, &odd).unwrap();
    let made = ask!(
        cx,
        app,
        create_project(home.project("Tên lạ", vec![good, odd.clone()]))
    )
    .unwrap();
    assert_eq!(made.pdfs.len(), 1);
    let again = ask!(cx, app, add_pdfs(made.summary.id, vec![odd.clone()], None)).unwrap();
    assert_eq!(again.skipped, [odd]);
    app.backend.close();
}

#[gpui::test]
async fn a_pdf_that_changed_before_it_was_read_says_so(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let path = home.pdf("chu-viet.pdf");
    let made = ask!(
        cx,
        app,
        create_project(home.project("Đổi", vec![path.clone()]))
    )
    .unwrap();
    let id = made.pdfs[0].id;
    app.until_pdf(id, &DocStatus::Ready);
    app.backend
        .store
        .user(move |c| {
            c.execute("UPDATE doc SET state = 'checking'", [])?;
            Ok(())
        })
        .recv()
        .unwrap();
    app.backend.close();
    std::fs::copy(fixture("scan.pdf"), &path).unwrap();

    let app = home.open(cx);
    let why = DocStatus::Changed;
    let project = made.summary.id;
    let now = ask!(cx, app, open_project(project)).unwrap();
    if now.pdfs[0].status != why {
        app.until_pdf(id, &why);
    }
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(now.pdfs[0].status, why, "mở lại vẫn nói đúng");
    // Kể cả khi trước đó file bị coi là hỏng, hay đang nhận dạng dở
    let half = move |c: &zbook_store::Connection| {
        c.execute("UPDATE page SET state = 'need_ocr'", [])?;
        Ok(())
    };
    app.backend.store.text(half).recv().unwrap();
    for (state, reason) in [(DocState::Broken, Some("cụt")), (DocState::Ok, None)] {
        let set = move |c: &zbook_store::Connection| doc::set_state(c, id, state, reason);
        app.backend.store.user(set).recv().unwrap();
        let now = ask!(cx, app, open_project(project)).unwrap();
        assert_eq!(now.pdfs[0].status, why, "{state:?}");
    }
    app.backend.close();
}

/// Bản biên dịch lại của một tài liệu: hỏi trước, rồi giữ tiến độ, đoạn còn vướng và liên kết trong ghi chú.
#[gpui::test]
async fn a_changed_pdf_takes_over_when_asked(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let path = home.pdf("chu-viet.pdf");
    let new = home.project("Bản mới", vec![path.clone()]);
    let made = ask!(cx, app, create_project(new)).unwrap();
    let (project, id, link) = (made.summary.id, made.pdfs[0].id, made.pdfs[0].link);
    app.until_pdf(id, &DocStatus::Ready);
    let marks = vec![Mark {
        doc: id,
        pages: 0..3,
        mark: PageMark::Read,
    }];
    ask!(cx, app, mark_pages(project, marks)).unwrap();
    let at = |ch| TextPos {
        page: PageIx(0),
        ch,
    };
    ask!(cx, app, mark_stuck(id, (at(0), at(6)), "Kỳ vọng".into())).unwrap();

    // Sửa ngay lúc app đang mở; quay lại cửa sổ thì biết
    let put = |name: &str| std::fs::copy(fixture(name), &path).unwrap();
    put("nfd.pdf");
    app.library.check_files();
    let asked = app.until_pdf(id, &DocStatus::Changed);
    assert_eq!((asked.path, asked.link), (path.clone(), link));
    assert_eq!(app.pages_with("ky vong co dieu kien").len(), 1);
    // Trả lại bản cũ thì thôi hỏi
    put("chu-viet.pdf");
    app.library.check_files();
    let back = app.until_pdf(id, &DocStatus::Ready);
    assert_eq!(back.read, [0..3]);
    // File bị dời đi rồi trở về cũng vậy
    let aside = home.path("tạm.pdf");
    explorer::rename(&path, &aside).unwrap();
    app.library.check_files();
    app.until_pdf(id, &DocStatus::Missing);
    explorer::rename(&aside, &path).unwrap();
    app.library.check_files();
    app.until_pdf(id, &DocStatus::Ready);

    put("muc-luc.pdf");
    app.library.check_files();
    app.until_pdf(id, &DocStatus::Changed);
    let taken = ask!(cx, app, replace_pdf(project, id)).unwrap();
    assert_eq!(taken.id, id);
    let now = app.until_pdf(id, &DocStatus::Ready);
    assert_eq!((now.page_count, now.read), (Some(4), vec![0..3]));
    assert_eq!((now.old_links, now.link == link), (vec![link], false));
    assert_eq!(app.pages_with("giao trinh mau").len(), 4);
    assert_eq!(app.pages_with("ky vong co dieu kien"), []);
    assert_eq!(ask!(cx, app, stuck(id)).unwrap().len(), 1);
    let whole = LinkTarget {
        doc_prefix: link,
        start: at(0),
        end: at(0),
        text_rev: 1,
    };
    let from = ask!(cx, app, quote_source(whole, String::new())).unwrap();
    assert_eq!(from.expect("liên kết cũ còn dẫn tới file").doc, id);

    // Bản ngắn hơn: trang thừa không tính vào tiến độ
    put("nfd.pdf");
    app.library.check_files();
    app.until_pdf(id, &DocStatus::Changed);
    ask!(cx, app, replace_pdf(project, id)).unwrap();
    let short = app.until_pdf(id, &DocStatus::Ready);
    assert_eq!((short.page_count, short.read), (Some(1), vec![0..1]));
    app.backend.close();
    drop(app);

    let app = home.open(cx);
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(now.pdfs.len(), 1, "project.json không làm bản cũ sống lại");
    assert_eq!(now.pdfs[0].status, DocStatus::Ready);
    app.backend.close();
}

/// Bản mới đã được thêm riêng trước đó: bấm "Dùng bản mới" thì hai hàng nhập làm một.
#[gpui::test]
async fn a_changed_pdf_merges_into_the_one_with_that_content(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let (path, other) = (home.pdf("nfd.pdf"), home.pdf("muc-luc.pdf"));
    let new = home.project("Hai bản", vec![path.clone(), other]);
    let made = ask!(cx, app, create_project(new)).unwrap();
    let project = made.summary.id;
    let (old, kept) = (row(&made, "nfd").id, row(&made, "muc-luc").id);
    let mut left = vec![old, kept];
    app.until("cả hai đọc xong", |e| {
        if let AppEvent::Pdf { item, .. } = e
            && item.status == DocStatus::Ready
        {
            left.retain(|id| *id != item.id);
        }
        left.is_empty().then_some(())
    });
    let marks = vec![Mark {
        doc: old,
        pages: 0..1,
        mark: PageMark::Read,
    }];
    ask!(cx, app, mark_pages(project, marks)).unwrap();
    std::fs::copy(fixture("muc-luc.pdf"), &path).unwrap();
    app.library.check_files();
    app.until_pdf(old, &DocStatus::Changed);
    let item = ask!(cx, app, replace_pdf(project, old)).unwrap();
    assert_eq!((item.id, item.status), (kept, DocStatus::Ready));
    assert_eq!(item.read, [0..1]);
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(now.pdfs.iter().map(|p| p.id).collect::<Vec<_>>(), [kept]);
    app.backend.close();
}

#[gpui::test]
async fn a_companion_note_is_made_once(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let made = ask!(
        cx,
        app,
        create_project(home.project("A", vec![home.pdf("nfd.pdf")]))
    )
    .unwrap();
    let (project, pdf) = (made.summary.id, made.pdfs[0].id);
    let first = ask!(cx, app, companion_note(project, pdf)).unwrap();
    assert_eq!(first.title.as_ref(), "Ghi chú nfd");
    let again = ask!(cx, app, companion_note(project, pdf)).unwrap();
    assert_eq!(first.id, again.id);

    // Cùng thư mục thì không tạo project thứ hai
    let twice = NewProject {
        name: "B".into(),
        ..home.project("A", Vec::new())
    };
    assert!(ask!(cx, app, create_project(twice)).is_err());
    ask!(cx, app, remove_project(project)).unwrap();
    assert!(ask!(cx, app, startup()).unwrap().projects.is_empty());
    assert!(first.path.is_file(), "gỡ project không đụng file nào");
    let back = ask!(cx, app, adopt_project(made.summary.folder.clone())).unwrap();
    assert_eq!((back.summary.id, back.pdfs.len()), (project, 1));
    app.backend.close();
}

#[gpui::test]
async fn a_quote_reaches_the_note_and_leads_back(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let made = ask!(
        cx,
        app,
        create_project(home.project("Trích", vec![home.pdf("chu-viet.pdf")]))
    )
    .unwrap();
    let (project, pdf) = (made.summary.id, made.pdfs[0].id);
    app.until_pdf(pdf, &DocStatus::Ready);
    let at = |ch| TextPos {
        page: PageIx(0),
        ch,
    };
    let span = (at(0), at(20));
    let Excerpt { block, changed } = ask!(cx, app, excerpt(project, pdf, span)).unwrap();
    // Trang có trích dẫn là trang đã đọc
    assert_eq!(only(&changed[0].read), 0..1);
    let links = scan_note(&block);
    assert_eq!(links.len(), 1, "{block}");
    assert!(
        block.contains("](zbook://doc/") && links[0].quote.len() > 5,
        "{block}"
    );
    assert!(ask!(cx, app, excerpt(project, pdf, (at(5), at(5)))).is_err());

    // Chưa có ghi chú kèm thì tạo; lần sau nối tiếp vào cuối
    let first = ask!(cx, app, quote_to_companion(project, pdf, block.clone())).unwrap();
    assert!(first.written);
    let again = ask!(cx, app, quote_to_companion(project, pdf, block.clone())).unwrap();
    assert_eq!((again.note.id, again.written), (first.note.id, true));
    let path = first.note.path;
    wait_for("hai đoạn trong file", || {
        read(&path) == format!("{block}\n\n{block}\n\n")
    });
    // Đang có trình soạn: để giao diện chèn, không ghi chen vào file
    let notes = StoreNotes::new(app.backend.clone());
    let open = cx
        .update(|cx| notes.open(first.note.id, cx))
        .await
        .ok()
        .unwrap();
    let live = ask!(cx, app, quote_to_companion(project, pdf, block.clone())).unwrap();
    assert!(!live.written);
    assert_eq!(read(&path), &*open.text);
    drop(open);

    // Từ liên kết về đúng đoạn, kể cả khi chữ của trang đã được nhận dạng lại
    let (link, quote) = (links[0].target, links[0].quote.clone());
    let source = ask!(cx, app, quote_source(link, quote.clone())).unwrap();
    let source = source.expect("còn PDF");
    assert_eq!((source.doc, source.passage), (pdf, Some(span)));
    let old = LinkTarget {
        text_rev: link.text_rev + 7,
        start: at(3),
        end: at(23),
        ..link
    };
    let moved = ask!(cx, app, quote_source(old, quote)).unwrap();
    assert_eq!(moved.and_then(|s| s.passage), Some(span));
    let lost = ask!(
        cx,
        app,
        quote_source(old, "không có câu này ở đâu cả".into())
    )
    .unwrap();
    assert_eq!(lost.map(|s| (s.page, s.passage)), Some((PageIx(0), None)));
    let gone = LinkTarget {
        doc_prefix: [7; 8],
        ..link
    };
    assert_eq!(
        ask!(cx, app, quote_source(gone, String::new())).unwrap(),
        None
    );
    app.backend.close();
}

#[gpui::test]
async fn stuck_passages_and_own_words_survive_a_restart(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let new = home.project("Vướng", vec![home.pdf("chu-viet.pdf")]);
    let made = ask!(cx, app, create_project(new)).unwrap();
    let (project, pdf) = (made.summary.id, made.pdfs[0].id);
    app.until_pdf(pdf, &DocStatus::Ready);
    let at = |ch| TextPos {
        page: PageIx(0),
        ch,
    };
    let span = (at(0), at(20));
    let id = ask!(cx, app, mark_stuck(pdf, span, String::new())).unwrap();
    let marks = ask!(cx, app, stuck(pdf)).unwrap();
    let [mark] = &marks[..] else {
        panic!("{marks:?}")
    };
    assert_eq!((mark.id, (mark.start, mark.end)), (id, span));
    // Câu mà thẻ đã dẫn: tìm trong trang, ra đúng đoạn đó nên vẫn là một dấu
    let Excerpt { block, .. } = ask!(cx, app, excerpt(project, pdf, span)).unwrap();
    let quote = scan_note(&block)[0].quote.clone();
    assert!(mark.quote.split_whitespace().eq(quote.split_whitespace()));
    let start = (at(0), at(0));
    assert_eq!(ask!(cx, app, mark_stuck(pdf, start, quote)).unwrap(), id);
    let none = "không có câu này ở đâu cả".to_owned();
    assert!(ask!(cx, app, mark_stuck(pdf, start, none)).is_err());

    let note = ask!(cx, app, create_note(project, "Của tôi".into(), None)).unwrap();
    let words = |said: &str, parent| Attempt {
        doc: pdf,
        span,
        said: said.into(),
        parent,
        note: Some(note.id),
        headline: Some("conflict"),
        result: Some(r#"{"claims":[]}"#.into()),
    };
    let first = ask!(cx, app, save_attempt(project, words("lần đầu", None))).unwrap();
    let again = words("lần sau", Some(first.id));
    let again = ask!(cx, app, save_attempt(project, again)).unwrap();
    assert_ne!(first.id, again.id);
    assert_eq!((first.expressed, again.expressed), (1, 1), "cùng một đoạn");
    app.backend.close();
    drop(app);

    let app = home.open(cx);
    let opened = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(opened.expressed, 1);
    let data = ask!(cx, app, progress(project)).unwrap();
    let [passage] = &data.passages[..] else {
        panic!("{:?}", data.passages)
    };
    assert_eq!(passage.said.as_deref(), Some("lần sau"));
    assert!(passage.stuck);
    // Bấm vào đó thì về đúng đoạn
    let (link, text) = (passage.link, passage.text.to_string());
    let source = ask!(cx, app, quote_source(link, text)).unwrap().unwrap();
    assert_eq!((source.doc, source.passage), (pdf, Some(span)));
    ask!(cx, app, set_stuck(passage.id, false)).unwrap();
    assert!(ask!(cx, app, stuck(pdf)).unwrap().is_empty());
    app.backend.close();
}

#[gpui::test]
async fn search_and_progress_use_the_real_store(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    ask!(cx, app, startup()).unwrap();
    let files = ["chu-viet.pdf", "muc-luc.pdf"].map(|f| home.pdf(f));
    let made = ask!(cx, app, create_project(home.project("p", files.to_vec()))).unwrap();
    let project = made.summary.id;
    let (viet, toc) = (row(&made, "chu-viet").id, row(&made, "muc-luc").id);
    let mut left = vec![viet, toc];
    app.until("đọc xong chữ", |e| {
        if let AppEvent::Pdf { item, .. } = e
            && item.status == DocStatus::Ready
        {
            left.retain(|d| *d != item.id);
        }
        left.is_empty().then_some(())
    });

    let request = |text: &str| SearchRequest {
        project,
        query: Query::parse(text),
        kind: KindFilter::All,
        scope: SearchScope::Project,
        step: SearchStep::Ranked,
    };
    let found = ask!(cx, app, search(request("ky vong"))).unwrap();
    assert_eq!(found.groups[0].item, ItemId::Pdf(viet));
    let hit = &found.groups[0].hits[0];
    assert_eq!(hit.page, Some(PageIx(0)));
    assert_eq!(&hit.text[hit.marks[0].clone()], "Kỳ vọng");
    let query = Query::parse("trang");
    let places = ask!(cx, app, find_in_file(ItemId::Pdf(toc), query)).unwrap();
    assert_eq!(places.len(), 4);
    let toc_pages = ask!(cx, app, search(request("giáo trình mẫu"))).unwrap();
    let key = toc_pages.groups[0].key();
    let rest = ask!(cx, app, search_more(request("giáo trình mẫu"), key, 1)).unwrap();
    assert_eq!(rest.len(), 3);

    for text in ["ky vong", "trang"] {
        ask!(cx, app, remember_search(text.to_owned())).unwrap();
    }
    ask!(cx, app, forget_search(Some("trang".to_owned()))).unwrap();
    assert_eq!(ask!(cx, app, recent_searches()).unwrap(), ["ky vong"]);

    let data = ask!(cx, app, progress(project)).unwrap();
    assert_eq!(data.chapters.len(), 1);
    assert_eq!(data.chapters(toc).len(), 2);
    assert_eq!(data.chapters(toc)[0].title, "Chương 1. Mở đầu");

    let mark = |pages, mark| Mark {
        doc: toc,
        pages,
        mark,
    };
    let marks = vec![mark(0..3, PageMark::Read), mark(0..1, PageMark::Skip)];
    let changed = ask!(cx, app, mark_pages(project, marks)).unwrap();
    assert_eq!(changed.len(), 1);
    assert_eq!(only(&changed[0].read), 0..3);
    assert_eq!(only(&changed[0].skipped), 0..1);
    assert_eq!(changed[0].percent(), Some(67));
    let page = PageIx(1);
    let events = vec![
        ReadEvent::Dwell {
            doc: viet,
            page,
            add_ms: 700,
        },
        ReadEvent::PageBecameRead { doc: viet, page },
    ];
    let changed = ask!(cx, app, record_reading(project, events)).unwrap();
    assert_eq!(only(&changed[0].read), 1..2);
    app.backend.close();
    drop(app);

    // Mở lại: tiến độ và lần tìm còn nguyên
    let app = home.open(cx);
    ask!(cx, app, startup()).unwrap();
    let current = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(only(&row(&current, "muc-luc").skipped), 0..1);
    assert_eq!(only(&row(&current, "chu-viet").read), 1..2);
    assert_eq!(ask!(cx, app, dwell(viet)).unwrap(), [(page, 700)]);
    assert_eq!(ask!(cx, app, recent_searches()).unwrap(), ["ky vong"]);
    app.backend.close();
}

/// 05 AI-03 và N12 trên kho thật: trang chưa đọc chỉ được kể tên cho tới khi người học bấm.
#[gpui::test]
async fn a_typed_question_only_reads_what_was_read(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    ask!(cx, app, startup()).unwrap();
    let made = home.project("p", vec![home.pdf("chu-viet.pdf")]);
    let made = ask!(cx, app, create_project(made)).unwrap();
    let (project, viet) = (made.summary.id, row(&made, "chu-viet").id);
    app.until_pdf(viet, &DocStatus::Ready);
    let dirs = home.dirs();
    let log = Arc::new(Log::open(&dirs.data));
    let ai = StoreAi::start(app.backend.clone(), &dirs, log, Site::default()).unwrap();
    let source = ai.library(project);
    // Không soạn sẵn câu trả lời nào: gọi model là hỏng
    let tutor = Tutor::new(Arc::new(Scripted::new(Vec::new())), true);
    let question = "Kỳ vọng có điều kiện là gì?";

    let opened = tutor.open(&*source, question, ReadScope::ReadOnly).await;
    let Ok(Opened::Unread(pages)) = opened else {
        panic!("phải nhắc là chưa đọc");
    };
    assert_eq!((pages[0].doc, pages[0].page), (viet, PageIx(0)));
    let clicked = ReadScope::AllForThisQuestion(AskAnyway::from_click());
    let opened = tutor.open(&*source, question, clicked).await;
    let Ok(Opened::Ready { passages, .. }) = opened else {
        panic!("đã bấm thì phải đọc được");
    };
    assert!(!passages.passages()[0].source.is_read);

    let read = ReadEvent::PageBecameRead {
        doc: viet,
        page: PageIx(0),
    };
    ask!(cx, app, record_reading(project, vec![read])).unwrap();
    let opened = tutor.open(&*source, question, ReadScope::ReadOnly).await;
    let Ok(Opened::Ready { passages, .. }) = opened else {
        panic!("trang đã đọc thì hỏi được");
    };
    let found = &passages.passages()[0];
    // Câu ngắt dòng trên trang tới model thành một câu liền
    assert!(found.source.is_read, "{:?}", found.text);
    assert!(
        found
            .text
            .contains("Kỳ vọng có điều kiện là phép chiếu trực giao.")
    );

    let at = |ch| TextPos {
        page: PageIx(0),
        ch,
    };
    let selected = cx.update(|cx| ai.selected(viet, (at(3), at(7)), cx));
    let selected = selected.await.unwrap();
    assert!(found.text.contains(&selected.term) && !selected.cut);
    let whole = &selected.exact.passages()[0].text;
    assert!(whole.contains(&selected.term) && selected.exact.len() == 1);

    ai.log(TurnLog {
        project,
        op: "define",
        session: "phien".into(),
        turn: 1,
        trigger: "start",
        attempt: None,
        doc: viet,
        span: Some((at(3), at(7))),
        input: Some("tu".into()),
        output: "[]".into(),
        outcome: "answered",
        pages: vec![found.source],
        took_ms: 5,
    });
    let logged = || {
        let row = app.backend.store.read(|c| {
            let sql = "SELECT count(*), max(anchor_json ->> '$.quote') FROM ai_turn WHERE page = 0";
            Ok(c.query_row(sql, [], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?)))?)
        });
        row.recv().unwrap()
    };
    let started = Instant::now();
    let mut row: (i64, Option<String>) = logged();
    while row.0 == 0 && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
        row = logged();
    }
    assert_eq!(row.1.as_deref(), Some(&*selected.term));

    // File không có mục lục: tóm tắt trang đang đọc, hoặc cả file
    let section = |question: &str| {
        let question = question.to_owned();
        cx.update(|cx| ai.section(viet, (PageIx(0), 0.3), question, cx))
    };
    let (page, whole) = (section("Tóm tắt giúp tôi"), section("Tóm tắt cả file"));
    let (page, whole) = (page.await.unwrap(), whole.await.unwrap());
    assert_eq!((page.title, page.pages), (None, 0..1));
    let text = &page.target.pages[0];
    assert!(text.source.is_read && text.text.contains("phép chiếu trực giao"));
    assert!(page.target.outline.is_empty());
    assert_eq!(whole.pages.start, 0);
    assert!(whole.pages.len() >= whole.target.pages.len());
    ai.close();
    app.backend.close();
}

fn digest(body: &[u8]) -> String {
    let digest = Sha256::digest(body);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn direct() -> reqwest::Result<reqwest::Client> {
    zbook_ai::download::client()?;
    reqwest::Client::builder().no_proxy().build()
}

fn site(files: &'static [(&str, Vec<u8>)]) -> Site {
    let at = serve(files);
    let models = files.iter().map(|(name, body)| ModelProfile {
        id: (*name).into(),
        name: name.to_uppercase(),
        file: format!("{name}.gguf"),
        url: format!("http://{at}/{name}"),
        size: body.len() as u64,
        sha256: digest(body),
        ..default_model().clone()
    });
    Site {
        models: Vec::leak(models.collect()),
        client: direct,
    }
}

/// Trang tải trên máy này. Lần nối đầu tiên gửi nửa file rồi im.
fn serve(files: &'static [(&str, Vec<u8>)]) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for to in listener.incoming() {
            let mut to = to.unwrap();
            let mut lines = BufReader::new(to.try_clone().unwrap()).lines();
            let head: Vec<String> = (lines.by_ref())
                .map_while(Result::ok)
                .take_while(|line| !line.is_empty())
                .collect();
            // Bên tải bỏ kết nối giữa chừng
            if head.is_empty() {
                continue;
            }
            let find = |key: &str| head.iter().find_map(|line| line.strip_prefix(key));
            let (_, body) = (files.iter())
                .find(|(name, _)| head[0].contains(&format!("/{name} ")))
                .unwrap();
            let from = find("range: bytes=").and_then(|r| r.strip_suffix('-')?.parse().ok());
            let (from, code): (usize, _) = match from {
                Some(from) => (from, "206 Partial Content"),
                None => (0, "200 OK"),
            };
            let (part, end) = (&body[from..], body.len() - 1);
            let head = format!(
                "HTTP/1.1 {code}\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{end}/{}\r\n\r\n",
                part.len(),
                body.len(),
            );
            let _ = to.write_all(head.as_bytes());
            if held.is_empty() {
                let _ = to.write_all(&part[..part.len() / 2]);
                held.push(to);
            } else {
                let _ = to.write_all(part);
            }
        }
    });
    at
}

fn until(ai: &StoreAi, what: &str, done: impl Fn(&AiInfo) -> bool) -> AiInfo {
    let start = Instant::now();
    loop {
        let info = ai.info();
        if done(&info) {
            return info;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{what}: {info:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[gpui::test]
async fn a_model_is_loaded_paused_and_put_to_use(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let dirs = home.dirs();
    let files: Vec<(&str, Vec<u8>)> = ["bon", "bolt"]
        .map(|name| (name, name.repeat(50_000).into_bytes()))
        .into();
    let site = site(Vec::leak(files));
    let size = site.models[0].size;
    let start = || {
        let log = Arc::new(Log::open(&dirs.data));
        StoreAi::start(app.backend.clone(), &dirs, log, site).unwrap()
    };
    let state = |info: &AiInfo| info.downloads.first().map(|d| (d.got, d.state.clone()));

    let part = home.path("data/models/bon.gguf.part");
    let half = || std::fs::metadata(&part).is_ok_and(|m| m.len() == size / 2);
    let ai = start();
    ai.download("bon", None);
    until(&ai, "nửa file", |_| half());
    ai.pause_download();
    let paused = Some((size / 2, Loading::Paused));
    let ids = |info: &AiInfo| -> Vec<String> { info.ready.iter().map(|f| f.id.clone()).collect() };
    until(&ai, "tạm dừng", |i| state(i) == paused);
    ai.close();
    drop(ai);

    // Mở lại app: chờ người dùng bấm chứ không tự tải
    let ai = start();
    assert_eq!(state(&ai.info()), paused);
    ai.download("bon", None);
    let info = until(&ai, "tải xong", |i| i.model.is_some());
    assert_eq!(
        (info.downloads.len(), ids(&info)),
        (0, vec!["bon".to_owned()])
    );
    let file = info.model.unwrap();
    assert_eq!(
        (&*file.name, file.path.clone()),
        ("BON", home.path("data/models/bon.gguf"))
    );

    // Model thứ hai, lưu chỗ khác: tải xong vẫn dùng model cũ tới khi được bảo đổi
    let to = home.path("ổ khác");
    ai.download("bolt", Some(to.clone()));
    let info = until(&ai, "tải xong", |i| i.ready.len() == 2);
    assert_eq!(info.model.unwrap().name, "BON");
    cx.update(|cx| ai.use_model("bolt", cx)).await.unwrap();
    assert_eq!(ai.info().model.unwrap().path, to.join("bolt.gguf"));
    ai.close();
    drop(ai);

    let ai = start();
    let info = ai.info();
    assert_eq!(
        (info.model.unwrap().name, info.ready.len()),
        ("BOLT".into(), 2)
    );
    // File bị xóa ngoài app: nói ra, và cho tải lại
    std::fs::remove_file(home.path("data/models/bon.gguf")).unwrap();
    assert!(cx.update(|cx| ai.use_model("bon", cx)).await.is_err());
    let info = ai.info();
    assert_eq!(
        (info.model.as_ref().unwrap().name.clone(), ids(&info)),
        ("BOLT".into(), vec!["bolt".to_owned()])
    );
    ai.close();
    drop(ai);

    // File đang dùng cũng mất, và đã tải lại được một phần
    std::fs::remove_file(to.join("bolt.gguf")).unwrap();
    std::fs::write(to.join("bolt.gguf.part"), "bolt").unwrap();
    let ai = start();
    assert_eq!(state(&ai.info()), Some((4, Loading::Paused)));
    ai.close();
    app.backend.close();
}

#[gpui::test]
fn giving_up_a_download_frees_the_disk(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let dirs = home.dirs();
    let site = site(Vec::leak(vec![("bon", vec![7; 100_000])]));
    let log = Arc::new(Log::open(&dirs.data));
    let ai = StoreAi::start(app.backend.clone(), &dirs, log, site).unwrap();
    let part = home.path("data/models/bon.gguf.part");
    ai.download("bon", None);
    until(&ai, "có phần đã tải", |_| part.exists());
    ai.drop_download("bon");
    until(&ai, "xóa phần đã tải", |i| {
        i.downloads.is_empty() && !part.exists()
    });
    // Bỏ rồi tải lại ngay: lượt mới không vướng lượt cũ
    ai.download("bon", None);
    until(&ai, "tải xong", |i| i.model.is_some());
    ai.close();
    app.backend.close();
}

/// Xóa model đang dùng và model để dành: file mất thật, app quên chúng. File đã bị thay thì để yên.
#[gpui::test]
async fn a_model_leaves_the_disk(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let dirs = home.dirs();
    let files: Vec<(&str, Vec<u8>)> = ["bon", "bolt"]
        .map(|name| (name, name.repeat(50_000).into_bytes()))
        .into();
    let own = |name: &str| home.path(&format!("{name} của tôi.gguf"));
    for (name, bytes) in &files {
        std::fs::write(own(name), bytes).unwrap();
    }
    let site = site(Vec::leak(files));
    let start = || {
        let log = Arc::new(Log::open(&dirs.data));
        StoreAi::start(app.backend.clone(), &dirs, log, site).unwrap()
    };
    let ai = start();
    for name in ["bon", "bolt"] {
        let chosen = cx.update(|cx| ai.choose_model(own(name), cx));
        chosen.await.unwrap();
    }
    let ids = |info: &AiInfo| -> Vec<String> { info.ready.iter().map(|f| f.id.clone()).collect() };
    assert_eq!(ai.info().model.unwrap().id, "bolt");
    assert_eq!(ai.info().ready.len(), 2);

    cx.update(|cx| ai.remove_model("bolt", cx)).await.unwrap();
    let info = ai.info();
    assert!(!own("bolt").exists() && info.model.is_none());
    assert_eq!(ids(&info), ["bon"]);

    // Người dùng đã để một file khác vào đúng chỗ đó
    std::fs::write(own("bon"), "sổ tay của tôi").unwrap();
    let why = cx.update(|cx| ai.remove_model("bon", cx)).await;
    assert_eq!(
        why.unwrap_err().to_string(),
        zbook_ui::strings::MODEL_CHANGED
    );
    assert!(own("bon").exists() && ai.info().ready.is_empty());
    ai.close();

    let ai = start();
    assert!(ai.info().model.is_none() && ai.info().ready.is_empty());
    ai.close();
    app.backend.close();
}

/// Đổi sang model mới rồi xóa ngay model cũ, trong lúc model mới còn đang được kiểm.
#[gpui::test]
async fn removing_the_old_model_keeps_the_new_pick(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let dirs = home.dirs();
    let files = vec![("bon", vec![7; 1000]), ("bolt", vec![9; 40_000_000])];
    let own = |name: &str| home.path(&format!("{name} của tôi.gguf"));
    for (name, bytes) in &files {
        std::fs::write(own(name), bytes).unwrap();
    }
    let site = site(Vec::leak(files));
    let log = Arc::new(Log::open(&dirs.data));
    let ai = StoreAi::start(app.backend.clone(), &dirs, log, site).unwrap();
    let pick = |name: &str, cx: &mut TestAppContext| cx.update(|cx| ai.choose_model(own(name), cx));
    pick("bon", cx).await.unwrap();
    let bolt = pick("bolt", cx);
    cx.update(|cx| ai.remove_model("bon", cx)).await.unwrap();
    bolt.await.unwrap();
    assert_eq!(ai.info().model.unwrap().id, "bolt");
    assert!(!own("bon").exists());

    // Chép đè model khác vào đúng chỗ đó: chỗ ấy giờ chỉ còn là model mới
    std::fs::write(own("bolt"), vec![7; 1000]).unwrap();
    pick("bolt", cx).await.unwrap();
    let info = ai.info();
    assert_eq!(
        (info.model.unwrap().id, info.ready.len()),
        ("bon".into(), 1)
    );

    // File ở ổ đã rút: bỏ khỏi danh sách, và nói rõ là chưa xóa được gì
    explorer::rename(own("bolt"), home.path("ổ đã rút")).unwrap();
    let why = cx.update(|cx| ai.remove_model("bon", cx)).await;
    assert_eq!(
        why.unwrap_err().to_string(),
        zbook_ui::strings::MODEL_NOT_THERE
    );
    assert!(ai.info().ready.is_empty());
    ai.close();
    app.backend.close();
}

/// Chọn chỗ lưu không ghi được, như ổ đã rút: phần đã tải còn nguyên và tải tiếp được ở chỗ cũ.
#[gpui::test]
fn a_folder_that_takes_nothing_changes_nothing(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let dirs = home.dirs();
    let site = site(Vec::leak(vec![("bon", vec![7; 100_000])]));
    let log = Arc::new(Log::open(&dirs.data));
    let ai = StoreAi::start(app.backend.clone(), &dirs, log, site).unwrap();
    let part = home.path("data/models/bon.gguf.part");
    let half = || std::fs::metadata(&part).is_ok_and(|m| m.len() == 50_000);
    ai.download("bon", None);
    until(&ai, "nửa file", |_| half());
    std::fs::write(home.path("rút"), b"").unwrap();
    let to = home.path("rút/ổ");
    ai.download("bon", Some(to.clone()));
    let bad = Some((50_000, Loading::Unwritable(to)));
    let state = |info: &AiInfo| info.downloads.first().map(|d| (d.got, d.state.clone()));
    until(&ai, "không ghi được", |i| state(i) == bad);
    assert!(half());

    // Chỗ khác ghi được: phần cũ được dọn khi chỗ mới đã nhận dữ liệu
    let to = home.path("ổ khác");
    ai.download("bon", Some(to.clone()));
    let info = until(&ai, "tải xong", |i| i.model.is_some());
    assert_eq!(info.model.unwrap().path, to.join("bon.gguf"));
    assert!(!part.exists());
    ai.close();
    app.backend.close();
}

/// Đang tải thì chọn đúng file đó, có sẵn ở nơi khác.
#[gpui::test]
async fn choosing_the_file_ends_its_download(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let dirs = home.dirs();
    let site = site(Vec::leak(vec![("bon", vec![7; 100_000])]));
    let log = Arc::new(Log::open(&dirs.data));
    let ai = StoreAi::start(app.backend.clone(), &dirs, log, site).unwrap();
    let part = home.path("data/models/bon.gguf.part");
    ai.download("bon", None);
    until(&ai, "có phần đã tải", |_| part.exists());
    let own = home.path("của tôi.gguf");
    std::fs::write(&own, vec![7; 100_000]).unwrap();
    let chosen = cx.update(|cx| ai.choose_model(own.clone(), cx));
    chosen.await.unwrap();
    assert_eq!(ai.info().model.unwrap().path, own);
    until(&ai, "xóa phần đã tải", |i| {
        i.downloads.is_empty() && !part.exists()
    });
    ai.close();
    app.backend.close();
}

/// Bấm nhầm project khác rồi ở lại: hàng trả về phải của project người dùng đang xem.
#[gpui::test]
async fn marks_answer_for_the_project_on_screen(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    ask!(cx, app, startup()).unwrap();
    let file = home.pdf("muc-luc.pdf");
    let a = ask!(
        cx,
        app,
        create_project(home.project("a", vec![file.clone()]))
    )
    .unwrap();
    let doc = a.pdfs[0].id;
    app.until_pdf(doc, &DocStatus::Ready);
    let other = home.pdf("chu-viet.pdf");
    let b = ask!(
        cx,
        app,
        create_project(home.project("b", vec![other, file]))
    )
    .unwrap();
    let key = |p: &ProjectData| row(p, "muc-luc").sort_key.clone();
    assert_ne!(key(&a), key(&b));

    let marks = vec![Mark {
        doc,
        pages: 0..1,
        mark: PageMark::Read,
    }];
    let items = ask!(cx, app, mark_pages(a.summary.id, marks)).unwrap();
    assert_eq!((items.len(), &items[0].sort_key), (1, &key(&a)));
    let items = ask!(cx, app, mark_finished(b.summary.id, doc, true)).unwrap();
    assert!(items[0].finished && only(&items[0].read) == (0..1));
    assert_eq!(items[0].sort_key, key(&b));

    let place = ReadPlace {
        doc,
        page: PageIx(2),
        top: -0.25,
        zoom: Some(1.5),
    };
    let items = ask!(cx, app, save_place(b.summary.id, place)).unwrap();
    assert_eq!(
        (items[0].last_page, items[0].last_top, items[0].last_zoom),
        (Some(PageIx(2)), -0.25, Some(1.5))
    );
    let fitted = ReadPlace {
        zoom: None,
        ..place
    };
    let items = ask!(cx, app, save_place(b.summary.id, fitted)).unwrap();
    assert_eq!(items[0].last_zoom, None);
    app.backend.close();
}

/// Chờ một tin của ghi chú đang mở.
fn heard<T>(note: &OpenNote, what: &str, mut take: impl FnMut(NoteChange) -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        match note.changes.recv_deadline(end) {
            Ok(change) => {
                if let Some(v) = take(change) {
                    return v;
                }
            }
            Err(_) => panic!("chờ quá lâu: {what}"),
        }
    }
}

fn reaches(note: &OpenNote, state: SaveState) {
    heard(note, &format!("{state:?}"), |c| {
        (matches!(c, NoteChange::State) && note.buffer.state() == state).then_some(())
    });
}

/// Dời và xóa như người dùng làm trong trình quản lý file. Trên Windows, việc đó bị từ chối khi app đang đọc dở một
/// file bên trong: người dùng bấm lại, ở đây cũng thử lại.
mod explorer {
    use super::{Duration, Instant, Path};
    use std::io;

    fn retry(mut act: impl FnMut() -> io::Result<()>) -> io::Result<()> {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            match act() {
                Err(_) if cfg!(windows) && Instant::now() < end => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                done => return done,
            }
        }
    }

    pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
        retry(|| std::fs::rename(&from, &to))
    }

    pub fn remove_dir(dir: impl AsRef<Path>) -> io::Result<()> {
        retry(|| std::fs::remove_dir(&dir))
    }

    pub fn remove_dir_all(dir: impl AsRef<Path>) -> io::Result<()> {
        retry(|| match std::fs::remove_dir_all(&dir) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            done => done,
        })
    }
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < end, "chờ quá lâu: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Một project có một ghi chú, và đường mở ghi chú của app.
async fn one_note(
    app: &Zbook,
    home: &Home,
    text: &str,
    cx: &mut TestAppContext,
) -> (ProjectData, NoteItem, StoreNotes) {
    let made = ask!(cx, app, create_project(home.project("Ghi", vec![]))).unwrap();
    let project = made.summary.id;
    let note = ask!(cx, app, create_note(project, "Kỳ vọng".into(), None)).unwrap();
    std::fs::write(&note.path, text).unwrap();
    (made, note, StoreNotes::new(app.backend.clone()))
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

#[gpui::test]
async fn an_open_note_is_saved_searchable_and_follows_the_file(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let (made, note, notes) = one_note(&app, &home, "cũ\r\n", cx).await;
    let mut open = cx.update(|cx| notes.open(note.id, cx)).await.ok().unwrap();
    assert_eq!(&*open.text, "cũ\n");
    open.buffer.edit("phép chiếu trực giao\n".into());
    wait_for("chữ vào file", || open.buffer.in_file());
    // Giữ kiểu xuống dòng của file
    assert_eq!(read(&note.path), "phép chiếu trực giao\r\n");
    wait_for("tìm được", || app.notes_with("truc giao") == 1);

    // Đổi tên trong app khi đang mở: chữ gõ sau đó vào đúng file mới
    let item = ItemId::Note(note.id);
    ask!(cx, app, rename_item(made.summary.id, item, "Chiếu".into())).unwrap();
    open.buffer.edit("sau khi đổi tên\n".into());
    wait_for("chữ vào file mới", || open.buffer.in_file());
    let renamed = note.path.with_file_name("Chiếu.md");
    assert_eq!(read(&renamed), "sau khi đổi tên\r\n");
    assert!(!note.path.exists());

    // App khác sửa: nhận bản mới, gõ tiếp thì lưu lên trên bản đó
    std::fs::write(&renamed, "của app khác").unwrap();
    // `write` xóa trắng file rồi mới ghi: máy bận thì có thể nghe được cả bản trắng trước đó
    let reload = heard(&open, "bản mới", |c| match c {
        NoteChange::Reload(reload) if &*reload.text == "của app khác" => Some(reload),
        _ => None,
    });
    assert!(open.buffer.accept(&reload));
    open.buffer.edit("của app khác, thêm".into());
    wait_for("chữ vào file", || open.buffer.in_file());
    assert_eq!(read(&renamed), "của app khác, thêm");
    assert_eq!(cx.update(|cx| notes.settle(cx)).await, []);

    // Đóng rồi mở lại ngay
    drop(open);
    let again = cx.update(|cx| notes.open(note.id, cx)).await.ok().unwrap();
    assert_eq!(&*again.text, "của app khác, thêm");
    assert!(again.drafts.is_empty());
}

#[gpui::test]
async fn both_versions_of_a_conflict_survive(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let (_, note, notes) = one_note(&app, &home, "gốc", cx).await;
    let mut open = cx.update(|cx| notes.open(note.id, cx)).await.ok().unwrap();
    std::fs::write(&note.path, "của họ").unwrap();
    open.buffer.edit("của tôi".into());
    reaches(&open, SaveState::Conflict);
    assert_eq!(read(&note.path), "của họ", "chưa chọn thì không ghi đè");
    let other = cx.update(|cx| open.buffer.other(cx)).await.unwrap();
    assert_eq!(&*other, "của họ");
    (cx.update(|cx| open.buffer.choose(Choice::KeepBoth, cx))
        .await)
        .unwrap();
    assert_eq!(read(&note.path), "của tôi");
    let second = note.path.with_file_name("Kỳ vọng (2).md");
    assert_eq!(read(&second), "của họ");
    let shown = app.until("ghi chú thứ hai hiện ra", |e| match e {
        AppEvent::Notes { items, .. } if items.len() == 2 => Some(items),
        _ => None,
    });
    assert!(shown.iter().any(|n| n.title.as_ref() == "Kỳ vọng (2)"));
}

#[gpui::test]
async fn a_note_whose_file_is_gone_stays_until_its_text_is_safe(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let (made, note, notes) = one_note(&app, &home, "gốc", cx).await;
    // Còn một file khác, để thư mục không giống ổ đĩa đã tháo
    let project = made.summary.id;
    ask!(cx, app, create_note(project, "Khác".into(), None)).unwrap();
    let listed = |items: &[NoteItem], id: NoteId| items.iter().any(|n| n.id == id);
    let rescanned = |what: &str| {
        app.until(what, |e| match e {
            AppEvent::Notes { items, .. } => Some(items),
            _ => None,
        })
    };

    let mut open = cx.update(|cx| notes.open(note.id, cx)).await.ok().unwrap();
    while app.events.try_recv().is_ok() {}
    std::fs::remove_file(&note.path).unwrap();
    open.buffer.edit("chưa kịp lưu".into());
    reaches(&open, SaveState::Missing);
    assert!(
        listed(&rescanned("quét lại"), note.id),
        "đang mở thì không gỡ"
    );
    assert!(!note.path.exists(), "không tự tạo lại file");

    // Đóng khi chưa chọn: chữ nằm trong nháp, và vẫn còn lối vào
    drop(open);
    let items = app.until("quét lại sau khi đóng", |e| match e {
        AppEvent::Notes { items, .. } => Some(items),
        _ => None,
    });
    assert!(listed(&items, note.id), "còn nháp thì không gỡ");
    let open = cx.update(|cx| notes.open(note.id, cx)).await.ok().unwrap();
    assert_eq!(&*open.text, "");
    assert_eq!(&*open.drafts[0].text, "chưa kịp lưu");
    let restore = |cx: &mut gpui::App| {
        let draft = &open.drafts[0];
        open.buffer.settle_draft(draft, DraftChoice::Restore, cx)
    };
    cx.update(restore).await.unwrap();
    assert_eq!(read(&note.path), "chưa kịp lưu");
    let text = heard(&open, "chữ vừa lấy lại", |c| match c {
        NoteChange::Reload(reload) => Some(reload.text),
        _ => None,
    });
    assert_eq!(&*text, "chưa kịp lưu");
    drop(open);

    // Không còn chữ nào ngoài file thì file mất là ghi chú mất
    std::fs::remove_file(&note.path).unwrap();
    app.until("gỡ khỏi danh sách", |e| match e {
        AppEvent::Notes { items, .. } if !listed(&items, note.id) => Some(()),
        _ => None,
    });
}

#[gpui::test]
async fn a_file_that_is_not_text_is_left_alone(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let (_, note, notes) = one_note(&app, &home, "", cx).await;
    std::fs::write(&note.path, b"\xff\xfe\x00a").unwrap();
    let opened = cx.update(|cx| notes.open(note.id, cx)).await;
    assert_eq!(opened.err(), Some(OpenError::NotText));
    assert_eq!(std::fs::read(&note.path).unwrap(), b"\xff\xfe\x00a");
}

#[gpui::test]
async fn a_failed_read_does_not_stop_the_watch(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let path = home.pdf("chu-viet.pdf");
    let new = home.project("Bản mới", vec![path.clone()]);
    let made = ask!(cx, app, create_project(new)).unwrap();
    let id = made.pdfs[0].id;
    app.until_pdf(id, &DocStatus::Ready);
    // Đọc hỏng nhất thời đúng lúc quay lại cửa sổ (file đang được ghi, bị khóa, mạng chập chờn)
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    app.library.check_files();
    std::thread::sleep(Duration::from_millis(500));
    explorer::remove_dir(&path).unwrap();
    std::fs::copy(fixture("muc-luc.pdf"), &path).unwrap();
    app.library.check_files();
    app.until_pdf(id, &DocStatus::Changed);
    app.backend.close();
}

/// Xóa dữ liệu của một sách: đúng phần đã chọn, đúng ghi chú của nó, và file PDF còn nguyên.
#[gpui::test]
async fn the_data_of_one_book_can_be_cleared(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let (file, other) = (home.pdf("chu-viet.pdf"), home.pdf("muc-luc.pdf"));
    let before = std::fs::read(&file).unwrap();
    let new = home.project("Một", vec![file.clone(), other]);
    let folder = new.folder.clone();
    let made = ask!(cx, app, create_project(new)).unwrap();
    let project = made.summary.id;
    let (doc, beside) = (row(&made, "chu-viet").id, row(&made, "muc-luc"));
    app.until_pdf(doc, &DocStatus::Ready);
    let second = home.project("Hai", vec![file.clone()]);
    let second = ask!(cx, app, create_project(second)).unwrap().summary.id;

    let at = |ch| TextPos {
        page: PageIx(0),
        ch,
    };
    let span = (at(0), at(20));
    ask!(cx, app, mark_stuck(doc, span, String::new())).unwrap();
    let attempt = |parent| Attempt {
        doc,
        span,
        said: "lời em".into(),
        parent,
        note: None,
        headline: None,
        result: None,
    };
    let said = ask!(cx, app, save_attempt(project, attempt(None))).unwrap();
    let block = ask!(cx, app, excerpt(project, doc, span)).unwrap().block;
    let companion = ask!(cx, app, quote_to_companion(project, doc, block.clone())).unwrap();
    let companion = companion.note;
    // Ghi chú của riêng sách này, của cả hai sách, và không của sách nào
    let link = scan_note(&block)[0].target;
    let hex = |prefix: [u8; 8]| prefix.map(|b| format!("{b:02x}")).concat();
    let foreign = block.replace(&hex(link.doc_prefix), &hex(beside.link));
    assert_ne!(foreign, block);
    let note = async |title: &str, text: String, cx: &mut TestAppContext| {
        let note = ask!(cx, app, create_note(project, title.into(), None)).unwrap();
        std::fs::write(&note.path, text).unwrap();
        note
    };
    let own = note("Riêng", block.clone(), cx).await;
    let both = note("Cả hai", format!("{block}\n\n{foreign}"), cx).await;
    note("Khác", foreign, cx).await;
    note("Nháp", "không trích gì".into(), cx).await;

    let data = ask!(cx, app, book_data(project, doc)).unwrap();
    let mut listed: Vec<_> = data.notes.iter().map(|(id, _)| *id).collect();
    listed.sort();
    assert_eq!(listed, [companion.id, own.id]);
    assert_eq!(data.kept_notes, ["Cả hai"]);
    assert_eq!(data.elsewhere, ["Hai"]);
    assert_eq!((data.stuck, data.attempts, data.read_pages), (1, 1, 1));

    // Từ lúc hỏi tới lúc bấm, "Riêng" vừa có thêm trích dẫn của sách kia
    let grown = format!("{}\n\nviết thêm", read(&both.path));
    std::fs::write(&own.path, &grown).unwrap();
    let what = BookClear {
        notes: listed,
        progress: true,
        ..BookClear::default()
    };
    let done = ask!(cx, app, clear_book(project, doc, what)).unwrap();
    assert_eq!(done.trashed, [companion.id]);
    assert_eq!(done.missed, ["Riêng"]);
    assert_eq!(done.expressed, 1, "chưa chọn dữ liệu AI");
    let item = done.item.unwrap();
    assert!(item.read.is_empty() && item.last_page.is_none());
    assert_eq!(read(&own.path), grown);
    let bin: Vec<_> = std::fs::read_dir(home.path("thùng rác"))
        .unwrap()
        .map(|e| read(&e.unwrap().path()))
        .collect();
    assert_eq!(bin.len(), 1);
    assert!(bin[0].contains(block.trim()));
    // Project kia cũng thấy tiến độ đã về 0
    app.until("hàng ở project kia", |e| match e {
        AppEvent::Pdf { project, item } => {
            (project == second && item.read.is_empty()).then_some(())
        }
        _ => None,
    });
    let left = ask!(cx, app, book_data(project, doc)).unwrap();
    assert_eq!((left.stuck, left.attempts, left.read_pages), (1, 1, 0));

    let what = BookClear {
        marks: true,
        ai: true,
        ..BookClear::default()
    };
    let done = ask!(cx, app, clear_book(project, doc, what)).unwrap();
    assert_eq!((done.expressed, done.trashed.len()), (0, 0));
    assert!(ask!(cx, app, stuck(doc)).unwrap().is_empty());
    // Thẻ mở từ trước còn giữ số của lời đã xóa
    let again = ask!(cx, app, save_attempt(project, attempt(Some(said.id)))).unwrap();
    assert_eq!(again.expressed, 1);

    assert_eq!(std::fs::read(&file).unwrap(), before);
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(now.pdfs.len(), 2);
    let mut names = titles(&now);
    names.sort_unstable();
    assert_eq!(names, ["Cả hai", "Khác", "Nháp", "Riêng"]);
    assert!(folder.is_dir());
    app.backend.close();
}

/// Chữ vừa gõ trong ghi chú đang mở cũng tính: nhắc sách khác thì ghi chú được giữ, còn lại thì vào Thùng rác đủ chữ.
#[gpui::test]
async fn clearing_sees_what_was_just_typed(cx: &mut TestAppContext) {
    if !runtime_ready() {
        return;
    }
    let home = Home::new();
    let app = home.open(cx);
    let new = home.project("Gõ", vec![home.pdf("chu-viet.pdf")]);
    let made = ask!(cx, app, create_project(new)).unwrap();
    let (project, doc) = (made.summary.id, made.pdfs[0].id);
    app.until_pdf(doc, &DocStatus::Ready);
    let note = ask!(cx, app, companion_note(project, doc)).unwrap();
    let notes = StoreNotes::new(app.backend.clone());
    let mut open = cx.update(|cx| notes.open(note.id, cx)).await.ok().unwrap();
    let elsewhere = "[tr. 1](zbook://doc/0707070707070707?p=1&s=0&e=5&r=1)";
    open.buffer.edit(elsewhere.into());
    let data = ask!(cx, app, book_data(project, doc)).unwrap();
    assert_eq!(
        (data.notes.len(), data.kept_notes.len()),
        (0, 1),
        "{data:?}"
    );
    open.buffer.edit("chữ vừa gõ".into());
    let data = ask!(cx, app, book_data(project, doc)).unwrap();
    assert_eq!(data.notes.len(), 1);
    open.buffer.edit("chữ vừa gõ thêm".into());
    let what = BookClear {
        notes: vec![note.id],
        ..BookClear::default()
    };
    let done = ask!(cx, app, clear_book(project, doc, what)).unwrap();
    assert_eq!(done.trashed, [note.id]);
    let bin = std::fs::read_dir(home.path("thùng rác")).unwrap();
    let texts: Vec<_> = bin.map(|e| read(&e.unwrap().path())).collect();
    assert!(texts.iter().any(|t| t == "chữ vừa gõ thêm"), "{texts:?}");
    drop(open);
    app.backend.close();
}

static KIT_FILES: OnceLock<Vec<Part>> = OnceLock::new();

/// Gói giọng có hai file, hai gói còn lại mỗi gói một file.
fn kit_parts(kit: Kit) -> &'static [Part] {
    let parts = KIT_FILES.get_or_init(|| {
        let names = ["giong", "tu-dien", "can-chu", "tieng-anh"];
        let files = names.map(|name| (name, name.repeat(20_000).into_bytes()));
        let files = Vec::leak(files.into());
        let at = serve(files);
        let part = |(name, body): &(&'static str, Vec<u8>)| Part {
            file: name,
            url: String::leak(format!("http://{at}/{name}")),
            size: body.len() as u64,
            sha256: String::leak(digest(body)),
        };
        files.iter().map(part).collect()
    });
    match kit {
        Kit::Voice => &parts[..2],
        Kit::Words => &parts[2..3],
        Kit::English => &parts[3..],
    }
}

fn hears(listen: &StoreListen, what: &str, done: impl Fn(&VoiceInfo) -> bool) {
    let start = Instant::now();
    while !done(&listen.info()) {
        let info = listen.info();
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{what}: {info:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[gpui::test]
async fn voices_are_loaded_paused_and_removed(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let dirs = home.dirs();
    let pdf = Rc::new(Pdfium::start(
        &app.backend.draw_marker(),
        app.backend.store.clone(),
        app.backend.blocked.clone(),
        &Log::open(&dirs.data),
        app.backend.clone(),
    ));
    let start = || {
        let site = listen::Site {
            parts: kit_parts,
            client: direct,
        };
        let log = Arc::new(Log::open(&dirs.data));
        StoreListen::start(app.backend.clone(), pdf.clone(), &dirs, log, site).unwrap()
    };
    let state = |i: &VoiceInfo| -> Vec<_> {
        let one = |d: &zbook_ui::ai::Download| (d.id.clone(), d.got, d.state.clone());
        i.downloads.iter().map(one).collect()
    };
    let file = |name: &str| home.path(&format!("data/models/voice/{name}"));
    let half = kit_parts(Kit::Voice)[0].size / 2;

    let listen = start();
    listen.download(Kit::Voice);
    listen.download(Kit::Words);
    let part = file("giong.part");
    hears(&listen, "nửa file", |_| {
        std::fs::metadata(&part).is_ok_and(|m| m.len() == half)
    });
    listen.pause_download();
    let paused = |id: &str, got| (id.to_owned(), got, Loading::Paused);
    let both = vec![paused("voice", half), paused("words", 0)];
    hears(&listen, "tạm dừng", |i| state(i) == both);
    listen.set_rate(1.5);
    listen.set_paint(Paint::Sentence);
    listen.close();
    drop(listen);

    // Mở lại app: nhớ cài đặt, và chờ người dùng bấm chứ không tự tải
    let listen = start();
    let info = listen.info();
    assert_eq!((info.rate, info.paint), (1.5, Paint::Sentence));
    assert_eq!(state(&info), [paused("voice", half)]);
    listen.download(Kit::Voice);
    listen.download(Kit::Words);
    hears(&listen, "tải xong", |i| i.downloads.is_empty());
    for name in ["giong", "tu-dien", "can-chu"] {
        let whole = name.repeat(20_000).into_bytes();
        assert_eq!(std::fs::read(file(name)).unwrap(), whole);
    }
    cx.update(|cx| listen.remove(Kit::Words, cx)).await.unwrap();
    assert!(!file("can-chu").exists() && file("giong").exists());

    // Bỏ rồi tải lại ngay: lượt mới không vướng lượt cũ
    listen.download(Kit::Words);
    listen.drop_download(Kit::Words);
    listen.download(Kit::Words);
    hears(&listen, "tải lại", |i| i.downloads.is_empty());
    assert!(file("can-chu").exists());
    listen.close();
    app.backend.close();
}

fn into(entry: impl Into<Entry>, to: Option<FolderId>, key: &str) -> Move {
    Move {
        entry: entry.into(),
        to,
        key: key.into(),
    }
}

fn named(name: &str, parent: Option<FolderId>, entries: Vec<Move>) -> NewFolder {
    NewFolder {
        id: None,
        parent,
        name: name.into(),
        key: None,
        entries,
    }
}

/// Gỡ hai thư mục có sẵn: chúng là thư mục thường, project vẫn chạy khi không còn chúng.
async fn without_homes(cx: &mut TestAppContext, app: &Zbook, made: &ProjectData) {
    for home in made.homes.into_iter().flatten() {
        let now = ask!(cx, app, move_entries(made.summary.id, vec![], Some(home))).unwrap();
        assert!(now.missed.is_empty(), "{:?}", now.missed);
    }
}

/// Đường dẫn các thư mục và ghi chú, tính từ thư mục project.
fn on_disk(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            if e.file_name() == ".zbook" {
                continue;
            }
            let rel = e.path().strip_prefix(root).unwrap().to_path_buf();
            out.push(rel.to_string_lossy().replace('\\', "/"));
            if e.path().is_dir() {
                dirs.push(e.path());
            }
        }
    }
    out.sort();
    out
}

#[gpui::test]
async fn folders_move_notes_on_disk_and_leave_pdfs_alone(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let pdf = home.pdf("chu-viet.pdf");
    let new = home.project("Toán", vec![pdf.clone()]);
    let root = new.folder.clone();
    let made = ask!(cx, app, create_project(new)).unwrap();
    let project = made.summary.id;
    without_homes(cx, &app, &made).await;
    let doc = ItemId::Pdf(made.pdfs[0].id);
    let note = ask!(cx, app, create_note(project, "Bài".into(), None)).unwrap();
    let notes = StoreNotes::new(app.backend.clone());
    let mut open = cx.update(|cx| notes.open(note.id, cx)).await.ok().unwrap();
    open.buffer.edit("chữ một".into());

    // Gom vào thư mục mới khi ghi chú đang mở và chữ chưa kịp lưu
    let item = ItemId::Note(note.id);
    let entries = vec![into(doc, None, "a"), into(item, None, "b")];
    let (chapter, now) = ask!(
        cx,
        app,
        create_folder(project, named("Chương 1", None, entries))
    )
    .unwrap();
    assert!(now.missed.is_empty(), "{:?}", now.missed);
    assert_eq!(now.folders[0].path, root.join("Chương 1"));
    assert_eq!(now.notes[0].folder, Some(chapter));
    assert_eq!(now.pdfs, [(made.pdfs[0].id, Some(chapter), "a".to_owned())]);
    assert!(pdf.is_file(), "PDF không bị dời");
    assert_eq!(read(&root.join("Chương 1/Bài.md")), "chữ một");
    open.buffer.edit("chữ hai".into());
    wait_for("chữ vào file mới", || open.buffer.in_file());
    assert_eq!(on_disk(&root), ["Chương 1", "Chương 1/Bài.md"]);
    assert_eq!(read(&root.join("Chương 1/Bài.md")), "chữ hai");

    // Thư mục con, rồi đổi tên thư mục cha
    let sub = named("Bài: tập?", Some(chapter), vec![]);
    let (sub, now) = ask!(cx, app, create_folder(project, sub)).unwrap();
    let made_sub = now.folders.iter().find(|f| f.id == sub).unwrap();
    assert_eq!(
        (made_sub.name.as_ref(), made_sub.parent),
        ("Bài tập", Some(chapter))
    );
    ask!(
        cx,
        app,
        move_entries(project, vec![into(item, Some(sub), "b")], None)
    )
    .unwrap();
    ask!(cx, app, rename_folder(project, chapter, "Phần 1".into())).unwrap();
    open.buffer.edit("chữ ba".into());
    wait_for("chữ vào file sau khi đổi tên thư mục", || {
        open.buffer.in_file()
    });
    let all = ["Phần 1", "Phần 1/Bài tập", "Phần 1/Bài tập/Bài.md"];
    assert_eq!(on_disk(&root), all);
    assert_eq!(read(&root.join("Phần 1/Bài tập/Bài.md")), "chữ ba");
    drop(open);

    // Tên trùng thì báo, không gộp; vào chính nó thì không được
    let (other, _) = ask!(cx, app, create_folder(project, named("Khác", None, vec![]))).unwrap();
    let taken = ask!(cx, app, rename_folder(project, other, "phần 1".into()));
    assert!(taken.unwrap_err().to_string().contains("phần 1"));
    let entry = Entry::Folder(chapter);
    let now = ask!(
        cx,
        app,
        move_entries(project, vec![into(entry, Some(sub), "a")], None)
    );
    assert_eq!(now.unwrap().missed.len(), 1);
    assert_eq!(on_disk(&root).len(), 4);

    // Gỡ thư mục cha: thư mục con lên một cấp, PDF ra ngoài, file lạ ở nguyên
    std::fs::write(root.join("Phần 1/hình.png"), "ảnh").unwrap();
    let now = ask!(cx, app, move_entries(project, vec![], Some(chapter))).unwrap();
    assert!(now.missed.is_empty(), "{:?}", now.missed);
    assert_eq!(now.pdfs[0].1, None);
    assert_eq!(now.notes[0].folder, Some(sub));
    let left = [
        "Bài tập",
        "Bài tập/Bài.md",
        "Khác",
        "Phần 1",
        "Phần 1/hình.png",
    ];
    assert_eq!(on_disk(&root), left);
    let now = ask!(cx, app, move_entries(project, vec![], Some(other))).unwrap();
    assert_eq!(now.folders.len(), 1);
    assert!(!root.join("Khác").exists());

    // Mở lại app: đúng cây đó
    let last = [into(doc, Some(sub), "q")].to_vec();
    ask!(cx, app, move_entries(project, last, None)).unwrap();
    app.backend.close();
    drop(app);
    let app = home.open(cx);
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!((now.folders.len(), now.folders[0].id), (1, sub));
    assert_eq!(
        (now.pdfs[0].folder, now.notes[0].folder),
        (Some(sub), Some(sub))
    );
    assert_eq!(
        (now.notes[0].id, now.notes[0].title.as_ref()),
        (note.id, "Bài")
    );
    app.backend.close();
}

#[gpui::test]
async fn folders_changed_outside_the_app_are_followed(cx: &mut TestAppContext) {
    let home = Home::new();
    let new = home.project("Ngoài", vec![home.pdf("chu-viet.pdf")]);
    let root = new.folder.clone();
    let put = |rel: &str, text: &str| {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    put("A/một.md", "chữ một");
    put("A/B/hai.md", "chữ hai");
    put(".ẩn/ba.md", "không thấy");
    put("Khác/.zbook/project.json", "{}");
    put("Khác/bốn.md", "của project khác");
    put("gốc.md", "chữ gốc");
    let app = home.open(cx);
    let made = ask!(cx, app, create_project(new)).unwrap();
    let project = made.summary.id;
    assert_eq!(titles(&made).len(), 3, "{:?}", titles(&made));
    let find = |folders: &[FolderItem], name: &str| {
        let found = folders.iter().find(|f| f.name.as_ref() == name);
        found.map(|f| (f.id, f.parent))
    };
    let (a, _) = find(&made.folders, "A").unwrap();
    let (b, above) = find(&made.folders, "B").unwrap();
    assert_eq!((above, made.folders.len()), (Some(a), 2));
    let doc = ItemId::Pdf(made.pdfs[0].id);
    ask!(
        cx,
        app,
        move_entries(project, vec![into(doc, Some(b), "a")], None)
    )
    .unwrap();
    let one = made
        .notes
        .iter()
        .find(|n| n.title.as_ref() == "một")
        .unwrap();
    let notes = StoreNotes::new(app.backend.clone());
    let mut open = cx.update(|cx| notes.open(one.id, cx)).await.ok().unwrap();

    // Đổi tên thư mục bằng trình quản lý file, khi ghi chú bên trong đang mở
    while app.events.try_recv().is_ok() {}
    explorer::rename(root.join("A"), root.join("Mới")).unwrap();
    let (items, folders) = app.until("theo thư mục đổi tên", |e| match e {
        AppEvent::Notes { items, folders, .. } if find(&folders, "Mới").is_some() => {
            Some((items, folders))
        }
        _ => None,
    });
    assert_eq!(find(&folders, "Mới"), Some((a, None)));
    assert_eq!(
        find(&folders, "B"),
        Some((b, Some(a))),
        "PDF bên trong đi theo"
    );
    assert_eq!((items.len(), folders.len()), (3, 2));
    assert!(items.iter().any(|n| n.id == one.id && n.folder == Some(a)));
    open.buffer.edit("gõ tiếp".into());
    wait_for("chữ vào chỗ mới", || open.buffer.in_file());
    assert_eq!(read(&root.join("Mới/một.md")), "gõ tiếp");
    assert!(!root.join("A").exists(), "không dựng lại thư mục cũ");
    drop(open);

    // Xóa cả thư mục: ghi chú mất theo, thư mục còn PDF thì ở lại
    explorer::remove_dir_all(root.join("Mới")).unwrap();
    let folders = app.until("thư mục bị xóa", |e| match e {
        AppEvent::Notes { items, folders, .. } if items.len() == 1 => Some(folders),
        _ => None,
    });
    assert_eq!(folders.len(), 2);
    ask!(
        cx,
        app,
        move_entries(project, vec![into(doc, None, "a")], None)
    )
    .unwrap();
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert!(now.folders.is_empty(), "{:?}", now.folders);
    app.backend.close();
}

#[gpui::test]
async fn files_and_companions_land_in_the_folder(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let new = home.project("Vào", vec![]);
    let root = new.folder.clone();
    let made = ask!(cx, app, create_project(new)).unwrap();
    let (project, [shelf, _]) = (made.summary.id, made.homes);
    let (folder, _) = ask!(cx, app, create_folder(project, named("Sách", None, vec![]))).unwrap();
    let paths = vec![home.pdf("chu-viet.pdf")];
    let report = ask!(cx, app, add_pdfs(project, paths, Some(folder))).unwrap();
    assert_eq!(report.added[0].folder, Some(folder));
    let doc = report.added[0].id;
    let kept = ask!(cx, app, companion_note(project, doc)).unwrap();
    assert_eq!(kept.folder, Some(folder));
    assert!(kept.path.starts_with(root.join("Sách")) && kept.path.is_file());
    let note = ask!(cx, app, create_note(project, "Riêng".into(), Some(folder))).unwrap();
    assert_eq!(note.path, root.join("Sách/Riêng.md"));
    // Gỡ PDF, gỡ thư mục, rồi hoàn tác việc gỡ PDF: nó ra ngoài chứ không mất
    ask!(cx, app, remove_pdf(project, doc)).unwrap();
    ask!(cx, app, move_entries(project, vec![], Some(folder))).unwrap();
    ask!(cx, app, restore_pdf(project, doc)).unwrap();
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!((now.pdfs.len(), now.pdfs[0].folder), (1, None));
    // Thư mục không còn thì file vào nơi nhận PDF mới
    let paths = vec![home.pdf("scan.pdf")];
    let report = ask!(cx, app, add_pdfs(project, paths, Some(folder))).unwrap();
    assert_eq!(report.added[0].folder, shelf);
    assert!(shelf.is_some());
    app.backend.close();
}

/// Đưa project về như bản app còn tách hai mục để lại: không có thư mục sẵn, chưa đánh dấu "đã xếp".
async fn as_before(cx: &mut TestAppContext, app: &Zbook, made: &ProjectData) {
    without_homes(cx, app, made).await;
    let id = made.summary.id.0;
    let undo = move |c: &zbook_store::Connection| {
        c.execute(
            "UPDATE project SET pdf_folder_id = NULL, note_folder_id = NULL, one_tree = 0 WHERE id = ?1",
            [id],
        )?;
        Ok(())
    };
    app.backend.store.user(undo).recv().unwrap();
}

/// Đường dẫn trong project của từng ghi chú, theo thứ tự hiện ra.
fn places(p: &ProjectData) -> Vec<String> {
    let rel = |n: &NoteItem| n.path.strip_prefix(&p.summary.folder).unwrap().to_owned();
    let mut all: Vec<_> = p.notes.iter().collect();
    all.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));
    all.iter()
        .map(|n| rel(n).to_string_lossy().replace('\\', "/"))
        .collect()
}

#[gpui::test]
async fn a_new_project_comes_with_two_plain_folders(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let new = home.project("Mới", vec![home.pdf("chu-viet.pdf")]);
    let root = new.folder.clone();
    let made = ask!(cx, app, create_project(new)).unwrap();
    let project = made.summary.id;
    let [Some(shelf), Some(desk)] = made.homes else {
        panic!("{:?}", made.homes)
    };
    let names: Vec<_> = made.folders.iter().map(|f| f.name.as_ref()).collect();
    assert_eq!(names, ["PDF", "Ghi chú"]);
    assert_eq!(on_disk(&root), ["Ghi chú", "PDF"]);
    assert_eq!(made.pdfs[0].folder, Some(shelf));
    assert_eq!(made.layout.open_folders, [shelf, desk]);
    assert_eq!(made.notice, None);

    // Không chỉ chỗ thì ghi chú vào "Ghi chú", kể cả khi thư mục đã mang tên khác
    let note = ask!(cx, app, create_note(project, "Một".into(), None)).unwrap();
    assert_eq!(note.path, root.join("Ghi chú/Một.md"));
    ask!(cx, app, rename_folder(project, desk, "Suy nghĩ".into())).unwrap();
    let companion = ask!(cx, app, companion_note(project, made.pdfs[0].id)).unwrap();
    assert_eq!(companion.folder, Some(desk), "không nằm lẫn trong kệ PDF");
    assert!(companion.path.starts_with(root.join("Suy nghĩ")));

    // Đã gỡ thì không tự mọc lại, và file mới nằm ngay ngoài cùng
    without_homes(cx, &app, &made).await;
    let note = ask!(cx, app, create_note(project, "Hai".into(), None)).unwrap();
    assert_eq!(note.path, root.join("Hai.md"));
    let more = ask!(cx, app, add_pdfs(project, vec![home.pdf("scan.pdf")], None)).unwrap();
    assert_eq!(more.added[0].folder, None);
    app.backend.close();
    drop(app);
    let app = home.open(cx);
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!((now.folders.len(), now.homes), (0, [None, None]));
    assert_eq!(now.notice, None);
    app.backend.close();
}

#[gpui::test]
async fn an_older_project_is_put_into_the_two_folders(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let pdfs = vec![home.pdf("chu-viet.pdf"), home.pdf("muc-luc.pdf")];
    let new = home.project("Cũ", pdfs.clone());
    let root = new.folder.clone();
    let made = ask!(cx, app, create_project(new)).unwrap();
    let project = made.summary.id;
    as_before(cx, &app, &made).await;
    let texts = [
        (
            "Trích",
            "> câu trích ([trang 1](zbook://doc/0102030405060708?p=1))",
        ),
        ("Hình", "chữ ngày xưa ![](anh.png)"),
        ("Đầu", "xem [tiếp](Cu%E1%BB%91i.md)"),
        ("Cuối", "xem [[Đầu]]"),
        ("Dở dang", "đã dời từ lần trước"),
    ];
    std::fs::write(root.join("anh.png"), "ảnh").unwrap();
    let mut ids = Vec::new();
    for (name, text) in texts {
        let note = ask!(cx, app, create_note(project, name.into(), None)).unwrap();
        std::fs::write(&note.path, text).unwrap();
        ids.push(note.id);
    }
    let companion = ask!(cx, app, companion_note(project, made.pdfs[1].id)).unwrap();
    ids.push(companion.id);

    // Lần chuyển trước dừng giữa chừng: đã có thư mục và một ghi chú đã dời, dấu "đã xếp" thì chưa ghi
    let done = vec![into(ItemId::Note(ids[4]), None, "z")];
    ask!(
        cx,
        app,
        create_folder(project, named("Ghi chú", None, done))
    )
    .unwrap();

    let now = ask!(cx, app, open_project(project)).unwrap();
    let [Some(shelf), Some(desk)] = now.homes else {
        panic!("{:?}", now.homes)
    };
    assert_eq!(now.folders.len(), 2);
    assert!(now.pdfs.iter().all(|d| d.folder == Some(shelf)));
    assert!(pdfs.iter().all(|p| p.is_file()), "file PDF ở nguyên");
    assert_eq!(
        on_disk(&root),
        [
            "Ghi chú",
            "Ghi chú/Cuối.md",
            "Ghi chú/Dở dang.md",
            "Ghi chú/Ghi chú muc-luc.md",
            "Ghi chú/Trích.md",
            "Ghi chú/Đầu.md",
            "Hình.md",
            "PDF",
            "anh.png",
        ]
    );
    for ((_, text), id) in texts.iter().zip(&ids) {
        let n = now.notes.iter().find(|n| n.id == *id).unwrap();
        assert_eq!(read(&n.path), *text);
    }
    let said = now.notice.as_deref().unwrap();
    assert!(
        said.contains("2 PDF") && said.contains("4 ghi chú") && said.contains("1 ghi chú"),
        "{said}"
    );
    for id in [shelf, desk] {
        assert!(now.layout.open_folders.contains(&id));
    }
    // Tìm kiếm và ghi chú kèm vẫn nhận ra file ở chỗ mới
    assert_eq!(app.notes_with("ngày xưa"), 1);
    assert_eq!(app.notes_with("lần trước"), 1);
    let same = ask!(cx, app, companion_note(project, made.pdfs[1].id)).unwrap();
    assert_eq!(same.id, companion.id);

    // Chỉ xếp một lần: người dùng kéo ra ngoài thì lần sau để yên
    let out = vec![into(ItemId::Note(ids[0]), None, "zz")];
    ask!(cx, app, move_entries(project, out, None)).unwrap();
    let before = ask!(cx, app, open_project(project)).unwrap();
    app.backend.close();
    drop(app);
    let app = home.open(cx);
    let after = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!((after.notice.clone(), after.homes), (None, now.homes));
    assert_eq!(places(&after), places(&before));
    assert!(root.join("Trích.md").is_file());
    app.backend.close();
}

/// Thư mục chọn làm project đã có `pdf` viết thường và một file tên "Ghi chú".
#[gpui::test]
async fn ready_made_folders_give_way_to_what_is_there(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let new = home.project("Có sẵn", vec![home.pdf("chu-viet.pdf")]);
    let root = new.folder.clone();
    std::fs::create_dir_all(root.join("pdf")).unwrap();
    std::fs::write(root.join("pdf/sách.pdf"), "của người dùng").unwrap();
    std::fs::write(root.join("Ghi chú"), "một file").unwrap();
    let made = ask!(cx, app, create_project(new)).unwrap();
    let names: Vec<_> = made.folders.iter().map(|f| f.name.as_ref()).collect();
    assert_eq!(names, ["pdf", "Ghi chú (2)"]);
    assert_eq!(made.pdfs[0].folder, made.homes[0]);
    let note = ask!(cx, app, create_note(made.summary.id, "Một".into(), None)).unwrap();
    assert_eq!(note.path, root.join("Ghi chú (2)/Một.md"));
    assert_eq!(
        on_disk(&root),
        [
            "Ghi chú",
            "Ghi chú (2)",
            "Ghi chú (2)/Một.md",
            "pdf",
            "pdf/sách.pdf"
        ]
    );
    app.backend.close();
}

/// Project cũ có thư mục "ghi chú" viết thường, trong đó đã có một ghi chú trùng tên.
#[gpui::test]
async fn tidying_uses_the_folder_as_written_and_never_renames_a_note(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let new = home.project("Cũ", vec![]);
    let root = new.folder.clone();
    let made = ask!(cx, app, create_project(new)).unwrap();
    let project = made.summary.id;
    as_before(cx, &app, &made).await;
    std::fs::create_dir(root.join("ghi chú")).unwrap();
    std::fs::write(root.join("ghi chú/a.md"), "a ở trong").unwrap();
    std::fs::write(root.join("a.md"), "a ở ngoài").unwrap();
    std::fs::write(root.join("b.md"), "xem [a](a.md)").unwrap();
    std::fs::write(root.join("c.md"), "không nối với ai").unwrap();
    // Lần quét đầu chỉ nhận ra ghi chú, lần sau mới xếp
    ask!(cx, app, open_project(project)).unwrap();
    wait_for("đã xếp", || root.join("ghi chú/c.md").is_file());
    let now = ask!(cx, app, open_project(project)).unwrap();
    let home = now.folders.iter().find(|f| Some(f.id) == now.homes[1]);
    assert_eq!(home.unwrap().name.as_ref(), "ghi chú");
    // `a` mà dời thì thành "a (2).md", và link trong `b` trỏ sang ghi chú khác
    for (file, text) in [
        ("a.md", "a ở ngoài"),
        ("b.md", "xem [a](a.md)"),
        ("ghi chú/a.md", "a ở trong"),
    ] {
        assert_eq!(read(&root.join(file)), text);
    }
    app.backend.close();
}

/// Giữ phím dời: nhiều lần gọi liền nhau, lần cuối phải thắng.
#[gpui::test]
async fn moves_are_done_in_the_order_they_were_asked(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let new = home.project("Nhanh", vec![home.pdf("chu-viet.pdf")]);
    let made = ask!(cx, app, create_project(new)).unwrap();
    let (project, doc) = (made.summary.id, ItemId::Pdf(made.pdfs[0].id));
    let keys = ["b", "c", "d", "e", "f", "g", "h", "i", "j", "k"];
    let mut asked = Vec::new();
    for key in keys {
        let moves = vec![into(doc, None, key)];
        asked.push(cx.update(|cx| app.library.move_entries(project, moves, None, cx)));
    }
    // Lần gọi bị bỏ giữa chừng không được chặn các lần sau
    drop(asked.remove(4));
    let mut seen = Vec::new();
    for task in asked {
        seen.push(task.await.unwrap().pdfs[0].2.clone());
    }
    assert!(seen.is_sorted(), "{seen:?}");
    assert_eq!(seen.last().unwrap(), "k");
    app.backend.close();
}

#[gpui::test]
async fn an_arranged_project_keeps_its_arrangement(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let new = home.project(
        "Đã xếp",
        vec![home.pdf("chu-viet.pdf"), home.pdf("muc-luc.pdf")],
    );
    let root = new.folder.clone();
    let made = ask!(cx, app, create_project(new)).unwrap();
    let project = made.summary.id;
    as_before(cx, &app, &made).await;
    let one = ask!(cx, app, create_note(project, "Một".into(), None)).unwrap();
    let [first, second] = [0, 1].map(|i| ItemId::Pdf(made.pdfs[i].id));
    let inside = vec![
        into(first, None, "a"),
        into(ItemId::Note(one.id), None, "b"),
    ];
    let (chapter, _) = ask!(
        cx,
        app,
        create_folder(project, named("Chương 1", None, inside))
    )
    .unwrap();

    // Chỉ còn một PDF ở ngoài: thêm đúng thư mục cho nó
    let now = ask!(cx, app, open_project(project)).unwrap();
    let [Some(shelf), None] = now.homes else {
        panic!("{:?}", now.homes)
    };
    let at = |p: &ProjectData, id| {
        p.pdfs
            .iter()
            .find(|d| ItemId::Pdf(d.id) == id)
            .unwrap()
            .folder
    };
    assert_eq!(
        (at(&now, first), at(&now, second)),
        (Some(chapter), Some(shelf))
    );
    assert_eq!(now.notes[0].folder, Some(chapter));
    assert_eq!(on_disk(&root), ["Chương 1", "Chương 1/Một.md", "PDF"]);
    let names: Vec<_> = now.folders.iter().map(|f| f.name.as_ref()).collect();
    assert_eq!(names, ["Chương 1", "PDF"]);

    // Đã xếp hết vào thư mục của mình: không thêm gì, không nói gì
    let all = vec![into(second, Some(chapter), "c")];
    ask!(cx, app, move_entries(project, all, None)).unwrap();
    as_before(cx, &app, &now).await;
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!((now.folders.len(), now.homes), (1, [None, None]));
    assert_eq!(now.notice, None);
    app.backend.close();
}

#[gpui::test]
async fn notes_with_unsaved_text_or_no_disk_are_not_moved(cx: &mut TestAppContext) {
    let home = Home::new();
    let app = home.open(cx);
    let new = home.project("Dở", vec![]);
    let root = new.folder.clone();
    let made = ask!(cx, app, create_project(new)).unwrap();
    let project = made.summary.id;
    as_before(cx, &app, &made).await;
    let note = ask!(cx, app, create_note(project, "Nháp".into(), None)).unwrap();
    ask!(cx, app, create_note(project, "Khác".into(), None)).unwrap();
    let notes = StoreNotes::new(app.backend.clone());
    let mut open = cx.update(|cx| notes.open(note.id, cx)).await.ok().unwrap();
    std::fs::write(&note.path, "của họ").unwrap();
    open.buffer.edit("của tôi".into());
    reaches(&open, SaveState::Conflict);
    drop(open);

    // Ổ chưa gắn: chưa xếp gì, cũng không coi là đã xếp
    let away = home.path("tạm");
    explorer::rename(&root, &away).unwrap();
    std::fs::create_dir(&root).unwrap();
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!((now.notes.len(), now.folders.len()), (2, 0));
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    explorer::remove_dir(&root).unwrap();
    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!((now.notes.len(), now.folders.len()), (2, 0));
    explorer::rename(&away, &root).unwrap();

    let now = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!(
        on_disk(&root),
        ["Ghi chú", "Ghi chú/Khác.md", "Nháp.md", "PDF"]
    );
    assert_eq!(now.notes.len(), 2);
    let open = cx.update(|cx| notes.open(note.id, cx)).await.ok().unwrap();
    assert_eq!(&*open.drafts[0].text, "của tôi");
    drop(open);
    app.backend.close();
}

#[gpui::test]
async fn a_folder_that_already_has_notes_is_left_as_it_is(cx: &mut TestAppContext) {
    let home = Home::new();
    let vault = home.path("Tài liệu/Kho");
    std::fs::create_dir_all(vault.join("Toán")).unwrap();
    std::fs::write(vault.join("Nhật ký.md"), "chữ").unwrap();
    std::fs::write(vault.join("Toán/Tích phân.md"), "chữ").unwrap();
    let app = home.open(cx);
    let made = ask!(cx, app, adopt_project(vault.clone())).unwrap();
    let project = made.summary.id;
    let same = ["Nhật ký.md", "Toán", "Toán/Tích phân.md"];
    assert_eq!(on_disk(&vault), same);
    assert_eq!((made.homes, made.notice), ([None, None], None));
    let again = ask!(cx, app, open_project(project)).unwrap();
    assert_eq!((on_disk(&vault).len(), again.folders.len()), (3, 1));
    let note = ask!(cx, app, create_note(project, "Mới".into(), None)).unwrap();
    assert_eq!(note.path, vault.join("Mới.md"));
    app.backend.close();
}
