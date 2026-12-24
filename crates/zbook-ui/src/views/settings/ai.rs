use super::{SettingsView, hint, part};
use crate::ai::{AiInfo, AiState};
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::{Button, Tone, icon, spinner, switch, tag};
use gpui::{
    AnyElement, App, Context, Div, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder, px,
};
use zbook_ai::model::{ModelProfile, models};

impl SettingsView {
    pub(super) fn ai(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let info = self.models.ai.read(cx).info().clone();
        let mut parts = vec![self.ai_switch(&info, cx).into_any_element()];
        match info.state {
            AiState::Off => {}
            AiState::NoRuntime => parts.push(hint(s::NO_RUNTIME, cx).into_any_element()),
            _ => parts.push(self.model(&info, cx).into_any_element()),
        }
        let quiet = theme(cx).text_secondary;
        parts.push(
            div()
                .h_row()
                .gap(px(space::S8))
                .child(icon(IconName::CloudOff, metrics::ICON_SM, quiet))
                .child(hint(s::AI_PRIVATE, cx))
                .into_any_element(),
        );
        parts
    }

    fn ai_switch(&self, info: &AiInfo, cx: &Context<Self>) -> Div {
        let model = self.models.ai.clone();
        div()
            .h_row()
            .gap(px(space::S16))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_stack()
                    .gap(px(space::S2))
                    .child(div().medium().child(s::USE_AI))
                    .child(hint(s::USE_AI_HINT, cx)),
            )
            .child(switch(
                "use-ai",
                s::USE_AI,
                info.state != AiState::Off,
                cx,
                move |on, _, cx| model.update(cx, |ai, cx| ai.set_enabled(on, cx)),
            ))
    }

    fn model(&self, info: &AiInfo, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let checking = info.state == AiState::Checking;
        let used = |m: &ModelProfile| info.model.as_ref().is_some_and(|file| file.name == m.name);
        let rows = models().iter().enumerate().map(|(i, m)| {
            let row = if used(m) {
                self.used(m, info, cx)
            } else {
                spare(i, m, info.model.is_none(), cx)
            };
            row.when(i > 0, |d| d.border_t_1().border_color(t.border_subtle))
        });
        let pick = Button::new("pick-model", s::OWN_MODEL)
            .ghost()
            .icon(IconName::FolderOpen)
            .disabled(checking)
            .on_click(cx.listener(|this, _, _, cx| {
                this.models.ai.update(cx, |ai, cx| ai.pick_model(cx));
            }));
        let problem = self.models.ai.read(cx).problem().cloned();
        part(match info.model {
            Some(_) => s::MODEL,
            None => s::FIRST_MODEL,
        })
        .when(info.model.is_none(), |d| d.child(hint(s::MODEL_HINT, cx)))
        .child(
            div()
                .v_stack()
                .rounded(px(radius::CARD))
                .border_1()
                .border_color(t.border_subtle)
                .overflow_hidden()
                .children(rows),
        )
        .children(checking.then(|| waiting(s::CHECKING_MODEL, cx)))
        .children(problem.map(|why| refused(why, cx)))
        // Chữ của nút thẳng hàng với các dòng trên
        .child(div().flex().ml(px(-space::S8)).child(pick))
    }

    fn used(&self, m: &ModelProfile, info: &AiInfo, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let slow = info.speed.why_slow();
        let failed = info.state == AiState::Failed;
        let (label, tone, sign) = match info.state {
            AiState::Failed => (s::AI_IS_DOWN, Tone::Bad, IconName::CircleAlert),
            _ if slow.is_some() => (s::SLOW, Tone::Warn, IconName::Gauge),
            _ => (s::IN_USE, Tone::Good, IconName::Check),
        };
        let now = slow.unwrap_or(match info.state {
            AiState::Failed => s::MODEL_FAILED,
            AiState::Starting => s::MODEL_STARTING,
            AiState::Ready => s::MODEL_UP,
            AiState::Busy => s::MODEL_BUSY,
            _ => s::MODEL_IDLE,
        });
        let place = info.model.as_ref().map(|file| {
            hint(SharedString::from(file.path.display().to_string()), cx)
                .w_full()
                .truncate()
        });
        let retry = Button::new("retry-ai", s::RETRY)
            .icon(IconName::RotateCw)
            .on_click(cx.listener(|this, _, _, cx| {
                this.models.ai.update(cx, |ai, cx| ai.retry(cx));
            }));
        row(t.accent)
            .bg(t.accent_soft)
            .child(
                about(m, Some(tag(label, tone, Some(sign), cx)))
                    .child(hint(now, cx))
                    .children(place),
            )
            .when(info.state == AiState::Starting, |d| {
                d.child(spinner("model-starting", size::ICON, t.accent, cx))
            })
            .when(failed, |d| d.child(retry))
    }
}

/// Model đã kiểm thử mà chưa dùng: tên file để tìm trên máy, và trang để tự tải.
fn spare(i: usize, m: &'static ModelProfile, first: bool, cx: &App) -> Div {
    let suggested = (m.default && first).then(|| tag(s::SUGGESTED, Tone::Plain, None, cx));
    let page = Button::new(("model-page", i), s::DOWNLOAD_PAGE)
        .icon(IconName::ExternalLink)
        .on_click(|_, _, cx| cx.open_url(&m.page));
    row(theme(cx).text_secondary)
        .child(about(m, suggested).child(hint(m.file.as_str(), cx).w_full().truncate()))
        .child(page)
}

fn row(ink: gpui::Hsla) -> Div {
    div()
        .h_row()
        .gap(px(space::S12))
        .p(px(space::S12))
        .child(icon(IconName::Cpu, size::ICON, ink))
}

fn about(m: &ModelProfile, badge: Option<Div>) -> Div {
    div().flex_1().min_w_0().v_stack().gap(px(space::S4)).child(
        div()
            .h_row()
            .gap(px(space::S8))
            .child(div().semibold().child(SharedString::from(m.name.clone())))
            .children(badge),
    )
}

fn waiting(line: &'static str, cx: &App) -> Div {
    let quiet = theme(cx).text_secondary;
    div()
        .h_row()
        .gap(px(space::S8))
        .child(spinner("checking-model", size::ICON, quiet, cx))
        .child(hint(line, cx))
}

fn refused(why: SharedString, cx: &App) -> Div {
    let t = theme(cx);
    div()
        .p(px(space::S12))
        .rounded(px(radius::CONTROL))
        .bg(t.danger_soft)
        .text(text::LABEL)
        .text_color(t.danger)
        .child(why)
}
