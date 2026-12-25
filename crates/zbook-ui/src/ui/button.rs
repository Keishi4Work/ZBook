use super::icon::icon;
use super::text::Tip;
use super::wood::rounded_face;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use gpui::{
    App, ClickEvent, ElementId, FocusHandle, Hsla, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, accesskit::Role, div,
    prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use std::rc::Rc;

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(Clone, Copy, Default, PartialEq)]
enum Kind {
    #[default]
    Plain,
    Primary,
    Ghost,
}

/// Nút chữ (`btn` trong zb.py).
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    kind: Kind,
    icon: Option<IconName>,
    key: Option<&'static str>,
    color: Option<Hsla>,
    height: f32,
    wide: bool,
    focus: Option<FocusHandle>,
    disabled: bool,
    on_click: Option<Handler>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: Kind::Plain,
            icon: None,
            key: None,
            color: None,
            height: size::BUTTON,
            wide: false,
            focus: None,
            disabled: false,
            on_click: None,
        }
    }

    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }

    pub fn ghost(mut self) -> Self {
        self.kind = Kind::Ghost;
        self
    }

    pub fn icon(mut self, name: IconName) -> Self {
        self.icon = Some(name);
        self
    }

    /// Phím tắt ghi trong nút.
    pub fn key(mut self, binding: &'static str) -> Self {
        self.key = Some(binding);
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = theme(cx);
        let ring = t.focus_ring();
        let (bg, hover, pressed, fg) = match self.kind {
            // Nút đặc: phủ thêm 12% và 22% màu chữ như `color-mix` trong CSS
            Kind::Primary => (
                t.accent,
                t.accent.blend(t.text_primary.opacity(0.12)),
                t.accent.blend(t.text_primary.opacity(0.22)),
                t.accent_on,
            ),
            Kind::Plain => (
                t.bg_raised,
                t.bg_raised.blend(t.bg_hover),
                t.bg_raised.blend(t.bg_pressed),
                t.text_primary,
            ),
            Kind::Ghost => (
                gpui::transparent_black(),
                t.bg_hover,
                t.bg_pressed,
                t.text_primary,
            ),
        };
        let fg = self.color.unwrap_or(fg);
        let pad = if self.kind == Kind::Ghost {
            space::S8
        } else {
            space::S12
        };
        let button = div()
            .id(self.id)
            .test_support()
            .role(Role::Button)
            .aria_label(self.label.clone())
            .h_row()
            .flex_none()
            .justify_center()
            .gap(px(space::S6))
            .h(px(self.height))
            .px(px(pad))
            .rounded(px(radius::CONTROL))
            .bg(rounded_face(bg, cx))
            .text(text::UI)
            .medium()
            .text_color(fg)
            .whitespace_nowrap()
            .when(self.wide, |d| d.w_full())
            .when(self.kind == Kind::Plain, |d| {
                d.border_1().border_color(t.border_control)
            })
            .when(self.disabled, |d| d.opacity(metrics::DISABLED))
            .when(!self.disabled, |d| {
                d.hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(pressed))
                    .focus_visible(move |s| s.shadow(ring))
            })
            .children(self.icon.map(|name| icon(name, size::ICON, fg)))
            .child(self.label)
            .children(self.key.map(|key| {
                div()
                    .opacity(metrics::KEY_DIM)
                    .text(text::SMALL)
                    .child(crate::actions::key_label(key))
            }));
        let button = match self.focus {
            Some(handle) => button.track_focus(&handle),
            None => button.tab_index(0),
        };
        button.when_some(self.on_click.filter(|_| !self.disabled), |d, handler| {
            d.on_click(move |event, window, cx| {
                cx.stop_propagation();
                handler(event, window, cx)
            })
        })
    }
}

/// Nút chỉ có icon (`ibtn`), luôn có nhãn và chú thích.
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: IconName,
    label: SharedString,
    key: Option<&'static str>,
    icon_size: f32,
    size: f32,
    on: bool,
    /// Trên thanh tiêu đề: màu nhạt hơn, bật thì không có nền.
    quiet: bool,
    pressed: bool,
    disabled: bool,
    tip: bool,
    on_click: Option<Handler>,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, icon: IconName, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            key: None,
            icon_size: size::ICON,
            size: size::BUTTON,
            on: false,
            quiet: false,
            pressed: false,
            disabled: false,
            tip: true,
            on_click: None,
        }
    }

    /// Cỡ 24 với icon 14.
    pub fn small(mut self) -> Self {
        self.size = size::HIT_MIN;
        self.icon_size = metrics::ICON_SM;
        self
    }

    pub fn icon_size(mut self, size: f32) -> Self {
        self.icon_size = size;
        self
    }

    pub fn key(mut self, binding: &'static str) -> Self {
        self.key = Some(binding);
        self
    }

    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn no_tip(mut self) -> Self {
        self.tip = false;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = theme(cx);
        let ring = t.focus_ring();
        let hover = t.bg_hover;
        let press = t.bg_pressed;
        let color = match (self.on, self.quiet) {
            (true, _) => t.accent,
            (false, true) => t.text_tertiary,
            (false, false) => t.text_secondary,
        };
        div()
            .id(self.id)
            .test_support()
            .role(Role::Button)
            .aria_label(self.label.clone())
            .tab_index(0)
            .h_row()
            .justify_center()
            .flex_none()
            .size(px(self.size))
            .rounded(px(if self.size < size::BUTTON {
                radius::ROW
            } else {
                radius::CONTROL
            }))
            .when(self.on && !self.quiet, |d| d.bg(t.accent_soft))
            .when(self.pressed, |d| d.bg(hover))
            .when(self.disabled, |d| d.opacity(metrics::DISABLED))
            .when(!self.disabled, |d| {
                d.hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(press))
                    .focus_visible(move |s| s.shadow(ring))
            })
            .child(icon(self.icon, self.icon_size, color))
            .when(self.tip, |d| d.tooltip(Tip::build(self.label, self.key)))
            .when_some(self.on_click.filter(|_| !self.disabled), |d, handler| {
                // Bấm nút không được tính là bấm vào hàng hay tab chứa nó
                d.on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |event, window, cx| {
                        cx.stop_propagation();
                        handler(event, window, cx)
                    })
            })
    }
}
