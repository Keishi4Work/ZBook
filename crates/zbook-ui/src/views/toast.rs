use crate::theme::tokens::{motion, radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, still, theme};
use crate::ui::{Button, IconButton, icon, menu::float};
use crate::{model::Models, strings as s};
use gpui::{
    Action, Animation, AnimationExt, AnyElement, Context, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Task, Window,
    accesskit::Role, div, px,
};
use gpui_kit::TestSupportExt;
use std::time::Duration;

/// Một thông báo ở đáy cửa sổ. Thông báo mới thay cái cũ.
pub struct Toast {
    pub text: SharedString,
    pub error: bool,
    pub action: Option<(SharedString, Box<dyn Action>)>,
}

impl Toast {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            error: false,
            action: None,
        }
    }

    pub fn error(text: impl Into<SharedString>) -> Self {
        Self {
            error: true,
            ..Self::new(text)
        }
    }

    pub fn action(mut self, label: impl Into<SharedString>, action: impl Action) -> Self {
        self.action = Some((label.into(), Box::new(action)));
        self
    }
}

pub struct ToastView {
    models: Models,
    pub toast: Option<Toast>,
    /// Đếm để chuyển động chạy lại với mỗi thông báo.
    serial: usize,
    timer: Option<Task<()>>,
}

impl ToastView {
    pub fn new(models: Models) -> Self {
        Self {
            models,
            toast: None,
            serial: 0,
            timer: None,
        }
    }

    pub fn show(&mut self, toast: Toast, cx: &mut Context<Self>) {
        self.toast = Some(toast);
        self.serial += 1;
        self.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(metrics::TOAST_MS))
                .await;
            this.update(cx, |this, cx| this.dismiss(cx)).ok();
        }));
        cx.notify();
    }

    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.timer = None;
        if self.toast.take().is_some() {
            cx.notify();
        }
    }
}

impl Render for ToastView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(toast) = &self.toast else {
            return div().into_any_element();
        };
        let t = theme(cx);
        let (name, color) = if toast.error {
            (IconName::CircleAlert, t.danger)
        } else {
            (IconName::Check, t.success)
        };
        let trailing: AnyElement = match &toast.action {
            Some((label, action)) => {
                let action = action.boxed_clone();
                let models = self.models.clone();
                Button::new("toast-action", label.clone())
                    .ghost()
                    .color(t.accent)
                    .on_click(move |_, window, cx| {
                        models.root.dispatch_action(&*action, window, cx)
                    })
                    .into_any_element()
            }
            None => IconButton::new("toast-close", IconName::X, s::CLOSE)
                .small()
                .no_tip()
                .on_click(cx.listener(|this, _, _, cx| this.dismiss(cx)))
                .into_any_element(),
        };
        let body = float(cx)
            .id("toast")
            .test_support()
            .role(Role::Status)
            .aria_label(toast.text.clone())
            .occlude()
            .h_row()
            .gap(px(space::S8 + space::S2))
            .min_h(px(size::TITLEBAR))
            .py(px(space::S4))
            .pl(px(space::S12))
            .pr(px(space::S6))
            .rounded(px(radius::CARD))
            .text(text::UI)
            .child(icon(name, size::ICON, color))
            .child(div().min_w_0().child(toast.text.clone()))
            .child(trailing);
        if still(cx) {
            return body.into_any_element();
        }
        body.with_animation(
            ("toast-in", self.serial),
            Animation::new(Duration::from_millis(motion::MOVE.ms))
                .with_easing(|x| crate::theme::tween::ease(motion::MOVE.curve, x)),
            |body, t| body.opacity(t).mt(px((1.0 - t) * space::S8)),
        )
        .into_any_element()
    }
}
