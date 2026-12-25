use super::icon::icon;
use crate::theme::tokens::radius;
use crate::theme::{IconName, StyledExt, inset, metrics, theme};
use gpui::{App, Div, ParentElement, Styled, div, prelude::FluentBuilder, px};

/// Hình ô chọn. Nơi dùng tự gắn vai trò và cú bấm.
pub fn check_box(on: bool, cx: &App) -> Div {
    let t = theme(cx);
    div()
        .flex_none()
        .h_row()
        .justify_center()
        .size(px(metrics::CHECK))
        .rounded(px(radius::ROW))
        .map(|d| {
            if on {
                d.bg(t.accent)
                    .child(icon(IconName::Check, metrics::ICON_XS, t.accent_on))
            } else {
                d.shadow(inset(t.border_control, metrics::HAIRLINE))
            }
        })
}
