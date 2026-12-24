//! Nội dung giữ chỗ của M1. `PdfView` (M2) và `NoteView` (M3) thay vào qua [`ContentProvider`].

use super::progress::{ProgressView, read_menu};
use crate::model::Models;
use crate::model::reading::SeenPage;
use crate::model::search::SearchEvent;
use crate::service::{DocStatus, PdfItem};
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme, tokens};
use crate::ui::{IconButton, icon, ring};
use gpui::{
    AnyView, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Window, accesskit::Role, div,
    prelude::FluentBuilder, px, relative,
};
use gpui_kit::TestSupportExt;
use zbook_core::PageIx;
use zbook_core::workspace::{Tab, TabKind};

/// Nội dung của một tab: phần chính, thanh dưới, và chỗ nhận bàn phím.
pub struct TabContent {
    pub body: AnyView,
    pub status: AnyView,
    pub focus: FocusHandle,
}

/// Dựng nội dung cho tab vừa mở. Tab đóng thì view bị thả.
pub trait ContentProvider: 'static {
    fn open(&self, tab: Tab, models: &Models, window: &mut Window, cx: &mut App) -> TabContent;
}

/// Khung chờ cho cả PDF lẫn ghi chú.
pub struct Placeholders;

impl ContentProvider for Placeholders {
    fn open(&self, tab: Tab, models: &Models, _: &mut Window, cx: &mut App) -> TabContent {
        if tab.kind == TabKind::Progress {
            return progress_tab(tab, models, cx);
        }
        let body = cx.new(|cx| Placeholder::new(tab, models.clone(), cx));
        let status = cx.new(|cx| {
            cx.observe(&body, |_, _, cx| cx.notify()).detach();
            Status { body: body.clone() }
        });
        TabContent {
            focus: body.read(cx).focus.clone(),
            status: status.into(),
            body: body.into(),
        }
    }
}

/// Tab Tiến độ, dùng chung cho mọi [`ContentProvider`].
pub fn progress_tab(tab: Tab, models: &Models, cx: &mut App) -> TabContent {
    let body = cx.new(|cx| ProgressView::new(tab.id, models.clone(), cx));
    TabContent {
        focus: body.read(cx).focus.clone(),
        status: cx.new(|_| ProgressStatus).into(),
        body: body.into(),
    }
}

struct ProgressStatus;

impl Render for ProgressStatus {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .h_row()
            .px(px(space::S12))
            .text(text::SMALL)
            .text_color(theme(cx).text_tertiary)
            .child(s::PROGRESS_FOOT)
    }
}

struct Placeholder {
    tab: Tab,
    models: Models,
    focus: FocusHandle,
    /// Trang đang xem, đếm từ 0.
    page: u32,
    /// Lượt nhảy tới kết quả tìm gần nhất đã làm.
    seen: u64,
    /// Trang đang đọc trước khi xem trước kết quả tìm.
    before: Option<u32>,
}

impl Placeholder {
    fn new(tab: Tab, models: Models, cx: &mut Context<Self>) -> Self {
        cx.observe(&models.library, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.layout, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.prefs, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.search, |this, _, cx| this.follow_search(cx))
            .detach();
        cx.subscribe(&models.search, |this, _, event, cx| match *event {
            SearchEvent::Restore(tab) if tab == this.tab.id => {
                if let Some(page) = this.before.take() {
                    this.page = page;
                    this.report(cx);
                    cx.notify();
                }
            }
            SearchEvent::Commit(tab) if tab == this.tab.id => this.before = None,
            _ => {}
        })
        .detach();
        let page = match tab.kind {
            TabKind::Pdf(id) => models.library.read(cx).pdf(id).and_then(|p| p.last_page),
            _ => None,
        };
        let mut this = Self {
            tab,
            models,
            focus: cx.focus_handle(),
            page: page.map_or(0, |p| p.0),
            seen: 0,
            before: None,
        };
        this.follow_search(cx);
        this.report(cx);
        this
    }

    /// Báo phần đang nhìn thấy, để tính tiến độ đọc và nhớ chỗ quay lại.
    fn report(&self, cx: &mut Context<Self>) {
        if !matches!(self.tab.kind, TabKind::Pdf(_)) {
            return;
        }
        let seen = SeenPage {
            page: PageIx(self.page),
            page_frac: 1.0,
            viewport_frac: 1.0,
            top: 0.0,
            word_count: None,
        };
        let tab = self.tab;
        self.models
            .reading
            .update(cx, |reading, cx| reading.report(tab, vec![seen], cx));
    }

