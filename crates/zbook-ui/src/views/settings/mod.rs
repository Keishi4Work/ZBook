//! Cài đặt: Giao diện, AI học tập, Nhận dạng chữ và Giọng đọc. Mục Dữ liệu tới cùng tính năng của nó.

mod ai;
mod look;
mod ocr;
mod voice;

use crate::actions::{Cancel, LIST, ListDown, ListUp};
use crate::model::Models;
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::menu::{Shut, float};
use crate::ui::{IconButton, Wood, group_title, icon, wood_cut};
use gpui::{
    App, Context, Corners, DismissEvent, Div, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Stateful, StatefulInteractiveElement,
    Styled, Window, accesskit::Role, div, prelude::FluentBuilder, px, relative,
};
use gpui_kit::TestSupportExt;

/// Một mục trong Cài đặt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Look,
    Ai,
    Ocr,
    Voice,
}

impl Section {
    pub fn title(self) -> &'static str {
        match self {
            Self::Look => s::LOOK,
            Self::Ocr => s::OCR,
            Self::Ai => s::AI,
            Self::Voice => s::VOICE,
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::Look => IconName::Palette,
            Self::Ocr => IconName::ScanText,
            Self::Ai => IconName::Lightbulb,
            Self::Voice => IconName::Headphones,
        }
    }
}

pub struct SettingsView {
    models: Models,
    focus: FocusHandle,
    /// Menu "…" đang mở của một model.
    menu: Option<ai::Menu>,
    menu_focus: FocusHandle,
    menu_shut: Shut,
    /// `id` của model đang được hỏi lại trước khi xóa.
    removing: Option<String>,
}

impl EventEmitter<DismissEvent> for SettingsView {}

impl Focusable for SettingsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SettingsView {
    pub fn new(models: Models, cx: &mut Context<Self>) -> Self {
        cx.observe(&models.prefs, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.ai, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.setup, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.listen, |_, _, cx| cx.notify()).detach();
        // Đóng Cài đặt thì thôi đọc thử
        cx.on_release(|this, cx| {
            let listen = this.models.listen.clone();
            listen.update(cx, |l, cx| {
                if l.info().sample.is_some() {
                    l.sample(None, cx);
                }
            });
        })
        .detach();
        if models.listen.read(cx).has_service() {
            models.listen.update(cx, |l, cx| l.count_space(cx));
        }
        cx.observe(&models.library, |_, _, cx| cx.notify()).detach();
        Self {
            models,
            focus: cx.focus_handle(),
            menu: None,
            menu_focus: cx.focus_handle(),
            menu_shut: Shut::default(),
            removing: None,
        }
    }

    /// Esc đóng từng lớp: menu, câu hỏi lại, rồi mới tới cả hộp.
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_none() && self.removing.take().is_none() {
            return cx.emit(DismissEvent);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn sections(&self, cx: &App) -> &'static [Section] {
        use Section::{Ai, Look, Ocr, Voice};
        let ai = self.models.ai.read(cx).service().is_some();
        match (ai, self.models.listen.read(cx).has_service()) {
            (true, true) => &[Look, Ai, Ocr, Voice],
            (true, false) => &[Look, Ai, Ocr],
            (false, true) => &[Look, Ocr, Voice],
            (false, false) => &[Look, Ocr],
        }
    }

    fn section(&self, cx: &App) -> Section {
        let last = self.models.prefs.read(cx).section;
        if self.sections(cx).contains(&last) {
            last
        } else {
            Section::Look
        }
    }

    fn go(&mut self, section: Section, cx: &mut Context<Self>) {
        (self.menu, self.removing) = (None, None);
        self.models.prefs.update(cx, |p, cx| {
            p.section = section;
            cx.notify();
        });
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let all = self.sections(cx);
        let now = self.section(cx);
        let at = all.iter().position(|s| *s == now).unwrap_or(0);
        let next = at.saturating_add_signed(by).min(all.len() - 1);
        self.go(all[next], cx);
    }

