//! "Còn vướng" và "đã diễn đạt" (PRO-05): đánh dấu trên trang, thấy lại ở lề và ở tab Tiến độ.

use crate::ai::{
    Ai, BOTH, COVERED, FIXED, LINK, POINTS, Reading, SAID, TWO, first_turn, reading, reading_beside,
};
use crate::pdf::sweep;
use crate::quote::BLOCK;
use futures::FutureExt;
use gpui::{ElementId, TestAppContext};
use gpui_kit::test::{ClickOptions, TestQueryExt, TestWindowExt};
use zbook_ai::backend::Op;
use zbook_ai::scripted::Scripted;
use zbook_core::anchor::TextPos;
use zbook_core::{DocId, NoteId, PageIx};
use zbook_ui::actions::*;
use zbook_ui::ai::AiState;
use zbook_ui::service::{Attempt, LibraryService, StuckMark};
use zbook_ui::strings as s;

fn click(r: &Reading, id: impl Into<ElementId>, cx: &mut TestAppContext) {
    let id = id.into();
    let at = (r.app()).on(cx, |window, _| window.find(id).bounds().center());
    r.app().click(at, ClickOptions::default(), cx);
}

fn flags(r: &Reading, cx: &mut TestAppContext) -> usize {
    let there = |i: &usize| {
        let id = ("stuck-mark", *i);
        (r.app()).on(cx, |window, _| window.try_find(id).is_some())
    };
    (0..).take_while(there).count()
}

/// Các dấu của giáo trình trong kho.
fn marks(r: &Reading, cx: &mut TestAppContext) -> Vec<StuckMark> {
    let found = (r.app()).on(cx, |_, cx| r.app().service.stuck(DocId(1), cx));
    found.now_or_never().unwrap().unwrap()
}

/// Mở menu "…" của thẻ rồi chọn một mục.
fn choose(r: &Reading, label: &str, cx: &mut TestAppContext) {
    r.w.press_button("more", cx);
    let at = (r.app()).on(cx, |window, _| {
        window.find_by_label(label).bounds().center()
    });
    r.app().click(at, ClickOptions::default(), cx);
}

