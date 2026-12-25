//! `PdfView` với nguồn trang giả: yêu cầu vẽ, cuộn, zoom, chọn chữ, highlight.

use crate::harness::{SLIDES, TEXTBOOK, Zbook};
use gpui::{App, Bounds, Modifiers, Pixels, Point, RenderImage, Task, TestAppContext, point, px};
use gpui_kit::test::{ClickOptions, TestQueryExt, TestWindowExt};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use zbook_core::anchor::TextPos;
use zbook_core::query::Query;
use zbook_core::{DocId, PageIx, ProjectId};
use zbook_ui::fake::MemoryLibrary;
use zbook_ui::model::search::HitPos;
use zbook_ui::service::{AppEvent, DocStatus, ItemId, PdfItem};
use zbook_ui::views::pdf::{
    Heading, Highlight, MAX_PAGE_WIDTH, MAX_REQUEST_PIXELS, OpenError, PageRequest, PageSize,
    PageStrip, PageText, PdfContent, PdfSource, QuoteMark, STRIP,
};
use zbook_ui::views::shell::Options;

/// Trang trắng có 10 dòng chữ, ghi lại mọi yêu cầu.
#[derive(Default)]
pub struct Pages {
    asked: RefCell<Vec<PageRequest>>,
    pub marks: RefCell<Vec<Highlight>>,
    pub quotes: RefCell<Vec<QuoteMark>>,
    /// `None`: việc nền chưa đọc xong mục lục.
    pub outline: RefCell<Option<Vec<Heading>>>,
    removed: RefCell<Vec<Highlight>>,
    /// Mọi lệnh ghi hỏng.
    broken: Cell<bool>,
    /// Không tìm thấy file.
    missing: Cell<bool>,
    /// File khóa bằng mật khẩu này. Mở được một lần thì nhớ, như nguồn thật.
    pub password: Cell<Option<&'static str>>,
    /// Số lần xin việc nền đọc lại file.
    pub reopened: Cell<usize>,
    /// Vẽ không ra dải nào.
    undrawn: Cell<bool>,
    /// Từ trang này trở đi chưa nhận dạng chữ.
    pub unread_from: Cell<Option<u32>>,
    /// Chữ của mọi trang, thay cho [`sample_text`].
    pub text: RefCell<Option<String>>,
    /// Khổ giấy, thay cho [`PAGE`].
    paper: Cell<Option<PageSize>>,
    /// Lần báo trang đang xem gần nhất.
    views: RefCell<Vec<(DocId, PageIx)>>,
}

impl Pages {
    /// Số lần xin vẽ.
    pub fn drawn(&self) -> usize {
        self.asked.borrow().len()
    }

    pub fn painted(&self) -> usize {
        self.marks.borrow().len()
    }

    fn written<T>(&self, value: T) -> Task<anyhow::Result<T>>
    where
        T: 'static,
    {
        Task::ready(if self.broken.get() {
            Err(anyhow::anyhow!("ổ đĩa đầy"))
        } else {
            Ok(value)
        })
    }
}

#[derive(Clone, Default)]
pub struct Fake(pub Rc<Pages>);

const PAGE: PageSize = PageSize {
    width: 600.0,
    height: 800.0,
};
pub const LINE: &str = "ky vong co dieu kien";
const LINES: usize = 10;

fn sample_text() -> PageText {
    page_text(&[LINE; LINES].join("\n"))
}

/// Dòng thứ `i` nằm ở 10% cộng `i` lần 8% chiều cao; mỗi chữ rộng 4% trang, bắt đầu từ 10%.
fn page_text(content: &str) -> PageText {
    let unit = |v: f32| (v * 65535.0) as u16;
    let mut text = PageText::default();
    for (line, words) in content.lines().enumerate() {
        let top = 0.1 + 0.08 * line as f32;
        for (i, ch) in words.chars().chain(['\n']).enumerate() {
            let left = 0.1 + 0.04 * i as f32;
            let right = if ch == '\n' { left } else { left + 0.04 };
            text.chars.push(ch);
            text.boxes
                .push([unit(left), unit(top), unit(right), unit(top + 0.04)]);
        }
    }
    text
}

impl PdfSource for Fake {
    fn open(
        &self,
        _: DocId,
        _: PathBuf,
        password: Option<String>,
        _: &App,
    ) -> Task<Result<Vec<PageSize>, OpenError>> {
        if let Some(right) = self.0.password.get() {
            match password {
                None => return Task::ready(Err(OpenError::NeedsPassword)),
                Some(typed) if typed != right => {
                    return Task::ready(Err(OpenError::WrongPassword));
                }
                Some(_) => {}
            }
            self.0.password.take();
        }
        if self.0.missing.get() {
            return Task::ready(Err(OpenError::Missing));
        }
        Task::ready(Ok(vec![self.0.paper.get().unwrap_or(PAGE); 500]))
    }

