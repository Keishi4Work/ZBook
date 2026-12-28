//! Hộp "Chuyển vào thư mục": lọc theo tên, hoặc gõ tên mới để tạo.

use crate::actions::*;
use crate::matcher;
use crate::model::Models;
use crate::model::tree::Spot;
use crate::service::Entry;
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::menu::float;
use crate::ui::{field, hint, icon, marked};
use gpui::{
    Action, AnyElement, App, AppContext, Context, DismissEvent, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement, IntoElement, ParentElement, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, accesskit::Role, div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{InputEvent, InputState};
use std::ops::Range;
use zbook_core::FolderId;

enum Target {
    Folder(FolderId),
    Outside,
    New(String),
}

struct Row {
    target: Target,
    title: SharedString,
    ranges: Vec<Range<usize>>,
}

pub struct MoveToView {
    models: Models,
    entries: Vec<Entry>,
    title: SharedString,
    pub input: Entity<InputState>,
    rows: Vec<Row>,
    selected: usize,
    scroll: ScrollHandle,
}

impl EventEmitter<DismissEvent> for MoveToView {}

impl Focusable for MoveToView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl MoveToView {
    pub fn new(
        models: Models,
        entries: Vec<Entry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(s::MOVE_PLACEHOLDER));
        cx.subscribe_in(&input, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::Change) {
                this.search(cx);
            }
        })
        .detach();
        let library = models.library.read(cx);
        let first = entries.first().and_then(|e| library.entry_title(*e));
        let title = s::move_title(entries.len(), &first.unwrap_or_default()).into();
        let mut this = Self {
            models,
            entries,
            title,
            input,
            rows: Vec::new(),
            selected: 0,
            scroll: ScrollHandle::new(),
        };
        this.search(cx);
        this
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let value = self.input.read(cx).value();
        let query = value.trim();
        let library = self.models.library.read(cx);
        let all: Vec<_> = library.folders().iter().map(|f| f.id).collect();
        // Chỗ đang nằm và chỗ không vào được thì không liệt kê
        let folders: Vec<FolderId> = (library.tree(&all).iter())
            .filter_map(|row| row.entry.folder())
            .filter(|id| {
                let to = Some(*id);
                self.entries.iter().all(|e| library.fits(*e, to))
                    && !library.plan(&self.entries, Spot::Into(to)).is_empty()
            })
            .collect();
        let paths: Vec<String> = folders.iter().map(|id| library.folder_path(*id)).collect();
        let names: Vec<&str> = paths.iter().map(String::as_str).collect();
        let mut rows = Vec::new();
        let inside = !(library.plan(&self.entries, Spot::Into(None))).is_empty();
        if query.is_empty() && inside {
            rows.push(Row {
                target: Target::Outside,
                title: s::OUTSIDE.into(),
                ranges: Vec::new(),
            });
        }
        rows.extend(matcher::rank(&names, query).into_iter().map(|hit| Row {
            target: Target::Folder(folders[hit.index]),
            title: paths[hit.index].clone().into(),
            ranges: hit.ranges,
        }));
        let mut top = library.children(None).into_iter();
        let taken = top.any(|e| {
            e.folder()
                .and_then(|id| library.folder(id))
                .is_some_and(|f| f.name.as_ref() == query)
        });
        if !query.is_empty() && !taken {
            rows.push(Row {
                target: Target::New(query.to_owned()),
                title: s::create_folder(query).into(),
                ranges: Vec::new(),
            });
        }
        self.rows = rows;
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    /// Tên các hàng, theo thứ tự hiện. Dùng trong test.
    pub fn titles(&self) -> Vec<SharedString> {
        self.rows.iter().map(|r| r.title.clone()).collect()
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let len = self.rows.len() as isize;
        if len > 0 {
            self.selected = (self.selected as isize + by).rem_euclid(len) as usize;
            self.scroll.scroll_to_item(self.selected);
            cx.notify();
        }
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Enter đang thuộc về bộ gõ
        if self.input.read(cx).is_composing() {
            return;
        }
        let Some(row) = self.rows.get(self.selected) else {
            return;
        };
        let entries = self.entries.clone();
        let action: Box<dyn Action> = match &row.target {
            Target::Folder(id) => Box::new(PlaceEntries {
                entries,
                to: Some(*id),
            }),
            Target::Outside => Box::new(PlaceEntries { entries, to: None }),
            Target::New(name) => Box::new(MakeFolder {
                name: Some(name.clone()),
                parent: None,
                entries,
            }),
        };
        cx.emit(DismissEvent);
        let root = self.models.root.clone();
        window.defer(cx, move |window, cx| {
            root.dispatch_action(&*action, window, cx)
        });
    }

    fn row(&self, index: usize, row: &Row, cx: &Context<Self>) -> AnyElement {
        let t = theme(cx);
        let on = index == self.selected;
        let hover = t.bg_hover;
        let lead = match row.target {
            Target::Folder(_) => IconName::Folder,
            Target::Outside => IconName::ArrowLeft,
            Target::New(_) => IconName::FolderPlus,
        };
        div()
            .id(("move-to", index))
            .test_support()
            .role(Role::ListBoxOption)
            .aria_label(row.title.clone())
            .aria_selected(on)
            .h_row()
            .flex_none()
            .w_full()
            .gap(px(space::S8))
            .h(px(metrics::QUICK_ROW))
            .px(px(space::S8 + space::S2))
            .rounded(px(radius::ROW))
            .when(on, |d| d.bg(t.bg_selected))
            .when(!on, |d| d.hover(move |d| d.bg(hover)))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.selected = index;
                this.confirm(window, cx);
            }))
            .child(icon(lead, size::ICON, t.text_secondary))
            .child(div().flex_1().min_w_0().truncate().child(marked(
                row.title.clone(),
                &row.ranges,
                cx,
            )))
            .into_any_element()
    }
}

