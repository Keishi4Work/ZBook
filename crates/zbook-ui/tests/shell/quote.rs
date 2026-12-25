//! Trích đoạn PDF vào ghi chú và bấm trích dẫn để về nguồn, với `PdfView` và `NoteView` thật trên nguồn giả.

use crate::harness::{DISTRIBUTIONS, EXPECTATION, SLIDES, TEXTBOOK};
use crate::note::{self, Writing};
use crate::pdf::{self, LINE, Pages, seen, sees, sweep};
use gpui::{Focusable, TestAppContext};
use gpui_kit::test::{ClickOptions, TestWindowExt};
use std::rc::Rc;
use zbook_core::anchor::{Anchor, TextPos, to_markdown};
use zbook_core::workspace::TabKind;
use zbook_core::{DocHash, DocId, PageIx};
use zbook_ui::actions;
use zbook_ui::strings as s;
use zbook_ui::views::note::SaveState;
use zbook_ui::views::pdf::PdfContent;
use zorite_editor::EditorEvent;

pub const NOTE: &str = "# Kỳ vọng\n\nmột\n\nhai";
pub const BLOCK: &str = "> Đoạn vừa trích.\n> [Giáo trình Xác suất, tr. 1](zbook://doc/0000000000000001?p=1&s=0&e=7&r=1)";

/// Giáo trình ở pane trái, ghi chú ở pane phải, bàn phím ở PDF.
pub fn reading(text: &str, cx: &mut TestAppContext) -> (Writing, Rc<Pages>) {
    let (fake, source) = (note::Fake::default(), pdf::Fake::default());
    fake.disk().file = text.to_owned();
    let content = Rc::new(PdfContent::new(Rc::new(source.clone())));
    let w = Writing::beside(content, fake, cx);
    w.app.act(actions::ContinueReading, cx);
    w.app.act(actions::FocusLeftPane, cx);
    w.app.press("home", cx);
    (w, source.0)
}

fn typing_in_note(w: &Writing, cx: &mut TestAppContext) -> bool {
    w.editor(cx, |e, window, cx| e.focus_handle(cx).is_focused(window))
}

fn follow(w: &Writing, url: &str, cx: &mut TestAppContext) {
    let url = url.to_owned();
    w.editor(cx, |_, _, cx| cx.emit(EditorEvent::OpenLink(url.into())));
    w.app.settle(cx);
}

/// `page` đếm từ 1; dòng thứ `line` của trang giả.
fn link(doc: i64, page: u32, line: usize) -> String {
    let start = line * (LINE.len() + 1);
    let end = start + LINE.len();
    format!("zbook://doc/{doc:016x}?p={page}&s={start}&e={end}&r=1")
}

#[gpui::test]
fn a_quote_goes_after_the_block_with_the_caret(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    let caret = NOTE.find("một").unwrap() + 1;
    w.put_caret(caret, cx);
    sweep(&w.app, 0, 7, cx);
    w.press_button("quote", cx);
    let quoted = format!("# Kỳ vọng\n\nmột\n\n{BLOCK}\n\n\n\nhai");
    assert_eq!(w.text(cx), quoted);
    assert_eq!(w.last_edit(), Some(quoted.clone()));
    // Bàn phím ở dòng trống dưới trích dẫn, viết tiếp được ngay
    assert!(typing_in_note(&w, cx));
    assert_eq!(w.caret(cx), quoted.len() - "\n\nhai".len());
    w.compose("nghĩ", cx);
    w.commit("nghĩa là ", cx);
    let written = format!("# Kỳ vọng\n\nmột\n\n{BLOCK}\n\nnghĩa là \n\nhai");
    assert_eq!(w.text(cx), written);
    assert_eq!(w.last_edit(), Some(written));
    // Undo lần lượt: chữ vừa gõ, rồi cả khối trích một lần
    while w.text(cx) != quoted {
        assert!(w.text(cx).contains(BLOCK), "mất trích dẫn trước chữ vừa gõ");
        w.app.press("ctrl-z", cx);
    }
    w.app.press("ctrl-z", cx);
    assert_eq!(w.text(cx), NOTE);
}

