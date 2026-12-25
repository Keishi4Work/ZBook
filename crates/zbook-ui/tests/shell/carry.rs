//! Kéo đoạn đang chọn trong PDF thả vào ghi chú (NOTE-04).

use crate::note::Writing;
use crate::pdf::{on_first_page, sweep};
use crate::quote::{BLOCK, NOTE, reading};
use gpui::{MouseButton, Pixels, Point, TestAppContext, point, px};
use gpui_kit::test::{ClickOptions, TestEventExt};
use std::time::Duration;
use zbook_ui::actions;
use zbook_ui::model::drag::Drop;

/// Chọn dòng đầu của trang; trả về một điểm trên chữ vừa chọn.
fn choose(w: &Writing, cx: &mut TestAppContext) -> Point<Pixels> {
    sweep(&w.app, 0, 7, cx);
    assert!(w.shows("quote", cx), "thanh đoạn chọn phải hiện");
    on_first_page(&w.app, 0.2, 0.12, cx)
}

/// Điểm ngang chỗ `at` của ghi chú, xê đi `dy`.
fn beside(w: &Writing, at: usize, dy: f32, cx: &mut TestAppContext) -> Point<Pixels> {
    let row = w.editor(cx, |e, _, _| e.bounds_for_offset(at)).unwrap();
    point(row.left() + px(40.0), row.center().y + px(dy))
}

/// Đích đang được chỉ, nếu có.
fn aimed(w: &Writing, cx: &mut TestAppContext) -> Option<usize> {
    w.app.on(cx, |_, cx| {
        match w.app.shell.read(cx).drag_layer.read(cx).drop {
            Some(Drop::Quote { at, .. }) => Some(at),
            _ => None,
        }
    })
}

#[gpui::test]
fn a_passage_lands_between_two_blocks(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    let from = choose(&w, cx);
    let one = NOTE.find("một").unwrap();
    // Nửa dưới của "một": khe ngay dưới nó
    let to = beside(&w, one, 6.0, cx);
    w.app.lift(from, to, cx);
    assert_eq!(aimed(&w, cx), Some(one + "một".len()));
    assert!(!w.shows("quote", cx), "đang kéo thì cất thanh");
    w.app.release(to, cx);
    let quoted = format!("# Kỳ vọng\n\nmột\n\n{BLOCK}\n\n\n\nhai");
    assert_eq!(w.text(cx), quoted);
    assert_eq!(w.caret(cx), quoted.len() - "\n\nhai".len());
    assert_eq!(w.app.focused(cx), 1);
    w.app.press("ctrl-z", cx);
    assert_eq!(w.text(cx), NOTE, "một lần hoàn tác gỡ cả khối");
    // Thả xong thì bỏ chọn
    w.app.act(actions::FocusLeftPane, cx);
    w.app.press("ctrl-shift-e", cx);
    assert_eq!(w.text(cx), NOTE);
}

#[gpui::test]
fn a_passage_never_goes_above_the_title(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    let from = choose(&w, cx);
    let to = beside(&w, 0, -14.0, cx);
    w.app.lift(from, to, cx);
    assert_eq!(aimed(&w, cx), Some("# Kỳ vọng".len()));
    w.app.release(to, cx);
    assert!(w.text(cx).starts_with(&format!("# Kỳ vọng\n\n{BLOCK}\n\n")));
}

#[gpui::test]
fn outside_the_note_nothing_happens(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    let from = choose(&w, cx);
    let page = on_first_page(&w.app, 0.5, 0.6, cx);
    let hai = beside(&w, NOTE.len(), 0.0, cx);
    w.app.lift(from, hai, cx);
    assert!(aimed(&w, cx).is_some());
    w.app.on(cx, |window, cx| {
        window.pointer_move(page, Some(MouseButton::Left), cx)
    });
    assert_eq!(aimed(&w, cx), None);
    w.app.release(page, cx);
    assert_eq!(w.text(cx), NOTE);
    assert!(w.shows("quote", cx), "thả hụt thì đoạn vẫn đang chọn");
    // Esc giữa lúc kéo cũng vậy
    w.app.lift(from, hai, cx);
    w.app.press("escape", cx);
    w.app.release(hai, cx);
    assert_eq!(w.text(cx), NOTE);
    assert!(w.shows("quote", cx));
}

#[gpui::test]
fn a_click_on_the_passage_only_clears_it(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    let on_it = choose(&w, cx);
    w.app.click(on_it, ClickOptions::default(), cx);
    assert!(!w.shows("quote", cx));
    w.app.press("ctrl-shift-e", cx);
    assert_eq!(w.text(cx), NOTE);
    // Quét lại từ chính chỗ đó vẫn chọn được, kể cả khi lần bấm trước nhả ngoài cửa sổ
    choose(&w, cx);
    w.app.on(cx, |window, cx| {
        window.pointer_down(on_it, MouseButton::Left, cx);
        window.pointer_move(on_it, None, cx);
    });
    sweep(&w.app, 4, 7, cx);
    assert!(w.shows("quote", cx));
}

#[gpui::test]
fn the_note_rolls_when_held_at_its_edge(cx: &mut TestAppContext) {
    let text = format!("# Kỳ vọng\n\n{}cuối", "một dòng\n\n".repeat(120));
    let (w, _) = reading(&text, cx);
    let from = choose(&w, cx);
    let pane = w.app.pane(1, cx);
    let low = point(pane.center().x, pane.bottom() - px(3.0));
    let middle = pane.center();
    w.app.lift(from, low, cx);
    let first = aimed(&w, cx).unwrap();
    let hold = |at, times, cx: &mut TestAppContext| {
        for _ in 0..times {
            cx.executor().advance_clock(Duration::from_millis(100));
            w.app.on(cx, |window, cx| {
                window.pointer_move(at, Some(MouseButton::Left), cx)
            });
        }
    };
    hold(low, 80, cx);
    assert_eq!(aimed(&w, cx), Some(text.len()), "từ {first}");
    // Rời mép thì đứng yên
    let still = |cx: &mut TestAppContext| w.editor(cx, |e, _, _| e.painted_bounds());
    hold(middle, 1, cx);
    let before = still(cx);
    hold(middle, 20, cx);
    assert_eq!(still(cx), before);
    let at = aimed(&w, cx).unwrap();
    assert!(at > first && at < text.len());
    w.app.release(middle, cx);
    assert_eq!(w.text(cx).find(BLOCK), Some(at + 2));
}