fn checks() -> Vec<(Op, &'static str)> {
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

#[gpui::test]
fn a_selection_can_be_marked_and_taken_back(cx: &mut TestAppContext) {
    // Không cần AI
    let ai = Ai::new(vec![]);
    let r = reading(ai.clone(), cx);
    ai.set(AiState::Off);
    r.app().settle(cx);
    sweep(r.app(), 2, 7, cx);
    r.w.press_button("stuck", cx);
    assert_eq!(flags(&r, cx), 1);
    assert!(!r.has("pdf-bar", cx), "đánh dấu xong thì bỏ chọn");
    let (said, undo) = r.app().toast(cx).unwrap();
    assert_eq!((&*said, undo.as_deref()), (s::MARKED_STUCK, Some(s::UNDO)));
    // Đánh dấu lại đúng đoạn đó: vẫn một cờ, và nút trên thanh là để bỏ dấu
    sweep(r.app(), 2, 7, cx);
    assert!(r.says(s::UNMARK_STUCK, cx));
    r.app().press("escape", cx);
    // Bấm cờ thì đoạn được chọn lại
    click(&r, ("stuck-mark", 0usize), cx);
    r.app().press("ctrl-c", cx);
    let copied = cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(copied.as_deref(), Some("ky vong"));
    r.w.press_button("stuck", cx);
    assert_eq!(flags(&r, cx), 0);
    r.w.press_button("toast-action", cx);
    assert_eq!(flags(&r, cx), 1);
}

#[gpui::test]
fn marks_close_together_do_not_cover_each_other(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    for chars in [7, 11] {
        sweep(r.app(), 2, chars, cx);
        r.w.press_button("stuck", cx);
    }
    sweep(r.app(), 2, 14, cx);
    r.w.press_button("ask", cx);
    r.w.press_button("fold", cx);
    let ids: [ElementId; 3] = [
        ("stuck-mark", 0usize).into(),
        ("stuck-mark", 1usize).into(),
        ("card-dot", 0usize).into(),
    ];
    let spots = ids.map(|id| (r.app()).on(cx, |window, _| window.find(id).bounds()));
    for (i, one) in spots.iter().enumerate() {
        for two in &spots[i + 1..] {
            assert!(!one.intersects(two), "{one:?} {two:?}");
        }
    }
}

#[gpui::test]
fn the_card_marks_its_passage(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    sweep(r.app(), 0, 7, cx);
    r.w.press_button("ask", cx);
    choose(&r, s::MARK_STUCK, cx);
    assert_eq!(flags(&r, cx), 1);
    assert!(r.has("ai-card", cx), "thẻ vẫn mở");
    choose(&r, s::UNMARK_STUCK, cx);
    assert_eq!(flags(&r, cx), 0);
    choose(&r, s::MARK_STUCK, cx);
    assert_eq!(flags(&r, cx), 1);
}

#[gpui::test]
fn a_typed_question_marks_the_sentence_it_leans_on(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    r.ai.put(3, true, "Kỳ vọng có điều kiện là trung bình khi biết Y.");
    r.app().press("ctrl-j", cx);
    r.app().typed("Kỳ vọng có điều kiện là gì?", cx);
    r.app().press("enter", cx);
    choose(&r, s::MARK_STUCK, cx);
    let pages: Vec<_> = marks(&r, cx).iter().map(|m| m.start.page).collect();
    assert_eq!(pages, [PageIx(3)]);
    choose(&r, s::UNMARK_STUCK, cx);
    assert!(marks(&r, cx).is_empty());
}

/// Đánh dấu từ menu giữa lúc đang viết: chữ gõ tiếp và phím gửi vẫn vào ô viết.
#[gpui::test]
fn marking_from_the_card_keeps_the_keyboard_in_the_words(cx: &mut TestAppContext) {
    let r = reading(Ai::new(checks()), cx);
    sweep(r.app(), 0, 7, cx);
    r.w.press_button("check", cx);
    r.app().typed("mot", cx);
    choose(&r, s::MARK_STUCK, cx);
    r.app().typed(" hai", cx);
    // Mở menu rồi thôi, bằng phím và bằng chuột
    r.w.press_button("more", cx);
    r.app().press("escape", cx);
    r.app().typed(" ba", cx);
    r.w.press_button("more", cx);
    let head = (r.app()).on(cx, |window, _| window.find("ai-card").bounds().origin);
    let blank = head + gpui::point(gpui::px(40.0), gpui::px(16.0));
    r.app().click(blank, ClickOptions::default(), cx);
    assert!(!r.has("card-menu", cx));
    r.app().typed(" bon", cx);
    r.app().press("ctrl-enter", cx);
    assert_eq!(r.app().service.attempts()[0].said, "mot hai ba bon");
}

/// Bấm cờ từ pane bên kia thì pane có cờ thành pane đang dùng, như khi bấm vào trang.
#[gpui::test]
fn a_flag_or_a_dot_brings_its_pane_along(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    sweep(r.app(), 2, 7, cx);
    r.w.press_button("stuck", cx);
    sweep(r.app(), 5, 7, cx);
    r.w.press_button("ask", cx);
    r.w.press_button("fold", cx);
    let ids: [ElementId; 2] = [("stuck-mark", 0usize).into(), ("card-dot", 0usize).into()];
    for id in ids {
        r.app().act(FocusRightPane, cx);
        assert_eq!(r.app().focused(cx), 1);
        click(&r, id, cx);
        assert_eq!(r.app().focused(cx), 0);
    }
}

#[gpui::test]
fn every_finished_check_is_kept(cx: &mut TestAppContext) {
    let r = reading(Ai::new(checks()), cx);
    sweep(r.app(), 0, 7, cx);
    r.w.press_button("check", cx);
    r.app().typed(SAID, cx);
    assert!(r.app().service.attempts().is_empty());
    r.app().press("ctrl-enter", cx);
    r.w.press_button("fix", cx);
    r.app().typed("đại lượng đổi theo Y", cx);
    r.app().press("ctrl-enter", cx);
    let kept = r.app().service.attempts();
    let [first, second] = &kept[..] else {
        panic!("{kept:?}")
    };
    let at = |ch| TextPos {
        page: PageIx(0),
        ch,
    };
    assert_eq!((first.doc, first.span), (DocId(1), (at(0), at(7))));
    assert_eq!((&*first.said, first.parent, first.note), (SAID, None, None));
    assert_eq!(first.headline, Some("conflict"));
    let result = first.result.as_deref().unwrap();
    for part in [r#""label":"conflict""#, r#""wrong":"con số cố định""#] {
        assert!(result.contains(part), "{result}");
    }
    assert_eq!((second.parent, second.headline), (Some(1), Some("match")));
    // Tab Tiến độ thấy ngay
    let expressed = (r.app()).on(cx, |_, cx| {
        let library = r.app().shell.read(cx).models.library.read(cx);
        library.current.as_ref().unwrap().expressed
    });
    assert_eq!(expressed, 24);
}

#[gpui::test]
fn a_check_that_fails_keeps_nothing(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![(Op::KeyPoints, POINTS)]), cx);
    sweep(r.app(), 0, 7, cx);
    r.w.press_button("check", cx);
    // Gần như chép nguyên văn: chưa phải lời của mình
    r.app().typed(crate::pdf::LINE, cx);
    r.app().press("ctrl-enter", cx);
    assert!(r.has("anyway", cx));
    assert!(r.app().service.attempts().is_empty());
}

