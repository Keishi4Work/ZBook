//! Các nút trạng thái ở chân sidebar: AI, nhận dạng chữ, giọng đọc đã dùng được chưa. Bấm thì mở đúng mục Cài đặt.

use super::settings::Section;
use crate::ai::{AiInfo, AiState};
use crate::listen::{Kit, VoiceInfo, VoiceState};
use crate::model::Models;
use crate::service::OcrState;
use crate::strings as s;
use crate::theme::tokens::{radius, size, space};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::{Tip, icon, ring, spinner};
use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, accesskit::Role, div, px,
};
use gpui_kit::TestSupportExt;

/// Mỗi mức một hình khác nhau, không chỉ khác màu: theme Đơn sắc không có màu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    Ready,
    /// Đang tự làm, chờ là xong.
    Busy,
    /// Đang tải, 0 đến 1.
    Part(f32),
    /// Cần người dùng cài thêm.
    Missing,
    /// Hỏng.
    Broken,
}

#[derive(Debug, PartialEq)]
pub struct Light {
    pub section: Section,
    pub sign: Sign,
    pub state: SharedString,
}

impl Light {
    fn new(section: Section, sign: Sign, state: impl Into<SharedString>) -> Self {
        Self {
            section,
            sign,
            state: state.into(),
        }
    }

    fn id(&self) -> &'static str {
        match self.section {
            Section::Ai => "light-ai",
            Section::Ocr => "light-ocr",
            Section::Voice => "light-voice",
            Section::Look => "light-look",
        }
    }

    fn label(&self) -> &'static str {
        match self.section {
            Section::Ai => s::LIGHT_AI,
            Section::Ocr => s::LIGHT_OCR,
            Section::Voice => s::LIGHT_VOICE,
            Section::Look => s::LOOK,
        }
    }
}

/// `None` khi người dùng đã tắt AI: lúc đó không nút AI nào hiện.
pub fn ai(info: &AiInfo) -> Option<Light> {
    let (sign, state) = match info.state {
        AiState::Off => return None,
        AiState::NoRuntime => (Sign::Broken, s::LIGHT_AI_NO_RUNTIME),
        AiState::NoModel => match info.download() {
            Some(download) if download.is_running() => {
                let state = s::light_loading(download.percent());
                return Some(Light::new(Section::Ai, Sign::Part(download.part()), state));
            }
            Some(_) => (Sign::Missing, s::LIGHT_AI_PARTLY),
            None => (Sign::Missing, s::LIGHT_AI_NONE),
        },
        AiState::Checking => (Sign::Busy, s::LIGHT_AI_CHECKING),
        AiState::Starting => (Sign::Busy, s::LIGHT_AI_STARTING),
        AiState::Failed => (Sign::Broken, s::LIGHT_AI_FAILED),
        _ if info.speed.why_slow().is_some() => (Sign::Ready, s::LIGHT_AI_SLOW),
        AiState::Idle => (Sign::Ready, s::LIGHT_AI_IDLE),
        AiState::Ready | AiState::Busy => (Sign::Ready, s::LIGHT_READY),
    };
    Some(Light::new(Section::Ai, sign, state))
}

pub fn ocr(state: &OcrState) -> Light {
    let (sign, state) = match state {
        OcrState::Checking => (Sign::Busy, s::LIGHT_OCR_CHECKING),
        OcrState::Ready => (Sign::Ready, s::LIGHT_READY),
        OcrState::Missing => (Sign::Missing, s::LIGHT_OCR_MISSING),
        OcrState::NoLanguage(_) => (Sign::Missing, s::LIGHT_OCR_PARTLY),
        OcrState::Broken(_) => (Sign::Broken, s::LIGHT_OCR_BROKEN),
    };
    Light::new(Section::Ocr, sign, state)
}

