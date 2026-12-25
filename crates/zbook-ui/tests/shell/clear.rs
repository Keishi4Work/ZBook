//! Hộp "Xóa dữ liệu của sách": chọn từng phần, và màn hình đổi theo ngay.

use crate::ai::{Ai, first_turn, reading};
use crate::harness::*;
use crate::pdf::{self, press_button, sweep};
use gpui::{ElementId, TestAppContext, px};
use gpui_kit::test::TestWindowExt;
use std::time::Duration;
use zbook_core::{DocId, NoteId, ProjectId};
use zbook_ui::actions::*;
use zbook_ui::fake::MemoryLibrary;
use zbook_ui::model::library::Group;
use zbook_ui::strings as s;
use zbook_ui::views::shell::PopupKind;

const BOOK: DocId = DocId(1);

fn has(app: &Zbook, id: impl Into<ElementId>, cx: &mut TestAppContext) -> bool {
    let id = id.into();
    app.on(cx, |window, _| window.try_find(id).is_some())
}

fn dialog(app: &Zbook, cx: &mut TestAppContext) -> bool {
    app.on(cx, |_, cx| {
        app.shell.read(cx).popup_kind() == Some(PopupKind::Dialog)
    })
}

fn pick(app: &Zbook, id: &'static str, cx: &mut TestAppContext) {
    press_button(app, (id, 0usize), cx);
}

fn clears(app: &Zbook) -> usize {
    let calls = app.service.calls();
    calls.iter().filter(|c| *c == "clear_book").count()
}

#[gpui::test]
fn nothing_goes_without_a_choice(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.act(ClearBook(BOOK), cx);
    assert!(dialog(&app, cx));
    // Bàn phím ở nút Hủy
    app.press("enter", cx);
    assert!(!dialog(&app, cx));
    app.act(ClearBook(BOOK), cx);
    pick(&app, "clear-all", cx);
    app.press("escape", cx);
    assert!(!dialog(&app, cx));
    // Mở lại thì không nhớ lựa chọn cũ
    app.act(ClearBook(BOOK), cx);
    press_button(&app, "clear", cx);
    assert!(dialog(&app, cx));
    assert_eq!(clears(&app), 0);
}

#[gpui::test]
fn everything_about_a_book_goes_at_once(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.act(ClearBook(BOOK), cx);
    pick(&app, "clear-all", cx);
    press_button(&app, "clear", cx);
    assert!(!dialog(&app, cx));
    assert_eq!(
        app.rows(Group::Note, cx),
        ["Các phân phối hay gặp", "Câu hỏi chưa rõ"]
    );
    // Tab của ghi chú vừa xóa đóng lại, sách vẫn mở
    let panes = app.panes(cx);
    assert!(panes.iter().all(|p| !p.contains("Kỳ vọng")), "{panes:?}");
    assert!(panes[0].contains("Giáo trình"), "{panes:?}");
    let pdf = &app.service.project(ProjectId(1)).unwrap().pdfs[0];
    assert!(pdf.read.is_empty() && pdf.last_page.is_none());
    let (read, expressed) = app.on(cx, |_, cx| {
        let library = app.shell.read(cx).models.library.read(cx);
        let expressed = library.current.as_ref().unwrap().expressed;
        (library.pdf(BOOK).unwrap().read.len(), expressed)
    });
    assert_eq!((read, expressed), (0, 0));
    let (text, undo) = app.toast(cx).unwrap();
    assert_eq!(text, s::cleared("Giáo trình Xác suất"));
    assert_eq!(undo, None);
    // Bàn phím còn ở trong app
    app.press("ctrl-p", cx);
    assert!(app.on(cx, |_, cx| app.shell.read(cx).popup_kind()) == Some(PopupKind::QuickOpen));
    app.press("escape", cx);
    // Không còn gì để chọn
    app.act(ClearBook(BOOK), cx);
    pick(&app, "clear-all", cx);
    press_button(&app, "clear", cx);
    assert!(dialog(&app, cx));
    assert_eq!(clears(&app), 1);
}

#[gpui::test]
fn one_note_can_stay_and_a_failure_is_told(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.service.untrashable.set(Some(NoteId(1)));
    app.act(ClearBook(BOOK), cx);
    pick(&app, "clear-notes", cx);
    press_button(&app, ("clear-note", 1usize), cx);
    press_button(&app, "clear", cx);
    assert_eq!(app.rows(Group::Note, cx).len(), 4);
    let (text, _) = app.toast(cx).unwrap();
    assert_eq!(
        text,
        s::clear_missed(&["Kỳ vọng có điều kiện".into()], false)
    );
    // Chưa đụng tới phần không chọn
    let pdf = &app.service.project(ProjectId(1)).unwrap().pdfs[0];
    assert!(!pdf.read.is_empty());

    app.service.fail_next("Ổ đĩa đầy");
    app.act(ClearBook(BOOK), cx);
    pick(&app, "clear-progress", cx);
    press_button(&app, "clear", cx);
    assert!(app.toast(cx).unwrap().0.contains("Ổ đĩa đầy"));
    let read = app.on(cx, |_, cx| {
        let library = app.shell.read(cx).models.library.read(cx);
        library.pdf(BOOK).unwrap().read.len()
    });
    assert!(read > 0);
}

