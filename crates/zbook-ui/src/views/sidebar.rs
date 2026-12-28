use super::jobs::{Foot, foot};
use super::lights::{lights, watch_voice};
use super::search_panel::{PanelEvent, SearchPanel};
use crate::actions::*;
use crate::model::drag::Source;
use crate::model::library::Group;
use crate::model::{Layout, Models};
use crate::service::{DocStatus, ItemId, PdfItem};
use crate::strings as s;
use crate::theme::tokens::{motion, radius, size, space, text};
use crate::theme::tween::Tween;
use crate::theme::{IconName, StyledExt, inset, metrics, still, theme};
use crate::ui::field::bare_input;
use crate::ui::{
    Button, IconButton, KeepFocus, Tip, Wood, icon, kind_icon, link, progress, ring, spinner, wood,
};
use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Pixels,
    Point, Render, ScrollStrategy, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Subscription, UniformListScrollHandle, Window, accesskit::Role, canvas, div,
    prelude::FluentBuilder, px, uniform_list,
};
use gpui_kit::TestSupportExt;
use gpui_kit::base::ObservedElement;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::Scrollbar;
use std::collections::HashMap;
use zbook_core::ProjectId;

pub enum SidebarEvent {
    /// Mở menu ngữ cảnh của một hàng.
    Menu { item: ItemId, at: Point<Pixels> },
    /// Chốt tên. `then_open`: vừa tạo ghi chú và bấm Enter.
    Rename {
        item: ItemId,
        name: String,
        then_open: bool,
    },
    /// Bỏ hoặc chốt tên bằng Esc: trả focus.
    Done,
    /// Chuyển bàn phím sang tài liệu.
    Read,
}

struct Editing {
    item: ItemId,
    input: Entity<InputState>,
    /// Ghi chú vừa tạo bằng nút `+`.
    fresh: bool,
    _events: Subscription,
}

/// Hàng đang trượt về chỗ mới sau khi thả.
struct Slide {
    /// Số bước mỗi hàng còn cách chỗ mới.
    from: HashMap<ItemId, f32>,
    part: Tween<f32>,
}

pub struct Sidebar {
    models: Models,
    focus: FocusHandle,
    /// Hàng đang chọn bằng bàn phím.
    pub cursor: Option<ItemId>,
    /// File đang mở lần cuối con trỏ chạy theo.
    followed: Option<ItemId>,
    hovered: Option<ItemId>,
    /// Hàng đang mở menu, vẫn tô nền khi chuột đã rời đi.
    pub menu_for: Option<ItemId>,
    /// Bảng Việc nền đang mở ngay trên chân sidebar.
    pub jobs_open: bool,
    /// Hẹp quá thì nút Cài đặt chỉ còn icon, nhường chỗ cho các nút trạng thái.
    pub narrow: bool,
    editing: Option<Editing>,
    slide: Option<Slide>,
    folds: [Option<Tween<f32>>; 2],
    scroll: [UniformListScrollHandle; 2],
    items: [Vec<ItemId>; 2],
    /// Bảng tìm; giữ lại sau khi đóng để lần sau còn chữ cũ.
    panel: Option<(ProjectId, Entity<SearchPanel>, Subscription)>,
    searching: bool,
}

impl EventEmitter<SidebarEvent> for Sidebar {}

impl Focusable for Sidebar {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Sidebar {
    pub fn new(models: Models, cx: &mut Context<Self>) -> Self {
        cx.observe(&models.library, |this, _, cx| {
            this.sync(cx);
            cx.notify();
        })
        .detach();
        cx.observe(&models.layout, |this, layout, cx| {
            this.follow(layout, cx);
            cx.notify();
        })
        .detach();
        cx.observe(&models.drag, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.ai, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.setup, |_, _, cx| cx.notify()).detach();
        watch_voice(&models, cx);
        let mut this = Self {
            focus: cx.focus_handle(),
            cursor: None,
            followed: None,
            hovered: None,
            menu_for: None,
            jobs_open: false,
            narrow: false,
            editing: None,
            slide: None,
            folds: [None, None],
            scroll: Default::default(),
            items: Default::default(),
            panel: None,
            searching: false,
            models,
        };
        this.sync(cx);
        this
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let now = self.models.library.read(cx).project_id();
        // Sang project khác thì kết quả cũ không còn nghĩa
        if let Some((of, panel, _)) = &mut self.panel
            && Some(*of) != now
        {
            match now {
                Some(now) if panel.read(cx).spans_projects() => {
                    *of = now;
                    panel
                        .clone()
                        .update(cx, |panel, cx| panel.moved_to(now, cx));
                }
                _ => {
                    self.panel = None;
                    self.searching = false;
                }
            }
        }
        let library = self.models.library.read(cx);
        self.items = Group::ALL.map(|g| library.items(g));
        let all = |i: &ItemId| self.items[Group::of(*i).index()].contains(i);
        self.cursor = self.cursor.filter(all);
        self.hovered = self.hovered.filter(all);
        if self.editing.as_ref().is_some_and(|e| !all(&e.item)) {
            self.editing = None;
        }
    }

