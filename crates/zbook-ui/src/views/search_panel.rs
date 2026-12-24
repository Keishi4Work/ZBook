//! Bảng tìm trong nội dung: thay danh sách file của sidebar khi mở (docs/ui/search.md).

use crate::actions::*;
use crate::model::Models;
use crate::model::search::*;
use crate::service::ItemId;
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::{Button, IconButton, KeepFocus, field, hint, icon, kind_icon, link, segmented};
use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Div, Entity, EntityInputHandler,
    EventEmitter, FocusHandle, Focusable, FontWeight, HighlightStyle, Hsla, InteractiveElement,
    IntoElement, ListAlignment, ListState, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, StyledText, Task, Window, accesskit::Role, div, list,
    prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::Scrollbar;
use std::collections::HashSet;
use std::time::Duration;
use zbook_core::ProjectId;
use zbook_core::query::Query;
use zbook_core::workspace::{Tab, TabId, Target};

pub enum PanelEvent {
    /// Về danh sách file.
    Close,
    /// Bàn phím sang tài liệu vừa mở.
    Read,
}

/// Một hàng trong danh sách ảo hóa. Số là vị trí trong `results.groups`, rồi trong `hits`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Project(usize),
    AllTerms,
    File(usize),
    Hit(usize, usize),
    More(usize),
}

/// Một chỗ khớp, không phụ thuộc thứ tự trong danh sách (07 mục 6.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Picked {
    group: GroupKey,
    page: Option<zbook_core::PageIx>,
    at: u32,
}

/// Chỗ người dùng đứng trước lượt xem trước đầu tiên. Chụp một lần, mũi tên tiếp theo không ghi đè.
struct Origin {
    pane: usize,
    tab: Option<Tab>,
    home: bool,
    /// Các tab do lượt xem trước tạo ra.
    opened: Vec<TabId>,
    /// Mọi tab đã bị lượt xem trước làm đổi chỗ đang đọc.
    moved: Vec<TabId>,
}

pub struct SearchPanel {
    models: Models,
    pub input: Entity<InputState>,
    kind: KindFilter,
    exact: bool,
    scope: SearchScope,
    results: SearchResults,
    /// Kết quả trong `results` là của câu đang gõ.
    fresh: bool,
    error: Option<SharedString>,
    recent: Vec<SharedString>,
    picked: Option<Picked>,
    origin: Option<Origin>,
    folded: HashSet<GroupKey>,
    /// Nhóm đã bấm "Xem thêm".
    expanded: HashSet<GroupKey>,
    rows: Vec<Row>,
    list: ListState,
    last_text: SharedString,
    searching: Option<Task<()>>,
    loading_more: Option<Task<()>>,
}

impl EventEmitter<PanelEvent> for SearchPanel {}

