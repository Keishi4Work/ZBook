use crate::harness::*;
use gpui::TestAppContext;
use gpui_kit::test::TestWindowExt;
use zbook_core::workspace::TabKind;
use zbook_core::{DocId, PageIx, ProjectId};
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
        let spot = models.reading.read(cx).chip(pane, tab.id, cx)?;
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

/// Gõ hoặc bấm phím mà không chờ kết quả về.
fn at_once(app: &Zbook, keys: &str, cx: &mut TestAppContext) {
    for key in keys.split(' ') {
        app.on(cx, |window, cx| window.press(key, cx));
    }
}

fn next_page(app: &Zbook, cx: &mut TestAppContext) {
    app.on(cx, |window, cx| window.click("next", cx));
    app.settle(cx);
}

fn mine(app: &Zbook, cx: &mut TestAppContext) -> zbook_ui::model::Models {
    app.on(cx, |_, cx| app.shell.read(cx).models.clone())
}

#[gpui::test]
fn enter_before_the_results_waits_for_the_new_words(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1", cx);
    search(&app, "do lech chuan", cx);
    app.service.slow_search(100);
    at_once(&app, "ctrl-a", cx);
    app.on(cx, |window, cx| window.input("tuyet doi dieu kien", cx));
    at_once(&app, "enter", cx);
    for _ in 0..2 {
        app.settle(cx);
    }
    let panes = app.panes(cx);
    assert!(panes[0].contains("*Bài tập có lời giải"), "{panes:?}");
    assert!(!panes[0].contains("Thống kê nhập môn"), "{panes:?}");
    // Kết quả của câu cũ không lẫn vào câu mới
    assert_eq!(outline(&app, cx), ["Bài tập có lời giải 1", "> 40"]);
}

#[gpui::test]
fn new_pages_arrive_from_a_slow_service_too(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.service.slow_search(20);
    search(&app, "ky vong co dieu kien", cx);
    app.press("down", cx);
    app.service.recognize(DocId(5), 200, &[]);
    for _ in 0..3 {
        app.settle(cx);
    }
    let rows = outline(&app, cx);
    assert!(
        rows.contains(&"Đề thi các năm (scan) 4".to_owned()),
        "{rows:?}"
    );
}

#[gpui::test]
fn a_switched_project_starts_clean(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1 ctrl-f", cx);
    app.typed("ky vong co dieu kien", cx);
    assert!(find(&app, cx).is_some());
    let before = app.panes(cx);
    app.act(
        SetSearchScope(zbook_ui::model::search::SearchScope::All),
        cx,
    );
    // Đang xem trước mà đổi project: bố cục cũ được trả lại, Esc ở project mới không mở lại nó
    search(&app, "do lech chuan", cx);
    app.act(
        SetSearchScope(zbook_ui::model::search::SearchScope::All),
        cx,
    );
    app.press("down", cx);
    app.act(OpenProject(ProjectId(2)), cx);
    let there = app.panes(cx);
    app.press("ctrl-shift-f escape", cx);
    assert_eq!(app.panes(cx), there);
    app.act(
        OpenPage {
            item: zbook_ui::service::ItemId::Pdf(DocId(20)),
            page: None,
            place: Place::Focused,
        },
        cx,
    );
    assert_eq!(find(&app, cx), None);
    app.act(OpenProject(ProjectId(1)), cx);
    assert_eq!(app.panes(cx), before);
    assert_eq!(find(&app, cx), None);
    // Nội dung dựng lại nên vẫn biết đang ở trang nào
    app.press("ctrl-1", cx);
    assert!(page(&app, 0, cx).is_some());
}

