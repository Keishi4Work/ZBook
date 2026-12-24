use crate::harness::*;
use gpui::TestAppContext;
use gpui_kit::test::TestWindowExt;
use zbook_ui::actions::*;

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
