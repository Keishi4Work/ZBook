//! "Dùng bản nào?": hai bản cạnh nhau, chỉ hiện đoạn khác nhau (docs/ui/note.md, Trạng thái).

use super::edits::{self, Part};
use super::{Choice, DraftChoice, NoteView, SaveState};
use crate::actions::ShowError;
use crate::strings as s;
use crate::theme::tokens::{radius, space, text};
use crate::theme::{StyledExt, metrics, theme};
use crate::ui::Button;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Subject {
    /// Zbook và app khác cùng sửa.
    Conflict,
    /// Bản chưa lưu thứ mấy của lần trước.
    Draft(usize),
}

pub(super) struct Compare {
    pub(super) subject: Subject,
    /// Bản kia, `None` khi không đọc được.
    other: Option<Arc<str>>,
    left: Vec<Part>,
    right: Vec<Part>,
}

impl Compare {
    fn new(subject: Subject, ours: &str, other: Option<Arc<str>>) -> Self {
        let (left, right) = edits::compare(ours, other.as_deref().unwrap_or_default());
        Self {
            subject,
            other,
            left,
            right,
        }
    }
}

/// Người dùng bấm nút nào ở màn so hai bản.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pick {
    Both,
    /// Bản đang có trong ghi chú.
    Left,
    Right,
}

