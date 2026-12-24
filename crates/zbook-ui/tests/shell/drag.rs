//! Kéo thả bằng chuột thật: hàng sidebar, tab, file từ hệ điều hành.

use crate::harness::*;
use gpui::{Bounds, Pixels, Point, TestAppContext, point, px};
use gpui_kit::test::{TestEventExt, TestWindowExt};
use zbook_ui::actions::*;
use zbook_ui::model::library::Group;
use zbook_ui::theme::tokens::motion;

/// Một điểm trong vùng, tính theo phần bề rộng và bề cao.
fn at(area: Bounds<Pixels>, x: f32, y: f32) -> Point<Pixels> {
    area.origin + point(area.size.width * x, area.size.height * y)
}

fn one_pdf(cx: &mut TestAppContext) -> Zbook {
    let app = Zbook::reading(cx);
    app.press("ctrl-w ctrl-w ctrl-w", cx);
    app.act(ContinueReading, cx);
    assert_eq!(app.panes(cx), ["*Giáo trình Xác suất"]);
    app
}

#[gpui::test]
fn a_row_dropped_near_an_edge_opens_a_second_pane(cx: &mut TestAppContext) {
    let app = one_pdf(cx);
    let from = app.row(EXPECTATION, cx);
    let to = at(app.pane(0, cx), 0.9, 0.5);
    app.drag(from, to, cx);
    assert_eq!(
        app.panes(cx),
        ["*Giáo trình Xác suất", "*Kỳ vọng có điều kiện"]
    );
    assert_eq!(app.focused(cx), 1);

    let app = one_pdf(cx);
    let from = app.row(EXPECTATION, cx);
    let to = at(app.pane(0, cx), 0.1, 0.5);
    app.drag(from, to, cx);
    assert_eq!(
        app.panes(cx),
        ["*Kỳ vọng có điều kiện", "*Giáo trình Xác suất"]
    );
    assert_eq!(app.focused(cx), 0);
}

#[gpui::test]
fn the_middle_of_a_pane_opens_a_tab_there(cx: &mut TestAppContext) {
    let app = one_pdf(cx);
    let from = app.row(SLIDES, cx);
    let to = at(app.pane(0, cx), 0.5, 0.5);
    app.drag(from, to, cx);
    assert_eq!(app.panes(cx), ["Giáo trình Xác suất | *Bài giảng tuần 5"]);
}

#[gpui::test]
fn with_two_panes_edges_no_longer_split(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let from = app.row(SLIDES, cx);
    let to = at(app.pane(0, cx), 0.05, 0.5);
    app.drag(from, to, cx);
    let panes = app.panes(cx);
    assert_eq!(panes.len(), 2);
    assert!(panes[0].contains("*Bài giảng tuần 5"), "{panes:?}");
}

#[gpui::test]
fn a_row_dropped_in_the_strip_lands_between_tabs(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let from = app.row(SLIDES, cx);
    let to = app.tab(EXERCISES, cx) - point(px(20.0), px(0.0));
    app.drag(from, to, cx);
    assert_eq!(
        app.panes(cx)[0],
        "Giáo trình Xác suất | *Bài giảng tuần 5 | ~Bài tập có lời giải"
    );
}

#[gpui::test]
fn a_tab_moves_within_and_across_panes(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let from = app.tab(TEXTBOOK, cx);
    let to = app.tab(EXERCISES, cx) + point(px(40.0), px(0.0));
    app.drag(from, to, cx);
    assert_eq!(
        app.panes(cx)[0],
        "~Bài tập có lời giải | *Giáo trình Xác suất"
    );

    let from = app.tab(TEXTBOOK, cx);
    let to = at(app.pane(1, cx), 0.5, 0.5);
    app.drag(from, to, cx);
    assert_eq!(
        app.panes(cx),
        [
            "*~Bài tập có lời giải",
            "Kỳ vọng có điều kiện | *Giáo trình Xác suất"
        ]
    );
}

#[gpui::test]
fn a_press_that_barely_moves_is_a_click(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let from = app.row(SLIDES, cx);
    app.on(cx, |window, cx| {
        window.pointer_move(from, None, cx);
        window.pointer_down(from, gpui::MouseButton::Left, cx);
        let near = from + point(px(3.0), px(0.0));
        window.pointer_move(near, Some(gpui::MouseButton::Left), cx);
        assert!(app.shell.read(cx).models.drag.read(cx).active.is_none());
        let far = from + point(px(motion::DRAG_THRESHOLD + 1.0), px(0.0));
        window.pointer_move(far, Some(gpui::MouseButton::Left), cx);
        assert!(app.shell.read(cx).models.drag.read(cx).active.is_some());
    });
}

