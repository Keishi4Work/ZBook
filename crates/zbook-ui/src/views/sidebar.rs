use super::jobs::{Foot, foot};
use super::lights::{lights, watch_voice};
use super::search_panel::{PanelEvent, SearchPanel};
use crate::actions::*;
use crate::model::drag::Source;
use crate::model::library::Group;
use crate::model::tree::{Row, Section};
use crate::model::{Layout, Models};
use crate::service::{DocStatus, Entry, ItemId, PdfItem};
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
use std::rc::Rc;
use zbook_core::{FolderId, ProjectId};

pub enum SidebarEvent {
    /// Mở menu ngữ cảnh của một hàng.
    Menu { entry: Entry, at: Point<Pixels> },
    /// Chốt tên. `then_open`: vừa tạo ghi chú và bấm Enter.
    Rename {
        entry: Entry,
        name: String,
        then_open: bool,
    },
    /// Bỏ hoặc chốt tên bằng Esc: trả focus.
    Done,
    /// Chuyển bàn phím sang tài liệu.
    Read,
}

struct Editing {
    entry: Entry,
    input: Entity<InputState>,
    /// Ghi chú vừa tạo bằng nút `+`.
    fresh: bool,
    _events: Subscription,
}

/// Hàng đang trượt về chỗ mới sau khi thả.
struct Slide {
    /// Số bước mỗi hàng còn cách chỗ mới.
    from: HashMap<Entry, f32>,
    part: Tween<f32>,
}

