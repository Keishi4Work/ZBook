//! `PdfView` với nguồn trang giả: yêu cầu vẽ, cuộn, zoom, chọn chữ.

use crate::harness::Zbook;
use gpui::{App, RenderImage, Task, TestAppContext};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use zbook_core::{DocId, PageIx};
use zbook_ui::fake::MemoryLibrary;
use zbook_ui::views::pdf::{
    OpenError, PageRequest, PageSize, PageStrip, PageText, PdfContent, PdfSource, STRIP,
};
use zbook_ui::views::shell::Options;

/// Trang trắng, ghi lại mọi yêu cầu.
#[derive(Default)]
struct Blank {
    asked: RefCell<Vec<PageRequest>>,
}

const PAGE: PageSize = PageSize {
    width: 600.0,
    height: 800.0,
};

impl PdfSource for Rc<Blank> {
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
        self.asked.borrow_mut().push(r.clone());
        let strips = r.strips.map(|index| PageStrip {
            index,
            image: white(r.width, STRIP.min(r.height - index * STRIP)),
        });
        Task::ready(Ok(strips.collect()))
    }

    fn text(&self, _: DocId, _: PageIx, _: &App) -> Task<anyhow::Result<Option<PageText>>> {
        Task::ready(Ok(None))
    }
}

fn white(width: u32, height: u32) -> Arc<RenderImage> {
    let pixels = image::RgbaImage::from_pixel(width, height, image::Rgba([255; 4]));
    Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))
}

fn open(cx: &mut TestAppContext) -> (Zbook, Rc<Blank>) {
    let source = Rc::new(Blank::default());
    let options = Options {
        content: Rc::new(PdfContent::new(Rc::new(source.clone()))),
        ..Options::default()
    };
    let app = Zbook::with_options(MemoryLibrary::sample(), options, (1440.0, 900.0), cx);
    app.act(zbook_ui::actions::ContinueReading, cx);
    (app, source)
}

fn pages(source: &Blank) -> Vec<u32> {
    let mut pages: Vec<_> = source.asked.borrow().iter().map(|r| r.page.0).collect();
    pages.sort_unstable();
    pages.dedup();
    pages
}

#[gpui::test]
fn draws_only_pages_near_the_reading_point(cx: &mut TestAppContext) {
    let (_app, source) = open(cx);
    let pages = pages(&source);
    assert!(!pages.is_empty(), "phải xin trang");
    assert!(pages.len() <= 5, "chỉ vẽ quanh chỗ đọc, đã xin {pages:?}");
    // Đã có đủ ảnh thì không xin lại.
    let asked = source.asked.borrow().len();
    _app.settle(cx);
    assert_eq!(source.asked.borrow().len(), asked);
}

#[gpui::test]
fn keys_scroll_and_zoom_keeps_the_page(cx: &mut TestAppContext) {
    let (app, source) = open(cx);
    let first = pages(&source)[0];
    source.asked.borrow_mut().clear();
    app.press("end", cx);
    assert!(pages(&source).contains(&499), "{:?}", pages(&source));
    app.press("home pagedown pagedown pagedown", cx);
    source.asked.borrow_mut().clear();
    app.press("ctrl-=", cx);
    let zoomed = pages(&source);
    assert!(
        zoomed.iter().all(|p| *p < 8),
        "zoom không được nhảy trang: {zoomed:?}, trang đầu {first}"
    );
    assert!(!zoomed.is_empty(), "zoom xong phải vẽ nét lại");
}