impl NoteView {
    /// Hỏi chọn bản, sau khi người dùng ngừng gõ một nhịp: không giật bàn phím giữa câu.
    pub(super) fn ask_soon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.asking = Some(cx.spawn_in(window, async move |this, cx| {
            let mut other = None;
            loop {
                let Ok(typing) = this.update_in(cx, |this, window, cx| {
                    let pause = Duration::from_millis(metrics::CONFLICT_PAUSE_MS);
                    let now = cx.background_executor().now();
                    this.editor.read(cx).is_composing()
                        || this.types_reason(window, cx)
                        || this.dirty.is_some_and(|(_, last)| now - last < pause)
                }) else {
                    return;
                };
                if typing {
                    let look = Duration::from_millis(metrics::SAVE_LOOK_MS);
                    cx.background_executor().timer(look).await;
                } else if other.is_some() {
                    break;
                } else {
                    let read =
                        this.update(cx, |this, cx| this.buffer.as_ref().map(|b| b.other(cx)));
                    let Ok(Some(read)) = read else { return };
                    // Đọc có thể lâu: người dùng gõ tiếp trong lúc đó thì lại chờ
                    other = Some(read.await.ok());
                }
            }
            let other = other.flatten();
            this.update(cx, |this, cx| {
                // App kia có thể đã trả lại bản cũ trong lúc chờ
                if this.state == SaveState::Conflict {
                    let ours = this.editor.read(cx).text();
                    this.compare = Some(Compare::new(Subject::Conflict, ours, other));
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    pub(super) fn view_draft(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(draft) = self.drafts.get(at) {
            let ours = self.editor.read(cx).text();
            let other = Some(draft.text.clone());
            self.compare = Some(Compare::new(Subject::Draft(at), ours, other));
            cx.notify();
        }
    }

    pub(super) fn close_compare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.compare = None;
        self.follow = true;
        self.take_focus_back(window, cx);
        cx.notify();
    }

    fn pick(&mut self, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        let subject = self.compare.as_ref().map(|c| c.subject);
        match subject {
            Some(Subject::Conflict) => self.settle_conflict(pick, window, cx),
            Some(Subject::Draft(at)) => {
                let choice = match pick {
                    Pick::Both => DraftChoice::KeepBoth,
                    Pick::Left => DraftChoice::Discard,
                    Pick::Right => DraftChoice::Restore,
                };
                self.settle_draft(at, choice, window, cx);
            }
            None => {}
        }
    }

    fn settle_conflict(&mut self, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        let (None, Some(buffer), Some(compare)) = (&self.busy, &self.buffer, &self.compare) else {
            return;
        };
        let (again, seen) = (buffer.other(cx), compare.other.clone());
        self.busy = Some(cx.spawn_in(window, async move |this, cx| {
            // Bản kia đổi sau khi đã hiện ra thì lựa chọn này là cho một bản khác
            let other = again.await.ok();
            if other != seen {
                this.update_in(cx, |this, window, cx| {
                    this.busy = None;
                    let ours = this.editor.read(cx).text();
                    this.compare = Some(Compare::new(Subject::Conflict, ours, other));
                    let why = s::VERSION_CHANGED.to_owned();
                    this.models.dispatch(ShowError(why), window, cx);
                    cx.notify();
                })
                .ok();
                return;
            }
            let choice = match pick {
                Pick::Both => Choice::KeepBoth,
                Pick::Left => Choice::KeepMine,
                Pick::Right => Choice::KeepOther,
            };
            Self::choose(this, choice, cx).await;
        }));
        cx.notify();
    }

    /// File đã mất: tạo lại từ chữ đang có.
    pub(super) fn recreate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_none() {
            self.busy = Some(cx.spawn_in(window, async move |this, cx| {
                Self::choose(this, Choice::KeepMine, cx).await;
            }));
            cx.notify();
        }
    }

    async fn choose(
        this: gpui::WeakEntity<Self>,
        choice: Choice,
        cx: &mut gpui::AsyncWindowContext,
    ) {
        let done = this.update(cx, |this, cx| {
            this.buffer.as_ref().map(|b| b.choose(choice, cx))
        });
        let Ok(Some(done)) = done else { return };
        let result = done.await;
        this.update_in(cx, |this, window, cx| {
            this.busy = None;
            if this.said(result, window, cx).is_some() {
                this.close_compare(window, cx);
            }
        })
        .ok();
    }

    pub(super) fn settle_draft(
        &mut self,
        at: usize,
        choice: DraftChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (None, Some(buffer), Some(draft)) = (&self.busy, &self.buffer, self.drafts.get(at))
        else {
            return;
        };
        let done = buffer.settle_draft(draft, choice, cx);
        self.busy = Some(cx.spawn_in(window, async move |this, cx| {
            let result = done.await;
            this.update_in(cx, |this, window, cx| {
                this.busy = None;
                if this.said(result, window, cx).is_some() {
                    this.drafts.remove(at);
                    this.close_compare(window, cx);
                }
            })
            .ok();
        }));
        cx.notify();
    }

    pub(super) fn compare_view(
        &self,
        compare: &Compare,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = theme(cx);
        let stack = self.width(cx) < metrics::COMPARE_STACK;
        let title = self.title(cx);
        let busy = self.busy.is_some();
        let draft = matches!(compare.subject, Subject::Draft(_));
        let (body, ours, theirs) = if draft {
            (s::DRAFT_BODY, s::VERSION_FILE, s::DRAFT_VERSION)
        } else {
            (s::CONFLICT_BODY, s::VERSION_MINE, s::VERSION_OTHER)
        };
        let side = |id: &'static str, name: &'static str, parts: Option<&[Part]>, pick| {
            div()
                .v_stack()
                .flex_1()
                .min_w_0()
                .gap(px(space::S8))
                .child(div().text(text::LABEL).child(name))
                .child(
                    div()
                        .id(id)
                        .v_stack()
                        .gap(px(space::S8))
                        .max_h(px(metrics::COMPARE_H))
                        .overflow_y_scroll()
                        .p(px(space::S12))
                        .rounded(px(radius::CARD))
                        .border_1()
                        .border_color(t.border_subtle)
                        .bg(t.bg_surface)
                        .map(|d| match parts {
                            Some(parts) => d.children(parts.iter().map(|p| part(p, cx))),
                            None => d.text_color(t.text_tertiary).child(s::VERSION_UNREADABLE),
                        }),
                )
                .child(
                    div().flex().child(
                        Button::new(SharedString::from(format!("use-{id}")), s::USE_THIS)
                            .disabled(busy || parts.is_none())
                            .on_click(
                                cx.listener(move |this, _, window, cx| this.pick(pick, window, cx)),
                            ),
                    ),
                )
        };
        let left = side("ours", ours, Some(&compare.left), Pick::Left);
        let right = compare.other.as_ref().map(|_| &compare.right[..]);
        let right = side("theirs", theirs, right, Pick::Right);
        div()
            .id("note-compare")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .flex()
            .justify_center()
            .child(
                div()
                    .v_stack()
                    .w_full()
                    .h_auto()
                    .max_w(px(metrics::COMPARE_W))
                    .p(px(space::S24))
                    .gap(px(space::S16))
                    .child(
                        div()
                            .v_stack()
                            .gap(px(space::S4))
                            .child(div().text(text::DIALOG_TITLE).child(s::WHICH_VERSION))
                            .child(div().text_color(t.text_secondary).child(body)),
                    )
                    .child(
                        div()
                            .flex()
                            .when(stack, |d| d.flex_col())
                            .gap(px(space::S16))
                            .child(left)
                            .child(right),
                    )
                    .child(
                        div()
                            .h_row()
                            .flex_wrap()
                            .gap(px(space::S12))
                            .child(
                                Button::new("keep-both", s::KEEP_BOTH)
                                    .primary()
                                    .disabled(busy)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.pick(Pick::Both, window, cx)
                                    })),
                            )
                            .when(draft, |d| {
                                d.child(Button::new("back", s::BACK_TO_NOTE).ghost().on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.close_compare(window, cx)
                                    }),
                                ))
                            })
                            .child(
                                div()
                                    .text(text::SMALL)
                                    .text_color(t.text_tertiary)
                                    .child(s::kept_as(theirs, &title)),
                            ),
                    ),
            )
    }
}

fn part(part: &Part, cx: &gpui::App) -> AnyElement {
    let t = theme(cx);
    match part {
        Part::Same(n) => div()
            .text(text::SMALL)
            .text_color(t.text_tertiary)
            .child(s::same_parts(*n))
            .into_any_element(),
        Part::Differs(block) => div()
            .w_full()
            .px(px(space::S8))
            .py(px(space::S4))
            .rounded(px(radius::ROW))
            .bg(t.accent_soft)
            .child(block.clone())
            .into_any_element(),
    }
}
