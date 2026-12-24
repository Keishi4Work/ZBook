use crate::actions::{Cancel, LIST, ListConfirm, ListDown, ListUp};
use crate::model::Models;
use crate::theme::metrics;
use crate::theme::tokens::space;
use crate::ui::menu::{MenuEntry, float, menu_action, menu_len, menu_list};
use gpui::{
    App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Window,
    accesskit::Role, div, px,
};
use gpui_kit::TestSupportExt;

/// Menu ngữ cảnh. Đóng rồi mới gửi action, để focus đã về chỗ cũ.
pub struct ContextMenu {
    models: Models,
    entries: Vec<MenuEntry>,
    selected: Option<usize>,
    width: f32,
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for ContextMenu {}

impl Focusable for ContextMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ContextMenu {
    pub fn new(
        models: Models,
        entries: Vec<MenuEntry>,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            models,
            entries,
            selected: None,
            width,
            focus: cx.focus_handle(),
        }
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let len = menu_len(&self.entries) as isize;
        if len == 0 {
            return;
        }
        let from = self
            .selected
            .map_or(if by > 0 { -1 } else { len }, |i| i as isize);
        self.selected = Some((from + by).rem_euclid(len) as usize);
        cx.notify();
    }

    fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = menu_action(&self.entries, index) else {
            return;
        };
        cx.emit(DismissEvent);
        let root = self.models.root.clone();
        window.defer(cx, move |window, cx| {
            root.dispatch_action(&*action, window, cx)
        });
    }
}

impl Render for ContextMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.weak_entity();
        let hover = {
            let this = this.clone();
            move |index: usize, _: &mut Window, cx: &mut App| {
                this.update(cx, |this, cx| {
                    if this.selected != Some(index) {
                        this.selected = Some(index);
                        cx.notify();
                    }
                })
                .ok();
            }
        };
        let choose = move |index: usize, window: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| this.choose(index, window, cx))
                .ok();
        };
        div()
            .track_focus(&self.focus)
            .key_context(LIST)
            .id("menu")
            .test_support()
            .role(Role::Menu)
            .on_action(cx.listener(|this, _: &ListUp, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &ListDown, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &ListConfirm, window, cx| {
                if let Some(index) = this.selected {
                    this.choose(index, window, cx);
                }
            }))
            .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(DismissEvent)))
            .child(
                float(cx)
                    .occlude()
                    .w(px(self.width))
                    .p(px(space::S4))
                    .children(menu_list(&self.entries, self.selected, cx, hover, choose)),
            )
    }
}

/// Bề rộng mặc định của menu.
pub const WIDTH: f32 = metrics::MENU_W;
