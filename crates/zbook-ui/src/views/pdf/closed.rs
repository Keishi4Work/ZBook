//! Chưa mở được file: ô nhập mật khẩu ngay trong pane, hoặc lý do hỏng (ui/pdf.md mục 6).

use super::{Load, OpenError, PdfView};
use crate::actions::RemoveItem;
use crate::model::library::Unlocked;
use crate::service::{DocStatus, ItemId};
use crate::strings as s;
use crate::theme::tokens::{size, space, text};
use crate::theme::{IconName, StyledExt, inset, metrics, theme};
use crate::ui::field::field;
use crate::ui::{Button, icon};
use gpui::{
    AnyElement, AppContext, Context, Div, Entity, Focusable, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Subscription, Window,
    accesskit::Role, div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{InputEvent, InputState};
use std::time::Duration;

/// Nút "Thử mở lại" nghỉ chừng này: file hỏng thật thì worker cũng báo trong vài trăm mili giây.
const TRYING: Duration = Duration::from_secs(2);

/// Ô nhập mật khẩu của file đang khóa.
pub(super) struct Lock {
    input: Entity<InputState>,
    /// Mật khẩu vừa gõ bị từ chối, chưa gõ lại.
    wrong: bool,
    /// Đang thử mở bằng mật khẩu vừa gõ.
    pub trying: bool,
    _heard: Subscription,
}

impl PdfView {
    /// Lượt mở vừa xong.
    pub(super) fn opened(
        &mut self,
        tried_password: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if tried_password && matches!(self.load, Load::Ready) {
            let doc = self.doc;
            (self.models.library).update(cx, |_, cx| cx.emit(Unlocked(doc)));
        }
        match self.load {
            Load::Failed(OpenError::NeedsPassword | OpenError::WrongPassword) => {
                self.ask_password(tried_password, window, cx)
            }
            _ => {
                let lock = self.lock.take();
                if lock.is_some_and(|l| l.input.focus_handle(cx).is_focused(window)) {
                    window.focus(&self.focus, cx);
                }
            }
        }
    }

    fn ask_password(&mut self, wrong: bool, window: &mut Window, cx: &mut Context<Self>) {
        let lock = self.lock.get_or_insert_with(|| {
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder(s::PASSWORD)
            });
            let heard = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.unlock(window, cx),
                InputEvent::Change => {
                    if let Some(lock) = &mut this.lock {
                        lock.wrong = false;
                    }
                    cx.notify();
                }
                _ => cx.notify(),
            });
            Lock {
                input,
                wrong: false,
                trying: false,
                _heard: heard,
            }
        });
        lock.trying = false;
        lock.wrong |= wrong;
        if wrong {
            // Gõ lại là thay luôn mật khẩu sai
            lock.input
                .update(cx, |input, cx| input.select_all(window, cx));
        }
        self.focus_lock(window, cx);
    }

    /// Bàn phím vào pane của file đang khóa thì vào thẳng ô nhập.
    pub(super) fn focus_lock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(lock) = &self.lock
            && self.focus.is_focused(window)
        {
            lock.input.update(cx, |input, cx| input.focus(window, cx));
        }
    }

    fn unlock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(lock) = self.lock.as_mut().filter(|lock| !lock.trying) else {
            return;
        };
        let password = lock.input.read(cx).value();
        if password.is_empty() {
            return lock.input.update(cx, |input, cx| input.focus(window, cx));
        }
        lock.trying = true;
        self.open_file(Some(password.into()), window, cx);
        cx.notify();
    }

    /// Nút "Thử mở lại" của file hỏng.
    fn reopen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.status, DocStatus::Broken(_)) {
            // Việc nền thử trước, vì file có thể từng làm sập nó. Mở được thì trạng thái đổi và trang tự hiện
            self.source.reopen(self.doc);
            self.trying_again = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(TRYING).await;
                this.update(cx, |this, cx| {
                    this.trying_again = None;
                    cx.notify();
                })
                .ok();
            }));
            cx.notify();
        } else {
            self.open_file(None, window, cx);
        }
    }

    pub(super) fn message(
        &self,
        error: &OpenError,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let t = theme(cx);
        let title = |title: &'static str| div().text(text::DIALOG_TITLE).child(title);
        let body = |body: SharedString| div().text_color(t.text_secondary).child(body);
        let head = |title: Div, body: Div| {
            (div().v_stack().gap(px(space::S4)))
                .items_center()
                .child(title)
                .child(body)
        };
        let frame = |name: IconName, color| {
            div()
                .v_stack()
                .items_center()
                .gap(px(space::S12))
                .w_full()
                .max_w(px(metrics::MESSAGE_W))
                .px(px(space::S24))
                .text_center()
                .child(icon(name, metrics::ICON_LG, color))
        };
        let inside = match error {
            OpenError::Missing => {
                let path = self.item(cx).map(|p| p.path.display().to_string());
                let path = body(path.unwrap_or_default().into());
                frame(IconName::FileQuestion, t.warning).child(head(title(s::FILE_MISSING), path))
            }
            OpenError::Broken(why) => {
                let item = ItemId::Pdf(self.doc);
                let remove = Button::new("remove", s::REMOVE_PDF).on_click(cx.listener(
                    move |this, _, window, cx| this.models.dispatch(RemoveItem(item), window, cx),
                ));
                let trying = self.trying_again.is_some();
                let again = Button::new("reopen", if trying { s::TRYING } else { s::TRY_AGAIN })
                    .primary()
                    .disabled(trying)
                    .on_click(cx.listener(|this, _, window, cx| this.reopen(window, cx)));
                frame(IconName::FileX, t.danger)
                    .child(head(title(s::FILE_BROKEN), body(s::sentence(why).into())))
                    .child(
                        div()
                            .flex()
                            .gap(px(space::S8))
                            .mt(px(space::S4))
                            .child(remove)
                            .child(again),
                    )
            }
            OpenError::NeedsPassword | OpenError::WrongPassword => {
                let wrong = self.lock.as_ref().is_some_and(|lock| lock.wrong);
                frame(IconName::Lock, t.text_secondary)
                    .child(title(s::PASSWORD_TITLE))
                    .children((self.lock.as_ref()).map(|lock| self.password(lock, window, cx)))
                    .child(match wrong {
                        true => div()
                            .id("wrong-password")
                            .test_support()
                            .role(Role::Alert)
                            .aria_label(s::PASSWORD_WRONG)
                            .text_color(t.danger)
                            .child(s::PASSWORD_WRONG)
                            .into_any_element(),
                        false => body(s::PASSWORD_WHY.into()).into_any_element(),
                    })
            }
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(inside)
            .into_any_element()
    }

    fn password(&self, lock: &Lock, window: &Window, cx: &Context<Self>) -> Div {
        let danger = theme(cx).danger;
        div()
            .h_row()
            .gap(px(space::S8))
            .w_full()
            .max_w(px(metrics::PASSWORD_W))
            .child(
                field(&lock.input, s::PASSWORD, None, window, cx)
                    .when(lock.wrong, |d| d.shadow(inset(danger, metrics::FOCUS_LINE))),
            )
            .child(
                Button::new("unlock", s::UNLOCK)
                    .primary()
                    .height(size::INPUT)
                    .disabled(lock.trying)
                    .on_click(cx.listener(|this, _, window, cx| this.unlock(window, cx))),
            )
    }
}
