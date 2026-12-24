//! Tab Tiến độ (docs/ui/system.md mục 2).

use crate::actions::MarkFinished;
use crate::model::Models;
use crate::model::progress::{Passage, ProgressData, within};
use crate::model::search::SearchHit;
use crate::service::{DocStatus, ItemId, PdfItem, percent};
use crate::strings as s;
use crate::theme::tokens::{font, radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::{Button, KeepFocus, icon, link, progress, read_map, segmented};
use gpui::{
    AnyElement, App, Context, Div, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Render, StatefulInteractiveElement, Styled, Task, Window, accesskit::Role, div,
    prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use std::collections::HashSet;
use std::ops::Range;
use zbook_core::query::Query;
use zbook_core::workspace::{TabId, TabKind, Target};
use zbook_core::{DocId, PageIx};

pub struct ProgressView {
    models: Models,
    tab: TabId,
    pub focus: FocusHandle,
    data: ProgressData,
    /// PDF đang mở danh sách chương.
    open: HashSet<DocId>,
    /// Đang xem danh sách đã diễn đạt thay vì còn vướng.
    said: bool,
    error: Option<String>,
    loading: Option<Task<()>>,
}

impl ProgressView {
    pub fn new(tab: TabId, models: Models, cx: &mut Context<Self>) -> Self {
        cx.observe(&models.library, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.layout, |_, _, cx| cx.notify()).detach();
        let mut this = Self {
            tab,
            models,
            focus: cx.focus_handle(),
            data: ProgressData::default(),
            open: HashSet::new(),
            said: false,
            error: None,
            loading: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.models.library.read(cx).project_id() else {
            return;
        };
        let task = self.models.service.progress(project, cx);
        self.loading = Some(cx.spawn(async move |this, cx| {
            let found = task.await;
            this.update(cx, |this, cx| {
                match found {
                    Ok(data) => {
                        this.data = data;
                        this.error = None;
                    }
                    Err(error) => this.error = Some(s::failed(&error.to_string())),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Mở đoạn ở pane còn lại: danh sách cần còn đó, giống liên kết trong ghi chú.
    fn show(&mut self, doc: DocId, page: PageIx, target: Target, cx: &mut Context<Self>) {
        let opened = self.models.layout.update(cx, |layout, cx| {
            layout.open(TabKind::Pdf(doc), target, false, cx)
        });
        let hit = SearchHit {
            page: Some(page),
            at: 0,
            heading: None,
            text: "".into(),
            marks: Vec::new(),
            blurry: false,
        };
        self.models.search.update(cx, |search, cx| {
            search.reveal(opened.tab, Query::parse(""), &hit, false, cx);
            search.commit(opened.tab, cx);
        });
    }

    fn set_stuck(&mut self, id: i64, stuck: bool, cx: &mut Context<Self>) {
        let task = self.models.service.set_stuck(id, stuck, cx);
        cx.spawn(async move |this, cx| {
            let done = task.await;
            this.update(cx, |this, cx| {
                match done {
                    Ok(()) => {
                        for passage in this.data.passages.iter_mut().filter(|p| p.id == id) {
                            passage.stuck = stuck;
                        }
                    }
                    Err(error) => this.error = Some(s::failed(&error.to_string())),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // Vẽ

    fn head(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let library = self.models.library.read(cx);
        let (read, total) = library.totals();
        // PDF dùng gần nhất, không phải trang chưa đọc đầu tiên
        let last = (self.models.layout.read(cx).recent.iter()).find_map(|item| match item {
            ItemId::Pdf(id) => {
                let pdf = library.pdf(*id)?;
                Some((*id, pdf.title.clone(), pdf.last_page?))
            }
            ItemId::Note(_) => None,
        });
        let sub = if read > 0 {
            s::read_part(read, total, percent(read, total))
        } else {
            s::not_started(Some(total))
        };
        div()
            .v_stack()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap(px(space::S12))
                    .child(div().text(text::NOTE_H2).child(s::PROGRESS_TAB))
                    .children(last.map(|(doc, title, page)| {
                        Button::new("continue", s::continue_at(&title, page.display()))
                            .primary()
                            .icon(IconName::BookOpen)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.show(doc, page, Target::Focused, cx)
                            }))
                    })),
            )
            .child(
                div()
                    .mt(px(space::S4))
                    .mb(px(space::S12))
                    .tabular()
                    .text_color(t.text_secondary)
                    .child(sub),
            )
            .child(progress(read as f32 / total.max(1) as f32, cx))
    }

    /// Một hàng của bảng: tên, dải trang, số trang, số đoạn.
    fn line(
        &self,
        lead: Div,
        read: &[Range<u32>],
        total: Option<u32>,
        counts: (usize, usize),
        wide: bool,
        cx: &App,
    ) -> Div {
        let t = theme(cx);
        let done: u32 = read.iter().map(|r| r.end - r.start).sum();
        let (map_w, count_w) = if wide {
            (metrics::PROGRESS_MAP_W, metrics::PROGRESS_COUNT_W)
        } else {
            (metrics::PROGRESS_MAP_NARROW, metrics::PROGRESS_COUNT_NARROW)
        };
        let pages = match total {
            Some(n) if done > 0 => format!("{}/{}", s::number(done), s::number(n)),
            Some(n) => s::number(n),
            None => String::new(),
        };
        let count = |n: usize| {
            div()
                .flex_none()
                .w(px(count_w))
                .text_right()
                .children((n > 0).then(|| n.to_string()))
        };
        div()
            .h_row()
            .h(px(metrics::PROGRESS_ROW))
            .tabular()
            .child(lead.flex_1().min_w_0())
            .child(
                div()
                    .flex_none()
                    .w(px(map_w))
                    .children((done > 0).then(|| read_map(read, total.unwrap_or(0), None, cx))),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(metrics::PROGRESS_PAGES_W))
                    .text_right()
                    .text_color(t.text_secondary)
                    .child(pages),
            )
            .child(count(counts.0))
            .child(count(counts.1))
    }

    fn columns(&self, wide: bool, cx: &App) -> Div {
        let t = theme(cx);
        let count = |label: &'static str, name: IconName| {
            let cell = div().flex().justify_end().flex_none();
            if wide {
                cell.w(px(metrics::PROGRESS_COUNT_W)).child(label)
            } else {
                cell.w(px(metrics::PROGRESS_COUNT_NARROW)).child(icon(
                    name,
                    metrics::ICON_SM,
                    t.text_secondary,
                ))
            }
        };
        div()
            .h_row()
            .h(px(size::ROW))
            .border_b_1()
            .border_color(t.border_subtle)
            .text(text::SMALL)
            .text_color(t.text_secondary)
            .child(
                div()
                    .flex_1()
                    .pl(px(metrics::PROGRESS_NAME_X))
                    .child(s::DOCUMENT),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(metrics::PROGRESS_PAGES_W))
                    .text_right()
                    .child(s::PAGE_COLUMN),
            )
            .child(count(s::SAID, IconName::PenLine))
            .child(count(s::STUCK, IconName::Flag))
    }

    fn doc(&self, pdf: &PdfItem, wide: bool, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let id = pdf.id;
        let chapters = self.data.chapters(id);
        let open = self.open.contains(&id) && !chapters.is_empty();
        let (hover, ring) = (t.bg_hover, t.focus_ring());
        let chevron = if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let arrow = if chapters.is_empty() {
            div().size(px(size::HIT_MIN)).into_any_element()
        } else {
            div()
                .id(("chapters", id.0 as usize))
                .test_support()
                .role(Role::Button)
                .aria_label(s::chapters_of(&pdf.title))
                .aria_expanded(open)
                .tab_index(0)
                .keep_focus()
                .h_row()
                .justify_center()
                .flex_none()
                .size(px(size::HIT_MIN))
                .rounded(px(radius::ROW))
                .hover(move |d| d.bg(hover))
                .focus_visible(move |d| d.shadow(ring))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.open.remove(&id) {
                        this.open.insert(id);
                    }
                    cx.notify();
                }))
                .child(icon(chevron, metrics::ICON_SM, t.text_secondary))
                .into_any_element()
        };
        let lead = div()
            .h_row()
            .gap(px(space::S6))
            .child(arrow)
            .child(crate::ui::kind_icon(ItemId::Pdf(id), size::ICON, cx))
            .child(div().min_w_0().truncate().medium().child(pdf.title.clone()))
            .when(pdf.read.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .text(text::LABEL)
                        .text_color(t.text_tertiary)
                        .child(s::NOT_STARTED),
                )
            });
        let counts = self.data.counts(id, None);
        let all_read = pdf
            .page_count
            .is_some_and(|n| n > 0 && pdf.read_pages() >= n);
        let under = || {
            div()
                .h_row()
                .gap(px(space::S8))
                .pl(px(metrics::PROGRESS_NAME_X))
                .pb(px(space::S8))
                .text(text::LABEL)
                .text_color(t.text_secondary)
        };
        div()
            .v_stack()
            .child(self.line(lead, &pdf.read, pdf.page_count, counts, wide, cx))
            .children((all_read && !pdf.finished).then(|| {
                under().child(s::ALL_PAGES_READ).child(
                    Button::new(("mark-done", id.0 as usize), s::MARK_FINISHED)
                        .icon(IconName::Check)
                        .height(size::HIT_MIN)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.models.dispatch(MarkFinished(id), window, cx)
                        })),
                )
            }))
            .children(pdf.finished.then(|| {
                under()
                    .child(icon(IconName::Check, metrics::ICON_SM, t.success))
                    .child(s::DONE)
            }))
            .when(open, |d| {
                d.children(chapters.iter().map(|chapter| {
                    let lead = div()
                        .pl(px(metrics::PROGRESS_NAME_X))
                        .child(div().truncate().child(chapter.title.clone()));
                    self.line(
                        lead,
                        &within(&pdf.read, &chapter.pages),
                        Some(chapter.pages.end - chapter.pages.start),
                        self.data.counts(id, Some(&chapter.pages)),
                        wide,
                        cx,
                    )
                }))
            })
    }

    fn passage(&self, passage: &Passage, cx: &Context<Self>) -> AnyElement {
        let t = theme(cx);
        let library = self.models.library.read(cx);
        let title = library.title(ItemId::Pdf(passage.doc)).unwrap_or_default();
        let (id, doc, page) = (passage.id, passage.doc, passage.page);
        let ring = t.focus_ring();
        div()
            .v_stack()
            .gap(px(space::S8))
            .py(px(space::S12))
            .border_b_1()
            .border_color(t.border_subtle)
            .child(
                div()
                    .id(("passage", id as usize))
                    .test_support()
                    .role(Role::Link)
                    .aria_label(passage.text.clone())
                    .tab_index(0)
                    .rounded(px(radius::ROW))
                    .focus_visible(move |d| d.shadow(ring))
                    .font_family(font::READ)
                    .text(text::NOTE_BODY)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.show(doc, page, Target::Other, cx)),
                    )
                    .child(passage.text.clone()),
            )
            .child(
                div()
                    .h_row()
                    .justify_between()
                    .gap(px(space::S8))
                    .text(text::LABEL)
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(t.kind_pdf)
                            .child(format!("{title} · {}", page.display())),
                    )
                    .children(passage.stuck.then(|| {
                        link(
                            ("clear", id as usize),
                            s::NOW_CLEAR,
                            cx,
                            cx.listener(move |this, _, _, cx| this.set_stuck(id, false, cx)),
                        )
                    })),
            )
            .into_any_element()
    }

    fn passages(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let view = cx.entity();
        let stuck = self.data.passages.iter().filter(|p| p.stuck).count();
        let said = self.data.passages.iter().filter(|p| p.said).count();
        let chosen: Vec<&Passage> = (self.data.passages.iter())
            .filter(|p| if self.said { p.said } else { p.stuck })
            .collect();
        let count = if self.said { said } else { stuck };
        div()
            .v_stack()
            .child(div().flex().child(segmented(
                "passages",
                &[(false, s::STILL_STUCK), (true, s::HAVE_SAID)],
                self.said,
                cx,
                move |said, _, cx| {
                    view.update(cx, |this, cx| {
                        this.said = said;
                        cx.notify();
                    })
                },
            )))
            .child(
                div()
                    .pt(px(space::S8))
                    .text(text::LABEL)
                    .text_color(t.text_tertiary)
                    .child(s::passages(count)),
            )
            .children(chosen.into_iter().map(|p| self.passage(p, cx)))
    }
}

