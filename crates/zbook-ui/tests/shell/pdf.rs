//! `PdfView` với nguồn trang giả: yêu cầu vẽ, cuộn, zoom, chọn chữ, highlight.

use crate::harness::{SLIDES, Zbook};
use gpui::{App, Bounds, Pixels, Point, RenderImage, Task, TestAppContext, point, px};
use gpui_kit::test::{ClickOptions, TestWindowExt};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use zbook_core::anchor::TextPos;
use zbook_core::{DocId, PageIx};
use zbook_ui::fake::MemoryLibrary;
use zbook_ui::views::pdf::{
    Highlight, OpenError, PageRequest, PageSize, PageStrip, PageText, PdfContent, PdfSource, STRIP,
};
use zbook_ui::views::shell::Options;

/// Trang trắng có 10 dòng chữ, ghi lại mọi yêu cầu.
#[derive(Default)]
struct Pages {
    asked: RefCell<Vec<PageRequest>>,
    marks: RefCell<Vec<Highlight>>,
    removed: RefCell<Vec<Highlight>>,
    broken: Cell<bool>,
}

#[derive(Clone, Default)]
struct Fake(Rc<Pages>);

const PAGE: PageSize = PageSize {
    width: 600.0,
    height: 800.0,
};
const LINE: &str = "ky vong co dieu kien";
const LINES: usize = 10;

/// Dòng thứ `i` nằm ở 10% cộng `i` lần 8% chiều cao; mỗi chữ rộng 4% trang, bắt đầu từ 10%.
fn sample_text() -> PageText {
    let unit = |v: f32| (v * 65535.0) as u16;
    let mut text = PageText::default();
    for line in 0..LINES {
        let top = 0.1 + 0.08 * line as f32;
        for (i, ch) in LINE.chars().chain(['\n']).enumerate() {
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
        _: Option<String>,
        _: &App,
    ) -> Task<Result<Vec<PageSize>, OpenError>> {
        Task::ready(Ok(vec![PAGE; 500]))
    }

    fn render(&self, _: DocId, r: PageRequest, _: &App) -> Task<anyhow::Result<Vec<PageStrip>>> {
        self.0.asked.borrow_mut().push(r.clone());
        let strips = r.strips.map(|index| PageStrip {
            index,
            image: blank(r.width, STRIP.min(r.height - index * STRIP)),
        });
        Task::ready(Ok(strips.collect()))
    }

    fn text(&self, _: DocId, _: PageIx, _: &App) -> Task<anyhow::Result<Option<PageText>>> {
        Task::ready(Ok(Some(sample_text())))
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
        if self.0.broken.get() {
            return Task::ready(Err(anyhow::anyhow!("ổ đĩa đầy")));
        }
        let mut marks = self.0.marks.borrow_mut();
        let mark = Highlight {
            id: format!("h{}", marks.len()).into(),
            start,
            end,
            color,
        };
        marks.push(mark.clone());
        Task::ready(Ok(mark))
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

fn open(cx: &mut TestAppContext) -> (Zbook, Rc<Pages>) {
    let source = Fake::default();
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
fn on_first_page(app: &Zbook, x: f32, y: f32, cx: &mut TestAppContext) -> Point<Pixels> {
    let pane: Bounds<Pixels> = app.pane(0, cx);
    let zoom = ((f32::from(pane.size.width) - 28.0) / PAGE.width).clamp(0.4, 1.25);
    let left = f32::from(pane.origin.x) + (f32::from(pane.size.width) - PAGE.width * zoom) / 2.0;
    point(
        px(left + PAGE.width * zoom * x),
        pane.origin.y + px(12.0 + PAGE.height * zoom * y),
    )
}

/// Quét từ đầu dòng `line` qua `chars` chữ.
fn sweep(app: &Zbook, line: usize, chars: usize, cx: &mut TestAppContext) {
    let y = 0.12 + 0.08 * line as f32;
    let from = on_first_page(app, 0.101, y, cx);
    let to = on_first_page(app, 0.1 + 0.04 * chars as f32, y, cx);
    app.drag(from, to, cx);
}

fn clipboard(cx: &mut TestAppContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|c| c.text())
}

fn press_button(app: &Zbook, id: impl Into<gpui::ElementId>, cx: &mut TestAppContext) {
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
