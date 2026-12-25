//! Tab Tiến độ (docs/ui/system.md mục 2).

use crate::actions::*;
use crate::model::Models;
use crate::model::library::Library;
use crate::model::progress::{Chapter, Passage, ProgressData, count, cut, overlap, within};
use crate::service::{DocStatus, ItemId, Mark, PageMark, PdfItem, percent};
use crate::strings as s;
use crate::theme::tokens::{font, radius, size, space, text};
use crate::theme::{IconName, StyledExt, inset, metrics, theme};
use crate::ui::menu::{MenuEntry, MenuItem, float};
use crate::ui::{Button, IconButton, icon, link, progress, read_map_tall, segmented};
use gpui::{
    AnyElement, App, Context, Div, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    Pixels, Point, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Task,
    Window, accesskit::Role, canvas, div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use std::cell::Cell;
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;
use zbook_core::workspace::TabId;
use zbook_core::{DocId, PageIx};

/// Một hàng của bảng: cả file, hoặc một chương.
type Row = (DocId, Option<usize>);

pub struct ProgressView {
    models: Models,
    tab: TabId,
    pub focus: FocusHandle,
    scroll: ScrollHandle,
    data: ProgressData,
    /// PDF đang mở danh sách chương.
    open: HashSet<DocId>,
    /// Đang xem danh sách đã diễn đạt thay vì còn vướng.
    said: bool,
    /// Số đoạn đang hiện.
    shown: usize,
    /// Đang chọn phần đã đọc từ trước.
    picking: Option<HashSet<Row>>,
    /// Hàng đang chọn bằng bàn phím, và góc dưới của nó để đặt menu.
    cursor: Option<Row>,
    corner: Rc<Cell<Point<Pixels>>>,
    /// Con trỏ vừa đổi: cuộn tới nó ở lần vẽ sau.
    follow: Rc<Cell<bool>>,
    version: Version,
    error: Option<String>,
    loading: Option<Task<()>>,
}

fn mark(doc: DocId, pages: &Range<u32>, mark: PageMark, said: String) -> MarkPages {
    MarkPages {
        marks: vec![Mark {
            doc,
            pages: pages.clone(),
            mark,
        }],
        said: said.into(),
    }
}

/// Hai dòng đầu của mọi menu đánh dấu: đã đọc hoặc chưa đọc, bỏ qua hoặc tính lại.
fn mark_entries(pdf: &PdfItem, pages: &Range<u32>, name: &str) -> [MenuEntry; 2] {
    let n = pages.end - pages.start;
    let all = |ranges: &[Range<u32>]| count(&overlap(ranges, pages)) == n;
    let read = if all(&pdf.read) {
        let action = mark(pdf.id, pages, PageMark::Unread, s::marked_unread(n, name));
        MenuItem::new(IconName::Undo2, s::MARK_UNREAD, action)
    } else {
        let action = mark(pdf.id, pages, PageMark::Read, s::marked_read(n, name));
        MenuItem::new(IconName::BookOpenCheck, s::MARK_READ, action)
    };
    let skip = if all(&pdf.skipped) {
        let action = mark(pdf.id, pages, PageMark::Count, s::counted(n, name));
        MenuItem::new(IconName::CirclePlus, s::COUNT_PAGES, action)
    } else {
        let action = mark(pdf.id, pages, PageMark::Skip, s::skipped(n, name));
        MenuItem::new(IconName::CircleMinus, s::SKIP_PAGES, action)
    };
    [
        read.meta(s::page_range(pages)).into(),
        skip.meta(s::pages(n)).into(),
    ]
}

fn chapter_menu(pdf: &PdfItem, chapter: &Chapter) -> Vec<MenuEntry> {
    let mut menu: Vec<MenuEntry> = mark_entries(pdf, &chapter.pages, &chapter.title)
        .into_iter()
        .collect();
    let open = OpenPage {
        item: ItemId::Pdf(pdf.id),
        page: Some(PageIx(chapter.pages.start)),
        place: Place::Focused,
    };
    menu.push(MenuEntry::Line);
    menu.push(MenuItem::new(IconName::ArrowUpRight, s::OPEN_CHAPTER, open).into());
    menu
}

fn file_menu(pdf: &PdfItem) -> Vec<MenuEntry> {
    let mut menu = Vec::new();
    if let Some(total) = pdf.page_count.filter(|n| *n > 0) {
        menu.extend(mark_entries(pdf, &(0..total), &pdf.title));
        menu.push(MenuItem::new(IconName::ListChecks, s::MARK_BY_PAGE, MarkRange(pdf.id)).into());
        menu.push(MenuEntry::Line);
    }
    let open = OpenItem {
        item: ItemId::Pdf(pdf.id),
        place: Place::Focused,
        keep: true,
    };
    menu.push(MenuItem::new(IconName::ArrowUpRight, s::OPEN_PDF, open).into());
    menu
}

/// Menu của nút "Đã đọc" ở thanh dưới PDF (`system/MarkPage`). `chapter` là chương chứa trang đang xem.
pub fn read_menu(pdf: &PdfItem, page: PageIx, chapter: Option<&Chapter>) -> Vec<MenuEntry> {
    let has = |ranges: &[Range<u32>]| ranges.iter().any(|r| r.contains(&page.0));
    let here = page.0..page.0 + 1;
    let to_here = 0..page.0 + 1;
    let name = s::at_page(&pdf.title, Some(page.display()));
    let mut menu: Vec<MenuEntry> = vec![
        MenuItem::new(
            IconName::ListChecks,
            s::MARK_TO_HERE,
            mark(
                pdf.id,
                &to_here,
                PageMark::Read,
                s::marked_read(to_here.end, &pdf.title),
            ),
        )
        .meta(s::page_range(&to_here))
        .into(),
    ];
    if let Some(chapter) = chapter {
        let n = chapter.pages.end - chapter.pages.start;
        let action = mark(
            pdf.id,
            &chapter.pages,
            PageMark::Read,
            s::marked_read(n, &chapter.title),
        );
        menu.push(
            MenuItem::new(
                IconName::BookOpenCheck,
                s::mark_chapter(&chapter.title),
                action,
            )
            .meta(s::page_range(&chapter.pages))
            .into(),
        );
    }
    menu.push(MenuEntry::Line);
    menu.push(if has(&pdf.read) {
        let action = mark(pdf.id, &here, PageMark::Unread, s::marked_unread(1, &name));
        MenuItem::new(IconName::Undo2, s::MARK_PAGE_UNREAD, action).into()
    } else {
        let action = mark(pdf.id, &here, PageMark::Read, s::marked_read(1, &name));
        MenuItem::new(IconName::BookOpenCheck, s::MARK_PAGE_READ, action).into()
    });
    menu.push(if has(&pdf.skipped) {
        let action = mark(pdf.id, &here, PageMark::Count, s::counted(1, &name));
        MenuItem::new(IconName::CirclePlus, s::COUNT_PAGE, action).into()
    } else {
        let action = mark(pdf.id, &here, PageMark::Skip, s::skipped(1, &name));
        MenuItem::new(IconName::CircleMinus, s::SKIP_PAGE, action).into()
    });
    menu.push(MenuEntry::Line);
    menu.push(MenuItem::new(IconName::Gauge, s::SEE_PROGRESS, OpenProgress).into());
    menu
}

/// Nút "Đã đọc" ở thanh dưới của pane PDF.
pub fn read_button(
    models: &Models,
    pdf: &PdfItem,
    page: PageIx,
    compact: bool,
    cx: &App,
) -> impl IntoElement + use<> {
    let t = theme(cx);
    let on = |ranges: &[Range<u32>]| ranges.iter().any(|r| r.contains(&page.0));
    let (read_icon, label) = if on(&pdf.skipped) {
        (IconName::CircleMinus, s::SKIPPED_PAGES)
    } else if on(&pdf.read) {
        (IconName::BookOpenCheck, s::READ)
    } else {
        (IconName::BookOpen, s::UNREAD)
    };
    let (hover, models, doc) = (t.bg_hover, models.clone(), pdf.id);
    div()
        .id("read-state")
        .role(Role::Button)
        .aria_label(label)
        .h_row()
        .gap(px(metrics::GAP_TIGHT))
        .h(px(size::HIT_MIN))
        .px(px(space::S6))
        .rounded(px(radius::CONTROL))
        .test_support()
        .hover(move |d| d.bg(hover))
        .on_click(move |event, _, cx| {
            let Some(project) = models.library.read(cx).project_id() else {
                return;
            };
            let (models, at) = (models.clone(), event.position());
            // Mục lục nằm trong kho. Đọc hỏng thì menu chỉ thiếu dòng "cả chương"
            let data = models.service.progress(project, cx);
            cx.spawn(async move |cx| {
                let data = data.await.unwrap_or_default();
                cx.update(|cx| {
                    let library = models.library.read(cx);
                    let Some(pdf) = library.pdf(doc) else { return };
                    let chapter = data
                        .chapters(doc)
                        .iter()
                        .find(|c| c.pages.contains(&page.0));
                    let marks = read_menu(pdf, page, chapter);
                    (models.menus).update(cx, |menus, cx| menus.open(marks, at, cx));
                });
            })
            .detach();
        })
        .child(icon(read_icon, metrics::ICON_SM, t.text_secondary))
        .when(!compact, |d| d.child(label))
}

/// Khi khác lần nạp trước thì phải nạp lại. Mục lục được ghi trước khi PDF hết "đang kiểm tra".
type Version = (u64, Vec<(DocId, Option<u32>, bool)>);

fn version(library: &Library) -> Version {
    let pdfs = library.current.iter().flat_map(|p| &p.pdfs);
    let pdfs = pdfs.map(|p| (p.id, p.page_count, p.status == DocStatus::Checking));
    (library.passages_version, pdfs.collect())
}

impl ProgressView {
    pub fn new(tab: TabId, models: Models, cx: &mut Context<Self>) -> Self {
        cx.observe(&models.library, |this, library, cx| {
            if version(library.read(cx)) != this.version {
                this.load(cx);
            }
            cx.notify();
        })
        .detach();
        cx.observe(&models.layout, |_, _, cx| cx.notify()).detach();
        let mut this = Self {
            tab,
            models,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            data: ProgressData::default(),
            open: HashSet::new(),
            said: false,
            shown: metrics::PASSAGES_SHOWN,
            picking: None,
            cursor: None,
            corner: Rc::default(),
            follow: Rc::default(),
            version: Version::default(),
            error: None,
            loading: None,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let library = self.models.library.read(cx);
        let Some(project) = library.project_id() else {
            return;
        };
        self.version = version(library);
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

    fn pdfs<'a>(&self, cx: &'a App) -> &'a [PdfItem] {
        let project = self.models.library.read(cx).current.as_ref();
        project.map_or(&[], |p| &p.pdfs)
    }

    fn toggle(&mut self, id: DocId, cx: &mut Context<Self>) {
        if !self.open.remove(&id) {
            self.open.insert(id);
        }
        cx.notify();
    }

    // Bàn phím

    fn rows(&self, cx: &App) -> Vec<Row> {
        let mut rows = Vec::new();
        for pdf in self.pdfs(cx) {
            rows.push((pdf.id, None));
            if self.open.contains(&pdf.id) {
                let chapters = 0..self.data.chapters(pdf.id).len();
                rows.extend(chapters.map(|i| (pdf.id, Some(i))));
            }
        }
        rows
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let rows = self.rows(cx);
        let Some(last) = rows.len().checked_sub(1) else {
            return;
        };
        let now = self.cursor.and_then(|c| rows.iter().position(|r| *r == c));
        let next = match now {
            Some(at) => at.saturating_add_signed(by).min(last),
            None if by > 0 => 0,
            None => last,
        };
        self.cursor = Some(rows[next]);
        self.follow.set(true);
        cx.notify();
    }

    fn fold(&mut self, open: bool, cx: &mut Context<Self>) {
        let Some((doc, _)) = self.cursor else { return };
        if open {
            self.open.insert(doc);
        } else {
            self.open.remove(&doc);
            self.cursor = Some((doc, None));
        }
        cx.notify();
    }

    fn open_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Bàn phím đang ở một nút thì Enter là bấm nút đó
        if !self.focus.is_focused(window) {
            cx.propagate();
            return;
        }
        let Some(row) = self.cursor else { return };
        if self.picking.is_some() {
            return self.pick(row, cx);
        }
        let (doc, chapter) = row;
        let last = self
            .models
            .library
            .read(cx)
            .pdf(doc)
            .and_then(|p| p.last_page);
        let page = match chapter.and_then(|i| self.data.chapters(doc).get(i)) {
            Some(chapter) => Some(PageIx(chapter.pages.start)),
            None => last,
        };
        let action = OpenPage {
            item: ItemId::Pdf(doc),
            page,
            place: Place::Focused,
        };
        self.models.dispatch(action, window, cx);
    }

    fn row_menu(&self, (doc, chapter): Row, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(pdf) = self.models.library.read(cx).pdf(doc) else {
            return;
        };
        let entries = match chapter.and_then(|i| self.data.chapters(doc).get(i)) {
            Some(chapter) => chapter_menu(pdf, chapter),
            None => file_menu(pdf),
        };
        (self.models.menus).update(cx, |menus, cx| menus.open(entries, at, cx));
    }

    // Chọn phần đã đọc từ trước

    fn start_picking(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Nút vừa bấm sắp biến mất: giữ bàn phím ở bảng
        window.focus(&self.focus, cx);
        self.picking = Some(HashSet::new());
        let first = self.pdfs(cx).iter().map(|p| p.id);
        if let Some(id) = first.clone().find(|id| !self.data.chapters(*id).is_empty()) {
            self.open.insert(id);
        }
        cx.notify();
    }

    fn picked(&self, (doc, chapter): Row) -> bool {
        let Some(set) = &self.picking else {
            return false;
        };
        set.contains(&(doc, None)) || (chapter.is_some() && set.contains(&(doc, chapter)))
    }

    fn pick(&mut self, row: Row, cx: &mut Context<Self>) {
        let (doc, chapter) = row;
        let chapters = self.data.chapters(doc).len();
        let Some(set) = &mut self.picking else { return };
        match chapter {
            None => {
                let on = set.contains(&row);
                set.retain(|(id, _)| *id != doc);
                if !on {
                    set.insert(row);
                }
            }
            // Bỏ một chương khi cả file đang được chọn: giữ các chương còn lại
            Some(at) if set.remove(&(doc, None)) => {
                set.extend((0..chapters).filter(|i| *i != at).map(|i| (doc, Some(i))));
            }
            Some(_) => {
                if !set.remove(&row) {
                    set.insert(row);
                }
            }
        }
        cx.notify();
    }

    /// Số file, số chương và các khoảng trang đang chọn.
    fn choice(&self, cx: &App) -> (usize, usize, Vec<Mark>) {
        let picked = self.picking.iter().flatten();
        let library = self.models.library.read(cx);
        let mut marks: Vec<Mark> = picked
            .clone()
            .filter_map(|(doc, chapter)| {
                let pages = match chapter {
                    Some(at) => self.data.chapters(*doc).get(*at)?.pages.clone(),
                    None => 0..library.pdf(*doc)?.page_count?,
                };
                Some(Mark {
                    doc: *doc,
                    pages,
                    mark: PageMark::Read,
                })
            })
            .collect();
        marks.sort_by_key(|m| (m.doc, m.pages.start));
        let files = picked.clone().filter(|r| r.1.is_none()).count();
        (files, picked.count() - files, marks)
    }

    fn finish_picking(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (files, chapters, marks) = self.choice(cx);
        if marks.is_empty() {
            return;
        }
        let n = marks.iter().map(|m| m.pages.end - m.pages.start).sum();
        let said = s::marked_read(n, &s::picked_part(files, chapters)).into();
        self.picking = None;
        window.focus(&self.focus, cx);
        self.models.dispatch(MarkPages { marks, said }, window, cx);
        cx.notify();
    }

    fn pick_bar(&self, cx: &Context<Self>) -> Div {
        let (files, chapters, marks) = self.choice(cx);
        let n = marks.iter().map(|m| m.pages.end - m.pages.start).sum();
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(metrics::PICK_BAR_BOTTOM))
            .flex()
            .justify_center()
            .child(
                float(cx)
                    .occlude()
                    .h_row()
                    .gap(px(space::S8))
                    .p(px(space::S8))
                    .pl(px(space::S16))
                    .child(
                        div()
                            .mr(px(space::S12))
                            .tabular()
                            .child(s::picked(files, chapters, n)),
                    )
                    .child(
                        Button::new("pick-cancel", s::CANCEL)
                            .ghost()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.picking = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("pick-done", s::MARK_READ)
                            .primary()
                            .disabled(marks.is_empty())
                            .on_click(
                                cx.listener(|this, _, window, cx| this.finish_picking(window, cx)),
                            ),
                    ),
            )
    }

    // Vẽ

    fn head(&self, fresh: bool, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let library = self.models.library.read(cx);
        let (read, total) = library.totals();
        // PDF dùng gần nhất, không phải trang chưa đọc đầu tiên
        let last = (self.models.layout.read(cx).recent.iter()).find_map(|item| match item {
            ItemId::Pdf(id) => {
                let pdf = library.pdf(*id)?;
                let page = pdf.last_page?;
                Some((
                    *item,
                    s::continue_at(&pdf.title, page.display()),
                    Some(page),
                ))
            }
            ItemId::Note(_) => None,
        });
        let first = || {
            let pdf = self.pdfs(cx).first()?;
            Some((
                ItemId::Pdf(pdf.id),
                s::OPEN_FIRST_PDF.to_owned(),
                pdf.last_page,
            ))
        };
        let next = if fresh { first() } else { last.or_else(first) };
        let sub = if fresh {
            s::unread_summary(self.pdfs(cx).len(), total)
        } else {
            s::read_part(read, total, percent(read, total))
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
                    .when(self.picking.is_none(), |d| {
                        d.children(next.map(|(item, label, page)| {
                            Button::new("continue", label)
                                .primary()
                                .icon(IconName::BookOpen)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let place = Place::Focused;
                                    this.models
                                        .dispatch(OpenPage { item, page, place }, window, cx)
                                }))
                        }))
                    }),
            )
            .child(
                div()
                    .mt(px(space::S4))
                    .tabular()
                    .text_color(t.text_secondary)
                    .child(sub),
            )
            .when(!fresh, |d| {
                d.child(
                    div()
                        .mt(px(space::S12))
                        .child(progress(read as f32 / total.max(1) as f32, cx)),
                )
            })
    }

    fn check(&self, row: Row, label: SharedString, cx: &Context<Self>) -> impl IntoElement + use<> {
        let t = theme(cx);
        let on = self.picked(row);
        let ring = t.focus_ring();
        let id = row.0.0 as usize * metrics::SEARCH_ID_STEP + row.1.map_or(0, |i| i + 1);
        div()
            .id(("pick", id))
            .test_support()
            .role(Role::CheckBox)
            .aria_label(label)
            .aria_selected(on)
            .tab_index(0)
            .flex_none()
            .h_row()
            .justify_center()
            .size(px(metrics::CHECK))
            .rounded(px(radius::ROW))
            .map(|d| {
                if on {
                    d.bg(t.accent)
                } else {
                    d.shadow(inset(t.border_control, metrics::HAIRLINE))
                }
            })
            .focus_visible(move |d| d.shadow(ring))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.pick(row, cx)
            }))
            .when(on, |d| {
                d.child(icon(IconName::Check, metrics::ICON_XS, t.accent_on))
            })
    }

    /// Khung một hàng: cột đầu, tên, cột dải trang, số trang, số đoạn, nút "…".
    #[expect(clippy::too_many_arguments)]
    fn line(
        &self,
        row: Row,
        name: SharedString,
        lead: AnyElement,
        bar: Option<AnyElement>,
        pages: String,
        counts: (usize, usize),
        wide: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = theme(cx);
        let w = Columns::of(wide);
        let id = row.0.0 as usize * metrics::SEARCH_ID_STEP + row.1.map_or(0, |i| i + 1);
        let hover = t.bg_hover;
        let selected = self.cursor == Some(row);
        let number = |n: usize, width: f32| {
            div()
                .flex_none()
                .w(px(width))
                .text_right()
                .children((n > 0).then(|| n.to_string()))
        };
        let (corner, follow, scroll) = (
            self.corner.clone(),
            self.follow.clone(),
            self.scroll.clone(),
        );
        div()
            .id(("progress-row", id))
            .role(Role::Row)
            .relative()
            .h_row()
            .gap(px(space::S8))
            .h(px(if row.1.is_some() {
                metrics::PROGRESS_CHAPTER
            } else {
                metrics::PROGRESS_ROW
            }))
            .px(px(space::S6))
            .rounded(px(radius::ROW))
            .tabular()
            .hover(move |d| d.bg(hover))
            .when(selected, |d| {
                d.bg(t.bg_selected).child(
                    canvas(
                        move |bounds, window, _| {
                            corner.set(bounds.bottom_left());
                            if !follow.replace(false) {
                                return;
                            }
                            let view = scroll.bounds();
                            let up = (view.top() - bounds.top()).max(px(0.));
                            let down = (bounds.bottom() - view.bottom()).max(px(0.));
                            if up != down {
                                let mut offset = scroll.offset();
                                offset.y += up - down;
                                scroll.set_offset(offset);
                                window.request_animation_frame();
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .child(lead)
            .child(div().flex_none().w(px(w.map)).children(bar))
            .child(
                div()
                    .flex_none()
                    .w(px(w.pages))
                    .text_right()
                    .text_color(t.text_secondary)
                    .child(pages),
            )
            .child(number(counts.0, w.said))
            .child(number(counts.1, w.stuck))
            .child(if self.picking.is_some() && row.1.is_some() {
                div().flex_none().size(px(size::HIT_MIN)).into_any_element()
            } else {
                IconButton::new(("marks", id), IconName::Ellipsis, s::marks_for(&name))
                    .small()
                    .no_tip()
                    .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                        this.cursor = Some(row);
                        this.row_menu(row, event.position(), cx);
                    }))
                    .into_any_element()
            })
    }

    fn columns(&self, wide: bool, cx: &App) -> Div {
        let t = theme(cx);
        let w = Columns::of(wide);
        let count = |label: &'static str, name: IconName, width: f32| {
            let cell = div().flex().justify_end().flex_none().w(px(width));
            if wide {
                cell.child(label)
            } else {
                let tip = crate::ui::Tip::build(label, None);
                cell.child(div().id(label).tooltip(tip).child(icon(
                    name,
                    metrics::ICON_SM,
                    t.text_secondary,
                )))
            }
        };
        div()
            .h_row()
            .gap(px(space::S8))
            .px(px(space::S6))
            .pb(px(space::S4))
            .mb(px(space::S4))
            .border_b_1()
            .border_color(t.border_subtle)
            .text(text::SMALL)
            .text_color(t.text_secondary)
            .child(
                div()
                    .flex_1()
                    .pl(px(metrics::PROGRESS_NAME_X - space::S6))
                    .child(s::DOCUMENT),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(w.pages))
                    .text_right()
                    .child(s::PAGE_COLUMN),
            )
            .child(count(s::SAID, IconName::PenLine, w.said))
            .child(count(s::STUCK, IconName::Flag, w.stuck))
            .child(div().flex_none().w(px(size::HIT_MIN)))
    }

    fn arrow(&self, pdf: &PdfItem, open: bool, cx: &Context<Self>) -> AnyElement {
        let t = theme(cx);
        let slot = div().flex_none().size(px(metrics::PROGRESS_LEAD));
        if self.data.chapters(pdf.id).is_empty() {
            return slot.into_any_element();
        }
        let id = pdf.id;
        let (hover, ring) = (t.bg_hover, t.focus_ring());
        let chevron = if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        slot.id(("chapters", id.0 as usize))
            .test_support()
            .role(Role::Button)
            .aria_label(s::chapters_of(&pdf.title))
            .aria_expanded(open)
            .tab_index(0)
            .h_row()
            .justify_center()
            .rounded(px(radius::ROW))
            .hover(move |d| d.bg(hover))
            .focus_visible(move |d| d.shadow(ring))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(id, cx)))
            .child(icon(chevron, metrics::ICON_SM, t.text_secondary))
            .into_any_element()
    }

    fn doc(&self, pdf: &PdfItem, wide: bool, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let id = pdf.id;
        let row = (id, None);
        let chapters = self.data.chapters(id);
        let open = self.open.contains(&id) && !chapters.is_empty();
        let mark = if self.picking.is_some() {
            self.check(row, pdf.title.clone(), cx).into_any_element()
        } else {
            crate::ui::kind_icon(ItemId::Pdf(id), size::ICON, cx).into_any_element()
        };
        let lead = lead(self.arrow(pdf, open, cx), mark)
            .child(div().min_w_0().truncate().medium().child(pdf.title.clone()))
            .into_any_element();
        let (read, total) = (pdf.read_pages(), pdf.counted_pages());
        let gone = total == Some(0) && !pdf.skipped.is_empty();
        let bar = if gone {
            div().into_any_element()
        } else if read == 0 {
            div()
                .text(text::LABEL)
                .text_color(t.text_secondary)
                .child(s::NOT_STARTED)
                .into_any_element()
        } else {
            // Trang bỏ qua không có trong dải: phần còn lại dồn lại như trong hình
            let (pages, total) = without(&pdf.read_shown(), &pdf.skipped, pdf.page_count);
            read_map_tall(&pages, total, None, metrics::PROGRESS_FILE_BAR, cx).into_any_element()
        };
        let counts = self.data.counts(id, None);
        let title = pdf.title.clone();
        let line = self.line(
            row,
            title,
            lead,
            Some(bar),
            if gone {
                s::SKIPPED_PAGES.to_owned()
            } else {
                of(read, total)
            },
            counts,
            wide,
            cx,
        );
        let under = || {
            div()
                .h_row()
                .gap(px(space::S8))
                .pl(px(metrics::PROGRESS_NAME_X))
                .pb(px(space::S8))
                .text_color(t.text_secondary)
        };
        div()
            .v_stack()
            .child(line)
            .children((pdf.all_read() && !pdf.finished).then(|| {
                under().child(s::ALL_PAGES_READ).child(
                    Button::new(("mark-done", id.0 as usize), s::MARK_FINISHED)
                        .icon(IconName::Check)
                        .height(size::HIT_MIN)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            window.focus(&this.focus, cx);
                            this.models.dispatch(MarkFinished(id), window, cx)
                        })),
                )
            }))
            .children(pdf.finished.then(|| {
                under()
                    .child(
                        div()
                            .h_row()
                            .gap(px(space::S4))
                            .px(px(space::S6))
                            .rounded(px(radius::ROW))
                            .bg(t.success_soft)
                            .text(text::SMALL)
                            .medium()
                            .text_color(t.success)
                            .child(icon(IconName::Check, metrics::ICON_XS, t.success))
                            .child(s::DONE),
                    )
                    .child(
                        Button::new(("not-done", id.0 as usize), s::UNDO)
                            .ghost()
                            .height(size::HIT_MIN)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                window.focus(&this.focus, cx);
                                this.models.dispatch(MarkUnfinished(id), window, cx)
                            })),
                    )
            }))
            .when(open, |d| {
                d.child(
                    div().v_stack().pb(px(space::S8)).children(
                        (chapters.iter().enumerate())
                            .map(|(at, chapter)| self.chapter(pdf, at, chapter, wide, cx)),
                    ),
                )
            })
    }

    fn chapter(
        &self,
        pdf: &PdfItem,
        at: usize,
        chapter: &Chapter,
        wide: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let t = theme(cx);
        let row = (pdf.id, Some(at));
        let pages = &chapter.pages;
        let all = pages.end - pages.start;
        let skipped = within(&pdf.skipped, pages);
        let gone = count(&skipped) == all;
        let read = within(&pdf.read_shown(), pages);
        let slot = || div().flex_none().size(px(metrics::PROGRESS_LEAD));
        let mark = if self.picking.is_some() {
            self.check(row, chapter.title.clone(), cx)
                .into_any_element()
        } else {
            slot().into_any_element()
        };
        let lead = lead(slot().into_any_element(), mark)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(gone, |d| d.text_color(t.text_tertiary))
                    .child(chapter.title.clone()),
            )
            .into_any_element();
        let bar = if self.picking.is_some() {
            None
        } else if gone {
            let edge = t.border_control.opacity(metrics::DISABLED);
            Some(
                div()
                    .h(px(metrics::PROGRESS_H))
                    .rounded(px(metrics::PROGRESS_H / 2.0))
                    .border_1()
                    .border_color(edge)
                    .into_any_element(),
            )
        } else {
            let (read, total) = without(&read, &skipped, Some(all));
            Some(read_map_tall(&read, total, None, metrics::PROGRESS_H, cx).into_any_element())
        };
        let shown = if gone {
            s::SKIPPED_PAGES.to_owned()
        } else {
            of(count(&read), Some(all - count(&skipped)))
        };
        let counts = self.data.counts(pdf.id, Some(pages));
        let title = chapter.title.clone();
        self.line(row, title, lead, bar, shown, counts, wide, cx)
            .into_any_element()
    }

    fn passage(&self, passage: &Passage, cx: &Context<Self>) -> AnyElement {
        let t = theme(cx);
        let library = self.models.library.read(cx);
        let title = library.title(ItemId::Pdf(passage.doc)).unwrap_or_default();
        let (id, page) = (passage.id, passage.page);
        let (link, quote) = (passage.link, passage.text.clone());
        // Lời của người học dùng chữ giao diện, chữ trong sách dùng chữ đọc
        let own = passage.said.clone().filter(|_| self.said);
        let (family, step) = if own.is_some() {
            (font::UI, metrics::PASSAGE_SAID)
        } else {
            (font::READ, metrics::PASSAGE)
        };
        let words = own.unwrap_or_else(|| passage.text.clone());
        let ring = t.focus_ring();
        div()
            .v_stack()
            .gap(px(space::S6))
            .py(px(space::S12))
            .border_b_1()
            .border_color(t.border_subtle)
            .child(
                div()
                    .id(("passage", id as usize))
                    .test_support()
                    .role(Role::Link)
                    .aria_label(words.clone())
                    .tab_index(0)
                    .rounded(px(radius::ROW))
                    .focus_visible(move |d| d.shadow(ring))
                    .font_family(family)
                    .text(step)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        // Ở pane kia: danh sách cần còn đó, giống liên kết trong ghi chú
                        let action = OpenQuoteSource {
                            from: this.tab,
                            link,
                            quote: quote.to_string(),
                        };
                        this.models.dispatch(action, window, cx);
                    }))
                    .child(words),
            )
            .child(
                div()
                    .h_row()
                    .justify_between()
                    .gap(px(space::S8))
                    .child(
                        div()
                            .h_row()
                            .min_w_0()
                            .gap(px(space::S4))
                            .px(px(space::S6))
                            .rounded(px(radius::ROW))
                            .bg(t.kind_pdf.opacity(metrics::SOURCE_BG))
                            .text(text::LABEL)
                            .medium()
                            .text_color(t.kind_pdf)
                            .child(icon(IconName::FileText, metrics::ICON_XS, t.kind_pdf))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .child(format!("{title} · {}", page.display())),
                            ),
                    )
                    .when(passage.stuck && !self.said, |d| {
                        d.child(
                            Button::new(("clear", id as usize), s::NOW_CLEAR)
                                .ghost()
                                .icon(IconName::Check)
                                .height(size::HIT_MIN)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let action = SetStuck {
                                        passage: id,
                                        stuck: false,
                                    };
                                    window.focus(&this.focus, cx);
                                    this.models.dispatch(action, window, cx)
                                })),
                        )
                    }),
            )
            .into_any_element()
    }

    fn passages(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let view = cx.entity();
        let all = &self.data.passages;
        let stuck = all.iter().filter(|p| p.stuck).count();
        let said = all.iter().filter(|p| p.said.is_some()).count();
        let total = if self.said { said } else { stuck };
        let left = total.saturating_sub(self.shown);
        let chosen = (all.iter())
            .filter(|p| if self.said { p.said.is_some() } else { p.stuck })
            .take(self.shown);
        let kinds = [(false, s::still_stuck(stuck)), (true, s::have_said(said))];
        div()
            .v_stack()
            .child(div().flex().child(segmented(
                "passages",
                &kinds,
                self.said,
                cx,
                move |said, _, cx| {
                    view.update(cx, |this, cx| {
                        this.said = said;
                        this.shown = if said {
                            metrics::PASSAGES_SAID_SHOWN
                        } else {
                            metrics::PASSAGES_SHOWN
                        };
                        cx.notify();
                    })
                },
            )))
            .when(total == 0, |d| {
                d.child(
                    div()
                        .pt(px(space::S12))
                        .text_color(t.text_secondary)
                        .child(if self.said { s::NO_SAID } else { s::NO_STUCK }),
                )
            })
            .children(chosen.map(|p| self.passage(p, cx)))
            .when(left > 0, |d| {
                d.child(div().flex().pt(px(space::S12)).child(link(
                    "more-passages",
                    s::more_passages(left),
                    cx,
                    cx.listener(|this, _, _, cx| {
                        this.shown += metrics::PASSAGES_SHOWN;
                        cx.notify();
                    }),
                )))
            })
    }

    /// Cột phải khi chưa đọc trang nào.
    fn ask_read(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let body = |words| div().text_color(t.text_secondary).child(words);
        let card = div().v_stack().items_start().gap(px(space::S8));
        if self.picking.is_some() {
            return card.child(body(s::PICK_HINT));
        }
        card.child(div().text(text::DIALOG_TITLE).child(s::READ_BEFORE))
            .child(body(s::READ_BEFORE_BODY))
            .child(
                Button::new("pick-read", s::PICK_READ)
                    .icon(IconName::ListChecks)
                    .on_click(cx.listener(|this, _, window, cx| this.start_picking(window, cx))),
            )
    }

    /// Cho test: các khoảng đang chọn, tổng số trang.
    pub fn picked_pages(&self, cx: &App) -> u32 {
        let marks = self.choice(cx).2;
        marks.iter().map(|m| m.pages.end - m.pages.start).sum()
    }
}

