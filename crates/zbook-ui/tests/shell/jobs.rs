//! Việc nền: dòng ở chân sidebar, bảng của nó, và dòng ở thanh dưới pane PDF.

use crate::ai::{Ai, first_turn, reading};
use crate::harness::Zbook;
use crate::pdf::press_button;
use gpui::TestAppContext;
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use zbook_ai::model::default_model;
use zbook_core::{DocId, PageIx, ProjectId};
use zbook_ui::actions::*;
use zbook_ui::ai::{Download, Loading};
use zbook_ui::service::{AppEvent, DocJob, JobState, Jobs};
use zbook_ui::strings as s;
use zbook_ui::views::shell::PopupKind;

const BOOK: DocId = DocId(1);

fn job(id: DocId, title: &str, ocr: (u32, u32)) -> DocJob {
    DocJob {
        id,
        project: ProjectId(1),
        title: title.to_owned().into(),
        busy: false,
        pages: 400,
        pending: 0,
        ocr,
        failed: 0,
        minutes: None,
    }
}

fn working() -> Jobs {
    let first = DocJob {
        busy: true,
        minutes: Some(5),
        ..job(DocId(90), "Đề thi các năm", (128, 340))
    };
    Jobs {
        state: JobState::Ocr,
        docs: vec![job(DocId(91), "Bài đọc thêm", (0, 12)), first],
        part: Some(0.4),
        ..Jobs::default()
    }
}

fn send(app: &Zbook, jobs: Jobs, cx: &mut TestAppContext) {
    app.service.send(AppEvent::Jobs(jobs));
    app.settle(cx);
}

fn says(app: &Zbook, label: &str, cx: &mut TestAppContext) -> bool {
    app.on(cx, |window, _| window.try_find_by_label(label).is_some())
}

fn has(app: &Zbook, id: impl Into<gpui::ElementId>, cx: &mut TestAppContext) -> bool {
    let id = id.into();
    app.on(cx, |window, _| window.try_find(id).is_some())
}

fn open(app: &Zbook, cx: &mut TestAppContext) -> Option<PopupKind> {
    app.on(cx, |_, cx| app.shell.read(cx).popup_kind())
}

fn foot(app: &Zbook, label: &str, cx: &mut TestAppContext) -> bool {
    says(app, &s::jobs(label), cx)
}

#[gpui::test]
fn the_foot_opens_the_list_and_pauses_the_queue(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    send(&app, working(), cx);
    assert!(foot(&app, s::JOB_OCR, cx));
    press_button(&app, "jobs", cx);
    assert_eq!(open(&app, cx), Some(PopupKind::Jobs));
    // File đang làm đứng trước file đang chờ, dù nằm sau trong project
    let label = "Đề thi các năm, Nhận dạng chữ 128/340, còn khoảng 5 phút";
    assert!(says(&app, label, cx));
    assert!(says(&app, "Bài đọc thêm, Đang chờ, 12 trang", cx));
    let tops: Vec<_> = [label, "Bài đọc thêm, Đang chờ, 12 trang"]
        .map(|l| app.on(cx, |window, _| window.find_by_label(l).bounds().top()))
        .to_vec();
    assert!(tops[0] < tops[1]);

    press_button(&app, ("pause-ocr", 90_usize), cx);
    assert_eq!(app.service.calls().last().unwrap(), "pause_ocr");
    let paused = Jobs {
        paused: true,
        ..working()
    };
    send(&app, paused, cx);
    assert!(says(&app, "Đề thi các năm, Đã tạm dừng ở 128/340", cx));
    assert!(says(&app, s::JOBS_RESUME_ALL, cx) && !says(&app, s::JOBS_PAUSE_ALL, cx));
    app.press("escape", cx);
    assert_eq!(open(&app, cx), None);
    assert!(foot(&app, s::JOB_PAUSED, cx));

    // Bấm lại vào chân sidebar lúc bảng đang mở là đóng bảng
    press_button(&app, "jobs", cx);
    press_button(&app, "jobs", cx);
    assert_eq!(open(&app, cx), None);
}

/// Trang lỗi báo ở chân sidebar tới khi người dùng mở bảng, rồi thôi.
#[gpui::test]
fn failed_pages_ask_once_and_open_from_the_list(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.service
        .recognize(BOOK, 1000, &[PageIx(60), PageIx(203)]);
    app.settle(cx);
    assert!(foot(&app, "2 trang chưa nhận dạng được", cx));
    press_button(&app, "jobs", cx);
    press_button(&app, ("see-failed", 1_usize), cx);
    assert!(says(&app, "Trang 61, Quá lâu chưa xong", cx));

    // Esc lùi từng lớp
    app.press("escape", cx);
    assert!(!says(&app, "Trang 61, Quá lâu chưa xong", cx));
    assert_eq!(open(&app, cx), Some(PopupKind::Jobs));
    app.press("escape", cx);
    assert_eq!(open(&app, cx), None);
    assert!(foot(&app, s::JOB_OCR, cx));

    press_button(&app, "jobs", cx);
    press_button(&app, ("see-failed", 1_usize), cx);
    press_button(&app, ("failed-page", 203_usize), cx);
    assert_eq!(open(&app, cx), None);
    let page = app.on(cx, |_, cx| {
        let models = app.shell.read(cx).models.clone();
        let tab = models.layout.read(cx).workspace.active_tab()?;
        models.reading.read(cx).page(tab.id)
    });
    assert_eq!(page, Some(PageIx(203)));

    press_button(&app, "jobs", cx);
    press_button(&app, ("retry-failed", 1_usize), cx);
    assert!(app.service.calls().contains(&"retry_pages".to_owned()));
    assert!(says(&app, s::JOBS, cx) && !has(&app, ("retry-failed", 1_usize), cx));
}

