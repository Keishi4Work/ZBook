//! Bảng tìm trong nội dung: thay danh sách file của sidebar khi mở (docs/ui/search.md).

use crate::actions::*;
use crate::model::Models;
use crate::model::reading::Spot;
use crate::model::search::*;
use crate::service::{DocStatus, ItemId, ProjectSummary, SavedLayout};
use crate::strings as s;
use crate::theme::tokens::{font, radius, size, space, text};
use crate::theme::{IconName, StyledExt, inset, metrics, theme};
use crate::ui::menu::{MenuEntry, MenuItem};
use crate::ui::{Button, IconButton, KeepFocus, Tip, field, icon, kind_icon, link, segmented};
use gpui::{
    AnyElement, AnyView, AnyWindowHandle, App, AppContext, ClickEvent, Context, Div, Entity,
    EventEmitter, FocusHandle, Focusable, FontWeight, HighlightStyle, Hsla, InteractiveElement,
    IntoElement, ListAlignment, ListState, ParentElement, Pixels, Point, Render, SharedString,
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
use zbook_core::workspace::{Tab, TabId, Target, Workspace};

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

/// Phím bấm khi kết quả của câu đang gõ chưa về, làm khi kết quả tới.
enum Wanted {
    Step(isize),
    Open {
        beside: bool,
        window: AnyWindowHandle,
    },
}

/// Chỗ người dùng đứng trước lượt xem trước đầu tiên. Chụp một lần, mũi tên tiếp theo không ghi đè.
struct Origin {
    pane: usize,
    tab: Option<Tab>,
    home: bool,
    before: SavedLayout,
    /// Chỗ đang đọc ở từng tab.
    spots: Vec<(TabId, Spot)>,
    /// Các tab ngay sau lần xem trước gần nhất. Khác đi nghĩa là người dùng đã tự sửa bố cục.
    after: Workspace,
    /// Tab đang xem trước.
    now: TabId,
    /// Các tab do lượt xem trước tạo ra.
    opened: Vec<TabId>,
    /// Mọi tab đã bị lượt xem trước làm đổi chỗ đang đọc.
    moved: Vec<TabId>,
    /// Đã ghi một chỗ vào lịch sử `Alt+←`.
    left: bool,
}

pub struct SearchPanel {
    models: Models,
    pub input: Entity<InputState>,
    kind: KindFilter,
    exact: bool,
    scope: SearchScope,
    results: SearchResults,
    /// Câu hỏi mà `results` trả lời. Trong lúc gõ, kết quả cũ còn trên màn hình cho khỏi nháy.
    answers: Option<SearchRequest>,
    /// Nhóm đã nhận thêm kết quả ở lượt sau: thứ tự không còn giống kho.
    merged: HashSet<GroupKey>,
    wanted: Option<Wanted>,
    /// Đã có kết quả để nói số chỗ, hoặc nói không có.
    fresh: bool,
    error: Option<SharedString>,
    recent: Vec<SharedString>,
    /// Lần tìm gần đây đang chọn bằng phím mũi tên.
    recent_at: Option<usize>,
    /// Chỗ đến từ trang vừa nhận dạng xong.
    new: HashSet<HitAt>,
    /// Số trang đã nhận dạng ở lần tìm gần nhất.
    recognized: u32,
    picked: Option<HitAt>,
    origin: Option<Origin>,
    folded: HashSet<GroupKey>,
    /// Nhóm đã bấm "Xem thêm".
    expanded: HashSet<GroupKey>,
    rows: Vec<Row>,
    list: ListState,
    last_text: SharedString,
    searching: Option<Task<()>>,
    again: Option<Task<()>>,
    /// Đã hẹn tìm lại, chưa tới giờ.
    again_due: bool,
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
        cx.observe(&models.library, |this, _, cx| {
            this.drop_removed(cx);
            this.search_again_soon(cx);
            cx.notify();
        })
        .detach();
        cx.subscribe(&models.search, |this, _, event, cx| {
            // Người dùng bắt đầu đọc ngay ở chỗ đang xem trước
            if let SearchEvent::Commit(tab) = *event
                && this.origin.as_ref().is_some_and(|o| o.now == tab)
            {
                this.stay(cx);
            }
        })
        .detach();
        let mut this = Self {
            models,
            input,
            kind: KindFilter::default(),
            exact: false,
            scope: SearchScope::default(),
            results: SearchResults::default(),
            answers: None,
            merged: HashSet::new(),
            wanted: None,
            fresh: true,
            error: None,
            recent: Vec::new(),
            recent_at: None,
            new: HashSet::new(),
            recognized: 0,
            picked: None,
            origin: None,
            folded: HashSet::new(),
            expanded: HashSet::new(),
            rows: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(metrics::SEARCH_OVERDRAW)),
            last_text: SharedString::default(),
            searching: None,
            again: None,
            again_due: false,
            loading_more: None,
        };
        this.recognized = this.count_recognized(cx);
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

    fn count_recognized(&self, cx: &App) -> u32 {
        let project = self.models.library.read(cx).current.iter();
        project
            .flat_map(|p| &p.pdfs)
            .map(|pdf| match pdf.status {
                DocStatus::Ocr { done, .. } => done,
                DocStatus::Ready => pdf.page_count.unwrap_or(0),
                _ => 0,
            })
            .sum()
    }

    /// Có trang vừa nhận dạng xong: tìm lại, chỗ mới vào cuối với nhãn "Mới". Gộp cả đợt vào một lần.
    fn search_again_soon(&mut self, cx: &mut Context<Self>) {
        let recognized = self.count_recognized(cx);
        if std::mem::replace(&mut self.recognized, recognized) >= recognized
            || self.query(cx).is_empty()
            || self.again_due
        {
            return;
        }
        self.again_due = true;
        self.again = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(metrics::SEARCH_AGAIN_MS))
                .await;
            let task = this.update(cx, |this, cx| {
                // Không thả `again` ở đây: hàm này đang chạy bên trong chính nó
                this.again_due = false;
                let request = this.request(SearchStep::Ranked, cx)?;
                Some((request.clone(), this.models.service.search(request, cx)))
            });
            let Ok(Some((asked, task))) = task else {
                return;
            };
            let Ok(found) = task.await else { return };
            this.update(cx, |this, cx| {
                // Trong lúc chờ, người dùng đã tìm thứ khác
                if this.fresh && this.answers.as_ref() == Some(&asked) && !this.stale(cx) {
                    this.merge(found, true);
                    this.rebuild(cx);
                }
            })
            .ok();
        }));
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

    /// `results` còn là của câu trước.
    fn stale(&self, cx: &App) -> bool {
        !self.query(cx).is_empty() && self.answers != self.request(SearchStep::Ranked, cx)
    }

    fn merge(&mut self, found: SearchResults, tag: bool) {
        self.merged
            .extend(self.results.groups.iter().map(HitGroup::key));
        let new = self.results.extend(found);
        if tag {
            self.new.extend(new);
        }
        self.error = None;
    }

    /// Bỏ kết quả của file hay project vừa gỡ, và theo tên mới.
    fn drop_removed(&mut self, cx: &mut Context<Self>) {
        let library = self.models.library.read(cx);
        let here = library.project_id();
        let before = self.results.groups.len();
        let mut renamed = false;
        self.results.groups.retain_mut(|group| {
            if Some(group.project) != here {
                return library.projects.iter().any(|p| p.id == group.project);
            }
            let Some(title) = library.title(group.item) else {
                return false;
            };
            renamed |= title != group.title;
            group.title = title;
            true
        });
        if renamed || self.results.groups.len() != before {
            self.rebuild(cx);
        }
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
        self.new.clear();
        self.wanted = None;
        self.recent_at = None;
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
            self.answers = None;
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
        let answers = self.request(SearchStep::Ranked, cx);
        match found {
            // Đang xem trước một chỗ: danh sách không được xáo lại dưới tay người dùng
            Ok(found) if self.picked.is_some() && self.answers == answers => {
                self.merge(found, false);
            }
            Ok(found) => {
                self.results = found;
                self.merged.clear();
                self.list.reset(0);
            }
            Err(error) => {
                self.results = SearchResults::default();
                self.error = Some(s::failed(&error.to_string()).into());
            }
        }
        self.answers = answers;
        self.fresh |= last || self.error.is_none();
        self.rebuild(cx);
        match self.wanted.take() {
            Some(Wanted::Step(by)) => self.step(by, cx),
            Some(Wanted::Open { beside, window }) => {
                let view = cx.weak_entity();
                cx.defer(move |cx| {
                    let open = |_: AnyView, window: &mut Window, cx: &mut App| {
                        view.update(cx, |this, cx| {
                            // Đã sang chỗ khác trong lúc chờ thì thôi
                            if this.input.focus_handle(cx).is_focused(window) {
                                this.confirm(beside, window, cx);
                            }
                        })
                        .ok();
                    };
                    window.update(cx, open).ok();
                });
            }
            None => {}
        }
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
        // Giữ chỗ cuộn: chỉ thay đoạn khác với danh sách cũ
        let old = self.list.item_count();
        let before = if old == self.rows.len() {
            &self.rows[..]
        } else {
            &[]
        };
        let same = |pairs: &mut dyn Iterator<Item = (&Row, &Row)>| {
            pairs.take_while(|(new, old)| new == old).count()
        };
        let head = same(&mut rows.iter().zip(before));
        let tail = same(&mut rows[head..].iter().rev().zip(before[head..].iter().rev()));
        self.list.splice(head..old - tail, rows.len() - tail - head);
        self.rows = rows;
        cx.notify();
    }

    fn picked_of(&self, row: Row) -> Option<HitAt> {
        let Row::Hit(g, h) = row else { return None };
        let group = self.results.groups.get(g)?;
        let hit = group.hits.get(h)?;
        Some(HitAt {
            group: group.key(),
            page: hit.page,
            at: hit.at,
        })
    }

    fn find(&self, picked: HitAt) -> Option<(ProjectId, SearchHit)> {
        let group = (self.results.groups.iter()).find(|g| g.key() == picked.group)?;
        let hit = (group.hits.iter()).find(|h| (h.page, h.at) == (picked.page, picked.at))?;
        Some((group.project, hit.clone()))
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        if self.query(cx).is_empty() {
            let last = self.recent.len().checked_sub(1);
            self.recent_at = last.map(|last| match self.recent_at {
                Some(at) => at.saturating_add_signed(by).min(last),
                None if by > 0 => 0,
                None => last,
            });
            cx.notify();
            return;
        }
        if self.stale(cx) {
            self.wanted = Some(Wanted::Step(by));
            return;
        }
        let hits: Vec<(usize, HitAt)> = (self.rows.iter().enumerate())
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
    fn look(&mut self, picked: HitAt, cx: &mut Context<Self>) {
        self.picked = Some(picked);
        cx.notify();
        let Some((project, hit)) = self.find(picked) else {
            return;
        };
        let library = self.models.library.read(cx);
        if library.project_id() != Some(project) || !library.has(picked.group.0) {
            return;
        }
        let layout = self.models.layout.read(cx);
        let reading = self.models.reading.read(cx);
        let mut origin = self.origin.take().unwrap_or_else(|| Origin {
            pane: layout.workspace.focused(),
            tab: layout.workspace.active_tab(),
            home: layout.shows_home(),
            before: layout.save(),
            spots: (layout.panes().iter().flat_map(|p| &p.tabs))
                .filter(|tab| reading.page(tab.id).is_some())
                .map(|tab| (tab.id, reading.spot(*tab)))
                .collect(),
            after: Workspace::default(),
            now: TabId(0),
            opened: Vec::new(),
            moved: Vec::new(),
            left: false,
        });
        let pane = origin.pane;
        if !origin.left
            && !origin.home
            && let Some(tab) = origin.tab
        {
            // Lịch sử `Alt+←` chỉ thêm một mục cho cả lượt xem trước
            origin.left = true;
            self.models.reading.update(cx, |reading, cx| {
                let from = reading.spot(tab);
                reading.leave(pane, from, cx);
            });
        }
        let opened = self.models.layout.update(cx, |layout, cx| {
            layout.focus(pane, cx);
            let opened = layout.open(picked.group.0.into(), Target::Focused, true, cx);
            origin.after = layout.workspace.clone();
            opened
        });
        origin.now = opened.tab;
        if !opened.reused {
            origin.opened.push(opened.tab);
        }
        if !origin.moved.contains(&opened.tab) {
            origin.moved.push(opened.tab);
        }
        if origin.left {
            (self.models.reading).update(cx, |r, cx| r.land(pane, opened.tab, hit.page, cx));
        }
        self.origin = Some(origin);
        let query = self.query(cx);
        self.models.search.update(cx, |search, cx| {
            search.reveal(opened.tab, query, hit.place(), true, cx)
        });
    }

    /// Ở lại chỗ đang xem trước: giữ tab đó, trả các tab khác về chỗ đang đọc.
    fn stay(&mut self, cx: &mut Context<Self>) {
        let Some(origin) = self.origin.take() else {
            return;
        };
        let now = origin.now;
        (self.models.layout).update(cx, |layout, cx| layout.keep(now, cx));
        self.models.search.update(cx, |search, cx| {
            for tab in origin.moved.into_iter().filter(|tab| *tab != now) {
                search.restore(tab, cx);
            }
        });
    }

    /// Trả pane về đúng file và chỗ đang đọc trước khi xem trước. `false` khi chưa xem trước gì.
    pub fn go_back(&mut self, cx: &mut Context<Self>) -> bool {
        self.picked = None;
        let Some(origin) = self.origin.take() else {
            return false;
        };
        cx.notify();
        if origin.left {
            (self.models.reading).update(cx, |r, cx| r.take_back(origin.pane, cx));
        }
        let library = self.models.library.read(cx);
        let mut before = origin.before;
        let tabs = |w: &Workspace| -> Vec<Tab> {
            (w.panes().iter()).flat_map(|p| p.tabs.clone()).collect()
        };
        for tab in tabs(&before.workspace) {
            if ItemId::from_tab(tab.kind).is_some_and(|item| !library.has(item)) {
                before.workspace.close_kind(tab.kind);
            }
        }
        let spots = origin.spots;
        let spot = |tab: TabId| spots.iter().find(|s| s.0 == tab).map(|s| s.1);
        // Tab phải mở lại thì nội dung của nó dựng mới, không còn nhớ chỗ đang đọc
        let lost: Vec<(TabId, Spot)> = self.models.layout.update(cx, |layout, cx| {
            if layout.workspace.same_tabs(&origin.after) {
                let lost = (tabs(&before.workspace).into_iter())
                    .filter(|tab| layout.tab(tab.id).is_none())
                    .filter_map(|tab| Some((tab.id, spot(tab.id)?)))
                    .collect();
                layout.restore(before, origin.home, cx);
                return lost;
            }
            let mut lost = Vec::new();
            let kept = |tab: &Tab| before.workspace.find(tab.id).is_some();
            let tab = origin.tab.filter(kept).map(|tab| {
                if layout.tab(tab.id).is_some() {
                    layout.activate(tab.id, cx);
                    tab.id
                } else {
                    layout.focus(origin.pane, cx);
                    let opened = layout.open(tab.kind, Target::Focused, tab.preview, cx).tab;
                    lost.extend(spot(tab.id).map(|spot| (opened, spot)));
                    opened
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
            lost
        });
        self.models.search.update(cx, |search, cx| {
            for tab in origin.moved {
                search.restore(tab, cx);
            }
            for (tab, spot) in lost {
                search.jump(tab, spot.page, spot.y, cx);
            }
        });
        true
    }

    /// Sắp sang project khác.
    pub fn leave_project(&mut self, cx: &mut Context<Self>) {
        let picked = self.picked;
        self.go_back(cx);
        self.picked = picked;
    }

    /// Đã sang project khác, danh sách ở lại vì đang tìm trong mọi project.
    pub fn moved_to(&mut self, project: ProjectId, cx: &mut Context<Self>) {
        self.origin = None;
        self.wanted = None;
        if let Some(answers) = &mut self.answers {
            answers.project = project;
        }
        cx.notify();
    }

    /// `Enter`: ở lại chỗ đang xem. Chưa chọn gì thì lấy kết quả đầu.
    fn confirm(&mut self, beside: bool, window: &mut Window, cx: &mut Context<Self>) {
        // Bộ gõ đang ghép dấu: Enter là chốt chữ
        if self.input.read(cx).is_composing() {
            cx.propagate();
            return;
        }
        if let Some(query) = self.recent_at.and_then(|at| self.recent.get(at)) {
            return self.enter(Some(query.to_string()), window, cx);
        }
        if self.stale(cx) {
            let window = window.window_handle();
            self.wanted = Some(Wanted::Open { beside, window });
            return;
        }
        let first = || self.rows.iter().find_map(|row| self.picked_of(*row));
        let picked = self.picked.filter(|picked| self.find(*picked).is_some());
        if let Some(picked) = picked.or_else(first) {
            self.open(picked, beside, window, cx);
        }
    }

    fn open(&mut self, picked: HitAt, beside: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((project, hit)) = self.find(picked) else {
            return;
        };
        let library = self.models.library.read(cx);
        let here = library.project_id() == Some(project);
        if here && !library.has(picked.group.0) {
            return;
        }
        let text = self.input.read(cx).value().trim().to_owned();
        let saved = self.models.service.remember_search(text, cx);
        cx.spawn(async move |this, cx| {
            if saved.await.is_ok() {
                this.update(cx, |this, cx| this.load_recent(cx)).ok();
            }
        })
        .detach();
        if !here {
            let waiting = Waiting {
                project,
                item: picked.group.0,
                hit,
                query: self.query(cx),
            };
            (self.models.search).update(cx, |search, _| search.waiting = Some(waiting));
            self.picked = Some(picked);
            self.models.dispatch(OpenProject(project), window, cx);
            return;
        }
        let tab = if beside {
            self.go_back(cx);
            let query = self.query(cx);
            let item = picked.group.0;
            let models = self.models.clone();
            let tab = models.open_page(item.into(), hit.page, Target::Other, cx);
            self.models.search.update(cx, |search, cx| {
                search.reveal(tab, query, hit.place(), false, cx)
            });
            self.picked = Some(picked);
            tab
        } else {
            self.look(picked, cx);
            let Some(tab) = self.origin.as_ref().map(|o| o.now) else {
                return;
            };
            self.stay(cx);
            tab
        };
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
        let missing = (group.total as usize) > have && !self.stale(cx);
        // Nhóm đã ghép hai lượt thì `have` chỗ đầu trong kho không phải `have` chỗ đang có
        let skip = if self.merged.contains(&key) { 0 } else { have };
        self.expanded.insert(key);
        self.rebuild(cx);
        let Some(request) = self.request(SearchStep::Ranked, cx).filter(|_| missing) else {
            return;
        };
        let task = (self.models.service).search_more(request, key, skip, cx);
        self.loading_more = Some(cx.spawn(async move |this, cx| {
            let found = task.await;
            this.update(cx, |this, cx| {
                let Some(group) = this.results.groups.iter_mut().find(|g| g.key() == key) else {
                    return;
                };
                match found {
                    Ok(hits) => {
                        for hit in hits {
                            if !group.has(&hit) {
                                group.hits.push(hit);
                            }
                        }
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

    pub fn set_scope(&mut self, scope: SearchScope, cx: &mut Context<Self>) {
        self.scope = scope;
        self.run(cx);
    }

    /// Project vừa đổi do mở một kết quả ở project khác: giữ bảng, "Project này" từ giờ là project mới.
    pub fn spans_projects(&self) -> bool {
        self.scope == SearchScope::All
    }

    /// Menu phạm vi. "File này" là file đang đọc, không phải file đang xem trước.
    fn scope_menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let library = self.models.library.read(cx);
        let item = match &self.origin {
            Some(origin) if !origin.home => origin.tab.and_then(|t| ItemId::from_tab(t.kind)),
            Some(_) => None,
            None => self.models.layout.read(cx).active_item(),
        };
        let in_file = matches!(self.scope, SearchScope::File(_));
        let mut entries: Vec<MenuEntry> = Vec::new();
        if let Some(item) = item {
            let scope = SetSearchScope(SearchScope::File(item));
            let title = library.title(item).unwrap_or_default();
            entries.push(
                MenuItem::choice(in_file, s::SCOPE_FILE, scope)
                    .meta(title)
                    .into(),
            );
        }
        let (pdfs, notes) = library
            .current
            .as_ref()
            .map_or((0, 0), |p| (p.pdfs.len(), p.notes.len()));
        let here = MenuItem::choice(
            self.scope == SearchScope::Project,
            s::SCOPE_PROJECT,
            SetSearchScope(SearchScope::Project),
        );
        entries.push(here.meta(s::files(pdfs, notes)).into());
        let sum = |f: fn(&ProjectSummary) -> usize| library.projects.iter().map(f).sum();
        let all = MenuItem::choice(
            self.scope == SearchScope::All,
            s::SCOPE_ALL,
            SetSearchScope(SearchScope::All),
        );
        entries.push(
            all.meta(s::files(sum(|p| p.pdf_count), sum(|p| p.note_count)))
                .into(),
        );
        (self.models.menus).update(cx, |menus, cx| menus.open(entries, at, cx));
    }

    /// Danh sách trang không nhận dạng được, chọn một trang để mở.
    fn failed_menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let library = self.models.library.read(cx);
        let failed = &self.results.failed;
        let entries = (failed.iter())
            .filter_map(|(doc, page)| {
                let item = ItemId::Pdf(*doc);
                let title = library.title(item)?;
                let open = OpenPage {
                    item,
                    page: Some(*page),
                    place: Place::Focused,
                };
                let row = MenuItem::new(IconName::FileText, title, open);
                Some(row.meta(s::page(page.display())).into())
            })
            .take(metrics::FAILED_LISTED)
            .collect();
        (self.models.menus).update(cx, |menus, cx| menus.open(entries, at, cx));
    }

    // Vẽ

    fn totals(&self) -> String {
        let (count, files) = self.results.totals();
        if count == 0 {
            s::no_hits()
        } else if self.kind == KindFilter::Note && !self.results.loose() {
            s::note_totals(count, files)
        } else {
            s::search_totals(count, files, self.results.loose())
        }
    }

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
        let empty = self.query(cx).is_empty();
        let summary = if empty {
            s::NO_ACCENTS.to_owned()
        } else if self.fresh {
            self.totals()
        } else {
            String::new()
        };
        let hover = t.bg_hover;
        let on = self.exact;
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
            .border_b_1()
            .border_color(t.border_subtle)
            .child(
                div().h_row().justify_between().child(filter).child(
                    // Dấu ngoặc của chữ, không phải icon: đúng thứ người dùng có thể tự gõ
                    div()
                        .id("search-exact")
                        .test_support()
                        .role(Role::Button)
                        .aria_label(s::EXACT_PHRASE)
                        .aria_selected(on)
                        .tab_index(0)
                        .keep_focus()
                        .h_row()
                        .justify_center()
                        .flex_none()
                        .size(px(size::HIT_MIN))
                        .rounded(px(radius::ROW))
                        .font_family(font::READ)
                        .text(text::DIALOG_TITLE)
                        .semibold()
                        .text_color(if on { t.accent } else { t.text_secondary })
                        .when(on, |d| d.bg(t.accent_soft))
                        .when(!on, |d| d.hover(move |d| d.bg(hover)))
                        .focus_visible({
                            let ring = ring.clone();
                            move |d| d.shadow(ring)
                        })
                        .tooltip(Tip::build(s::EXACT_PHRASE, None))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.exact = !this.exact;
                            this.run(cx);
                        }))
                        .child("“”"),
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
                    .child(
                        div()
                            .id("search-totals")
                            .role(Role::Status)
                            .min_w_0()
                            .truncate()
                            .child(summary),
                    )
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
                            .h(px(size::HIT_MIN))
                            .px(px(space::S4))
                            .rounded(px(radius::ROW))
                            .medium()
                            .hover(move |d| d.bg(hover))
                            .focus_visible(move |d| d.shadow(ring))
                            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                                this.scope_menu(event.position(), cx)
                            }))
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
        } else if !r.failed.is_empty() {
            Some((IconName::TriangleAlert, s::failed_pages(r.failed.len())))
        } else {
            None
        }
    }

    fn shows_failed(&self) -> bool {
        (self.notice()).is_some_and(|(name, _)| name == IconName::TriangleAlert)
    }

    fn row(&self, at: usize, cx: &Context<Self>) -> AnyElement {
        let Some(row) = self.rows.get(at).copied() else {
            return div().into_any_element();
        };
        match row {
            Row::AllTerms => self.label(s::ALL_TERMS.into(), cx).into_any_element(),
            Row::Project(g) => self.project_row(g, cx),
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

    fn project_row(&self, g: usize, cx: &App) -> AnyElement {
        let t = theme(cx);
        let group = &self.results.groups[g];
        let same = self
            .results
            .groups
            .iter()
            .filter(|x| x.project == group.project);
        let total = same.map(|x| x.total).sum();
        div()
            .h_row()
            .gap(px(space::S6))
            .pt(px(if g == 0 { space::S4 } else { space::S12 }))
            .px(px(space::S12))
            .text(text::LABEL)
            .child(icon(IconName::Library, metrics::ICON_SM, t.accent))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .semibold()
                    .text_color(t.text_secondary)
                    .child(group.project_name.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text(text::SMALL)
                    .tabular()
                    .text_color(t.text_tertiary)
                    .child(s::number(total)),
            )
            .into_any_element()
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
        let fresh = picked.is_some_and(|p| self.new.contains(&p));
        let words = StyledText::new(hit.text.clone())
            .with_highlights(hit.marks.iter().map(|m| (m.clone(), mark)));
        let tag = |label: &'static str, name: Option<IconName>, ink: Hsla, bg: Hsla| {
            div()
                .h_row()
                .self_start()
                .gap(px(space::S4))
                .px(px(space::S6))
                .rounded(px(radius::ROW))
                .bg(bg)
                .text(text::SMALL)
                .medium()
                .text_color(ink)
                .children(name.map(|name| icon(name, metrics::ICON_XS, ink)))
                .child(label)
        };
        let group = SharedString::from(format!("hit-{g}-{h}"));
        // Kết quả ở project khác thì chưa mở bên cạnh được
        let here =
            self.models.library.read(cx).project_id() == Some(self.results.groups[g].project);
        div()
            .px(px(metrics::LIST_PAD))
            .child(
                div()
                    .id(("hit", g * metrics::SEARCH_ID_STEP + h))
                    .test_support()
                    .group(group.clone())
                    .role(Role::TreeItem)
                    .aria_label(hit.text.clone())
                    .aria_selected(selected)
                    .keep_focus()
                    .relative()
                    .flex()
                    .gap(px(space::S6))
                    .py(px(space::S4 + 1.0))
                    .px(px(space::S8))
                    .rounded(px(radius::ROW))
                    .text(text::LABEL)
                    .line_height(px(metrics::SEARCH_LINE))
                    .text_color(color)
                    .when(selected, |d| d.bg(t.bg_selected))
                    .when(!selected, |d| d.hover(move |d| d.bg(hover)))
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        let Some(picked) = this.picked_of(Row::Hit(g, h)) else {
                            return;
                        };
                        if event.modifiers().alt {
                            this.open(picked, true, window, cx);
                        } else if event.click_count() > 1 {
                            this.open(picked, false, window, cx);
                        } else {
                            this.look(picked, cx);
                        }
                    }))
                    .child(
                        div()
                            .flex_none()
                            .w(px(metrics::SEARCH_PAGE_W))
                            .text_right()
                            .text(text::SMALL)
                            .line_height(px(metrics::SEARCH_LINE))
                            .medium()
                            .tabular()
                            .text_color(t.text_secondary)
                            .children(hit.page.map(|p| p.display().to_string())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .v_stack()
                            .when(hit.blurry, |d| {
                                let name = Some(IconName::ScanSearch);
                                d.child(tag(s::OCR_BLURRY, name, t.warning, t.warning_soft))
                            })
                            .when(fresh, |d| {
                                d.child(tag(s::NEW_HIT, None, t.accent, t.accent_soft))
                            })
                            .child(div().line_clamp(2).text_ellipsis().child(words))
                            .children(hit.heading.clone().map(|heading| {
                                div()
                                    .truncate()
                                    .text(text::SMALL)
                                    .text_color(t.text_tertiary)
                                    .child(heading)
                            })),
                    )
                    .when(here, |d| {
                        d.child(
                            div()
                                .absolute()
                                .right(px(space::S4))
                                .top(px(space::S4))
                                .rounded(px(radius::ROW))
                                .bg(t.bg_raised)
                                .shadow(inset(t.border_subtle, metrics::HAIRLINE))
                                .invisible()
                                .group_hover(group, |d| d.visible())
                                .child(
                                    IconButton::new(
                                        ("hit-beside", g * metrics::SEARCH_ID_STEP + h),
                                        IconName::Columns2,
                                        s::OPEN_BESIDE,
                                    )
                                    .small()
                                    .key(keys::CONFIRM_BESIDE)
                                    .on_click(cx.listener(
                                        move |this, _, window, cx| {
                                            if let Some(picked) = this.picked_of(Row::Hit(g, h)) {
                                                this.open(picked, true, window, cx);
                                            }
                                        },
                                    )),
                                ),
                        )
                    }),
            )
            .into_any_element()
    }

    fn message(&self, name: IconName, title: String, body: String, cx: &App) -> Div {
        div()
            .v_stack()
            .items_start()
            .gap(px(space::S8))
            .px(px(space::S16))
            .py(px(space::S20))
            .child(icon(name, metrics::ICON_EMPTY, theme(cx).text_tertiary))
            .child(div().semibold().child(title))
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
        let words = self.input.read(cx).value();
        let words = words.trim().trim_matches(['"', '“', '”']);
        let out = self.results.filtered_out;
        if out > 0 {
            let pdf = self.kind == KindFilter::Note;
            let (kind, name, other) = if pdf {
                (KindFilter::Pdf, IconName::NotebookPen, IconName::FileText)
            } else {
                (KindFilter::Note, IconName::FileText, IconName::NotebookPen)
            };
            return self
                .message(
                    name,
                    s::not_in_kind(words, !pdf),
                    s::elsewhere(out, pdf),
                    cx,
                )
                .child(
                    Button::new("other-kind", s::see_kind(out, pdf))
                        .icon(other)
                        .on_click(cx.listener(move |this, _, _, cx| this.set_kind(kind, cx))),
                )
                .into_any_element();
        }
        let library = self.models.library.read(cx);
        let place = match self.scope {
            SearchScope::File(item) => library.title(item).unwrap_or_default().to_string(),
            SearchScope::Project => {
                let project = library.current.as_ref();
                project.map_or(String::new(), |p| s::files_and(p.pdfs.len(), p.notes.len()))
            }
            SearchScope::All => s::every_project().to_owned(),
        };
        let why = if self.results.pending_pages > 0 {
            s::NO_RESULT_HINT
        } else {
            s::NO_RESULT_HINT_READY
        };
        self.message(
            IconName::FileSearch,
            s::not_found(words, &place),
            why.to_owned(),
            cx,
        )
        .when(self.scope != SearchScope::All, |d| {
            d.child(
                Button::new("search-everywhere", s::SEARCH_EVERYWHERE)
                    .icon(IconName::Library)
                    .on_click(cx.listener(|this, _, _, cx| this.set_scope(SearchScope::All, cx))),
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
            .child(
                div()
                    .h_row()
                    .justify_between()
                    .pt(px(space::S4))
                    .pl(px(space::S16))
                    .pr(px(space::S8))
                    .text(text::LABEL)
                    .semibold()
                    .text_color(t.text_secondary)
                    .child(s::RECENT_SEARCHES)
                    .child(
                        IconButton::new("forget-all", IconName::Trash2, s::FORGET_ALL)
                            .small()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.recent.clear();
                                this.recent_at = None;
                                this.models.service.forget_search(None, cx).detach();
                                cx.notify();
                            })),
                    ),
            )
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
                        .when(self.recent_at == Some(i), |d| d.bg(t.bg_selected))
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
                                    let query = Some(gone.to_string());
                                    this.recent_at = None;
                                    (this.models.service).forget_search(query, cx).detach();
                                    cx.notify();
                                })),
                        ),
                )
            }))
    }

    /// Chân sidebar: phím dùng được ngay lúc này.
    pub fn hints(&self, window: &Window, cx: &App) -> Div {
        let row = div().flex().gap(px(space::S8)).whitespace_nowrap();
        let key = |key: &str, label: &str| format!("{} {label}", key_label(key));
        if !self.input.focus_handle(cx).is_focused(window) {
            return row.child(key(keys::SEARCH_PROJECT, s::SEARCH_ON));
        }
        let close = key(keys::CANCEL, s::HINT_CLOSE);
        if self.query(cx).is_empty() && !self.recent.is_empty() {
            return row
                .child(format!("↑↓ {}", s::HINT_CHOOSE))
                .child(key(keys::CONFIRM, s::HINT_AGAIN))
                .child(close);
        }
        if self.rows.is_empty() {
            return row.child(close);
        }
        row.child(format!("↑↓ {}", s::HINT_LOOK))
            .child(key(keys::CONFIRM, s::HINT_OPEN))
            .child(key(keys::CONFIRM_BESIDE, s::HINT_BESIDE_SHORT))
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
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(words)
                        .when(self.shows_failed(), |d| {
                            d.child(div().flex().child(link(
                                "failed-pages",
                                s::see_pages(self.results.failed.len()),
                                cx,
                                cx.listener(|this, event: &ClickEvent, _, cx| {
                                    this.failed_menu(event.position(), cx)
                                }),
                            )))
                        }),
                )
        });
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
            .child(self.controls(cx))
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