    fn render(&self, _: DocId, r: PageRequest, _: &App) -> Task<anyhow::Result<Vec<PageStrip>>> {
        self.0.asked.borrow_mut().push(r.clone());
        if self.0.undrawn.get() {
            return Task::ready(Ok(Vec::new()));
        }
        let strips = r.strips.map(|index| PageStrip {
            index,
            image: blank(r.width, STRIP.min(r.height - index * STRIP)),
        });
        Task::ready(Ok(strips.collect()))
    }

    fn set_views(&self, views: Vec<(DocId, PageIx)>) {
        self.0.views.replace(views);
    }

    fn retry_page(&self, _: DocId, _: PageIx) {
        self.0.undrawn.set(false);
    }

    fn text(&self, _: DocId, page: PageIx, _: &App) -> Task<anyhow::Result<Option<PageText>>> {
        let ready = self.0.unread_from.get().is_none_or(|from| page.0 < from);
        let text = self.0.text.borrow();
        Task::ready(Ok(
            ready.then(|| text.as_deref().map_or_else(sample_text, page_text))
        ))
    }

    fn reopen(&self, _: DocId) {
        self.0.reopened.update(|n| n + 1);
    }

    fn outline(&self, _: DocId, _: &App) -> Task<anyhow::Result<Option<Vec<Heading>>>> {
        Task::ready(Ok(self.0.outline.borrow().clone()))
    }

    fn quotes(&self, _: DocId, _: &App) -> Task<anyhow::Result<Vec<QuoteMark>>> {
        Task::ready(Ok(self.0.quotes.borrow().clone()))
    }

    fn highlights(&self, _: DocId, _: &App) -> Task<anyhow::Result<Vec<Highlight>>> {
        Task::ready(Ok(self.0.marks.borrow().clone()))
    }

    fn add_highlight(
        &self,
        _: DocId,
        start: TextPos,
        end: TextPos,
        color: u8,
        _: &App,
    ) -> Task<anyhow::Result<Highlight>> {
        let mut marks = self.0.marks.borrow_mut();
        let mark = Highlight {
            id: format!("h{}", marks.len()).into(),
            start,
            end,
            color,
        };
        if !self.0.broken.get() {
            marks.push(mark.clone());
        }
        self.0.written(mark)
    }

    fn recolor_highlight(&self, id: &str, color: u8, _: &App) -> Task<anyhow::Result<()>> {
        for mark in self.0.marks.borrow_mut().iter_mut() {
            if mark.id == id {
                mark.color = color;
            }
        }
        Task::ready(Ok(()))
    }

    fn remove_highlight(&self, id: &str, _: &App) -> Task<anyhow::Result<()>> {
        let gone = self
            .0
            .marks
            .borrow_mut()
            .extract_if(.., |m| m.id == id)
            .collect::<Vec<_>>();
        self.0.removed.borrow_mut().extend(gone);
        Task::ready(Ok(()))
    }

    fn restore_highlight(&self, id: &str, _: &App) -> Task<anyhow::Result<()>> {
        if self.0.broken.get() {
            return self.0.written(());
        }
        let back = self
            .0
            .removed
            .borrow_mut()
            .extract_if(.., |m| m.id == id)
            .collect::<Vec<_>>();
        self.0.marks.borrow_mut().extend(back);
        Task::ready(Ok(()))
    }
}

fn blank(width: u32, height: u32) -> Arc<RenderImage> {
    let pixels = image::RgbaImage::from_pixel(width, height, image::Rgba([0; 4]));
    Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))
}

pub fn open(cx: &mut TestAppContext) -> (Zbook, Rc<Pages>) {
    open_with(|_| {}, cx)
}

pub fn open_with(set: impl FnOnce(&Pages), cx: &mut TestAppContext) -> (Zbook, Rc<Pages>) {
    let source = Fake::default();
    set(&source.0);
    let options = Options {
        content: Rc::new(PdfContent::new(Rc::new(source.clone()))),
        ..Options::default()
    };
    let app = Zbook::with_options(MemoryLibrary::sample(), options, (1440.0, 900.0), cx);
    app.act(zbook_ui::actions::ContinueReading, cx);
    app.act(zbook_ui::actions::FocusLeftPane, cx);
    // Về đầu tài liệu, zoom 100% để biết trước mọi tọa độ.
    app.press("home", cx);
    (app, source.0)
}

fn pages(source: &Pages) -> Vec<u32> {
    let mut pages: Vec<_> = source.asked.borrow().iter().map(|r| r.page.0).collect();
    pages.sort_unstable();
    pages.dedup();
    pages
}

/// Điểm trên trang đầu theo phần của trang, khi trang đầu đang ở mép trên pane.
pub fn on_first_page(app: &Zbook, x: f32, y: f32, cx: &mut TestAppContext) -> Point<Pixels> {
    let pane: Bounds<Pixels> = app.pane(0, cx);
    let zoom = ((f32::from(pane.size.width) - 28.0) / PAGE.width).clamp(0.4, 1.25);
    let left = f32::from(pane.origin.x) + (f32::from(pane.size.width) - PAGE.width * zoom) / 2.0;
    point(
        px(left + PAGE.width * zoom * x),
        pane.origin.y + px(12.0 + PAGE.height * zoom * y),
    )
}

