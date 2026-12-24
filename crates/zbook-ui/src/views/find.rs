//! Thanh tìm trong một file (`Ctrl+F`), nổi ở góc phải trên của pane (docs/ui/search.md mục 6).

use crate::actions::*;
use crate::model::Models;
use crate::model::search::*;
use crate::service::ItemId;
use crate::strings as s;
use crate::theme::tokens::{size, space, text};
use crate::theme::{IconName, StyledExt, theme};
use crate::ui::menu::float;
use crate::ui::{Button, IconButton, field};
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Task,
    Window, accesskit::Role, div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{InputEvent, InputState};
use zbook_core::PageIx;
use zbook_core::query::Query;
use zbook_core::workspace::Tab;

pub struct FindClosed;

pub struct FindBar {
    models: Models,
    tab: Tab,
    item: ItemId,
    input: Entity<InputState>,
    hits: Vec<HitPos>,
    at: usize,
    /// Trang đang đọc trước khi gõ. Gõ thêm chữ thì tìm lại từ đây, không trôi dần về cuối file.
    from: Option<PageIx>,
    /// Kết quả đang có là của câu đang gõ.
    fresh: bool,
    /// Không có trong file: số chỗ trong cả project, khi đã đếm xong.
    in_project: Option<u32>,
    error: Option<SharedString>,
    last_text: SharedString,
    /// Đã ghi chỗ đang đọc để `Alt+←` quay lại.
    left: bool,
    searching: Option<Task<()>>,
}

impl EventEmitter<FindClosed> for FindBar {}

impl Focusable for FindBar {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl FindBar {
    pub fn new(
        tab: Tab,
        item: ItemId,
        models: Models,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(s::FIND_IN_FILE));
        cx.subscribe_in(&input, window, |this, _, event, _, cx| match event {
            InputEvent::Change => this.changed(cx),
            _ => cx.notify(),
        })
        .detach();
        Self {
            models,
            tab,
            item,
            input,
            hits: Vec::new(),
            at: 0,
            from: None,
            fresh: true,
            in_project: None,
            error: None,
            last_text: SharedString::default(),
            left: false,
            searching: None,
        }
    }

