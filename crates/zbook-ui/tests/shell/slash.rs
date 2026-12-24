//! Menu `/` trong ghi chú (NOTE-12): mở, lọc, chọn bằng phím và chuột, với cả hai kiểu gõ tiếng Việt.

use crate::note::Writing;
use gpui::TestAppContext;
use gpui_kit::test::TestWindowExt;
use zbook_ui::actions;

/// Số mục đang hiện; 0 là menu đóng.
fn items(w: &Writing, cx: &mut TestAppContext) -> usize {
    (0..8usize).filter(|i| w.shows(("menu", *i), cx)).count()
}

fn on(text: &str, cx: &mut TestAppContext) -> Writing {
    let w = Writing::on(text, cx);
    w.put_caret(text.len(), cx);
    w
}

#[gpui::test]
fn a_slash_turns_the_line_into_a_block(cx: &mut TestAppContext) {
    let w = on("một\n", cx);
    w.app.typed("/", cx);
    assert_eq!(items(&w, cx), 8);
    for ch in ["v", "i", "e", "c"] {
        w.app.typed(ch, cx);
    }
    assert_eq!(items(&w, cx), 1);
    w.app.press("enter", cx);
    assert_eq!(w.text(cx), "một\n- [ ] ");
    assert_eq!(items(&w, cx), 0);
    assert_eq!(w.last_edit().as_deref(), Some("một\n- [ ] "));
    w.app.typed("đọc", cx);
    assert_eq!(w.text(cx), "một\n- [ ] đọc");
    // Một lần Undo gỡ chữ vừa gõ, lần nữa trả lại chữ đã gõ để lọc
    w.app.press("ctrl-z ctrl-z", cx);
    assert_eq!(w.text(cx), "một\n/viec");
    assert_eq!(items(&w, cx), 0);
}

#[gpui::test]
fn arrows_and_the_mouse_choose(cx: &mut TestAppContext) {
    let w = on("", cx);
    w.app.typed("/", cx);
    w.app.press("down down up enter", cx);
    assert_eq!(w.text(cx), "## ");
    let w = on("một ", cx);
    w.app.typed("/", cx);
    // Đi lên từ mục đầu là tới mục cuối
    w.app.press("up tab", cx);
    assert_eq!(w.text(cx), "một $$");
    assert_eq!(w.caret(cx), w.text(cx).len() - 1);
    let w = on("", cx);
    w.app.typed("/", cx);
    w.press_button(("menu", 5usize), cx);
    assert_eq!(w.text(cx), "> ");
    // Bấm chuột không lấy mất bàn phím
    w.app.typed("a", cx);
    assert_eq!(w.text(cx), "> a");
}

#[gpui::test]
fn escape_and_leaving_close_it_and_keep_the_text(cx: &mut TestAppContext) {
    let w = on("", cx);
    w.app.typed("/", cx);
    w.app.typed("t", cx);
    w.app.press("escape", cx);
    assert_eq!((items(&w, cx), w.text(cx).as_str()), (0, "/t"));
    w.app.typed("i", cx);
    assert_eq!(items(&w, cx), 0, "đã đóng thì gõ tiếp không mở lại");
    w.app.press("enter", cx);
    assert_eq!(w.text(cx), "/ti\n");

    w.app.typed("/", cx);
    assert_eq!(items(&w, cx), 8);
    w.app.press("left", cx);
    assert_eq!(items(&w, cx), 0);
    w.app.press("end enter", cx);
    w.app.on(cx, |window, _| window.activate_window());
    w.app.typed("/", cx);
    assert_eq!(items(&w, cx), 8);
    w.app.act(actions::FocusLeftPane, cx);
    assert_eq!(items(&w, cx), 0);
}

