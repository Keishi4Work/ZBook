//! Thanh nổi cạnh đoạn chọn và cạnh highlight. Nút AI có ở mốc sau (M6).

use super::PdfView;
use super::marks::highlight_color;
use crate::actions::keys;
use crate::service::PaperTheme;
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::{IconButton, menu::float};
use gpui::{
    AnyElement, App, Bounds, Context, Div, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Point, Stateful, StatefulInteractiveElement, Styled, accesskit::Role,
    div, point, px,
};
use gpui_kit::TestSupportExt;

impl PdfView {
    /// Lớp nổi của trang: thanh đoạn chọn, thanh sửa highlight, hoặc câu báo chưa có chữ.
    pub(super) fn bars(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.notice.is_some() {
            return Some(notice(cx).into_any_element());
        }
        if let Some(id) = &self.editing {
            let mark = self.highlights.read(cx).get(id)?;
            let (selection, now) = (mark.into(), mark.color);
            let ends = self.ends(selection)?;
            return Some(self.edit_bar(now, ends, cx).into_any_element());
        }
        let selection = self.selection.filter(|_| self.bar)?;
        let ends = self.ends(selection)?;
        Some(self.selection_bar(ends, cx).into_any_element())
    }

    fn selection_bar(&self, ends: [Bounds<Pixels>; 2], cx: &mut Context<Self>) -> Stateful<Div> {
        let view = cx.entity();
        let color = highlight_color(self.color.get(), PaperTheme::Original, theme(cx));
        let name = s::HIGHLIGHT_COLORS[usize::from(self.color.get()) % 4];
        let highlight = {
            let view = view.clone();
            IconButton::new(
                "highlight",
                IconName::Highlighter,
                format!("{} {name}", s::HIGHLIGHT),
            )
            .on_click(move |_, window, cx| {
                view.update(cx, |v, cx| v.highlight_selection(window, cx))
            })
        };
        let quote = {
            let view = view.clone();
            IconButton::new("quote", IconName::TextQuote, s::QUOTE_TO_NOTE)
                .key(keys::QUOTE)
                .on_click(move |_, window, cx| {
                    view.update(cx, |v, cx| v.quote_selection(window, cx))
                })
        };
        let copy = IconButton::new("copy", IconName::Copy, s::COPY)
            .key("ctrl-c")
            .on_click(move |_, window, cx| view.update(cx, |v, cx| v.copy(window, cx)));
        let width = size::BUTTON * 3.0 + space::S2 + line_width();
        self.shell(s::SELECTION_BAR, width, ends, cx)
            .child(
                div().relative().child(highlight).child(
                    div()
                        .absolute()
                        .left(px(metrics::HL_STROKE_INSET))
                        .right(px(metrics::HL_STROKE_INSET))
                        .bottom(px(metrics::HL_STROKE))
                        .h(px(metrics::HL_STROKE))
                        .rounded(px(metrics::HL_STROKE / 2.0))
                        .bg(color),
                ),
            )
            .child(line(cx))
            .child(quote)
            .child(copy)
    }

    fn edit_bar(
        &self,
        now: u8,
        ends: [Bounds<Pixels>; 2],
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let view = cx.entity();
        let swatches = s::HIGHLIGHT_COLORS.iter().enumerate().map(|(i, name)| {
            let t = theme(cx);
            let (hover, ring, view) = (t.bg_hover, t.focus_ring(), view.clone());
            let color = i as u8;
            div()
                .id(("swatch", i))
                .test_support()
                .role(Role::Button)
                .aria_label(s::recolor(name))
                .aria_selected(color == now)
                .tab_index(0)
                .size(px(size::HIT_MIN))
                .h_row()
                .justify_center()
                .rounded(px(radius::ROW))
                .hover(move |d| d.bg(hover))
                .focus_visible(move |d| d.shadow(ring))
                .child(
                    div()
                        .size(px(metrics::SWATCH))
                        .rounded_full()
                        .border_1()
                        .border_color(t.border_subtle)
                        .bg(highlight_color(color, PaperTheme::Original, t)),
                )
                .on_click(move |_, window, cx| {
                    view.update(cx, |v, cx| v.recolor(color, window, cx))
                })
                .into_any_element()
        });
        let swatches: Vec<_> = swatches.collect();
        let remove = {
            let view = view.clone();
            IconButton::new("remove-highlight", IconName::Trash2, s::REMOVE_HIGHLIGHT).on_click(
                move |_, window, cx| view.update(cx, |v, cx| v.remove_highlight(window, cx)),
            )
        };
        let width = (size::HIT_MIN + space::S2) * 4.0 + size::BUTTON + line_width();
        self.shell(s::HIGHLIGHT_BAR, width, ends, cx)
            .children(swatches)
            .child(line(cx))
            .child(remove)
    }

    /// Khung thanh, đã đặt đúng chỗ. `width` là bề rộng phần ruột.
    fn shell(
        &self,
        label: &'static str,
        width: f32,
        ends: [Bounds<Pixels>; 2],
        cx: &App,
    ) -> Stateful<Div> {
        let bar = (
            width + metrics::BAR_PAD * 2.0,
            size::BUTTON + metrics::BAR_PAD * 2.0,
        );
        let pane = (
            f32::from(self.view.size.width),
            f32::from(self.view.size.height),
        );
        let at = place(ends, bar, pane);
        float(cx)
            .id("pdf-bar")
            .role(Role::Toolbar)
            .aria_label(label)
            .absolute()
            .left(at.x)
            .top(at.y)
            .p(px(metrics::BAR_PAD))
            .h_row()
            .gap(px(space::S2))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    }
}

/// Vạch ngăn kèm lề và khe hai bên.
fn line_width() -> f32 {
    metrics::BAR_PAD * 2.0 + 1.0 + space::S2 * 2.0
}

fn line(cx: &App) -> Div {
    div()
        .w(px(1.0))
        .h(px(metrics::BAR_LINE_H))
        .mx(px(metrics::BAR_PAD))
        .bg(theme(cx).border_subtle)
}

fn notice(cx: &App) -> Div {
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(space::S16))
        .flex()
        .justify_center()
        .child(
            float(cx)
                .px(px(space::S12))
                .py(px(space::S6))
                .text(text::SMALL)
                .child(s::PAGE_NOT_READY),
        )
}

/// Trên dòng đầu, cách một khe; không đủ chỗ thì xuống dưới dòng cuối. Luôn nằm gọn trong pane.
fn place(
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