    /// Mở thanh, hoặc bấm `Ctrl+F` lần nữa: điền chữ đang chọn trong file nếu có, rồi chọn cả ô.
    pub fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.models.selected_text(self.tab.id, cx);
        self.from = self.models.reading.read(cx).page(self.tab.id);
        self.input.update(cx, |input, cx| {
            if let Some(text) = selected {
                input.set_value(text, window, cx);
            }
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        self.changed(cx);
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let value = self.input.read(cx).value();
        if std::mem::replace(&mut self.last_text, value.clone()) == value {
            return;
        }
        let query = Query::parse(&value);
        self.error = None;
        self.in_project = None;
        cx.notify();
        if query.is_empty() {
            self.searching = None;
            self.hits.clear();
            self.hide(cx);
            return;
        }
        self.fresh = false;
        let task = (self.models.service).find_in_file(self.item, query.clone(), cx);
        self.searching = Some(cx.spawn(async move |this, cx| {
            let found = task.await;
            let count = this.update(cx, |this, cx| this.show(found, query, cx));
            let Ok(Some(count)) = count else { return };
            let found = count.await;
            this.update(cx, |this, cx| {
                this.in_project = found.ok().map(|r| r.totals().0);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Trả về việc đếm trong cả project khi file này không có.
    fn show(
        &mut self,
        found: anyhow::Result<Vec<HitPos>>,
        query: Query,
        cx: &mut Context<Self>,
    ) -> Option<Task<anyhow::Result<SearchResults>>> {
        self.fresh = true;
        cx.notify();
        match found {
            Ok(hits) => self.hits = hits,
            Err(error) => {
                self.hits.clear();
                self.error = Some(s::failed(&error.to_string()).into());
                return None;
            }
        }
        if self.hits.is_empty() {
            self.hide(cx);
            let request = SearchRequest {
                project: self.models.library.read(cx).project_id()?,
                query,
                kind: KindFilter::All,
                scope: SearchScope::Project,
                step: SearchStep::Ranked,
            };
            return Some(self.models.service.search(request, cx));
        }
        // Từ chỗ đang đọc trở đi
        let next = self.hits.iter().position(|h| h.page >= self.from);
        self.go(next.unwrap_or(0), cx);
        None
    }

    fn hide(&self, cx: &mut Context<Self>) {
        let tab = self.tab.id;
        (self.models.search).update(cx, |search, cx| search.hide(tab, cx));
    }

    fn go(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(&place) = self.hits.get(at) else {
            return;
        };
        self.at = at;
        if !std::mem::replace(&mut self.left, true)
            && let Some((pane, _)) = self.models.layout.read(cx).workspace.find(self.tab.id)
        {
            let tab = self.tab;
            self.models.reading.update(cx, |reading, cx| {
                let from = reading.spot(tab);
                reading.leave(pane, from, cx);
            });
        }
        let (tab, query) = (self.tab.id, Query::parse(&self.last_text));
        self.models.search.update(cx, |search, cx| {
            search.reveal(tab, query, place, false, cx);
            search.commit(tab, cx);
        });
        cx.notify();
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        // Bộ gõ đang ghép dấu: Enter là chốt chữ
        if self.input.read(cx).is_composing() {
            cx.propagate();
            return;
        }
        // Chỗ khớp trong `hits` còn là của từ khóa trước: có kết quả mới thì thanh tự nhảy
        let len = self.hits.len();
        if self.fresh && len > 0 {
            let by = if forward { 1 } else { len - 1 };
            self.go((self.at + by) % len, cx);
            self.from = self.hits[self.at].page;
        }
    }

    /// Đóng thanh, ở lại trang đang xem.
    fn close(&mut self, cx: &mut Context<Self>) {
        self.hide(cx);
        cx.emit(FindClosed);
    }

    /// Mang từ khóa sang tìm cả project.
    fn widen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = self.last_text.to_string();
        self.close(cx);
        self.models.dispatch(SearchContent(words), window, cx);
    }

    /// `3 / 9`, cho giao diện và cho test.
    pub fn count(&self) -> Option<String> {
        if Query::parse(&self.last_text).is_empty() {
            return None;
        }
        let at = if self.hits.is_empty() { 0 } else { self.at + 1 };
        Some(s::find_count(at, self.hits.len()))
    }

    pub fn missing(&self) -> bool {
        self.fresh && self.hits.is_empty() && self.count().is_some()
    }
}

impl Render for FindBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let (missing, none) = (self.missing(), self.hits.is_empty());
        let count = self.count().map(|count| {
            div()
                .flex_none()
                .text(text::SMALL)
                .tabular()
                .text_color(if missing { t.danger } else { t.text_tertiary })
                .child(count)
        });
        let button =
            |id: &'static str, name, label: &'static str| IconButton::new(id, name, label).small();
        let bar = float(cx)
            .h_row()
            .gap(px(space::S4))
            .p(px(space::S6))
            .child(
                field(
                    &self.input,
                    s::FIND_IN_FILE,
                    Some(IconName::Search),
                    window,
                    cx,
                )
                .flex_1()
                .min_w_0()
                .h(px(size::BUTTON))
                .children(count),
            )
            .child(
                button("find-previous", IconName::ArrowUp, s::FIND_PREVIOUS)
                    .key(keys::PREVIOUS)
                    .disabled(none)
                    .on_click(cx.listener(|this, _, _, cx| this.step(false, cx))),
            )
            .child(
                button("find-next", IconName::ArrowDown, s::FIND_NEXT)
                    .key(keys::CONFIRM)
                    .disabled(none)
                    .on_click(cx.listener(|this, _, _, cx| this.step(true, cx))),
            )
            .child(
                button("find-project", IconName::Library, s::FIND_IN_WHOLE_PROJECT)
                    .key(keys::SEARCH_PROJECT)
                    .on_click(cx.listener(|this, _, window, cx| this.widen(window, cx))),
            )
            .child(
                button("find-close", IconName::X, s::CLOSE)
                    .key(keys::CANCEL)
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            );
        let note = match (&self.error, missing) {
            (Some(error), _) => Some((error.clone(), None)),
            (None, true) => Some(match self.in_project {
                Some(0) => (s::NOT_IN_PROJECT.into(), None),
                count => (s::NOT_IN_FILE.into(), count),
            }),
            (None, false) => None,
        };
        let note = note.map(|(words, count): (SharedString, Option<u32>)| {
            float(cx)
                .h_row()
                .gap(px(space::S8))
                .px(px(space::S12))
                .py(px(space::S8 + space::S2))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text(text::LABEL)
                        .when(self.error.is_some(), |d| d.text_color(t.danger))
                        .child(words),
                )
                .children(count.map(|n| {
                    Button::new("see-in-project", s::see_in_project(n))
                        .icon(IconName::Library)
                        .on_click(cx.listener(|this, _, window, cx| this.widen(window, cx)))
                }))
        });
        div()
            .id("find")
            .test_support()
            .role(Role::Search)
            .aria_label(s::FIND_IN_FILE)
            .key_context(FIND)
            .occlude()
            .v_stack()
            .gap(px(space::S4))
            .on_action(cx.listener(|this, _: &FindNext, _, cx| this.step(true, cx)))
            .on_action(cx.listener(|this, _: &FindPrevious, _, cx| this.step(false, cx)))
            .on_action(cx.listener(|this, _: &CloseFind, _, cx| this.close(cx)))
            .child(bar)
            .children(note)
    }
}
