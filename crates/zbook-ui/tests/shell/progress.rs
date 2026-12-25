use crate::harness::*;
use gpui::TestAppContext;
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use std::time::Duration;
use zbook_core::{DocId, PageIx};
use zbook_ui::actions::*;
use zbook_ui::fake::MemoryLibrary;

#[gpui::test]
fn a_stuck_passage_opens_beside_and_can_be_cleared(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    app.act(OpenProgress, cx);
    app.on(cx, |window, cx| window.click(("passage", 1usize), cx));
    app.settle(cx);
    let panes = app.panes(cx);
    assert!(panes.iter().any(|p| p.contains("*Tiến độ")), "{panes:?}");
    assert!(
        panes.iter().any(|p| p.contains("*Giáo trình Xác suất")),
        "{panes:?}"
    );
    app.on(cx, |window, cx| window.click(("clear", 1usize), cx));
    app.settle(cx);
    assert!(app.service.calls().contains(&"set_stuck".to_owned()));
    // Mở danh sách chương không làm hỏng bố cục
    app.on(cx, |window, cx| window.click(("chapters", 1usize), cx));
    app.settle(cx);
}

#[gpui::test]
fn a_fully_read_file_can_be_marked_done(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    app.act(OpenProgress, cx);
    app.on(cx, |window, cx| window.click(("mark-done", 2usize), cx));
    app.settle(cx);
    assert!(app.service.calls().contains(&"mark_finished".to_owned()));
}

fn totals(app: &Zbook, cx: &mut TestAppContext) -> (u32, u32) {
    app.on(cx, |_, cx| {
        app.shell.read(cx).models.library.read(cx).totals()
    })
}

/// Bấm một mục trong menu đang mở theo tên.
fn choose(app: &Zbook, label: &str, cx: &mut TestAppContext) {
    let at = app.on(cx, |window, _| {
        window.find_by_label(label).bounds().center()
    });
    app.click(at, Default::default(), cx);
}

#[gpui::test]
fn skipping_a_chapter_leaves_both_sides_and_can_be_undone(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    app.act(OpenProgress, cx);
    assert_eq!(totals(&app, cx), (276, 1454));
    // Bằng bàn phím: mở giáo trình, xuống Phụ lục (chương thứ 10), mở menu
    app.press("down right", cx);
    for _ in 0..10 {
        app.press("down", cx);
    }
    app.press("menu", cx);
    choose(&app, "Bỏ qua khỏi tiến độ", cx);
    assert_eq!(totals(&app, cx), (276, 1432));
    let (said, action) = app.toast(cx).expect("có thông báo");
    assert_eq!(said, "Đã bỏ qua 22 trang của Phụ lục");
    assert_eq!(action.as_deref(), Some("Hoàn tác"));
    app.on(cx, |window, cx| window.click("toast-action", cx));
    app.settle(cx);
    assert_eq!(totals(&app, cx), (276, 1454));
    assert_eq!(app.toast(cx), None);
}

#[gpui::test]
fn marking_a_whole_file_can_be_undone(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    app.act(MarkRead(DocId(1)), cx);
    assert_eq!(totals(&app, cx), (276 - 168 + 420, 1454));
    app.on(cx, |window, cx| window.click("toast-action", cx));
    app.settle(cx);
    assert_eq!(totals(&app, cx), (276, 1454));
}

#[gpui::test]
fn a_page_range_is_checked_before_marking(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    app.act(MarkRange(DocId(5)), cx);
    app.typed("341", cx);
    app.press("enter", cx);
    assert_eq!(totals(&app, cx), (276, 1454));
    app.press("ctrl-a", cx);
    app.typed("317", cx);
    app.press("enter", cx);
    assert_eq!(totals(&app, cx), (300, 1454));
}

#[gpui::test]
fn chapters_read_before_are_picked_at_once(cx: &mut TestAppContext) {
    let app = Zbook::with(MemoryLibrary::unread(), (1440.0, 900.0), cx);
    app.act(OpenProgress, cx);
    app.on(cx, |window, cx| window.click("pick-read", cx));
    app.settle(cx);
    app.press("down down enter down enter down enter", cx);
    app.on(cx, |window, cx| window.click("pick-done", cx));
    app.settle(cx);
    assert_eq!(totals(&app, cx), (120, 1454));
}

#[gpui::test]
fn clearing_a_stuck_passage_can_be_undone(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    app.act(OpenProgress, cx);
    app.on(cx, |window, cx| window.click(("clear", 1usize), cx));
    app.settle(cx);
    app.on(cx, |window, _| {
        assert!(window.try_find_by_label("Còn vướng 2").is_some())
    });
    app.on(cx, |window, cx| window.click("toast-action", cx));
    app.settle(cx);
    app.on(cx, |window, _| {
        assert!(window.try_find_by_label("Còn vướng 3").is_some())
    });
}