    fn follow_search(&mut self, cx: &mut Context<Self>) {
        let search = self.models.search.read(cx);
        let previewing = search.previewing(self.tab.id);
        let Some(reveal) = search.reveal_in(self.tab.id) else {
            return;
        };
        let (seq, page) = (reveal.seq, reveal.page);
        if let Some(page) = page.filter(|_| seq > self.seen) {
            self.seen = seq;
            // Chỉ lượt xem trước mới có chỗ để trả về; nhảy hẳn thì đây là chỗ mới
            if previewing {
                self.before.get_or_insert(self.page);
            } else {
                self.before = None;
            }
            self.page = page.0;
            self.report(cx);
            cx.notify();
        }
    }

    fn pdf<'a>(&self, cx: &'a App) -> Option<&'a PdfItem> {
        match self.tab.kind {
            TabKind::Pdf(id) => self.models.library.read(cx).pdf(id),
            _ => None,
        }
    }

    fn width(&self, cx: &App) -> f32 {
        self.models.layout.read(cx).content_width(self.tab.id)
    }

    fn zoom(&self, cx: &App) -> f32 {
        let (min, max) = metrics::PAPER_ZOOM;
        ((self.width(cx) - metrics::PAPER_MARGIN) / metrics::PAPER_W).clamp(min, max)
    }

    fn turn(&mut self, by: i32, cx: &mut Context<Self>) {
        let last = self
            .pdf(cx)
            .and_then(|p| p.page_count)
            .map_or(0, |n| n.saturating_sub(1));
        self.page = self.page.saturating_add_signed(by).min(last);
        // Lật trang trong lúc xem trước là bắt đầu đọc ở đây
        let tab = self.tab.id;
        (self.models.search).update(cx, |search, cx| {
            if search.previewing(tab) {
                search.commit(tab, cx);
            }
        });
        self.report(cx);
        cx.notify();
    }

    fn paper(&self, cx: &App) -> impl IntoElement + use<> {
        use crate::service::PaperTheme;
        let t = theme(cx);
        let (bg, ink) = match self.models.prefs.read(cx).paper(t.dark) {
            PaperTheme::Original => (tokens::paper::original_bg(), tokens::paper::original_text()),
            PaperTheme::Soft => (tokens::paper::soft_bg(), tokens::paper::soft_text()),
            PaperTheme::Dark => (tokens::paper::dark_bg(), tokens::paper::dark_text()),
        };
        let z = self.zoom(cx);
        let line = move |part: f32, tall: f32| {
            div()
                .h(px(metrics::PAPER_LINE_H * tall * z))
                .w(relative(part))
                .rounded(px(radius::ROW / 2.0))
                .bg(ink.opacity(0.1))
        };
        let page = move || {
            div()
                .flex_none()
                .w(px(metrics::PAPER_W * z))
                .h(px(metrics::PAPER_H * z))
                .px(px(metrics::PAPER_PAD_X * z))
                .py(px(metrics::PAPER_PAD_Y * z))
                .v_stack()
                .gap(px(metrics::PAPER_LINE_GAP * z))
                .overflow_hidden()
                .bg(bg)
                .shadow(vec![])
                .child(line(0.42, 1.6))
                .children(
                    metrics::PAPER_LINES
                        .iter()
                        .cycle()
                        .take(metrics::PAPER_LINES.len() * 2 + 2)
                        .map(|part| line(*part, 1.0)),
                )
        };
        let edge = t.border_subtle;
        let read = self.pdf(cx).map(|pdf| {
            let total = pdf.page_count.unwrap_or(1).max(1) as f32;
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(px(metrics::READ_MAP_W))
                .children(pdf.read_shown().into_iter().map(|r| {
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(relative(r.start as f32 / total))
                        .h(relative((r.end - r.start) as f32 / total))
                        .bg(t.read)
                }))
        });
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(t.bg_sunken)
            .child(
                div()
                    .size_full()
                    .v_stack()
                    .items_center()
                    .gap(px(metrics::PAPER_GAP))
                    .pt(px(metrics::PAPER_GAP))
                    .children([0, 1].map(|_| div().border_1().border_color(edge).child(page()))),
            )
            .children(read)
    }

    fn note(&self, cx: &App) -> impl IntoElement + use<> {
        let t = theme(cx);
        let title = self.models.library.read(cx).tab_title(self.tab.kind);
        let prefs = &self.models.prefs.read(cx).settings;
        let family = if prefs.note_serif {
            tokens::font::READ
        } else {
            tokens::font::UI
        };
        let body = note_step(prefs.note_size);
        div().size_full().flex().justify_center().child(
            div()
                .w_full()
                .max_w(px(size::NOTE_COLUMN))
                .px(px(metrics::NOTE_PAD_X))
                .py(px(metrics::NOTE_PAD_Y))
                .font_family(family)
                .child(div().text(text::NOTE_H1).mb(px(space::S16)).child(title))
                .child(
                    div()
                        .text(body)
                        .text_color(t.text_tertiary)
                        .child(s::NOTE_HINT),
                ),
        )
    }
}

