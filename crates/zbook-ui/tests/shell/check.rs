//! Kiểm tra ý hiểu ngay dưới đoạn vừa viết trong ghi chú: khối nằm trong chỗ trình soạn chừa ra, chữ của ghi chú
//! không đổi.

use crate::ai::{Ai, BOTH, COVERED, FIXED, LINK, POINTS, Reading, SAID, TWO, reading_beside};
use crate::quote::BLOCK;
use gpui::{Focusable, Pixels, TestAppContext, px};
use gpui_kit::test::{ClickOptions, TestWindowExt};
use zbook_ai::backend::Op;
use zbook_ui::actions;
use zbook_ui::ai::AiState;
use zbook_ui::strings as s;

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