#[gpui::test]
fn staying_on_a_page_marks_it_read(cx: &mut TestAppContext) {
    let app = Zbook::with(MemoryLibrary::unread(), (1440.0, 900.0), cx);
    app.act(FocusLeftPane, cx);
    app.act(
        OpenPage {
            item: TEXTBOOK,
            page: Some(PageIx(4)),
            place: Place::Focused,
        },
        cx,
    );
    app.on(cx, |window, _| window.activate_window());
    app.settle(cx);
    // Lướt qua thì không tính
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(totals(&app, cx), (0, 1454));
    for _ in 0..35 {
        app.on(cx, |window, cx| window.press("shift", cx));
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
    assert_eq!(totals(&app, cx), (1, 1454));
}

/// Ngồi yên ở trang đang mở, thỉnh thoảng chạm phím.
fn stay(app: &Zbook, seconds: u32, cx: &mut TestAppContext) {
    for _ in 0..seconds {
        app.on(cx, |window, cx| window.press("shift", cx));
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
}

fn reading_page(n: u32, cx: &mut TestAppContext) -> Zbook {
    let app = Zbook::with(MemoryLibrary::unread(), (1440.0, 900.0), cx);
    app.act(FocusLeftPane, cx);
    app.act(
        OpenPage {
            item: TEXTBOOK,
            page: Some(PageIx(n)),
            place: Place::Focused,
        },
        cx,
    );
    app.on(cx, |window, _| window.activate_window());
    app.settle(cx);
    app
}

#[gpui::test]
fn a_missing_file_is_never_read(cx: &mut TestAppContext) {
    let app = reading_page(4, cx);
    app.on(cx, |_, cx| {
        let library = app.shell.read(cx).models.library.clone();
        library.update(cx, |library, cx| {
            let mut pdf = library.pdf(DocId(1)).expect("có giáo trình").clone();
            pdf.status = zbook_ui::service::DocStatus::Missing;
            library.replace_pdf(pdf);
            cx.notify();
        });
    });
    stay(&app, 60, cx);
    assert_eq!(totals(&app, cx).0, 0);
}

#[gpui::test]
fn reading_time_survives_a_failed_write(cx: &mut TestAppContext) {
    let app = reading_page(4, cx);
    stay(&app, 20, cx);
    app.service.fail_next("ổ đầy");
    stay(&app, 40, cx);
    assert_eq!(totals(&app, cx).0, 1);
}

#[gpui::test]
fn undoing_a_skip_keeps_the_time_already_spent(cx: &mut TestAppContext) {
    let app = reading_page(4, cx);
    stay(&app, 20, cx);
    let marks = vec![zbook_ui::service::Mark {
        doc: DocId(1),
        pages: 0..10,
        mark: zbook_ui::service::PageMark::Skip,
    }];
    app.act(
        MarkPages {
            marks,
            said: "Đã bỏ qua".into(),
        },
        cx,
    );
    app.on(cx, |window, cx| window.click("toast-action", cx));
    app.settle(cx);
    stay(&app, 40, cx);
    assert_eq!(totals(&app, cx).0, 1);
}

#[gpui::test]
fn enter_on_a_button_is_not_enter_on_the_row(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    app.act(OpenProgress, cx);
    // Con trỏ ở "Bài giảng tuần 5", rồi Tab sang nút "Đọc tiếp"
    app.press("down down tab enter", cx);
    let panes = app.panes(cx);
    assert!(!panes.iter().any(|p| p.contains("Bài giảng")), "{panes:?}");
    assert!(!panes.iter().any(|p| p.contains("*Tiến độ")), "{panes:?}");
}

#[gpui::test]
fn chapters_load_when_a_new_file_has_been_read(cx: &mut TestAppContext) {
    use zbook_core::ProjectId;
    use zbook_ui::service::{AppEvent, DocStatus};
    let app = Zbook::home(cx);
    app.act(OpenProgress, cx);
    let loads = || {
        app.service
            .calls()
            .iter()
            .filter(|c| *c == "progress")
            .count()
    };
    let before = loads();
    let project = ProjectId(1);
    let mut item = app.service.project(project).unwrap().pdfs[0].clone();
    for (status, more) in [
        (DocStatus::Checking, 1),
        (DocStatus::Ready, 2),
        (DocStatus::Ready, 2),
    ] {
        item.rev += 1;
        item.status = status;
        let item = item.clone();
        app.service.send(AppEvent::Pdf { project, item });
        app.settle(cx);
        assert_eq!(loads(), before + more);
    }
}

#[gpui::test]
fn reading_time_is_recorded_before_going_home(cx: &mut TestAppContext) {
    let app = reading_page(4, cx);
    stay(&app, 1, cx);
    app.service.forget_calls();
    stay(&app, 3, cx);
    let recorded = || (app.service.calls()).contains(&"record_reading".to_owned());
    assert!(!recorded(), "chưa tới nhịp ghi");
    app.press("alt-home", cx);
    assert!(recorded());
}
