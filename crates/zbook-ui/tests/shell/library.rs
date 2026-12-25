//! Trang chủ: kệ project, cài đặt lần đầu, đường về và menu chuyển nhanh.

use crate::harness::*;
use gpui::{TestAppContext, point, px};
use gpui_kit::test::{ClickOptions, TestWindowExt};
use zbook_core::ProjectId;
use zbook_ui::actions::*;
use zbook_ui::fake::{MemoryLibrary, ocr_setup};
use zbook_ui::service::OcrState;
use zbook_ui::views::shell::PopupKind;
use zbook_ui::views::start::Opened;

fn current(app: &Zbook, cx: &mut TestAppContext) -> Option<ProjectId> {
    app.on(cx, |_, cx| {
        app.shell.read(cx).models.library.read(cx).project_id()
    })
}

fn shown(app: &Zbook, cx: &mut TestAppContext) -> Vec<String> {
    app.on(cx, |_, cx| {
        let start = app.shell.read(cx).start.read(cx);
        start.shown(cx).iter().map(|p| p.name.to_string()).collect()
    })
}

fn has(app: &Zbook, id: &'static str, cx: &mut TestAppContext) -> bool {
    app.on(cx, |window, _| window.try_find(id).is_some())
}

fn click(app: &Zbook, id: impl Into<gpui::ElementId>, cx: &mut TestAppContext) {
    let at = app.on(cx, |window, _| window.find(id.into()).bounds().center());
    app.click(at, ClickOptions::default(), cx);
}

#[gpui::test]
fn the_app_starts_on_the_home_page_with_no_project_open(cx: &mut TestAppContext) {
    let app = Zbook::start(MemoryLibrary::sample(), cx);
    assert_eq!(current(&app, cx), None);
    assert!(!app.service.calls().contains(&"open_project".to_owned()));
    let side = app.on(cx, |_, cx| {
        app.shell.read(cx).models.geometry.borrow().sidebar
    });
    assert!(side.is_none());
    // Mở gần nhất đứng trước, chưa mở lần nào đứng cuối
    assert_eq!(
        shown(&app, cx),
        ["Xác suất", "Giải tích 1", "Học máy", "Tiếng Anh học thuật"]
    );
    // Enter là học tiếp project gần nhất, đúng bố cục đã để lại
    app.press("enter", cx);
    assert_eq!(current(&app, cx), Some(ProjectId(1)));
    assert!(!app.shows_home(cx));
}

#[gpui::test]
fn the_home_button_leaves_the_project_and_keeps_its_layout(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.act(ToggleSplit, cx);
    let panes = app.panes(cx);
    click(&app, "library", cx);
    assert_eq!(current(&app, cx), None);
    let side = app.on(cx, |_, cx| {
        app.shell.read(cx).models.geometry.borrow().sidebar
    });
    assert!(side.is_none());
    click(&app, ("project-card", 1usize), cx);
    assert_eq!(current(&app, cx), Some(ProjectId(1)));
    assert_eq!(app.panes(cx), panes);
    app.press("alt-home", cx);
    assert_eq!(current(&app, cx), None);
}

#[gpui::test]
fn going_home_wins_over_a_project_still_opening(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let go = app.service.slow_open();
    app.act(OpenProject(ProjectId(2)), cx);
    app.act(OpenLibrary, cx);
    go.send(()).unwrap();
    app.settle(cx);
    assert_eq!(current(&app, cx), None);
}

#[gpui::test]
fn projects_filter_by_time_and_name(cx: &mut TestAppContext) {
    let app = Zbook::start(MemoryLibrary::sample(), cx);
    click(&app, ("opened", 1usize), cx);
    assert_eq!(shown(&app, cx), ["Xác suất", "Giải tích 1"]);
    click(&app, ("opened", 2usize), cx);
    assert_eq!(shown(&app, cx), ["Xác suất", "Giải tích 1", "Học máy"]);
    click(&app, ("opened", 3usize), cx);
    assert_eq!(shown(&app, cx), ["Tiếng Anh học thuật"]);
    let opened = app.on(cx, |_, cx| app.shell.read(cx).start.read(cx).opened);
    assert_eq!(opened, Opened::Older);
    click(&app, ("opened", 0usize), cx);

    // Gõ không dấu vẫn ra
    app.press("tab", cx);
    let field = app.on(cx, |window, _| {
        window.find(("opened", 0usize)).bounds().left()
    });
    let title = app.on(cx, |window, _| {
        window.find(("opened", 0usize)).bounds().center().y
    });
    app.click(point(field - px(100.0), title), ClickOptions::default(), cx);
    app.typed("hoc may", cx);
    assert_eq!(shown(&app, cx), ["Học máy"]);
    app.typed("xyzt", cx);
    assert!(shown(&app, cx).is_empty());
    click(&app, "show-all-projects", cx);
    assert_eq!(shown(&app, cx).len(), 4);
}

