//! Kiểm tra ý hiểu ngay dưới đoạn vừa viết trong ghi chú: khối nằm trong chỗ trình soạn chừa ra, chữ của ghi chú
//! không đổi.

use crate::ai::{Ai, BOTH, COVERED, FIXED, LINK, POINTS, Reading, SAID, TWO, reading_beside};
use crate::quote::BLOCK;
use gpui::{
    Focusable, InputEvent, MouseButton, Pixels, ScrollDelta, ScrollEvent, TestAppContext, point, px,
};
use gpui_kit::test::{ClickOptions, TestEventExt, TestWindowExt};
use zbook_ai::backend::Op;
use zbook_ui::actions;
use zbook_ui::ai::AiState;
use zbook_ui::strings as s;
use zbook_ui::views::note::SaveState;

const WRONG: &str = "con số cố định";
const STILL: &str = r#"{"h1":{"source":"s2","why":"Vẫn khác","status":"trai","wrong_phrase":""}}"#;
const ONE_OFF: &str = "Có 1 chỗ chưa khớp với tài liệu.";

fn note() -> String {
    format!("# Kỳ vọng\n\n{BLOCK}\n\n{SAID}\n\nhai\n\nba")
}

fn replies() -> Vec<(Op, &'static str)> {
    vec![
        (Op::KeyPoints, POINTS),
        (Op::CheckClaims, TWO),
        (Op::CheckCoverage, COVERED),
        (Op::CheckClaims, FIXED),
        (Op::CheckClaims, BOTH),
        (Op::CheckCoverage, COVERED),
        (Op::LinkQuestion, LINK),
    ]
}