/// Bề rộng các cột số.
struct Columns {
    map: f32,
    pages: f32,
    said: f32,
    stuck: f32,
}

impl Columns {
    fn of(wide: bool) -> Self {
        if wide {
            Self {
                map: metrics::PROGRESS_MAP_W,
                pages: metrics::PROGRESS_PAGES_W,
                said: metrics::PROGRESS_SAID_W,
                stuck: metrics::PROGRESS_STUCK_W,
            }
        } else {
            Self {
                map: metrics::PROGRESS_MAP_NARROW,
                pages: metrics::PROGRESS_PAGES_NARROW,
                said: metrics::PROGRESS_COUNT_NARROW,
                stuck: metrics::PROGRESS_COUNT_NARROW,
            }
        }
    }
}

fn lead(arrow: AnyElement, mark: AnyElement) -> Div {
    div()
        .h_row()
        .flex_1()
        .min_w_0()
        .gap(px(space::S8))
        .child(arrow)
        .child(mark)
}

/// `168/398`, hoặc chỉ tổng số khi chưa đọc trang nào.
fn of(read: u32, total: Option<u32>) -> String {
    match total {
        Some(n) if read > 0 => format!("{}/{}", s::number(read), s::number(n)),
        Some(n) => s::number(n),
        None => String::new(),
    }
}

