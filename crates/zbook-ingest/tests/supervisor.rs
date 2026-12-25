//! Giám sát worker bằng tiến trình thật. File test này tự làm `main`: chạy với `--worker` thì nó là worker.
//!
//! Phần lớn test dùng worker giả, điều khiển bằng [`Script`] nhét trong đường dẫn file, nên không cần PDFium hay
//! Tesseract. Test tên `real_*` dùng PDFium, Tesseract và PDF mẫu thật.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use zbook_core::text::normalize::{Form, normalize_str};
use zbook_core::text::quality::Lang;
use zbook_core::{DocId, PageIx};
use zbook_ingest::*;
use zbook_pdf::{CharBox, GrayImage, OutlineItem, PageExtract, PageSize, PdfFile};

const FAKE: &str = "--worker-gia";
const APP: &str = "--app-gia";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--worker") {
        return run_worker();
    }
    if args.iter().any(|a| a == FAKE) {
        // Trên Windows worker không tự thoát khi app sập: việc đó là của Job Object, và test phải thấy nó làm được.
        let orphaned = || {
            if cfg!(unix) {
                std::process::exit(0);
            }
        };
        let _ = serve(
            std::io::stdin(),
            std::io::stdout(),
            FakeBackend::default(),
            orphaned,
        );
        return ExitCode::SUCCESS;
    }
    if let [mode, path] = &args[..]
        && mode == APP
    {
        let config = IngestConfig {
            silence: Duration::from_secs(60),
            ..config(FAKE)
        };
        let service = Ingest::start(config, Box::new(Memory::default())).unwrap();
        service.add(vec![job(1, path.into())]);
        hang();
    }
    run_tests(&args)
}

macro_rules! tests {
    ($($name:ident),+ $(,)?) => { &[$((stringify!($name), $name as fn())),+] };
}

/// Bộ chạy tối giản: hỗ trợ lọc theo tên, `--list` và `--ignored` của cargo.
fn run_tests(args: &[String]) -> ExitCode {
    let all: &[(&str, fn())] = tests![
        every_page_is_extracted_once,
        page_that_kills_pdfium_goes_to_crash_pages,
        page_that_kills_pdfium_while_drawing_for_ocr,
        page_that_fails_ocr_twice_is_failed_but_still_readable,
        silent_tesseract_is_not_a_crash_but_silent_pdfium_is,
        file_that_kills_pdfium_on_open_is_broken,
        crash_in_outline_only_loses_the_outline,
        odd_files_do_not_block_the_others,
        killed_worker_does_not_redo_finished_pages,
        only_missing_pages_are_done_after_restart,
        ocr_yields_to_ai_and_to_the_user,
        jumping_to_a_page_moves_it_to_the_front,
        two_pages_at_once_when_allowed,
        removed_file_is_dropped_midway,
        password_can_be_given_later,
        full_disk_stops_work_without_losing_pages,
        broken_worker_program_blames_nobody,
        missing_tesseract_only_stops_ocr,
        dropping_the_service_ends_the_worker,
        crash_of_the_app_ends_the_worker,
        real_mixed_file_becomes_searchable,
        real_legacy_font_and_hidden_text_are_recognized_again,
        real_locked_and_damaged_files,
    ];
    let ignored: &[(&str, fn())] = tests![real_measure_ocr];
    let flag = |f: &str| args.iter().any(|a| a == f);
    let wanted: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    let list = if flag("--ignored") { ignored } else { all };
    let picked: Vec<_> = list
        .iter()
        .filter(|(n, _)| wanted.is_empty() || wanted.iter().any(|w| n.contains(w.as_str())))
        .collect();
    if flag("--list") {
        picked.iter().for_each(|(n, _)| println!("{n}: test"));
        return ExitCode::SUCCESS;
    }
    println!("\nrunning {} tests", picked.len());
    let mut failed = 0;
    for (name, test) in &picked {
        let started = Instant::now();
        let ok = std::panic::catch_unwind(test).is_ok();
        failed += usize::from(!ok);
        println!(
            "test {name} ... {} ({:.1?})",
            if ok { "ok" } else { "FAILED" },
            started.elapsed()
        );
    }
    println!(
        "\ntest result: {} passed; {failed} failed\n",
        picked.len() - failed
    );
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

// ---------------------------------------------------------------- worker giả

/// Kịch bản của một file giả. Danh sách là các trang gặp chuyện đó.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Script {
    pages: u32,
    /// Mọi trang là ảnh quét.
    scan: bool,
    password: Option<String>,
    crash_open: bool,
    crash_outline: bool,
    crash_extract: Vec<u32>,
    crash_gray: Vec<u32>,
    hang_gray: Vec<u32>,
    hang_ocr: Vec<u32>,
    ocr_error: Vec<u32>,
    no_tesseract: bool,
    ocr_ms: u64,
    /// Mỗi việc worker làm ghi một dòng, kèm số tiến trình.
    log: PathBuf,
}

#[derive(Default)]
struct FakeBackend {
    docs: BTreeMap<DocId, Script>,
    drawing: Option<(DocId, u32)>,
}