#[gpui::test]
fn a_held_key_quotes_once(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    sweep(&w.app, 0, 7, cx);
    w.app.press("ctrl-shift-e ctrl-shift-e ctrl-shift-e", cx);
    // Chưa đặt con trỏ trong ghi chú lần nào: vào cuối
    assert_eq!(w.text(cx), format!("{NOTE}\n\n{BLOCK}\n\n"));
    // Backspace ở dòng trống chỉ xóa dòng đó; kiểu Unikey gõ vào vẫn đúng
    for key in ["e", "backspace"] {
        w.app.on(cx, |window, cx| window.press(key, cx));
    }
    w.app.typed("ê", cx);
    assert_eq!(w.text(cx), format!("{NOTE}\n\n{BLOCK}\n\nê"));
}

#[gpui::test]
fn quoting_twice_keeps_the_order(cx: &mut TestAppContext) {
    let (w, _) = reading("", cx);
    for _ in 0..2 {
        w.app.act(actions::FocusLeftPane, cx);
        sweep(&w.app, 0, 7, cx);
        w.app.press("ctrl-shift-e", cx);
    }
    assert_eq!(w.text(cx), format!("{BLOCK}\n\n{BLOCK}\n\n"));
}

#[gpui::test]
fn without_a_note_beside_the_quote_goes_to_the_companion(cx: &mut TestAppContext) {
    let (w, _) = reading("", cx);
    w.app.act(actions::FocusRightPane, cx);
    w.app.act(actions::CloseTab, cx);
    while w.app.panes(cx).len() > 1 {
        w.app.act(actions::FocusRightPane, cx);
        w.app.act(actions::CloseTab, cx);
    }
    let before = w.app.panes(cx);
    w.app.press("home", cx);
    sweep(&w.app, 0, 7, cx);
    w.app.press("ctrl-shift-e", cx);
    assert_eq!(*w.app.service.appended.borrow(), [BLOCK]);
    assert_eq!(w.app.panes(cx), before, "không rời trang đang đọc");
    let (said, button) = w.app.toast(cx).expect("phải báo đã trích vào đâu");
    assert_eq!(said, "Đã trích vào Ghi chú Giáo trình Xác suất");
    assert_eq!(button.as_deref(), Some(s::HINT_OPEN));
}

#[gpui::test]
fn a_companion_open_behind_gets_the_quote_at_its_end(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    let TabKind::Pdf(doc) = TabKind::from(TEXTBOOK) else {
        unreachable!()
    };
    w.app.act(actions::OpenCompanion(doc), cx);
    w.put_caret(3, cx);
    // Ghi chú kèm vẫn mở, nhưng tab đang hiện ở pane đó là PDF khác
    w.app.act(
        actions::OpenItem {
            item: SLIDES,
            place: actions::Place::Focused,
            keep: true,
        },
        cx,
    );
    w.app.act(actions::FocusLeftPane, cx);
    w.app.service.companion_open.set(true);
    sweep(&w.app, 0, 7, cx);
    w.app.press("ctrl-shift-e", cx);
    assert_eq!(w.text(cx), format!("{NOTE}\n\n{BLOCK}\n\n"));
    assert_eq!(w.caret(cx), 3);
    assert!(!typing_in_note(&w, cx));
    assert!(w.app.service.appended.borrow().is_empty());
    let (said, _) = w.app.toast(cx).expect("phải báo");
    assert_eq!(said, "Đã trích vào Ghi chú Giáo trình Xác suất");
}