    /// Con trỏ bàn phím đi theo file đang mở, chỉ khi file đó vừa đổi.
    fn follow(&mut self, layout: Entity<Layout>, cx: &mut Context<Self>) {
        let active = layout.read(cx).active_item();
        if active == std::mem::replace(&mut self.followed, active) {
            return;
        }
        if let Some(item) = active {
            self.cursor = Some(item);
            self.reveal(item);
        }
    }

    fn reveal(&self, item: ItemId) {
        let group = Group::of(item).index();
        if let Some(at) = self.items[group].iter().position(|i| *i == item) {
            self.scroll[group].scroll_to_item(at, ScrollStrategy::Nearest);
        }
    }

    pub fn select(&mut self, item: ItemId, cx: &mut Context<Self>) {
        self.cursor = Some(item);
        self.reveal(item);
        cx.notify();
    }

    /// Các hàng đang thấy, từ trên xuống.
    fn visible(&self, cx: &App) -> Vec<ItemId> {
        let folded = self.models.layout.read(cx).folded;
        Group::ALL
            .into_iter()
            .filter(|g| !folded[g.index()])
            .flat_map(|g| self.items[g.index()].iter().copied())
            .collect()
    }

    /// Góc dưới trái của một hàng, để đặt menu khi mở bằng bàn phím.
    pub fn row_corner(&self, item: ItemId) -> Point<Pixels> {
        let group = Group::of(item).index();
        let at = self.items[group].iter().position(|i| *i == item);
        let geometry = self.models.geometry.borrow();
        let list = &geometry.lists[group];
        let x = list.view.map_or(px(0.), |v| v.left()) + px(space::S32);
        let row = (at.unwrap_or(0) + 1) as f32 * metrics::ROW_STEP;
        gpui::point(x, list.top + px(row))
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let rows = self.visible(cx);
        if rows.is_empty() {
            return;
        }
        let at = self
            .cursor
            .and_then(|c| rows.iter().position(|i| *i == c))
            .map_or(if by > 0 { 0 } else { rows.len() - 1 }, |i| {
                i.saturating_add_signed(by).min(rows.len() - 1)
            });
        self.select(rows[at], cx);
    }

    fn open_cursor(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        // Enter là mở hẳn và chuyển sang đọc, khác với bấm chuột một lần là xem trước
        if let Some(item) = self.cursor {
            let keep = true;
            self.models
                .dispatch(OpenItem { item, place, keep }, window, cx);
        }
    }

    /// Các hàng trượt từ chỗ cũ về chỗ mới trong 160 ms.
    pub fn slide(&mut self, before: &[ItemId], group: Group, cx: &mut Context<Self>) {
        if still(cx) {
            return;
        }
        let after = self.models.library.read(cx).items(group);
        let from: HashMap<ItemId, f32> = after
            .iter()
            .enumerate()
            .filter_map(|(new, item)| {
                let old = before.iter().position(|i| i == item)?;
                (old != new).then_some((*item, old as f32 - new as f32))
            })
            .collect();
        if !from.is_empty() {
            let now = cx.background_executor().now();
            self.slide = Some(Slide {
                from,
                part: Tween::new(1.0, 0.0, motion::MOVE, now),
            });
            cx.notify();
        }
    }

    pub fn toggle_fold(&mut self, group: Group, cx: &mut Context<Self>) {
        let folded = !self.models.layout.read(cx).folded[group.index()];
        self.set_fold(group, folded, cx);
    }

