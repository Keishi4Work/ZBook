use super::KeepFocus;
use crate::actions::key_parts;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{StyledExt, metrics, theme};
use gpui::{
    AnyElement, AnyView, App, AppContext, ClickEvent, Context, Div, ElementId, FontWeight,
    HighlightStyle, InteractiveElement, IntoElement, ParentElement, Render, SharedString, Stateful,
    StatefulInteractiveElement, Styled, StyledText, Window, accesskit::Role, div,
    prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use gpui_kit::base::ObservedElement;
use std::ops::Range;

/// Phím trên nền chữ, như trong chân bảng mở nhanh.
pub fn kbd(binding: &str, cx: &App) -> Div {
    let t = theme(cx);
    div()
        .flex()
        .gap(px(space::S4 - 1.0))
        .children(key_parts(binding).into_iter().map(|key| {
            div()
                .h_row()
                .h(px(size::BUTTON - 10.0))
                .px(px(space::S6 - 1.0))
                .rounded(px(radius::ROW))
                .border_1()
                .border_color(t.border_subtle)
                .bg(t.bg_surface)
                .text(text::SMALL)
                .medium()
                .text_color(t.text_secondary)
                .child(key)
        }))
}

pub fn hint(binding: &str, label: &'static str, cx: &App) -> Div {
    div()
        .h_row()
        .gap(px(space::S6))
        .child(kbd(binding, cx))
        .child(label)
}

/// Chữ bấm được, màu nhấn.
pub fn link(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &App,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> ObservedElement<Stateful<Div>> {
    let label = label.into();
    let ring = theme(cx).focus_ring();
    div()
        .id(id)
        .test_support()
        .role(Role::Link)
        .aria_label(label.clone())
        .flex_none()
        .tab_index(0)
        .rounded(px(radius::ROW))
        .medium()
        .text_color(theme(cx).accent)
        .hover(|s| s.underline())
        .focus_visible(move |s| s.shadow(ring))
        .on_click(move |event, window, cx| {
            cx.stop_propagation();
            on_click(event, window, cx);
        })
        .child(label)
}

/// Tiêu đề nhóm trên trang tổng quan và trong cài đặt.
pub fn group_title(label: impl Into<SharedString>) -> Div {
    div().text(text::UI).semibold().child(label.into())
}

/// Tên file có tô phần khớp.
pub fn marked(title: SharedString, ranges: &[Range<usize>], cx: &App) -> StyledText {
    let style = HighlightStyle {
        color: Some(theme(cx).accent),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    };
    StyledText::new(title).with_highlights(ranges.iter().map(|r| (r.clone(), style)))
}

/// Nhóm chọn một trong vài mục.
pub fn segmented<T: PartialEq + Copy + 'static, L: Clone + Into<SharedString>>(
    id: &'static str,
    items: &[(T, L)],
    on: T,
    cx: &App,
    choose: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Div {
    let items = items.iter().map(|(value, label)| {
        let label: SharedString = label.clone().into();
        (*value, label.clone(), label.into_any_element())
    });
    segments(id, items.collect(), on, space::S8 + space::S2, cx, choose)
}

/// Như [`segmented`], mỗi mục có tên để đọc và phần hiện ra riêng. `pad`: khoảng đệm hai bên mỗi mục.
pub fn segments<T: PartialEq + Copy + 'static>(
    id: &'static str,
    items: Vec<(T, impl Into<SharedString>, AnyElement)>,
    on: T,
    pad: f32,
    cx: &App,
    choose: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Div {
    let t = theme(cx);
    let choose = std::rc::Rc::new(choose);
    let items = items.into_iter().enumerate();
    div()
        .flex()
        .gap(px(space::S2))
        .p(px(space::S2))
        .rounded(px(radius::CONTROL))
        .bg(t.bg_sunken)
        .children(items.map(|(i, (value, label, shown))| {
            let (choose, active) = (choose.clone(), value == on);
            let ring = t.focus_ring();
            div()
                .id((id, i))
                .test_support()
                .role(Role::RadioButton)
                .aria_label(label.into())
                .aria_selected(active)
                .tab_index(0)
                .keep_focus()
                .h_row()
                .h(px(size::HIT_MIN))
                .px(px(pad))
                .rounded(px(radius::ROW))
                .text(text::LABEL)
                .text_color(t.text_secondary)
                .border_1()
                .border_color(gpui::transparent_black())
                .when(active, |d| {
                    d.bg(t.bg_raised)
                        .border_color(t.border_subtle)
                        .text_color(t.text_primary)
                        .medium()
                })
                .when(!active, |d| {
                    let hover = t.bg_hover;
                    d.hover(move |s| s.bg(hover))
                })
                .focus_visible(move |s| s.shadow(ring))
                .on_click(move |_, window, cx| choose(value, window, cx))
                .child(shown)
        }))
}

/// Chú thích khi rê chuột, kèm phím tắt.
pub struct Tip {
    label: SharedString,
    key: Option<String>,
}

impl Tip {
    pub fn build(
        label: impl Into<SharedString>,
        key: Option<&'static str>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let label = label.into();
        move |_, cx| {
            let tip = Self {
                label: label.clone(),
                key: key.map(crate::actions::key_label),
            };
            cx.new(|_| tip).into()
        }
    }
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        div()
            // Khung ngoài trong suốt để chú thích không dính con trỏ
            .pt(px(space::S4))
            .child(
                div()
                    .h_row()
                    .h(px(size::BUTTON - 2.0))
                    .px(px(space::S8))
                    .gap(px(space::S8))
                    .rounded(px(radius::CONTROL))
                    .bg(t.text_primary)
                    .text_color(t.bg_surface)
                    .font_family(crate::theme::tokens::font::UI)
                    .text(text::LABEL)
                    .child(self.label.clone())
                    .children(
                        self.key
                            .clone()
                            .map(|k| div().opacity(metrics::KEY_DIM).child(k)),
                    ),
            )
    }
}
