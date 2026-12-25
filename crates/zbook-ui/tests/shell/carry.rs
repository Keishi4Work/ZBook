//! Kéo đoạn đang chọn trong PDF thả vào ghi chú (NOTE-04).

use crate::ai::{self, Ai};
use crate::harness::{SLIDES, TEXTBOOK};
use crate::note::{self, Writing};
use crate::pdf::{self, on_first_page, sweep};
use crate::quote::{BLOCK, NOTE, reading};
use gpui::{
    InputEvent, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext,
    point, px,
};
use gpui_kit::test::{ClickOptions, TestEventExt};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use zbook_core::NoteId;
use zbook_ui::actions;
use zbook_ui::model::drag::Drop;
use zbook_ui::views::pdf::PdfContent;
use zbook_ui::views::placeholder::QuoteAt;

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

fn dragging(w: &Writing, cx: &mut TestAppContext) -> bool {
    let active = |cx: &gpui::App| w.app.shell.read(cx).models.drag.read(cx).active.is_some();
    w.app.on(cx, |_, cx| active(cx))
}

fn open_here(w: &Writing, item: zbook_ui::service::ItemId, cx: &mut TestAppContext) {
    let (place, keep) = (actions::Place::Focused, true);
    w.app.act(actions::OpenItem { item, place, keep }, cx);
}

/// Đưa thẳng một đoạn trích tới ghi chú.
fn send(w: &Writing, block: &str, at: QuoteAt, cx: &mut TestAppContext) {
    w.app.on(cx, |window, cx| {
        let panes = w.app.shell.read(cx).panes.clone();
        assert!(panes.update(cx, |p, cx| p.quote(NoteId(1), block, at, window, cx)));
    });
}

const LONG: usize = 120;

