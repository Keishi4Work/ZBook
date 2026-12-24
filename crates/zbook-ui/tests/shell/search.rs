use crate::harness::*;
use gpui::TestAppContext;
use zbook_ui::actions::*;

fn outline(app: &Zbook, cx: &mut TestAppContext) -> Vec<String> {
    app.on(cx, |_, cx| {
        let side = app.shell.read(cx).sidebar.read(cx);
        side.search_panel()
            .map(|p| p.read(cx).outline())
            .unwrap_or_default()
    })
}

fn is_open(app: &Zbook, cx: &mut TestAppContext) -> bool {
    app.on(cx, |_, cx| {
        let side = app.shell.read(cx).sidebar.read(cx);
        side.search_panel().is_some()
    })
}

fn notice(app: &Zbook, cx: &mut TestAppContext) -> Option<String> {
    app.on(cx, |_, cx| {
        let side = app.shell.read(cx).sidebar.read(cx);
        side.search_panel()?.read(cx).notice_text()
    })
}

fn search(app: &Zbook, query: &str, cx: &mut TestAppContext) {
    app.press("ctrl-shift-f", cx);
    app.typed(query, cx);
}

#[gpui::test]
fn typing_without_accents_finds_every_file(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    search(&app, "ky vong co dieu kien", cx);
    let rows = outline(&app, cx);
    assert_eq!(
        rows[..5],
        ["Giáo trình Xác suất 5", "  142", "  142", "  145", "+"]
    );
    assert!(
        rows.contains(&"Kỳ vọng có điều kiện 2".to_owned()),
        "{rows:?}"
    );
    assert!(rows.contains(&"-- Có đủ các từ".to_owned()), "{rows:?}");
}

#[gpui::test]
fn arrows_preview_and_escape_goes_back_then_closes(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1", cx);
    let before = app.panes(cx);
    search(&app, "do lech chuan", cx);
    app.press("down", cx);
    assert!(
        app.panes(cx)[0].contains("*~Thống kê nhập môn"),
        "{:?}",
        app.panes(cx)
    );
    app.press("escape", cx);
    assert!(app.panes(cx)[0].contains("*Giáo trình Xác suất"));
    assert!(!app.panes(cx)[0].contains("Thống kê"), "{before:?}");
    assert!(is_open(&app, cx));
    assert!(!outline(&app, cx).is_empty());
    app.press("escape", cx);
    assert!(!is_open(&app, cx));
}

#[gpui::test]
fn enter_keeps_the_tab_and_remembers_the_search(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1", cx);
    search(&app, "do lech chuan", cx);
    app.press("enter", cx);
    assert!(app.panes(cx)[0].contains("*Thống kê nhập môn"));
    assert!(is_open(&app, cx));
    assert!(app.service.calls().contains(&"remember_search".to_owned()));
}

#[gpui::test]
fn ctrl_enter_opens_beside_and_leaves_the_first_pane(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1", cx);
    search(&app, "do lech chuan", cx);
    app.press("down ctrl-enter", cx);
    let panes = app.panes(cx);
    assert!(panes[0].contains("*Giáo trình Xác suất"), "{panes:?}");
    assert!(panes[1].contains("*Thống kê nhập môn"), "{panes:?}");
}

#[gpui::test]
fn without_the_phrase_pages_with_all_words_are_offered(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    search(&app, "tuyet doi dieu kien", cx);
    assert_eq!(outline(&app, cx), ["Bài tập có lời giải 1", "  40"]);
    assert!(notice(&app, cx).is_some_and(|n| n.starts_with("Không có đúng cụm")));
}

#[gpui::test]
fn searching_from_the_overview_returns_there(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    search(&app, "poisson", cx);
    app.press("down", cx);
    assert!(!app.shows_home(cx));
    app.press("escape", cx);
    assert!(app.shows_home(cx));
}

#[gpui::test]
fn quick_open_hands_its_words_to_the_search(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.act(SearchContent("poisson".into()), cx);
    assert!(is_open(&app, cx));
    assert!(outline(&app, cx).iter().any(|r| r.ends_with("71")));
}
