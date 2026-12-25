//! Công thức LaTeX trong ghi chú: hiện hình khi con trỏ ở ngoài, hiện mã khi con trỏ vào.

use crate::note::{Writing, press_as_user};
use gpui::{Bounds, ClipboardItem, Pixels, TestAppContext};
use gpui_kit::test::ClickOptions;
use zbook_ui::actions;

const BLOCK: &str = "trên\n\n$$\nx^2 + y^2\n= z^2\n$$\n\ndưới";

impl Writing {
    /// Mã của các công thức đang hiện hình, theo thứ tự trong ghi chú.
    pub fn drawn(&self, cx: &mut TestAppContext) -> Vec<String> {
        let text = self.text(cx);
        let mut starts: Vec<_> = (self.formulas(cx).into_iter()).map(|(at, _)| at).collect();
        starts.sort_unstable();
        (starts.into_iter())
            .map(|at| {
                let rest = &text[at..];
                let fence = if rest.starts_with("$$") { "$$" } else { "$" };
                let end = rest[fence.len()..].find(fence).unwrap();
                rest[fence.len()..][..end].trim().to_owned()
            })
            .collect()
    }

    pub fn formulas(&self, cx: &mut TestAppContext) -> Vec<(usize, Bounds<Pixels>)> {
        self.app.settle(cx);
        self.editor(cx, |e, _, _| e.drawn_math())
    }

    pub fn click_formula(&self, index: usize, cx: &mut TestAppContext) {
        let mut all = self.formulas(cx);
        all.sort_by_key(|(at, _)| *at);
        let at = all[index].1.center();
        self.app.click(at, ClickOptions::default(), cx);
        self.app.settle(cx);
    }

    /// Đi từ đầu tới cuối (hoặc ngược lại) bằng một phím, trả về các chỗ con trỏ đã dừng.
    fn walk(&self, key: &'static str, end: usize, cx: &mut TestAppContext) -> Vec<usize> {
        let mut stops = vec![self.caret(cx)];
        while self.caret(cx) != end {
            press_as_user(self, key, cx);
            let at = self.caret(cx);
            assert_ne!(Some(&at), stops.last(), "`{key}` kẹt ở {at}");
            assert!(stops.len() < 500, "`{key}` không tới được {end}: {stops:?}");
            stops.push(at);
        }
        stops
    }
}

#[gpui::test]
fn formulas_are_drawn_without_touching_the_text(cx: &mut TestAppContext) {
    let text = "Cho $X$ và $\\frac{a}{b}$, giá từ $5 đến $10.\n\n$$\n\\sum_i x_i\n$$\n\nxong $$y$$";
    let w = Writing::on(text, cx);
    assert_eq!(w.drawn(cx), ["X", "\\frac{a}{b}", "\\sum_i x_i", "y"]);
    assert_eq!(w.text(cx), text);
    assert_eq!(w.last_edit(), None);
}

#[gpui::test]
fn a_wrong_formula_shows_its_source(cx: &mut TestAppContext) {
    let w = Writing::on(
        "a $\\frac{1}{$ b $\\khongco$ c $x$\n\n$$\n\\frac{\n$$\n",
        cx,
    );
    assert_eq!(w.drawn(cx), ["x"]);
}

#[gpui::test]
fn a_formula_appears_as_soon_as_it_is_closed(cx: &mut TestAppContext) {
    let w = Writing::on("Cho ", cx);
    w.put_caret(4, cx);
    for c in ["$", "x", "^", "2"] {
        w.commit(c, cx);
        assert!(w.drawn(cx).is_empty());
    }
    w.commit("$", cx);
    assert_eq!(w.drawn(cx), ["x^2"]);
    w.commit(" thì", cx);
    assert_eq!(w.text(cx), "Cho $x^2$ thì");
    assert_eq!(w.drawn(cx), ["x^2"]);
}

/// Cả hai kiểu bộ gõ: chữ đang ghép rồi chốt (fcitx5), và Backspace rồi chèn (Unikey trên Windows).
#[gpui::test]
fn vietnamese_goes_in_beside_and_inside_formulas(cx: &mut TestAppContext) {
    let w = Writing::on("Cho $x$ và $\\text{}$ xong", cx);
    let after = "Cho $x$".len();
    w.put_caret(after, cx);
    w.compose(" n", cx);
    w.compose(" nế", cx);
    w.compose(" nếu", cx);
    w.commit(" nếu", cx);
    assert_eq!(w.text(cx), "Cho $x$ nếu và $\\text{}$ xong");
    assert_eq!(w.drawn(cx), ["x", "\\text{}"][..1]);

    let inside = w.text(cx).find("{}").unwrap() + 1;
    w.put_caret(inside, cx);
    w.compose("đườ", cx);
    w.compose("đường", cx);
    w.commit("đường", cx);
    w.commit(" tha", cx);
    press_as_user(&w, "backspace", cx);
    w.commit("ẳ", cx);
    w.commit("ng", cx);
    assert_eq!(w.text(cx), "Cho $x$ nếu và $\\text{đường thẳng}$ xong");
    // Con trỏ còn ở trong thì vẫn là mã
    assert_eq!(w.drawn(cx), ["x"]);
    w.put_caret(0, cx);
    assert_eq!(w.drawn(cx), ["x", "\\text{đường thẳng}"]);
}

