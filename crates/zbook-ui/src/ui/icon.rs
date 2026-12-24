use crate::assets::icon_path;
use crate::service::ItemId;
use crate::theme::{IconName, still, theme};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Hsla, IntoElement, ParentElement, Styled, Svg,
    Transformation, div, percentage, px, svg,
};
use std::time::Duration;
use zbook_core::workspace::TabKind;

pub fn icon(name: IconName, size: f32, color: Hsla) -> Svg {
    svg()
        .path(icon_path(name, size))
        .size(px(size))
        .flex_none()
        .text_color(color)
}

/// Icon theo loại file, luôn cùng màu ở mọi nơi.
pub fn kind_icon(kind: impl Into<TabKind>, size: f32, cx: &App) -> Svg {
    let colors = theme(cx);
    match kind.into() {
        TabKind::Pdf(_) => icon(IconName::FileText, size, colors.kind_pdf),
        TabKind::Note(_) => icon(IconName::NotebookPen, size, colors.kind_note),
        TabKind::Progress => icon(IconName::Gauge, size, colors.text_secondary),
    }
}

/// Màu theo loại, không cần có file thật: thẻ kéo từ hệ điều hành, danh sách sắp thêm.
pub fn pdf_icon(size: f32, cx: &App) -> Svg {
    icon(IconName::FileText, size, theme(cx).kind_pdf)
}

pub fn item_icon(item: ItemId, size: f32, cx: &App) -> Svg {
    kind_icon(item, size, cx)
}

pub fn spinner(id: &'static str, size: f32, color: Hsla, cx: &App) -> AnyElement {
    let svg = icon(IconName::LoaderCircle, size, color);
    if still(cx) {
        return svg.into_any_element();
    }
    div()
        .flex_none()
        .child(svg.with_animation(
            id,
            Animation::new(Duration::from_secs(1)).repeat(),
            |svg, t| svg.with_transformation(Transformation::rotate(percentage(t))),
        ))
        .into_any_element()
}