#[gpui::test]
fn a_note_waiting_for_a_choice_refuses_the_quote(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    w.fake.turn(SaveState::Conflict);
    w.wait(5_000, cx);
    w.app.act(actions::FocusLeftPane, cx);
    sweep(&w.app, 0, 7, cx);
    w.app.press("ctrl-shift-e", cx);
    let (said, _) = w.app.toast(cx).expect("không được im lặng bỏ đoạn trích");
    assert_eq!(said, s::failed(s::QUOTE_REFUSED));
    assert_eq!(w.text(cx), NOTE);
}

#[gpui::test]
fn a_failed_quote_is_reported(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    sweep(&w.app, 0, 7, cx);
    w.app.service.fail_next("ổ đĩa đầy");
    w.app.press("ctrl-shift-e", cx);
    let (said, _) = w.app.toast(cx).expect("phải báo lỗi");
    assert!(said.contains("ổ đĩa đầy"), "{said}");
    assert_eq!(w.text(cx), NOTE);
}

#[gpui::test]
fn a_link_leads_back_to_the_passage(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    w.app.act(actions::FocusRightPane, cx);
    let (page, line) = (200, 6);
    follow(&w, &link(1, page, line), cx);
    let at = line * (LINE.len() + 1);
    assert!(sees(&w.app, page - 1, at, cx), "{:?}", seen(&w.app, cx));
    assert_eq!(w.app.focused(cx), 0);
    // Quay lại về đúng chỗ đang đọc
    w.app.press("alt-left", cx);
    assert_eq!(seen(&w.app, cx)[0].0, 0, "{:?}", seen(&w.app, cx));
    // Đoạn đang nhìn thấy thì trang đứng yên
    let still = seen(&w.app, cx);
    follow(&w, &link(1, 1, 1), cx);
    assert_eq!(seen(&w.app, cx), still);
}

#[gpui::test]
fn the_passage_is_found_once_its_page_has_text(cx: &mut TestAppContext) {
    let (w, source) = reading(NOTE, cx);
    source.unread_from.set(Some(100));
    follow(&w, &link(1, 200, 9), cx);
    assert!(sees(&w.app, 199, 0, cx), "chưa có chữ thì tới đầu trang");
    source.unread_from.set(None);
    w.app.service.recognize(DocId(1), 500, &[]);
    w.app.settle(cx);
    assert!(sees(&w.app, 199, 9 * (LINE.len() + 1), cx));
}

#[gpui::test]
fn a_link_opens_a_second_pane_beside_the_note(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    // Chỉ còn ghi chú
    w.app.act(actions::FocusLeftPane, cx);
    while w.app.panes(cx).len() > 1 {
        w.app.act(actions::FocusLeftPane, cx);
        w.app.act(actions::CloseTab, cx);
    }
    assert!(w.app.panes(cx)[0].contains("Kỳ vọng có điều kiện"));
    follow(&w, &link(2, 3, 0), cx);
    let panes = w.app.panes(cx);
    assert_eq!(panes.len(), 2, "{panes:?}");
    assert!(panes[0].contains("Kỳ vọng có điều kiện"), "{panes:?}");
    assert_eq!(w.app.focused(cx), 1);
}

#[gpui::test]
fn links_that_lead_nowhere_are_explained(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    let before = w.app.panes(cx);
    for (url, why) in [
        (link(999, 3, 0), s::QUOTE_NO_SOURCE.to_owned()),
        ("zbook://doc/hỏng?p=1".into(), s::failed(s::BAD_LINK)),
    ] {
        follow(&w, &url, cx);
        let (said, action) = w.app.toast(cx).expect("phải nói lý do");
        // PDF không có trong project: thêm lại được ngay từ đây
        assert_eq!(action.is_some(), said == s::QUOTE_NO_SOURCE);
        assert_eq!(said, why);
        assert_eq!(w.app.panes(cx), before);
    }
    // Liên kết tới cả trang thì mở trang, không có đoạn nào để báo là mất
    w.app.service.quote_lost.set(true);
    follow(&w, "zbook://doc/0000000000000001?p=90", cx);
    assert_eq!(seen(&w.app, cx)[0].0, 89);
    let toast = w.app.toast(cx).map(|(said, _)| said);
    assert_ne!(toast.as_deref(), Some(s::QUOTE_MOVED));
    // Chữ của PDF đã khác: vẫn tới đúng trang
    w.app.service.quote_lost.set(true);
    follow(&w, &link(1, 120, 4), cx);
    assert_eq!(seen(&w.app, cx)[0].0, 119);
    let (said, _) = w.app.toast(cx).expect("phải nói rõ");
    assert_eq!(said, s::QUOTE_MOVED);
}

