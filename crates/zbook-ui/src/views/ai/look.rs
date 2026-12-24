//! Mảnh giao diện của thẻ AI: câu trích, chip nguồn, nhãn của từng ý.

use crate::strings as s;
use crate::theme::tokens::{font, radius, size, space, text};
use crate::theme::{IconName, StyledExt, inset, metrics, theme};
use crate::ui::icon;
use gpui::{
    App, Div, ElementId, Entity, Focusable, HighlightStyle, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledText, UnderlineStyle,
    Window, accesskit::Role, div, px,
};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{Textarea, TextareaState};
use std::ops::Range;
use zbook_core::verdict::Label;

/// Chip nguồn, bấm thì câu đó sáng lên trên trang.
pub fn chip(
    id: impl Into<ElementId>,
    label: String,
    cx: &App,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let t = theme(cx);
    let (ink, ring) = (t.kind_pdf, t.focus_ring());
    div()
        .id(id)
        .test_support()
        .role(Role::Link)
        .aria_label(label.clone())
        .tab_index(0)
        .h_row()
        .flex_none()
        .gap(px(space::S4))
        .h(px(metrics::CHIP_H))
        .px(px(space::S6))
        .rounded(px(radius::ROW))
        .bg(ink.opacity(metrics::CHIP_TINT))
        .hover(move |d| d.bg(ink.opacity(metrics::CHIP_TINT * 2.0)))
        .focus_visible(move |d| d.shadow(ring))
        .text(text::LABEL)
        .medium()
        .tabular()
        .whitespace_nowrap()
        .text_color(ink)
        .child(icon(IconName::FileText, metrics::ICON_SM, ink))
        .child(label)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            on_click(window, cx)
        })
}

/// Câu gốc: luôn là chữ có chân, trong ngoặc kép.
pub fn quote(words: &str, cx: &App) -> Div {
    div()
        .font_family(font::READ)
        .text(metrics::CARD_QUOTE)
        .text_color(theme(cx).text_secondary)
        .child(s::quoted(words))
}

pub fn small(label: &'static str, cx: &App) -> Div {
    div()
        .text(text::SMALL)
        .text_color(theme(cx).text_tertiary)
        .child(label)
}

pub fn line(cx: &App) -> Div {
    div().h(px(size::DIVIDER)).bg(theme(cx).border_subtle)
}

/// Lời của người học, gạch dưới cụm lệch.
pub fn own_words(said: &str, span: &Range<usize>, wrong: Option<&Range<usize>>, cx: &App) -> Div {
    let words: SharedString = said.get(span.clone()).unwrap_or(said).to_owned().into();
    let under = HighlightStyle {
        underline: Some(UnderlineStyle {
            thickness: px(metrics::FOCUS_UNDER),
            color: Some(theme(cx).warning),
            wavy: false,
        }),
        ..Default::default()
    };
    let wrong = wrong.and_then(|w| {
        let w = w.start.checked_sub(span.start)?..w.end.checked_sub(span.start)?;
        words.get(w.clone())?;
        Some((w, under))
    });
    div().child(StyledText::new(words).with_highlights(wrong))
}

/// Hai cột bằng nhau: lời của người học, và tài liệu.
pub fn halves(mine: Div, theirs: Option<Div>) -> Div {
    let half = || div().flex_1().flex_basis(px(0.0)).min_w_0();
    div()
        .w_full()
        .flex()
        .items_start()
        .gap(px(space::S20))
        .child(half().child(mine))
        .child(half().children(theirs))
}

pub enum Verdict {
    Of(Label),
    Missing,
    Checking,
}

pub fn verdict(verdict: Verdict, cx: &App) -> Div {
    let t = theme(cx);
    let (name, label, ink) = match verdict {
        Verdict::Of(Label::Match) => (IconName::Equal, s::V_MATCH, t.success),
        Verdict::Of(Label::Conflict) => (IconName::Eye, s::V_CONFLICT, t.warning),
        Verdict::Of(Label::NotInSource) => (IconName::CircleHelp, s::V_ELSEWHERE, t.text_secondary),
        Verdict::Of(Label::Unsure) => (IconName::CircleHelp, s::V_UNSURE, t.text_secondary),
        Verdict::Missing => (IconName::CircleDashed, s::V_MISSING, t.accent),
        Verdict::Checking => (IconName::CircleDashed, s::V_CHECKING, t.text_secondary),
    };
    div()
        .h_row()
        .gap(px(space::S6))
        .semibold()
        .text_color(ink)
        .child(icon(name, size::ICON, ink))
        .child(label)
}

/// Ô viết nhiều dòng; viền dày lên khi đang gõ.
pub fn area(state: &Entity<TextareaState>, label: &'static str, window: &Window, cx: &App) -> Div {
    let t = theme(cx);
    let edge = if state.focus_handle(cx).is_focused(window) {
        inset(t.accent, metrics::FOCUS_LINE)
    } else {
        inset(t.border_control, metrics::HAIRLINE)
    };
    div()
        .flex_none()
        .w_full()
        .px(px(space::S8 + space::S2))
        .py(px(space::S8))
        .rounded(px(radius::CONTROL))
        .bg(t.bg_surface)
        .shadow(edge)
        .text(text::UI)
        .child(
            Textarea::new(state)
                .appearance(false)
                .bordered(false)
                .aria_label(label)
                .p_0(),
        )
}