/// Quét từ đầu dòng `line` qua `chars` chữ.
pub fn sweep(app: &Zbook, line: usize, chars: usize, cx: &mut TestAppContext) {
    let y = 0.12 + 0.08 * line as f32;
    let from = on_first_page(app, 0.101, y, cx);
    let to = on_first_page(app, 0.1 + 0.04 * chars as f32, y, cx);
    app.drag(from, to, cx);
}

fn clipboard(cx: &mut TestAppContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|c| c.text())
}

pub fn press_button(app: &Zbook, id: impl Into<gpui::ElementId>, cx: &mut TestAppContext) {
    let id = id.into();
    let at = app.on(cx, |window, _| window.find(id).bounds().center());
    app.click(at, ClickOptions::default(), cx);
}

#[gpui::test]
fn draws_only_pages_near_the_reading_point(cx: &mut TestAppContext) {
    let (app, source) = open(cx);
    source.asked.borrow_mut().clear();
    app.press("end", cx);
    let near = pages(&source);
    assert!(near.contains(&499), "{near:?}");
    assert!(
        near.iter().all(|p| *p > 490),
        "chỉ vẽ quanh chỗ đọc: {near:?}"
    );
    // Đã có đủ ảnh thì không xin lại.
    let asked = source.asked.borrow().len();
    app.settle(cx);
    assert_eq!(source.asked.borrow().len(), asked);
}

#[gpui::test]
fn zoom_keeps_the_page_and_redraws(cx: &mut TestAppContext) {
    let (app, source) = open(cx);
    app.press("pagedown pagedown pagedown", cx);
    source.asked.borrow_mut().clear();
    app.press("ctrl-=", cx);
    let zoomed = pages(&source);
    assert!(!zoomed.is_empty(), "zoom xong phải vẽ nét lại");
    assert!(
        zoomed.iter().all(|p| (1..8).contains(p)),
        "nhảy trang: {zoomed:?}"
    );
}

#[gpui::test]
fn drag_selects_and_copies(cx: &mut TestAppContext) {
    let (app, _) = open(cx);
    sweep(&app, 0, 7, cx);
    app.press("ctrl-c", cx);
    assert_eq!(clipboard(cx).as_deref(), Some("ky vong"));
    // Nhấn đúp lấy cả từ.
    let at = on_first_page(&app, 0.27, 0.12, cx);
    app.click(at, ClickOptions::default().with_count(2), cx);
    app.press("ctrl-c", cx);
    assert_eq!(clipboard(cx).as_deref(), Some("vong"));
}

/// Từ nằm dưới con trỏ, lấy bằng cách nhấn đúp rồi chép.
fn word_under(app: &Zbook, at: Point<Pixels>, cx: &mut TestAppContext) -> String {
    app.click(at, ClickOptions::default().with_count(2), cx);
    // Cất thanh thao tác để nó không che chỗ bấm kế tiếp
    app.press("ctrl-c escape", cx);
    clipboard(cx).expect("phải chép được")
}

/// Phóng hết cỡ, 400%: trang rộng 2400, mỗi chữ rộng 96.
fn zoom_all(app: &Zbook, cx: &mut TestAppContext) {
    app.press(&["ctrl-="; 13].join(" "), cx);
}

#[gpui::test]
fn the_hand_drags_a_zoomed_page_instead_of_selecting(cx: &mut TestAppContext) {
    let (app, _) = open(cx);
    zoom_all(&app, cx);
    let middle = app.pane(0, cx).center();
    let from = middle + point(px(200.0), px(0.0));
    assert_eq!(word_under(&app, from, cx), "dieu");

    press_button(&app, "hand", cx);
    let top = seen(&app, cx);
    let by = point(px(-480.0), px(0.0));
    app.drag(from, from + by, cx);
    assert_eq!(seen(&app, cx), top, "kéo ngang không được cuộn dọc");
    app.press("ctrl-c", cx);
    assert_eq!(clipboard(cx).as_deref(), Some("dieu"), "kéo không chọn chữ");
    app.drag(from, from + point(px(0.0), px(-100.0)), cx);
    assert!(seen(&app, cx)[0].1 > top[0].1, "kéo lên thì trang đi lên");

    press_button(&app, "hand", cx);
    assert_eq!(word_under(&app, from + by, cx), "dieu", "trang đi theo tay");
    assert_eq!(word_under(&app, from, cx), "kien");
}

#[gpui::test]
fn the_hand_stops_at_the_edge_of_the_page(cx: &mut TestAppContext) {
    let (app, _) = open(cx);
    zoom_all(&app, cx);
    press_button(&app, "hand", cx);
    let pane = app.pane(0, cx);
    // Con trỏ ra khỏi pane, sang tận pane bên kia
    let far = pane.center() + point(px(700.0), px(0.0));
    app.drag(pane.center(), far, cx);
    app.drag(pane.center(), far, cx);
    press_button(&app, "hand", cx);
    // Mép trái trang sát mép trái pane: chữ đầu dòng ở 10% trang
    let first = point(pane.left() + px(0.12 * 2400.0), pane.center().y);
    assert_eq!(word_under(&app, first, cx), "ky");
}

