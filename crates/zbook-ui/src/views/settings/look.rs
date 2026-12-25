use super::{SettingsView, part};
use crate::service::PaperTheme;
use crate::strings as s;
use crate::theme::tokens::{self, radius, size, space, text};
use crate::theme::{Colors, IconName, StyledExt, ThemeMode, inset, metrics, theme};
use crate::ui::wood::grain;
use crate::ui::{IconButton, Wood, group_title, segmented, switch};
use gpui::{
    AnyElement, Context, Corners, Div, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, StyledText, accesskit::Role, div, prelude::FluentBuilder,
    px, relative,
};
use gpui_kit::TestSupportExt;

impl SettingsView {
    pub(super) fn look(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        vec![
            part(s::THEME).child(self.themes(cx)).into_any_element(),
            part(s::PAPER_COLOR)
                .child(super::hint(s::PAPER_HINT, cx))
                .child(self.papers(cx))
                .into_any_element(),
            self.note(cx).into_any_element(),
        ]
    }

    fn themes(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        // Đang theo hệ thống thì thẻ được đánh dấu là theme đang thấy.
        let seen = t.shown;
        let system = self.models.prefs.read(cx).settings.theme.follows_system();
        let options = [
            (ThemeMode::Light, s::LIGHT, "theme-light", Colors::light()),
            (ThemeMode::Dark, s::DARK, "theme-dark", Colors::dark()),
            (ThemeMode::Mono, s::MONO, "theme-mono", Colors::mono()),
            (
                ThemeMode::MonoDark,
                s::MONO_DARK,
                "theme-mono-dark",
                Colors::mono_dark(),
            ),
            (ThemeMode::Wood, s::WOOD, "theme-wood", Colors::wood()),
        ];
        let ring = t.focus_ring();
        let cards = div()
            .flex()
            .gap(px(space::S8))
            .children(options.into_iter().map(|(mode, label, id, colors)| {
                let (on, ring) = (mode == seen, ring.clone());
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
                            .child(sketch(mode, &colors)),
                    )
                    .child(
                        div()
                            .text(text::LABEL)
                            .when(on, |d| d.medium())
                            .when(!on, |d| d.text_color(t.text_secondary))
                            .child(label),
                    )
            }));
        let prefs = self.models.prefs.clone();
        let follow = div()
            .h_row()
            .gap(px(space::S16))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_stack()
                    .gap(px(space::S2))
                    .child(div().medium().child(s::follow_system()))
                    .child(super::hint(s::FOLLOW_SYSTEM_HINT, cx)),
            )
            .child(switch(
                "theme-system",
                s::follow_system(),
                system,
                cx,
                move |on, _, cx| {
                    let next = match on {
                        false => seen,
                        true if seen.is_mono() => ThemeMode::MonoSystem,
                        true => ThemeMode::System,
                    };
                    prefs.update(cx, |p, cx| p.update_settings(cx, |s| s.theme = next))
                },
            ));
        div()
            .v_stack()
            .gap(px(space::S16))
            .child(cards)
            .child(follow)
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
        let step = crate::views::placeholder::note_step(prefs.note_size);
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
fn sketch(mode: ThemeMode, c: &Colors) -> Div {
    let side = Corners {
        top_left: radius::ROW,
        bottom_left: radius::ROW,
        ..Default::default()
    };
    let bar = |part: f32, tall: f32, color: gpui::Hsla| {
        div()
            .w(relative(part))
            .h(px(tall))
            .rounded(px(space::S2 / 2.0))
            .bg(color)
    };
    let quiet = c.text_tertiary.opacity(0.5);
    let ink = c.text_secondary.opacity(0.6);
    div()
        .flex()
        .flex_1()
        .h_full()
        .rounded(px(radius::ROW))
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
                .rounded_l(px(radius::ROW))
                .relative()
                .bg(c.bg_chrome)
                .border_r_1()
                .border_color(c.border_subtle)
                .when(mode == ThemeMode::Wood, |d| {
                    d.overflow_hidden().child(grain(Wood::Panel, side))
                })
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
                .px(px(space::S8 + space::S2))
                .child(bar(0.6, metrics::SKETCH_TITLE, c.text_primary))
                .child(bar(1.0, metrics::SKETCH_LINE, ink))
                .child(bar(0.8, metrics::SKETCH_LINE, ink)),
        )
}
