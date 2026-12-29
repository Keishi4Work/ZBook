use super::commands::{State, commands};
use crate::actions::*;
use crate::matcher;
use crate::model::Models;
use crate::model::library::Group;
use crate::service::ItemId;
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::menu::float;
use crate::ui::{field, hint, icon, kind_icon, marked};
use gpui::{
    Action, AnyElement, App, AppContext, Context, DismissEvent, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement, IntoElement, ParentElement, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, accesskit::Role, div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{InputEvent, InputState};
use std::ops::Range;

enum Target {
    File(ItemId),
    /// Chuyển sang tìm trong nội dung với chữ đang gõ.
    Content(String),
    NewNote(String),
    Command(Box<dyn Action>),
}

struct Row {
    target: Target,
    icon: Option<IconName>,
    title: SharedString,
    ranges: Vec<Range<usize>>,
    /// Thư mục đang chứa file, để phân biệt hai file cùng tên.
    folder: SharedString,
    meta: SharedString,
}

/// `Ctrl+P` và bảng lệnh `>`.
pub struct QuickOpen {
    models: Models,
    pub input: Entity<InputState>,
    rows: Vec<Row>,
    pub selected: usize,
    /// Câu báo khi không có gì khớp.
    none: Option<&'static str>,
    state: State,
    scroll: ScrollHandle,
}

impl EventEmitter<DismissEvent> for QuickOpen {}

impl Focusable for QuickOpen {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl QuickOpen {
    pub fn new(
        models: Models,
        query: &'static str,
        state: State,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(s::QUICK_PLACEHOLDER)
                .default_value(query)
        });
        let end = query.len();
        input.update(cx, |input, cx| input.set_selected_range(end..end, cx));
        cx.subscribe_in(&input, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::Change) {
                this.search(cx);
            }
        })
        .detach();
        let mut this = Self {
            models,
            input,
            rows: Vec::new(),
            selected: 0,
            none: None,
            state,
            scroll: ScrollHandle::new(),
        };
        this.search(cx);
        this
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        let value = self.input.read(cx).value();
        self.none = None;
        self.rows = match value.trim_start().strip_prefix('>') {
            Some(query) => self.command_rows(query),
            None => self.file_rows(&value, cx),
        };
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    fn command_rows(&mut self, query: &str) -> Vec<Row> {
        let list = commands(self.state);
        let labels: Vec<&str> = list.iter().map(|c| c.label).collect();
        let hits = matcher::rank(&labels, query);
        if hits.is_empty() {
            self.none = Some(s::QUICK_NO_COMMAND);
        }
        let mut list: Vec<Option<_>> = list.into_iter().map(Some).collect();
        hits.into_iter()
            .filter_map(|hit| {
                let command = list[hit.index].take()?;
                Some(Row {
                    target: Target::Command(command.action),
                    icon: Some(command.icon),
                    title: command.label.into(),
                    ranges: hit.ranges,
                    folder: SharedString::default(),
                    meta: command.key.map(key_label).unwrap_or_default().into(),
                })
            })
            .collect()
    }

    fn file_rows(&mut self, query: &str, cx: &App) -> Vec<Row> {
        let library = self.models.library.read(cx);
        let layout = self.models.layout.read(cx);
        let query = query.trim();
        // Chỗ đang thấy: xếp sau khi ô trống, vì người dùng đang ở đó rồi
        let shown = |item: ItemId| {
            if layout.shows_home() {
                return None;
            }
            (0..layout.panes().len())
                .find(|i| layout.active_in(*i).is_some_and(|t| t.kind == item.into()))
        };
        let mut items: Vec<ItemId> = Group::ALL.iter().flat_map(|g| library.items(*g)).collect();
        let used = |item: &ItemId| {
            layout
                .recent
                .iter()
                .position(|i| i == item)
                .unwrap_or(usize::MAX)
        };
        items.sort_by_key(|i| (query.is_empty() && shown(*i).is_some(), used(i)));
        let titles: Vec<SharedString> = items
            .iter()
            .map(|i| library.title(*i).unwrap_or_default())
            .collect();
        let names: Vec<&str> = titles.iter().map(|t| t.as_ref()).collect();
        let now = library.service.now();
        let mut rows: Vec<Row> = matcher::rank(&names, query)
            .into_iter()
            .map(|hit| {
                let item = items[hit.index];
                let meta = match (shown(item), layout.is_split()) {
                    (Some(0), true) => s::OPEN_ON_LEFT.to_owned(),
                    (Some(_), true) => s::OPEN_ON_RIGHT.to_owned(),
                    (Some(_), false) => s::IS_OPEN.to_owned(),
                    _ => match item {
                        ItemId::Pdf(id) => library
                            .pdf(id)
                            .and_then(|p| p.last_page)
                            .map(|p| s::page(p.display()))
                            .unwrap_or_default(),
                        ItemId::Note(id) => library
                            .note(id)
                            .map(|n| s::day(n.modified_ms, &now))
                            .unwrap_or_default(),
                    },
                };
                let folder = library.parent_of(item.into());
                let folder = folder.map(|f| library.folder_path(f));
                Row {
                    target: Target::File(item),
                    icon: None,
                    title: titles[hit.index].clone(),
                    ranges: hit.ranges,
                    folder: folder.unwrap_or_default().into(),
                    meta: meta.into(),
                }
            })
            .collect();
        if query.is_empty() {
            return rows;
        }
        let nothing = rows.is_empty();
        rows.push(Row {
            target: Target::Content(query.to_owned()),
            icon: Some(IconName::ScanSearch),
            title: s::find_content(query).into(),
            ranges: Vec::new(),
            folder: SharedString::default(),
            meta: key_label(keys::SEARCH_PROJECT).into(),
        });
        if nothing {
            self.none = Some(s::QUICK_NONE);
            rows.push(Row {
                target: Target::NewNote(query.to_owned()),
                icon: Some(IconName::Plus),
                title: s::create_note(query).into(),
                ranges: Vec::new(),
                folder: SharedString::default(),
                meta: SharedString::default(),
            });
        }
        rows
    }

    /// Thư mục ghi cạnh từng hàng. Dùng trong test.
    pub fn folders(&self) -> Vec<SharedString> {
        self.rows.iter().map(|r| r.folder.clone()).collect()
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

    fn confirm(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        // Enter đang thuộc về bộ gõ
        if self.input.read(cx).is_composing() {
            return;
        }
        let Some(row) = self.rows.get(self.selected) else {
            return;
        };
        let action: Box<dyn Action> = match &row.target {
            Target::File(item) => Box::new(OpenItem {
                item: *item,
                place,
                keep: true,
            }),
            Target::Content(query) => Box::new(SearchContent(query.clone())),
            Target::NewNote(name) => Box::new(CreateNoteNamed(name.clone())),
            Target::Command(action) => action.boxed_clone(),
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
        let lead = match (&row.target, row.icon) {
            (Target::File(item), _) => kind_icon(*item, size::ICON, cx),
            (_, Some(name)) => icon(name, size::ICON, t.text_secondary),
            _ => return div().into_any_element(),
        };
        div()
            .id(("result", index))
            .test_support()
            .role(Role::ListBoxOption)
            .aria_label(row.title.clone())
            .aria_selected(on)
            .h_row()
            .flex_none()
            .w_full()
            .gap(px(space::S8))
            .h(px(metrics::QUICK_ROW))
            .pl(px(space::S8 + space::S2))
            .pr(px(space::S8))
            .rounded(px(radius::ROW))
            .when(on, |d| d.bg(t.bg_selected))
            .when(!on, |d| d.hover(move |d| d.bg(hover)))
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    this.selected = index;
                    let beside = event.modifiers().secondary(cx) || event.modifiers().alt;
                    let place = if beside {
                        Place::Beside
                    } else {
                        Place::Focused
                    };
                    this.confirm(place, window, cx);
                }),
            )
            .child(lead)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_row()
                    .gap(px(space::S8))
                    .child(div().min_w_0().truncate().child(marked(
                        row.title.clone(),
                        &row.ranges,
                        cx,
                    )))
                    .when(!row.folder.is_empty(), |d| {
                        d.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text(text::SMALL)
                                .text_color(t.text_tertiary)
                                .child(row.folder.clone()),
                        )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .text(text::SMALL)
                    .tabular()
                    .text_color(if on {
                        t.text_secondary
                    } else {
                        t.text_tertiary
                    })
                    .child(row.meta.clone()),
            )
            .into_any_element()
    }
}