#[gpui::test]
fn the_hand_still_opens_a_highlight(cx: &mut TestAppContext) {
    let (app, source) = open(cx);
    sweep(&app, 2, 7, cx);
    press_button(&app, "highlight", cx);
    press_button(&app, "hand", cx);
    let inside = on_first_page(&app, 0.2, 0.28, cx);
    app.click(inside, ClickOptions::default(), cx);
    press_button(&app, "remove-highlight", cx);
    assert!(source.marks.borrow().is_empty());
}

#[gpui::test]
fn highlight_recolor_remove_undo(cx: &mut TestAppContext) {
    let (app, source) = open(cx);
    sweep(&app, 2, 7, cx);
    press_button(&app, "highlight", cx);
    {
        let marks = source.marks.borrow();
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].start.ch, 2 * (LINE.len() as u32 + 1));
        assert_eq!(
            (marks[0].end.ch - marks[0].start.ch, marks[0].color),
            (7, 0)
        );
    }

    let inside = on_first_page(&app, 0.2, 0.28, cx);
    app.click(inside, ClickOptions::default(), cx);
    press_button(&app, ("swatch", 2usize), cx);
    assert_eq!(source.marks.borrow()[0].color, 2);
    // Lần tô sau dùng màu vừa chọn.
    sweep(&app, 4, 3, cx);
    press_button(&app, "highlight", cx);
    assert_eq!(source.marks.borrow()[1].color, 2);

    app.click(inside, ClickOptions::default(), cx);
    press_button(&app, "remove-highlight", cx);
    assert_eq!(source.marks.borrow().len(), 1);
    // Hoàn tác hỏng thì báo, và bấm lại được.
    source.broken.set(true);
    app.press("ctrl-z", cx);
    let (said, _) = app.toast(cx).expect("phải báo lỗi");
    assert!(said.contains("ổ đĩa đầy"), "{said}");
    source.broken.set(false);
    app.press("ctrl-z", cx);
    assert_eq!(source.marks.borrow().len(), 2);
}

#[gpui::test]
fn failed_highlight_is_reported_and_keeps_the_selection(cx: &mut TestAppContext) {
    let (app, source) = open(cx);
    source.broken.set(true);
    sweep(&app, 1, 7, cx);
    press_button(&app, "highlight", cx);
    let (said, _) = app.toast(cx).expect("phải báo lỗi");
    assert!(said.contains("ổ đĩa đầy"), "{said}");
    app.press("ctrl-c", cx);
    assert_eq!(clipboard(cx).as_deref(), Some("ky vong"));
}

#[gpui::test]
fn reading_on_keeps_a_preview_tab(cx: &mut TestAppContext) {
    let (app, _) = open(cx);
    app.click(app.row(SLIDES, cx), ClickOptions::default(), cx);
    let title = app.panes(cx)[0].clone();
    assert!(
        title.contains("*~"),
        "mở bằng một lần bấm là xem trước: {title}"
    );
    app.act(zbook_ui::actions::FocusLeftPane, cx);
    app.press("down", cx);
    assert!(
        app.panes(cx)[0].contains("*~"),
        "cuộn một chút thì chưa giữ"
    );
    app.press("pagedown pagedown", cx);
    assert!(!app.panes(cx)[0].contains("*~"), "{:?}", app.panes(cx));
}

/// Mỗi dải chỉ xin một lần, và không yêu cầu nào vượt trần pixel.
fn check_requests(source: &Pages) {
    let mut seen = std::collections::HashSet::new();
    for r in source.asked.borrow().iter() {
        assert!(r.width <= MAX_PAGE_WIDTH, "{r:?}");
        let rows = r.strips.end - r.strips.start;
        assert!(r.width * rows * STRIP <= MAX_REQUEST_PIXELS, "{r:?}");
        for i in r.strips.clone() {
            assert!(seen.insert((r.page, r.width, i)), "xin lại dải {i}: {r:?}");
        }
    }
}

#[gpui::test]
fn huge_pages_are_drawn_piece_by_piece(cx: &mut TestAppContext) {
    let huge = PageSize {
        width: 5000.0,
        height: 7000.0,
    };
    let (app, source) = open_with(|s| s.paper.set(Some(huge)), cx);
    app.press("ctrl-= ctrl-= ctrl-= ctrl-= ctrl-= ctrl-=", cx);
    app.press("ctrl-= ctrl-= ctrl-= ctrl-= ctrl-= ctrl-=", cx);
    app.press("pagedown pagedown pagedown down down", cx);
    check_requests(&source);
    let widest = source.asked.borrow().iter().map(|r| r.width).max();
    assert_eq!(widest, Some(MAX_PAGE_WIDTH));
}

#[gpui::test]
fn undrawable_page_is_not_asked_for_again_until_it_comes_back(cx: &mut TestAppContext) {
    let (app, source) = open_with(|s| s.undrawn.set(true), cx);
    source.asked.borrow_mut().clear();
    app.settle(cx);
    app.settle(cx);
    assert_eq!(pages(&source), [] as [u32; 0]);
    app.press("end home", cx);
    assert!(pages(&source).contains(&0), "cuộn đi rồi về thì thử lại");
    source.asked.borrow_mut().clear();
    press_button(&app, ("retry", 0usize), cx);
    assert!(pages(&source).contains(&0), "bấm Thử lại thì vẽ lại");
}