#[gpui::test]
fn escape_cancels_a_drag(cx: &mut TestAppContext) {
    let app = one_pdf(cx);
    let before = app.panes(cx);
    let from = app.row(EXPECTATION, cx);
    let to = at(app.pane(0, cx), 0.9, 0.5);
    app.lift(from, to, cx);
    app.press("escape", cx);
    app.release(to, cx);
    assert_eq!(app.panes(cx), before);
    assert!(!app.shows_home(cx));
}

#[gpui::test]
fn dropping_outside_does_nothing(cx: &mut TestAppContext) {
    let app = one_pdf(cx);
    let before = app.panes(cx);
    let from = app.row(SLIDES, cx);
    app.drag(from, point(px(700.0), px(10.0)), cx);
    assert_eq!(app.panes(cx), before);
}

#[gpui::test]
fn rows_reorder_inside_their_group(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    let from = app.row(TEXTBOOK, cx);
    let to = app.row(ENGLISH, cx) + point(px(0.0), px(10.0));
    app.drag(from, to, cx);
    assert_eq!(
        app.rows(Group::Pdf, cx)[..3],
        [
            "Bài giảng tuần 5",
            "Probability notes",
            "Giáo trình Xác suất"
        ]
    );
    assert!(app.service.calls().iter().any(|c| c == "set_sort_key"));
    // Cùng việc đó bằng bàn phím
    app.press("ctrl-shift-b ctrl-shift-b", cx);
    app.act(FocusSidebar, cx);
    app.press("alt-up alt-up", cx);
    assert_eq!(app.rows(Group::Pdf, cx)[0], "Giáo trình Xác suất");
    app.press("alt-up", cx);
    assert_eq!(app.rows(Group::Pdf, cx)[0], "Giáo trình Xác suất");
}

#[gpui::test]
fn a_new_pane_reaches_its_width_in_200_ms(cx: &mut TestAppContext) {
    let app = one_pdf(cx);
    // Máy CI Windows tắt hiệu ứng trong cài đặt hệ thống, và app theo cài đặt đó
    cx.update(|cx| cx.set_reduce_motion(false));
    let from = app.row(EXPECTATION, cx);
    let to = at(app.pane(0, cx), 0.9, 0.5);
    app.lift(from, to, cx);
    app.on(cx, |window, cx| {
        window.pointer_up(to, gpui::MouseButton::Left, cx)
    });
    let width = |app: &Zbook, cx: &mut TestAppContext| {
        app.on(cx, |window, cx| {
            window.render_frame(cx);
            f32::from(window.find(("pane", 1usize)).bounds().size.width)
        })
    };
    cx.run_until_parked();
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(60));
    let early = width(&app, cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(150));
    let done = width(&app, cx);
    assert!(early < done, "{early} < {done}");
    app.settle(cx);
    assert_eq!(width(&app, cx), done);
}

#[gpui::test]
fn with_reduced_motion_the_pane_opens_at_once(cx: &mut TestAppContext) {
    let app = one_pdf(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    let from = app.row(EXPECTATION, cx);
    let to = at(app.pane(0, cx), 0.9, 0.5);
    app.lift(from, to, cx);
    app.on(cx, |window, cx| {
        window.pointer_up(to, gpui::MouseButton::Left, cx)
    });
    cx.run_until_parked();
    let width = |app: &Zbook, cx: &mut TestAppContext| {
        app.on(cx, |window, cx| {
            window.render_frame(cx);
            window.find(("pane", 1usize)).bounds().size.width
        })
    };
    let now = width(&app, cx);
    app.settle(cx);
    assert_eq!(width(&app, cx), now);
}

#[gpui::test]
fn files_from_the_system_are_added_and_opened(cx: &mut TestAppContext) {
    let app = one_pdf(cx);
    let side = app.row(TEXTBOOK, cx);
    app.drop_files(&["D:/Tải về/Xích Markov.pdf"], side, cx);
    assert_eq!(app.rows(Group::Pdf, cx).len(), 7);
    assert_eq!(app.panes(cx), ["*Giáo trình Xác suất"]);

    let to = at(app.pane(0, cx), 0.9, 0.5);
    app.drop_files(&["D:/Tải về/Martingale.pdf", "D:/Tải về/ảnh.png"], to, cx);
    assert_eq!(app.rows(Group::Pdf, cx).len(), 8);
    assert_eq!(app.panes(cx), ["*Giáo trình Xác suất", "*Martingale"]);
    let (text, action) = app.toast(cx).expect("báo kết quả");
    assert!(text.contains("Bỏ qua 1 file"), "{text}");
    assert_eq!(action.as_deref(), Some("Xem"));
}