impl FakeBackend {
    fn note(&self, doc: DocId, what: &str) {
        let log = &self.docs[&doc].log;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .unwrap();
        f.write_all(format!("{} {what}\n", std::process::id()).as_bytes())
            .unwrap();
    }
}

fn hang() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

impl Backend for FakeBackend {
    fn open(
        &mut self,
        doc: DocId,
        path: &Path,
        password: Option<&str>,
    ) -> Result<OpenedDoc, OpenProblem> {
        let script: Script = serde_json::from_str(path.to_str().unwrap()).unwrap();
        let (pages, crash, needed) = (script.pages, script.crash_open, script.password.clone());
        self.docs.insert(doc, script);
        self.note(doc, "open");
        if crash {
            std::process::abort();
        }
        match (needed, password) {
            (Some(_), None) => return Err(OpenProblem::PasswordRequired),
            (Some(a), Some(b)) if a != b => return Err(OpenProblem::WrongPassword),
            _ => {}
        }
        Ok(OpenedDoc {
            pages: vec![
                PageSize {
                    width: 100.0,
                    height: 100.0
                };
                pages as usize
            ],
        })
    }

    fn outline(&mut self, doc: DocId) -> Vec<OutlineItem> {
        self.note(doc, "outline");
        if self.docs[&doc].crash_outline {
            std::process::abort();
        }
        vec![OutlineItem {
            title: "Chương 1".into(),
            level: 0,
            page: Some(PageIx(0)),
            y: None,
        }]
    }

    fn close(&mut self, doc: DocId) {
        self.docs.remove(&doc);
    }

    fn extract(&mut self, doc: DocId, page: PageIx) -> Result<PageExtract, BackendError> {
        self.note(doc, &format!("extract {}", page.0));
        let script = &self.docs[&doc];
        if script.crash_extract.contains(&page.0) {
            std::process::abort();
        }
        if script.scan {
            return Ok(PageExtract {
                image_coverage: 1.0,
                ..Default::default()
            });
        }
        let text = format!(
            "Trang {} có lớp chữ sẵn và dùng được ngay để tìm kiếm.\n",
            page.0
        );
        let geom = vec![[0; 4]; text.chars().count()];
        Ok(PageExtract {
            text,
            geom,
            ..Default::default()
        })
    }

    fn gray(&mut self, doc: DocId, page: PageIx, dpi: u32) -> Result<GrayImage, BackendError> {
        self.note(doc, &format!("gray {} {dpi}", page.0));
        let script = &self.docs[&doc];
        if script.crash_gray.contains(&page.0) {
            std::process::abort();
        }
        if script.hang_gray.contains(&page.0) {
            hang();
        }
        self.drawing = Some((doc, page.0));
        Ok(GrayImage {
            width: 100,
            height: 100,
            data: vec![255; 10_000],
        })
    }

