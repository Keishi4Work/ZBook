//! Hộp chọn phần dữ liệu của một PDF để xóa. Không phần nào được chọn sẵn.

use super::dialogs::{Confirmed, buttons, frame};
use crate::actions::Cancel;
use crate::service::{BookClear, BookData};
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::{Button, check_box, icon};
use gpui::{
    AnyElement, App, Context, DismissEvent, Div, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, accesskit::Role, div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use zbook_core::{DocId, NoteId};

pub struct ClearDialog {
    doc: DocId,
    title: SharedString,
    data: BookData,
    picked: BookClear,
    focus: FocusHandle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    All,
    Notes,
    /// Thứ tự trong [`BookData::notes`].
    Note(usize),
    Marks,
    Progress,
    Ai,
    Speech,
}

impl EventEmitter<DismissEvent> for ClearDialog {}
impl EventEmitter<Confirmed> for ClearDialog {}

impl Focusable for ClearDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ClearDialog {
    pub fn new(doc: DocId, title: SharedString, data: BookData, cx: &mut Context<Self>) -> Self {
        Self {
            doc,
            title,
            data,
            picked: BookClear::default(),
            focus: cx.focus_handle(),
        }
    }

    /// Phần này có gì để xóa không.
    fn has(&self, part: Part) -> bool {
        let d = &self.data;
        match part {
            Part::All => self.everything() != BookClear::default(),
            Part::Notes => !d.notes.is_empty(),
            Part::Note(i) => i < d.notes.len(),
            Part::Marks => d.highlights + d.stuck > 0,
            Part::Progress => d.progress || d.read_pages > 0,
            Part::Ai => d.turns + d.attempts > 0,
            Part::Speech => d.speech > 0,
        }
    }

    fn note(&self, i: usize) -> NoteId {
        self.data.notes[i].0
    }

    fn everything(&self) -> BookClear {
        BookClear {
            notes: self.data.notes.iter().map(|(id, _)| *id).collect(),
            marks: self.has(Part::Marks),
            progress: self.has(Part::Progress),
            ai: self.has(Part::Ai),
            speech: self.has(Part::Speech),
        }
    }

    fn is_on(&self, part: Part) -> bool {
        let p = &self.picked;
        self.has(part)
            && match part {
                Part::All => {
                    let all = self.everything();
                    p.notes.len() == all.notes.len()
                        && (p.marks, p.progress, p.ai, p.speech)
                            == (all.marks, all.progress, all.ai, all.speech)
                }
                Part::Notes => p.notes.len() == self.data.notes.len(),
                Part::Note(i) => p.notes.contains(&self.note(i)),
                Part::Marks => p.marks,
                Part::Progress => p.progress,
                Part::Ai => p.ai,
                Part::Speech => p.speech,
            }
    }

    fn toggle(&mut self, part: Part, cx: &mut Context<Self>) {
        let on = !self.is_on(part);
        match part {
            Part::All if on => self.picked = self.everything(),
            Part::All => self.picked = BookClear::default(),
            Part::Notes if on => self.picked.notes = self.everything().notes,
            Part::Notes => self.picked.notes.clear(),
            Part::Note(i) => {
                let id = self.note(i);
                self.picked.notes.retain(|n| *n != id);
                self.picked.notes.extend(on.then_some(id));
            }
            Part::Marks => self.picked.marks = on,
            Part::Progress => self.picked.progress = on,
            Part::Ai => self.picked.ai = on,
            Part::Speech => self.picked.speech = on,
        }
        cx.notify();
    }

    fn row(
        &self,
        id: &'static str,
        part: Part,
        label: impl Into<SharedString>,
        detail: Option<SharedString>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let t = theme(cx);
        let (on, usable) = (self.is_on(part), self.has(part));
        let label = label.into();
        let index = if let Part::Note(i) = part { i } else { 0 };
        let (hover, ring) = (t.bg_hover, t.focus_ring());
        let detail = detail.filter(|_| usable).unwrap_or(s::CLEAR_NONE.into());
        div()
            .id((id, index))
            .test_support()
            .role(Role::CheckBox)
            .aria_label(label.clone())
            .aria_toggled(on.into())
            .flex()
            .flex_none()
            .items_start()
            .gap(px(space::S8))
            .p(px(space::S6))
            .rounded(px(radius::CONTROL))
            .child(check_box(on, cx).mt(px(space::S2)))
            .child(
                div()
                    .v_stack()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(label))
                    .when(!matches!(part, Part::All | Part::Note(_)), |d| {
                        d.child(
                            div()
                                .text(text::LABEL)
                                .text_color(t.text_secondary)
                                .child(detail),
                        )
                    }),
            )
            .map(|d| {
                if usable {
                    d.tab_index(0)
                        .hover(move |d| d.bg(hover))
                        .focus_visible(move |d| d.shadow(ring))
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle(part, cx)))
                } else {
                    d.opacity(metrics::DISABLED)
                }
            })
            .into_any_element()
    }

    fn notes(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let hint = Some(s::CLEAR_NOTES_HINT.into());
        div()
            .v_stack()
            .flex_none()
            .child(self.row("clear-notes", Part::Notes, s::CLEAR_NOTES, hint, cx))
            .when(!self.data.notes.is_empty(), |d| {
                d.child(div().pl(px(metrics::CHECK + space::S8)).v_stack().children(
                    (self.data.notes.iter().enumerate()).map(|(i, (_, title))| {
                        self.row("clear-note", Part::Note(i), title.clone(), None, cx)
                    }),
                ))
            })
            .when(!self.data.kept_notes.is_empty(), |d| {
                d.child(
                    div()
                        .pl(px(metrics::CHECK + space::S8 + space::S6))
                        .pb(px(space::S6))
                        .text(text::LABEL)
                        .text_color(t.text_secondary)
                        .child(s::clear_kept(&self.data.kept_notes)),
                )
            })
    }
}

