//! Thanh dưới của pane PDF: đã đọc, nhận dạng chữ, số trang, zoom (06 mục 5).

use super::PdfView;
use crate::actions::keys;
use crate::service::DocStatus;
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::{IconButton, Tip, icon, ring};
use crate::views::progress::read_button;
use gpui::{
    Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, accesskit::Role, div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;

pub struct Status {
    body: Entity<PdfView>,
}

impl Status {
    pub fn new(body: Entity<PdfView>, cx: &mut Context<Self>) -> Self {
        cx.observe(&body, |_, _, cx| cx.notify()).detach();
        Self { body }
    }
}

impl Render for Status {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let body = self.body.read(cx);
        let compact = body.width(cx) < metrics::PANE_COMPACT;
        let (page, total) = (body.page(), body.page_count());
        let item = body.item(cx);
        let read = item.map(|pdf| read_button(&body.models, pdf, page, compact, cx));
        let ocr = item.and_then(|p| match p.status {
            DocStatus::Ocr { done, total } => Some((done, total)),
            _ => None,
        });
        let button =
            |id: &'static str, name, label, act: fn(&mut PdfView, &mut Context<PdfView>)| {
                let view = self.body.clone();
                IconButton::new(id, name, label)
                    .small()
                    .on_click(move |_, _, cx| view.update(cx, act))
            };
        let ask = (body.models.ai.read(cx).shown()).then(|| {
            let (on, hover, view) = (body.asking_typed(), t.bg_hover, self.body.clone());
            let ink = if on { t.accent } else { t.text_tertiary };
            div()
                .id("ask-typed")
                .test_support()
                .role(Role::Button)
                .aria_label(s::ASK)
                .h_row()
                .gap(px(metrics::GAP_TIGHT))
                .h(px(size::HIT_MIN))
                .px(px(space::S6))
                .rounded(px(radius::CONTROL))
                .when(on, |d| d.bg(t.accent_soft).text_color(ink))
                .hover(move |d| d.bg(hover))
                .tooltip(Tip::build(s::CMD_ASK, Some(keys::ASK)))
                .on_click(move |_, window, cx| view.update(cx, |v, cx| v.toggle_typed(window, cx)))
                .child(icon(IconName::MessagesSquare, size::ICON, ink))
                .when(!compact, |d| d.child(s::ASK))
        });
        let group = || div().h_row().gap(px(space::S2));
        div()
            .id("pdf-status")
            .size_full()
            .h_row()
            .text(text::SMALL)
            .tabular()
            .text_color(t.text_tertiary)
            .px(px(space::S6))
            .when(total > 0, |bar| {
                bar.child(
                    group()
                        .flex_1()
                        .children(read)
                        .children(ask)
                        .children(ocr.map(|(done, total)| {
                            div()
                                .h_row()
                                .gap(px(metrics::GAP_TIGHT))
                                .child(ring(
                                    done as f32 / total.max(1) as f32,
                                    metrics::ICON_SM,
                                    cx,
                                ))
                                .when(!compact, |d| d.child(s::ocr(done, total)))
                        })),
                )
                .child(
                    group()
                        .child(button(
                            "prev",
                            IconName::ChevronLeft,
                            s::PREV_PAGE,
                            |v, cx| v.turn(-1, cx),
                        ))
                        .child(format!("{} / {}", page.0 + 1, total))
                        .child(button(
                            "next",
                            IconName::ChevronRight,
                            s::NEXT_PAGE,
                            |v, cx| v.turn(1, cx),
                        )),
                )
                .child(
                    group()
                        .flex_1()
                        .justify_end()
                        .child(button(
                            "zoom-out",
                            IconName::ZoomOut,
                            s::ZOOM_OUT,
                            |v, cx| v.step_zoom(false, cx),
                        ))
                        .child(format!("{}%", (body.zoom(cx) * 100.0).round()))
                        .child(button("zoom-in", IconName::ZoomIn, s::ZOOM_IN, |v, cx| {
                            v.step_zoom(true, cx)
                        })),
                )
            })
    }
}