#[gpui::test]
fn found_file_opens_in_the_same_tab(cx: &mut TestAppContext) {
    let (app, source) = open_with(|s| s.missing.set(true), cx);
    assert_eq!(pages(&source), [] as [u32; 0]);
    source.missing.set(false);
    let ItemId::Pdf(id) = TEXTBOOK else {
        unreachable!()
    };
    let project = ProjectId(1);
    let pdfs = app.service.project(project).expect("project mẫu").pdfs;
    let mut item = pdfs.into_iter().find(|p| p.id == id).expect("giáo trình");
    item.path = PathBuf::from("/cho-moi/giao-trinh.pdf");
    app.service.send(AppEvent::Pdf {
        project,
        item: item.clone(),
    });
    app.settle(cx);
    assert!(
        !pages(&source).is_empty(),
        "chỉ lại chỗ xong thì phải hiện trang"
    );

    // Rút ổ lúc đang đọc rồi cắm lại: trang vẽ hỏng phải được vẽ lại, không cần cuộn đi.
    source.undrawn.set(true);
    app.press("end", cx);
    source.undrawn.set(false);
    source.asked.borrow_mut().clear();
    app.settle(cx);
    assert_eq!(pages(&source), [] as [u32; 0]);
    for status in [DocStatus::DriveOff("E:".into()), DocStatus::Ready] {
        let item = PdfItem {
            status,
            ..item.clone()
        };
        app.service.send(AppEvent::Pdf { project, item });
        app.settle(cx);
    }
    assert!(pages(&source).contains(&499), "{:?}", pages(&source));
}

#[gpui::test]
fn two_tabs_of_one_pdf_share_highlights(cx: &mut TestAppContext) {
    let (app, source) = open(cx);
    sweep(&app, 2, 7, cx);
    press_button(&app, "highlight", cx);
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    let row = app.row(TEXTBOOK, cx);
    app.click(row, ClickOptions::new().with_modifiers(alt), cx);
    let shown = app.panes(cx);
    assert!(shown[0].contains('*') && shown.len() == 2, "{shown:?}");
    // Việc nền biết trang ở cả hai pane, pane đang focus đứng trước.
    app.act(zbook_ui::actions::FocusRightPane, cx);
    app.press("end", cx);
    let ItemId::Pdf(id) = TEXTBOOK else {
        unreachable!()
    };
    let (start, end) = ((id, PageIx(0)), (id, PageIx(499)));
    assert_eq!(*source.views.borrow(), [end, start]);
    // Xóa ở pane trái, hoàn tác ở pane phải.
    app.act(zbook_ui::actions::FocusLeftPane, cx);
    assert_eq!(*source.views.borrow(), [start, end]);
    app.click(
        on_first_page(&app, 0.2, 0.28, cx),
        ClickOptions::default(),
        cx,
    );
    press_button(&app, "remove-highlight", cx);
    assert_eq!(source.marks.borrow().len(), 0);
    app.act(zbook_ui::actions::FocusRightPane, cx);
    app.press("ctrl-z", cx);
    assert_eq!(source.marks.borrow().len(), 1);
}

/// Chọn từ dòng đầu trang đầu tới giữa trang cuối.
fn select_whole_book(app: &Zbook, cx: &mut TestAppContext) {
    let start = on_first_page(app, 0.101, 0.12, cx);
    app.click(start, ClickOptions::default(), cx);
    let near = on_first_page(app, 0.3, 0.12, cx);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    app.drag(start, near, cx);
    app.press("end", cx);
    let middle = app.pane(0, cx).center();
    app.click(middle, ClickOptions::new().with_modifiers(shift), cx);
}

#[gpui::test]
fn copy_never_skips_pages_that_were_not_shown(cx: &mut TestAppContext) {
    let (app, source) = open(cx);
    select_whole_book(&app, cx);
    app.press("ctrl-c", cx);
    let copied = clipboard(cx).expect("chép được");
    let lines = copied.matches("ky vong").count();
    assert!(lines > 499 * LINES, "mới có {lines} dòng");

    // Có trang chưa nhận dạng thì báo, không chép thiếu.
    source.unread_from.set(Some(200));
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("cũ".into()));
    app.on(cx, |window, cx| window.press("ctrl-c", cx));
    cx.run_until_parked();
    assert_eq!(clipboard(cx).as_deref(), Some("cũ"));
}

#[gpui::test]
fn overlong_highlight_is_explained(cx: &mut TestAppContext) {
    let (app, source) = open(cx);
    select_whole_book(&app, cx);
    press_button(&app, "highlight", cx);
    let (said, _) = app.toast(cx).expect("phải nói lý do");
    assert!(said.contains("16 trang"), "{said}");
    assert_eq!(source.marks.borrow().len(), 0);
}