impl Render for ClearDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let d = &self.data;
        let elsewhere = (!d.elsewhere.is_empty()).then(|| {
            div().child(s::clear_elsewhere(
                &d.elsewhere
                    .iter()
                    .map(|name| format!("“{name}”"))
                    .collect::<Vec<_>>()
                    .join(", "),
            ))
        });
        let warning = div()
            .flex()
            .gap(px(space::S8))
            .p(px(space::S12))
            .rounded(px(radius::CONTROL))
            .bg(t.warning_soft)
            .text(text::LABEL)
            .child(icon(IconName::Info, size::ICON, t.warning))
            .child(
                div()
                    .v_stack()
                    .flex_1()
                    .min_w_0()
                    .gap(px(space::S4))
                    .child(s::CLEAR_FOREVER)
                    .children(elsewhere),
            );
        let marks = s::clear_marks(d.highlights, d.stuck).into();
        let progress = s::clear_progress(d.read_pages).into();
        let ai = s::clear_ai(d.turns, d.attempts).into();
        // Cửa sổ thấp hoặc nhiều ghi chú thì phần này cuộn, hàng nút luôn thấy
        let rows = div()
            .id("clear-rows")
            .v_stack()
            .min_h_0()
            .flex_shrink(1.0)
            .overflow_y_scroll()
            .gap(px(space::S2))
            .child(self.row("clear-all", Part::All, s::CLEAR_ALL, None, cx))
            .child(
                div()
                    .flex_none()
                    .h(px(size::DIVIDER))
                    .my(px(space::S4))
                    .bg(t.border_subtle),
            )
            .child(self.notes(cx))
            .child(self.row("clear-marks", Part::Marks, s::CLEAR_MARKS, Some(marks), cx))
            .child(self.row(
                "clear-progress",
                Part::Progress,
                s::CLEAR_PROGRESS,
                Some(progress),
                cx,
            ))
            .child(self.row("clear-ai", Part::Ai, s::CLEAR_AI, Some(ai), cx))
            // Chưa từng nghe sách này thì khỏi nhắc
            .children(self.has(Part::Speech).then(|| {
                let speech = Some(s::clear_speech(d.speech).into());
                self.row("clear-speech", Part::Speech, s::CLEAR_SPEECH, speech, cx)
            }));
        frame(
            s::clear_title(&self.title).into(),
            metrics::DIALOG_WIDE_W,
            cx,
        )
        .max_h(window.viewport_size().height - px(2.0 * space::S24))
        .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(DismissEvent)))
        .child(div().text_color(t.text_secondary).child(s::CLEAR_STAYS))
        .child(rows)
        .child(warning)
        .child(
            buttons()
                .child(
                    // Nút an toàn giữ bàn phím: Enter vội thì không mất gì
                    Button::new("cancel", s::CANCEL)
                        .track_focus(&self.focus)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                )
                .child(
                    Button::new("clear", s::CLEAR_CHOSEN)
                        .icon(IconName::Eraser)
                        .color(t.danger)
                        .disabled(self.picked.is_empty())
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.emit(Confirmed::Clear(this.doc, this.picked.clone()));
                            cx.emit(DismissEvent);
                        })),
                ),
        )
    }
}
