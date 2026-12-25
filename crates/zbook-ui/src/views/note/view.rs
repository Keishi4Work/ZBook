//! Hình của tab ghi chú: cột chữ, thanh báo, và màn báo khi không mở được.

use super::quote::invitation;
use super::{DraftChoice, Load, NEW_TEXT, NoteView, OpenError, SaveState};
use crate::actions::{Cancel, ListConfirm, ListDown, ListUp, NoteFormat};
use crate::strings as s;
use crate::theme::tokens::{self, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::{Button, icon};
use crate::views::placeholder::note_step;
use gpui::{
    AnyElement, ClickEvent, Context, Div, Focusable, Hsla, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, ParentElement, Render, SharedString, StatefulInteractiveElement,
    Styled, Window, accesskit::Role, div, prelude::FluentBuilder, px, relative,
};
use gpui_kit::TestSupportExt;

impl NoteView {
    fn text_step(&self, cx: &gpui::App) -> (tokens::TextStep, &'static str) {
        let prefs = &self.models.prefs.read(cx).settings;
        let family = if prefs.note_serif {
            tokens::font::READ
        } else {
            tokens::font::UI
        };
        (note_step(prefs.note_size), family)
    }

    /// Bấm vào lề hay khoảng trống dưới chữ vẫn là bấm vào ghi chú.
    fn press_margin(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(bounds) = self.editor.read(cx).painted_bounds() else {
            return;
        };
        if bounds.contains(&event.position) {
            return;
        }
        window.prevent_default();
        self.editor.update(cx, |editor, cx| {
            editor.focus(window, cx);
            if event.position.y >= bounds.bottom() {
                editor.set_cursor(editor.text().len(), cx);
            } else {
                editor.move_caret_near(event.position, cx);
            }
        });
    }

    /// Cuộn sau khi chữ mới đã vẽ xong: lúc này mới biết con trỏ nằm ở đâu.
    fn settle_scroll(&mut self, cx: &mut Context<Self>) {
        let flashed = self.show_flash(cx);
        let follow = std::mem::take(&mut self.follow) && !flashed;
        match self.seek.take() {
            Some(at) => {
                if let Some(top) = self.editor.read(cx).offset_screen_top(at) {
                    let view = self.scroll.bounds();
                    let want = view.top() + view.size.height * metrics::NOTE_FOUND_AT;
                    self.scroll_by(want - top, cx);
                }
            }
            None if follow => self.show_caret(cx),
            None => {}
        }
        if std::mem::take(&mut self.show_check) {
            self.scroll_to_check(cx);
        }
    }

    fn page(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let t = theme(cx);
        let (step, family) = self.text_step(cx);
        let ghost = self.naming && self.editor.read(cx).text() == NEW_TEXT;
        div()
            .id("note-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_margin))
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                let left = event.button == MouseButton::Left;
                this.pressed = left.then(|| this.editor.read(cx).selection());
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.released(window, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.released(window, cx)),
            )
            .child(
                div().w_full().flex().justify_center().child(
                    div()
                        .w_full()
                        // Khỏi đo cả ghi chú thêm một lần chỉ để biết bề rộng nhỏ nhất
                        .min_w_0()
                        .max_w(px(size::NOTE_COLUMN))
                        .px(px(metrics::NOTE_PAD_X))
                        .pt(px(metrics::NOTE_PAD_Y))
                        .pb(px(metrics::NOTE_BOTTOM))
                        .font_family(family)
                        .text(step)
                        .text_color(t.text_primary)
                        .child(
                            div()
                                .relative()
                                .w_full()
                                .children(ghost.then(|| self.ghost(step, cx)))
                                .child(self.editor.clone())
                                .child(invitation(self.editor.clone(), step, family))
                                .children(self.check_layer(cx))
                                .children(self.flash_layer())
                                .children(self.drop_gaps(cx)),
                        ),
                ),
            )
    }

    /// Chữ mờ của ghi chú vừa tạo. Không nằm trong file.
    fn ghost(&self, step: tokens::TextStep, cx: &gpui::App) -> Div {
        let scale = super::style::scale().headings[0];
        div()
            .absolute()
            .top_0()
            .left_0()
            .text_color(theme(cx).text_tertiary)
            .child(
                div()
                    .text_size(px(step.size * scale))
                    .line_height(relative(step.line / step.size))
                    .semibold()
                    .child(s::NOTE_TITLE_HINT),
            )
            .child(s::NOTE_HINT)
    }

    fn banner(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let t = theme(cx);
        let busy = self.busy.is_some();
        let save_as = || {
            Button::new("save-as", s::SAVE_ELSEWHERE)
                .disabled(busy)
                .on_click(cx.listener(|this, _, window, cx| this.save_as(window, cx)))
        };
        if self.lost.is_some() || self.state == SaveState::Blocked {
            // Chưa vào file nhưng đã có bản nháp, hay chưa nằm ở đâu cả: hai mức khác nhau
            let body = if self.lost.is_some() {
                s::NOT_ON_DISK
            } else {
                s::SAVE_FAILED_BODY
            };
            let retry = Button::new("retry", s::RETRY)
                .on_click(cx.listener(|this, _, _, cx| this.retry(cx)));
            let look = (IconName::CircleAlert, t.danger, t.danger_soft);
            let acts = vec![retry, save_as()];
            return Some(bar(look, format!("{}.", s::SAVE_FAILED), body, acts, cx));
        }
        if self.state == SaveState::Missing {
            let again = Button::new("recreate", s::NOTE_RECREATE)
                .disabled(busy)
                .on_click(cx.listener(|this, _, window, cx| this.recreate(window, cx)));
            let look = (IconName::FileQuestion, t.warning, t.warning_soft);
            let acts = vec![again, save_as()];
            return Some(bar(look, s::NOTE_MISSING, s::NOTE_MISSING_BODY, acts, cx));
        }
        let draft = self.drafts.first()?;
        let at = s::draft_at(draft.at_ms, &self.models.service.now());
        let settle = |choice| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| {
                this.settle_draft(0, choice, window, cx)
            })
        };
        let acts = vec![
            Button::new("draft-view", s::DRAFT_VIEW)
                .disabled(busy)
                .on_click(cx.listener(|this, _, _, cx| this.view_draft(0, cx))),
            Button::new("draft-restore", s::DRAFT_RESTORE)
                .disabled(busy)
                .on_click(settle(DraftChoice::Restore)),
            Button::new("draft-discard", s::DRAFT_DISCARD)
                .ghost()
                .disabled(busy)
                .on_click(settle(DraftChoice::Discard)),
        ];
        let look = (IconName::History, t.accent, t.accent_soft);
        Some(bar(look, s::DRAFT_LEFT, format!("{at}."), acts, cx))
    }

    fn failed(&self, why: &OpenError, cx: &Context<Self>) -> impl IntoElement + use<> {
        let t = theme(cx);
        let (name, color, title, body) = match why {
            OpenError::Missing => (
                IconName::FileQuestion,
                t.warning,
                s::NOTE_OPEN_FAILED,
                SharedString::from(s::NOTE_MISSING),
            ),
            OpenError::NotText => (
                IconName::FileX,
                t.warning,
                s::NOTE_NOT_TEXT,
                s::NOTE_NOT_TEXT_BODY.into(),
            ),
            OpenError::Failed(why) => (
                IconName::CircleAlert,
                t.danger,
                s::NOTE_OPEN_FAILED,
                why.clone(),
            ),
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .v_stack()
                    .items_center()
                    .gap(px(space::S12))
                    .w_full()
                    .max_w(px(metrics::MESSAGE_W))
                    .px(px(space::S24))
                    .text_center()
                    .child(icon(name, metrics::ICON_LG, color))
                    .child(
                        div()
                            .v_stack()
                            .gap(px(space::S4))
                            .child(div().text(text::DIALOG_TITLE).child(title))
                            .child(div().text_color(t.text_secondary).child(body)),
                    )
                    .child(
                        Button::new("retry", s::RETRY)
                            .on_click(cx.listener(|this, _, window, cx| this.open(window, cx))),
                    ),
            )
    }
}

