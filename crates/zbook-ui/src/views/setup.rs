//! Các bước cài đặt lần đầu ở trang chủ, và phần nhận dạng chữ dùng chung với Cài đặt.

use super::settings::{Section, hint};
use crate::ai::AiState;
use crate::model::Models;
use crate::service::OcrState;
use crate::strings as s;
use crate::theme::tokens::{font, radius, size, space, text};
use crate::theme::{IconName, StyledExt, ThemeMode, theme};
use crate::ui::{Button, Tone, icon, segmented, tag};
use gpui::{
    AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;

/// Nhãn trạng thái của phần nhận dạng chữ.
pub fn ocr_tag(models: &Models, cx: &App) -> Div {
    let (label, tone, sign) = match &models.setup.read(cx).ocr.state {
        OcrState::Checking => (s::OCR_CHECKING, Tone::Plain, None),
        OcrState::Ready => (s::OCR_READY, Tone::Good, Some(IconName::Check)),
        OcrState::Missing => (s::OCR_MISSING, Tone::Warn, None),
        OcrState::NoLanguage(_) => (s::OCR_PARTLY, Tone::Warn, None),
        OcrState::Broken(_) => (s::OCR_BROKEN, Tone::Bad, Some(IconName::CircleAlert)),
    };
    tag(label, tone, sign, cx)
}

/// Còn thiếu gì và cách cài. Rỗng khi đã đủ hoặc đang xem.
pub fn ocr_fix(models: &Models, cx: &App) -> Option<Div> {
    let setup = models.setup.read(cx);
    let problem: Option<SharedString> = match &setup.ocr.state {
        OcrState::Checking | OcrState::Ready => return None,
        OcrState::Missing => None,
        OcrState::NoLanguage(langs) => Some(s::ocr_needs(langs).into()),
        OcrState::Broken(why) => Some(why.clone()),
    };
    let how = if setup.ocr.install.is_some() {
        s::OCR_RUN
    } else {
        s::OCR_BY_HAND
    };
    let again = models.setup.clone();
    let again = Button::new("check-ocr", s::OCR_CHECK)
        .icon(IconName::RotateCw)
        .disabled(setup.is_checking())
        .on_click(move |_, _, cx| again.update(cx, |setup, cx| setup.check(cx)));
    let fix = div()
        .v_stack()
        .gap(px(space::S8))
        .children(problem.map(|why| div().child(why)))
        .child(hint(how, cx))
        .children(command(models, cx))
        .child(div().flex().child(again));
    Some(fix)
}

/// Lệnh cài và nút chép.
fn command(models: &Models, cx: &App) -> Option<Div> {
    let t = theme(cx);
    let setup = models.setup.read(cx);
    let command = setup.ocr.install.clone()?;
    let (label, sign) = match setup.copied {
        true => (s::COPIED, IconName::Check),
        false => (s::COPY, IconName::Copy),
    };
    let copy = models.setup.clone();
    let copy = Button::new("copy-install", label)
        .icon(sign)
        .on_click(move |_, _, cx| copy.update(cx, |setup, cx| setup.copy(cx)));
    Some(
        div()
            .h_row()
            .gap(px(space::S12))
            .py(px(space::S8))
            .pl(px(space::S12))
            .pr(px(space::S8))
            .rounded(px(radius::CONTROL))
            .bg(t.bg_sunken)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(font::CODE)
                    .text(text::LABEL)
                    .child(command),
            )
            .child(copy),
    )
}

/// Một bước: dấu xong hoặc icon, tên, nhãn, nút, và phần hướng dẫn bên dưới.
struct Step {
    id: &'static str,
    icon: IconName,
    done: bool,
    title: &'static str,
    why: &'static str,
    label: Option<Div>,
    act: Option<AnyElement>,
    more: Option<Div>,
}

impl Step {
    fn show(self, first: bool, cx: &App) -> AnyElement {
        let t = theme(cx);
        let (sign, ink) = match self.done {
            true => (IconName::CircleCheck, t.success),
            false => (self.icon, t.text_secondary),
        };
        div()
            .id(self.id)
            .test_support()
            .flex()
            .items_start()
            .gap(px(space::S12))
            .p(px(space::S12))
            .when(!first, |d| d.border_t_1().border_color(t.border_subtle))
            .child(
                div()
                    .h_row()
                    .h(px(text::UI.line))
                    .child(icon(sign, size::ICON, ink)),
            )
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
                            .child(div().medium().child(self.title))
                            .children(self.label),
                    )
                    .child(hint(self.why, cx))
                    .children(self.more.map(|more| more.mt(px(space::S6)))),
            )
            .children(self.act)
            .into_any_element()
    }
}