/// Con trỏ ở cuối đoạn tự viết dưới trích dẫn, bàn phím trong ghi chú.
fn writing(replies: Vec<(Op, &'static str)>, cx: &mut TestAppContext) -> Reading {
    let r = reading_beside(&note(), Ai::new(replies), cx);
    r.app().act(actions::FocusRightPane, cx);
    r.w.put_caret(end_of(&note(), SAID), cx);
    r
}

fn end_of(text: &str, part: &str) -> usize {
    text.find(part).expect("có trong ghi chú") + part.len()
}

fn top_of(r: &Reading, part: &str, cx: &mut TestAppContext) -> Pixels {
    let part = part.to_owned();
    r.w.editor(cx, |e, _, _| {
        let at = e.text().find(&part).expect("có trong ghi chú");
        e.offset_screen_top(at).expect("đã vẽ")
    })
}

/// Chữ đang bị gạch chân.
fn marked(r: &Reading, cx: &mut TestAppContext) -> Vec<String> {
    r.w.editor(cx, |e, _, _| {
        let marks = e.diagnostics().iter();
        marks
            .map(|d| e.text()[d.range.clone()].to_owned())
            .collect()
    })
}

/// Khối nằm gọn giữa đoạn văn và đoạn kế tiếp.
fn assert_in_place(r: &Reading, words: &str, next: &str, cx: &mut TestAppContext) {
    let block = r.card_bounds(cx);
    let (above, below) = (top_of(r, words, cx), top_of(r, next, cx));
    assert!(block.size.height > px(60.0), "{block:?}");
    assert!(above < block.top(), "{above:?} {block:?}");
    assert!(block.bottom() <= below, "{block:?} {below:?}");
}

#[gpui::test]
fn the_answer_sits_under_the_paragraph(cx: &mut TestAppContext) {
    let r = writing(replies(), cx);
    let gap = top_of(&r, "hai", cx) - top_of(&r, "Nó là", cx);
    assert!(r.has("check-words", cx));
    r.app().press("ctrl-enter", cx);
    assert!(r.says(ONE_OFF, cx) || r.has("fix", cx));
    assert!(!r.has("check-words", cx), "khối đã mở thì không mời nữa");
    assert_in_place(&r, "Nó là", "hai", cx);
    assert_eq!(marked(&r, cx), [WRONG]);
    // Không phải chữ của ghi chú: file, Undo và bàn phím không thấy nó
    assert_eq!((r.w.text(cx), r.w.last_edit()), (note(), None));
    assert!(typing_in_note(&r, cx));
    r.app().press("ctrl-z", cx);
    assert_eq!(r.w.text(cx), note());
    // Mũi tên đi qua khối trong một lần bấm
    r.app().press("down down", cx);
    assert_eq!(r.w.caret(cx), note().find("hai").unwrap() + "hai".len());
    r.app().press("up up", cx);
    assert!(r.w.caret(cx) <= end_of(&note(), SAID));
    // Thu lại thì chữ về chỗ cũ
    r.w.press_button("fold", cx);
    assert!(!r.has("ai-card", cx) && marked(&r, cx).is_empty());
    let now = top_of(&r, "hai", cx) - top_of(&r, "Nó là", cx);
    assert!((now - gap).abs() < px(1.0), "{now:?} {gap:?}");
    assert!(typing_in_note(&r, cx));
}

fn typing_in_note(r: &Reading, cx: &mut TestAppContext) -> bool {
    r.w.editor(cx, |e, window, cx| e.focus_handle(cx).is_focused(window))
}

#[gpui::test]
fn fixing_rechecks_only_the_new_words(cx: &mut TestAppContext) {
    let r = writing(replies(), cx);
    r.app().press("ctrl-enter", cx);
    let calls = r.ai.calls();
    // Không đổi gì mà bấm lại thì không hỏi model lần nữa
    r.app().press("ctrl-enter", cx);
    assert_eq!(r.ai.calls(), calls);
    r.w.press_button("fix", cx);
    assert!(typing_in_note(&r, cx));
    let chosen = r.w.editor(cx, |e, _, _| e.text()[e.selection()].to_owned());
    assert_eq!(chosen, WRONG);
    // Gõ kiểu fcitx5: chữ đang ghép thay đúng cụm đã chọn, rồi mới chốt
    r.w.compose("đại lượ", cx);
    assert!(r.has("ai-card", cx) && marked(&r, cx).is_empty());
    r.app().press("ctrl-enter", cx);
    assert_eq!(r.ai.calls(), calls, "phím này còn là của bộ gõ");
    r.w.commit("đại lượng đổi theo Y", cx);
    let fixed = SAID.replace(WRONG, "đại lượng đổi theo Y");
    assert_eq!(r.w.text(cx), note().replace(SAID, &fixed));
    assert_in_place(&r, "Nó là", "hai", cx);
    assert!(
        r.has("send", cx) && !r.has("fix", cx),
        "nhãn cũ còn, nút thành Kiểm lại"
    );
    r.app().press("ctrl-enter", cx);
    assert!(r.ai.calls() > calls);
    assert!(!r.has("send", cx) && !r.has("fix", cx) && !r.has("save-words", cx));
    assert_eq!(r.w.text(cx), note().replace(SAID, &fixed));
    assert_eq!(r.w.last_edit(), Some(note().replace(SAID, &fixed)));
}

#[gpui::test]
fn backspace_typing_keeps_the_block_and_the_words(cx: &mut TestAppContext) {
    let r = writing(replies(), cx);
    r.app().press("ctrl-enter", cx);
    // Unikey: xóa lùi rồi chèn
    r.app().typed(" cos", cx);
    r.app().press("backspace backspace", cx);
    r.app().typed("ó", cx);
    let more = format!("{SAID} có");
    assert_eq!(r.w.text(cx), note().replace(SAID, &more));
    assert_in_place(&r, "Nó là", "hai", cx);
    // Chữ thêm vào sau cụm lệch: cụm đó vẫn còn gạch chân
    assert_eq!(marked(&r, cx), [WRONG]);
    while r.w.text(cx) != note() {
        r.app().press("ctrl-z", cx);
        assert!(r.w.text(cx).contains(WRONG));
    }
    assert!(r.has("ai-card", cx) && r.has("fix", cx));
}

#[gpui::test]
fn the_block_follows_its_paragraph(cx: &mut TestAppContext) {
    let r = writing(replies(), cx);
    r.app().press("ctrl-enter", cx);
    let calls = r.ai.calls();
    let insert = |at: usize, text: &'static str, cx: &mut TestAppContext| {
        (r.w).editor(cx, |e, _, cx| e.replace_range(at..at, text, cx));
        r.app().settle(cx);
    };
    // Chữ thêm ở trên, và dòng trống ngay trước đoạn văn
    insert(0, "Mở đầu\n\n", cx);
    let start = r.w.text(cx).find(SAID).unwrap();
    insert(start, "\n", cx);
    assert_in_place(&r, "Nó là", "hai", cx);
    assert_eq!(marked(&r, cx), [WRONG]);
    // Tách đoạn: khối ở lại dưới phần đầu
    let split = r.w.text(cx).find("Nó là").unwrap();
    insert(split, "\n\n", cx);
    let first = SAID.split("Nó là").next().unwrap().trim();
    assert_in_place(&r, first, "Nó là", cx);
    r.app().press("ctrl-z", cx);
    assert_in_place(&r, "Nó là", "hai", cx);
    // Thu rồi mở lại: còn nguyên kết quả, không hỏi lại
    r.w.press_button("fold", cx);
    let caret = end_of(&r.w.text(cx), SAID);
    r.w.put_caret(caret, cx);
    r.app().press("ctrl-enter", cx);
    assert!(r.has("fix", cx));
    assert_eq!(r.ai.calls(), calls);
    // Xóa trích dẫn: đoạn này không còn gì để so
    let text = r.w.text(cx);
    let quote = text.find(BLOCK).unwrap();
    r.w.editor(cx, |e, _, cx| {
        e.replace_range(quote..quote + BLOCK.len(), "", cx)
    });
    r.app().settle(cx);
    assert!(!r.has("ai-card", cx) && marked(&r, cx).is_empty());
    assert_eq!(r.w.text(cx), text.replace(BLOCK, ""));
}