impl Render for MoveToView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let line = |text: SharedString| {
            div()
                .py(px(space::S4))
                .px(px(space::S8 + space::S2))
                .text_color(t.text_secondary)
                .child(div().truncate().child(text))
        };
        let step = metrics::QUICK_ROW + metrics::HAIRLINE;
        float(cx)
            .key_context(LIST)
            .id("move-to")
            .test_support()
            .role(Role::Dialog)
            .aria_label(self.title.clone())
            .occlude()
            .v_stack()
            .gap(px(space::S6))
            .w(px(metrics::QUICK_OPEN_W))
            .p(px(space::S8))
            .text(text::UI)
            .on_action(cx.listener(|this, _: &ListUp, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &ListDown, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &ListConfirm, window, cx| this.confirm(window, cx)))
            .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(DismissEvent)))
            .child(line(self.title.clone()))
            .child(field(
                &self.input,
                s::MOVE_PLACEHOLDER,
                Some(IconName::Folder),
                window,
                cx,
            ))
            .when(self.rows.is_empty(), |d| {
                d.child(line(s::MOVE_NOWHERE.into()))
            })
            .child(
                div()
                    .id("move-results")
                    .role(Role::ListBox)
                    .v_stack()
                    .gap(px(size::DIVIDER))
                    .max_h(px(step * metrics::QUICK_VISIBLE as f32))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(
                        self.rows
                            .iter()
                            .enumerate()
                            .map(|(i, row)| self.row(i, row, cx)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(space::S16))
                    .pt(px(space::S6))
                    .px(px(space::S8 + space::S2))
                    .pb(px(space::S2))
                    .border_t_1()
                    .border_color(t.border_subtle)
                    .text(text::SMALL)
                    .text_color(t.text_tertiary)
                    .child(hint(keys::CONFIRM, s::HINT_MOVE, cx))
                    .child(hint(keys::CANCEL, s::HINT_CLOSE, cx)),
            )
    }
}
