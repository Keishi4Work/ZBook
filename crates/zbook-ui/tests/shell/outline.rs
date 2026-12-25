//! Mục lục cạnh trang (PDF-09) và ô nhập số trang (PDF-01).

use crate::harness::{TEXTBOOK, Zbook};
use crate::pdf::{Pages, open_with, press_button, seen};
use gpui::{Entity, TestAppContext};
use gpui_kit::test::{ClickOptions, TestQueryExt, TestWindowExt};
use std::rc::Rc;
use zbook_core::{PageIx, ProjectId};
use zbook_ui::actions::{
    CommandPalette, FocusLeftPane, FocusRightPane, FocusSidebar, GoBack, GoToPage, ToggleOutline,
    ToggleSplit,
};
use zbook_ui::service::{AppEvent, DocStatus, ItemId};
use zbook_ui::strings as s;
use zbook_ui::views::pdf::{Heading, PdfView};

fn heading(title: &'static str, level: u8, page: u32, y: f32) -> Heading {
    Heading {
        title: title.into(),
        level,
        page: Some(PageIx(page)),
        y,
    }
}

fn book() -> Vec<Heading> {
    vec![
        heading("1. Xác suất", 0, 0, 0.0),
        heading("1.1 Biến cố", 1, 2, 0.0),
        heading("1.2 Độc lập", 1, 10, 0.5),
        heading("2. Kỳ vọng", 0, 40, 0.0),
        heading("2.1 Có điều kiện", 1, 45, 0.0),
        heading("Phụ lục", 0, 499, 0.9),
    ]
}

struct Book {
    app: Zbook,
    source: Rc<Pages>,
    pdf: Entity<PdfView>,
}

impl Book {
    /// Pane trái đủ rộng để mục lục nằm cạnh trang.
    fn wide(outline: Option<Vec<Heading>>, cx: &mut TestAppContext) -> Self {
        let book = Self::narrow(outline, cx);
        book.app.act(ToggleSplit, cx);
        book
    }

    fn narrow(outline: Option<Vec<Heading>>, cx: &mut TestAppContext) -> Self {
        let (app, source) = open_with(|s| *s.outline.borrow_mut() = outline, cx);
        let pdf = app.on(cx, |_, cx| {
            let panes = app.shell.read(cx).panes.read(cx);
            panes.pdf_shown(cx).expect("đang mở PDF").1
        });
        Self { app, source, pdf }
    }

    fn rows(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.app.on(cx, |_, cx| {
            let outline = self.pdf.read(cx).outline_list().read(cx);
            outline.rows().iter().map(|r| r.to_string()).collect()
        })
    }

    /// Mục đang được tô.
    fn now(&self, cx: &mut TestAppContext) -> Option<usize> {
        (self.app).on(cx, |_, cx| self.pdf.read(cx).outline_list().read(cx).now())
    }

    fn is_open(&self, cx: &mut TestAppContext) -> bool {
        self.has("outline-panel", cx)
    }

    fn has(&self, id: &'static str, cx: &mut TestAppContext) -> bool {
        (self.app).on(cx, |window, _| window.try_find(id).is_some())
    }

    fn says(&self, label: &str, cx: &mut TestAppContext) -> bool {
        (self.app).on(cx, |window, _| window.try_find_by_label(label).is_some())
    }

    fn page(&self, cx: &mut TestAppContext) -> u32 {
        self.app.on(cx, |_, cx| self.pdf.read(cx).page().display())
    }

    fn width(&self, id: &'static str, cx: &mut TestAppContext) -> f32 {
        let size = (self.app).on(cx, |window, _| window.find(id).bounds().size);
        size.width.into()
    }

    fn pick(&self, title: &str, cx: &mut TestAppContext) {
        let at = (self.app).on(cx, |window, _| {
            window.find_by_label(title).bounds().center()
        });
        self.app.click(at, ClickOptions::default(), cx);
    }
}

#[gpui::test]
fn picking_a_heading_goes_there_and_back(cx: &mut TestAppContext) {
    let b = Book::wide(Some(book()), cx);
    let whole = b.width("pdf-pages", cx);
    press_button(&b.app, "outline", cx);
    assert_eq!(
        b.width("pdf-pages", cx),
        whole - 264.0,
        "đẩy trang, không đè"
    );
    let chapters = ["1. Xác suất", "1.1 Biến cố", "1.2 Độc lập", "2. Kỳ vọng"];
    assert_eq!(b.rows(cx)[..4], chapters, "chương đang đọc tự mở");

    b.pick("1.2 Độc lập", cx);
    let top = seen(&b.app, cx)[0];
    assert!(top.0 == 10 && (0.48..0.5).contains(&top.1), "{top:?}");
    assert_eq!(b.now(cx), Some(2));
    assert!(b.is_open(cx));
    // Bàn phím đã ở trang sách, cuộn tiếp được ngay
    b.app.press("end", cx);
    assert_eq!(b.page(cx), 500);

    b.app.act(GoBack, cx);
    assert_eq!(b.page(cx), 1, "quay lại chỗ trước khi bấm mục lục");
}

#[gpui::test]
fn the_lit_heading_follows_the_page(cx: &mut TestAppContext) {
    let b = Book::wide(Some(book()), cx);
    b.app.act(ToggleOutline, cx);
    b.pick("2. Kỳ vọng", cx);
    let open = ["1. Xác suất", "2. Kỳ vọng", "2.1 Có điều kiện", "Phụ lục"];
    assert_eq!(b.rows(cx), open, "chương đã đi qua tự gập lại");
    for _ in 0..12 {
        b.app.press("pagedown", cx);
    }
    assert_eq!(b.now(cx), Some(4), "trang {}", b.page(cx));

    // Mục cuối file không lên được mép trên, vẫn phải là mục đang tô
    b.pick("Phụ lục", cx);
    assert_eq!(b.now(cx), Some(5));
    b.app.press("pageup pageup", cx);
    assert_eq!(b.now(cx), Some(4));
}

