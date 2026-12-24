use crate::actions::{Cancel, LIST};
use crate::model::Models;
use crate::service::PaperTheme;
use crate::strings as s;
use crate::theme::tokens::{self, radius, size, space, text};
use crate::theme::{Colors, IconName, StyledExt, ThemeMode, inset, metrics, theme};
use crate::ui::menu::float;
use crate::ui::{IconButton, group_title, icon, segmented};
use gpui::{
    App, Context, DismissEvent, Div, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Stateful, StatefulInteractiveElement, Styled, StyledText,
    Window, accesskit::Role, div, prelude::FluentBuilder, px, relative,
};
use gpui_kit::TestSupportExt;

/// Cài đặt. M1 chỉ có mục Giao diện; AI học tập và Dữ liệu tới cùng tính năng của chúng.
pub struct SettingsView {
    models: Models,
    focus: FocusHandle,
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
        Self {
            models,
            focus: cx.focus_handle(),
        }
    }

    fn nav(&self, cx: &App) -> Div {
        let t = theme(cx);
        div()
            .v_stack()
            .flex_none()
            .gap(px(space::S2))
            .w(px(metrics::SETTINGS_NAV_W))
            .h_full()
            .py(px(space::S16))
            .px(px(space::S8))
            .bg(t.bg_chrome)
            .border_r_1()
            .border_color(t.border_subtle)
            .child(
                div()
                    .px(px(space::S8 + space::S2))
                    .pb(px(space::S8 + space::S2))
                    .text(text::DIALOG_TITLE)
                    .child(s::SETTINGS),
            )
            .child(
                div()
                    .h_row()
                    .h(px(size::ROW))
                    .gap(px(space::S8))
                    .pl(px(space::S8 + space::S2))
                    .pr(px(space::S8))
                    .rounded(px(radius::ROW))
                    .bg(t.bg_selected)
                    .medium()
                    .child(icon(IconName::Palette, size::ICON, t.text_secondary))
                    .child(s::LOOK),
            )
    }

    fn themes(&self, cx: &Context<Self>) -> Div {
        let current = self.models.prefs.read(cx).settings.theme;
        let options = [
            (ThemeMode::Light, s::LIGHT, "theme-light"),
            (ThemeMode::Dark, s::DARK, "theme-dark"),
            (ThemeMode::System, s::follow_system(), "theme-system"),
        ];
        let t = theme(cx);
        let ring = t.focus_ring();
        div()
            .flex()
            .gap(px(space::S12 + space::S2))
            .children(options.into_iter().map(|(mode, label, id)| {
                let (on, ring) = (mode == current, ring.clone());
                div()
                    .id(id)
                    .test_support()
                    .role(Role::RadioButton)
                    .aria_label(label)
                    .aria_selected(on)
                    .tab_index(0)
                    .flex_1()
                    .v_stack()
                    .gap(px(space::S6))
                    .rounded(px(radius::CONTROL))
                    .focus_visible(move |d| d.shadow(ring))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.models
                            .prefs
                            .update(cx, |p, cx| p.update_settings(cx, |s| s.theme = mode))
                    }))
                    .child(
                        div()
                            .flex()
                            .h(px(metrics::THEME_CARD_H))
                            .rounded(px(radius::CONTROL))
                            .overflow_hidden()
                            .map(|d| {
                                if on {
                                    d.border_2().border_color(t.accent)
                                } else {
                                    d.border_1().border_color(t.border_control)
                                }
                            })
                            .map(|d| match mode {
                                ThemeMode::Light => d.child(sketch(&Colors::light(), false)),
                                ThemeMode::Dark => d.child(sketch(&Colors::dark(), false)),
                                ThemeMode::System => d
                                    .child(sketch(&Colors::light(), true))
                                    .child(sketch(&Colors::dark(), true)),
                            }),
                    )
                    .child(
                        div()
                            .text(text::LABEL)
                            .when(on, |d| d.medium())
                            .when(!on, |d| d.text_color(t.text_secondary))
                            .child(label),
                    )
            }))
    }

    fn papers(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let current = self.models.prefs.read(cx).paper(t.dark);
        let ring = t.focus_ring();
        let options = [
            (
                PaperTheme::Original,
                s::PAPER_ORIGINAL,
                tokens::paper::original_bg(),
                tokens::paper::original_text(),
            ),
            (
                PaperTheme::Soft,
                s::PAPER_SOFT,
                tokens::paper::soft_bg(),
                tokens::paper::soft_text(),
            ),
            (
                PaperTheme::Dark,
                s::PAPER_DARK,
                tokens::paper::dark_bg(),
                tokens::paper::dark_text(),
            ),
        ];
        div()
            .flex()
            .gap(px(space::S8))
            .children(
                options
                    .into_iter()
                    .enumerate()
                    .map(|(i, (paper, label, bg, ink))| {
                        let (on, ring) = (paper == current, ring.clone());
                        let edge = if on {
                            inset(t.accent, metrics::FOCUS_LINE)
                        } else {
                            inset(t.border_control, metrics::HAIRLINE)
                        };
                        div()
                            .id(("paper", i))
                            .test_support()
                            .role(Role::RadioButton)
                            .aria_label(label)
                            .aria_selected(on)
                            .tab_index(0)
                            .h_row()
                            .gap(px(space::S8))
                            .h(px(size::INPUT))
                            .pl(px(metrics::GAP_TIGHT))
                            .pr(px(space::S12))
                            .rounded(px(radius::CONTROL))
                            .shadow(edge)
                            .focus_visible(move |d| d.shadow(ring))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.models.prefs.update(cx, |p, cx| {
                                    p.update_settings(cx, |s| s.paper = Some(paper))
                                })
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(size::HIT_MIN - space::S2))
                                    .rounded(px(radius::ROW))
                                    .bg(bg)
                                    .border_1()
                                    .border_color(t.border_subtle)
                                    .font_family(tokens::font::READ)
                                    .text(text::LABEL)
                                    .semibold()
                                    .text_color(ink)
                                    .child("a"),
                            )
                            .child(label)
                    }),
            )
    }

    fn resize_note(&self, by: i32, cx: &mut Context<Self>) {
        self.models.prefs.update(cx, |p, cx| {
            p.update_settings(cx, |s| s.note_size = s.note_size.saturating_add_signed(by))
        });
    }

    fn note(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let prefs = &self.models.prefs.read(cx).settings;
        let (min, max) = metrics::NOTE_SIZE;
        let line = |label: &'static str| {
            div()
                .h_row()
                .h(px(size::INPUT))
                .child(div().flex_1().medium().child(label))
        };
        let view = cx.entity();
        let serif = segmented(
            "note-font",
            &[(false, s::SANS), (true, s::SERIF)],
            prefs.note_serif,
            cx,
            move |serif, _, cx| {
                view.update(cx, |this, cx| {
                    this.models
                        .prefs
                        .update(cx, |p, cx| p.update_settings(cx, |s| s.note_serif = serif))
                })
            },
        );
        let step = super::placeholder::note_step(prefs.note_size);
        let family = if prefs.note_serif {
            tokens::font::READ
        } else {
            tokens::font::UI
        };
        div()
            .v_stack()
            .gap(px(space::S20))
            .child(group_title(s::NOTES))
            .child(
                line(s::NOTE_SIZE).child(
                    div()
                        .h_row()
                        .gap(px(space::S8))
                        .tabular()
                        .child(
                            IconButton::new("note-smaller", IconName::Minus, s::SMALLER)
                                .disabled(prefs.note_size <= min)
                                .on_click(cx.listener(|this, _, _, cx| this.resize_note(-1, cx))),
                        )
                        .child(s::px(prefs.note_size))
                        .child(
                            IconButton::new("note-bigger", IconName::Plus, s::BIGGER)
                                .disabled(prefs.note_size >= max)
                                .on_click(cx.listener(|this, _, _, cx| this.resize_note(1, cx))),
                        ),
                ),
            )
            .child(line(s::NOTE_FONT).child(serif))
            .child(
                div()
                    .p(px(space::S12 + space::S2))
                    .rounded(px(radius::CARD))
                    .border_1()
                    .border_color(t.border_subtle)
                    .bg(t.bg_surface)
                    .font_family(family)
                    .text(step)
                    .child(sample()),
            )
    }
}