fn long_note() -> String {
    format!("# Kỳ vọng\n\n{}cuối", "một dòng\n\n".repeat(LONG))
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
    let label = w.app.on(cx, |_, cx| {
        let drag = w.app.shell.read(cx).models.drag.read(cx);
        drag.active.as_ref().unwrap().label.clone()
    });
    assert_eq!(label, "ky vong", "bóng chỉ có chữ đã chọn");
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

/// Thẻ AI đang mở không được giành phím Esc của lượt kéo.
#[gpui::test]
fn esc_ends_the_drag_before_folding_a_card(cx: &mut TestAppContext) {
    let r = ai::reading_beside(NOTE, Ai::new(vec![]), cx);
    let w = &r.w;
    w.app.press("ctrl-j", cx);
    let from = choose(w, cx);
    assert!(w.shows("ai-card", cx));
    let hai = beside(w, NOTE.len(), 0.0, cx);
    w.app.lift(from, hai, cx);
    assert!(aimed(w, cx).is_some());
    w.app.press("escape", cx);
    assert!(!dragging(w, cx));
    w.app.release(hai, cx);
    assert_eq!(w.text(cx), NOTE);
    assert!(w.shows("ai-card", cx));
}

/// Nhấn chuột xuống rồi Esc khi chưa đi đủ xa: di tiếp cũng không thành kéo.
#[gpui::test]
fn esc_before_the_drag_starts(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    let from = choose(&w, cx);
    let hai = beside(&w, NOTE.len(), 0.0, cx);
    w.app.on(cx, |window, cx| {
        window.pointer_move(from, None, cx);
        window.pointer_down(from, MouseButton::Left, cx);
    });
    w.app.press("escape", cx);
    w.app.on(cx, |window, cx| {
        window.pointer_move(hai, Some(MouseButton::Left), cx);
    });
    assert!(!dragging(&w, cx));
    w.app.release(hai, cx);
    assert_eq!(w.text(cx), NOTE);
    assert!(w.shows("quote", cx), "đoạn còn chọn thì phải còn thanh");
    // Lần nhấn nhả ngoài cửa sổ không giữ lại phím Esc
    w.app.on(cx, |window, cx| {
        window.pointer_down(from, MouseButton::Left, cx);
        window.pointer_move(from, None, cx);
    });
    w.app.press("escape", cx);
    w.app.press("ctrl-shift-e", cx);
    assert_eq!(w.text(cx), NOTE);
}

/// Lăn chuột mà con trỏ đứng yên: vạch phải theo chữ mới dưới con trỏ, và thả đúng chỗ vạch chỉ.
#[gpui::test]
fn the_wheel_moves_the_line_along(cx: &mut TestAppContext) {
    let (w, _) = reading(&long_note(), cx);
    let from = choose(&w, cx);
    let middle = w.app.pane(1, cx).center();
    w.app.lift(from, middle, cx);
    w.app.settle(cx);
    let before = aimed(&w, cx).unwrap();
    w.app.on(cx, |window, cx| {
        let delta = ScrollDelta::Pixels(point(px(0.), px(-400.)));
        let wheel = ScrollEvent {
            position: middle,
            delta,
            ..Default::default()
        };
        window.dispatch_event(wheel.to_platform_input(), cx);
    });
    w.app.settle(cx);
    let after = aimed(&w, cx).unwrap();
    assert!(after > before);
    let (line, _) = w.app.on(cx, |_, cx| {
        let geometry = w.app.shell.read(cx).models.geometry.clone();
        geometry.borrow().quote_line(after).unwrap()
    });
    assert!((line.y - middle.y).abs() < px(40.0), "{line:?} {middle:?}");
    w.app.release(middle, cx);
    assert_eq!(w.text(cx).find(BLOCK), Some(after + 2));
}

/// Giữa lúc kéo, tab khác che mất ghi chú.
#[gpui::test]
fn a_hidden_note_takes_nothing(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    let from = choose(&w, cx);
    let hai = beside(&w, NOTE.len(), 0.0, cx);
    w.app.lift(from, hai, cx);
    assert!(aimed(&w, cx).is_some());
    w.app.act(actions::FocusRightPane, cx);
    open_here(&w, SLIDES, cx);
    assert_eq!(aimed(&w, cx), None);
    w.app.release(hai, cx);
    assert_eq!(w.text(cx), NOTE);
}

/// Đoạn quá dài thì chỉ báo, và vẫn đang chọn để chọn lại cho ngắn.
#[gpui::test]
fn a_passage_too_long_stays_selected(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    sweep(&w.app, 0, 7, cx);
    w.app.press("end", cx);
    let last = w.app.pane(0, cx).center();
    let shift = ClickOptions::default().with_modifiers(Modifiers::shift());
    w.app.click(last, shift, cx);
    w.app.press("home", cx);
    let from = on_first_page(&w.app, 0.2, 0.2, cx);
    let hai = beside(&w, NOTE.len(), 0.0, cx);
    w.app.lift(from, hai, cx);
    assert!(aimed(&w, cx).is_some());
    w.app.release(hai, cx);
    assert!(w.app.toast(cx).unwrap().0.contains("16 trang"));
    assert_eq!(w.text(cx), NOTE);
    let selected = w.app.on(cx, |_, cx| {
        let models = &w.app.shell.read(cx).models;
        let tab = models.layout.read(cx).active_in(0).unwrap().id;
        models.search.read(cx).selected_in(tab).is_some()
    });
    assert!(selected, "báo lỗi mà mất đoạn chọn");
}

/// Đang ghép dấu trong ghi chú rồi sang PDF kéo thả: chữ đang ghép còn nguyên, đoạn trích đúng khe.
#[gpui::test]
fn a_drop_keeps_the_word_being_composed(cx: &mut TestAppContext) {
    for (caret, gap) in [("một", "một"), ("một", "hai"), ("hai", "một")] {
        let (w, _) = reading(NOTE, cx);
        w.app.on(cx, |window, _| window.activate_window());
        w.app.act(actions::FocusRightPane, cx);
        let at = NOTE.find(caret).unwrap() + caret.len();
        w.put_caret(at, cx);
        w.compose(" việ", cx);
        let from = choose(&w, cx);
        let text = w.text(cx);
        assert_eq!(text, format!("{} việ{}", &NOTE[..at], &NOTE[at..]));
        let to = beside(&w, text.find(gap).unwrap(), 6.0, cx);
        w.app.lift(from, to, cx);
        let aim = aimed(&w, cx).unwrap();
        w.app.release(to, cx);
        let now = w.text(cx);
        assert_eq!(now.find(BLOCK), Some(aim + 2), "{now}");
        let bare = |text: &str| text.replace(BLOCK, "").replace('\n', "");
        assert_eq!(bare(&now), bare(&text));
        w.commit("xong", cx);
        assert!(w.text(cx).contains(&format!("{BLOCK}\n\nxong")));
    }
}

/// Các đoạn tới lúc đang ghép dấu: chờ chốt từ, rồi mỗi đoạn vào đúng khe của nó, đúng thứ tự, một lần.
#[gpui::test]
fn drops_wait_for_the_word_being_composed(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    w.app.act(actions::FocusRightPane, cx);
    let one = NOTE.find("một").unwrap() + "một".len();
    w.put_caret(one, cx);
    w.compose(" v", cx);
    let text = w.text(cx);
    let first = one + " v".len();
    for (block, at) in [
        ("> A", QuoteAt::Gap(first)),
        ("> B", QuoteAt::Gap(text.len())),
        ("> C", QuoteAt::Gap(first)),
        ("> D", QuoteAt::Gap("# Kỳ vọng".len())),
    ] {
        send(&w, block, at, cx);
    }
    assert_eq!(w.text(cx), text, "chèn lúc này là nhân đôi từ đang ghép");
    // Dài thêm nhiều hơn cả khối cuối
    w.commit(" việt nam mến yêu", cx);
    let want = "# Kỳ vọng\n\n> D\n\n\n\nmột việt nam mến yêu\n\n> A\n\n> C\n\n\n\nhai\n\n> B\n\n";
    assert_eq!(w.text(cx), want);
}

/// Khe ngay dưới từ đang ghép, rồi từ đó ngắn lại hoặc bị hủy.
#[gpui::test]
fn the_word_may_shrink_before_a_drop_goes_in(cx: &mut TestAppContext) {
    for done in [" v", ""] {
        let (w, _) = reading(NOTE, cx);
        w.app.act(actions::FocusRightPane, cx);
        let one = NOTE.find("một").unwrap() + "một".len();
        w.put_caret(one, cx);
        w.compose(" v", cx);
        send(&w, "> A", QuoteAt::Gap(one + " v".len()), cx);
        w.compose(" việ", cx);
        send(&w, "> B", QuoteAt::Gap(one + " việ".len()), cx);
        w.commit(done, cx);
        let want = format!("# Kỳ vọng\n\nmột{done}\n\n> A\n\n> B\n\n\n\nhai");
        assert_eq!(w.text(cx), want);
    }
}

/// Đóng tab ghi chú khi từ còn đang ghép mà có đoạn chờ: cả hai đều vào file.
#[gpui::test]
fn closing_the_note_keeps_a_waiting_quote(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    w.app.on(cx, |window, _| window.activate_window());
    w.app.act(actions::FocusRightPane, cx);
    w.put_caret(NOTE.len(), cx);
    w.compose(" v", cx);
    send(&w, "> A", QuoteAt::Gap(NOTE.len() + 2), cx);
    w.app.act(actions::CloseTab, cx);
    w.wait(2_000, cx);
    assert_eq!(w.last_edit().unwrap(), format!("{NOTE} v\n\n> A\n\n"));
}

/// File còn đang đọc: đoạn ở con trỏ và đoạn ở cuối xen nhau.
#[gpui::test]
fn quotes_for_a_slow_note_go_in_once(cx: &mut TestAppContext) {
    let fake = note::Fake::default();
    fake.disk().file = NOTE.to_owned();
    fake.disk().open_ms = 5_000;
    let content = Rc::new(PdfContent::new(Rc::new(pdf::Fake::default())));
    let w = Writing::beside(content, fake, cx);
    w.app.act(actions::ContinueReading, cx);
    w.app.act(actions::FocusLeftPane, cx);
    send(&w, "> A", QuoteAt::Caret, cx);
    send(&w, "> B", QuoteAt::End, cx);
    send(&w, "> C", QuoteAt::Caret, cx);
    w.wait(6_000, cx);
    let text = w.text(cx);
    for block in ["> A", "> B", "> C"] {
        assert_eq!(text.matches(block).count(), 1, "{text}");
    }
}

/// Bấm trong một PDF rồi nhả ngoài cửa sổ, sau đó kéo từ PDF khác: đoạn chọn ở PDF đầu không bị đụng tới.
#[gpui::test]
fn a_drag_belongs_to_one_pdf(cx: &mut TestAppContext) {
    let (w, _) = reading(NOTE, cx);
    let on_it = choose(&w, cx);
    w.app.on(cx, |window, cx| {
        window.pointer_down(on_it, MouseButton::Left, cx);
        window.pointer_move(on_it, None, cx);
    });
    open_here(&w, SLIDES, cx);
    w.app.press("home", cx);
    let from = choose(&w, cx);
    let hai = beside(&w, NOTE.len(), 0.0, cx);
    w.app.drag(from, hai, cx);
    let text = w.text(cx);
    assert!(text.contains("[Bài giảng tuần 5, tr. 1]") && !text.contains(BLOCK));
    w.app.act(actions::FocusLeftPane, cx);
    open_here(&w, TEXTBOOK, cx);
    w.app.press("ctrl-shift-e", cx);
    assert!(w.text(cx).contains(BLOCK), "đoạn ở PDF đầu vẫn đang chọn");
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
    let text = long_note();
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
    // Hết chỗ cuộn mà vẫn giữ tay: thôi vẽ lại
    let painted = Rc::new(Cell::new(0));
    let _seen = w.app.on(cx, |_, cx| {
        let (layer, painted) = (w.app.shell.read(cx).drag_layer.clone(), painted.clone());
        cx.observe(&layer, move |_, _| painted.set(painted.get() + 1))
    });
    for _ in 0..30 {
        cx.executor().advance_clock(Duration::from_millis(16));
        w.app.on(cx, |window, cx| {
            window.simulate_next_frame(cx);
        });
    }
    assert_eq!(painted.get(), 0);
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