#[gpui::test]
fn the_caret_enters_a_formula_and_leaves_it_drawn(cx: &mut TestAppContext) {
    let w = Writing::on("a $x^2$ b", cx);
    w.put_caret("a $x^2$ ".len(), cx);
    press_as_user(&w, "left", cx);
    assert_eq!(w.caret(cx), "a $x^2$".len());
    assert_eq!(w.drawn(cx), ["x^2"]);
    press_as_user(&w, "left", cx);
    assert!(w.drawn(cx).is_empty(), "con trỏ vào thì hiện mã");
    assert_eq!(w.caret(cx), "a $x^2".len());
    press_as_user(&w, "right", cx);
    assert_eq!(w.drawn(cx), ["x^2"]);
}

/// Không phím mũi tên nào kẹt trước công thức, và đi hết mọi chữ của mã.
#[gpui::test]
fn arrow_keys_pass_through_every_formula(cx: &mut TestAppContext) {
    let text = "a $x^2$, $y$$z$ b\n\n$$\nx^2 + y^2\n= z^2\n$$\n\n- c $\\alpha$\n\n$$\nk\n$$";
    let w = Writing::on(text, cx);
    let end = text.len();
    w.put_caret(0, cx);
    let forward = w.walk("right", end, cx);
    assert!(forward.windows(2).all(|p| p[0] < p[1]), "{forward:?}");
    let back = w.walk("left", 0, cx);
    assert!(back.windows(2).all(|p| p[0] > p[1]), "{back:?}");
    for part in ["x^2$", "y^2", "= z", "alpha", "k\n"] {
        let at = text.find(part).unwrap() + 1;
        assert!(forward.contains(&at), "đi phải bỏ qua {part}");
        assert!(back.contains(&at), "đi trái bỏ qua {part}");
    }
    let down = w.walk("down", end, cx);
    assert!(down.windows(2).all(|p| p[0] < p[1]), "{down:?}");
    let up = w.walk("up", 0, cx);
    assert!(up.windows(2).all(|p| p[0] > p[1]), "{up:?}");
    assert_eq!(w.text(cx), text);
}

#[gpui::test]
fn up_and_down_enter_a_block_from_the_near_side(cx: &mut TestAppContext) {
    let w = Writing::on(BLOCK, cx);
    w.put_caret(BLOCK.len() - "\ndưới".len(), cx);
    assert_eq!(w.drawn(cx).len(), 1);
    press_as_user(&w, "up", cx);
    assert_eq!(w.caret(cx), BLOCK.rfind("$$").unwrap() + 2);
    assert!(w.drawn(cx).is_empty());
    w.put_caret("trên\n".len(), cx);
    press_as_user(&w, "down", cx);
    assert_eq!(w.caret(cx), BLOCK.find("$$").unwrap());
}

#[gpui::test]
fn a_click_on_a_formula_edits_its_source(cx: &mut TestAppContext) {
    let w = Writing::on(&format!("a $x^2$ b $$y$$\n\n{BLOCK}"), cx);
    w.click_formula(0, cx);
    assert_eq!(w.caret(cx), "a $x^2".len());
    w.commit(" + 1", cx);
    assert!(w.text(cx).starts_with("a $x^2 + 1$ b"));
    // Hai công thức còn lại vẫn là hình
    w.click_formula(0, cx);
    assert_eq!(w.caret(cx), w.text(cx).find("y$$").unwrap() + 1);
    w.click_formula(1, cx);
    assert_eq!(w.caret(cx), w.text(cx).find("= z^2").unwrap() + 5);
    w.commit("0", cx);
    assert!(w.text(cx).contains("= z^20\n$$\n\ndưới"));
    assert_eq!(w.drawn(cx), ["x^2 + 1", "y"]);
}

/// Xóa cạnh công thức không bao giờ nuốt cả công thức hay làm vỡ khối.
#[gpui::test]
fn deleting_beside_a_formula_keeps_it(cx: &mut TestAppContext) {
    let w = Writing::on("a $x^2$ b", cx);
    w.put_caret("a $x^2$".len(), cx);
    press_as_user(&w, "backspace", cx);
    assert_eq!(w.text(cx), "a $x^2 b");
    press_as_user(&w, "ctrl-z", cx);
    w.put_caret(2, cx);
    press_as_user(&w, "delete", cx);
    assert_eq!(w.text(cx), "a x^2$ b");

    let text = "trên\n$$\nk\n$$\ndưới";
    let w = Writing::on(text, cx);
    w.put_caret(text.find("dưới").unwrap(), cx);
    press_as_user(&w, "backspace", cx);
    assert_eq!(w.text(cx), text);
    assert_eq!(w.caret(cx), text.find("\ndưới").unwrap());
    w.put_caret("trên".len(), cx);
    press_as_user(&w, "delete", cx);
    assert_eq!(w.text(cx), text);
    assert_eq!(w.caret(cx), "trên\n".len());

    // Dòng trống thì xóa như thường
    let w = Writing::on(BLOCK, cx);
    w.put_caret(BLOCK.len() - "\ndưới".len(), cx);
    press_as_user(&w, "backspace", cx);
    assert_eq!(w.text(cx), BLOCK.replace("$$\n\ndưới", "$$\ndưới"));
}

