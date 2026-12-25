//! Dấu ở lề PDF tại chỗ đã trích, và bấm dấu để tới đúng khối trích trong ghi chú (NOTE-06).

use crate::harness::{DISTRIBUTIONS, EXPECTATION, TEXTBOOK};
use crate::note::{self, Writing};
use crate::pdf::{self, LINE, Pages, sweep};
use gpui::{Bounds, Pixels, TestAppContext};
use gpui_kit::test::TestWindowExt;
use std::rc::Rc;
use zbook_core::anchor::{LinkTarget, TextPos};
use zbook_core::{NoteId, PageIx, ProjectId};
use zbook_ui::actions;
use zbook_ui::model::search::QuotePlace;
use zbook_ui::service::{AppEvent, ItemId};
use zbook_ui::views::pdf::{PdfContent, QuoteMark};

/// Đoạn trích là dòng thứ `line` của trang đầu, bắt đầu từ chữ thứ `from`.
fn target(line: usize, from: usize) -> LinkTarget {
    let start = line * (LINE.len() + 1);
    let at = |ch: usize| TextPos {
        page: PageIx(0),
        ch: ch as u32,
    };
    LinkTarget {
        doc_prefix: [0, 0, 0, 0, 0, 0, 0, 1],
        start: at(start + from),
        end: at(start + LINE.len()),
        text_rev: 1,
    }
}

fn quote(link: LinkTarget) -> String {
    let (s, e) = (link.start.ch, link.end.ch);
    format!("> {LINE}\n> [Giáo trình, tr. 1](zbook://doc/0000000000000001?p=1&s={s}&e={e}&r=1)")
}

fn mark(note: ItemId, link: LinkTarget, line: u32) -> QuoteMark {
    let ItemId::Note(note) = note else {
        unreachable!()
    };
    QuoteMark {
        note,
        quote: QuotePlace { link, line },
        start: link.start,
        end: link.end,
    }
}

/// Giáo trình ở pane trái, ghi chú `text` ở pane phải, bàn phím ở PDF.
fn reading(text: &str, marks: Vec<QuoteMark>, cx: &mut TestAppContext) -> (Writing, Rc<Pages>) {
    let (fake, source) = (note::Fake::default(), pdf::Fake::default());
    fake.disk().file = text.to_owned();
    source.0.quotes.replace(marks);
    let content = Rc::new(PdfContent::new(Rc::new(source.clone())));
    let w = Writing::beside(content, fake, cx);
    w.app.act(actions::ContinueReading, cx);
    w.app.act(actions::FocusLeftPane, cx);
    w.app.press("home", cx);
    (w, source.0)
}

/// Dấu thứ `at` đang hiện ở lề.
fn spot(w: &Writing, at: usize, cx: &mut TestAppContext) -> Option<Bounds<Pixels>> {
    w.app.on(cx, |window, _| {
        window.try_find(("quote-mark", at)).map(|m| m.bounds())
    })
}

/// Chỗ `at` của ghi chú nằm trong vùng nhìn của pane `pane`.
fn sees(w: &Writing, pane: usize, at: usize, cx: &mut TestAppContext) -> bool {
    let row = w.editor(cx, |e, _, _| e.bounds_for_offset(at));
    let pane = w.app.pane(pane, cx);
    row.is_some_and(|r| r.top() >= pane.top() && r.bottom() <= pane.bottom())
}

/// Đoạn bắt đầu ngay chỗ xuống dòng cuối trang, còn chữ thì ở trang sau.
#[gpui::test]
fn a_quote_over_a_page_break_has_a_mark(cx: &mut TestAppContext) {
    let page = 10 * (LINE.len() + 1);
    let mut link = target(0, 0);
    link.start.ch = page as u32 - 1;
    link.end = TextPos {
        page: PageIx(1),
        ch: LINE.len() as u32,
    };
    let (w, _) = reading("", vec![mark(EXPECTATION, link, 1)], cx);
    let mut seen = 0;
    for _ in 0..24 {
        seen += usize::from(spot(&w, 0, cx).is_some());
        w.app.press("down", cx);
        w.wait(300, cx);
    }
    assert!(seen > 0, "không có dấu nào ở cả hai trang");
}

/// `Tab` sau khi bôi đen vào thanh, không dừng ở các dấu trên lề (docs/ui/pdf.md mục 8).
#[gpui::test]
fn tab_goes_to_the_selection_bar_first(cx: &mut TestAppContext) {
    let (w, source) = reading("", vec![mark(EXPECTATION, target(3, 0), 1)], cx);
    sweep(&w.app, 0, 7, cx);
    assert!(spot(&w, 0, cx).is_some());
    w.app.press("tab", cx);
    w.app.press("enter", cx);
    assert_eq!((w.app.focused(cx), source.painted()), (0, 1));
}

/// Kho vừa lưu xong một ghi chú.
fn saved(w: &Writing, cx: &mut TestAppContext) {
    let item = w.app.on(cx, |_, cx| {
        let library = w.app.shell.read(cx).models.library.read(cx);
        library.note(NoteId(1)).cloned().expect("ghi chú mẫu")
    });
    let project = ProjectId(1);
    w.app.service.send(AppEvent::Note { project, item });
    w.app.settle(cx);
}