#[gpui::test]
fn ordinary_slashes_do_not_get_in_the_way(cx: &mut TestAppContext) {
    let w = on("", cx);
    for (typed, open) in [
        ("và", 0),
        ("/", 0),
        ("hoặc ", 0),
        ("/", 8),
        (" ", 0),
        ("4", 0),
    ] {
        w.app.typed(typed, cx);
        assert_eq!(items(&w, cx), open, "sau {typed:?}");
    }
    w.app.press("enter", cx);
    assert_eq!(w.text(cx), "và/hoặc / 4\n");
    // Không có mục nào khớp thì tự đóng
    w.app.typed("/", cx);
    w.app.typed("t", cx);
    assert!(items(&w, cx) > 0);
    w.app.typed("m", cx);
    assert_eq!(items(&w, cx), 0);
    w.app.press("backspace", cx);
    assert_eq!(items(&w, cx), 0);
    // Dán không mở menu
    w.app.press("enter", cx);
    cx.write_to_clipboard(gpui::ClipboardItem::new_string("a /".into()));
    w.app.press("ctrl-v", cx);
    assert_eq!(items(&w, cx), 0);
}

/// fcitx5: chữ lọc có gạch chân, đổi dần, rồi mới chốt.
#[gpui::test]
fn filters_while_a_word_is_composed(cx: &mut TestAppContext) {
    let w = on("", cx);
    w.commit("/", cx);
    assert_eq!(items(&w, cx), 8);
    for (typing, want) in [("v", 1), ("vi", 1), ("vie", 1), ("viê", 1), ("việ", 1)] {
        w.compose(typing, cx);
        assert_eq!(items(&w, cx), want, "đang ghép {typing:?}");
    }
    // Giữa chừng không khớp thì ẩn chứ chưa đóng: chữ còn đổi
    w.compose("vix", cx);
    assert_eq!(items(&w, cx), 0);
    w.compose("việc", cx);
    assert_eq!(items(&w, cx), 1);
    w.commit("việc", cx);
    assert_eq!(items(&w, cx), 1);
    w.app.press("enter", cx);
    assert_eq!(w.text(cx), "- [ ] ");
    assert_eq!(w.last_edit().as_deref(), Some("- [ ] "));
}

/// Unikey trên Windows: Backspace rồi chèn lại đoạn có dấu.
#[gpui::test]
fn filters_while_unikey_retypes(cx: &mut TestAppContext) {
    let w = on("", cx);
    w.app.typed("/", cx);
    for (erase, insert) in [
        (0, "t"),
        (0, "i"),
        (0, "e"),
        (1, "ê"),
        (0, "u"),
        (2, "ều"),
        (2, "êu"),
    ] {
        for _ in 0..erase {
            w.app.on(cx, |window, cx| window.press("backspace", cx));
        }
        w.app.typed(insert, cx);
        assert!(items(&w, cx) >= 3, "sau {insert:?}");
    }
    assert_eq!(items(&w, cx), 3);
    w.app.press("down enter", cx);
    assert_eq!(w.text(cx), "## ");
}

/// Chữ có sẵn sau dấu `/` không phải chữ lọc: đi qua nó rồi Enter không được xóa nó.
#[gpui::test]
fn words_already_there_are_never_taken_as_the_filter(cx: &mut TestAppContext) {
    let w = Writing::on("list mua sắm", cx);
    w.put_caret(0, cx);
    w.app.typed("/", cx);
    assert_eq!(items(&w, cx), 8);
    w.app.press("right right right right", cx);
    assert_eq!(items(&w, cx), 0);
    w.app.press("enter", cx);
    assert_eq!(w.text(cx), "/list\n mua sắm");
    // Lọc ngay trước chữ có sẵn vẫn được, và chữ đó còn nguyên
    let w = Writing::on("list mua sắm", cx);
    w.put_caret(0, cx);
    for ch in ["/", "h", "1"] {
        w.app.typed(ch, cx);
    }
    w.app.press("enter", cx);
    assert_eq!(w.text(cx), "# list mua sắm");
}