fn ocr(models: &Models, cx: &App) -> Step {
    let done = models.setup.read(cx).ocr_ready();
    Step {
        id: "setup-ocr",
        icon: IconName::ScanText,
        done,
        title: s::OCR_WHAT,
        why: if done { s::OCR_READY_HINT } else { s::OCR_WHY },
        label: Some(ocr_tag(models, cx)),
        act: None,
        more: ocr_fix(models, cx),
    }
}

/// `None` khi bản này không chạy được AI hoặc người dùng đã tắt AI.
fn ai(models: &Models, cx: &App) -> Option<Step> {
    let ai = models.ai.read(cx);
    ai.service()?;
    let info = ai.info();
    if matches!(info.state, AiState::Off | AiState::NoRuntime) {
        return None;
    }
    let done = !matches!(info.state, AiState::NoModel | AiState::Checking);
    let download = info.download().filter(|_| !done);
    let label = match download.filter(|d| d.is_running()) {
        Some(download) => Some(tag(
            s::loading_percent(download.percent()),
            Tone::Plain,
            None,
            cx,
        )),
        None => done.then(|| tag(s::AI_HAS_MODEL, Tone::Good, Some(IconName::Check), cx)),
    };
    let label_of = if download.is_some() {
        s::VIEW
    } else {
        s::AI_PICK
    };
    let go = models.clone();
    let act = Button::new("setup-ai-open", label_of)
        .on_click(move |_, window, cx| go.open_settings(Section::Ai, window, cx));
    Some(Step {
        id: "setup-ai",
        icon: IconName::Lightbulb,
        done,
        title: s::AI_WHAT,
        why: if done { s::AI_PRIVATE } else { s::AI_WHY },
        label,
        act: (!done).then(|| act.into_any_element()),
        more: None,
    })
}

fn look(models: &Models, cx: &App) -> Step {
    let modes = [
        (ThemeMode::Light, s::LIGHT),
        (ThemeMode::Dark, s::DARK),
        (ThemeMode::MonoSystem, s::MONO_BOTH),
        (ThemeMode::Wood, s::WOOD),
        (ThemeMode::System, s::follow_system()),
    ];
    let prefs = models.prefs.clone();
    let now = match prefs.read(cx).settings.theme {
        mode if mode.is_mono() => ThemeMode::MonoSystem,
        mode => mode,
    };
    let choose = segmented("setup-theme", &modes, now, cx, move |mode, _, cx| {
        prefs.update(cx, |p, cx| p.update_settings(cx, |s| s.theme = mode));
    });
    Step {
        id: "setup-look",
        icon: IconName::Palette,
        done: false,
        title: s::LOOK,
        why: s::LOOK_WHY,
        label: None,
        act: Some(choose.flex_none().into_any_element()),
        more: None,
    }
}

fn list(steps: Vec<Step>, cx: &App) -> Div {
    let t = theme(cx);
    div()
        .v_stack()
        .rounded(px(radius::CARD))
        .border_1()
        .border_color(t.border_subtle)
        .bg(t.bg_surface)
        .children(
            steps
                .into_iter()
                .enumerate()
                .map(|(i, step)| step.show(i == 0, cx)),
        )
}

/// Mọi bước, cho lần mở app đầu tiên.
pub fn all(models: &Models, cx: &App) -> Div {
    let steps = std::iter::once(ocr(models, cx))
        .chain(ai(models, cx))
        .chain([look(models, cx)]);
    list(steps.collect(), cx)
}

/// Các bước còn thiếu, khi đã có project. `None` khi đủ hết.
pub fn left(models: &Models, cx: &App) -> Option<Div> {
    let steps: Vec<_> = (models.setup.read(cx).ocr_missing())
        .then(|| ocr(models, cx))
        .into_iter()
        .chain(ai(models, cx).filter(|step| !step.done))
        .collect();
    (!steps.is_empty()).then(|| list(steps, cx))
}