/// Trang lỗi thêm lúc đang xem danh sách thì danh sách tự nạp lại, hết lỗi thì về danh sách việc.
#[gpui::test]
fn the_list_of_failed_pages_follows_the_queue(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    app.service.recognize(BOOK, 1000, &[PageIx(60)]);
    app.settle(cx);
    app.act(
        OpenJobs {
            failed: Some(BOOK),
            left: Some(9000.0),
        },
        cx,
    );
    assert!(says(&app, &s::retry_failed(1), cx));
    let edge = app.on(cx, |window, _| window.find("jobs-panel").bounds().right());
    assert!(f32::from(edge) <= 1440.0);
    (app.service).recognize(BOOK, 1000, &[PageIx(60), PageIx(61)]);
    app.settle(cx);
    assert!(says(&app, &s::retry_failed(2), cx) && has(&app, ("failed-page", 61_usize), cx));
    press_button(&app, "retry-all", cx);
    assert!(!has(&app, ("failed-page", 61_usize), cx));
    assert_eq!(open(&app, cx), Some(PopupKind::Jobs));
}

#[gpui::test]
fn a_failed_page_of_another_project_opens_that_project(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let (project, doc) = {
        let other = app.service.project(ProjectId(3)).expect("có");
        (other.summary.id, other.pdfs[0].id)
    };
    let page = PageIx(20);
    app.service.recognize(doc, 1000, &[page]);
    app.settle(cx);
    press_button(&app, "jobs", cx);
    press_button(&app, ("see-failed", doc.0 as usize), cx);
    press_button(&app, ("failed-page", page.0 as usize), cx);
    let (now, at) = app.on(cx, |_, cx| {
        let models = app.shell.read(cx).models.clone();
        let tab = models.layout.read(cx).workspace.active_tab().map(|t| t.id);
        let at = tab.and_then(|tab| models.reading.read(cx).page(tab));
        (models.library.read(cx).project_id(), at)
    });
    assert_eq!((now, at), (Some(project), Some(page)));
}

#[gpui::test]
fn trouble_comes_first_and_offers_another_try(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    let full = Jobs {
        state: JobState::DiskFull,
        ..working()
    };
    send(&app, full, cx);
    assert!(foot(&app, s::JOB_DISK_FULL, cx));
    press_button(&app, "jobs", cx);
    // Bị chặn thì không có gì để tạm dừng
    assert!(!says(&app, s::JOBS_PAUSE_ALL, cx) && !has(&app, ("pause-ocr", 90_usize), cx));
    assert!(says(&app, "Đề thi các năm, Đang chờ, 128/340", cx));
    press_button(&app, "retry-jobs", cx);
    assert_eq!(app.service.calls().last().unwrap(), "retry_jobs");
}

#[gpui::test]
fn one_button_stops_recognition_and_the_download(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    let model = default_model();
    let show = |state: Loading, cx: &mut TestAppContext| {
        r.ai.change(|info| {
            info.downloads = vec![Download {
                id: model.id.clone(),
                got: model.size / 4,
                total: model.size,
                state,
            }]
        });
        r.app().settle(cx);
    };
    show(Loading::Running { rate: None }, cx);
    send(r.app(), working(), cx);
    // Nhận dạng chữ đứng trên tải model
    assert!(foot(r.app(), s::JOB_OCR, cx));
    press_button(r.app(), "jobs", cx);
    press_button(r.app(), "all-jobs", cx);
    assert_eq!(*r.ai.asked.borrow(), ["pause"]);
    assert_eq!(r.app().service.calls().last().unwrap(), "pause_ocr");

    show(Loading::Paused, cx);
    let paused = Jobs {
        paused: true,
        ..working()
    };
    send(r.app(), paused, cx);
    press_button(r.app(), "all-jobs", cx);
    assert_eq!(r.ai.asked.borrow()[1..], [format!("download {}", model.id)]);
    assert!(r.has("drop-download", cx));
}

/// Dòng ở thanh dưới pane mở đúng danh sách trang lỗi của file đang xem.
#[gpui::test]
fn the_pane_of_a_file_opens_its_failed_pages(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    r.app().service.recognize(BOOK, 1000, &[PageIx(3)]);
    r.app().settle(cx);
    assert!(r.says("1 trang chưa nhận dạng được", cx));
    press_button(r.app(), "ocr-status", cx);
    assert!(r.has(("failed-page", 3_usize), cx));
}
