use crate::assets::{GRAIN_ACROSS, GRAIN_DOWN};
use crate::theme::{metrics, theme};
use gpui::{App, Div, IntoElement, ParentElement, Styled, StyledImage, div, img, px};

/// Vân gỗ nằm dưới nội dung của khung, chỉ có ở theme Gỗ. Phần tử cha phải là `relative`.
/// Ảnh chỉ kéo giãn dọc theo thớ, nên không nhòe khi đổi bề rộng.
pub fn grain(across: bool, cx: &App) -> Option<impl IntoElement + use<>> {
    theme(cx).grain.then(|| -> Div {
        let plank = if across {
            img(GRAIN_ACROSS).w_full().h(px(metrics::GRAIN_ACROSS_H))
        } else {
            img(GRAIN_DOWN).h_full().w(px(metrics::GRAIN_DOWN_W))
        };
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .child(plank.flex_none().object_fit(gpui::ObjectFit::Fill))
    })
}
