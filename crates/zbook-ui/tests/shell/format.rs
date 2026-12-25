//! Thanh định dạng khi bôi đen trong ghi chú (NOTE-02).

use crate::note::Writing;
use gpui::{MouseButton, TestAppContext, point, px};
use gpui_kit::test::{TestEventExt, TestWindowExt};

const TEXT: &str = "# Kỳ vọng\n\nKhi biết Y thì tính trung bình\n\nhai";

fn shown(w: &Writing, cx: &mut TestAppContext) -> bool {
    w.shows("format-bar", cx)
}

/// Rê chuột từ đầu tới cuối `words`.
fn sweep(w: &Writing, words: &str, cx: &mut TestAppContext) {
    let start = w.text(cx).find(words).unwrap();
    let at = |at: usize, cx: &mut TestAppContext| {
        let row = w.editor(cx, |e, _, _| e.bounds_for_offset(at)).unwrap();
        point(row.left(), row.center().y)
    };
    let (from, to) = (at(start, cx), at(start + words.len(), cx));
    w.app.on(cx, |window, cx| {
        window.pointer_move(from, None, cx);
        window.pointer_down(from, MouseButton::Left, cx);
        window.pointer_move(to, Some(MouseButton::Left), cx);
    });
    assert!(!shown(w, cx), "đang rê thì chưa hiện");
    w.app.on(cx, |window, cx| {
        window.pointer_up(to, MouseButton::Left, cx)
    });
    w.app.settle(cx);
}

fn chosen(w: &Writing, cx: &mut TestAppContext) -> String {
    w.editor(cx, |e, _, _| e.text()[e.selection()].to_owned())
}

#[gpui::test]
fn buttons_format_the_chosen_words(cx: &mut TestAppContext) {
    let w = Writing::on(TEXT, cx);
    sweep(&w, "trung bình", cx);
    assert!(shown(&w, cx));
    w.press_button("bold", cx);
    let bold = TEXT.replace("trung bình", "**trung bình**");
    assert_eq!(w.text(cx), bold);
    assert_eq!(w.last_edit(), Some(bold));
    // Vẫn chọn chữ đó, nên bấm tiếp được
    assert_eq!(chosen(&w, cx), "trung bình");
    w.press_button("italic", cx);
    assert_eq!(w.text(cx), TEXT.replace("trung bình", "***trung bình***"));
    w.press_button("bold", cx);
    assert_eq!(w.text(cx), TEXT.replace("trung bình", "*trung bình*"));
    w.app.press("ctrl-z ctrl-z ctrl-z", cx);
    assert_eq!(w.text(cx), TEXT, "mỗi lần bấm là một bước hoàn tác");
    assert!(!shown(&w, cx));
    sweep(&w, "trung bình", cx);
    w.press_button("math", cx);
    assert_eq!(w.text(cx), TEXT.replace("trung bình", "$trung bình$"));
    // Bàn phím vẫn ở trình soạn, sau công thức vừa tạo
    w.app.typed("!", cx);
    assert!(w.text(cx).contains("$trung bình$!"));
}

#[gpui::test]
fn the_link_button_waits_for_an_address(cx: &mut TestAppContext) {
    let w = Writing::on(TEXT, cx);
    sweep(&w, "Khi biết Y", cx);
    w.press_button("link", cx);
    assert!(w.text(cx).contains("[Khi biết Y]("), "{}", w.text(cx));
    assert!(!shown(&w, cx));
}

#[gpui::test]
fn the_bar_leaves_when_no_longer_needed(cx: &mut TestAppContext) {
    for key in ["escape", "left", "shift-left", "a"] {
        let w = Writing::on(TEXT, cx);
        sweep(&w, "trung bình", cx);
        assert!(shown(&w, cx));
        w.app.press(key, cx);
        assert!(!shown(&w, cx), "{key}");
        if key == "escape" {
            assert_eq!(chosen(&w, cx), "trung bình", "Esc chỉ cất thanh");
        }
    }
    // Chọn bằng bàn phím thì không hiện, phím tắt vẫn dùng được
    let w = Writing::on(TEXT, cx);
    w.put_caret(TEXT.len() - "hai".len(), cx);
    w.app.press("shift-end", cx);
    assert!(!shown(&w, cx));
    w.app.press("ctrl-b", cx);
    assert!(w.text(cx).ends_with("**hai**"));
    assert!(!shown(&w, cx));
    // Vùng chọn không có chữ: chỉ có dòng trống
    let w = Writing::on("một\n\n\nhai", cx);
    w.put_caret("một\n".len(), cx);
    w.app.press("shift-down ctrl-b ctrl-i ctrl-e", cx);
    assert_eq!(w.text(cx), "một\n\n\nhai");
}

/// Bấm đúp chọn một từ; đang ghép dấu thì không định dạng.
#[gpui::test]
fn a_double_click_and_a_word_being_composed(cx: &mut TestAppContext) {
    let w = Writing::on(TEXT, cx);
    let at = TEXT.find("biết").unwrap() + 2;
    let row = w.editor(cx, |e, _, _| e.bounds_for_offset(at)).unwrap();
    let options = gpui_kit::test::ClickOptions::default().with_count(2);
    w.app
        .click(point(row.left() + px(1.0), row.center().y), options, cx);
    assert_eq!(chosen(&w, cx), "biết");
    assert!(shown(&w, cx));
    w.compose("việ", cx);
    assert!(!shown(&w, cx));
    let text = w.text(cx);
    w.app.press("ctrl-b", cx);
    assert_eq!(w.text(cx), text);
    w.commit("việc", cx);
    assert_eq!(w.text(cx), TEXT.replace("biết", "việc"));
}

/// Đoạn chọn ở sát mép trên thì thanh xuống dưới, và luôn nằm gọn trong pane.
#[gpui::test]
fn the_bar_stays_in_the_pane(cx: &mut TestAppContext) {
    let w = Writing::on("một dòng\n\nhai", cx);
    for words in ["một", "dòng", "hai"] {
        sweep(&w, words, cx);
        let bar = w.app.on(cx, |window, _| window.find("format-bar").bounds());
        let pane = w.app.pane(1, cx);
        assert!(
            pane.contains(&bar.origin) && bar.right() <= pane.right(),
            "{bar:?} {pane:?}"
        );
        let start = w.text(cx).find(words).unwrap();
        let row = w.editor(cx, |e, _, _| e.bounds_for_offset(start)).unwrap();
        assert!(
            bar.bottom() <= row.top() || bar.top() >= row.bottom(),
            "đè lên chữ đang chọn"
        );
    }
}
