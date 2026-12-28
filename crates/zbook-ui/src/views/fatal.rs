//! Màn thay cho cả app khi không mở được kho: nói rõ chuyện gì, thay vì hiện một thư viện trống.

use crate::strings as s;
use crate::theme::tokens::{space, text};
use crate::theme::{StyledExt, ThemeMode, apply, metrics, theme};
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, SharedString, Styled, Window,
    WindowControlArea, div, px,
};

pub struct Fatal {
    why: SharedString,
    /// Đường dẫn file log.
    log: SharedString,
}

impl Fatal {
    /// Chưa đọc được cài đặt nào, nên theme theo hệ điều hành.
    pub fn new(why: &str, log: &str, window: &Window, cx: &mut Context<Self>) -> Self {
        apply(ThemeMode::default(), window.appearance(), cx);
        Self {
            why: why.to_owned().into(),
            log: log.to_owned().into(),
        }
    }
}

impl Render for Fatal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(space::S12))
            .p(px(space::S24))
            .bg(t.bg_surface)
            .text_color(t.text_primary)
            .window_control_area(WindowControlArea::Drag)
            .child(div().text(text::DIALOG_TITLE).child(s::CANNOT_START))
            .child(div().text(text::UI).child(s::CANNOT_START_HINT))
            .child(
                div()
                    .max_w(px(metrics::WELCOME_W))
                    .text(text::UI)
                    .text_color(t.danger)
                    .child(self.why.clone()),
            )
            .child(
                div()
                    .text(text::SMALL)
                    .text_color(t.text_secondary)
                    .child(s::log_at(&self.log)),
            )
    }
}