pub struct Sidebar {
    models: Models,
    focus: FocusHandle,
    /// Hàng đang chọn bằng bàn phím.
    pub cursor: Option<Entry>,
    /// Các hàng chọn thêm bằng Ctrl hoặc Shift.
    picked: Vec<Entry>,
    /// File đang mở lần cuối con trỏ chạy theo.
    followed: Option<ItemId>,
    hovered: Option<Entry>,
    /// Hàng đang mở menu, vẫn tô nền khi chuột đã rời đi.
    pub menu_for: Option<Entry>,
    /// Bảng Việc nền đang mở ngay trên chân sidebar.
    pub jobs_open: bool,
    /// Hẹp quá thì nút Cài đặt chỉ còn icon, nhường chỗ cho các nút trạng thái.
    pub narrow: bool,
    editing: Option<Editing>,
    slide: Option<Slide>,
    /// Theo [`Section::index`].
    folds: [Option<Tween<f32>>; 3],
    scroll: [UniformListScrollHandle; 3],
    rows: [Rc<Vec<Row>>; 3],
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
            this.lay_rows(cx);
            cx.notify();
        })
        .detach();
        cx.observe(&models.drag, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.ai, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.setup, |_, _, cx| cx.notify()).detach();
        watch_voice(&models, cx);
        models.geometry.borrow_mut().side_view = Some(cx.entity_id());
        let mut this = Self {
            focus: cx.focus_handle(),
            cursor: None,
            picked: Vec::new(),
            followed: None,
            hovered: None,
            menu_for: None,
            jobs_open: false,
            narrow: false,
            editing: None,
            slide: None,
            folds: Default::default(),
            scroll: Default::default(),
            rows: Default::default(),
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
        self.lay_rows(cx);
    }

    /// Tính lại các hàng, bỏ những gì đang trỏ vào hàng không còn thấy.
    fn lay_rows(&mut self, cx: &App) {
        let library = self.models.library.read(cx);
        let open = &self.models.layout.read(cx).open_folders;
        self.rows = Section::ALL.map(|s| Rc::new(library.section(s, open)));
        let mut cursor = self.cursor;
        if let Some(entry) = cursor.filter(|e| self.find(*e).is_none()) {
            // Hàng nằm trong thư mục vừa gập: con trỏ lùi ra thư mục đó
            let above = library.chain(library.parent_of(entry)).into_iter();
            cursor = above.map(Entry::Folder).find(|e| self.find(*e).is_some());
        }
        self.cursor = cursor;
        self.hovered = self.hovered.filter(|e| self.find(*e).is_some());
        let rows = &self.rows;
        let shown = |e: &Entry| rows.iter().any(|r| r.iter().any(|r| r.entry == *e));
        self.picked.retain(shown);
        if self.editing.as_ref().is_some_and(|e| !shown(&e.entry)) {
            self.editing = None;
        }
    }

    /// Phần của sidebar và vị trí trong phần đó.
    fn find(&self, entry: Entry) -> Option<(Section, usize)> {
        Section::ALL.into_iter().find_map(|section| {
            let mut rows = self.rows[section.index()].iter();
            Some((section, rows.position(|r| r.entry == entry)?))
        })
    }

    fn row_of(&self, entry: Entry) -> Option<Row> {
        let (section, at) = self.find(entry)?;
        self.rows[section.index()].get(at).copied()
    }

    /// Con trỏ bàn phím đi theo file đang mở, chỉ khi file đó vừa đổi.
    fn follow(&mut self, layout: Entity<Layout>, cx: &mut Context<Self>) {
        let active = layout.read(cx).active_item();
        if active == std::mem::replace(&mut self.followed, active) {
            return;
        }
        if let Some(item) = active {
            self.select(item, cx);
        }
    }

    /// Đưa con trỏ tới hàng này. Nó nằm trong thư mục đang gập thì mở ra.
    pub fn select(&mut self, entry: impl Into<Entry>, cx: &mut Context<Self>) {
        let entry = entry.into();
        let library = self.models.library.read(cx);
        let above = library.chain(library.parent_of(entry));
        self.models.layout.update(cx, |layout, cx| {
            for folder in above {
                layout.open_folder(folder, true, cx);
            }
        });
        self.lay_rows(cx);
        self.cursor = Some(entry);
        self.picked.clear();
        if let Some((section, at)) = self.find(entry) {
            self.scroll[section.index()].scroll_to_item(at, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    /// Những hàng mà một thao tác sẽ tác động: cả nhóm đang chọn, hoặc hàng ở con trỏ.
    pub fn targets(&self) -> Vec<Entry> {
        match self.cursor {
            Some(cursor) if !self.picked.contains(&cursor) => vec![cursor],
            _ => self.picked.clone(),
        }
    }

    /// Bỏ chọn nhiều. `true` khi có gì để bỏ.
    pub fn unpick(&mut self, cx: &mut Context<Self>) -> bool {
        let was = !self.picked.is_empty();
        self.picked.clear();
        if was {
            cx.notify();
        }
        was
    }

    /// Ctrl và bấm: thêm hoặc bớt một hàng.
    fn pick(&mut self, entry: Entry, cx: &mut Context<Self>) {
        if self.picked.is_empty() {
            self.picked.extend(self.cursor.filter(|c| *c != entry));
        }
        match self.picked.iter().position(|e| *e == entry) {
            Some(at) => {
                self.picked.remove(at);
                self.cursor = self.picked.last().copied().or(Some(entry));
            }
            None => {
                self.picked.push(entry);
                self.cursor = Some(entry);
            }
        }
        cx.notify();
    }

    /// Shift và bấm: chọn mọi hàng từ con trỏ tới đây. Con trỏ ở yên để kéo dài hay rút ngắn tiếp.
    fn pick_to(&mut self, entry: Entry, cx: &mut Context<Self>) {
        let rows = self.visible(cx);
        let at = |e: Entry| rows.iter().position(|r| *r == e);
        let Some(to) = at(entry) else { return };
        let from = self.cursor.and_then(at).unwrap_or(to);
        self.picked = rows[from.min(to)..=from.max(to)].to_vec();
        self.cursor = Some(rows[from]);
        cx.notify();
    }

    /// Các hàng đang thấy, từ trên xuống.
    fn visible(&self, cx: &App) -> Vec<Entry> {
        let layout = self.models.layout.read(cx);
        Section::ALL
            .into_iter()
            .filter(|s| !layout.is_folded(*s))
            .flat_map(|s| self.rows[s.index()].iter().map(|r| r.entry))
            .collect()
    }

    /// Góc dưới trái của một hàng, để đặt menu khi mở bằng bàn phím.
    pub fn row_corner(&self, entry: Entry) -> Point<Pixels> {
        let (section, at) = self.find(entry).unwrap_or((Section::Tree, 0));
        let geometry = self.models.geometry.borrow();
        let list = &geometry.lists[section.index()];
        let x = list.view.map_or(px(0.), |v| v.left()) + px(space::S32);
        let row = (at + 1) as f32 * metrics::ROW_STEP;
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
        match self.cursor {
            Some(Entry::Item(item)) => {
                let keep = true;
                self.models
                    .dispatch(OpenItem { item, place, keep }, window, cx);
            }
            Some(Entry::Folder(id)) => self.toggle_folder(id, cx),
            None => {}
        }
    }

    fn toggle_folder(&self, id: FolderId, cx: &mut Context<Self>) {
        self.models.layout.update(cx, |layout, cx| {
            let open = layout.open_folders.contains(&id);
            layout.open_folder(id, !open, cx)
        });
    }

    /// Mũi tên trái: gập thư mục, hoặc ra thư mục chứa hàng này; ở ngoài cùng thì gập cả phần.
    fn fold_cursor(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.cursor else { return };
        let Some(row) = self.row_of(entry) else {
            return;
        };
        match (entry, row.parent) {
            (Entry::Folder(id), _) if row.open => self.toggle_folder(id, cx),
            (_, Some(parent)) => self.select(Entry::Folder(parent), cx),
            _ => {
                if let Some((section, _)) = self.find(entry) {
                    self.set_fold(section, true, cx);
                }
            }
        }
    }

    /// Mũi tên phải: mở phần đang gập, mở thư mục, hoặc vào hàng đầu tiên bên trong.
    fn unfold_cursor(&mut self, cx: &mut Context<Self>) {
        let place = self.cursor.and_then(|e| self.find(e));
        let section = place.map_or(Section::Loose(Group::Pdf), |(section, _)| section);
        if self.models.layout.read(cx).is_folded(section) {
            return self.set_fold(section, false, cx);
        }
        if let Some(Entry::Folder(id)) = self.cursor {
            match self.row_of(Entry::Folder(id)) {
                Some(row) if row.open => {
                    let children = self.models.library.read(cx).children(Some(id));
                    if let Some(first) = children.first() {
                        self.select(*first, cx);
                    }
                }
                _ => self.toggle_folder(id, cx),
            }
        }
    }

    /// Các hàng trượt từ chỗ cũ về chỗ mới trong 160 ms.
    pub fn slide(&mut self, before: &[Rc<Vec<Row>>; 3], cx: &mut Context<Self>) {
        self.lay_rows(cx);
        if still(cx) {
            return;
        }
        let mut from = HashMap::new();
        for (before, after) in before.iter().zip(&self.rows) {
            for (new, row) in after.iter().enumerate() {
                let old = before.iter().position(|r| r.entry == row.entry);
                if let Some(old) = old.filter(|old| *old != new) {
                    from.insert(row.entry, old as f32 - new as f32);
                }
            }
        }
        if !from.is_empty() {
            let now = cx.background_executor().now();
            self.slide = Some(Slide {
                from,
                part: Tween::new(1.0, 0.0, motion::MOVE, now),
            });
            cx.notify();
        }
    }

    /// Các hàng đang có, để [`Self::slide`] biết chúng từ đâu tới.
    pub fn rows(&self) -> [Rc<Vec<Row>>; 3] {
        self.rows.clone()
    }

    pub fn toggle_fold(&mut self, section: Section, cx: &mut Context<Self>) {
        let folded = !self.models.layout.read(cx).is_folded(section);
        self.set_fold(section, folded, cx);
    }

    fn set_fold(&mut self, section: Section, folded: bool, cx: &mut Context<Self>) {
        let index = section.index();
        if self.models.layout.read(cx).is_folded(section) == folded {
            return;
        }
        if !still(cx) {
            let (from, to) = if folded { (1.0, 0.0) } else { (0.0, 1.0) };
            let now = cx.background_executor().now();
            self.folds[index] = Some(Tween::new(from, to, motion::MOVE, now));
        }
        self.models
            .layout
            .update(cx, |l, cx| l.set_folded(section, folded, cx));
    }

    /// Đổi tên tại chỗ.
    pub fn edit(&mut self, entry: Entry, fresh: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(title) = self.models.library.read(cx).entry_title(entry) else {
            return;
        };
        self.select(entry, cx);
        if let Some((section, _)) = self.find(entry) {
            self.set_fold(section, false, cx);
        }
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
        self.editing = Some(Editing {
            entry,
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
            entry: edit.entry,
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

    fn open_menu(&mut self, entry: Entry, at: Point<Pixels>, cx: &mut Context<Self>) {
        if !self.picked.contains(&entry) {
            self.picked.clear();
        }
        self.cursor = Some(entry);
        self.menu_for = Some(entry);
        cx.emit(SidebarEvent::Menu { entry, at });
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

    fn header(&self, section: Section, cx: &Context<Self>) -> impl IntoElement + use<> {
        let t = theme(cx);
        let folded = self.models.layout.read(cx).is_folded(section);
        let library = self.models.library.read(cx);
        let sorted = !library.folders().is_empty();
        let (label, add, id, plus) = match section {
            Section::Tree => (
                s::FOLDERS,
                s::NEW_FOLDER,
                "add-folder",
                IconName::FolderPlus,
            ),
            Section::Loose(Group::Pdf) => {
                let label = if sorted { s::LOOSE_PDFS } else { s::PDF };
                (label, s::ADD_PDF, "add-pdf", IconName::Plus)
            }
            Section::Loose(Group::Note) => {
                let label = if sorted { s::LOOSE_NOTES } else { s::NOTES };
                (label, s::NEW_NOTE, "add-note", IconName::Plus)
            }
        };
        let count = match section {
            Section::Tree => library.folders().len(),
            _ => self.rows[section.index()].len(),
        };
        let geometry = self.models.geometry.clone();
        let ring = t.focus_ring();
        div()
            .relative()
            .h_row()
            .flex_none()
            .h(px(metrics::GROUP_H))
            .pl(px(space::S8))
            .pr(px(space::S4))
            .child(
                canvas(
                    move |bounds, _, _| {
                        geometry.borrow_mut().lists[section.index()].head = Some(bounds);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .id(("fold", section.index()))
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
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_fold(section, cx)))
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
                            .when(count > 0 || section != Section::Tree, |d| {
                                d.child(count.to_string())
                            }),
                    ),
            )
            .child(IconButton::new(id, plus, add).small().on_click(cx.listener(
                move |this, _, window, cx| match section {
                    Section::Tree => {
                        let make = MakeFolder {
                            name: None,
                            parent: None,
                            entries: Vec::new(),
                        };
                        this.models.dispatch(make, window, cx)
                    }
                    Section::Loose(Group::Pdf) => this.models.dispatch(AddPdfs, window, cx),
                    Section::Loose(Group::Note) => this.models.dispatch(NewNoteInline, window, cx),
                },
            )))
    }

    fn row(
        &self,
        section: Section,
        index: usize,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let t = theme(cx);
        let row = self.rows[section.index()][index];
        let entry = row.entry;
        let item = entry.item();
        let library = self.models.library.read(cx);
        let layout = self.models.layout.read(cx);
        let Some(title) = library.entry_title(entry) else {
            return div().into_any_element();
        };
        let indent = match section {
            Section::Tree => metrics::TREE_INDENT * row.depth as f32,
            Section::Loose(_) => space::S8 + space::S2,
        };
        // Mũi tên của thư mục; hàng file trong cây chừa đúng chỗ đó để các icon thẳng cột
        let twist = (section == Section::Tree).then(|| {
            let name = if row.open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            };
            let slot = div().flex_none().size(px(metrics::ICON_SM));
            match item {
                Some(_) => slot,
                None => slot.child(icon(name, metrics::ICON_SM, t.text_tertiary)),
            }
        });
        if let Some(edit) = self.editing.as_ref().filter(|e| e.entry == entry) {
            return self.edit_row(edit, indent, twist, cx);
        }
        let picked = self.picked.contains(&entry);
        let selected = picked || (item.is_some() && layout.active_item() == item);
        let open = !layout.shows_home()
            && item.is_some_and(|item| {
                (0..layout.panes().len()).any(|i| {
                    layout
                        .active_in(i)
                        .is_some_and(|tab| tab.kind == item.into())
                })
            });
        let hovered = self.menu_for == Some(entry) || self.hovered == Some(entry);
        let dragging = self.models.drag.read(cx).lifts(entry);
        let flagged = item.is_some() && library.flagged == item;
        let cursor = self.cursor == Some(entry)
            && self.focus.is_focused(window)
            && window.last_input_was_keyboard();
        let pdf = match item {
            Some(ItemId::Pdf(id)) => library.pdf(id),
            _ => None,
        };
        let missing = pdf.is_some_and(|p| p.status == DocStatus::Missing);
        let away = pdf.is_some_and(|p| matches!(p.status, DocStatus::DriveOff(_)));
        let offset = self.slide.as_ref().map_or(0.0, |slide| {
            slide.from.get(&entry).copied().unwrap_or(0.0)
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
        let actions = hovered && !dragging && (!missing || self.menu_for == Some(entry));
        let trailing = if actions {
            Some(
                IconButton::new(
                    (MORE[section.index()], index),
                    IconName::Ellipsis,
                    s::row_actions(&title),
                )
                .small()
                .icon_size(size::ICON)
                .no_tip()
                .pressed(self.menu_for == Some(entry))
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    this.open_menu(entry, event.position(), cx)
                }))
                .into_any_element(),
            )
        } else {
            match entry {
                Entry::Folder(id) => {
                    let count = library.count_in(id);
                    (count > 0 && !row.open).then(|| {
                        div()
                            .flex_none()
                            .text(text::SMALL)
                            .tabular()
                            .text_color(t.text_tertiary)
                            .child(count.to_string())
                            .into_any_element()
                    })
                }
                Entry::Item(_) => pdf.and_then(|p| self.meta(p, selected, cx)),
            }
        };

        let press_label = title.clone();
        let row = div()
            .id((ROWS[section.index()], index))
            .test_support()
            .role(Role::TreeItem)
            .aria_label(title)
            .aria_selected(selected)
            .when(item.is_none(), |d| d.aria_expanded(row.open))
            .relative()
            .top(px(offset))
            .h_row()
            .w_full()
            .h(px(size::ROW))
            .gap(px(space::S8))
            .pl(px(indent))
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
                    Some(entry)
                } else {
                    this.hovered.filter(|e| *e != entry)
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
                    let keys = event.modifiers;
                    // Đổi vùng chọn là việc của cú bấm; ở đây chỉ chuẩn bị kéo
                    if keys.alt || keys.shift || keys.secondary(cx) {
                        return;
                    }
                    let mut rows = vec![entry];
                    if this.picked.contains(&entry) {
                        rows.extend(this.picked.iter().filter(|e| **e != entry));
                    } else {
                        this.cursor = Some(entry);
                    }
                    let label = match rows.len() {
                        1 => press_label.clone(),
                        n => s::picked_rows(n).into(),
                    };
                    this.models.drag.update(cx, |drag, _| {
                        drag.press(Source::Rows(rows), label, event.position)
                    });
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.open_menu(entry, event.position, cx)
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.modifiers().shift {
                    return this.pick_to(entry, cx);
                }
                if event.modifiers().secondary(cx) {
                    return this.pick(entry, cx);
                }
                this.unpick(cx);
                this.cursor = Some(entry);
                let item = match entry {
                    Entry::Item(item) => item,
                    // Bấm đúp không gập lại thứ vừa mở
                    Entry::Folder(_) if event.click_count() > 1 => return,
                    Entry::Folder(id) => return this.toggle_folder(id, cx),
                };
                let place = if event.modifiers().alt {
                    Place::Beside
                } else {
                    Place::Focused
                };
                let keep = event.click_count() > 1 || place == Place::Beside;
                this.models
                    .dispatch(OpenItem { item, place, keep }, window, cx);
            }))
            .children(twist)
            .child(entry_icon(entry, row.open, cx))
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

    fn edit_row(
        &self,
        edit: &Editing,
        indent: f32,
        twist: Option<Div>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let t = theme(cx);
        div()
            .h(px(metrics::ROW_STEP))
            .w_full()
            .px(px(metrics::LIST_PAD))
            .child(
                div()
                    .h_row()
                    .h(px(size::ROW))
                    .pl(px(indent))
                    .pr(px(space::S4))
                    .gap(px(space::S2))
                    .children(twist.map(|twist| twist.mr(px(space::S6))))
                    .child(entry_icon(edit.entry, false, cx))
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

    fn list(
        &self,
        section: Section,
        height: f32,
        part: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let index = section.index();
        let rows = self.rows[index].clone();
        let count = rows.len();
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
                            .map(|i| this.row(section, i, window, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(&self.scroll[index])
                .h(px(height)),
            )
            .child(
                canvas(
                    move |bounds, _, _| {
                        let scroll = scroll.0.borrow().base_handle.clone();
                        let mut geometry = geometry.borrow_mut();
                        let list = &mut geometry.lists[index];
                        list.view = (part >= 1.0).then_some(bounds);
                        list.top = bounds.top() + scroll.offset().y;
                        list.rows = rows.clone();
                        list.scroll = Some(scroll);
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
                let no_files = self.models.library.read(cx).items(Group::Pdf).is_empty();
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

    /// Chiều cao từng danh sách. Vừa thì cao tự nhiên. Không vừa: chưa có thư mục thì PDF cuộn riêng và ghi chú tối đa
    /// 40%; có rồi thì danh sách ngắn được cao đủ, các danh sách dài chia đều phần còn lại.
    fn heights(&self, room: f32, folded: [f32; 3]) -> [f32; 3] {
        let full = [0, 1, 2].map(|i| self.rows[i].len() as f32 * metrics::ROW_STEP);
        let used = |heights: [f32; 3]| -> f32 { (0..3).map(|i| heights[i] * folded[i]).sum() };
        if used(full) <= room {
            return full;
        }
        if self.rows[0].is_empty() {
            let [_, pdfs, notes] = full;
            let notes = if folded[1] == 0.0 {
                notes.min(room)
            } else {
                notes.min((room * metrics::NOTES_MAX_FRAC).max(metrics::ROW_STEP))
            };
            let pdfs = pdfs.min((room - notes * folded[2]).max(metrics::ROW_STEP));
            return [0.0, pdfs, notes];
        }
        let mut order = [0, 1, 2];
        order.sort_by(|a, b| full[*a].total_cmp(&full[*b]));
        let mut heights = full;
        let mut left = room;
        let mut open: f32 = folded.iter().sum();
        for i in order {
            heights[i] = full[i].min((left / open.max(1.0)).max(metrics::ROW_STEP));
            left -= heights[i] * folded[i];
            open -= folded[i];
        }
        heights
    }
}

/// Id của hàng ở từng phần, theo [`Section::index`].
const ROWS: [&str; 3] = ["tree", "pdf", "note"];
const MORE: [&str; 3] = ["tree-more", "more", "note-more"];

fn entry_icon(entry: Entry, open: bool, cx: &App) -> AnyElement {
    let ink = theme(cx).text_secondary;
    match entry {
        Entry::Item(item) => kind_icon(item, size::ICON, cx).into_any_element(),
        Entry::Folder(_) if open => icon(IconName::FolderOpen, size::ICON, ink).into_any_element(),
        Entry::Folder(_) => icon(IconName::Folder, size::ICON, ink).into_any_element(),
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
        let layout = self.models.layout.read(cx);
        let mut parts = Section::ALL.map(|s| if layout.is_folded(s) { 0.0 } else { 1.0 });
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
            + metrics::GROUP_H * 3.0
            + metrics::GROUP_GAP * 2.0
            + space::S8;
        let room = f32::from(window.viewport_size().height) - chrome;
        let heights = self.heights(room, parts);
        let long = |i: usize| self.rows[i].len() as f32 * metrics::ROW_STEP > heights[i] + 1.0;
        // Có danh sách phải cuộn: kẻ vạch để thấy phần dưới bắt đầu từ đâu
        let squeezed = (0..3).any(|i| parts[i] > 0.0 && long(i));
        self.models.geometry.borrow_mut().lists = Default::default();

        let t = theme(cx);
        let edge = t.border_subtle;
        let sorted = !self.models.library.read(cx).folders().is_empty();
        let groups = Section::ALL.map(|section| {
            let i = section.index();
            let body = match section {
                _ if parts[i] == 0.0 => None,
                _ if !self.rows[i].is_empty() => {
                    let list = self.list(section, heights[i], parts[i], cx);
                    Some(list.into_any_element())
                }
                // Mọi file đã nằm trong thư mục thì không cần mời thêm
                Section::Loose(group) if !sorted => Some(self.empty(group, cx).into_any_element()),
                _ => None,
            };
            let line = squeezed && parts[i] > 0.0 && section != Section::Tree;
            div()
                .v_stack()
                .flex_none()
                .when(section != Section::Tree, |d| d.mt(px(metrics::GROUP_GAP)))
                .when(line, |d| {
                    d.mt(px(space::S4))
                        .pt(px(space::S4))
                        .border_t_1()
                        .border_color(edge)
                })
                .child(self.header(section, cx))
                .children(body)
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
            .on_action(cx.listener(|this, _: &RowFold, _, cx| this.fold_cursor(cx)))
            .on_action(cx.listener(|this, _: &RowUnfold, _, cx| this.unfold_cursor(cx)))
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