/// Câu mẫu: biến toán in nghiêng có chân, như trong ghi chú.
fn sample() -> StyledText {
    let mut line = String::new();
    let (mut styles, mut fonts) = (Vec::new(), Vec::new());
    for (part, variable) in s::NOTE_SAMPLE {
        let range = line.len()..line.len() + part.len();
        line.push_str(part);
        if *variable {
            fonts.push((range.clone(), tokens::font::READ.into()));
            styles.push((
                range,
                gpui::HighlightStyle {
                    font_style: Some(gpui::FontStyle::Italic),
                    ..Default::default()
                },
            ));
        }
    }
    StyledText::new(line)
        .with_highlights(styles)
        .with_font_family_overrides(fonts)
}

/// Khung app thu nhỏ trong thẻ chọn theme.
fn sketch(c: &Colors, half: bool) -> Div {
    let bar = |part: f32, tall: f32, color: gpui::Hsla| {
        div()
            .w(relative(part))
            .h(px(tall))
            .rounded(px(space::S2 / 2.0))
            .bg(color)
    };
    let pad = if half {
        space::S6
    } else {
        space::S8 + space::S2
    };
    let quiet = c.text_tertiary.opacity(0.5);
    let ink = c.text_secondary.opacity(0.6);
    div()
        .flex()
        .flex_1()
        .h_full()
        .bg(c.bg_surface)
        .child(
            div()
                .v_stack()
                .flex_none()
                .gap(px(space::S4))
                .w(relative(metrics::SKETCH_SIDE))
                .h_full()
                .py(px(space::S8))
                .px(px(space::S6))
                .bg(c.bg_chrome)
                .border_r_1()
                .border_color(c.border_subtle)
                .child(bar(1.0, metrics::SKETCH_LINE, quiet))
                .child(bar(1.0, metrics::SKETCH_LINE, c.accent))
                .child(bar(0.7, metrics::SKETCH_LINE, quiet)),
        )
        .child(
            div()
                .v_stack()
                .flex_1()
                .gap(px(metrics::GAP_TIGHT))
                .py(px(space::S8 + space::S2))
                .px(px(pad))
                .child(bar(0.6, metrics::SKETCH_TITLE, c.text_primary))
                .child(bar(1.0, metrics::SKETCH_LINE, ink))
                .child(bar(0.8, metrics::SKETCH_LINE, ink)),
        )
}

fn part(title: &'static str) -> Div {
    div().v_stack().gap(px(space::S8)).child(group_title(title))
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let body: Stateful<Div> = div()
            .id("settings-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .v_stack()
            .gap(px(space::S24))
            .pt(px(space::S12))
            .px(px(metrics::NOTE_PAD_Y))
            .pb(px(space::S24))
            .child(part(s::THEME).child(self.themes(cx)))
            .child(
                part(s::PAPER_COLOR)
                    .child(
                        div()
                            .text(text::LABEL)
                            .text_color(t.text_secondary)
                            .child(s::PAPER_HINT),
                    )
                    .child(self.papers(cx)),
            )
            .child(self.note(cx));
        float(cx)
            .track_focus(&self.focus)
            .key_context(LIST)
            .id("settings")
            .test_support()
            .role(Role::Dialog)
            .aria_label(s::SETTINGS)
            .occlude()
            .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(DismissEvent)))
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
                            .child(div().text(text::DIALOG_TITLE).child(s::LOOK))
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