#[gpui::test]
fn clearing_the_paragraph_keeps_the_block(cx: &mut TestAppContext) {
    let r = writing(replies(), cx);
    r.app().press("ctrl-enter", cx);
    let start = note().find(SAID).unwrap();
    r.w.editor(cx, |e, _, cx| {
        e.replace_range(start..start + SAID.len(), "", cx);
        e.set_cursor(start, cx);
    });
    r.app().settle(cx);
    assert!(r.has("ai-card", cx));
    let calls = r.ai.calls();
    r.w.press_button("send", cx);
    assert_eq!(r.ai.calls(), calls, "chưa có chữ thì không kiểm");
    r.app().act(actions::FocusRightPane, cx);
    r.app().typed("Nó đổi theo Y", cx);
    assert_eq!(r.w.text(cx), note().replace(SAID, "Nó đổi theo Y"));
    assert_in_place(&r, "Nó đổi", "hai", cx);
}

#[gpui::test]
fn only_words_under_a_quote_are_checked(cx: &mut TestAppContext) {
    let r = writing(replies(), cx);
    r.w.put_caret(end_of(&note(), "hai"), cx);
    assert!(!r.has("check-words", cx));
    r.app().press("ctrl-enter", cx);
    // Phím trở lại việc cũ của trình soạn
    assert!(!r.has("ai-card", cx));
    assert_eq!(r.w.text(cx), note().replace("hai", "hai\n"));
    r.app().press("ctrl-z", cx);
    // Tắt AI: nút và khối đều biến mất, bật lại thì khối về chỗ cũ
    r.w.put_caret(end_of(&note(), SAID), cx);
    r.app().press("ctrl-enter", cx);
    assert!(r.has("ai-card", cx));
    r.ai.set(AiState::Off);
    r.app().settle(cx);
    assert!(!r.has("ai-card", cx) && !r.has("check-words", cx) && marked(&r, cx).is_empty());
    r.ai.set(AiState::Ready);
    r.app().settle(cx);
    assert_in_place(&r, "Nó là", "hai", cx);
}

