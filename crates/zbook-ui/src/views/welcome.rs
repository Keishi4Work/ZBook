//! Project chưa có tài liệu.

use crate::model::Models;
use crate::strings as s;
use crate::theme::tokens::{space, text};
use crate::theme::{IconName, StyledExt, TextStep, metrics, theme};
use crate::ui::icon;
use gpui::{App, IntoElement, ParentElement, Styled, div, px};

/// Project rỗng: chỗ thả nằm ở sidebar, giữa màn chỉ nói bước tiếp theo.
pub fn empty_project(models: &Models, cx: &App) -> impl IntoElement + use<> {
    let t = theme(cx);
    let name = models
        .library
        .read(cx)
        .current
        .as_ref()
        .map(|p| p.summary.name.clone())
        .unwrap_or_default();
    let title = TextStep {
        line: space::S24,
        ..text::NOTE_H3
    };
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(t.bg_surface)
        .text(text::UI)
        .child(
            div()
                .v_stack()
                .gap(px(space::S12))
                .w(px(metrics::EMPTY_W))
                .mt(px(-metrics::EMPTY_LIFT))
                .child(icon(IconName::Library, metrics::ICON_LG, t.text_secondary))
                .child(div().text(title).child(s::empty_title(&name)))
                .child(div().text_color(t.text_secondary).child(s::EMPTY_BODY)),
        )
}