/// Hai project đánh số tab riêng, nên tab đầu của chúng trùng số.
#[gpui::test]
fn switching_project_shows_its_own_pdf(cx: &mut TestAppContext) {
    let source = Fake::default();
    let options = Options {
        content: Rc::new(PdfContent::new(Rc::new(source.clone()))),
        ..Options::default()
    };
    let app = Zbook::with_options(MemoryLibrary::sample(), options, (1440.0, 900.0), cx);
    let mut shown = Vec::new();
    for project in [ProjectId(2), ProjectId(3), ProjectId(2)] {
        app.act(zbook_ui::actions::OpenProject(project), cx);
        let pdfs = app.service.project(project).expect("project mẫu").pdfs;
        app.click(
            app.row(ItemId::Pdf(pdfs[0].id), cx),
            ClickOptions::default(),
            cx,
        );
        let views = source.0.views.borrow().clone();
        assert_eq!(views.len(), 1, "{views:?}");
        assert_eq!(views[0].0, pdfs[0].id, "tab hiện PDF của project khác");
        shown.push(app.on(cx, |_, cx| {
            app.shell
                .read(cx)
                .models
                .layout
                .read(cx)
                .workspace
                .active_tab()
                .map(|t| t.id)
        }));
    }
    assert_eq!(shown[0], shown[1], "phép thử cần hai tab trùng số");
}

/// Phần đang nhìn thấy của pane trái: trang, phần đã trôi qua mép trên, phần của trang còn hiện.
pub fn seen(app: &Zbook, cx: &mut TestAppContext) -> Vec<(u32, f32, f32)> {
    app.on(cx, |_, cx| {
        let models = &app.shell.read(cx).models;
        let tab = models.layout.read(cx).active_in(0).expect("có tab");
        let seen = models.reading.read(cx).seen(tab.id);
        seen.iter()
            .map(|p| (p.page.0, p.top, p.page_frac))
            .collect()
    })
}

/// Chữ thứ `at` của một trang có đang nằm trong vùng nhìn không.
pub fn sees(app: &Zbook, page: u32, at: usize, cx: &mut TestAppContext) -> bool {
    let y = f32::from(sample_text().boxes[at][1]) / 65535.0;
    (seen(app, cx).into_iter())
        .any(|(p, top, shown)| p == page && (top.max(0.0)..top.max(0.0) + shown).contains(&y))
}

/// Bảng tìm chỉ tới một chỗ khớp ở pane trái.
fn reveal(app: &Zbook, page: u32, at: usize, preview: bool, cx: &mut TestAppContext) {
    app.on(cx, |_, cx| {
        let models = app.shell.read(cx).models.clone();
        let tab = models.layout.read(cx).active_in(0).expect("có tab").id;
        let place = HitPos {
            page: Some(PageIx(page)),
            at: at as u32,
        };
        (models.search).update(cx, |search, cx| {
            search.reveal(tab, Query::parse("dieu kien"), place, preview, cx)
        });
    });
    app.settle(cx);
}

const HIT: usize = 10;
const LAST_HIT: usize = 9 * (LINE.len() + 1) + HIT;

#[gpui::test]
fn a_hit_is_brought_into_view(cx: &mut TestAppContext) {
    let (app, _) = open(cx);
    reveal(&app, 250, LAST_HIT, true, cx);
    assert!(sees(&app, 250, LAST_HIT, cx), "{:?}", seen(&app, cx));
    // Chỗ kế bên đang nhìn thấy thì trang đứng yên.
    let before = seen(&app, cx);
    reveal(&app, 250, LAST_HIT - LINE.len() - 1, true, cx);
    assert_eq!(seen(&app, cx), before);
}

#[gpui::test]
fn short_pages_land_on_the_page_of_the_hit(cx: &mut TestAppContext) {
    let slide = PageSize {
        width: 600.0,
        height: 200.0,
    };
    let (app, _) = open_with(|s| s.paper.set(Some(slide)), cx);
    reveal(&app, 40, LAST_HIT, false, cx);
    let shown = seen(&app, cx);
    assert_eq!((shown[0].0, shown[0].2), (40, 1.0), "{shown:?}");
    let page = app.on(cx, |_, cx| {
        let models = &app.shell.read(cx).models;
        let tab = models.layout.read(cx).active_in(0).expect("có tab");
        models.reading.read(cx).page(tab.id)
    });
    assert_eq!(
        page,
        Some(PageIx(40)),
        "thấy trọn nhiều trang thì lấy trang trên cùng"
    );
}

#[gpui::test]
fn a_preview_returns_to_the_exact_place_until_the_reader_scrolls(cx: &mut TestAppContext) {
    let (app, _) = open(cx);
    app.press("pagedown pagedown down", cx);
    let start = seen(&app, cx);
    let restore = |cx: &mut TestAppContext| {
        app.on(cx, |_, cx| {
            let models = app.shell.read(cx).models.clone();
            let tab = models.layout.read(cx).active_in(0).expect("có tab").id;
            (models.search).update(cx, |search, cx| search.restore(tab, cx));
        });
        app.settle(cx);
    };
    reveal(&app, 100, HIT, true, cx);
    reveal(&app, 200, HIT, true, cx);
    restore(cx);
    assert_eq!(seen(&app, cx), start);

    reveal(&app, 100, HIT, true, cx);
    app.press("down", cx);
    let here = seen(&app, cx);
    restore(cx);
    assert_eq!(seen(&app, cx), here, "đã cuộn thì ở lại chỗ mới");
}

