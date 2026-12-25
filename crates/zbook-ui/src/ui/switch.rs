use crate::theme::tokens::{radius, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::icon;
use gpui::{
    App, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, accesskit::Role, div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;

/// Công tắc bật tắt (`z-switch`).
pub fn switch(
    id: &'static str,
    label: &'static str,
    on: bool,
    cx: &App,
    set: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let t = theme(cx);
    let ring = t.focus_ring();
    div()
        .id(id)
        .test_support()
        .role(Role::Switch)
        .aria_label(label)
        .aria_toggled(on.into())
        .tab_index(0)
        .flex()
        .flex_none()
        .w(px(metrics::SWITCH_W))
        .h(px(metrics::SWITCH_H))
        .p(px(space::S2))
        .rounded_full()
        .when(on, |d| d.justify_end().bg(t.accent))
        .when(!on, |d| d.bg(t.border_control))
        .focus_visible(move |d| d.shadow(ring))
        .on_click(move |_, window, cx| set(!on, window, cx))
        .child(
            div()
                .size(px(metrics::SWITCH_H - 2.0 * space::S2))
                .rounded_full()
                .bg(if on { t.accent_on } else { t.bg_surface }),
        )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Good,
    Warn,
    Bad,
}

/// Nhãn nhỏ cạnh tên (`z-tag`).
pub fn tag(label: impl Into<SharedString>, tone: Tone, name: Option<IconName>, cx: &App) -> Div {
    let t = theme(cx);
    let (ink, bg) = match tone {
        Tone::Plain => (t.text_secondary, t.bg_hover),
        Tone::Good => (t.success, t.success_soft),
        Tone::Warn => (t.warning, t.warning_soft),
        Tone::Bad => (t.danger, t.danger_soft),
    };
    div()
        .h_row()
        .flex_none()
        .gap(px(space::S4))
        .h(px(metrics::TAG_H))
        .px(px(space::S6))
        .rounded(px(radius::ROW))
        .bg(bg)
        .text(text::SMALL)
        .medium()
        .whitespace_nowrap()
        .text_color(ink)
        .children(name.map(|name| icon(name, metrics::ICON_SM, ink)))
        .child(label.into())
}
