//! Màn báo không mở được kho: lúc này chưa có `Shell` nào, nên nó phải tự đủ để vẽ.

use gpui::{AppContext, TestAppContext, WindowOptions};
use gpui_kit::test::TestWindowExt;
use zbook_ui::views::fatal::Fatal;

#[gpui::test]
fn it_is_drawn_without_the_rest_of_the_app(cx: &mut TestAppContext) {
    let opened = cx.update(|cx| {
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| Fatal::new("kho của bản mới hơn", "/tmp/zbook.log", window, cx))
        })
    });
    cx.run_until_parked();
    let (window, _) = cx.foreground_executor().block_test(opened).unwrap();
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
}