#[gpui::test]
fn a_lost_source_is_said(cx: &mut TestAppContext) {
    let r = writing(replies(), cx);
    r.app().service.quote_lost.set(true);
    r.app().press("ctrl-enter", cx);
    assert!(!r.has("ai-card", cx));
    let (said, _) = r.app().toast(cx).expect("phải báo");
    assert!(said.contains(s::QUOTE_LOST), "{said}");
    assert_eq!(r.ai.calls(), 0);
}

#[gpui::test]
fn the_page_chip_opens_the_sentence(cx: &mut TestAppContext) {
    let r = writing(replies(), cx);
    r.app().press("ctrl-enter", cx);
    let before = r.app().panes(cx);
    let chip = r.app().on(cx, |window, _| {
        window.find(("source", 1usize)).bounds().center()
    });
    r.app().click(chip, ClickOptions::default(), cx);
    assert_eq!(r.app().panes(cx), before, "PDF đã mở sẵn ở pane kia");
    assert_eq!(r.app().focused(cx), 0);
    assert!(r.has("ai-card", cx));
}

#[gpui::test]
fn disagreeing_never_types_into_the_note(cx: &mut TestAppContext) {
    let mut replies = replies();
    replies.truncate(3);
    replies.push((Op::Dispute, STILL));
    let r = writing(replies, cx);
    r.app().press("ctrl-enter", cx);
    let second = SAID.find("Nó là").unwrap();
    r.w.press_button(("disagree", second), cx);
    r.app().typed("Vì tính ra được một số", cx);
    r.app().press("enter", cx);
    assert!(r.has("fix", cx));
    assert_eq!((r.w.text(cx), r.w.last_edit()), (note(), None));
    assert_eq!(marked(&r, cx), [WRONG]);
    // Esc thu khối, dù bàn phím ở trong khối hay ở ghi chú
    r.app().press("escape", cx);
    assert!(!r.has("ai-card", cx) && typing_in_note(&r, cx));
    r.app().press("ctrl-enter", cx);
    assert!(r.has("ai-card", cx) && typing_in_note(&r, cx));
    r.app().press("escape", cx);
    assert!(!r.has("ai-card", cx) && typing_in_note(&r, cx));
}

/// Đang gõ dở lý do không đồng ý.
fn disputing(cx: &mut TestAppContext) -> Reading {
    let r = writing(replies(), cx);
    r.app().press("ctrl-enter", cx);
    let second = SAID.find("Nó là").unwrap();
    r.w.press_button(("disagree", second), cx);
    r.app().typed("Vì tính ", cx);
    r
}

/// Gõ nốt lý do: chữ vào ô lý do, không vào ghi chú.
fn assert_reason_goes_on(r: &Reading, text: &str, cx: &mut TestAppContext) {
    assert!(r.has("never-mind", cx), "ô lý do phải còn");
    r.app().typed("ra được một số", cx);
    assert_eq!(r.w.text(cx), text);
    assert!(r.has("never-mind", cx) && !typing_in_note(r, cx));
}

#[gpui::test]
fn a_reload_leaves_the_reason_box(cx: &mut TestAppContext) {
    let r = disputing(cx);
    // Chính đoạn này đổi, chữ ở cả trên lẫn dưới đổi, rồi trích dẫn mất hẳn
    let around = |text: &str| {
        text.replace("# Kỳ vọng", "# Kỳ vọng 1")
            .replace("ba", "bốn")
    };
    let (own, both) = (note().replace("cố định.", "cố định!"), around(&note()));
    for disk in [own, both, "Chỉ còn dòng này".to_owned()] {
        r.w.fake.reload(&disk);
        r.app().settle(cx);
        assert_reason_goes_on(&r, &disk, cx);
    }
    // Xong ô lý do thì khối không còn đoạn văn nào cũng đi
    r.w.press_button("never-mind", cx);
    assert!(!r.has("ai-card", cx) && typing_in_note(&r, cx));
}