#[gpui::test]
fn pasted_and_copied_text_is_exact(cx: &mut TestAppContext) {
    let w = Writing::on("", cx);
    let text = "lời $$\nx\n$$ dính liền, $$y$$ giữa câu $z$";
    cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
    press_as_user(&w, "ctrl-v", cx);
    assert_eq!(w.text(cx), text);
    cx.write_to_clipboard(ClipboardItem::new_string("cũ".into()));
    press_as_user(&w, "ctrl-a", cx);
    press_as_user(&w, "ctrl-c", cx);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some(text));
}

#[gpui::test]
fn a_formula_wider_than_the_page_shrinks(cx: &mut TestAppContext) {
    let long = vec!["x_1"; 16].join(" + ");
    let w = Writing::on(&format!("đầu\n\n$$\n{long}\n$$\n\ngiữa ${long}$ câu"), cx);
    let page = w.editor(cx, |e, _, _| e.painted_bounds()).unwrap();
    let all = w.formulas(cx);
    assert_eq!(all.len(), 2);
    for (_, at) in all {
        assert!(
            at.left() >= page.left() - gpui::px(1.0) && at.right() <= page.right() + gpui::px(1.0)
        );
    }
}

/// Gõ `$$` mở khối thì phần dưới của ghi chú vẫn là chữ cho tới khi có dấu đóng.
#[gpui::test]
fn an_open_block_takes_nothing_below(cx: &mut TestAppContext) {
    let w = Writing::on("đầu\n$$\nabc\n\nchữ ở dưới", cx);
    assert!(w.drawn(cx).is_empty());
    w.put_caret("đầu\n$$\nabc".len(), cx);
    w.commit("\n$$", cx);
    w.put_caret(0, cx);
    assert_eq!(w.drawn(cx), ["abc"]);
}

#[gpui::test]
fn a_one_line_block_is_clicked_like_the_others(cx: &mut TestAppContext) {
    let w = Writing::on("đầu\n\n  $$x + y$$ \n\ncuối", cx);
    w.click_formula(0, cx);
    assert_eq!(w.caret(cx), w.text(cx).find("$$ ").unwrap());
}

/// Đổi màu hay cỡ chữ thì vẽ lại, và vẽ xong là thôi.
#[gpui::test]
fn formulas_follow_the_theme_and_the_text_size(cx: &mut TestAppContext) {
    let w = Writing::on("a $\\frac{x}{y}$ b\n\n# Đề $\\frac{x}{y}$", cx);
    let before = w.formulas(cx);
    assert_eq!(before.len(), 2);
    assert!(before[1].1.size.height > before[0].1.size.height * 1.2);
    w.app.act(actions::ToggleTheme, cx);
    assert_eq!(w.formulas(cx), before);
    let prefs = |cx: &mut gpui::App| w.app.shell.read(cx).models.prefs.clone();
    w.app.on(cx, |_, cx| {
        prefs(cx).update(cx, |prefs, cx| {
            prefs.update_settings(cx, |s| s.note_size += 3)
        });
    });
    let after = w.formulas(cx);
    assert!(after[0].1.size.height > before[0].1.size.height);
    cx.run_until_parked();
    assert_eq!(w.formulas(cx), after);
}

/// Trong khối `$$`, `- b` là phép trừ, `*` là dấu sao.
#[gpui::test]
fn latex_is_not_edited_as_markdown(cx: &mut TestAppContext) {
    let w = Writing::on("$$\na\n- b*c*\n$$", cx);
    w.put_caret("$$\na\n- b*c*".len(), cx);
    press_as_user(&w, "enter", cx);
    assert_eq!(w.text(cx), "$$\na\n- b*c*\n\n$$");
    press_as_user(&w, "backspace", cx);
    press_as_user(&w, "backspace", cx);
    assert_eq!(w.text(cx), "$$\na\n- b*c\n$$");
}

/// Dòng ngay dưới khối không bị hình đè lên.
#[gpui::test]
fn a_block_keeps_clear_of_the_lines_around_it(cx: &mut TestAppContext) {
    let text = "trên\n$$\n\\frac{\\frac{a}{b}}{\\frac{c}{d}}\n$$\ndưới $x$";
    let w = Writing::on(text, cx);
    let all = w.formulas(cx);
    let top = |at: usize, cx: &mut TestAppContext| w.editor(cx, |e, _, _| e.offset_screen_top(at));
    assert!(all[0].1.top() > top(0, cx).unwrap());
    assert!(all[0].1.bottom() < top(text.find("dưới").unwrap(), cx).unwrap());
}