#[gpui::test]
fn the_shown_note_wins_over_the_companion(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    // Hai tab ghi chú ở pane phải: khối trích vào tab đang hiện
    w.app.act(actions::FocusRightPane, cx);
    let open = |item| actions::OpenItem {
        item,
        place: actions::Place::Focused,
        keep: true,
    };
    w.app.act(open(DISTRIBUTIONS), cx);
    w.app.act(actions::FocusLeftPane, cx);
    sweep(&w.app, 0, 7, cx);
    w.app.press("ctrl-shift-e", cx);
    assert!(w.text(cx).contains(BLOCK), "{}", w.text(cx));
    w.app.act(open(EXPECTATION), cx);
    assert!(w.app.service.appended.borrow().is_empty());
}

/// Như bấm Trích, nhưng không đụng tới bàn phím: câu trả lời tới lúc người dùng đã sang ghi chú.
fn quote_late(w: &Writing, page: u32, cx: &mut TestAppContext) {
    let at = |ch| TextPos {
        page: PageIx(page - 1),
        ch,
    };
    let quote = actions::QuotePassage {
        doc: DocId(1),
        span: (at(0), at(7)),
        said: String::new(),
    };
    w.app.act(quote, cx);
}

#[gpui::test]
fn a_quote_waits_for_the_word_being_composed(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    w.app.act(actions::FocusRightPane, cx);
    w.put_caret(NOTE.find("một").unwrap() + "một".len(), cx);
    w.commit(" ", cx);
    w.compose("việ", cx);
    quote_late(&w, 1, cx);
    quote_late(&w, 2, cx);
    assert!(!w.text(cx).contains(BLOCK));
    // Bộ gõ không biết gì về đoạn trích: nó gửi lại cả từ, rồi gõ tiếp
    w.compose("việt", cx);
    w.commit("việt ", cx);
    w.compose("na", cx);
    w.commit("nam", cx);
    let second = BLOCK.replace("tr. 1", "tr. 2").replace("p=1", "p=2");
    let want = format!("# Kỳ vọng\n\nmột việt nam\n\n{BLOCK}\n\n{second}\n\n\n\nhai");
    assert_eq!(w.text(cx), want);
    assert_eq!(w.last_edit(), Some(want));
}

#[gpui::test]
fn a_quote_refused_after_waiting_is_reported(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    w.app.act(actions::FocusRightPane, cx);
    w.put_caret(NOTE.len(), cx);
    w.compose("a", cx);
    quote_late(&w, 1, cx);
    w.fake.turn(SaveState::Conflict);
    w.app.settle(cx);
    w.commit("a", cx);
    let (said, _) = w.app.toast(cx).expect("không được im lặng bỏ đoạn trích");
    assert_eq!(said, s::failed(s::QUOTE_REFUSED));
    assert_eq!(w.text(cx), format!("{NOTE}a"));
}

/// Unikey trên Windows gửi Backspace giữa từ: con trỏ không được chạy sang dòng khác.
#[gpui::test]
fn a_late_quote_leaves_the_line_being_written_alone(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    w.app.act(actions::FocusRightPane, cx);
    w.put_caret(NOTE.find("một").unwrap() + "một".len(), cx);
    for ch in [" ", "v", "i", "ê", "t"] {
        w.app.typed(ch, cx);
    }
    quote_late(&w, 1, cx);
    for _ in 0..2 {
        w.app.on(cx, |window, cx| window.press("backspace", cx));
    }
    w.app.typed("ệt", cx);
    let want = format!("# Kỳ vọng\n\nmột việt\n\n{BLOCK}\n\n\n\nhai");
    assert_eq!(w.text(cx), want);
}