#[gpui::test]
fn a_paragraph_changed_on_disk_keeps_its_block(cx: &mut TestAppContext) {
    let r = disputing(cx);
    let own = SAID.replace("cố định.", "cố định!");
    let disk = note().replace(SAID, &own).replace("# Kỳ", "# Về kỳ");
    r.w.fake.reload(&disk);
    r.app().settle(cx);
    assert_reason_goes_on(&r, &disk, cx);
    assert_in_place(&r, "Nó là", "hai", cx);
    r.w.press_button("never-mind", cx);
    assert_in_place(&r, "Nó là", "hai", cx);
}

#[gpui::test]
fn the_same_words_twice_are_two_paragraphs(cx: &mut TestAppContext) {
    let text = format!("# Kỳ vọng\n\n{BLOCK}\n\n{SAID}\n\nhai\n\n{BLOCK}\n\n{SAID}\n\nba");
    let r = reading_beside(&text, Ai::new(replies()), cx);
    r.app().act(actions::FocusRightPane, cx);
    r.w.put_caret(text.rfind(SAID).unwrap() + SAID.len(), cx);
    r.app().press("ctrl-enter", cx);
    let disk = text.replace("# Kỳ", "# Về kỳ").replace("ba", "bốn");
    r.w.fake.reload(&disk);
    r.app().settle(cx);
    assert_in_place(&r, "hai", "bốn", cx);
}

#[gpui::test]
fn the_reason_box_outlives_the_ai_and_a_conflict(cx: &mut TestAppContext) {
    let r = disputing(cx);
    r.ai.set(AiState::Off);
    r.app().settle(cx);
    assert_reason_goes_on(&r, &note(), cx);
    r.ai.set(AiState::Ready);
    r.w.fake.disk().other = note().replace("hai", "hai khác");
    r.w.fake.turn(SaveState::Conflict);
    r.w.wait(3000, cx);
    assert!(!r.has("note-compare", cx), "đang gõ thì chưa hỏi");
    assert_reason_goes_on(&r, &note(), cx);
    r.w.fake.turn(SaveState::Ok);
    r.w.wait(500, cx);
    assert_reason_goes_on(&r, &note(), cx);
    // Gõ xong thì mới hỏi
    r.w.fake.turn(SaveState::Conflict);
    r.w.press_button("never-mind", cx);
    r.w.wait(3000, cx);
    assert!(r.has("note-compare", cx));
}

#[gpui::test]
fn the_result_returns_with_its_paragraph(cx: &mut TestAppContext) {
    let r = writing(replies(), cx);
    r.app().press("ctrl-enter", cx);
    let calls = r.ai.calls();
    // Backspace quá tay nhập đoạn văn vào trích dẫn
    r.w.put_caret(note().find(SAID).unwrap(), cx);
    r.app().press("backspace backspace", cx);
    assert!(!r.has("ai-card", cx) && marked(&r, cx).is_empty());
    r.app().press("ctrl-z ctrl-z", cx);
    assert_eq!(r.w.text(cx), note());
    assert_in_place(&r, "Nó là", "hai", cx);
    // Bản mới trên đĩa đổi chữ ở trên và ở dưới
    let disk = note()
        .replace("# Kỳ", "Mở đầu\n\n# Kỳ")
        .replace("ba", "bốn");
    r.w.fake.reload(&disk);
    r.app().settle(cx);
    assert_in_place(&r, "Nó là", "hai", cx);
    assert_eq!(marked(&r, cx), [WRONG]);
    assert!(r.has("fix", cx));
    assert_eq!(r.ai.calls(), calls);
}

