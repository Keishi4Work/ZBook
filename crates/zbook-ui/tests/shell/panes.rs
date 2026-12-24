//! N8: mở, tách, đóng pane bằng bàn phím; không bao giờ có pane thứ ba.

use crate::harness::*;
use gpui::TestAppContext;
use zbook_ui::actions::*;
use zbook_ui::theme::tokens::size;

const LEFT: &str = "*Giáo trình Xác suất | ~Bài tập có lời giải";
const RIGHT: &str = "*Kỳ vọng có điều kiện";

fn beside(item: zbook_ui::service::ItemId) -> OpenItem {
    OpenItem {
        item,
        place: Place::Beside,
        keep: true,
    }
}

#[gpui::test]
fn enter_on_the_home_page_restores_the_last_layout(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    assert!(app.shows_home(cx));
    app.press("enter", cx);
    assert!(!app.shows_home(cx));
    assert_eq!(app.panes(cx), [LEFT, RIGHT]);
    assert_eq!(app.focused(cx), 1);
}

#[gpui::test]
fn never_more_than_two_panes(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    for item in [SLIDES, ENGLISH, DISTRIBUTIONS, TEXTBOOK, SLIDES] {
        app.act(beside(item), cx);
        assert_eq!(app.panes(cx).len(), 2);
        app.act(OpenTabRight, cx);
        assert!(app.panes(cx).len() <= 2);
        app.act(OpenTabLeft, cx);
        assert!(app.panes(cx).len() <= 2);
    }
}

#[gpui::test]
fn ctrl_backslash_merges_then_splits(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-\\", cx);
    let merged = app.panes(cx);
    assert_eq!(merged.len(), 1);
    // Gộp không làm mất tab nào
    assert_eq!(merged[0].matches('|').count(), 2);

    app.act(
        OpenItem {
            item: TEXTBOOK,
            place: Place::Focused,
            keep: true,
        },
        cx,
    );
    app.press("ctrl-\\", cx);
    assert_eq!(app.panes(cx).len(), 2);
}

#[gpui::test]
fn closing_every_tab_leads_home(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-w", cx);
    assert_eq!(app.panes(cx), [LEFT]);
    app.press("ctrl-w ctrl-w", cx);
    assert!(app.panes(cx).is_empty());
    assert!(app.shows_home(cx));
    // Không còn gì để dựng lại: Đọc tiếp mở PDF đầu tiên
    app.act(ContinueReading, cx);
    assert_eq!(app.panes(cx), ["*Giáo trình Xác suất"]);
}

#[gpui::test]
fn keys_move_focus_between_panes_and_recent_tabs(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1", cx);
    assert_eq!(app.focused(cx), 0);
    app.press("ctrl-2", cx);
    assert_eq!(app.focused(cx), 1);
    // Ctrl Tab đi giữa các tab dùng gần nhất của pane đang focus
    app.press("ctrl-1 ctrl-tab", cx);
    assert_eq!(
        app.panes(cx)[0],
        "Giáo trình Xác suất | *~Bài tập có lời giải"
    );
    app.press("ctrl-tab", cx);
    assert_eq!(app.panes(cx)[0], LEFT);
}

#[gpui::test]
fn tabs_reorder_by_command(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-1", cx);
    app.act(TabForward, cx);
    assert_eq!(
        app.panes(cx)[0],
        "~Bài tập có lời giải | *Giáo trình Xác suất"
    );
    app.act(TabForward, cx);
    assert_eq!(
        app.panes(cx)[0],
        "~Bài tập có lời giải | *Giáo trình Xác suất"
    );
    app.act(TabBack, cx);
    assert_eq!(app.panes(cx)[0], LEFT);
}

#[gpui::test]
fn panes_never_get_narrower_than_the_minimum(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    for action in [true, false] {
        for _ in 0..30 {
            if action {
                app.act(SplitRight, cx);
            } else {
                app.act(SplitLeft, cx);
            }
        }
        for pane in 0..2 {
            let width = f32::from(app.pane(pane, cx).size.width);
            assert!(width >= size::PANE_MIN - 1.0, "pane {pane}: {width}");
        }
    }
}

#[gpui::test]
fn sidebar_hides_and_steps_aside_in_a_small_window(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let left = |app: &Zbook, cx: &mut TestAppContext| f32::from(app.pane(0, cx).left());
    assert_eq!(left(&app, cx), size::SIDEBAR);
    app.press("ctrl-shift-b", cx);
    assert_eq!(left(&app, cx), 0.0);
    app.press("ctrl-shift-b", cx);
    assert_eq!(left(&app, cx), size::SIDEBAR);

    // 960 px không đủ cho sidebar cạnh hai pane: sidebar hiện nổi khi được gọi
    let small = Zbook::with(
        zbook_ui::fake::MemoryLibrary::sample(),
        size::WINDOW_MIN,
        cx,
    );
    small.act(ContinueReading, cx);
    assert_eq!(left(&small, cx), 0.0);
    small.press("ctrl-shift-b", cx);
    assert_eq!(left(&small, cx), 0.0);
    small.row(TEXTBOOK, cx);
    small.press("escape", cx);
    // Còn một pane thì đủ chỗ
    small.press("ctrl-\\", cx);
    assert_eq!(left(&small, cx), size::SIDEBAR);
}

#[gpui::test]
fn layout_is_saved_after_a_change(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.act(beside(SLIDES), cx);
    let saved = app
        .service
        .project(zbook_core::ProjectId(1))
        .map(|p| p.layout.workspace)
        .expect("project mẫu");
    let kinds: Vec<_> = saved
        .panes()
        .iter()
        .flat_map(|p| &p.tabs)
        .map(|t| t.kind)
        .collect();
    assert!(kinds.contains(&SLIDES.into()));
}
