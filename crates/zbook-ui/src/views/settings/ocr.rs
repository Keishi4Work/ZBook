use super::{SettingsView, hint};
use crate::actions::PauseOcr;
use crate::strings as s;
use crate::theme::tokens::{radius, space};
use crate::theme::{IconName, StyledExt, theme};
use crate::ui::{Button, switch};
use crate::views::setup;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, div, px};

impl SettingsView {
    pub(super) fn ocr(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        vec![
            self.tesseract(cx).into_any_element(),
            self.ocr_switch(cx).into_any_element(),
        ]
    }

    /// Đã cài đủ chưa, và cách cài phần còn thiếu.
    fn tesseract(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let setup = self.models.setup.read(cx);
        let ready = setup.ocr_ready();
        let why = if ready { s::OCR_READY_HINT } else { s::OCR_WHY };
        let again = Button::new("check-ocr", s::OCR_CHECK)
            .icon(IconName::RotateCw)
            .disabled(setup.is_checking())
            .on_click(cx.listener(|this, _, _, cx| {
                this.models.setup.update(cx, |setup, cx| setup.check(cx))
            }));
        let head = div()
            .flex()
            .items_start()
            .gap(px(space::S16))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_stack()
                    .gap(px(space::S2))
                    .child(
                        div()
                            .h_row()
                            .gap(px(space::S8))
                            .child(div().medium().child("Tesseract"))
                            .child(setup::ocr_tag(&self.models, cx)),
                    )
                    .child(hint(why, cx)),
            )
            .children(ready.then_some(again));
        div()
            .v_stack()
            .gap(px(space::S12))
            .p(px(space::S12))
            .rounded(px(radius::CARD))
            .border_1()
            .border_color(t.border_subtle)
            .child(head)
            .children(setup::ocr_fix(&self.models, cx))
    }

    fn ocr_switch(&self, cx: &Context<Self>) -> Div {
        let models = self.models.clone();
        let paused = models.library.read(cx).jobs.paused;
        div()
            .h_row()
            .gap(px(space::S16))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_stack()
                    .gap(px(space::S2))
                    .child(div().medium().child(s::OCR_AUTO))
                    .child(hint(s::OCR_AUTO_HINT, cx)),
            )
            .child(switch(
                "auto-ocr",
                s::OCR_AUTO,
                !paused,
                cx,
                move |on, window, cx| models.dispatch(PauseOcr(!on), window, cx),
            ))
    }
}
