//! Hai màn rỗng: chưa có project, và project chưa có tài liệu.

use crate::actions::{CreateProject, OpenProjectFolder};
use crate::model::Models;
use crate::model::drag::Source;
use crate::strings as s;
use crate::theme::tokens::{radius, space, text};
use crate::theme::{IconName, StyledExt, TextStep, metrics, theme};
use crate::ui::{Button, icon};
use gpui::{
    App, Context, FocusHandle, Focusable, IntoElement, ParentElement, Render, Styled, Window, div,
    px,
};

pub struct Welcome {
    models: Models,
    create: FocusHandle,
}

impl Focusable for Welcome {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.create.clone()
    }
}

impl Welcome {
    pub fn new(models: Models, cx: &mut Context<Self>) -> Self {
        cx.observe(&models.drag, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.library, |_, _, cx| cx.notify()).detach();
        Self {
            models,
            create: cx.focus_handle(),
        }
    }

    fn drop_zone(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let t = theme(cx);
        let files = match &self.models.drag.read(cx).active {
            Some(active) => match &active.source {
                Source::Files(paths) => Some(
                    paths
                        .iter()
                        .filter(|p| super::drag_layer::is_pdf(p))
                        .count(),
                ),
                _ => None,
            },
            None => None,
        };
        let zone = div()
            .v_stack()
            .items_center()
            .justify_center()
            .gap(px(space::S12))
            .h(px(metrics::WELCOME_DROP_H))
            .p(px(space::S16))
            .rounded(px(radius::CARD))
            .border_1()
            .border_dashed()
            .border_color(t.border_control)
            .text_color(t.text_secondary);
        match files {
            Some(n) => zone
                .border_color(t.accent)
                .bg(t.accent_soft)
                .text_color(t.text_primary)
                .child(icon(IconName::FolderPlus, metrics::ICON_LG, t.accent))
                .child(div().text(text::DIALOG_TITLE).child(s::DROP_CREATE))
                .child(
                    div()
                        .text_color(t.text_secondary)
                        .child(s::pdf_count(n)),
                ),
            None => zone
                .child(icon(
                    IconName::Upload,
                    metrics::ICON_LG,
                    t.text_secondary,
                ))
                .child(s::WELCOME_DROP),
        }
    }
}

impl Render for Welcome {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let lead = TextStep {
            weight: text::UI.weight,
            line: space::S24,
            ..text::DIALOG_TITLE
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
                    .gap(px(metrics::HOME_GAP_NEW))
                    .w(px(metrics::WELCOME_W))
                    .mt(px(-metrics::WELCOME_LIFT))
                    .child(
                        div()
                            .child(
                                div()
                                    .text(text::NOTE_H1)
                                    .mb(px(space::S8))
                                    .child(s::WELCOME_TITLE),
                            )
                            .child(
                                div()
                                    .text(lead)
                                    .text_color(t.text_secondary)
                                    .child(s::WELCOME_BODY),
                            ),
                    )
                    .child(self.drop_zone(cx))
                    .child(
                        div()
                            .flex()
                            .gap(px(space::S8))
                            .child(
                                Button::new("create-project", s::CREATE_PROJECT)
                                    .primary()
                                    .icon(IconName::Plus)
                                    .track_focus(&self.create)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.models.dispatch(CreateProject, window, cx)
                                    })),
                            )
                            .child(
                                Button::new("open-folder", s::OPEN_FOLDER)
                                    .icon(IconName::FolderOpen)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.models.dispatch(OpenProjectFolder, window, cx)
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .h_row()
                            .gap(px(space::S6))
                            .text(text::LABEL)
                            .text_color(t.text_tertiary)
                            .child(icon(
                                IconName::HardDrive,
                                metrics::ICON_SM,
                                t.text_tertiary,
                            ))
                            .child(s::LOCAL_ONLY),
                    ),
            )
    }
}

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
                .child(icon(
                    IconName::Library,
                    metrics::ICON_LG,
                    t.text_secondary,
                ))
                .child(div().text(title).child(s::empty_title(&name)))
                .child(
                    div()
                        .text_color(t.text_secondary)
                        .child(s::EMPTY_BODY),
                )
        )
}