#[gpui::test]
fn the_switch_menu_lists_three_recent_projects(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    app.act(OpenProject(ProjectId(3)), cx);
    let recent = app.on(cx, |_, cx| {
        let library = app.shell.read(cx).models.library.read(cx);
        let names = library.recent().into_iter().map(|p| p.name.to_string());
        names.collect::<Vec<_>>()
    });
    assert_eq!(recent[..3], ["Học máy", "Xác suất", "Giải tích 1"]);
    // Hàng thứ tư là về trang chủ, không phải project thứ tư
    app.act(SwitchProject, cx);
    app.press("down down down enter", cx);
    assert_eq!(current(&app, cx), None);
}

#[gpui::test]
fn removing_from_the_home_page_stays_there(cx: &mut TestAppContext) {
    let app = Zbook::start(MemoryLibrary::sample(), cx);
    click(&app, ("card-more", 2usize), cx);
    let kind = app.on(cx, |_, cx| app.shell.read(cx).popup_kind());
    assert_eq!(kind, Some(PopupKind::Menu));
    app.press("escape", cx);
    app.act(RemoveProject(ProjectId(2)), cx);
    app.press("tab enter", cx);
    assert_eq!(current(&app, cx), None);
    assert_eq!(
        shown(&app, cx),
        ["Xác suất", "Học máy", "Tiếng Anh học thuật"]
    );
}

#[gpui::test]
fn the_first_run_offers_a_project_and_a_command_to_copy(cx: &mut TestAppContext) {
    let app = Zbook::start(MemoryLibrary::empty(), cx);
    // Chưa có gì để chuyển hay quay về
    assert!(!has(&app, "project", cx) && !has(&app, "library", cx));
    assert!(has(&app, "create-project", cx) && has(&app, "setup-look", cx));
    click(&app, "copy-install", cx);
    let copied = cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(
        copied.as_deref(),
        Some("sudo dnf install tesseract tesseract-langpack-vie")
    );
    // Cài xong rồi quay lại: tự nhận ra, và việc đang chờ chạy tiếp mà không phải mở lại app
    *app.service.ocr.borrow_mut() = ocr_setup(OcrState::Ready);
    app.on(cx, |window, _| window.activate_window());
    app.settle(cx);
    assert!(!has(&app, "copy-install", cx));
    assert!(app.service.calls().contains(&"retry_jobs".to_owned()));
}

#[gpui::test]
fn installing_can_be_checked_by_hand(cx: &mut TestAppContext) {
    let app = Zbook::start(MemoryLibrary::empty(), cx);
    click(&app, "check-ocr", cx);
    assert!(has(&app, "copy-install", cx));
    *app.service.ocr.borrow_mut() = ocr_setup(OcrState::Ready);
    click(&app, "check-ocr", cx);
    assert!(!has(&app, "copy-install", cx));
}

#[gpui::test]
fn unfinished_setup_can_be_hidden_for_good(cx: &mut TestAppContext) {
    let library = MemoryLibrary::sample();
    *library.ocr.borrow_mut() = ocr_setup(OcrState::NoLanguage(vec!["tiếng Việt".into()]));
    let app = Zbook::start(library, cx);
    assert!(has(&app, "setup-ocr", cx));
    click(&app, "hide-setup", cx);
    assert!(!has(&app, "setup-ocr", cx));
    let hidden = app.on(cx, |_, cx| {
        let prefs = app.shell.read(cx).models.prefs.read(cx);
        prefs.settings.setup_hidden
    });
    assert!(hidden);
}

#[gpui::test]
fn a_ready_machine_is_not_asked_to_install_anything(cx: &mut TestAppContext) {
    let app = Zbook::start(MemoryLibrary::sample(), cx);
    assert!(!has(&app, "setup-ocr", cx) && !has(&app, "hide-setup", cx));
}