#[gpui::test]
fn a_mark_leads_to_its_quote(cx: &mut TestAppContext) {
    let filler = "một dòng ghi chú\n\n".repeat(80);
    let (first, second) = (target(2, 0), target(6, 5));
    let text = format!(
        "{filler}{}\n\n{filler}{}\n\nhết",
        quote(first),
        quote(second)
    );
    let marks = vec![
        mark(EXPECTATION, first, 161),
        mark(EXPECTATION, second, 324),
    ];
    let (w, _) = reading(&text, marks, cx);
    let (one, two) = (spot(&w, 0, cx).unwrap(), spot(&w, 1, cx).unwrap());
    assert_eq!(spot(&w, 2, cx), None);
    // Ở lề trái, ngang dòng đầu, kể cả khi đoạn bắt đầu giữa dòng
    assert_eq!(one.left(), two.left());
    let page = w.app.pane(0, cx);
    let margin = page.left() + page.size.width * 0.15;
    assert!(one.right() < margin && one.top() < two.top(), "{one:?}");

    for (at, link) in [(1usize, second), (0, first)] {
        w.press_button(("quote-mark", at), cx);
        let block = text.find(&quote(link)).unwrap();
        assert!(sees(&w, 1, block, cx), "dấu {at}");
        assert_eq!(w.app.focused(cx), 1);
        w.app.act(actions::FocusLeftPane, cx);
    }
    assert_eq!(w.text(cx), text);
    assert_eq!(w.last_edit(), None, "chỉ xem, không sửa ghi chú");
}

#[gpui::test]
fn a_quote_in_sight_does_not_move(cx: &mut TestAppContext) {
    let filler = "một dòng ghi chú\n\n".repeat(80);
    let link = target(1, 0);
    let text = format!("# Kỳ vọng\n\nmột\n\nhai\n\n{}\n\n{filler}", quote(link));
    let (w, _) = reading(&text, vec![mark(EXPECTATION, link, 6)], cx);
    let top = |cx: &mut TestAppContext| w.editor(cx, |e, _, _| e.bounds_for_offset(0));
    let before = top(cx);
    w.press_button(("quote-mark", 0usize), cx);
    assert_eq!(top(cx), before);
    // Sáng hết giờ thì thôi vẽ lại
    w.wait(2_000, cx);
    assert_eq!(top(cx), before);
}

#[gpui::test]
fn quotes_on_one_line_share_a_mark(cx: &mut TestAppContext) {
    let (whole, part) = (target(3, 0), target(3, 8));
    let text = format!("{}\n\n{}", quote(whole), quote(part));
    let marks = vec![
        mark(EXPECTATION, whole, 1),
        mark(EXPECTATION, part, 4),
        mark(DISTRIBUTIONS, part, 0),
    ];
    let (w, _) = reading(&text, marks, cx);
    assert!(spot(&w, 0, cx).is_some() && spot(&w, 1, cx).is_none());
    w.press_button(("quote-mark", 0usize), cx);
    let items: Vec<_> = (0..4usize).filter(|i| w.shows(("menu", *i), cx)).collect();
    assert_eq!(items, [0, 1, 2]);
    w.press_button(("menu", 2usize), cx);
    let panes = w.app.panes(cx);
    assert!(panes[1].contains("*Các phân phối"), "{panes:?}");
}

#[gpui::test]
fn a_note_behind_the_pdf_moves_beside_it(cx: &mut TestAppContext) {
    let link = target(0, 0);
    let marks = vec![mark(EXPECTATION, link, 1)];
    let (w, _) = reading(&quote(link), marks, cx);
    // Dồn cả hai vào một pane, ghi chú nằm sau
    let tab = w.app.on(cx, |_, cx| {
        let layout = w.app.shell.read(cx).models.layout.clone();
        layout.update(cx, |layout, cx| {
            let (_, tab) = layout.locate(EXPECTATION).unwrap();
            layout.move_tab(
                tab.id,
                zbook_core::workspace::Target::Pane { index: 0, at: None },
                cx,
            );
            tab.id
        })
    });
    w.app.settle(cx);
    let (pdf, open) = (TEXTBOOK, actions::Place::Focused);
    let back = actions::OpenItem {
        item: pdf,
        place: open,
        keep: true,
    };
    w.app.act(back, cx);
    w.wait(1_000, cx);
    assert_eq!(w.app.panes(cx).len(), 1, "{:?} {tab:?}", w.app.panes(cx));
    w.app.press("home", cx);
    w.press_button(("quote-mark", 0usize), cx);
    w.wait(1_000, cx);
    let panes = w.app.panes(cx);
    assert_eq!(panes.len(), 2, "{panes:?}");
    assert!(panes[0].contains("*Giáo trình Xác suất"), "{panes:?}");
    assert!(panes[1].contains("*Kỳ vọng có điều kiện"), "{panes:?}");
}

#[gpui::test]
fn marks_follow_the_notes(cx: &mut TestAppContext) {
    let link = target(4, 0);
    let (w, source) = reading("", Vec::new(), cx);
    assert_eq!(spot(&w, 0, cx), None);
    source.quotes.replace(vec![
        mark(EXPECTATION, link, 1),
        // Ghi chú của project khác
        mark(ItemId::Note(NoteId(99)), target(7, 0), 1),
    ]);
    saved(&w, cx);
    assert!(spot(&w, 0, cx).is_some() && spot(&w, 1, cx).is_none());
    source.quotes.replace(Vec::new());
    saved(&w, cx);
    assert_eq!(spot(&w, 0, cx), None);
    // Ghi chú vừa tạo: tin đã lưu tới trước khi hàng của nó có trong danh sách
    source
        .quotes
        .replace(vec![mark(ItemId::Note(NoteId(99)), link, 1)]);
    w.app.on(cx, |_, cx| {
        let library = w.app.shell.read(cx).models.library.clone();
        library.update(cx, |library, cx| {
            let mut item = library.note(NoteId(1)).cloned().unwrap();
            item.id = NoteId(99);
            let project = ProjectId(1);
            library.apply(AppEvent::Note {
                project,
                item: item.clone(),
            });
            library.current.as_mut().unwrap().notes.push(item);
            cx.notify();
        })
    });
    w.app.settle(cx);
    assert!(spot(&w, 0, cx).is_some());
}