impl Focusable for SearchPanel {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl SearchPanel {
    pub fn new(models: Models, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(s::FIND_IN_PROJECT));
        cx.subscribe_in(&input, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::Change) {
                this.changed(cx);
            }
        })
        .detach();
        // Trạng thái OCR đổi thì dòng báo và kết quả cũng có thể đổi
        cx.observe(&models.library, |_, _, cx| cx.notify()).detach();
        let mut this = Self {
            models,
            input,
            kind: KindFilter::default(),
            exact: false,
            scope: SearchScope::default(),
            results: SearchResults::default(),
            fresh: true,
            error: None,
            recent: Vec::new(),
            picked: None,
            origin: None,
            folded: HashSet::new(),
            expanded: HashSet::new(),
            rows: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(metrics::SEARCH_OVERDRAW)),
            last_text: SharedString::default(),
            searching: None,
            loading_more: None,
        };
        this.load_recent(cx);
        this
    }

    /// Mở bảng: điền `query` nếu có, không thì chọn sẵn chữ cũ.
    pub fn enter(&mut self, query: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            if let Some(query) = query {
                input.set_value(query, window, cx);
            }
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        self.changed(cx);
    }

    fn load_recent(&mut self, cx: &mut Context<Self>) {
        let task = self.models.service.recent_searches(cx);
        cx.spawn(async move |this, cx| {
            if let Ok(recent) = task.await {
                this.update(cx, |this, cx| {
                    this.recent = recent;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn query(&self, cx: &App) -> Query {
        let mut query = Query::parse(&self.input.read(cx).value());
        query.exact |= self.exact;
        query
    }

    fn request(&self, step: SearchStep, cx: &App) -> Option<SearchRequest> {
        Some(SearchRequest {
            project: self.models.library.read(cx).project_id()?,
            query: self.query(cx),
            kind: self.kind,
            scope: self.scope,
            step,
        })
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let value = self.input.read(cx).value();
        if std::mem::replace(&mut self.last_text, value.clone()) != value {
            self.run(cx);
        }
    }

    /// Đổi từ khóa, bộ lọc hoặc phạm vi: bỏ lựa chọn, trả pane về chỗ cũ, tìm lại.
    fn run(&mut self, cx: &mut Context<Self>) {
        self.go_back(cx);
        self.folded.clear();
        self.expanded.clear();
        self.loading_more = None;
        self.error = None;
        self.fresh = false;
        cx.notify();
        let (Some(first), Some(ranked)) = (
            self.request(SearchStep::First, cx),
            self.request(SearchStep::Ranked, cx),
        ) else {
            return;
        };
        if first.query.is_empty() {
            self.searching = None;
            self.fresh = true;
            self.results = SearchResults::default();
            self.rebuild(cx);
            return;
        }
        // Gán đè task cũ là hủy truy vấn cũ
        self.searching = Some(cx.spawn(async move |this, cx| {
            let start = |request, cx: &mut gpui::AsyncApp| {
                this.update(cx, |this, cx| this.models.service.search(request, cx))
            };
            let Ok(task) = start(first, cx) else { return };
            let found = task.await;
            let shown = this.update(cx, |this, cx| {
                // Bước đầu trống thì chưa nói "không có kết quả": bước sau còn tìm theo từng từ
                if found.as_ref().is_ok_and(|r| !r.groups.is_empty()) {
                    this.show(found, false, cx);
                }
            });
            if shown.is_err() {
                return;
            }
            cx.background_executor()
                .timer(Duration::from_millis(metrics::SEARCH_REST_MS))
                .await;
            let Ok(task) = start(ranked, cx) else { return };
            let found = task.await;
            this.update(cx, |this, cx| this.show(found, true, cx)).ok();
        }));
    }

    fn show(&mut self, found: anyhow::Result<SearchResults>, last: bool, cx: &mut Context<Self>) {
        match found {
            Ok(found) if self.picked.is_some() => self.results.extend(found),
            Ok(found) => {
                self.results = found;
                self.list.reset(0);
            }
            Err(error) => {
                self.results = SearchResults::default();
                self.error = Some(s::failed(&error.to_string()).into());
            }
        }
        self.fresh |= last || self.error.is_none();
        self.rebuild(cx);
    }

    fn visible_hits(&self, group: &HitGroup) -> usize {
        if self.expanded.contains(&group.key()) {
            group.hits.len()
        } else {
            group.hits.len().min(metrics::SEARCH_FIRST_HITS)
        }
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let mut rows = Vec::new();
        let (mut project, mut all_terms) = (None, false);
        for (g, group) in self.results.groups.iter().enumerate() {
            if group.all_terms && !all_terms && !self.results.loose() {
                rows.push(Row::AllTerms);
            }
            all_terms = group.all_terms;
            if self.scope == SearchScope::All
                && project.replace(group.project) != Some(group.project)
            {
                rows.push(Row::Project(g));
            }
            rows.push(Row::File(g));
            if self.folded.contains(&group.key()) {
                continue;
            }
            let shown = self.visible_hits(group);
            rows.extend((0..shown).map(|h| Row::Hit(g, h)));
            if (group.total as usize) > shown {
                rows.push(Row::More(g));
            }
        }
        // Giữ chỗ cuộn: chỉ thay phần đuôi khác với danh sách cũ
        let same = (rows.iter().zip(&self.rows))
            .take_while(|(new, old)| new == old)
            .count();
        let old = self.list.item_count();
        let same = same.min(old);
        self.list.splice(same..old, rows.len() - same);
        self.rows = rows;
        cx.notify();
    }

    fn picked_of(&self, row: Row) -> Option<Picked> {
        let Row::Hit(g, h) = row else { return None };
        let group = self.results.groups.get(g)?;
        let hit = group.hits.get(h)?;
        Some(Picked {
            group: group.key(),
            page: hit.page,
            at: hit.at,
        })
    }

    fn find(&self, picked: Picked) -> Option<(ProjectId, SearchHit)> {
        let group = (self.results.groups.iter()).find(|g| g.key() == picked.group)?;
        let hit = (group.hits.iter()).find(|h| (h.page, h.at) == (picked.page, picked.at))?;
        Some((group.project, hit.clone()))
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let hits: Vec<(usize, Picked)> = (self.rows.iter().enumerate())
            .filter_map(|(at, row)| Some((at, self.picked_of(*row)?)))
            .collect();
        let Some(last) = hits.len().checked_sub(1) else {
            return;
        };
        let now = self.picked.and_then(|p| hits.iter().position(|h| h.1 == p));
        let next = match now {
            Some(at) => at.saturating_add_signed(by).min(last),
            None if by > 0 => 0,
            None => last,
        };
        self.list.scroll_to_reveal_item(hits[next].0);
        self.look(hits[next].1, cx);
    }

    /// Xem trước ở pane đang focus. Ô tìm vẫn giữ bàn phím.
    fn look(&mut self, picked: Picked, cx: &mut Context<Self>) {
        self.picked = Some(picked);
        cx.notify();
        let Some((project, hit)) = self.find(picked) else {
            return;
        };
        if self.models.library.read(cx).project_id() != Some(project) {
            return;
        }
        let layout = self.models.layout.read(cx);
        let origin = self.origin.get_or_insert_with(|| Origin {
            pane: layout.workspace.focused(),
            tab: layout.workspace.active_tab(),
            home: layout.shows_home(),
            opened: Vec::new(),
            moved: Vec::new(),
        });
        let pane = origin.pane;
        let opened = self.models.layout.update(cx, |layout, cx| {
            layout.focus(pane, cx);
            layout.open(picked.group.0.into(), Target::Focused, true, cx)
        });
        if !opened.reused {
            origin.opened.push(opened.tab);
        }
        if !origin.moved.contains(&opened.tab) {
            origin.moved.push(opened.tab);
        }
        let query = self.query(cx);
        self.models.search.update(cx, |search, cx| {
            search.reveal(opened.tab, query, &hit, true, cx)
        });
    }

    /// Trả pane về đúng file và chỗ đang đọc trước khi xem trước. `false` khi chưa xem trước gì.
    fn go_back(&mut self, cx: &mut Context<Self>) -> bool {
        self.picked = None;
        let Some(origin) = self.origin.take() else {
            return false;
        };
        cx.notify();
        self.models.layout.update(cx, |layout, cx| {
            let tab = origin.tab.map(|tab| {
                if layout.tab(tab.id).is_some() {
                    layout.activate(tab.id, cx);
                    tab.id
                } else {
                    // Tab xem trước cũ đã bị lượt xem trước thay chỗ: mở lại
                    layout.focus(origin.pane, cx);
                    layout.open(tab.kind, Target::Focused, tab.preview, cx).tab
                }
            });
            for opened in origin.opened {
                // Người dùng đã giữ tab lại thì để yên
                if Some(opened) != tab && layout.tab(opened).is_some_and(|t| t.preview) {
                    layout.close(opened, cx);
                }
            }
            if origin.home {
                layout.go_home(cx);
            }
        });
        self.models.search.update(cx, |search, cx| {
            for tab in origin.moved {
                search.restore(tab, cx);
            }
        });
        true
    }

    /// `Enter`: ở lại chỗ đang xem. Chưa chọn gì thì lấy kết quả đầu.
    fn confirm(&mut self, beside: bool, window: &mut Window, cx: &mut Context<Self>) {
        // Bộ gõ đang ghép dấu: Enter là chốt chữ
        let composing = (self.input).update(cx, |input, cx| input.marked_text_range(window, cx));
        if composing.is_some() {
            cx.propagate();
            return;
        }
        let first = || self.rows.iter().find_map(|row| self.picked_of(*row));
        let Some(picked) = self.picked.or_else(first) else {
            return;
        };
        let Some((project, hit)) = self.find(picked) else {
            return;
        };
        let text = self.input.read(cx).value().trim().to_owned();
        let saved = self.models.service.remember_search(text, cx);
        cx.spawn(async move |this, cx| {
            if saved.await.is_ok() {
                this.update(cx, |this, cx| this.load_recent(cx)).ok();
            }
        })
        .detach();
        if self.models.library.read(cx).project_id() != Some(project) {
            self.models.dispatch(OpenProject(project), window, cx);
            return;
        }
        let tab = if beside {
            self.go_back(cx);
            let query = self.query(cx);
            let opened = self.models.layout.update(cx, |layout, cx| {
                layout.open(picked.group.0.into(), Target::Other, false, cx)
            });
            self.models.search.update(cx, |search, cx| {
                search.reveal(opened.tab, query, &hit, false, cx)
            });
            opened.tab
        } else {
            self.look(picked, cx);
            let Some(tab) = self.models.layout.read(cx).workspace.active_tab() else {
                return;
            };
            tab.id
        };
        self.picked = Some(picked);
        self.origin = None;
        self.models
            .layout
            .update(cx, |layout, cx| layout.keep(tab, cx));
        self.models
            .search
            .update(cx, |search, cx| search.commit(tab, cx));
        cx.emit(PanelEvent::Read);
    }

    /// Esc lần đầu trả pane về chỗ cũ, lần sau đóng bảng.
    pub fn escape(&mut self, cx: &mut Context<Self>) {
        if !self.go_back(cx) {
            self.close(cx);
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.go_back(cx);
        self.models.search.update(cx, |search, cx| search.clear(cx));
        cx.emit(PanelEvent::Close);
    }

    fn more(&mut self, g: usize, cx: &mut Context<Self>) {
        let Some(group) = self.results.groups.get(g) else {
            return;
        };
        let (key, have) = (group.key(), group.hits.len());
        let missing = (group.total as usize) > have;
        self.expanded.insert(key);
        self.rebuild(cx);
        let Some(request) = self.request(SearchStep::Ranked, cx).filter(|_| missing) else {
            return;
        };
        let task = (self.models.service).search_more(request, key, have, cx);
        self.loading_more = Some(cx.spawn(async move |this, cx| {
            let found = task.await;
            this.update(cx, |this, cx| {
                let Some(group) = this.results.groups.iter_mut().find(|g| g.key() == key) else {
                    return;
                };
                match found {
                    Ok(hits) => {
                        group.hits.extend(hits);
                        group.total = group.hits.len() as u32;
                    }
                    Err(error) => this.error = Some(s::failed(&error.to_string()).into()),
                }
                this.rebuild(cx);
            })
            .ok();
        }));
    }

    fn fold(&mut self, g: usize, cx: &mut Context<Self>) {
        let Some(key) = self.results.groups.get(g).map(HitGroup::key) else {
            return;
        };
        if !self.folded.remove(&key) {
            self.folded.insert(key);
        }
        self.rebuild(cx);
    }

    fn set_kind(&mut self, kind: KindFilter, cx: &mut Context<Self>) {
        self.kind = kind;
        self.run(cx);
    }

    /// Vòng qua các phạm vi. "File này" chỉ có khi đang mở một file.
    fn next_scope(&mut self, cx: &mut Context<Self>) {
        self.go_back(cx);
        let item = self.models.layout.read(cx).active_item();
        self.scope = match (self.scope, item) {
            (SearchScope::Project, _) => SearchScope::All,
            (SearchScope::All, Some(item)) => SearchScope::File(item),
            _ => SearchScope::Project,
        };
        self.run(cx);
    }

    // Vẽ

    fn controls(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let view = cx.entity();
        let kinds = [
            (KindFilter::All, s::ALL_KINDS),
            (KindFilter::Pdf, s::PDF),
            (KindFilter::Note, s::NOTES),
        ];
        let filter = segmented("search-kind", &kinds, self.kind, cx, move |kind, _, cx| {
            view.update(cx, |this, cx| this.set_kind(kind, cx))
        });
        let (count, files) = self.results.totals();
        let scope = match self.scope {
            SearchScope::File(_) => s::SCOPE_FILE,
            SearchScope::Project => s::SCOPE_PROJECT,
            SearchScope::All => s::SCOPE_ALL,
        };
        let ring = t.focus_ring();
        div()
            .v_stack()
            .flex_none()
            .gap(px(space::S6))
            .px(px(space::S8))
            .pb(px(space::S6))
            .child(
                div().h_row().justify_between().child(filter).child(
                    IconButton::new("search-exact", IconName::Quote, s::EXACT_PHRASE)
                        .small()
                        .on(self.exact)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.exact = !this.exact;
                            this.run(cx);
                        })),
                ),
            )
            .child(
                div()
                    .h_row()
                    .justify_between()
                    .px(px(space::S4))
                    .text(text::LABEL)
                    .tabular()
                    .text_color(t.text_secondary)
                    .child(div().children(
                        (count > 0).then(|| s::search_totals(count, files, self.results.loose())),
                    ))
                    .child(
                        div()
                            .id("search-scope")
                            .test_support()
                            .role(Role::Button)
                            .aria_label(format!("{}: {scope}", s::SCOPE))
                            .tab_index(0)
                            .keep_focus()
                            .h_row()
                            .flex_none()
                            .gap(px(space::S2))
                            .rounded(px(radius::ROW))
                            .focus_visible(move |d| d.shadow(ring))
                            .on_click(cx.listener(|this, _, _, cx| this.next_scope(cx)))
                            .child(scope)
                            .child(icon(
                                IconName::ChevronDown,
                                metrics::ICON_SM,
                                t.text_secondary,
                            )),
                    ),
            )
    }

    /// Tối đa một dòng báo, ưu tiên theo docs/ui/search.md mục 4.
    fn notice(&self) -> Option<(IconName, String)> {
        let r = &self.results;
        if let Some(error) = &self.error {
            Some((IconName::CircleAlert, error.to_string()))
        } else if r.rebuilding {
            Some((IconName::LoaderCircle, s::REBUILDING.to_owned()))
        } else if r.loose() {
            Some((IconName::Info, s::LOOSE.to_owned()))
        } else if r.pending_pages > 0 {
            Some((IconName::ScanText, s::pending_pages(r.pending_pages)))
        } else if r.failed_pages > 0 {
            Some((IconName::TriangleAlert, s::failed_pages(r.failed_pages)))
        } else {
            None
        }
    }

    fn row(&self, at: usize, cx: &Context<Self>) -> AnyElement {
        let Some(row) = self.rows.get(at).copied() else {
            return div().into_any_element();
        };
        match row {
            Row::AllTerms => self.label(s::ALL_TERMS.into(), cx).into_any_element(),
            Row::Project(g) => self
                .label(self.results.groups[g].project_name.clone(), cx)
                .into_any_element(),
            Row::File(g) => self.file_row(g, cx),
            Row::Hit(g, h) => self.hit_row(g, h, cx),
            Row::More(g) => {
                let group = &self.results.groups[g];
                let left = group.total - self.visible_hits(group) as u32;
                div()
                    .flex()
                    .pl(px(metrics::SEARCH_TEXT_X + metrics::LIST_PAD))
                    .py(px(space::S4))
                    .text(text::LABEL)
                    .child(link(
                        ("more-hits", g),
                        s::more_hits(left),
                        cx,
                        cx.listener(move |this, _, _, cx| this.more(g, cx)),
                    ))
                    .into_any_element()
            }
        }
    }

    fn label(&self, label: SharedString, cx: &App) -> Div {
        div()
            .pt(px(space::S12))
            .pb(px(space::S4))
            .px(px(space::S12))
            .text(text::LABEL)
            .semibold()
            .text_color(theme(cx).text_secondary)
            .child(label)
    }

    fn file_row(&self, g: usize, cx: &Context<Self>) -> AnyElement {
        let t = theme(cx);
        let group = &self.results.groups[g];
        let folded = self.folded.contains(&group.key());
        let (hover, ring) = (t.bg_hover, t.focus_ring());
        let chevron = if folded {
            IconName::ChevronRight
        } else {
            IconName::ChevronDown
        };
        div()
            .px(px(metrics::LIST_PAD))
            .child(
                div()
                    .id(("hit-file", g))
                    .test_support()
                    .role(Role::TreeItem)
                    .aria_label(group.title.clone())
                    .aria_expanded(!folded)
                    .tab_index(0)
                    .keep_focus()
                    .h_row()
                    .h(px(size::ROW))
                    .gap(px(space::S6))
                    .pl(px(space::S4))
                    .pr(px(space::S8))
                    .rounded(px(radius::ROW))
                    .hover(move |d| d.bg(hover))
                    .focus_visible(move |d| d.shadow(ring))
                    .on_click(cx.listener(move |this, _, _, cx| this.fold(g, cx)))
                    .child(icon(chevron, metrics::ICON_SM, t.text_secondary))
                    .child(kind_icon(group.item, size::ICON, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .medium()
                            .child(group.title.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text(text::SMALL)
                            .tabular()
                            .text_color(t.text_tertiary)
                            .child(s::number(group.total)),
                    ),
            )
            .into_any_element()
    }

    fn hit_row(&self, g: usize, h: usize, cx: &Context<Self>) -> AnyElement {
        let t = theme(cx);
        let hit = &self.results.groups[g].hits[h];
        let picked = self.picked_of(Row::Hit(g, h));
        let selected = picked.is_some() && picked == self.picked;
        let hover = t.bg_hover;
        let color: Hsla = if selected {
            t.text_primary
        } else {
            t.text_secondary
        };
        let mark = HighlightStyle {
            color: Some(t.text_primary),
            font_weight: Some(FontWeight::MEDIUM),
            background_color: Some(if t.dark {
                t.match_bg.opacity(metrics::MATCH_DARK)
            } else {
                t.match_bg
            }),
            ..Default::default()
        };
        let words = StyledText::new(hit.text.clone())
            .with_highlights(hit.marks.iter().map(|m| (m.clone(), mark)));
        div()
            .px(px(metrics::LIST_PAD))
            .child(
                div()
                    .id(("hit", g * metrics::SEARCH_ID_STEP + h))
                    .test_support()
                    .role(Role::TreeItem)
                    .aria_label(hit.text.clone())
                    .aria_selected(selected)
                    .keep_focus()
                    .flex()
                    .py(px(space::S4 + 1.0))
                    .pr(px(space::S6))
                    .rounded(px(radius::ROW))
                    .text(text::LABEL)
                    .text_color(color)
                    .when(selected, |d| d.bg(t.bg_selected))
                    .when(!selected, |d| d.hover(move |d| d.bg(hover)))
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        let Some(picked) = this.picked_of(Row::Hit(g, h)) else {
                            return;
                        };
                        if event.modifiers().alt {
                            this.picked = Some(picked);
                            this.confirm(true, window, cx);
                        } else if event.click_count() > 1 {
                            this.picked = Some(picked);
                            this.confirm(false, window, cx);
                        } else {
                            this.look(picked, cx);
                        }
                    }))
                    .child(
                        div()
                            .flex_none()
                            .w(px(metrics::SEARCH_TEXT_X))
                            .pr(px(space::S6))
                            .text_right()
                            .tabular()
                            .children(hit.page.map(|p| p.display().to_string())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .v_stack()
                            .when(hit.blurry, |d| {
                                d.child(
                                    div()
                                        .h_row()
                                        .gap(px(space::S4))
                                        .text_color(t.warning)
                                        .child(icon(
                                            IconName::ScanSearch,
                                            metrics::ICON_XS,
                                            t.warning,
                                        ))
                                        .child(s::OCR_BLURRY),
                                )
                            })
                            .children(hit.heading.clone().map(|heading| {
                                div().truncate().text_color(t.text_tertiary).child(heading)
                            }))
                            .child(div().line_clamp(2).child(words)),
                    ),
            )
            .into_any_element()
    }

    fn message(&self, title: &'static str, body: String, cx: &App) -> Div {
        div()
            .v_stack()
            .items_start()
            .gap(px(space::S8))
            .p(px(space::S16))
            .child(div().medium().child(title))
            .child(
                div()
                    .text(text::LABEL)
                    .text_color(theme(cx).text_secondary)
                    .child(body),
            )
    }

    fn body(&self, cx: &Context<Self>) -> AnyElement {
        if !self.rows.is_empty() {
            return div()
                .relative()
                .size_full()
                .child(
                    list(
                        self.list.clone(),
                        cx.processor(|this, at: usize, _, cx| this.row(at, cx)),
                    )
                    .size_full(),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(Scrollbar::vertical(&self.list)),
                )
                .into_any_element();
        }
        if self.query(cx).is_empty() {
            return self.before(cx).into_any_element();
        }
        if !self.fresh || self.error.is_some() {
            return div().into_any_element();
        }
        let out = self.results.filtered_out;
        if out > 0 {
            let pdf = self.kind == KindFilter::Note;
            let kind = if pdf {
                KindFilter::Pdf
            } else {
                KindFilter::Note
            };
            return self
                .message(s::NO_RESULT, s::elsewhere(out, pdf), cx)
                .child(
                    Button::new("other-kind", s::see_kind(pdf))
                        .on_click(cx.listener(move |this, _, _, cx| this.set_kind(kind, cx))),
                )
                .into_any_element();
        }
        self.message(s::NO_RESULT, s::NO_RESULT_HINT.to_owned(), cx)
            .when(self.scope != SearchScope::All, |d| {
                d.child(
                    Button::new("search-everywhere", s::SEARCH_EVERYWHERE).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.scope = SearchScope::All;
                            this.run(cx);
                        },
                    )),
                )
            })
            .into_any_element()
    }

    /// Chưa gõ gì: các lần tìm gần đây.
    fn before(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        if self.recent.is_empty() {
            return div()
                .p(px(space::S16))
                .text(text::LABEL)
                .text_color(t.text_secondary)
                .child(s::SEARCH_INTRO);
        }
        let hover = t.bg_hover;
        div()
            .v_stack()
            .child(self.label(s::RECENT_SEARCHES.into(), cx))
            .children(self.recent.iter().enumerate().map(|(i, query)| {
                let (text, gone) = (query.clone(), query.clone());
                div().px(px(metrics::LIST_PAD)).child(
                    div()
                        .id(("recent-search", i))
                        .test_support()
                        .role(Role::Button)
                        .aria_label(query.clone())
                        .h_row()
                        .h(px(size::ROW))
                        .gap(px(space::S8))
                        .pl(px(space::S8))
                        .pr(px(space::S2))
                        .rounded(px(radius::ROW))
                        .hover(move |d| d.bg(hover))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.enter(Some(text.to_string()), window, cx)
                        }))
                        .child(icon(IconName::History, metrics::ICON_SM, t.text_tertiary))
                        .child(div().flex_1().min_w_0().truncate().child(query.clone()))
                        .child(
                            IconButton::new(("forget-search", i), IconName::X, s::FORGET)
                                .small()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.recent.retain(|q| *q != gone);
                                    let query = gone.to_string();
                                    (this.models.service)
                                        .forget_search(query, cx)
                                        .detach_and_log_err(cx);
                                    cx.notify();
                                })),
                        ),
                )
            }))
    }

    pub fn hints(&self, cx: &App) -> Div {
        div()
            .h_row()
            .gap(px(space::S8))
            .child(hint("down", s::HINT_LOOK, cx))
            .child(hint(keys::CONFIRM, s::HINT_OPEN, cx))
            .child(hint(keys::CONFIRM_BESIDE, s::HINT_BESIDE, cx))
    }

    /// Các hàng đang có, dạng chữ, cho test.
    pub fn outline(&self) -> Vec<String> {
        let line = |row: &Row| match *row {
            Row::Project(g) => format!("# {}", self.results.groups[g].project_name),
            Row::AllTerms => format!("-- {}", s::ALL_TERMS),
            Row::File(g) => {
                let group = &self.results.groups[g];
                format!("{} {}", group.title, group.total)
            }
            Row::Hit(g, h) => {
                let hit = &self.results.groups[g].hits[h];
                let picked = self.picked_of(*row);
                let mark = if picked == self.picked { "> " } else { "  " };
                let page = hit.page.map_or(0, |p| p.display());
                format!("{mark}{page}")
            }
            Row::More(_) => "+".to_owned(),
        };
        self.rows.iter().map(line).collect()
    }

    pub fn notice_text(&self) -> Option<String> {
        self.notice().map(|n| n.1)
    }
}

