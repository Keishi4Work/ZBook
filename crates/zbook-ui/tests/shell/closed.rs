//! File chưa mở được: nhập mật khẩu ngay trong pane, và file hỏng.

use crate::harness::{TEXTBOOK, Zbook};
use crate::pdf::{Pages, open_with, press_button};
use gpui::TestAppContext;
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use std::rc::Rc;
use std::time::Duration;
use zbook_core::{PageIx, ProjectId};
use zbook_ui::actions::{FocusLeftPane, FocusSidebar, OpenItem, Place, ToggleOutline};
use zbook_ui::service::{AppEvent, DocStatus, ItemId};
use zbook_ui::views::pdf::Heading;

fn locked(cx: &mut TestAppContext) -> (Zbook, Rc<Pages>) {
    let (app, source) = open_with(|s| s.password.set(Some("mở ra")), cx);
    app.on(cx, |window, _| window.activate_window());
    app.act(FocusSidebar, cx);
    app.act(FocusLeftPane, cx);
    (app, source)
}

fn has(app: &Zbook, id: &'static str, cx: &mut TestAppContext) -> bool {
    app.on(cx, |window, _| window.try_find(id).is_some())
}

fn status(app: &Zbook, status: DocStatus, cx: &mut TestAppContext) {
    let ItemId::Pdf(id) = TEXTBOOK else {
        unreachable!()
    };
    let project = ProjectId(1);
    let pdfs = app.service.project(project).expect("có").pdfs;
    let mut item = pdfs.iter().find(|p| p.id == id).expect("có").clone();
    item.status = status;
    app.service.send(AppEvent::Pdf { project, item });
    app.settle(cx);
}

#[gpui::test]
fn a_locked_file_is_opened_right_in_its_pane(cx: &mut TestAppContext) {
    let (app, _) = locked(cx);
    // Vào pane là gõ được ngay. Dấu cách là chữ, không phải phím cuộn trang
    app.typed("sai", cx);
    app.press("enter", cx);
    assert!(has(&app, "wrong-password", cx));
    // Trạng thái file đổi giữa chừng không làm mất chữ đang gõ
    app.typed("mở", cx);
    assert!(!has(&app, "wrong-password", cx), "gõ lại thì hết báo sai");
    status(&app, DocStatus::Locked, cx);
    app.typed(" ra", cx);
    press_button(&app, "unlock", cx);
    assert!(!has(&app, "unlock", cx) && has(&app, "page-number", cx));
    // Bàn phím về trang sách
    app.press("ctrl-g", cx);
    assert!(has(&app, "page-hint", cx));
}

#[gpui::test]
fn an_empty_password_is_not_tried(cx: &mut TestAppContext) {
    let (app, _) = locked(cx);
    app.press("enter", cx);
    press_button(&app, "unlock", cx);
    assert!(!has(&app, "wrong-password", cx));
    app.typed("mở ra", cx);
    app.press("enter", cx);
    assert!(has(&app, "page-number", cx));
}

/// Cùng một file ở hai pane: gõ mật khẩu một lần là cả hai cùng mở, bàn phím ở lại pane vừa gõ.
#[gpui::test]
fn one_password_opens_both_panes(cx: &mut TestAppContext) {
    let (app, _) = locked(cx);
    app.act(
        OpenItem {
            item: TEXTBOOK,
            place: Place::Beside,
            keep: true,
        },
        cx,
    );
    let count = |id: &'static str, cx: &mut TestAppContext| {
        app.on(cx, |window, _| window.find_all(id).len())
    };
    assert_eq!(count("unlock", cx), 2);
    app.typed("mở ra", cx);
    app.press("enter", cx);
    assert_eq!((count("unlock", cx), count("page-number", cx)), (0, 2));
    app.press("ctrl-g", cx);
    assert_eq!(count("page-hint", cx), 1);
}

/// Mục lục chưa đọc được vì file khóa thì không được coi là "không có mục lục".
#[gpui::test]
fn the_outline_waits_for_the_password(cx: &mut TestAppContext) {
    let (app, source) = locked(cx);
    let title = "1. Mở đầu";
    status(&app, DocStatus::Locked, cx);
    app.act(ToggleOutline, cx);
    assert!(!has(&app, "outline-panel", cx) && has(&app, "unlock", cx));
    app.typed("mở ra", cx);
    app.press("enter", cx);
    app.act(ToggleOutline, cx);
    assert!(has(&app, "outline-panel", cx));
    source.outline.replace(Some(vec![Heading {
        title: title.into(),
        level: 0,
        page: Some(PageIx(3)),
        y: 0.0,
    }]));
    status(&app, DocStatus::Ready, cx);
    assert!(app.on(cx, |window, _| window.try_find_by_label(title).is_some()));
}

#[gpui::test]
fn a_damaged_file_can_be_tried_again(cx: &mut TestAppContext) {
    let (app, source) = open_with(|s| s.password.set(Some("x")), cx);
    status(&app, DocStatus::Broken("File bị cắt cụt.".into()), cx);
    assert!(has(&app, "remove", cx) && !has(&app, "unlock", cx));
    source.password.take();
    press_button(&app, "reopen", cx);
    // Bấm dồn không xin thêm lượt nào
    press_button(&app, "reopen", cx);
    assert_eq!(source.reopened.get(), 1);
    // File từng làm sập việc nền: trang chưa được mở tới khi việc nền nói là mở được
    assert!(!has(&app, "page-number", cx));
    cx.executor().advance_clock(Duration::from_secs(3));
    app.settle(cx);
    press_button(&app, "reopen", cx);
    assert_eq!(source.reopened.get(), 2);
    status(&app, DocStatus::Ready, cx);
    assert!(!has(&app, "reopen", cx) && has(&app, "page-number", cx));
}
