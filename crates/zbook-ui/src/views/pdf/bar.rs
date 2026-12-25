//! Thanh nổi cạnh đoạn chọn và cạnh highlight.

use super::PdfView;
use super::marks::highlight_color;
use crate::actions::keys;
use crate::service::PaperTheme;
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::{Button, IconButton, bar, menu::float};
use crate::views::ai::Kind;
use gpui::{
    AnyElement, App, Bounds, Context, Div, InteractiveElement, IntoElement, ParentElement, Pixels,
    Stateful, StatefulInteractiveElement, Styled, Window, accesskit::Role, div, px,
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
        let marked = (self.selection).is_some_and(|s| self.stuck.at(s).is_some());
        let compact = f32::from(self.view.size.width) < metrics::SELECTION_BAR_MIN_PANE;
        // Nút có chữ, hoặc chỉ còn icon khi pane hẹp
        let button = |id: &'static str,
                      name: IconName,
                      label: &'static str,
                      full: &'static str,
                      key: Option<&'static str>,
                      act: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let view = view.clone();
            let act = move |_: &_, window: &mut Window, cx: &mut App| {
                view.update(cx, |v, cx| act(v, window, cx))
            };
            if compact {
                let button = IconButton::new(id, name, full).on_click(act);
                match key {
                    Some(key) => button.key(key),
                    None => button,
                }
                .into_any_element()
            } else {
                (Button::new(id, label).ghost().icon(name).on_click(act)).into_any_element()
            }
        };
        let quote = button(
            "quote",
            IconName::TextQuote,
            s::QUOTE_SHORT,
            s::QUOTE_TO_NOTE,
            Some(keys::QUOTE),
            Self::quote_selection,
        );
        let ai = self.models.ai.read(cx).shown();
        let open: [fn(&mut Self, &mut Window, &mut Context<Self>); 3] = [
            |v, window, cx| v.open_card(Kind::Define, window, cx),
            |v, window, cx| v.open_card(Kind::Ask, window, cx),
            |v, window, cx| v.open_card(Kind::Check, window, cx),
        ];
        let kinds = [Kind::Define, Kind::Ask, Kind::Check].into_iter();
        let ai_buttons = (kinds.zip(["define", "ask", "check"]).zip(open)).filter(|_| ai);
        let ai_buttons: Vec<_> = ai_buttons
            .map(|((kind, id), act)| {
                let label = kind.label();
                button(id, kind.icon(), label, label, None, act)
            })
            .collect();
        let stuck = {
            let view = view.clone();
            let label = if marked {
                s::UNMARK_STUCK
            } else {
                s::MARK_STUCK
            };
            IconButton::new("stuck", IconName::Flag, label)
                .pressed(marked)
                .on_click(move |_, window, cx| view.update(cx, |v, cx| v.toggle_stuck(window, cx)))
        };
        let copy = {
            let view = view.clone();
            IconButton::new("copy", IconName::Copy, s::COPY)
                .key("ctrl-c")
                .on_click(move |_, window, cx| view.update(cx, |v, cx| v.copy(window, cx)))
        };
        let icons = 4 + ai_buttons.len();
        let width = match (compact, ai) {
            (true, _) => (size::BUTTON + space::S2) * icons as f32 - space::S2 + line_width(),
            (false, true) => metrics::SELECTION_BAR_AI_W,
            (false, false) => metrics::SELECTION_BAR_W,
        };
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
            .child(quote)
            .children(ai_buttons)
            .child(line(cx))
            .child(stuck)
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
        let at = bar::place(ends, bar, pane);
        bar::bar("pdf-bar", label, cx)
            // Neo mép phải: bề rộng của nút có chữ chỉ là ước lượng
            .right(px(pane.0 - bar.0) - at.x)
            .top(at.y)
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
