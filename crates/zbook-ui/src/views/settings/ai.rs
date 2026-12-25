use super::{SettingsView, hint, part};
use crate::ai::{AiInfo, AiState, Download, Loading};
use crate::model::ai::Ai;
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::{Button, IconButton, Tone, icon, progress, spinner, switch, tag};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, IntoElement, ParentElement, SharedString, Styled,
    Window, div, prelude::FluentBuilder, px,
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
            } else if let Some(download) = info.downloads.iter().find(|d| d.id == m.id) {
                self.loading(i, m, download, cx)
            } else if info.ready.contains(&m.id) {
                self.ready(i, m, cx)
            } else {
                self.spare(i, m, info.model.is_none(), cx)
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

    /// Model đã kiểm thử mà chưa có trên máy.
    fn spare(&self, i: usize, m: &'static ModelProfile, first: bool, cx: &Context<Self>) -> Div {
        let suggested = (m.default && first).then(|| tag(s::SUGGESTED, Tone::Plain, None, cx));
        let page = IconButton::new(("model-page", i), IconName::ExternalLink, s::DOWNLOAD_PAGE)
            .on_click(|_, _, cx| cx.open_url(&m.page));
        let get = Button::new(("get-model", i), s::get_model(m.size)).icon(IconName::Download);
        let get = if m.default && first {
            get.primary()
        } else {
            get
        };
        row(theme(cx).text_secondary)
            .child(about(m, suggested).child(hint(s::vram(m.vram_gb), cx)))
            .child(page)
            .child(get.on_click(self.ask(|ai, cx| ai.download(&m.id, cx))))
    }

    fn ready(&self, i: usize, m: &'static ModelProfile, cx: &Context<Self>) -> Div {
        let switch = Button::new(("use-model", i), s::USE_THIS_MODEL)
            .on_click(self.ask(|ai, cx| ai.switch_model(&m.id, cx)));
        row(theme(cx).text_secondary)
            .child(about(m, None).child(hint(s::HAS_FILE, cx)))
            .child(switch)
    }

    fn loading(
        &self,
        i: usize,
        m: &'static ModelProfile,
        download: &Download,
        cx: &Context<Self>,
    ) -> Div {
        let quiet = theme(cx).text_secondary;
        let badge = match &download.state {
            Loading::Running { .. } => {
                let percent = s::loading_percent(download.percent());
                Some(tag(percent, Tone::Plain, None, cx))
            }
            Loading::Offline => Some(tag(s::OFFLINE, Tone::Warn, Some(IconName::WifiOff), cx)),
            Loading::Damaged => {
                let sign = Some(IconName::CircleAlert);
                Some(tag(s::DAMAGED, Tone::Bad, sign, cx))
            }
            Loading::NoSpace { .. } => {
                Some(tag(s::NO_SPACE, Tone::Bad, Some(IconName::HardDrive), cx))
            }
            Loading::Unwritable(_) | Loading::Failed(_) => {
                let sign = Some(IconName::CircleAlert);
                Some(tag(s::NOT_LOADED, Tone::Bad, sign, cx))
            }
            Loading::Paused | Loading::Checking => None,
        };
        let go_on = |label| {
            Button::new(("get-model", i), label).on_click(self.ask(|ai, cx| ai.download(&m.id, cx)))
        };
        // Bỏ là mất phần đã tải: chỉ hiện khi đã dừng, và không nằm đúng chỗ nút dừng vừa bấm
        let give_up = IconButton::new(("drop-model", i), IconName::X, s::DROP_DOWNLOAD)
            .on_click(self.ask(|ai, cx| ai.drop_download(&m.id, cx)));
        let act = div().h_row().flex_none().gap(px(space::S4));
        let act = match &download.state {
            Loading::Running { .. } | Loading::Offline => act.child(
                IconButton::new(("pause-model", i), IconName::Pause, s::PAUSE_DOWNLOAD)
                    .on_click(self.ask(|ai, cx| ai.pause_download(cx))),
            ),
            Loading::Checking => act.child(spinner("verifying-model", size::ICON, quiet, cx)),
            Loading::Paused => act
                .child(give_up)
                .child(go_on(s::RESUME_DOWNLOAD).icon(IconName::Play)),
            Loading::Damaged => act
                .child(give_up)
                .child(go_on(s::RELOAD).icon(IconName::RotateCw)),
            Loading::NoSpace { .. } | Loading::Unwritable(_) | Loading::Failed(_) => act
                .child(give_up)
                .child(go_on(s::RETRY).icon(IconName::RotateCw)),
        };
        let elsewhere = download.needs_folder().then(|| {
            Button::new(("move-model", i), s::OTHER_DRIVE)
                .icon(IconName::FolderOpen)
                .on_click(self.ask(|ai, cx| ai.download_elsewhere(&m.id, cx)))
        });
        row(quiet)
            .child(
                about(m, badge)
                    .child(hint(s::download(download), cx))
                    .when(download.got > 0, |d| d.child(progress(download.part(), cx)))
                    .children(elsewhere.map(|button| div().flex().child(button))),
            )
            .child(act)
    }

    /// Nút gọi một việc của [`Ai`].
    fn ask(
        &self,
        act: impl Fn(&mut Ai, &mut Context<Ai>) + 'static,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let ai = self.models.ai.clone();
        move |_, _, cx| ai.update(cx, |ai, cx| act(ai, cx))
    }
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