impl Render for ProgressView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let width = self.models.layout.read(cx).content_width(self.tab);
        let wide = width >= metrics::PROGRESS_WIDE;
        let library = self.models.library.read(cx);
        let pdfs = library.current.as_ref().map_or(&[][..], |p| &p.pdfs);
        let table = div()
            .v_stack()
            .min_w_0()
            .child(self.columns(wide, cx))
            .children(pdfs.iter().map(|pdf| self.doc(pdf, wide, cx)));
        let ocr = pdfs
            .iter()
            .any(|p| matches!(p.status, DocStatus::Ocr { .. }));
        let sections = if wide {
            div()
                .flex()
                .items_start()
                .gap(px(metrics::PROGRESS_GAP))
                .child(table.flex_1())
                .child(
                    self.passages(cx)
                        .flex_none()
                        .w(px(metrics::PROGRESS_SIDE_W)),
                )
        } else {
            div()
                .v_stack()
                .gap(px(space::S24))
                .child(table)
                .child(self.passages(cx))
        };
        div()
            .id("progress")
            .test_support()
            .track_focus(&self.focus)
            .role(Role::Document)
            .aria_label(s::PROGRESS_TAB)
            .size_full()
            .overflow_y_scroll()
            .bg(t.bg_surface)
            .text(text::UI)
            .child(
                div().flex().justify_center().child(
                    div()
                        .w_full()
                        .max_w(px(metrics::PROGRESS_W))
                        .px(px(space::S24))
                        .py(px(metrics::NOTE_PAD_Y))
                        .v_stack()
                        .gap(px(space::S24))
                        .child(self.head(cx))
                        .children((self.error.clone()).map(|e| div().text_color(t.danger).child(e)))
                        .child(sections)
                        .when(ocr, |d| {
                            d.child(
                                div()
                                    .text(text::LABEL)
                                    .text_color(t.text_tertiary)
                                    .child(s::PROGRESS_OCR),
                            )
                        }),
                ),
            )
    }
}