#[gpui::test]
fn escape_returns_to_the_page_reached_after_enter(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1", cx);
    search(&app, "do lech chuan", cx);
    app.press("enter", cx);
    assert_eq!(page(&app, 0, cx), Some(12));
    for _ in 0..3 {
        next_page(&app, cx);
    }
    assert_eq!(page(&app, 0, cx), Some(15));
    app.press("ctrl-shift-f down", cx);
    assert_eq!(page(&app, 0, cx), Some(12));
    app.press("escape", cx);
    assert_eq!(page(&app, 0, cx), Some(15));
}

#[gpui::test]
fn escape_restores_the_preview_tab_that_was_replaced(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    // Tab xem trước "Bài tập có lời giải" đang mở, đã lật thêm hai trang
    let tab = app.tab(EXERCISES, cx);
    app.click(tab, Default::default(), cx);
    next_page(&app, cx);
    next_page(&app, cx);
    let (panes, at) = (app.panes(cx), page(&app, 0, cx));
    search(&app, "do lech chuan", cx);
    app.press("down", cx);
    assert_ne!(app.panes(cx), panes);
    app.press("escape", cx);
    assert_eq!((app.panes(cx), page(&app, 0, cx)), (panes, at));
}

#[gpui::test]
fn escape_restores_the_other_pane(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.act(
        OpenPage {
            item: SLIDES,
            page: None,
            place: Place::Right,
        },
        cx,
    );
    app.press("ctrl-1", cx);
    let panes = app.panes(cx);
    // Ghi chú có kết quả đang nằm khuất ở pane phải
    search(&app, "bien ngau nhien khong phai mot so", cx);
    app.press("down", cx);
    assert_ne!(app.panes(cx), panes);
    app.press("escape", cx);
    assert_eq!(app.panes(cx), panes);
    assert_eq!(app.focused(cx), 0);
}

#[gpui::test]
fn turning_a_page_keeps_the_previewed_place(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1", cx);
    search(&app, "do lech chuan", cx);
    app.press("down", cx);
    next_page(&app, cx);
    let panes = app.panes(cx);
    assert!(panes[0].contains("*Thống kê nhập môn"), "{panes:?}");
    let models = mine(&app, cx);
    app.on(cx, |_, cx| {
        let tab = models.layout.read(cx).active_in(0).expect("có tab");
        assert!(!models.search.read(cx).previewing(tab.id));
    });
    // Gõ câu khác không kéo người dùng khỏi trang đang đọc
    app.press("ctrl-shift-f", cx);
    app.typed("poisson", cx);
    assert_eq!(app.panes(cx), panes);
    assert_eq!(page(&app, 0, cx), Some(13));
}

#[gpui::test]
fn enter_on_a_button_presses_that_button(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1", cx);
    let panes = app.panes(cx);
    search(&app, "do lech chuan", cx);
    app.press("tab enter", cx);
    assert_eq!(app.panes(cx), panes);
    assert!(!is_open(&app, cx));
}

#[gpui::test]
fn a_removed_file_leaves_the_results(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1", cx);
    search(&app, "do lech chuan", cx);
    app.press("escape", cx);
    app.act(RemoveItem(zbook_ui::service::ItemId::Pdf(DocId(6))), cx);
    let panes = app.panes(cx);
    app.press("ctrl-shift-f enter", cx);
    assert_eq!(app.panes(cx), panes);
    assert!(outline(&app, cx).is_empty());
}

#[gpui::test]
fn going_back_follows_the_pane_after_a_merge(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let open = |item, page, place| OpenPage {
        item,
        page: Some(PageIx(page)),
        place,
    };
    app.press("ctrl-1", cx);
    app.act(open(TEXTBOOK, 9, Place::Focused), cx);
    app.press("ctrl-2", cx);
    app.act(open(SLIDES, 3, Place::Focused), cx);
    app.act(open(ENGLISH, 5, Place::Focused), cx);
    app.press("ctrl-\\", cx);
    app.press("alt-left", cx);
    let panes = app.panes(cx);
    assert!(panes[0].contains("*Bài giảng tuần 5"), "{panes:?}");
    assert_eq!(page(&app, 0, cx), Some(4));
}