/// `exporting`: phần đã xong của việc xuất đang chạy.
pub fn voice(info: &VoiceInfo, exporting: Option<f32>) -> Light {
    let (sign, state) = match info.state {
        VoiceState::NoRuntime => (Sign::Broken, s::LIGHT_VOICE_NO_RUNTIME.into()),
        VoiceState::NoVoice => match info.download(Kit::Voice) {
            Some(d) if d.is_running() => (Sign::Part(d.part()), s::light_loading(d.percent())),
            Some(_) => (Sign::Missing, s::LIGHT_VOICE_PARTLY.into()),
            None => (Sign::Missing, s::LIGHT_VOICE_NONE.into()),
        },
        VoiceState::Ready => match exporting {
            Some(part) => (Sign::Part(part), s::exporting(part).to_lowercase()),
            None => (Sign::Ready, s::LIGHT_READY.into()),
        },
    };
    Light::new(Section::Voice, sign, state)
}

fn voice_now(models: &Models, cx: &App) -> Option<Light> {
    let listen = models.listen.read(cx);
    let part = listen.exports().first().map(|(_, part)| *part);
    (listen.has_service()).then(|| voice(listen.info(), part))
}

/// Vẽ lại nơi chứa các nút khi nút "Nghe" đổi. Lúc đang phát, trình nghe báo tin theo từng từ nên không vẽ theo mọi tin.
pub fn watch_voice<V: 'static>(models: &Models, cx: &mut Context<V>) {
    let state = |models: &Models, cx: &App| voice_now(models, cx).map(|light| light.state);
    let (models, mut last) = (models.clone(), state(models, cx));
    cx.observe(&models.listen.clone(), move |_, _, cx| {
        let now = state(&models, cx);
        if now != last {
            last = now;
            cx.notify();
        }
    })
    .detach();
}

/// Mọi nút, từ trái sang phải.
pub fn lights(models: &Models, cx: &App) -> Div {
    let info = models.ai.read(cx);
    let ai = info.service().and_then(|_| ai(info.info()));
    let ocr = ocr(&models.setup.read(cx).ocr.state);
    let all = (ai.into_iter()).chain([ocr]).chain(voice_now(models, cx));
    div()
        .h_row()
        .flex_none()
        .children(all.map(|light| show(light, models, cx)))
}

fn show(light: Light, models: &Models, cx: &App) -> AnyElement {
    let t = theme(cx);
    let (hover, press, focus) = (t.bg_hover, t.bg_pressed, t.focus_ring());
    let small = metrics::ICON_XS;
    let sign = match light.sign {
        Sign::Ready => icon(IconName::Check, small, t.success).into_any_element(),
        Sign::Busy => {
            let id = match light.section {
                Section::Ai => "light-ai-busy",
                _ => "light-busy",
            };
            spinner(id, small, t.text_secondary, cx)
        }
        Sign::Part(part) => ring(part, small, cx).into_any_element(),
        // Dấu cộng: bấm để thêm. Vòng nét đứt dễ tưởng là đang chạy
        Sign::Missing => icon(IconName::CirclePlus, small, t.warning).into_any_element(),
        Sign::Broken => icon(IconName::CircleAlert, small, t.danger).into_any_element(),
    };
    let what: SharedString = s::light(light.section.title(), &light.state).into();
    let (section, models) = (light.section, models.clone());
    div()
        .id(light.id())
        .test_support()
        .role(Role::Button)
        .aria_label(what.clone())
        .tab_index(0)
        .h_row()
        .flex_none()
        .gap(px(space::S4))
        .h(px(size::HIT_MIN))
        .px(px(space::S6))
        .rounded(px(radius::ROW))
        .text_color(t.text_secondary)
        .hover(move |d| d.bg(hover))
        .active(move |d| d.bg(press))
        .focus_visible(move |d| d.shadow(focus))
        .tooltip(Tip::build(what, None))
        .on_click(move |_, window, cx| models.open_settings(section, window, cx))
        .child(sign)
        .child(light.label())
        .into_any_element()
}