/// Cỡ chữ ghi chú, giãn dòng theo tỷ lệ của token.
pub fn note_step(px: u32) -> tokens::TextStep {
    let base = text::NOTE_BODY;
    let size = px as f32;
    tokens::TextStep {
        size,
        line: (size * base.line / base.size).round(),
        weight: base.weight,
    }
}

impl Render for Placeholder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let role = match self.tab.kind {
            TabKind::Note(_) => Role::TextInput,
            _ => Role::Document,
        };
        div()
            .size_full()
            .track_focus(&self.focus)
            .id("content")
            .role(role)
            .aria_label(self.models.library.read(cx).tab_title(self.tab.kind))
            .map(|d| match self.tab.kind {
                TabKind::Pdf(_) => d.child(self.paper(cx)),
                TabKind::Note(_) => d.child(self.note(cx)),
                // `open` đã trao tab này cho `ProgressView`
                TabKind::Progress => d,
            })
    }
}

/// Thanh dưới của pane. Nút Hỏi chưa có ở đây: phần AI tới từ M6.
struct Status {
    body: Entity<Placeholder>,
}

impl Render for Status {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let body = self.body.read(cx);
        let bar = div()
            .size_full()
            .h_row()
            .text(text::SMALL)
            .tabular()
            .text_color(t.text_tertiary);
        let Some(pdf) = body.pdf(cx) else {
            let words = match body.tab.kind {
                TabKind::Note(_) => Some(s::words(0)),
                _ => None,
            };
            return bar
                .justify_between()
                .pl(px(space::S12))
                .pr(px(space::S12))
                .children(words.is_some().then_some(s::SAVED))
                .children(words);
        };
        let compact = body.width(cx) < metrics::PANE_COMPACT;
        let (page, total) = (body.page, pdf.page_count);
        let on = |ranges: &[std::ops::Range<u32>]| ranges.iter().any(|r| r.contains(&page));
        let (read_icon, read_label) = if on(&pdf.skipped) {
            (IconName::CircleMinus, s::SKIPPED_PAGES)
        } else if on(&pdf.read) {
            (IconName::BookOpenCheck, s::READ)
        } else {
            (IconName::BookOpen, s::UNREAD)
        };
        let ocr = match pdf.status {
            DocStatus::Ocr { done, total } => Some((done, total)),
            _ => None,
        };
        let hover = t.bg_hover;
        let view = self.body.clone();
        let turn = |id: &'static str, name, label, by: i32| {
            let view = self.body.clone();
            IconButton::new(id, name, label)
                .small()
                .on_click(move |_, _, cx| view.update(cx, |v, cx| v.turn(by, cx)))
        };
        let group = || div().h_row().gap(px(space::S2));
        bar.px(px(space::S6))
            .child(
                group()
                    .flex_1()
                    .child(IconButton::new("outline", IconName::List, s::OUTLINE).small())
                    .child(
                        div()
                            .id("read-state")
                            .role(Role::Button)
                            .aria_label(read_label)
                            .h_row()
                            .gap(px(metrics::GAP_TIGHT))
                            .h(px(size::HIT_MIN))
                            .px(px(space::S6))
                            .rounded(px(radius::CONTROL))
                            .test_support()
                            .hover(move |d| d.bg(hover))
                            .on_click(move |event, _, cx| {
                                let body = view.read(cx);
                                let Some(pdf) = body.pdf(cx) else { return };
                                let marks = read_menu(pdf, PageIx(body.page), None);
                                let menus = body.models.menus.clone();
                                menus.update(cx, |menus, cx| {
                                    menus.open(marks, event.position(), cx)
                                });
                            })
                            .child(icon(read_icon, metrics::ICON_SM, t.text_secondary))
                            .when(!compact, |d| d.child(read_label)),
                    )
                    .children(ocr.map(|(done, total)| {
                        div()
                            .h_row()
                            .gap(px(metrics::GAP_TIGHT))
                            .px(px(space::S6))
                            .child(ring(
                                done as f32 / total.max(1) as f32,
                                metrics::ICON_SM,
                                cx,
                            ))
                            .when(!compact, |d| d.child(s::ocr(done, total)))
                    })),
            )
            .children(total.map(|total| {
                group()
                    .child(turn("prev", IconName::ChevronLeft, s::PREV_PAGE, -1))
                    .child(format!("{} / {}", page + 1, total))
                    .child(turn("next", IconName::ChevronRight, s::NEXT_PAGE, 1))
            }))
            .child(
                group()
                    .flex_1()
                    .justify_end()
                    .child(IconButton::new("zoom-out", IconName::ZoomOut, s::ZOOM_OUT).small())
                    .child(format!("{}%", (body.zoom(cx) * 100.0).round()))
                    .child(IconButton::new("zoom-in", IconName::ZoomIn, s::ZOOM_IN).small()),
            )
    }
}
