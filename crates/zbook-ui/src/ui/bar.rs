//! Thanh nút nổi cạnh chữ đang chọn, dùng chung cho PDF và ghi chú.

use super::menu::float;
use crate::theme::tokens::space;
use crate::theme::{StyledExt, metrics};
use gpui::{
    App, Bounds, Div, InteractiveElement, MouseButton, Pixels, Point, Stateful,
    StatefulInteractiveElement, Styled, accesskit::Role, point, px,
};

/// Khung thanh; nơi dùng tự đặt chỗ.
pub fn bar(id: &'static str, label: &'static str, cx: &App) -> Stateful<Div> {
    float(cx)
        .id(id)
        .role(Role::Toolbar)
        .aria_label(label)
        .absolute()
        .p(px(metrics::BAR_PAD))
        .h_row()
        .gap(px(space::S2))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// Trên dòng đầu, cách một khe; không đủ chỗ thì xuống dưới dòng cuối. Luôn nằm gọn trong pane.
pub fn place(
    [first, last]: [Bounds<Pixels>; 2],
    (width, height): (f32, f32),
    pane: (f32, f32),
) -> Point<Pixels> {
    let gap = metrics::BAR_GAP;
    let inside = |v: f32, room: f32| v.min(room - gap).max(gap);
    let above = f32::from(first.top()) - gap - height;
    let below = f32::from(last.bottom()) + gap;
    let top = if above >= gap { above } else { below };
    let left = f32::from(first.right()) - width;
    point(
        px(inside(left, pane.0 - width)),
        px(inside(top, pane.1 - height)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    fn line_at(x: f32, y: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(200.0), px(20.0)))
    }

    #[test]
    fn bar_stays_inside_the_pane() {
        let at = |first, last| place([first, last], (100.0, 36.0), (600.0, 400.0));
        assert_eq!(
            at(line_at(100.0, 200.0), line_at(100.0, 220.0)),
            point(px(200.0), px(156.0))
        );
        // Sát mép trên: xuống dưới dòng cuối.
        assert_eq!(
            at(line_at(100.0, 10.0), line_at(100.0, 40.0)),
            point(px(200.0), px(68.0))
        );
        // Đoạn dài hơn cả pane và tràn mép phải.
        assert_eq!(
            at(line_at(500.0, -50.0), line_at(500.0, 900.0)),
            point(px(492.0), px(356.0))
        );
    }
}
