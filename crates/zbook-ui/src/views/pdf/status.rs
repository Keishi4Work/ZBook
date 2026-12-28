//! Thanh dưới của pane PDF: đã đọc, nhận dạng chữ, số trang, zoom (06 mục 5).

use super::PdfView;
use crate::actions::{Cancel, OpenJobs, keys};
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, inset, metrics, theme};
use crate::ui::{IconButton, Tip, icon, ring};
use crate::views::jobs::{Strip, strip};
use crate::views::progress::read_button;
use gpui::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, accesskit::Role, div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use gpui_kit::component::Sizable;
use gpui_kit::component::input::Input;

pub struct Status {
    body: Entity<PdfView>,
}

impl Status {
    pub fn new(body: Entity<PdfView>, cx: &mut Context<Self>) -> Self {
        cx.observe(&body, |_, _, cx| cx.notify()).detach();
        Self { body }
    }
}

impl Status {
    /// Số trang, nhấn vào thì thành ô nhập.
    fn number(&self, cx: &Context<Self>) -> AnyElement {
        let t = theme(cx);
        let body = self.body.read(cx);
        let total = body.page_count();
        let Some(open) = body.page_input() else {
            let (view, hover) = (self.body.clone(), t.bg_hover);
            return div()
                .id("page-number")
                .test_support()
                .role(Role::Button)
                .aria_label(s::GO_TO_PAGE)
                .h_row()
                .h(px(size::HIT_MIN))
                .px(px(space::S4))
                .rounded(px(radius::CONTROL))
                .cursor_pointer()
                .hover(move |d| d.bg(hover))
                .tooltip(Tip::build(s::GO_TO_PAGE, Some(keys::GO_TO_PAGE)))
                .on_click(move |_, window, cx| view.update(cx, |v, cx| v.ask_page(window, cx)))
                .child(format!("{} / {total}", body.page().display()))
                .into_any_element();
        };
        let view = self.body.clone();
        div()
            .h_row()
            .gap(px(space::S4))
            .pr(px(space::S4))
            .on_action(move |_: &Cancel, window, cx| {
                view.update(cx, |v, cx| v.close_page_input(window, cx))
            })
            .child(
                div()
                    .h_row()
                    .w(px(metrics::PAGE_BOX_W))
                    .h(px(metrics::PAGE_BOX_H))
                    .px(px(space::S2))
                    .rounded(px(radius::CONTROL))
                    .bg(t.bg_surface)
                    .text_color(t.text_primary)
                    .shadow(inset(t.accent, metrics::FOCUS_LINE))
                    .child(
                        Input::new(&open.input)
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false)
                            .aria_label(s::GO_TO_PAGE)
                            .xsmall()
                            .px_0()
                            .text(text::SMALL)
                            .text_center(),
                    ),
            )
            .child(format!("/ {total}"))
            .into_any_element()
    }
}

impl Render for Status {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let body = self.body.read(cx);
        let compact = body.pane_width(cx) < metrics::PANE_COMPACT;
        let (page, total) = (body.page(), body.page_count());
        let item = body.item(cx);
        let read = item.map(|pdf| read_button(&body.models, pdf, page, compact, cx));
        let doc = body.doc;
        let jobs = &body.models.library.read(cx).jobs;
        let ocr = item.and_then(|p| strip(p, jobs)).map(|strip| {
            let (sign, label, ink) = match strip {
                Strip::Ring(part, label) => {
                    let ring = ring(part, metrics::ICON_SM, cx).into_any_element();
                    (Some(ring), label, t.text_tertiary)
                }
                Strip::Sign(name, label) => {
                    let sign = icon(name, metrics::ICON_SM, t.text_tertiary);
                    (Some(sign.into_any_element()), label, t.text_tertiary)
                }
                Strip::Failed(label) => {
                    let sign = icon(IconName::TriangleAlert, metrics::ICON_SM, t.warning);
                    (Some(sign.into_any_element()), label, t.warning)
                }
                Strip::Plain(label) => (None, label.to_owned(), t.text_tertiary),
            };
            let failed = (ink == t.warning).then_some(doc);
            let (hover, models) = (t.bg_hover, body.models.clone());
            div()
                .id("ocr-status")
                .test_support()
                .role(Role::Button)
                .aria_label(label.clone())
                .h_row()
                .gap(px(metrics::GAP_TIGHT))
                .h(px(size::HIT_MIN))
                .px(px(space::S6))
                .rounded(px(radius::CONTROL))
                .text_color(ink)
                .hover(move |d| d.bg(hover))
                .when(compact, |d| d.tooltip(Tip::build(label.clone(), None)))
                .on_click(move |event, window, cx| {
                    let left = Some(f32::from(event.position().x) - space::S24);
                    models.dispatch(OpenJobs { failed, left }, window, cx)
                })
                .map(|d| match sign {
                    Some(sign) => d.child(sign).when(!compact, |d| d.child(label)),
                    None => d.child(label),
                })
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
        let listen = body.listen_button(&self.body, compact, cx);
        let outline = {
            let view = self.body.clone();
            IconButton::new("outline", IconName::List, s::OUTLINE)
                .small()
                .key(keys::OUTLINE)
                .on(body.shows_outline(cx))
                .on_click(move |_, window, cx| {
                    view.update(cx, |v, cx| v.toggle_outline(window, cx))
                })
        };
        let hand =
            button("hand", IconName::Hand, s::HAND, |v, cx| v.toggle_hand(cx)).on(body.has_hand());
        let number = self.number(cx);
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
                        .child(outline)
                        .children(read)
                        .children(ask)
                        .children(listen)
                        .children(ocr),
                )
                .child(
                    group()
                        .child(button(
                            "prev",
                            IconName::ChevronLeft,
                            s::PREV_PAGE,
                            |v, cx| v.turn(-1, cx),
                        ))
                        .child(number)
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
                        .child(hand)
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