#[gpui::test]
fn marks_and_cards_leave_the_page(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    let app = r.app();
    sweep(app, 2, 7, cx);
    press_button(app, "stuck", cx);
    sweep(app, 0, 7, cx);
    press_button(app, "ask", cx);
    press_button(app, "fold", cx);
    assert!(has(app, ("stuck-mark", 0usize), cx) && has(app, ("card-dot", 0usize), cx));

    // Chỉ dữ liệu AI: cờ vướng còn nguyên
    app.act(ClearShownBook, cx);
    pick(app, "clear-ai", cx);
    press_button(app, "clear", cx);
    assert!(!has(app, ("card-dot", 0usize), cx));
    assert!(has(app, ("stuck-mark", 0usize), cx));

    app.act(ClearShownBook, cx);
    pick(app, "clear-marks", cx);
    press_button(app, "clear", cx);
    assert!(!has(app, ("stuck-mark", 0usize), cx));
}

/// Câu hỏi đang gõ dở không phải dữ liệu cũ.
#[gpui::test]
fn a_question_being_typed_is_kept(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    let app = r.app();
    app.press("ctrl-j", cx);
    app.typed("Vì sao", cx);
    app.act(ClearShownBook, cx);
    pick(app, "clear-ai", cx);
    press_button(app, "clear", cx);
    let left = r.card(cx, |card| card.question().cloned()).flatten();
    let left = left.map(|q| app.on(cx, |_, cx| q.read(cx).value().to_string()));
    assert_eq!(left.as_deref(), Some("Vì sao"));
}

/// `Ctrl+Z` sau khi xóa hết không được trả lại highlight đã xóa trước đó.
#[gpui::test]
fn undo_does_not_bring_back_a_cleared_highlight(cx: &mut TestAppContext) {
    let (app, source) = pdf::open(cx);
    for line in [2, 4] {
        sweep(&app, line, 7, cx);
        press_button(&app, "highlight", cx);
    }
    let inside = pdf::on_first_page(&app, 0.2, 0.28, cx);
    app.click(inside, Default::default(), cx);
    press_button(&app, "remove-highlight", cx);
    assert_eq!(source.marks.borrow().len(), 1);
    app.act(ClearShownBook, cx);
    pick(&app, "clear-marks", cx);
    source.marks.borrow_mut().clear();
    press_button(&app, "clear", cx);
    app.press("ctrl-z", cx);
    assert!(source.marks.borrow().is_empty());
}

/// Sách đang mở mà chưa ai cuộn: đồng hồ đọc không được ghi lại chỗ vừa xóa. Sang trang khác thì lại nhớ.
#[gpui::test]
fn the_reading_place_stays_forgotten(cx: &mut TestAppContext) {
    let (app, _) = pdf::open(cx);
    let place = |cx: &mut TestAppContext| {
        for _ in 0..4 {
            cx.executor().advance_clock(Duration::from_secs(1));
            app.settle(cx);
        }
        let pdf = &app.service.project(ProjectId(1)).unwrap().pdfs[0];
        (pdf.last_page, pdf.read.len())
    };
    app.press("pagedown pagedown pagedown pagedown", cx);
    assert!(place(cx).0.is_some());
    app.act(ClearBook(BOOK), cx);
    pick(&app, "clear-all", cx);
    press_button(&app, "clear", cx);
    // Ghi chú bên phải đóng theo nên pane PDF rộng ra
    assert_eq!(app.panes(cx).len(), 1);
    assert_eq!(place(cx), (None, 0));
    app.act(FocusLeftPane, cx);
    app.press("pagedown pagedown pagedown pagedown", cx);
    assert!(place(cx).0.is_some());
}

/// Cửa sổ thấp nhất và nhiều ghi chú: phần chọn cuộn, nút xóa vẫn bấm được.
#[gpui::test]
fn the_buttons_stay_in_a_low_window(cx: &mut TestAppContext) {
    let app = Zbook::with(MemoryLibrary::sample(), (960.0, 600.0), cx);
    app.service.many_notes(30);
    app.act(ClearBook(BOOK), cx);
    let button = app.on(cx, |window, _| window.find("clear").bounds());
    assert!(button.bottom() < px(600.0), "{button:?}");
    pick(&app, "clear-all", cx);
    press_button(&app, "clear", cx);
    assert!(!dialog(&app, cx));
    assert_eq!(clears(&app), 1);
}