#[gpui::test]
fn a_page_without_text_yet_is_shown_from_its_top(cx: &mut TestAppContext) {
    let (app, _) = open_with(|s| s.unread_from.set(Some(100)), cx);
    reveal(&app, 300, LAST_HIT, true, cx);
    let shown = seen(&app, cx);
    assert!(shown[0].0 == 300 && shown[0].1.abs() < 0.05, "{shown:?}");
}

/// Đọc một lúc, đổi chỗ, rồi mở lại ở tab mới.
#[gpui::test]
fn the_reading_place_is_remembered(cx: &mut TestAppContext) {
    let (app, _) = open(cx);
    app.on(cx, |window, _| window.activate_window());
    app.press("pagedown pagedown down", cx);
    let wait = |cx: &mut TestAppContext| {
        for _ in 0..3 {
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(1));
            app.settle(cx);
        }
        let calls = app.service.calls();
        calls.iter().filter(|c| *c == "save_place").count()
    };
    let saves = wait(cx);
    let start = seen(&app, cx);
    assert!(saves > 0 && start.len() > 1, "{start:?}");
    assert_eq!(wait(cx), saves, "đứng yên thì không ghi nữa");
    // Xem trước kết quả tìm không phải là đọc.
    reveal(&app, 400, HIT, true, cx);
    assert_eq!(wait(cx), saves);
    app.act(zbook_ui::actions::CloseTab, cx);
    app.click(app.row(TEXTBOOK, cx), ClickOptions::default(), cx);
    let again = seen(&app, cx);
    assert_eq!(again[0].0, start[0].0);
    assert!(
        (again[0].1 - start[0].1).abs() < 0.01,
        "{start:?} {again:?}"
    );
}

#[gpui::test]
fn selected_words_reach_the_search(cx: &mut TestAppContext) {
    let (app, _) = open(cx);
    sweep(&app, 0, 7, cx);
    let text = |cx: &mut TestAppContext| {
        app.on(cx, |_, cx| {
            let models = &app.shell.read(cx).models;
            let tab = models.layout.read(cx).active_in(0)?.id;
            models.selected_text(tab, cx)
        })
    };
    assert_eq!(text(cx).as_deref(), Some("ky vong"));
    app.press("escape", cx);
    assert_eq!(text(cx), None);
}

/// Nút ở thanh dưới mở menu có cả dòng "cả chương".
#[gpui::test]
fn the_read_button_marks_the_chapter(cx: &mut TestAppContext) {
    let (app, _) = open(cx);
    press_button(&app, "read-state", cx);
    let at = app.on(cx, |window, _| {
        let label = zbook_ui::strings::mark_chapter("1. Không gian xác suất");
        window.find_by_label(&label).bounds().center()
    });
    app.click(at, ClickOptions::default(), cx);
    assert!(app.service.calls().contains(&"mark_pages".to_owned()));
}

/// Cùng một chỗ, trừ sai số làm tròn.
fn assert_same_place(now: &[(u32, f32, f32)], then: &[(u32, f32, f32)]) {
    let same = now.len() == then.len()
        && now
            .iter()
            .zip(then)
            .all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 0.001);
    assert!(same, "{now:?} {then:?}");
}

fn seconds(app: &Zbook, n: u32, cx: &mut TestAppContext) {
    for _ in 0..n {
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        app.settle(cx);
    }
}

fn saved_page(app: &Zbook, project: i64, cx: &mut TestAppContext) -> Option<u32> {
    app.settle(cx);
    let pdfs = app.service.project(ProjectId(project)).expect("có").pdfs;
    let ItemId::Pdf(id) = TEXTBOOK else {
        unreachable!()
    };
    pdfs.iter().find(|p| p.id == id)?.last_page.map(|p| p.0)
}

#[gpui::test]
fn leaving_during_a_preview_keeps_the_real_place(cx: &mut TestAppContext) {
    for wait in [0, 3] {
        let (app, _) = open(cx);
        app.press("pagedown pagedown down", cx);
        seconds(&app, wait, cx);
        let start = seen(&app, cx);
        app.press("ctrl-shift-f", cx);
        app.typed("ky vong co dieu kien", cx);
        app.press("down", cx);
        assert_ne!(seen(&app, cx), start, "đang xem trước chỗ khác");
        app.act(zbook_ui::actions::CreateProject, cx);
        app.typed("Mon moi", cx);
        app.press("enter", cx);
        assert_eq!(saved_page(&app, 1, cx), Some(2));
        app.act(zbook_ui::actions::OpenProject(ProjectId(1)), cx);
        assert_same_place(&seen(&app, cx), &start);
    }
}

