use crate::harness::*;
use gpui::TestAppContext;
use zbook_ui::actions::*;
use zbook_ui::views::quick_open::QuickOpen as View;
use zbook_ui::views::shell::PopupKind;

fn titles(app: &Zbook, cx: &mut TestAppContext) -> Vec<String> {
    app.on(cx, |_, cx| {
        let view = app.shell.read(cx).popup_view::<View>().expect("Ctrl P mở");
        let titles = view.read(cx).titles();
        titles.into_iter().map(|t| t.to_string()).collect()
    })
}

fn popup(app: &Zbook, cx: &mut TestAppContext) -> Option<PopupKind> {
    app.on(cx, |_, cx| app.shell.read(cx).popup_kind())
}

#[gpui::test]
fn plain_letters_find_accented_names(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    for (query, title) in [
        ("ky vong", "Kỳ vọng có điều kiện"),
        ("de thi", "Đề thi các năm (scan)"),
        ("xac suat", "Giáo trình Xác suất"),
        ("ĐỀ THI", "Đề thi các năm (scan)"),
    ] {
        app.press("ctrl-p", cx);
        app.typed(query, cx);
        assert_eq!(titles(&app, cx)[0], title, "{query}");
        app.press("escape", cx);
    }
}

#[gpui::test]
fn ctrl_p_then_enter_jumps_back(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-p enter", cx);
    // File vừa rời đi được chọn sẵn, mở ở pane đang focus
    let first = app.panes(cx)[1].clone();
    assert!(!first.contains("*Kỳ vọng có điều kiện"), "{first}");
    app.press("ctrl-p enter", cx);
    assert!(app.panes(cx)[1].contains("*Kỳ vọng có điều kiện"));
}

#[gpui::test]
fn enter_opens_here_and_ctrl_enter_beside(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1 ctrl-p", cx);
    app.typed("probability", cx);
    app.press("ctrl-enter", cx);
    assert_eq!(popup(&app, cx), None);
    assert_eq!(app.focused(cx), 1);
    assert!(app.panes(cx)[1].contains("*Probability notes"));

    app.press("ctrl-1 ctrl-p", cx);
    app.typed("bai giang", cx);
    app.press("enter", cx);
    assert_eq!(app.focused(cx), 0);
    assert!(app.panes(cx)[0].contains("*Bài giảng tuần 5"));
}

#[gpui::test]
fn arrows_choose_and_escape_returns_the_focus(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let focus = |app: &Zbook, cx: &mut TestAppContext| app.on(cx, |window, cx| window.focused(cx));
    let before = focus(&app, cx);
    app.press("ctrl-p down down up", cx);
    let picked = app.on(cx, |_, cx| {
        let view = app.shell.read(cx).popup_view::<View>();
        view.map(|v| v.read(cx).selected)
    });
    assert_eq!(picked, Some(1));
    app.press("escape", cx);
    assert_eq!(popup(&app, cx), None);
    assert_eq!(focus(&app, cx), before);
}

#[gpui::test]
fn no_match_offers_a_new_note(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-p", cx);
    app.typed("xyzzy", cx);
    assert_eq!(
        titles(&app, cx),
        ["Tìm “xyzzy” trong nội dung", "Tạo ghi chú “xyzzy”"]
    );
    app.press("down enter", cx);
    assert!(app.panes(cx)[1].contains("*xyzzy"));
}

#[gpui::test]
fn a_greater_than_sign_runs_commands(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-p", cx);
    app.typed(">tong quan", cx);
    assert_eq!(titles(&app, cx)[0], "Về trang tổng quan của project");
    app.press("enter", cx);
    assert!(app.shows_home(cx));
    app.act(CommandPalette, cx);
    assert!(titles(&app, cx).len() > 5);
}

#[gpui::test]
fn clicking_the_title_bar_leaves_the_keyboard_where_it_was(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    let app = Zbook::home(cx);
    for button in ["project", "omni"] {
        app.on(cx, |window, cx| window.click(button, cx));
        app.settle(cx);
        assert!(popup(&app, cx).is_some(), "{button}");
        app.press("escape", cx);
        assert_eq!(popup(&app, cx), None);
    }
    // Đọc tiếp vẫn giữ focus
    app.press("enter", cx);
    assert!(!app.shows_home(cx));
}