    fn nav(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let current = self.section(cx);
        let rows = self.sections(cx).iter().enumerate().map(|(i, &section)| {
            let (on, hover, ring) = (section == current, t.bg_hover, t.focus_ring());
            div()
                .id(("settings-section", i))
                .test_support()
                .role(Role::Tab)
                .aria_label(section.title())
                .aria_selected(on)
                .tab_index(0)
                .h_row()
                .h(px(size::ROW))
                .gap(px(space::S8))
                .pl(px(space::S8 + space::S2))
                .pr(px(space::S8))
                .rounded(px(radius::ROW))
                .map(|d| match on {
                    true => d.bg(t.bg_selected).medium(),
                    false => d.hover(move |d| d.bg(hover)),
                })
                .focus_visible(move |d| d.shadow(ring))
                .on_click(cx.listener(move |this, _, _, cx| this.go(section, cx)))
                .child(icon(section.icon(), size::ICON, t.text_secondary))
                .child(section.title())
        });
        div()
            .v_stack()
            .flex_none()
            .gap(px(space::S2))
            .w(px(metrics::SETTINGS_NAV_W))
            .h_full()
            .py(px(space::S16))
            .px(px(space::S8))
            .relative()
            .rounded_l(px(radius::DIALOG))
            .bg(t.bg_chrome)
            .border_r_1()
            .border_color(t.border_subtle)
            .children(wood_cut(
                Wood::Panel,
                Corners {
                    top_left: radius::DIALOG,
                    bottom_left: radius::DIALOG,
                    ..Default::default()
                },
                cx,
            ))
            .child(
                div()
                    .px(px(space::S8 + space::S2))
                    .pb(px(space::S8 + space::S2))
                    .text(text::DIALOG_TITLE)
                    .child(s::SETTINGS),
            )
            .children(rows)
    }
}

fn part(title: &'static str) -> Div {
    div().v_stack().gap(px(space::S8)).child(group_title(title))
}

/// Dòng giải thích nhỏ dưới tiêu đề hay tên một mục.
pub(super) fn hint(text: impl IntoElement, cx: &App) -> Div {
    div()
        .text(text::LABEL)
        .text_color(theme(cx).text_secondary)
        .child(text)
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = self.section(cx);
        let parts = match section {
            Section::Look => self.look(cx),
            Section::Ocr => self.ocr(cx),
            Section::Ai => self.ai(cx),
            Section::Voice => self.voice(cx),
        };
        let body: Stateful<Div> = div()
            .id(("settings-body", section as usize))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .v_stack()
            .gap(px(space::S24))
            .pt(px(space::S12))
            .px(px(metrics::NOTE_PAD_Y))
            .pb(px(space::S24))
            .children(parts);
        float(cx)
            .track_focus(&self.focus)
            .key_context(LIST)
            .id("settings")
            .test_support()
            .role(Role::Dialog)
            .aria_label(s::SETTINGS)
            .occlude()
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.cancel(window, cx)))
            .on_action(cx.listener(|this, _: &ListUp, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &ListDown, _, cx| this.step(1, cx)))
            .flex()
            .w(px(metrics::SETTINGS_W))
            .h(px(metrics::SETTINGS_H))
            .max_h(relative(metrics::DIALOG_MAX_FRAC))
            .rounded(px(radius::DIALOG))
            .overflow_hidden()
            .text(text::UI)
            .child(self.nav(cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .v_stack()
                    .child(
                        div()
                            .h_row()
                            .flex_none()
                            .justify_between()
                            .pt(px(space::S12))
                            .pl(px(metrics::NOTE_PAD_Y))
                            .pr(px(space::S12))
                            .child(div().text(text::DIALOG_TITLE).child(section.title()))
                            .child(
                                IconButton::new("close-settings", IconName::X, s::CLOSE)
                                    .no_tip()
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                            ),
                    )
                    .child(body),
            )
    }
}