#[gpui::test]
fn undoing_a_deletion_brings_the_result_back(cx: &mut TestAppContext) {
    let r = writing(replies(), cx);
    r.app().press("ctrl-enter", cx);
    let calls = r.ai.calls();
    let undo_all = |cx: &mut TestAppContext| {
        while r.w.text(cx) != note() {
            r.app().press("ctrl-z", cx);
        }
        assert_in_place(&r, "Nó là", "hai", cx);
        assert_eq!(marked(&r, cx), [WRONG]);
    };
    // Giữ Backspace, xóa hết đoạn văn rồi lấn sang trích dẫn
    r.app().on(cx, |window, cx| {
        for _ in 0..SAID.chars().count() + 3 {
            window.press("backspace", cx);
        }
    });
    r.app().settle(cx);
    assert!(!r.has("ai-card", cx));
    undo_all(cx);
    let cut = |part: &str, cx: &mut TestAppContext| {
        let at = r.w.text(cx).find(part).unwrap();
        (r.w).editor(cx, |e, _, cx| e.replace_range(at..at + part.len(), "", cx));
        r.app().settle(cx);
    };
    cut(SAID, cx);
    cut(BLOCK, cx);
    undo_all(cx);
    // Xóa cả dòng: đoạn kế tiếp chưa từng được kiểm, khối không nhảy sang đó
    cut(&format!("{SAID}\n\n"), cx);
    assert!(!r.has("ai-card", cx));
    undo_all(cx);
    assert_eq!(r.ai.calls(), calls);
}

#[gpui::test]
fn a_slip_above_the_paragraph_changes_nothing(cx: &mut TestAppContext) {
    let r = writing(replies(), cx);
    r.app().press("ctrl-enter", cx);
    let blank = note().find(SAID).unwrap() - 1;
    r.w.put_caret(blank, cx);
    r.app().typed("a", cx);
    r.app().press("backspace", cx);
    assert_eq!(r.w.text(cx), note());
    assert_in_place(&r, "Nó là", "hai", cx);
    r.w.compose("ă", cx);
    r.w.compose("", cx);
    assert_eq!(r.w.text(cx), note());
    assert_in_place(&r, "Nó là", "hai", cx);
    assert!(r.has("fix", cx));
}

/// Câu trả lời đợi tới khi được thả.
fn hold(r: &Reading) -> flume::Sender<()> {
    let (go, held) = flume::unbounded();
    *r.ai.held.borrow_mut() = Some(held);
    go
}

#[gpui::test]
fn a_second_enter_stays_out_of_the_note(cx: &mut TestAppContext) {
    let mut replies = replies();
    replies.truncate(3);
    replies.push((Op::Dispute, STILL));
    let r = writing(replies, cx);
    r.app().press("ctrl-enter", cx);
    r.w.press_button(("disagree", SAID.find("Nó là").unwrap()), cx);
    r.app().typed("Vì tính ra được một số", cx);
    let more = r.app().on(cx, |window, cx| {
        // Không đợi model giữa hai lần bấm
        window.press("enter", cx);
        window.press("enter", cx);
        window.render_frame(cx);
        window.find("more").bounds().center()
    });
    assert!(r.has("stop", cx));
    // Menu mở giữa lúc chờ: câu trả lời tới thì bàn phím vẫn ở menu
    r.app().on(cx, |window, cx| {
        window.pointer_move(more, None, cx);
        window.pointer_down(more, MouseButton::Left, cx);
        window.pointer_up(more, MouseButton::Left, cx);
    });
    assert!(r.has("stop", cx));
    r.app().settle(cx);
    assert!(!r.has("stop", cx) && !typing_in_note(&r, cx));
    r.app().press("enter", cx);
    assert!(cx.read_from_clipboard().and_then(|c| c.text()).is_some());
    assert!(typing_in_note(&r, cx));
    assert_eq!(r.w.text(cx), note());
}

#[gpui::test]
fn composing_never_blocks_the_button(cx: &mut TestAppContext) {
    let r = writing(replies(), cx);
    r.w.compose(" nữa", cx);
    r.w.press_button("check-words", cx);
    assert!(r.has("ai-card", cx) && typing_in_note(&r, cx));
    let more = note().replace(SAID, &format!("{SAID} nữa"));
    assert_eq!(r.w.text(cx), more);
    // Ở đoạn không kiểm tra được thì phím vẫn là của trình soạn
    r.w.put_caret(end_of(&more, "hai"), cx);
    r.w.compose("x", cx);
    r.app().press("ctrl-enter", cx);
    assert_ne!(r.w.text(cx), more.replace("hai", "haix"));
}