/// Bỏ các trang bỏ qua khỏi dải, dồn phần còn lại sát nhau. Trả về dải mới và tổng số trang mới.
fn without(
    read: &[Range<u32>],
    skipped: &[Range<u32>],
    total: Option<u32>,
) -> (Vec<Range<u32>>, u32) {
    let before = |page: u32| count(&overlap(skipped, &(0..page)));
    let read = skipped
        .iter()
        .fold(read.to_vec(), |read, gone| cut(&read, gone));
    let read = read
        .into_iter()
        .map(|r| r.start - before(r.start)..r.end - before(r.end))
        .collect();
    (read, total.unwrap_or(0).saturating_sub(count(skipped)))
}

impl Render for ProgressView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = self.models.layout.read(cx).content_width(self.tab);
        let wide = width >= metrics::PROGRESS_WIDE;
        let pdfs = self.pdfs(cx);
        let fresh = self.models.library.read(cx).totals().0 == 0;
        let table = div()
            .v_stack()
            .min_w_0()
            .child(self.columns(wide, cx))
            .children(pdfs.iter().map(|pdf| self.doc(pdf, wide, cx)));
        let asking = self.picking.is_some() || (fresh && self.data.passages.is_empty());
        let side = if asking {
            self.ask_read(cx)
        } else {
            self.passages(cx)
        };
        let sections = if wide {
            div()
                .flex()
                .items_start()
                .gap(px(metrics::PROGRESS_GAP))
                .child(table.flex_1())
                .child(side.flex_none().w(px(metrics::PROGRESS_SIDE_W)))
        } else if asking {
            div().v_stack().gap(px(space::S24)).child(side).child(table)
        } else {
            div().v_stack().gap(px(space::S24)).child(table).child(side)
        };
        let t = theme(cx);
        let body = div()
            .id("progress-page")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                div().flex().justify_center().child(
                    div()
                        .w_full()
                        .max_w(px(metrics::PROGRESS_W))
                        .p(px(if wide { space::S32 } else { space::S24 }))
                        .v_stack()
                        .gap(px(if wide {
                            metrics::PROGRESS_WIDE_GAP
                        } else {
                            space::S24
                        }))
                        .child(self.head(fresh, cx))
                        .children((self.error.clone()).map(|e| div().text_color(t.danger).child(e)))
                        .child(sections)
                        .when(self.picking.is_some(), |d| {
                            d.pb(px(metrics::PICK_BAR_BOTTOM * 2.0 + size::TITLEBAR))
                        }),
                ),
            );
        div()
            .id("progress")
            .test_support()
            .track_focus(&self.focus)
            .key_context(PROGRESS)
            .role(Role::Document)
            .aria_label(s::PROGRESS_TAB)
            .on_action(cx.listener(|this, _: &RowUp, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &RowDown, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &RowFold, _, cx| this.fold(false, cx)))
            .on_action(cx.listener(|this, _: &RowUnfold, _, cx| this.fold(true, cx)))
            .on_action(cx.listener(|this, _: &RowOpen, window, cx| this.open_row(window, cx)))
            .on_action(cx.listener(|this, _: &Cancel, _, cx| {
                if this.picking.take().is_none() {
                    cx.propagate();
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &RowMenu, _, cx| {
                if let Some(row) = this.cursor {
                    this.row_menu(row, this.corner.get(), cx);
                }
            }))
            .relative()
            .size_full()
            .bg(t.bg_surface)
            .children(crate::ui::wood(crate::ui::Wood::Leaf, cx))
            .text(text::UI)
            .child(body)
            .when(self.picking.is_some(), |d| d.child(self.pick_bar(cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skipped_pages_close_up_in_the_strip() {
        let read = [0..10, 30..40];
        let skipped = 20..30;
        let (read, total) = without(&read, std::slice::from_ref(&skipped), Some(50));
        assert_eq!((read, total), (vec![0..10, 20..30], 40));
    }
}