#[gpui::test]
fn a_tab_closed_at_once_still_remembers_its_place(cx: &mut TestAppContext) {
    let (app, _) = open(cx);
    seconds(&app, 3, cx);
    reveal(&app, 300, HIT, false, cx);
    let start = seen(&app, cx);
    app.act(zbook_ui::actions::CloseTab, cx);
    app.click(app.row(TEXTBOOK, cx), ClickOptions::default(), cx);
    assert_same_place(&seen(&app, cx), &start);
    seconds(&app, 3, cx);
    assert_eq!(saved_page(&app, 1, cx), Some(300));
}

#[gpui::test]
fn reopening_keeps_the_zoom(cx: &mut TestAppContext) {
    let saved = |app: &Zbook| {
        let pdfs = app.service.project(ProjectId(1)).expect("có").pdfs;
        let mut book = pdfs.iter().filter(|p| ItemId::Pdf(p.id) == TEXTBOOK);
        book.next().expect("có").last_zoom
    };
    let (app, _) = open(cx);
    app.press("ctrl-= ctrl-=", cx);
    seconds(&app, 3, cx);
    let zoom = saved(&app);
    assert!(zoom.is_some());
    let start = seen(&app, cx);
    app.act(zbook_ui::actions::CloseTab, cx);
    app.click(app.row(TEXTBOOK, cx), ClickOptions::default(), cx);
    assert_same_place(&seen(&app, cx), &start);
    seconds(&app, 3, cx);
    assert_eq!(saved(&app), zoom, "mở lại không được ghi đè mức zoom");
    // Về vừa bề rộng thì lần sau cũng vừa bề rộng
    app.act(zbook_ui::actions::FocusLeftPane, cx);
    app.press("ctrl-0", cx);
    seconds(&app, 3, cx);
    assert_eq!(saved(&app), None);
}

#[gpui::test]
fn previewing_visible_slides_does_not_keep_the_tab(cx: &mut TestAppContext) {
    let slide = PageSize {
        width: 600.0,
        height: 200.0,
    };
    let (app, _) = open_with(|s| s.paper.set(Some(slide)), cx);
    app.click(app.row(SLIDES, cx), ClickOptions::default(), cx);
    for page in [40, 41, 42, 43, 499] {
        reveal(&app, page, HIT, true, cx);
        assert!(app.panes(cx)[0].contains("*~"), "{:?}", app.panes(cx));
        assert!(sees(&app, page, HIT, cx));
    }
}

/// Trang nhận dạng lại có thể ngắn hơn lúc tìm.
#[gpui::test]
fn a_hit_past_the_end_of_the_text_stays_on_its_page(cx: &mut TestAppContext) {
    let (app, _) = open(cx);
    reveal(&app, 250, 5000, true, cx);
    assert_eq!(seen(&app, cx)[0].0, 250);
}

#[gpui::test]
fn each_tab_keeps_its_own_selection(cx: &mut TestAppContext) {
    let (app, _) = open(cx);
    sweep(&app, 0, 7, cx);
    app.click(app.row(SLIDES, cx), ClickOptions::default(), cx);
    app.act(zbook_ui::actions::FocusLeftPane, cx);
    app.press("home", cx);
    sweep(&app, 1, 2, cx);
    app.click(app.tab(TEXTBOOK, cx), ClickOptions::default(), cx);
    let text = app.on(cx, |_, cx| {
        let models = &app.shell.read(cx).models;
        let tab = models.layout.read(cx).active_in(0)?.id;
        models.selected_text(tab, cx)
    });
    assert_eq!(text.as_deref(), Some("ky vong"));
}

/// Cùng một PDF ở hai pane, hai mức zoom: cuộn pane trái thì phải ghi mức zoom của pane trái.
#[gpui::test]
fn two_panes_keep_their_own_zoom(cx: &mut TestAppContext) {
    let (app, _) = open(cx);
    let saved = |app: &Zbook| {
        let pdfs = app.service.project(ProjectId(1)).expect("có").pdfs;
        let mut book = pdfs.iter().filter(|p| ItemId::Pdf(p.id) == TEXTBOOK);
        book.next().expect("có").last_zoom
    };
    app.press("ctrl-= ctrl-=", cx);
    seconds(&app, 3, cx);
    let left = saved(&app);
    assert!(left.is_some());
    // Pane phải: cùng PDF, vừa bề rộng
    app.on(cx, |_, cx| {
        let layout = app.shell.read(cx).models.layout.clone();
        layout.update(cx, |layout, cx| {
            layout.open(
                TEXTBOOK.into(),
                zbook_core::workspace::Target::Other,
                false,
                cx,
            )
        });
    });
    app.settle(cx);
    app.act(zbook_ui::actions::FocusRightPane, cx);
    app.press("ctrl-0", cx);
    seconds(&app, 3, cx);
    assert_eq!(saved(&app), None);
    // Đọc tiếp ở pane trái, vẫn đang phóng to
    app.act(zbook_ui::actions::FocusLeftPane, cx);
    app.press("pagedown", cx);
    seconds(&app, 3, cx);
    assert_eq!(saved(&app), left);
}