#[gpui::test]
fn esc_only_folds_a_block_in_sight(cx: &mut TestAppContext) {
    let r = writing(replies(), cx);
    r.app().press("ctrl-enter", cx);
    r.ai.set(AiState::Off);
    r.app().settle(cx);
    r.app().press("escape", cx);
    r.ai.set(AiState::Ready);
    r.app().settle(cx);
    assert!(r.has("ai-card", cx));
    // Màn "Dùng bản nào?" che cả ghi chú
    r.w.fake.disk().other = note().replace("hai", "hai khác");
    r.w.fake.turn(SaveState::Conflict);
    r.w.wait(3000, cx);
    assert!(r.has("note-compare", cx));
    r.app().press("escape", cx);
    r.w.fake.turn(SaveState::Ok);
    r.w.wait(500, cx);
    assert!(!r.has("note-compare", cx) && r.has("ai-card", cx));
}

const OTHER: &str =
    "> Câu khác.\n> [Giáo trình Xác suất, tr. 1](zbook://doc/0000000000000001?p=1&s=1&e=6&r=1)";

/// Hai đoạn dưới hai trích dẫn; khối đang mở ở đoạn thứ nhất.
fn with_another(cx: &mut TestAppContext) -> (Reading, String) {
    let text = format!("# Kỳ vọng\n\n{BLOCK}\n\n{SAID}\n\n{OTHER}\n\nĐoạn thứ hai.\n\nba");
    let r = reading_beside(&text, Ai::new(replies()), cx);
    r.app().act(actions::FocusRightPane, cx);
    r.w.put_caret(end_of(&text, SAID), cx);
    r.app().press("ctrl-enter", cx);
    assert_eq!(marked(&r, cx), [WRONG]);
    (r, text)
}

#[gpui::test]
fn a_started_reason_is_not_thrown_away(cx: &mut TestAppContext) {
    let (r, text) = with_another(cx);
    r.w.press_button(("disagree", SAID.find("Nó là").unwrap()), cx);
    r.app().typed("Vì tính ", cx);
    r.app().act(actions::FocusRightPane, cx);
    r.w.put_caret(end_of(&text, "thứ hai."), cx);
    assert!(typing_in_note(&r, cx));
    r.app().press("ctrl-enter", cx);
    assert!(r.has("never-mind", cx));
    let (said, _) = r.app().toast(cx).expect("phải báo");
    assert!(said.contains(s::REASON_UNFINISHED), "{said}");
    r.w.press_button("never-mind", cx);
    r.app().press("ctrl-enter", cx);
    assert_in_place(&r, "Đoạn thứ", "ba", cx);
}

#[gpui::test]
fn a_new_block_clears_the_old_marks(cx: &mut TestAppContext) {
    let (r, text) = with_another(cx);
    // Lúc này AI không trả lời được, nên không có kết quả mới nào thay chỗ gạch chân
    r.ai.set(AiState::Failed);
    r.app().settle(cx);
    r.w.put_caret(end_of(&text, "thứ hai."), cx);
    r.app().press("ctrl-enter", cx);
    assert_in_place(&r, "Đoạn thứ", "ba", cx);
    assert!(marked(&r, cx).is_empty());
}

#[gpui::test]
fn an_answer_never_moves_the_page_being_read(cx: &mut TestAppContext) {
    let text = format!("{}\n\n{}", crate::note::long_note(), note());
    let r = reading_beside(&text, Ai::new(replies()), cx);
    r.app().act(actions::FocusRightPane, cx);
    r.w.put_caret(end_of(&text, SAID), cx);
    let go = hold(&r);
    r.app().press("ctrl-enter", cx);
    let at = r.app().pane(1, cx).center();
    let up = ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.0), px(2000.0))),
        ..Default::default()
    };
    r.app().on(cx, |window, cx| {
        window.dispatch_event(up.to_platform_input(), cx);
    });
    r.app().settle(cx);
    let top =
        |cx: &mut TestAppContext| (r.w).editor(cx, |e, _, _| e.painted_bounds().unwrap().top());
    let before = top(cx);
    go.send(()).unwrap();
    r.app().settle(cx);
    assert!((top(cx) - before).abs() < px(2.0));
}

