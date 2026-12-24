//! Thanh dưới của pane ghi chú: đã lưu hay chưa, và số từ (docs/ui/note.md, Thanh dưới).

use super::{Load, NoteView, SaveState};
use crate::strings as s;
use crate::theme::tokens::{space, text};
use crate::theme::{StyledExt, theme};
use gpui::{
    Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, accesskit::Role, div, px,
};
use gpui_kit::TestSupportExt;

pub struct Status {
    body: Entity<NoteView>,
}

impl Status {
    pub fn new(body: Entity<NoteView>, cx: &mut Context<Self>) -> Self {
        cx.observe(&body, |_, _, cx| cx.notify()).detach();
        Self { body }
    }
}

impl Render for Status {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let body = self.body.read(cx);
        let ready = matches!(body.load, Load::Ready);
        let (label, color): (SharedString, _) = match body.state {
            _ if body.lost.is_some() => (s::SAVE_FAILED.into(), t.danger),
            SaveState::Blocked => (s::SAVE_FAILED.into(), t.danger),
            SaveState::Conflict | SaveState::Missing => (s::SAVE_PAUSED.into(), t.warning),
            SaveState::Deleted => (s::NOTE_DELETED.into(), t.text_tertiary),
            SaveState::Ok if body.late => (s::SAVING.into(), t.text_tertiary),
            SaveState::Ok => match &body.reloaded {
                Some(said) => (said.clone(), t.text_tertiary),
                None if body.naming && body.words == 0 => (s::NOTE_EMPTY.into(), t.text_tertiary),
                None => (s::SAVED.into(), t.text_tertiary),
            },
        };
        let bar = div()
            .id("note-status")
            .size_full()
            .h_row()
            .justify_between()
            .text(text::SMALL)
            .tabular()
            .text_color(t.text_tertiary)
            .px(px(space::S12));
        if !ready {
            return bar;
        }
        bar.child(
            div()
                .id("save-state")
                .test_support()
                .role(Role::Status)
                .aria_label(label.clone())
                .text_color(color)
                .child(label),
        )
        .child(s::words(body.words))
    }
}
