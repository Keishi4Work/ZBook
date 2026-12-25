//! File chưa mở được: nhập mật khẩu ngay trong pane, và file hỏng.

use crate::harness::{TEXTBOOK, Zbook};
use crate::pdf::{Pages, open_with, press_button};
use gpui::TestAppContext;
use gpui_kit::test::TestWindowExt;
use std::rc::Rc;
use zbook_core::ProjectId;
use zbook_ui::actions::{FocusLeftPane, FocusSidebar};
use zbook_ui::service::{AppEvent, DocStatus, ItemId};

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

#[gpui::test]
fn a_damaged_file_can_be_tried_again(cx: &mut TestAppContext) {
    let (app, source) = open_with(|s| s.password.set(Some("x")), cx);
    status(&app, DocStatus::Broken("File bị cắt cụt.".into()), cx);
    assert!(has(&app, "remove", cx) && !has(&app, "unlock", cx));
    source.password.take();
    press_button(&app, "reopen", cx);
    assert_eq!(source.reopened.get(), 1);
    status(&app, DocStatus::Checking, cx);
    assert!(!has(&app, "reopen", cx) && has(&app, "page-number", cx));
}