#[gpui::test]
fn the_keyboard_returns_to_the_note(cx: &mut TestAppContext) {
    let r = disputing(cx);
    r.w.press_button("never-mind", cx);
    assert!(typing_in_note(&r, cx));
    // Bấm vào chỗ trống của khối không lấy bàn phím
    let head = r.card_bounds(cx).origin + point(px(100.0), px(10.0));
    r.app().click(head, ClickOptions::default(), cx);
    assert!(typing_in_note(&r, cx));
}

#[gpui::test]
fn a_click_in_the_block_enters_its_pane(cx: &mut TestAppContext) {
    let r = disputing(cx);
    let disagree = ("disagree", SAID.find("Nó là").unwrap());
    r.app().act(actions::FocusLeftPane, cx);
    r.w.press_button("never-mind", cx);
    assert!(typing_in_note(&r, cx));
    assert_eq!(r.app().focused(cx), 1);
    r.app().act(actions::FocusLeftPane, cx);
    r.w.press_button(disagree, cx);
    assert_eq!(r.app().focused(cx), 1);
    assert_reason_goes_on(&r, &note(), cx);
}

#[gpui::test]
fn a_table_without_rows_has_its_block(cx: &mut TestAppContext) {
    let text = note().replace(SAID, "| Kỳ vọng | số cố định |\n| --- | --- |");
    let r = reading_beside(&text, Ai::new(replies()), cx);
    r.app().act(actions::FocusRightPane, cx);
    r.w.put_caret(end_of(&text, "số cố định |"), cx);
    r.app().press("ctrl-enter", cx);
    assert_in_place(&r, "| Kỳ vọng", "hai", cx);
}

#[gpui::test]
fn the_block_goes_with_a_folded_heading(cx: &mut TestAppContext) {
    let r = writing(replies(), cx);
    r.app().press("ctrl-enter", cx);
    r.w.put_caret(3, cx);
    let line = (r.w).editor(cx, |e, _, _| e.painted_bounds().unwrap().origin);
    let before = top_of(&r, "hai", cx);
    // Nút gập nằm sau chữ của tiêu đề
    let spots = (20..300).step_by(8);
    let mut spots = spots.map(|x| line + point(px(x as f32), px(12.0)));
    let fold = spots.find(|at| {
        r.app().click(*at, ClickOptions::default(), cx);
        before - top_of(&r, "hai", cx) > px(60.0)
    });
    assert!(!r.has("ai-card", cx));
    // Esc không thu cái không thấy: mở tiêu đề ra thì khối vẫn đó
    r.app().press("escape", cx);
    let fold = fold.expect("không gập được tiêu đề");
    r.app().click(fold, ClickOptions::default(), cx);
    assert_in_place(&r, "Nó là", "hai", cx);
}

/// Đo riêng, xem `typing_in_a_long_note_is_quick`.
#[gpui::test]
#[ignore = "đo tốc độ, chỉ có nghĩa với bản release"]
fn typing_in_a_long_note_with_a_block_is_quick(cx: &mut TestAppContext) {
    let text = format!("{}\n\n{}", note(), crate::note::long_note());
    let r = reading_beside(&text, Ai::new(replies()), cx);
    r.app().act(actions::FocusRightPane, cx);
    r.w.put_caret(end_of(&text, SAID), cx);
    r.app().press("ctrl-enter", cx);
    assert!(r.has("fix", cx));
    // Trong đoạn vừa kiểm tra, rồi ở chỗ khác
    r.w.time_typing(cx);
    r.w.put_caret(end_of(&text, "ba"), cx);
    r.w.time_typing(cx);
}