fn bar(
    (name, color, back): (IconName, Hsla, Hsla),
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
    acts: Vec<Button>,
    cx: &gpui::App,
) -> AnyElement {
    let (title, body) = (title.into(), body.into());
    div()
        .id("note-banner")
        .test_support()
        .role(Role::Alert)
        .aria_label(SharedString::from(format!("{title} {body}")))
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(space::S12))
        .gap_y(px(space::S4))
        .w_full()
        .flex_none()
        .min_h(px(metrics::BANNER_H))
        .px(px(space::S12))
        .py(px(space::S4))
        .bg(back)
        .text(text::UI)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(space::S8))
                .min_w_0()
                .child(icon(name, size::ICON, color))
                .child(div().medium().child(title)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(metrics::BANNER_TEXT_MIN))
                .text_color(theme(cx).text_secondary)
                .child(body),
        )
        .child(div().h_row().flex_none().gap(px(space::S6)).children(acts))
        .into_any_element()
}

impl Render for NoteView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.advance_flash(window, cx);
        if self.follow || self.show_check || self.seek.is_some() || self.flash_waits() {
            cx.defer_in(window, |this, _, cx| this.settle_scroll(cx));
        }
        if self.slash.is_some() {
            cx.defer_in(window, |this, _, cx| this.place_slash(cx));
        }
        if self.format.is_some() {
            cx.defer_in(window, |this, _, cx| this.place_format(cx));
        }
        (self.formulas).set_ink(theme(cx).text_primary.into(), window.scale_factor());
        let editing = matches!(self.load, Load::Ready) && self.compare.is_none();
        let title = self.title(cx);
        let focus = self.editor.focus_handle(cx);
        let content = match (&self.load, &self.compare) {
            (Load::Loading, _) => div().into_any_element(),
            (Load::Failed(why), _) => self.failed(why, cx).into_any_element(),
            (Load::Ready, Some(compare)) => self.compare_view(compare, cx).into_any_element(),
            (Load::Ready, None) => self.page(cx).into_any_element(),
        };
        let menu = editing.then(|| self.slash_menu(cx)).flatten();
        let bar = editing.then(|| self.format_bar(window, cx)).flatten();
        let banner = editing.then(|| self.banner(cx)).flatten();
        div()
            .id("content")
            .role(if editing {
                Role::MultilineTextInput
            } else {
                Role::Group
            })
            .aria_label(title)
            .track_focus(&self.focus)
            .size_full()
            .v_stack()
            .on_action(cx.listener(Self::insert_link))
            .on_action(cx.listener(|this, format: &NoteFormat, _, cx| this.format(format.0, cx)))
            .on_action(cx.listener(Self::check_here))
            .when(self.slash.is_some(), |d| {
                d.key_context(super::SLASH_OPEN)
                    .on_action(cx.listener(|this, _: &ListUp, _, cx| this.move_slash(-1, cx)))
                    .on_action(cx.listener(|this, _: &ListDown, _, cx| this.move_slash(1, cx)))
                    .on_action(cx.listener(|this, _: &ListConfirm, _, cx| {
                        this.choose_slash(None, cx);
                    }))
            })
            .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                if this.slash.is_some() {
                    this.close_slash(cx);
                } else if this.format.take().is_some() {
                    cx.notify();
                } else if !this.fold_check(window, cx) {
                    cx.propagate();
                }
            }))
            .children(banner)
            .child(
                div()
                    .v_stack()
                    .flex_1()
                    .min_h_0()
                    // Trình soạn không có mặt ở màn báo và màn chọn bản: pane vẫn phải giữ được bàn phím
                    .when(!editing, |d| d.track_focus(&focus))
                    .relative()
                    .child(content)
                    .children(menu)
                    .children(bar),
            )
    }
}