/// Chưa từng đặt con trỏ thì chèn cuối ghi chú, kể cả lần thứ hai.
#[gpui::test]
fn a_quote_behind_does_not_count_as_placing_the_caret(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    let doc = DocId(1);
    w.app.act(actions::OpenCompanion(doc), cx);
    let slides = actions::OpenItem {
        item: SLIDES,
        place: actions::Place::Focused,
        keep: true,
    };
    w.app.act(slides, cx);
    w.app.act(actions::FocusLeftPane, cx);
    w.app.service.companion_open.set(true);
    sweep(&w.app, 0, 7, cx);
    w.app.press("ctrl-shift-e", cx);
    w.app.act(actions::OpenCompanion(doc), cx);
    w.app.act(actions::FocusLeftPane, cx);
    w.app.press("home", cx);
    sweep(&w.app, 0, 7, cx);
    w.app.press("ctrl-shift-e", cx);
    assert_eq!(w.text(cx), format!("{NOTE}\n\n{BLOCK}\n\n{BLOCK}\n\n"));
}

#[gpui::test]
fn a_conflict_not_asked_yet_refuses_too(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    w.app.act(actions::FocusRightPane, cx);
    w.put_caret(NOTE.len(), cx);
    w.app.typed("a", cx);
    w.fake.turn(SaveState::Conflict);
    quote_late(&w, 1, cx);
    assert_eq!(w.text(cx), format!("{NOTE}a"));
    let (said, _) = w.app.toast(cx).expect("phải nói rõ");
    assert_eq!(said, s::failed(s::QUOTE_REFUSED));
}

#[gpui::test]
fn closing_a_note_still_loading_keeps_its_quote(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    w.fake.disk().open_ms = 5_000;
    w.app.act(actions::FocusRightPane, cx);
    let other = actions::OpenItem {
        item: DISTRIBUTIONS,
        place: actions::Place::Focused,
        keep: true,
    };
    w.app.act(other, cx);
    quote_late(&w, 1, cx);
    assert_eq!(w.last_edit(), None, "file chưa đọc xong");
    w.app.act(actions::FocusRightPane, cx);
    w.app.act(actions::CloseTab, cx);
    w.wait(6_000, cx);
    assert_eq!(w.last_edit(), Some(format!("{NOTE}\n\n{BLOCK}\n\n")));
}

/// Bấm chuột thật vào nhãn, kể cả khi tên PDF có ngoặc vuông.
#[gpui::test]
fn clicking_the_source_line_opens_its_page(cx: &mut TestAppContext) {
    for title in ["Giáo trình", "Giáo trình [2023]"] {
        let at = |ch| TextPos {
            page: PageIx(199),
            ch,
        };
        let mut hash = [0; 32];
        hash[7] = 1;
        let anchor = Anchor {
            doc: DocHash(hash),
            start: at(0),
            end: at(7),
            text_rev: 1,
            quote: "Đoạn vừa trích.".into(),
            before: String::new(),
            after: String::new(),
        };
        let text = format!("mở đầu\n\n{}\n\ncuối", to_markdown(&anchor, title));
        let (w, _) = reading(&text, cx);
        w.app.act(actions::FocusRightPane, cx);
        w.put_caret(0, cx);
        let label = text.find("trình").unwrap();
        let bounds = w.editor(cx, |e, _, _| e.bounds_for_offset(label)).unwrap();
        w.app.click(bounds.center(), ClickOptions::default(), cx);
        assert_eq!(seen(&w.app, cx)[0].0, 199, "{title}");
    }
}