impl Render for SearchPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let notice = self.notice().map(|(name, words)| {
            div()
                .flex()
                .flex_none()
                .gap(px(space::S8))
                .px(px(space::S12))
                .py(px(space::S6))
                .bg(t.bg_sunken)
                .border_b_1()
                .border_color(t.border_subtle)
                .text(text::LABEL)
                .text_color(t.text_secondary)
                .child(icon(name, size::ICON, t.text_secondary))
                .child(div().flex_1().min_w_0().child(words))
        });
        let typed = !self.query(cx).is_empty();
        div()
            .id("search-panel")
            .key_context(SEARCH)
            .role(Role::Search)
            .aria_label(s::SEARCH_RESULTS)
            .size_full()
            .v_stack()
            .on_action(cx.listener(|this, _: &ListUp, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &ListDown, _, cx| this.step(1, cx)))
            .on_action(
                cx.listener(|this, _: &ListConfirm, window, cx| this.confirm(false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ListConfirmBeside, window, cx| {
                    this.confirm(true, window, cx)
                }),
            )
            .child(
                div().flex_none().p(px(space::S8)).child(
                    field(
                        &self.input,
                        s::FIND_IN_PROJECT,
                        Some(IconName::Search),
                        window,
                        cx,
                    )
                    .h(px(size::BUTTON))
                    .pr(px(space::S2))
                    .child(
                        IconButton::new("close-search", IconName::X, s::CLOSE_SEARCH)
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                    ),
                ),
            )
            .children(typed.then(|| self.controls(cx)))
            .children(notice)
            .child(div().flex_1().min_h_0().child(self.body(cx)))
    }
}

/// Mục đang chọn thuộc file nào, để test và sidebar cùng dùng.
impl SearchPanel {
    pub fn picked_item(&self) -> Option<ItemId> {
        self.picked.map(|p| p.group.0)
    }
}