#[gpui::test]
fn a_narrow_pane_floats_it_and_closes_after_a_pick(cx: &mut TestAppContext) {
    let b = Book::narrow(Some(book()), cx);
    let whole = b.width("pdf-pages", cx);
    b.app.act(ToggleOutline, cx);
    assert!(b.is_open(cx));
    assert_eq!(b.width("pdf-pages", cx), whole);
    b.pick("2. Kỳ vọng", cx);
    assert_eq!((b.is_open(cx), b.page(cx)), (false, 41));
    b.app.press("pagedown", cx);
    assert!(b.page(cx) >= 41);
}

#[gpui::test]
fn opening_a_note_beside_never_covers_the_page(cx: &mut TestAppContext) {
    let b = Book::wide(Some(book()), cx);
    b.app.act(ToggleOutline, cx);
    b.app.act(ToggleSplit, cx);
    assert!(!b.is_open(cx), "pane hẹp lại thì mục lục tạm ẩn");
    b.app.act(FocusLeftPane, cx);
    b.app.act(ToggleSplit, cx);
    assert!(b.is_open(cx), "pane rộng ra thì hiện lại");
    // Tự mở lúc pane hẹp thì mới nổi trên trang
    b.app.act(ToggleSplit, cx);
    b.app.act(ToggleOutline, cx);
    assert!(b.is_open(cx));
    b.app.act(ToggleOutline, cx);
    assert!(!b.is_open(cx));
}

#[gpui::test]
fn the_keyboard_walks_the_tree(cx: &mut TestAppContext) {
    let b = Book::wide(Some(book()), cx);
    b.app.press("ctrl-shift-o", cx);
    // Đứng ở chương đang đọc, gập nó, xuống chương 2, mở ra, vào mục con
    b.app.press("down left down right right", cx);
    let rows = ["1. Xác suất", "2. Kỳ vọng", "2.1 Có điều kiện", "Phụ lục"];
    assert_eq!(b.rows(cx), rows);
    b.app.press("enter", cx);
    assert_eq!(b.page(cx), 46);

    b.app.press("ctrl-shift-o", cx);
    assert!(!b.is_open(cx), "bấm lần nữa thì đóng");
    b.app.press("ctrl-shift-o escape", cx);
    assert!(!b.is_open(cx), "Esc cũng đóng");
    b.app.press("home", cx);
    assert_eq!(b.page(cx), 1, "bàn phím về trang sách");
}

#[gpui::test]
fn a_file_without_an_outline_says_what_to_do(cx: &mut TestAppContext) {
    let b = Book::wide(None, cx);
    let status = |status: DocStatus, cx: &mut TestAppContext| {
        let ItemId::Pdf(id) = TEXTBOOK else {
            unreachable!()
        };
        let project = ProjectId(1);
        let pdfs = b.app.service.project(project).expect("có").pdfs;
        let mut item = pdfs.iter().find(|p| p.id == id).expect("có").clone();
        item.status = status;
        b.app.service.send(AppEvent::Pdf { project, item });
        b.app.settle(cx);
    };
    status(DocStatus::Queued, cx);
    b.app.act(ToggleOutline, cx);
    assert!(b.says(s::OUTLINE_LOADING, cx));
    // Việc nền đọc xong thì mục lục tự hiện
    *b.source.outline.borrow_mut() = Some(Vec::new());
    status(DocStatus::Ready, cx);
    assert!(!b.says(s::OUTLINE_LOADING, cx) && b.says(s::NO_OUTLINE, cx));
}

#[gpui::test]
fn typing_a_page_number_shows_where_it_leads(cx: &mut TestAppContext) {
    let b = Book::wide(Some(book()), cx);
    press_button(&b.app, "page-number", cx);
    b.app.typed("46", cx);
    assert!(b.says("2.1 Có điều kiện", cx));
    b.app.press("enter", cx);
    assert_eq!(b.page(cx), 46);
    assert!(!b.has("page-hint", cx));
    b.app.act(GoBack, cx);
    assert_eq!(b.page(cx), 1);

    // Số trang không có thì nói rõ, Enter không làm gì, Esc trả bàn phím về trang
    b.app.press("ctrl-g", cx);
    for wrong in ["501", "0", "abc"] {
        b.app.press("ctrl-a", cx);
        b.app.typed(wrong, cx);
        assert!(b.says(&s::only_pages(500), cx), "{wrong}");
    }
    b.app.press("enter", cx);
    assert!(b.has("page-hint", cx));
    b.app.press("escape", cx);
    assert!(!b.has("page-hint", cx));
    b.app.press("end", cx);
    assert_eq!(b.page(cx), 500);
}

#[gpui::test]
fn commands_reach_the_pdf_from_anywhere(cx: &mut TestAppContext) {
    let b = Book::narrow(Some(book()), cx);
    b.app.on(cx, |window, _| window.activate_window());
    b.app.act(FocusRightPane, cx);
    b.app.act(GoToPage, cx);
    b.app.typed("12", cx);
    // Bấm sang chỗ khác thì ô nhập đóng, trang đứng yên
    b.app.act(FocusSidebar, cx);
    assert!(!b.has("page-hint", cx));
    assert_eq!(b.page(cx), 1);

    b.app.act(FocusLeftPane, cx);
    b.app.act(CommandPalette, cx);
    b.app.typed("mục lục", cx);
    b.app.press("enter", cx);
    assert!(b.is_open(cx));
}
