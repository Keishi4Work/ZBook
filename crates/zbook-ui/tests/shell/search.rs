use crate::harness::*;
use gpui::TestAppContext;
use gpui_kit::test::TestWindowExt;
use zbook_core::workspace::TabKind;
use zbook_core::{DocId, PageIx};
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

fn chip(app: &Zbook, pane: usize, cx: &mut TestAppContext) -> Option<TabKind> {
    app.on(cx, |_, cx| {
        let models = &app.shell.read(cx).models;
        let tab = models.layout.read(cx).active_in(pane)?;
        let spot = models.reading.read(cx).chip(pane, tab.id)?;
        Some(spot.kind)
    })
}

/// Trang đang xem ở một pane, đếm từ 1.
fn page(app: &Zbook, pane: usize, cx: &mut TestAppContext) -> Option<u32> {
    app.on(cx, |_, cx| {
        let models = &app.shell.read(cx).models;
        let tab = models.layout.read(cx).active_in(pane)?;
        Some(models.reading.read(cx).page(tab.id)?.display())
    })
}

fn find(app: &Zbook, cx: &mut TestAppContext) -> Option<(String, bool)> {
    app.on(cx, |_, cx| {
        let shell = app.shell.read(cx);
        let tab = shell.models.layout.read(cx).workspace.active_tab()?;
        let bar = shell.panes.read(cx).find_bar(tab.id)?.read(cx);
        Some((bar.count().unwrap_or_default(), bar.missing()))
    })
}

#[gpui::test]
fn going_back_returns_to_the_page_before_the_search(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1", cx);
    let start = page(&app, 0, cx);
    search(&app, "do lech chuan", cx);
    app.press("down", cx);
    assert_eq!(chip(&app, 0, cx), Some(TabKind::Pdf(DocId(1))));
    // Đang xem trước: Alt+← là trả pane về chỗ cũ, bảng tìm vẫn mở
    app.press("alt-left", cx);
    assert!(app.panes(cx)[0].contains("*Giáo trình Xác suất"));
    assert!(is_open(&app, cx));
    assert_eq!(chip(&app, 0, cx), None);
    // Đã Enter: vẫn quay lại được, đúng một lần bấm dù đã xem trước nhiều chỗ
    search(&app, "ky vong co dieu kien", cx);
    app.press("down down down down enter", cx);
    assert_ne!(page(&app, 0, cx), start);
    app.press("alt-left", cx);
    assert!(app.panes(cx)[0].contains("*Giáo trình Xác suất"));
    assert_eq!(page(&app, 0, cx), start);
    assert_eq!(chip(&app, 0, cx), None);
}

#[gpui::test]
fn a_hit_in_another_project_opens_that_project(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    search(&app, "dao ham", cx);
    assert!(outline(&app, cx).is_empty());
    app.act(
        SetSearchScope(zbook_ui::model::search::SearchScope::All),
        cx,
    );
    let rows = outline(&app, cx);
    assert_eq!(rows, ["# Giải tích 1", "Giải tích 1 1", "  30"]);
    app.press("enter", cx);
    assert_eq!(app.panes(cx), ["*Giải tích 1"]);
    assert_eq!(page(&app, 0, cx), Some(30));
    // Bảng kết quả còn đó để xem tiếp chỗ khác
    assert!(is_open(&app, cx));
    assert!(!outline(&app, cx).is_empty());
}

#[gpui::test]
fn find_in_file_steps_through_hits_and_stays(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1 ctrl-f", cx);
    app.typed("ky vong co dieu kien", cx);
    // Giáo trình đang ở trang 142: bắt đầu từ chỗ khớp ngay đó
    assert_eq!(find(&app, cx), Some(("1 / 5".into(), false)));
    app.press("enter enter", cx);
    assert_eq!(find(&app, cx), Some(("3 / 5".into(), false)));
    assert_eq!(page(&app, 0, cx), Some(145));
    app.press("shift-enter shift-enter shift-enter", cx);
    assert_eq!(find(&app, cx), Some(("5 / 5".into(), false)));
    app.press("escape", cx);
    assert_eq!(find(&app, cx), None);
    assert_eq!(page(&app, 0, cx), Some(151));
}

#[gpui::test]
fn find_without_a_hit_hands_over_to_the_project(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1 ctrl-f", cx);
    app.typed("do lech chuan", cx);
    assert_eq!(find(&app, cx), Some(("0 / 0".into(), true)));
    app.on(cx, |window, cx| window.click("see-in-project", cx));
    app.settle(cx);
    assert_eq!(find(&app, cx), None);
    assert_eq!(outline(&app, cx), ["Thống kê nhập môn 1", "  12"]);
}

#[gpui::test]
fn find_works_in_notes(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-2 ctrl-f", cx);
    app.typed("ky vong", cx);
    assert_eq!(find(&app, cx), Some(("1 / 2".into(), false)));
}

#[gpui::test]
fn selected_text_fills_the_search(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1", cx);
    app.on(cx, |_, cx| {
        let models = app.shell.read(cx).models.clone();
        let tab = models.layout.read(cx).active_in(0).expect("có tab").id;
        (models.search).update(cx, |search, _| {
            search.select(tab, Some("độ lệch\nchuẩn".into()))
        });
    });
    app.press("ctrl-shift-f", cx);
    assert_eq!(outline(&app, cx), ["Thống kê nhập môn 1", "  12"]);
}

#[gpui::test]
fn recent_searches_open_from_the_keyboard(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1", cx);
    search(&app, "do lech chuan", cx);
    app.press("enter ctrl-shift-f", cx);
    app.press("backspace down enter", cx);
    assert_eq!(outline(&app, cx).len(), 2);
}

#[gpui::test]
fn newly_recognized_pages_join_the_results(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let scan = "Đề thi các năm (scan)";
    search(&app, "ky vong co dieu kien", cx);
    app.press("down", cx);
    assert!(outline(&app, cx).contains(&format!("{scan} 2")));
    app.service.recognize(DocId(5), 200, &[]);
    for _ in 0..2 {
        app.settle(cx);
    }
    let rows = outline(&app, cx);
    assert!(rows.contains(&format!("{scan} 4")), "{rows:?}");
    // Mục đang chọn không đổi
    assert_eq!(rows[1], "> 142");
    assert!(notice(&app, cx).is_some_and(|n| n.starts_with("Còn 140 trang")));
    app.service.recognize(DocId(5), 340, &[PageIx(56)]);
    for _ in 0..2 {
        app.settle(cx);
    }
    assert!(notice(&app, cx).is_some_and(|n| n.starts_with("1 trang chưa nhận dạng")));
}