impl Render for QuickOpen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let command = self
            .rows
            .first()
            .is_some_and(|r| matches!(r.target, Target::Command(_)))
            || self.none == Some(s::QUICK_NO_COMMAND);
        let foot = div()
            .flex()
            .gap(px(space::S16))
            .pt(px(space::S6))
            .px(px(space::S8 + space::S2))
            .pb(px(space::S2))
            .border_t_1()
            .border_color(t.border_subtle)
            .text(text::SMALL)
            .text_color(t.text_tertiary);
        let foot = if command {
            foot.child(hint(keys::CONFIRM, s::HINT_RUN, cx)).child(hint(
                keys::CANCEL,
                s::HINT_CLOSE,
                cx,
            ))
        } else if self.none.is_some() {
            foot.child(hint(keys::CONFIRM, s::HINT_CHOOSE, cx))
                .child(hint(keys::CANCEL, s::HINT_CLOSE, cx))
        } else {
            foot.child(hint(keys::CONFIRM, s::HINT_OPEN, cx))
                .child(hint(keys::CONFIRM_BESIDE, s::HINT_BESIDE, cx))
                .child(div().flex_1())
                .child(hint(">", s::HINT_COMMANDS, cx))
        };
        let none = self.none.map(|line| {
            div()
                .py(px(space::S8))
                .px(px(space::S8 + space::S2))
                .text_color(t.text_secondary)
                .child(line)
        });
        let step = metrics::QUICK_ROW + metrics::HAIRLINE;
        float(cx)
            .key_context(LIST)
            .id("quick-open")
            .test_support()
            .role(Role::Dialog)
            .aria_label(s::OMNI)
            .occlude()
            .v_stack()
            .gap(px(space::S6))
            .w(px(metrics::QUICK_OPEN_W))
            .p(px(space::S8))
            .text(text::UI)
            .on_action(cx.listener(|this, _: &ListUp, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &ListDown, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &ListConfirm, window, cx| {
                this.confirm(Place::Focused, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ListConfirmBeside, window, cx| {
                this.confirm(Place::Beside, window, cx)
            }))
            .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(DismissEvent)))
            .child(field(
                &self.input,
                s::OMNI,
                Some(IconName::Search),
                window,
                cx,
            ))
            .child(
                div().children(none).child(
                    div()
                        .id("results")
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
                ),
            )
            .child(foot)
    }
}