    fn set_fold(&mut self, group: Group, folded: bool, cx: &mut Context<Self>) {
        let index = group.index();
        if self.models.layout.read(cx).folded[index] == folded {
            return;
        }
        if !still(cx) {
            let (from, to) = if folded { (1.0, 0.0) } else { (0.0, 1.0) };
            let now = cx.background_executor().now();
            self.folds[index] = Some(Tween::new(from, to, motion::MOVE, now));
        }
        self.models
            .layout
            .update(cx, |l, cx| l.set_folded(index, folded, cx));
    }

    /// Đổi tên tại chỗ.
    pub fn edit(&mut self, item: ItemId, fresh: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(title) = self.models.library.read(cx).title(item) else {
            return;
        };
        self.set_fold(Group::of(item), false, cx);
        let input = cx.new(|cx| InputState::new(window, cx).default_value(title));
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        let events = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.commit(true, window, cx),
            InputEvent::Blur => this.commit(false, window, cx),
            _ => {}
        });
        self.select(item, cx);
        self.editing = Some(Editing {
            item,
            input,
            fresh,
            _events: events,
        });
        cx.notify();
    }

    fn commit(&mut self, enter: bool, _: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.editing.take() else {
            return;
        };
        let name = edit.input.read(cx).value().trim().to_owned();
        cx.emit(SidebarEvent::Rename {
            item: edit.item,
            name,
            then_open: enter && edit.fresh,
        });
        cx.notify();
    }

    /// Esc: giữ tên cũ, hoặc tên mặc định của ghi chú vừa tạo.
    pub fn cancel_edit(&mut self, cx: &mut Context<Self>) -> bool {
        let was = self.editing.take().is_some();
        if was {
            cx.emit(SidebarEvent::Done);
            cx.notify();
        }
        was
    }

    /// Mở bảng tìm trong nội dung, đặt bàn phím vào ô tìm.
    pub fn open_search(
        &mut self,
        query: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.models.library.read(cx).project_id() else {
            return;
        };
        self.editing = None;
        self.searching = true;
        let (_, panel, _) = self.panel.get_or_insert_with(|| {
            let models = self.models.clone();
            let panel = cx.new(|cx| SearchPanel::new(models, window, cx));
            let events = cx.subscribe(&panel, |this, _, event, cx| match event {
                PanelEvent::Close => {
                    this.searching = false;
                    cx.emit(SidebarEvent::Done);
                    cx.notify();
                }
                PanelEvent::Read => cx.emit(SidebarEvent::Read),
            });
            (project, panel, events)
        });
        panel
            .clone()
            .update(cx, |panel, cx| panel.enter(query, window, cx));
        cx.notify();
    }

    pub fn search_panel(&self) -> Option<&Entity<SearchPanel>> {
        self.panel.as_ref().map(|p| &p.1).filter(|_| self.searching)
    }

    /// Esc khi bàn phím đang ở trong bảng tìm.
    pub fn cancel_search(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        let Some(panel) = self.search_panel().cloned() else {
            return false;
        };
        let here = self.focus.contains_focused(window, cx);
        if here {
            panel.update(cx, |panel, cx| panel.escape(cx));
        }
        here
    }

    pub fn is_editing(&self) -> bool {
        self.editing.is_some()
    }

    fn open_menu(&mut self, item: ItemId, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.cursor = Some(item);
        self.menu_for = Some(item);
        cx.emit(SidebarEvent::Menu { item, at });
        cx.notify();
    }

    // Vẽ

    fn search(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let t = theme(cx);
        let (ring, border) = (t.focus_ring(), t.border_subtle);
        div().p(px(space::S8)).child(
            div()
                .id("search-project")
                .test_support()
                .role(Role::Button)
                .aria_label(s::FIND_IN_PROJECT)
                .tab_index(0)
                .keep_focus()
                .h_row()
                .gap(px(space::S8))
                .h(px(size::BUTTON))
                .pl(px(space::S8 + space::S2))
                .pr(px(space::S8))
                .rounded(px(radius::CONTROL))
                .bg(t.bg_sunken)
                .shadow(crate::ui::wood::carved(cx))
                .border_1()
                .border_color(gpui::transparent_black())
                .hover(move |d| d.border_color(border))
                .focus_visible(move |d| d.shadow(ring))
                .text_color(t.text_tertiary)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.models.dispatch(SearchProject, window, cx)
                }))
                .child(icon(IconName::Search, size::ICON, t.text_secondary))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(s::FIND_IN_PROJECT),
                )
                .child(
                    div()
                        .flex_none()
                        .text(text::SMALL)
                        .child(key_label(keys::SEARCH_PROJECT)),
                ),
        )
    }

    fn summary(&self, cx: &Context<Self>) -> Option<ObservedElement<Stateful<Div>>> {
        let (read, total) = self.models.library.read(cx).totals();
        if total == 0 {
            return None;
        }
        let t = theme(cx);
        let ring = t.focus_ring();
        let (left, right) = if read > 0 {
            (
                s::read_of(read, total),
                format!("{}%", crate::service::percent(read, total)),
            )
        } else {
            (s::NOT_STARTED.to_owned(), s::pages(total))
        };
        Some(
            div()
                .id("project-progress")
                .test_support()
                .role(Role::Button)
                .aria_label(s::SEE_PROGRESS)
                .tab_index(0)
                .keep_focus()
                .v_stack()
                .gap(px(space::S6))
                .h(px(metrics::SIDE_PROGRESS_H))
                .pt(px(space::S4))
                .px(px(space::S12 + space::S2))
                .focus_visible(move |d| d.shadow(ring))
                .on_click(
                    cx.listener(|this, _, window, cx| {
                        this.models.dispatch(OpenProgress, window, cx)
                    }),
                )
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text(text::SMALL)
                        .tabular()
                        .text_color(t.text_tertiary)
                        .child(left)
                        .child(right),
                )
                .when(read > 0, |d| {
                    d.child(progress(read as f32 / total as f32, cx))
                }),
        )
    }

    fn header(&self, group: Group, cx: &Context<Self>) -> impl IntoElement + use<> {
        let t = theme(cx);
        let folded = self.models.layout.read(cx).folded[group.index()];
        let (label, add, id) = match group {
            Group::Pdf => (s::PDF, s::ADD_PDF, "add-pdf"),
            Group::Note => (s::NOTES, s::NEW_NOTE, "add-note"),
        };
        let ring = t.focus_ring();
        div()
            .h_row()
            .flex_none()
            .h(px(metrics::GROUP_H))
            .pl(px(space::S8))
            .pr(px(space::S4))
            .child(
                div()
                    .id(("fold", group.index()))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(label)
                    .aria_expanded(!folded)
                    .tab_index(0)
                    .keep_focus()
                    .h_row()
                    .flex_1()
                    .h_full()
                    .gap(px(space::S4))
                    .rounded(px(radius::ROW))
                    .focus_visible(move |d| d.shadow(ring))
                    .text(text::LABEL)
                    .semibold()
                    .text_color(t.text_secondary)
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_fold(group, cx)))
                    .child(icon(
                        if folded {
                            IconName::ChevronRight
                        } else {
                            IconName::ChevronDown
                        },
                        metrics::ICON_SM,
                        t.text_secondary,
                    ))
                    .child(label)
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::NORMAL)
                            .tabular()
                            .text_color(t.text_tertiary)
                            .child(self.items[group.index()].len().to_string()),
                    ),
            )
            .child(
                IconButton::new(id, IconName::Plus, add)
                    .small()
                    .on_click(cx.listener(move |this, _, window, cx| match group {
                        Group::Pdf => this.models.dispatch(AddPdfs, window, cx),
                        Group::Note => this.models.dispatch(NewNoteInline, window, cx),
                    })),
            )
    }

    fn row(&self, item: ItemId, index: usize, window: &Window, cx: &Context<Self>) -> AnyElement {
        let t = theme(cx);
        let library = self.models.library.read(cx);
        let layout = self.models.layout.read(cx);
        let Some(title) = library.title(item) else {
            return div().into_any_element();
        };
        if let Some(edit) = self.editing.as_ref().filter(|e| e.item == item) {
            return self.edit_row(edit, cx);
        }
        let selected = layout.active_item() == Some(item);
        let open = !layout.shows_home()
            && (0..layout.panes().len()).any(|i| {
                layout
                    .active_in(i)
                    .is_some_and(|tab| tab.kind == item.into())
            });
        let hovered = self.menu_for == Some(item) || self.hovered == Some(item);
        let dragging = self.models.drag.read(cx).item() == Some(item);
        let flagged = library.flagged == Some(item);
        let cursor = self.cursor == Some(item)
            && self.focus.is_focused(window)
            && window.last_input_was_keyboard();
        let pdf = match item {
            ItemId::Pdf(id) => library.pdf(id),
            ItemId::Note(_) => None,
        };
        let missing = pdf.is_some_and(|p| p.status == DocStatus::Missing);
        let away = pdf.is_some_and(|p| matches!(p.status, DocStatus::DriveOff(_)));
        let offset = self.slide.as_ref().map_or(0.0, |slide| {
            slide.from.get(&item).copied().unwrap_or(0.0)
                * slide.part.value(cx.background_executor().now())
                * metrics::ROW_STEP
        });

        let hover = t.bg_hover;
        let name = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .when(selected || open, |d| d.medium())
            .when(missing, |d| d.text_color(t.text_tertiary).line_through())
            .when(away, |d| d.text_color(t.text_secondary))
            .child(title.clone());
        let actions = hovered && !dragging && (!missing || self.menu_for == Some(item));
        let trailing = if actions {
            Some(
                IconButton::new(("more", index), IconName::Ellipsis, s::row_actions(&title))
                    .small()
                    .icon_size(size::ICON)
                    .no_tip()
                    .pressed(self.menu_for == Some(item))
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        this.open_menu(item, event.position(), cx)
                    }))
                    .into_any_element(),
            )
        } else {
            pdf.and_then(|p| self.meta(p, selected, cx))
        };

        let press_label = title.clone();
        let row = div()
            .id((if item.is_pdf() { "pdf" } else { "note" }, index))
            .test_support()
            .role(Role::TreeItem)
            .aria_label(title)
            .aria_selected(selected)
            .relative()
            .top(px(offset))
            .h_row()
            .w_full()
            .h(px(size::ROW))
            .gap(px(space::S8))
            .pl(px(space::S8 + space::S2))
            .pr(px(if actions { space::S2 } else { space::S8 }))
            .rounded(px(radius::ROW))
            .when(hovered && !selected, |d| d.bg(hover))
            .when(selected, |d| d.bg(t.bg_selected))
            .when(dragging, |d| d.opacity(metrics::LIFTED))
            .when(flagged || cursor, |d| {
                d.shadow(inset(t.accent, metrics::FOCUS_LINE))
            })
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                let next = if *over {
                    Some(item)
                } else {
                    this.hovered.filter(|i| *i != item)
                };
                if this.hovered != next {
                    this.hovered = next;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus, cx);
                    this.cursor = Some(item);
                    if !event.modifiers.alt {
                        let label = press_label.clone();
                        this.models.drag.update(cx, |drag, _| {
                            drag.press(Source::Row { item, index }, label, event.position)
                        });
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.open_menu(item, event.position, cx)
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                let place = if event.modifiers().alt {
                    Place::Beside
                } else {
                    Place::Focused
                };
                let keep = event.click_count() > 1 || place == Place::Beside;
                this.models
                    .dispatch(OpenItem { item, place, keep }, window, cx);
            }))
            .child(kind_icon(item, size::ICON, cx))
            .child(name)
            .children(trailing);
        div()
            .h(px(metrics::ROW_STEP))
            .w_full()
            .px(px(metrics::LIST_PAD))
            .child(row)
            .into_any_element()
    }

    /// Chữ bên phải của hàng, theo thứ tự ưu tiên trong docs/ui/library.md.
    fn meta(&self, pdf: &PdfItem, selected: bool, cx: &Context<Self>) -> Option<AnyElement> {
        let t = theme(cx);
        let id = pdf.id;
        let line = |color| {
            div()
                .h_row()
                .flex_none()
                .gap(px(metrics::GAP_TIGHT))
                .text(text::SMALL)
                .tabular()
                .text_color(color)
        };
        let quiet = if selected {
            t.text_secondary
        } else {
            t.text_tertiary
        };
        Some(match &pdf.status {
            DocStatus::Missing => line(t.warning)
                .child(icon(IconName::TriangleAlert, metrics::ICON_SM, t.warning))
                .child(link(
                    ("locate", id.0 as usize),
                    s::FIND_AGAIN,
                    cx,
                    cx.listener(move |this, _, window, cx| {
                        this.models.dispatch(LocatePdf(id), window, cx)
                    }),
                ))
                .into_any_element(),
            DocStatus::Changed => line(t.warning)
                .child(icon(IconName::TriangleAlert, metrics::ICON_SM, t.warning))
                .child(s::CHANGED)
                .into_any_element(),
            DocStatus::DriveOff(name) => line(quiet)
                .child(icon(IconName::HardDrive, metrics::ICON_SM, quiet))
                .child(s::drive(name))
                .into_any_element(),
            DocStatus::Ocr { done, total } => line(quiet)
                .child(ring(
                    *done as f32 / (*total).max(1) as f32,
                    metrics::ICON_SM,
                    cx,
                ))
                .child(format!("{done}/{total}"))
                .into_any_element(),
            DocStatus::Checking => line(quiet)
                .child(spinner("checking", metrics::ICON_SM, quiet, cx))
                .into_any_element(),
            DocStatus::Queued => line(quiet).child(s::QUEUED).into_any_element(),
            DocStatus::Locked => line(quiet).child(s::LOCKED).into_any_element(),
            DocStatus::Broken(_) => line(t.warning)
                .child(icon(IconName::TriangleAlert, metrics::ICON_SM, t.warning))
                .into_any_element(),
            DocStatus::Ready => {
                let percent = pdf.percent()?;
                line(quiet).child(format!("{percent}%")).into_any_element()
            }
        })
    }

    fn edit_row(&self, edit: &Editing, cx: &Context<Self>) -> AnyElement {
        let t = theme(cx);
        div()
            .h(px(metrics::ROW_STEP))
            .w_full()
            .px(px(metrics::LIST_PAD))
            .child(
                div()
                    .h_row()
                    .h(px(size::ROW))
                    .pl(px(space::S8 + space::S2))
                    .pr(px(space::S4))
                    .gap(px(space::S2))
                    .child(kind_icon(edit.item, size::ICON, cx))
                    .child(
                        div()
                            .h_row()
                            .flex_1()
                            .min_w_0()
                            .h(px(metrics::RENAME_H))
                            .px(px(space::S6))
                            .rounded(px(radius::ROW))
                            .bg(t.bg_surface)
                            .shadow(inset(t.accent, metrics::FOCUS_LINE))
                            .child(bare_input(&edit.input, s::RENAME)),
                    ),
            )
            .into_any_element()
    }

    fn list(&self, group: Group, height: f32, part: f32, cx: &Context<Self>) -> impl IntoElement {
        let index = group.index();
        let count = self.items[index].len();
        let geometry = self.models.geometry.clone();
        let scroll = self.scroll[index].clone();
        let overflows = count as f32 * metrics::ROW_STEP > height + 1.0;
        div()
            .relative()
            .flex_none()
            .w_full()
            .h(px((height * part).round()))
            .overflow_hidden()
            .child(
                uniform_list(
                    ("rows", index),
                    count,
                    cx.processor(move |this, range: std::ops::Range<usize>, window, cx| {
                        range
                            .map(|i| this.row(this.items[index][i], i, window, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.scroll[index])
                .h(px(height)),
            )
            .child(
                canvas(
                    move |bounds, _, _| {
                        let offset = scroll.0.borrow().base_handle.offset().y;
                        let mut geometry = geometry.borrow_mut();
                        let list = &mut geometry.lists[index];
                        list.view = (part >= 1.0).then_some(bounds);
                        list.top = bounds.top() + offset;
                        list.count = count;
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .when(overflows && part >= 1.0, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(Scrollbar::vertical(&self.scroll[index])),
                )
            })
    }

    fn empty(&self, group: Group, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        match group {
            Group::Pdf => div()
                .py(px(space::S2))
                .px(px(metrics::LIST_PAD + space::S4))
                .child(
                    div()
                        .v_stack()
                        .items_center()
                        .justify_center()
                        .gap(px(space::S8))
                        .h(px(metrics::EMPTY_DROP_H))
                        .rounded(px(radius::CARD))
                        .border_1()
                        .border_dashed()
                        .border_color(t.border_control)
                        .text_color(t.text_secondary)
                        .child(icon(IconName::Upload, size::ICON, t.text_secondary))
                        .child(div().v_stack().items_center().child(s::DROP_HERE).child(
                            div().h_row().child(s::OR).child(link(
                                "pick-files",
                                s::PICK_FILES,
                                cx,
                                cx.listener(|this, _, window, cx| {
                                    this.models.dispatch(AddPdfs, window, cx)
                                }),
                            )),
                        )),
                ),
            Group::Note => {
                let no_files = self.items[Group::Pdf.index()].is_empty();
                let button = Button::new("first-note", s::NEW_NOTE)
                    .icon(IconName::Plus)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.models.dispatch(NewNoteInline, window, cx)
                    }));
                div()
                    .flex()
                    .py(px(space::S2))
                    .px(px(metrics::LIST_PAD + space::S4))
                    .child(if no_files {
                        button.wide()
                    } else {
                        button.ghost().color(t.text_secondary)
                    })
            }
        }
    }

    /// Dòng việc nền có đang hiện trên hàng Cài đặt không.
    pub fn shows_jobs(&self, cx: &App) -> bool {
        self.search_panel().is_none() && self.jobs(cx).is_some()
    }

    fn jobs(&self, cx: &App) -> Option<Foot> {
        let download = self.models.ai.read(cx).info().download();
        foot(self.models.library.read(cx), download)
    }

    /// Dòng việc nền, chỉ có khi có việc. Đang tìm thì chỗ này là gợi ý phím.
    fn above_foot(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        if let Some(panel) = self.search_panel() {
            return Some(panel.read(cx).hints(window, cx).into_any_element());
        }
        let t = theme(cx);
        let hover = t.bg_hover;
        let jobs = self.jobs(cx)?;
        let ink = if jobs.alert {
            t.warning
        } else {
            t.text_tertiary
        };
        let line = div()
            .id("jobs")
            .test_support()
            .role(Role::Button)
            .aria_label(s::jobs(&jobs.label))
            .h_row()
            .min_w_0()
            .gap(px(space::S6))
            .h(px(size::HIT_MIN))
            .px(px(space::S6))
            // Chữ thẳng hàng với tên file ở trên
            .ml(px(-space::S6))
            .rounded(px(radius::CONTROL))
            .text_color(ink)
            .map(|d| match self.jobs_open {
                true => d.bg(t.bg_pressed).text_color(t.text_primary),
                // Bảng nói đủ hơn, nên lúc mở thì thôi chú thích
                false => d.hover(move |d| d.bg(hover)).tooltip(Tip::build(
                    jobs.detail.clone().unwrap_or(jobs.label.clone()),
                    None,
                )),
            })
            .on_click(cx.listener(|this, _, window, cx| {
                this.models.dispatch(OpenJobs::default(), window, cx)
            }))
            .children((jobs.alert).then(|| icon(IconName::TriangleAlert, metrics::ICON_SM, ink)))
            .children(jobs.part.map(|part| ring(part, metrics::ICON_SM, cx)))
            .child(div().min_w_0().truncate().child(jobs.label.clone()));
        Some(div().flex().min_w_0().child(line).into_any_element())
    }

    /// Nút Cài đặt bên trái, các nút trạng thái bên phải.
    fn settings_row(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let (hover, press, focus) = (t.bg_hover, t.bg_pressed, t.focus_ring());
        let settings = div()
            .id("side-settings")
            .test_support()
            .role(Role::Button)
            .aria_label(s::SETTINGS)
            .tab_index(0)
            .h_row()
            .flex_none()
            .gap(px(space::S6))
            .h(px(size::HIT_MIN))
            .px(px(space::S6))
            // Icon thẳng hàng với các hàng ở trên
            .ml(px(-space::S6))
            .rounded(px(radius::ROW))
            .text_color(t.text_secondary)
            .hover(move |d| d.bg(hover))
            .active(move |d| d.bg(press))
            .focus_visible(move |d| d.shadow(focus))
            .on_click(
                cx.listener(|this, _, window, cx| this.models.dispatch(OpenSettings, window, cx)),
            )
            .child(icon(IconName::Settings, metrics::ICON_SM, t.text_secondary))
            .map(|d| match self.narrow {
                true => d.tooltip(Tip::build(s::SETTINGS, None)),
                false => d.child(s::SETTINGS),
            });
        div()
            .h_row()
            .flex_none()
            .justify_between()
            .h(px(size::STATUSBAR))
            .pl(px(space::S12))
            .pr(px(space::S4))
            .child(settings)
            .child(lights(&self.models, cx))
    }

    fn foot(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let t = theme(cx);
        let above = self.above_foot(window, cx).map(|row| {
            div()
                .h_row()
                .h(px(size::STATUSBAR))
                .pl(px(space::S12))
                .pr(px(space::S4))
                .overflow_hidden()
                .child(row)
        });
        div()
            .v_stack()
            .flex_none()
            .border_t_1()
            .border_color(t.border_subtle)
            .text(text::SMALL)
            .text_color(t.text_tertiary)
            .children(above)
            .child(self.settings_row(cx))
    }

    /// Chiều cao hai danh sách. Vừa thì cao tự nhiên; không vừa thì PDF cuộn riêng, ghi chú tối đa 40%.
    fn heights(&self, room: f32, folded: [f32; 2]) -> [f32; 2] {
        let [pdfs, notes] = [0, 1].map(|i| self.items[i].len() as f32 * metrics::ROW_STEP);
        if pdfs * folded[0] + notes * folded[1] <= room {
            return [pdfs, notes];
        }
        let notes = if folded[0] == 0.0 {
            notes.min(room)
        } else {
            notes.min((room * metrics::NOTES_MAX_FRAC).max(metrics::ROW_STEP))
        };
        [
            pdfs.min((room - notes * folded[1]).max(metrics::ROW_STEP)),
            notes,
        ]
    }
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = cx.background_executor().now();
        if self
            .slide
            .as_ref()
            .is_some_and(|slide| slide.part.done(now))
        {
            self.slide = None;
        }
        let folded = self.models.layout.read(cx).folded;
        let mut parts = [0, 1].map(|i| if folded[i] { 0.0 } else { 1.0 });
        for (part, fold) in parts.iter_mut().zip(&mut self.folds) {
            if fold.as_ref().is_some_and(|f| f.done(now)) {
                *fold = None;
            }
            if let Some(fold) = fold {
                *part = fold.value(now);
            }
        }
        if self.slide.is_some() || self.folds.iter().any(Option::is_some) {
            window.request_animation_frame();
        }

        let summary = self.summary(cx);
        let chrome = size::TITLEBAR
            + size::STATUSBAR
            + metrics::SIDE_SEARCH_H
            + if summary.is_some() {
                metrics::SIDE_PROGRESS_H
            } else {
                0.0
            }
            + if self.shows_jobs(cx) {
                size::STATUSBAR
            } else {
                0.0
            }
            + metrics::GROUP_H * 2.0
            + metrics::GROUP_GAP
            + space::S8;
        let room = f32::from(window.viewport_size().height) - chrome;
        let heights = self.heights(room, parts);
        let squeezed = (0..2)
            .any(|i| (self.items[i].len() as f32 * metrics::ROW_STEP) > heights[i] + 1.0)
            && parts[1] > 0.0;
        self.models.geometry.borrow_mut().lists = Default::default();

        let t = theme(cx);
        let edge = t.border_subtle;
        let groups = Group::ALL.map(|group| {
            let i = group.index();
            let body: AnyElement = if self.items[i].is_empty() {
                if parts[i] > 0.0 {
                    self.empty(group, cx).into_any_element()
                } else {
                    div().into_any_element()
                }
            } else {
                self.list(group, heights[i], parts[i], cx)
                    .into_any_element()
            };
            let line = squeezed && group == Group::Note;
            div()
                .v_stack()
                .flex_none()
                .when(group == Group::Note, |d| d.mt(px(metrics::GROUP_GAP)))
                .when(line, |d| {
                    d.mt(px(space::S4))
                        .pt(px(space::S4))
                        .border_t_1()
                        .border_color(edge)
                })
                .child(self.header(group, cx))
                .child(body)
        });

        let t = theme(cx);
        div()
            .id("sidebar")
            .track_focus(&self.focus)
            .key_context(SIDEBAR)
            .role(Role::Tree)
            .aria_label(SharedString::from(s::APP))
            .relative()
            .size_full()
            .v_stack()
            .bg(t.bg_chrome)
            .children(wood(Wood::Panel, cx))
            .text(text::UI)
            .on_action(cx.listener(|this, _: &RowUp, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &RowDown, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &RowOpen, window, cx| {
                // Bàn phím đang ở một nút thì Enter là bấm nút đó
                if this.focus.is_focused(window) {
                    this.open_cursor(Place::Focused, window, cx)
                } else {
                    cx.propagate()
                }
            }))
            .on_action(cx.listener(|this, _: &RowFold, _, cx| {
                if let Some(item) = this.cursor {
                    this.set_fold(Group::of(item), true, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &RowUnfold, _, cx| {
                let group = this.cursor.map_or(Group::Pdf, Group::of);
                this.set_fold(group, false, cx);
            }))
            .map(|d| match self.search_panel() {
                Some(panel) => d.child(div().flex_1().min_h_0().child(panel.clone())),
                None => d.child(self.search(cx)).children(summary).child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .v_stack()
                        .overflow_hidden()
                        .children(groups),
                ),
            })
            .child(self.foot(window, cx))
    }
}
