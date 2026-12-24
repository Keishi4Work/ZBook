use crate::theme::tokens::radius;
use crate::theme::{metrics, theme};
use gpui::{
    App, Bounds, Div, IntoElement, ParentElement, PathBuilder, Pixels, Styled, canvas, div, point,
    px, relative,
};
use std::ops::Range;

/// Thanh tiến độ 4 px.
pub fn progress(part: f32, cx: &App) -> Div {
    let t = theme(cx);
    div()
        .w_full()
        .h(px(metrics::PROGRESS_H))
        .rounded(px(metrics::PROGRESS_H / 2.0))
        .overflow_hidden()
        .bg(t.track())
        .child(
            div()
                .h_full()
                .w(relative(part.clamp(0.0, 1.0)))
                .rounded_l(px(metrics::PROGRESS_H / 2.0))
                .bg(t.read),
        )
}

/// Vòng tiến độ nhỏ cho việc nền.
pub fn ring(part: f32, size: f32, cx: &App) -> impl IntoElement + use<> {
    let (track, fill) = (theme(cx).text_tertiary.opacity(0.2), theme(cx).accent);
    let part = part.clamp(0.0, 1.0);
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            // Cung tròn đủ 360 độ có điểm đầu trùng điểm cuối nên không vẽ được: chia làm hai nửa.
            for (from, to, color) in [(0.0, 0.5, track), (0.5, 1.0, track), (0.0, part, fill)] {
                if to <= from {
                    continue;
                }
                let mid = (from + to) / 2.0;
                let mut path = PathBuilder::stroke(px(metrics::RING_STROKE));
                path.move_to(on_ring(bounds, from));
                let r = px(ring_radius(bounds));
                for end in [mid, to] {
                    path.arc_to(point(r, r), px(0.), false, true, on_ring(bounds, end));
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .size(px(size))
    .flex_none()
}

fn ring_radius(bounds: Bounds<Pixels>) -> f32 {
    f32::from(bounds.size.width) / 2.0 - 1.5
}

fn on_ring(bounds: Bounds<Pixels>, turn: f32) -> gpui::Point<Pixels> {
    let angle = std::f32::consts::TAU * turn - std::f32::consts::FRAC_PI_2;
    let r = ring_radius(bounds);
    let c = bounds.center();
    point(c.x + px(r * angle.cos()), c.y + px(r * angle.sin()))
}

/// Dải trang đã đọc, đúng vị trí thật trong file; vạch đứng là chỗ dừng gần nhất.
pub fn read_map(read: &[Range<u32>], total: u32, last: Option<u32>, cx: &App) -> Div {
    read_map_tall(read, total, last, metrics::PROGRESS_H, cx)
}

pub fn read_map_tall(
    read: &[Range<u32>],
    total: u32,
    last: Option<u32>,
    height: f32,
    cx: &App,
) -> Div {
    let t = theme(cx);
    let at = move |page: u32| relative(page as f32 / total.max(1) as f32);
    let bar = div()
        .absolute()
        .left_0()
        .right_0()
        .top(px((metrics::READ_MAP_H - height) / 2.0))
        .h(px(height))
        .rounded(px(height / 2.0))
        .overflow_hidden()
        .bg(t.track())
        .children(read.iter().map(|r| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(at(r.start))
                .w(at(r.end - r.start))
                .bg(t.read)
        }));
    div()
        .relative()
        .h(px(metrics::READ_MAP_H))
        .child(bar)
        .children(last.map(|page| {
            div()
                .absolute()
                .top_0()
                .left(at(page))
                .w(px(metrics::TAB_LINE))
                .h_full()
                .rounded(px(radius::ROW / 4.0))
                .bg(t.accent)
        }))
}