#[gpui::test]
fn a_check_the_model_breaks_keeps_nothing(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![(Op::KeyPoints, POINTS)]), cx);
    sweep(r.app(), 0, 7, cx);
    r.w.press_button("check", cx);
    r.app().typed(SAID, cx);
    r.app().press("ctrl-enter", cx);
    assert!(r.app().service.attempts().is_empty());
}

fn verdict(r: &Reading, cx: &mut TestAppContext) -> Option<String> {
    let headline = r.card(cx, |c| c.turn().headline().map(|h| h.to_string()));
    headline.flatten()
}

/// Kết luận đã hiện, câu nối ý còn đang viết: lời đã được giữ, và "Dừng" không xóa kết luận.
#[gpui::test]
fn a_verdict_on_screen_is_already_kept(cx: &mut TestAppContext) {
    let right = [
        (Op::KeyPoints, POINTS),
        (Op::CheckClaims, BOTH),
        (Op::CheckCoverage, COVERED),
        (Op::CheckClaims, BOTH),
        (Op::CheckCoverage, COVERED),
    ];
    let r = reading(
        Ai::with(Scripted::new(right).then_hang(Op::LinkQuestion)),
        cx,
    );
    sweep(r.app(), 0, 7, cx);
    r.w.press_button("check", cx);
    r.app().typed(SAID, cx);
    r.app().press("ctrl-enter", cx);
    let kept = r.app().service.attempts();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].headline, Some("match"));
    assert_eq!(verdict(&r, cx).as_deref(), Some("Đúng với đoạn này."));
    r.w.press_button("stop", cx);
    assert!(!r.has("stop", cx));
    assert_eq!(verdict(&r, cx).as_deref(), Some("Đúng với đoạn này."));
    assert_eq!(r.app().service.attempts().len(), 1);
}

/// Kiểm tra, rồi "Tôi không đồng ý" với ý bị coi là lệch.
fn dispute(reply: &'static str, cx: &mut TestAppContext) -> Vec<Attempt> {
    let mut replies = checks();
    replies.push((Op::Dispute, reply));
    let r = reading(Ai::new(replies), cx);
    sweep(r.app(), 0, 7, cx);
    r.w.press_button("check", cx);
    r.app().typed(SAID, cx);
    r.app().press("ctrl-enter", cx);
    r.w.press_button(("disagree", SAID.find("Nó là").unwrap()), cx);
    r.w.press_button("read-again", cx);
    r.app().service.attempts()
}

#[gpui::test]
fn a_dispute_that_wins_is_kept_after_the_first_try(cx: &mut TestAppContext) {
    let won = r#"{"h1":{"source":"s1","why":"","status":"khop","wrong_phrase":""}}"#;
    let kept = dispute(won, cx);
    assert_eq!(kept.len(), 2, "{kept:?}");
    assert_eq!((kept[1].parent, &*kept[1].said), (Some(1), SAID));
    assert_ne!(kept[1].headline, Some("conflict"));
}

#[gpui::test]
fn a_dispute_that_changes_nothing_is_not_kept_twice(cx: &mut TestAppContext) {
    let same =
        r#"{"h1":{"source":"s2","why":"Vẫn vậy","status":"trai","wrong_phrase":"con số cố định"}}"#;
    assert_eq!(dispute(same, cx).len(), 1);
}

#[gpui::test]
fn words_checked_in_a_note_know_their_note(cx: &mut TestAppContext) {
    let text = format!("# Kỳ vọng\n\n{BLOCK}\n\n{SAID}\n\nhai");
    let r = reading_beside(&text, Ai::new(checks()), cx);
    r.app().act(FocusRightPane, cx);
    r.w.put_caret(text.find(SAID).unwrap() + SAID.len(), cx);
    r.app().press("ctrl-enter", cx);
    let kept = r.app().service.attempts();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!((&*kept[0].said, kept[0].doc), (SAID, DocId(1)));
    assert!(matches!(kept[0].note, Some(NoteId(_))));
    assert_eq!(r.w.text(cx), text, "ghi chú không đổi");
    choose(&r, s::MARK_STUCK, cx);
    assert_eq!(r.w.text(cx), text);
    assert_eq!(r.app().toast(cx).unwrap().0, s::MARKED_STUCK);
    choose(&r, s::UNMARK_STUCK, cx);
    assert!(marks(&r, cx).is_empty());
    assert_eq!(r.w.text(cx), text);
}

#[gpui::test]
fn progress_opens_the_very_passage(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![]), cx);
    sweep(r.app(), 4, 7, cx);
    r.w.press_button("stuck", cx);
    // Đang ở chỗ khác trong sách
    r.app().press("end", cx);
    assert_eq!(flags(&r, cx), 0);
    r.app().act(FocusRightPane, cx);
    r.app().act(OpenProgress, cx);
    let id = marks(&r, cx)[0].id;
    click(&r, ("passage", id as usize), cx);
    assert_eq!(flags(&r, cx), 1, "đoạn đã hiện lại trên trang");
}