    fn recognize(
        &mut self,
        _image: &GrayImage,
        _dpi: u32,
        _limit: Duration,
        cancel: Cancel<'_>,
    ) -> Result<Vec<Word>, OcrError> {
        let (doc, page) = self.drawing.unwrap();
        let script = self.docs[&doc].clone();
        if script.no_tesseract {
            return Err(OcrError::Unavailable("không thấy tesseract".into()));
        }
        if script.hang_ocr.contains(&page) {
            hang();
        }
        if script.ocr_error.contains(&page) {
            return Err(OcrError::Failed("ảnh lạ".into()));
        }
        let until = Instant::now() + Duration::from_millis(script.ocr_ms);
        while Instant::now() < until {
            if cancel() {
                return Err(OcrError::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        self.note(doc, &format!("ocr {page}"));
        let text = format!("Trang{page}");
        Ok(vec![Word {
            line: (1, 1, 1),
            left: 0,
            top: 0,
            width: 50,
            height: 10,
            confidence: 95.0,
            text,
        }])
    }
}

// ---------------------------------------------------------------- kho giả

#[derive(Default)]
struct Record {
    opened: BTreeMap<DocId, usize>,
    outlines: BTreeMap<DocId, usize>,
    problems: Vec<(DocId, OpenProblem)>,
    pages: BTreeMap<(DocId, u32), PageContent>,
    /// Trang được ghi `ready`, đếm cả lần ghi lại.
    ready_writes: Vec<(DocId, u32)>,
    need_ocr: Vec<(DocId, u32, OcrReason)>,
    attempts: Vec<(DocId, u32, bool)>,
    crashes: Vec<(DocId, u32)>,
    langs: Vec<(DocId, Lang)>,
    status: Vec<Status>,
    disk_full: bool,
}

impl Record {
    fn ready(&self, doc: i64) -> Vec<u32> {
        self.pages
            .keys()
            .filter(|(d, _)| d.0 == doc)
            .map(|(_, p)| *p)
            .collect()
    }

    fn activity(&self) -> Option<&Activity> {
        self.status.last().map(|s| &s.activity)
    }

    fn idle(&self) -> bool {
        self.activity() == Some(&Activity::Idle)
    }
}

#[derive(Clone, Default)]
struct Memory(Arc<(Mutex<Record>, Condvar)>);

impl Memory {
    fn edit<T>(&self, f: impl FnOnce(&mut Record) -> T) -> T {
        let r = f(&mut self.0.0.lock().unwrap_or_else(|e| e.into_inner()));
        self.0.1.notify_all();
        r
    }

    /// Chờ tới khi điều kiện đúng; quá 20 giây thì hỏng.
    fn until(&self, what: &str, cond: impl Fn(&Record) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut r = self.0.0.lock().unwrap_or_else(|e| e.into_inner());
        while !cond(&r) {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero(),
                "chờ mãi không thấy: {what}. Trạng thái {:?}, lỗi {:?}, sập {:?}, vấn đề {:?}",
                r.status.last(),
                r.attempts,
                r.crashes,
                r.problems
            );
            r = self
                .0
                .1
                .wait_timeout(r, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    fn write(&self, f: impl FnOnce(&mut Record)) -> SinkResult {
        self.edit(|r| {
            if r.disk_full {
                return Err(SinkError("hết đĩa".into()));
            }
            f(r);
            Ok(())
        })
    }
}

impl IngestSink for Memory {
    fn opened(&mut self, doc: DocId, pages: &[PageSize]) -> SinkResult {
        self.write(|r| {
            r.opened.insert(doc, pages.len());
        })
    }
    fn outline(&mut self, doc: DocId, items: &[OutlineItem]) -> SinkResult {
        self.write(|r| {
            r.outlines.insert(doc, items.len());
        })
    }
    fn problem(&mut self, doc: DocId, problem: &OpenProblem) -> SinkResult {
        self.write(|r| r.problems.push((doc, problem.clone())))
    }
    fn page_ready(&mut self, doc: DocId, page: PageIx, content: PageContent) -> SinkResult {
        assert_eq!(content.geom.len(), content.text.chars().count());
        self.write(|r| {
            r.ready_writes.push((doc, page.0));
            r.pages.insert((doc, page.0), content);
        })
    }
    fn page_needs_ocr(&mut self, doc: DocId, page: PageIx, reason: OcrReason) -> SinkResult {
        self.write(|r| r.need_ocr.push((doc, page.0, reason)))
    }
    fn page_attempt_failed(
        &mut self,
        doc: DocId,
        page: PageIx,
        _error: &str,
        gave_up: bool,
    ) -> SinkResult {
        self.write(|r| r.attempts.push((doc, page.0, gave_up)))
    }
    fn page_crashed(&mut self, doc: DocId, page: PageIx) -> SinkResult {
        self.write(|r| r.crashes.push((doc, page.0)))
    }
    fn language(&mut self, doc: DocId, lang: Lang) -> SinkResult {
        self.write(|r| r.langs.push((doc, lang)))
    }
    fn status(&mut self, status: &Status) {
        self.edit(|r| r.status.push(status.clone()));
    }
}

// ---------------------------------------------------------------- dựng cảnh

struct Stage {
    dir: tempfile::TempDir,
    memory: Memory,
    ingest: Ingest,
}

fn config(mode: &str) -> IngestConfig {
    let mut worker = WorkerCommand::this_exe().unwrap();
    worker.args = vec![mode.into()];
    let dir = std::env::temp_dir();
    worker.log = Some(dir.join("zbook-test-worker.log"));
    IngestConfig {
        silence: Duration::from_secs(1),
        resume_after_ai: Duration::from_millis(300),
        ..IngestConfig::new(worker)
    }
}

fn stage_with(config: IngestConfig) -> Stage {
    let memory = Memory::default();
    let ingest = Ingest::start(config, Box::new(memory.clone())).unwrap();
    Stage {
        dir: tempfile::tempdir().unwrap(),
        memory,
        ingest,
    }
}

fn stage() -> Stage {
    stage_with(config(FAKE))
}

fn job(doc: i64, path: PathBuf) -> DocJob {
    DocJob {
        doc: DocId(doc),
        path,
        password: None,
        pages: vec![],
        want_outline: true,
        want_language: true,
        recheck: false,
    }
}

impl Stage {
    fn log(&self) -> PathBuf {
        self.dir.path().join("viec.log")
    }

    fn fake(&self, doc: i64, script: Script) -> DocJob {
        let script = Script {
            log: self.log(),
            ..script
        };
        job(doc, serde_json::to_string(&script).unwrap().into())
    }

    /// (số tiến trình, việc) theo thứ tự đã làm.
    fn done(&self) -> Vec<(u32, String)> {
        let log = std::fs::read_to_string(self.log()).unwrap_or_default();
        log.lines()
            .map(|l| l.split_once(' ').unwrap())
            .map(|(pid, what)| (pid.parse().unwrap(), what.to_owned()))
            .collect()
    }

    fn count(&self, what: &str) -> usize {
        self.done().iter().filter(|(_, w)| w == what).count()
    }

    fn finish(&self) {
        self.memory.until("xong việc", Record::idle);
    }
}

fn p(doc: i64, page: u32) -> (DocId, u32) {
    (DocId(doc), page)
}

// ---------------------------------------------------------------- worker giả: test

fn every_page_is_extracted_once() {
    let s = stage();
    s.ingest.add(vec![s.fake(
        1,
        Script {
            pages: 40,
            ..Default::default()
        },
    )]);
    s.memory.until("đủ 40 trang", |r| r.pages.len() == 40);
    s.finish();
    s.memory.edit(|r| {
        assert_eq!(r.opened[&DocId(1)], 40);
        assert_eq!(r.outlines[&DocId(1)], 1);
        assert_eq!(r.ready_writes, (0..40).map(|i| p(1, i)).collect::<Vec<_>>());
        assert_eq!(r.langs, [(DocId(1), Lang::Vi)]);
        assert!(r.attempts.is_empty() && r.crashes.is_empty() && r.problems.is_empty());
        assert_eq!(r.status.last().unwrap().docs[0].ready, 40);
    });
    assert_eq!(s.count("open"), 1);
}

fn page_that_kills_pdfium_goes_to_crash_pages() {
    let s = stage();
    s.ingest.add(vec![s.fake(
        1,
        Script {
            pages: 20,
            crash_extract: vec![3],
            ..Default::default()
        },
    )]);
    s.memory.until("19 trang kia xong", |r| r.pages.len() == 19);
    s.finish();
    s.memory.edit(|r| {
        assert_eq!(r.attempts, [(DocId(1), 3, false), (DocId(1), 3, true)]);
        assert_eq!(r.crashes, [p(1, 3), p(1, 3)]);
        assert_eq!(r.ready_writes.len(), 19, "không trang nào làm lại");
    });
    assert_eq!(
        (
            s.count("extract 2"),
            s.count("extract 3"),
            s.count("extract 4")
        ),
        (1, 2, 1)
    );
}

fn page_that_kills_pdfium_while_drawing_for_ocr() {
    let s = stage();
    s.ingest.add(vec![s.fake(
        1,
        Script {
            pages: 4,
            scan: true,
            crash_gray: vec![1],
            ..Default::default()
        },
    )]);
    s.memory.until("ba trang kia xong", |r| r.pages.len() == 3);
    s.finish();
    s.memory.edit(|r| {
        assert_eq!(r.crashes, [p(1, 1), p(1, 1)]);
        assert_eq!(r.ready(1), [0, 2, 3]);
    });
    assert_eq!(
        s.count("extract 0"),
        1,
        "không trích chữ lại sau khi worker chết"
    );
}

fn page_that_fails_ocr_twice_is_failed_but_still_readable() {
    let s = stage();
    s.ingest.add(vec![s.fake(
        1,
        Script {
            pages: 3,
            scan: true,
            ocr_error: vec![0],
            ..Default::default()
        },
    )]);
    s.memory.until("hai trang kia xong", |r| {
        r.pages.len() == 2 && r.attempts.len() == 2
    });
    s.finish();
    s.memory.edit(|r| {
        assert_eq!(r.attempts, [(DocId(1), 0, false), (DocId(1), 0, true)]);
        assert!(r.crashes.is_empty());
        assert_eq!(r.status.last().unwrap().docs[0].failed, 1);
    });
    // "Thử lại" chạy đúng trang đó.
    s.ingest.retry(DocId(1), Some(PageIx(0)));
    s.memory.until("thử lại", |r| r.attempts.len() == 4);
    s.finish();
    assert_eq!((s.count("extract 0"), s.count("extract 1")), (2, 1));
}

fn silent_tesseract_is_not_a_crash_but_silent_pdfium_is() {
    let s = stage();
    let script = Script {
        pages: 4,
        scan: true,
        hang_ocr: vec![0],
        hang_gray: vec![2],
        ..Default::default()
    };
    s.ingest.add(vec![s.fake(1, script)]);
    s.memory
        .until("hai trang tốt xong, hai trang treo bị bỏ", |r| {
            r.pages.len() == 2 && r.attempts.len() == 4
        });
    s.memory.edit(|r| {
        assert_eq!(r.ready(1), [1, 3]);
        assert_eq!(r.crashes, [p(1, 2), p(1, 2)]);
    });
}

fn file_that_kills_pdfium_on_open_is_broken() {
    let s = stage();
    s.ingest.add(vec![
        s.fake(
            1,
            Script {
                pages: 3,
                crash_open: true,
                ..Default::default()
            },
        ),
        s.fake(
            2,
            Script {
                pages: 3,
                ..Default::default()
            },
        ),
    ]);
    s.memory
        .until("file kia vẫn xong", |r| r.ready(2).len() == 3);
    s.finish();
    s.memory.edit(|r| {
        assert!(
            matches!(&r.problems[..], [(DocId(1), OpenProblem::Broken(_))]),
            "{:?}",
            r.problems
        );
        assert!(r.crashes.is_empty());
    });
    assert_eq!(s.count("open"), 2 + 1);
}

fn crash_in_outline_only_loses_the_outline() {
    let s = stage();
    s.ingest.add(vec![s.fake(
        1,
        Script {
            pages: 3,
            crash_outline: true,
            ..Default::default()
        },
    )]);
    s.memory
        .until("chữ vẫn trích được", |r| r.ready(1).len() == 3);
    s.finish();
    s.memory
        .edit(|r| assert!(r.problems.is_empty() && r.outlines.is_empty()));
    assert_eq!(s.count("outline"), 1);
}

fn odd_files_do_not_block_the_others() {
    let s = stage();
    let mut odd_path = job(2, PathBuf::new());
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        odd_path.path = std::ffi::OsString::from_vec(b"/a/\xff.pdf".to_vec()).into();
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        odd_path.path = std::ffi::OsString::from_wide(&[0x61, 0xD800]).into();
    }
    let huge = s.fake(
        1,
        Script {
            pages: 100_001,
            ..Default::default()
        },
    );
    s.ingest.add(vec![
        huge,
        odd_path,
        s.fake(
            3,
            Script {
                pages: 2,
                ..Default::default()
            },
        ),
    ]);
    s.memory
        .until("file thứ ba vẫn xong", |r| r.ready(3).len() == 2);
    s.finish();
    s.memory.edit(|r| {
        assert!(matches!(&r.problems[0], (DocId(1), OpenProblem::Broken(_))));
        assert!(
            matches!(&r.problems[1], (DocId(2), OpenProblem::Unreadable(_))),
            "{:?}",
            r.problems
        );
    });
}

fn killed_worker_does_not_redo_finished_pages() {
    let s = stage();
    s.ingest.add(vec![s.fake(
        1,
        Script {
            pages: 30,
            scan: true,
            ocr_ms: 20,
            ..Default::default()
        },
    )]);
    // Giết ba lần, mỗi lần khi đã xong thêm vài trang.
    let mut killed = Vec::new();
    for target in [5, 12, 20] {
        // Trên máy chậm, kết quả của worker đã chết có thể đủ số trang trước khi worker mới kịp làm.
        let last = || s.done().last().map(|(pid, _)| *pid);
        s.memory.until("worker mới làm thêm vài trang", |r| {
            r.pages.len() >= target && last().is_some_and(|pid| !killed.contains(&pid))
        });
        let pid = last().unwrap();
        kill(pid);
        killed.push(pid);
    }
    s.memory.until("đủ 30 trang", |r| r.pages.len() == 30);
    s.finish();
    s.memory.edit(|r| {
        assert_eq!(r.ready_writes.len(), 30, "có trang bị ghi lại");
        assert!(r.attempts.iter().all(|(_, _, gave_up)| !gave_up));
    });
    let pids: std::collections::BTreeSet<u32> = s.done().iter().map(|(pid, _)| *pid).collect();
    assert_eq!(pids.len(), 4);
    for page in 0..30 {
        assert_eq!(s.count(&format!("extract {page}")), 1);
    }
}

fn only_missing_pages_are_done_after_restart() {
    let s = stage();
    let known = |state| KnownPage { state, tries: 0 };
    use PageState::*;
    let mut job = s.fake(
        1,
        Script {
            pages: 5,
            scan: true,
            ..Default::default()
        },
    );
    job.pages = [Ready, NeedOcr, Ready, Failed, Pending].map(known).into();
    s.ingest.add(vec![job]);
    s.memory
        .until("hai trang còn thiếu", |r| r.pages.len() == 2);
    s.finish();
    let done: Vec<String> = s
        .done()
        .into_iter()
        .map(|(_, w)| w)
        .filter(|w| !w.starts_with("gray"))
        .collect();
    assert_eq!(done, ["open", "outline", "extract 4", "ocr 1", "ocr 4"]);
    s.memory
        .edit(|r| assert!(r.opened.is_empty(), "kho đã có cỡ trang"));
}

fn ocr_yields_to_ai_and_to_the_user() {
    let s = stage();
    s.ingest.add(vec![s.fake(
        1,
        Script {
            pages: 200,
            scan: true,
            ocr_ms: 5,
            ..Default::default()
        },
    )]);
    let still = |s: &Stage| {
        // Trang đang dở được làm nốt, sau đó đứng yên.
        std::thread::sleep(Duration::from_millis(100));
        let before = s.memory.edit(|r| r.pages.len());
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(s.memory.edit(|r| r.pages.len()), before);
        before
    };
    s.memory.until("đã chạy vài trang", |r| r.pages.len() > 3);
    s.ingest.set_ai_busy(true);
    let n = still(&s);
    s.memory.until("báo nhường AI", |r| {
        r.activity() == Some(&Activity::WaitingForAi)
    });
    let freed = Instant::now();
    s.ingest.set_ai_busy(false);
    s.memory.until("chạy tiếp", |r| r.pages.len() > n);
    assert!(
        freed.elapsed() >= Duration::from_millis(300),
        "phải chờ một lúc sau khi AI xong"
    );

    s.ingest.pause();
    still(&s);
    s.memory.until("báo tạm dừng", |r| {
        r.activity() == Some(&Activity::Paused)
    });
    s.ingest.resume();
    s.memory.until("xong cả", |r| r.pages.len() == 200);
}

fn jumping_to_a_page_moves_it_to_the_front() {
    let s = stage();
    s.ingest.set_ai_busy(true);
    s.ingest.set_views(vec![View {
        doc: DocId(1),
        page: PageIx(10),
    }]);
    s.ingest.add(vec![s.fake(
        1,
        Script {
            pages: 40,
            scan: true,
            ocr_ms: 20,
            ..Default::default()
        },
    )]);
    s.memory.until("trích chữ xong", |r| r.need_ocr.len() == 40);
    s.ingest.set_ai_busy(false);
    s.memory.until("hai trang đầu", |r| r.pages.len() == 2);
    s.ingest.set_views(vec![View {
        doc: DocId(1),
        page: PageIx(30),
    }]);
    s.memory.until("vài trang nữa", |r| r.pages.len() >= 6);
    let order: Vec<u32> = s
        .memory
        .edit(|r| r.ready_writes.iter().map(|w| w.1).collect());
    assert_eq!(order[..2], [10, 11]);
    // Tối đa một trang đang dở (và một trang vừa giao) theo thứ tự cũ.
    let at = order.iter().position(|&p| p == 30).unwrap();
    assert!(at <= 4, "{order:?}");
    assert_eq!(order[at + 1], 31);
}

fn two_pages_at_once_when_allowed() {
    let s = stage();
    s.ingest.set_parallel(2);
    s.ingest.add(vec![s.fake(
        1,
        Script {
            pages: 30,
            scan: true,
            ocr_ms: 60,
            ..Default::default()
        },
    )]);
    s.memory.until("hai trang cùng lúc", |r| {
        r.status.iter().any(|s| s.ocr.len() == 2)
    });
    s.memory.until("xong", |r| r.pages.len() == 30);
    s.finish();
    s.memory.edit(|r| assert_eq!(r.ready_writes.len(), 30));
}

fn removed_file_is_dropped_midway() {
    let s = stage();
    s.ingest.add(vec![
        s.fake(
            1,
            Script {
                pages: 5,
                scan: true,
                ocr_ms: 60_000,
                ..Default::default()
            },
        ),
        s.fake(
            2,
            Script {
                pages: 2,
                scan: true,
                ..Default::default()
            },
        ),
    ]);
    s.memory.until("đang OCR file 1", |r| {
        r.status
            .last()
            .is_some_and(|s| s.ocr == [(DocId(1), PageIx(0))])
    });
    s.ingest.remove(DocId(1));
    s.memory
        .until("chuyển sang file 2 ngay", |r| r.ready(2).len() == 2);
    s.finish();
    s.memory.edit(|r| {
        assert!(r.ready(1).is_empty() && r.attempts.is_empty() && r.crashes.is_empty());
        assert_eq!(r.status.last().unwrap().docs.len(), 1);
    });
}

fn password_can_be_given_later() {
    let s = stage();
    let locked = s.fake(
        1,
        Script {
            pages: 2,
            password: Some("mật".into()),
            ..Default::default()
        },
    );
    let with = |pw: &str| DocJob {
        password: Some(pw.into()),
        ..locked.clone()
    };
    s.ingest.add(vec![locked.clone()]);
    s.memory.until("đòi mật khẩu", |r| {
        r.problems == [(DocId(1), OpenProblem::PasswordRequired)]
    });
    s.ingest.add(vec![with("sai")]);
    s.memory.until("báo sai", |r| {
        r.problems.last() == Some(&(DocId(1), OpenProblem::WrongPassword))
    });
    s.ingest.add(vec![with("mật")]);
    s.memory.until("mở được", |r| r.ready(1).len() == 2);
}

fn full_disk_stops_work_without_losing_pages() {
    let s = stage();
    s.ingest.add(vec![s.fake(
        1,
        Script {
            pages: 40,
            scan: true,
            ocr_ms: 5,
            ..Default::default()
        },
    )]);
    s.memory.until("vài trang", |r| r.pages.len() > 3);
    s.memory.edit(|r| r.disk_full = true);
    s.memory.until("báo bị chặn", |r| {
        matches!(r.activity(), Some(Activity::Blocked(_)))
    });
    s.memory.edit(|r| r.disk_full = false);
    // Đang tạm dừng mà thử lại thì thôi bị chặn, nhưng vẫn tạm dừng
    s.ingest.pause();
    s.ingest.unblock();
    s.memory.until("báo tạm dừng", |r| {
        r.activity() == Some(&Activity::Paused)
    });
    s.ingest.resume();
    s.memory.until("đủ 40 trang", |r| r.pages.len() == 40);
    s.memory
        .edit(|r| assert!(r.attempts.is_empty() && r.ready_writes.len() == 40));
}

fn broken_worker_program_blames_nobody() {
    let mut c = config("--list");
    c.worker.args.push("khong-co-test-nay".into());
    let s = stage_with(c);
    s.ingest.add(vec![s.fake(
        1,
        Script {
            pages: 2,
            ..Default::default()
        },
    )]);
    s.memory.until("báo bị chặn", |r| {
        matches!(r.activity(), Some(Activity::Blocked(_)))
    });
    s.memory
        .edit(|r| assert!(r.problems.is_empty() && r.attempts.is_empty()));
}

fn missing_tesseract_only_stops_ocr() {
    let s = stage();
    s.ingest.add(vec![
        s.fake(
            1,
            Script {
                pages: 3,
                scan: true,
                no_tesseract: true,
                ..Default::default()
            },
        ),
        s.fake(
            2,
            Script {
                pages: 3,
                ..Default::default()
            },
        ),
    ]);
    s.memory
        .until("file có chữ vẫn xong", |r| r.ready(2).len() == 3);
    s.memory.until("báo bị chặn", |r| {
        matches!(r.activity(), Some(Activity::OcrBlocked(_)))
    });
    s.memory.edit(|r| {
        assert!(r.attempts.is_empty(), "không tính vào số lần thử của trang");
        assert_eq!(r.status.last().unwrap().docs[0].need_ocr, 3);
    });
}

fn dropping_the_service_ends_the_worker() {
    let s = stage();
    s.ingest.add(vec![s.fake(
        1,
        Script {
            pages: 5,
            scan: true,
            ocr_ms: 60_000,
            ..Default::default()
        },
    )]);
    s.memory.until("đang OCR", |r| {
        r.status.last().is_some_and(|s| !s.ocr.is_empty())
    });
    let pid = s.done().last().unwrap().0;
    assert!(alive(pid));
    let started = Instant::now();
    drop(s.ingest);
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(!alive(pid));
}

/// App chết ngang khi worker đang kẹt trong PDFium: không được để lại tiến trình nào.
fn crash_of_the_app_ends_the_worker() {
    let s = stage();
    let stuck = s.fake(
        1,
        Script {
            pages: 2,
            scan: true,
            hang_gray: vec![0],
            ..Default::default()
        },
    );
    let mut app = std::process::Command::new(std::env::current_exe().unwrap());
    let mut app = app.arg(APP).arg(&stuck.path).spawn().unwrap();
    let wait = |what: &str, cond: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !cond() {
            assert!(Instant::now() < deadline, "chờ mãi không thấy: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    wait("worker kẹt", &|| s.count("gray 0 200") == 1);
    let worker = s.done().last().unwrap().0;
    assert!(alive(worker));
    app.kill().unwrap();
    app.wait().unwrap();
    wait("worker chết theo app", &|| !alive(worker));
}

#[cfg(unix)]
fn kill(pid: u32) {
    assert!(
        std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status()
            .unwrap()
            .success()
    );
}

#[cfg(windows)]
fn kill(pid: u32) {
    assert!(
        std::process::Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .status()
            .unwrap()
            .success()
    );
}

#[cfg(unix)]
fn alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .output()
        .unwrap()
        .status
        .success()
}

#[cfg(windows)]
fn alive(pid: u32) -> bool {
    let filter = format!("PID eq {pid}");
    let out = std::process::Command::new("tasklist")
        .args(["/NH", "/FI", &filter])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).contains(&pid.to_string())
}

// ---------------------------------------------------------------- PDFium và Tesseract thật

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

/// Thiếu PDFium hoặc Tesseract thì bỏ qua, trừ khi CI đòi phải có.
fn runtime_ready() -> bool {
    let missing = zbook_pdf::check_library()
        .map_err(|e| e.to_string())
        .and_then(|()| Tesseract::locate().map(|_| ()).map_err(|e| e.to_string()));
    match missing {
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

fn real_stage() -> Stage {
    stage_with(IngestConfig {
        silence: Duration::from_secs(60),
        ..config("--worker")
    })
}

/// Hộp bao quanh `word` trong trang.
fn find(content: &PageContent, word: &str) -> CharBox {
    let byte = content
        .text
        .find(word)
        .unwrap_or_else(|| panic!("không thấy {word:?} trong {:?}", content.text));
    let from = content.text[..byte].chars().count();
    let boxes = content.geom[from..from + word.chars().count()]
        .iter()
        .copied();
    boxes
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
        .unwrap()
}

fn real_mixed_file_becomes_searchable() {
    if !runtime_ready() {
        return;
    }
    let s = real_stage();
    let path = s.dir.path().join("Giáo trình trộn.pdf");
    std::fs::copy(fixture("tron.pdf"), &path).unwrap();
    let before = hash_file(&path, &Default::default()).unwrap().hash;
    s.ingest.add(vec![job(1, path.clone())]);
    s.memory.until("đủ 3 trang", |r| r.pages.len() == 3);
    s.finish();
    assert_eq!(
        hash_file(&path, &Default::default()).unwrap().hash,
        before,
        "N11"
    );

    let scanned = s.memory.edit(|r| {
        assert_eq!(r.need_ocr, [(DocId(1), 1, OcrReason::NoText)]);
        assert_eq!(r.langs, [(DocId(1), Lang::Vi)]);
        assert_eq!(r.pages[&p(1, 0)].source, TextSource::Native);
        r.pages[&p(1, 1)].clone()
    });
    assert_eq!(scanned.source, TextSource::Ocr);
    assert!(scanned.quality.unwrap() > 0.85, "{:?}", scanned.quality);
    assert!(
        scanned
            .text
            .contains("Giải thích bằng định luật bảo toàn cơ năng."),
        "{:?}",
        scanned.text
    );
    let folded = normalize_str(&scanned.text, Form::Fold);
    for q in ["bien do anh huong", "dinh luat bao toan", "chu ky dao dong"] {
        assert!(folded.contains(q), "{q} không có trong {folded:?}");
    }

    // Hộp của từ OCR nằm đúng chỗ có mực trên trang.
    let bmp = PdfFile::open(&path, None)
        .unwrap()
        .render(PageIx(1), 1200)
        .unwrap();
    let at = |v: u16, n: u32| (u32::from(v) * n / 65535).min(n - 1);
    for word in ["Bài", "lò", "năng."] {
        let b = find(&scanned, word);
        let (x0, y0, x1, y1) = (
            at(b[0], bmp.width),
            at(b[1], bmp.height),
            at(b[2], bmp.width),
            at(b[3], bmp.height),
        );
        let dark = |x: u32, y: u32| bmp.data[((y * bmp.width + x) * 4) as usize] < 110;
        let ink = (y0..=y1)
            .flat_map(|y| (x0..=x1).map(move |x| (x, y)))
            .filter(|&(x, y)| dark(x, y))
            .count();
        let area = ((x1 - x0 + 1) * (y1 - y0 + 1)) as usize;
        assert!(
            ink * 10 > area,
            "{word}: {ink}/{area} điểm mực trong hộp {b:?}"
        );
        let above = y0.saturating_sub(6);
        assert!(
            (x0..=x1).all(|x| !dark(x, above)),
            "{word}: hộp thấp hơn chữ"
        );
    }
}

fn real_legacy_font_and_hidden_text_are_recognized_again() {
    if !runtime_ready() {
        return;
    }
    let s = real_stage();
    s.ingest.add(vec![
        job(1, fixture("vntime.pdf")),
        job(2, fixture("scan-chu-an.pdf")),
        job(3, fixture("chu-viet.pdf")),
    ]);
    s.memory.until("đủ trang", |r| r.pages.len() == 1 + 1 + 3);
    s.finish();
    s.memory.edit(|r| {
        assert_eq!(
            r.need_ocr,
            [
                (DocId(1), 0, OcrReason::BrokenText),
                (DocId(2), 0, OcrReason::BrokenText)
            ]
        );
        let legacy = &r.pages[&p(1, 0)].text;
        assert!(
            legacy.contains("Quang hợp biến năng lượng ánh sáng thành hóa năng."),
            "{legacy:?}"
        );
        let hidden = &r.pages[&p(2, 0)].text;
        assert!(
            hidden.contains("Lực đàn hồi luôn hướng về vị trí cân bằng."),
            "{hidden:?}"
        );
        assert_eq!(
            r.pages[&p(3, 2)].text,
            "",
            "trang trắng là trang xong, không phải trang chờ OCR"
        );
    });
}

fn real_locked_and_damaged_files() {
    if !runtime_ready() {
        return;
    }
    let s = real_stage();
    let locked = job(1, fixture("mat-khau.pdf"));
    s.ingest.add(vec![
        locked.clone(),
        job(2, fixture("hong.pdf")),
        job(3, fixture("mat.pdf")),
    ]);
    s.memory.until("ba vấn đề", |r| r.problems.len() == 3);
    s.memory.edit(|r| {
        assert_eq!(r.problems[0], (DocId(1), OpenProblem::PasswordRequired));
        assert!(matches!(r.problems[1], (DocId(2), OpenProblem::Broken(_))));
        assert_eq!(r.problems[2], (DocId(3), OpenProblem::NotFound));
    });
    s.ingest.add(vec![DocJob {
        password: Some("zbook".into()),
        ..locked
    }]);
    s.memory
        .until("mở bằng mật khẩu", |r| r.ready(1).len() == 1);
}

/// Số đo thô, chạy bằng `--ignored`. Không phải tiêu chí.
fn real_measure_ocr() {
    if !runtime_ready() {
        return;
    }
    let s = real_stage();
    let copies = 10;
    let started = Instant::now();
    s.ingest
        .add((0..copies).map(|i| job(i, fixture("scan.pdf"))).collect());
    s.memory
        .until("20 trang", |r| r.pages.len() == copies as usize * 2);
    let took = started.elapsed();
    s.memory.edit(|r| {
        let q: f32 = r.pages.values().filter_map(|c| c.quality).sum::<f32>() / r.pages.len() as f32;
        println!(
            "OCR {} trang: {:.0} ms mỗi trang, chất lượng {q:.3}",
            r.pages.len(),
            took.as_millis() as f64 / r.pages.len() as f64
        );
    });
}
