use super::icon::icon;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, inset, metrics, theme};
use gpui::{App, Div, Entity, Focusable, ParentElement, Styled, Window, div, px};
use gpui_kit::component::Sizable;
use gpui_kit::component::input::{Input, InputState};

/// Ô nhập 32 px; viền dày lên khi đang gõ.
pub fn field(
    state: &Entity<InputState>,
    label: &'static str,
    lead: Option<IconName>,
    window: &Window,
    cx: &App,
) -> Div {
    let t = theme(cx);
    let focused = state.focus_handle(cx).is_focused(window);
    let edge = if focused {
        inset(t.accent, metrics::FOCUS_LINE)
    } else {
        inset(t.border_control, metrics::HAIRLINE)
    };
    div()
        .h_row()
        .w_full()
        .h(px(size::INPUT))
        .gap(px(space::S8))
        .pl(px(space::S8 + space::S2))
        .pr(px(space::S8))
        .rounded(px(radius::CONTROL))
        .bg(t.bg_surface)
        .shadow(edge)
        .children(lead.map(|name| icon(name, size::ICON, t.text_secondary)))
        .child(bare_input(state, label))
}

/// Ô nhập không khung, chữ 13.
pub fn bare_input(state: &Entity<InputState>, label: &'static str) -> Div {
    div().flex_1().min_w_0().text(text::UI).child(
        Input::new(state)
            .appearance(false)
            .bordered(false)
            .focus_bordered(false)
            .aria_label(label)
            .small()
            .px_0(),
    )
}
