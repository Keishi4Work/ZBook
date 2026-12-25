//! Xóa, chọn, bấm chuột quanh công thức: chỗ nào hình che mất chữ thì phím không được sửa nhầm chữ bị che.

use crate::note::{Writing, press_as_user};
use gpui::{
    ClipboardItem, EntityInputHandler, InputEvent, MouseButton, Pixels, Point, TestAppContext,
};
use gpui::{point, px};
use gpui_kit::test::{ClickOptions, TestEventExt, TestWindowExt};
use std::ops::Range;

const BLOCK: &str = "trên\n\n$$\nx^2 + y^2\n= z^2\n$$\n\ndưới";
const INLINE: &str = "a $\\frac{x}{y}$ b và lời sau\n\ncuối";

impl Writing {
    fn selected(&self, cx: &mut TestAppContext) -> Range<usize> {
        self.editor(cx, |e, _, _| e.selection())
    }

    /// Nhấn ở `from`, giữ đủ lâu để vẽ một khung hình, rê tới `to` rồi thả.
    fn drag(&self, from: Point<Pixels>, to: Point<Pixels>, cx: &mut TestAppContext) {
        self.app.on(cx, |window, cx| {
            window.pointer_move(from, None, cx);
            window.pointer_down(from, MouseButton::Left, cx);
        });
        self.app.settle(cx);
        self.app.on(cx, |window, cx| {
            window.pointer_move(to, Some(MouseButton::Left), cx);
        });
        cx.run_until_parked();
        self.app.release(to, cx);
    }

    fn after(text: &str, caret: usize, key: &'static str, cx: &mut TestAppContext) -> String {
        let w = Writing::on(text, cx);
        w.put_caret(caret, cx);
        w.app.settle(cx);
        press_as_user(&w, key, cx);
        let (mut text, caret) = (w.text(cx), w.caret(cx));
        text.insert(caret, '|');
        text
    }
}

#[gpui::test]
fn a_shaking_hand_does_not_select(cx: &mut TestAppContext) {
    for text in [BLOCK, INLINE] {
        let w = Writing::on(text, cx);
        let (_, at) = w.formulas(cx)[0];
        for height in [0.2, 0.5, 0.8] {
            w.put_caret(0, cx);
            w.app.settle(cx);
            let from = point(at.center().x, at.top() + at.size.height * height);
            w.drag(from, from + point(px(2.), px(-1.)), cx);
            assert!(w.selected(cx).is_empty(), "{text:?} {height}");
            assert!(w.caret(cx) > 0);
        }
    }
}

#[gpui::test]
fn a_drag_from_a_formula_takes_it_whole(cx: &mut TestAppContext) {
    let w = Writing::on(INLINE, cx);
    let (start, at) = w.formulas(cx)[0];
    let end = INLINE.find(" b").unwrap();
    let from = at.center();
    w.drag(from, point(at.left() - px(12.), from.y), cx);
    let got = w.selected(cx);
    assert!(got.start < start && got.end == end, "{got:?}");

    w.put_caret(0, cx);
    w.app.settle(cx);
    w.drag(from, point(at.right() + px(12.), from.y), cx);
    let got = w.selected(cx);
    assert!(got.start == start && got.end > end, "{got:?}");

    // Rê từ một khối qua dòng ở trên: khối không bị bỏ sót chữ nào
    let w = Writing::on(BLOCK, cx);
    let (start, at) = w.formulas(cx)[0];
    let from = at.center();
    w.drag(from, point(at.left(), at.top() - px(20.)), cx);
    let got = w.selected(cx);
    let end = BLOCK.rfind("$$").unwrap() + 2;
    assert!(got.start < start && got.end == end, "{got:?}");
}

#[gpui::test]
fn a_double_click_stays_in_the_latex(cx: &mut TestAppContext) {
    for (text, end) in [(BLOCK, "= z^2"), (INLINE, "{y}")] {
        for count in [2, 3] {
            let w = Writing::on(text, cx);
            let (_, at) = w.formulas(cx)[0];
            let options = ClickOptions::default().with_count(count);
            w.app.click(at.center(), options, cx);
            let end = text.find(end).unwrap() + end.len();
            assert_eq!(w.selected(cx), end..end);
        }
    }
}

#[gpui::test]
fn a_selection_takes_a_drawn_formula_whole(cx: &mut TestAppContext) {
    let formula = INLINE.find('$').unwrap()..INLINE.find(" b").unwrap();
    for (from, key) in [
        (formula.start, "shift-right"),
        (formula.start, "ctrl-shift-right"),
        (formula.end, "shift-left"),
        (formula.end, "ctrl-shift-left"),
    ] {
        let w = Writing::on(INLINE, cx);
        w.put_caret(from, cx);
        w.app.settle(cx);
        press_as_user(&w, key, cx);
        assert_eq!(w.selected(cx), formula, "{key}");
        press_as_user(&w, "backspace", cx);
        assert_eq!(w.text(cx), "a  b và lời sau\n\ncuối", "{key}");
    }
}

/// Mã đang hiện thì chọn từng chữ, và vẫn hiện khi vùng chọn chỉ lấy một phần.
#[gpui::test]
fn a_part_of_the_latex_can_be_selected(cx: &mut TestAppContext) {
    let w = Writing::on(INLINE, cx);
    let at = INLINE.find("x}").unwrap();
    w.put_caret(at, cx);
    w.app.settle(cx);
    press_as_user(&w, "shift-right", cx);
    assert_eq!(w.selected(cx), at..at + 1);
    assert!(w.formulas(cx).is_empty());
    press_as_user(&w, "shift-end", cx);
    assert!(
        w.formulas(cx).is_empty(),
        "hình che một công thức chỉ chọn một phần"
    );
}

#[gpui::test]
fn latex_lines_are_not_list_items(cx: &mut TestAppContext) {
    for (text, caret, key, expect) in [
        ("$$\na\n- \n$$", 7, "backspace", "$$\na\n-|\n$$"),
        ("$$\n- a\n  b\n$$", 9, "backspace", "$$\n- a\n |b\n$$"),
        ("$$\n- a\n$$", 6, "tab", "$$\n- a    |\n$$"),
        ("$$\n- a\n$$", 6, "shift-enter", "$$\n- a\n|\n$$"),
    ] {
        assert_eq!(
            Writing::after(text, caret, key, cx),
            expect,
            "{key} {text:?}"
        );
    }
}

#[gpui::test]
fn words_never_join_a_fence(cx: &mut TestAppContext) {
    for (text, key, expect) in [
        (
            "$$\nx\n$$\n|$$\ny\n$$",
            "backspace",
            "$$\nx\n$$|\n$$\ny\n$$",
        ),
        ("$$\nx\n$$|\n$$\ny\n$$", "delete", "$$\nx\n$$\n|$$\ny\n$$"),
        ("trên\n|$$\nk\n$$", "backspace", "trên|\n$$\nk\n$$"),
        ("$$\nk\n$$|\ndưới", "delete", "$$\nk\n$$\n|dưới"),
        ("$$\nk\n$$\n|dưới", "ctrl-backspace", "$$\nk\n$$|\ndưới"),
        ("trên|\n$$\nk\n$$", "ctrl-delete", "trên\n|$$\nk\n$$"),
        // Dòng trống thì xóa được, vì không nối gì vào `$$`
        ("$$\nk\n$$\n\n|dưới", "ctrl-backspace", "$$\nk\n$$\n|dưới"),
        ("trên|\n\n$$\nk\n$$", "ctrl-delete", "trên|\n$$\nk\n$$"),
        ("$$\nk\n$$\n  |dưới", "ctrl-backspace", "$$\nk\n$$\n|dưới"),
    ] {
        let caret = text.find('|').unwrap();
        let got = Writing::after(&text.replace('|', ""), caret, key, cx);
        assert_eq!(got, expect, "{key} {text:?}");
    }
}

#[gpui::test]
fn word_deletion_takes_a_drawn_formula_whole(cx: &mut TestAppContext) {
    let (before, after) = ("a ".len(), "a $x^2$".len());
    let text = "a $x^2$ b";
    assert_eq!(Writing::after(text, after, "ctrl-backspace", cx), "a | b");
    assert_eq!(Writing::after(text, before, "ctrl-delete", cx), "a | b");
}

/// Kể cả khi đã cuộn đi chỗ khác, con trỏ vẫn ở cạnh một công thức đang là hình.
#[gpui::test]
fn a_formula_out_of_view_is_deleted_whole(cx: &mut TestAppContext) {
    let rest = "đoạn\n\n".repeat(400);
    let w = Writing::on(&format!("a $x^2+y$ b\n\n{rest}"), cx);
    w.put_caret("a $x^2+y$".len(), cx);
    w.app.settle(cx);
    let at = w.formulas(cx)[0].1.center();
    w.app.on(cx, |window, cx| {
        let delta = gpui::ScrollDelta::Pixels(point(px(0.), px(-3000.)));
        let wheel = gpui::ScrollEvent {
            position: at,
            delta,
            ..Default::default()
        };
        window.dispatch_event(wheel.to_platform_input(), cx);
    });
    w.app.settle(cx);
    assert_eq!(w.formulas(cx).len(), 0);
    press_as_user(&w, "ctrl-backspace", cx);
    assert_eq!(w.text(cx), format!("a  b\n\n{rest}"));
}

/// Bấm một công thức rồi bấm đúp một từ ở chỗ khác: từ đó vẫn được chọn.
#[gpui::test]
fn a_double_click_elsewhere_selects_the_word(cx: &mut TestAppContext) {
    let text = "a $x^2$ b\n\nxem [bangso](https://x.vn/a) chu";
    let w = Writing::on(text, cx);
    w.click_formula(0, cx);
    let word = text.find("bangso").unwrap();
    let at = w
        .editor(cx, |e, _, _| e.bounds_for_offset(word + 3))
        .unwrap();
    w.app
        .click(at.center(), ClickOptions::default().with_count(2), cx);
    assert_eq!(w.selected(cx), word..word + "bangso".len());
}

/// Đang gõ một khối mới ở trên thì các khối bên dưới vẫn là chúng.
#[gpui::test]
fn a_block_being_typed_leaves_the_others_alone(cx: &mut TestAppContext) {
    let text = "đầu\n\n\n\nLời giữa.\n\n$$\ny\n$$\n\nLời sau.\n\n$$\nz\n$$\n\ncuối";
    let w = Writing::on(text, cx);
    w.put_caret("đầu\n\n".len(), cx);
    for part in ["$", "$", "\n", "a", "\n"] {
        w.commit(part, cx);
        assert_eq!(w.drawn(cx), ["y", "z"], "{:?}", w.text(cx));
    }
    w.commit("$$", cx);
    w.put_caret(0, cx);
    assert_eq!(w.drawn(cx), ["a", "y", "z"]);
}

#[gpui::test]
fn dollars_in_code_and_addresses_are_not_formulas(cx: &mut TestAppContext) {
    let text =
        "Biến `$HOME` và `$PATH`\n\nGõ `$x^2$`, xem [bảng](https://x.vn/$id$/a), còn $k$ thì có";
    let w = Writing::on(text, cx);
    assert_eq!(w.drawn(cx), ["k"]);
}

/// Mã có dạng `[X](t)` vẫn là mã, không phải liên kết để mở.
#[gpui::test]
fn a_click_in_the_source_moves_the_caret(cx: &mut TestAppContext) {
    let text = "a $P[X](t) = 1$ b";
    let w = Writing::on(text, cx);
    w.put_caret(text.find("= 1").unwrap(), cx);
    w.app.settle(cx);
    let inside = text.find("](").unwrap();
    let at = w.editor(cx, |e, _, _| e.bounds_for_offset(inside)).unwrap();
    w.app.click(at.center(), ClickOptions::default(), cx);
    assert_eq!(w.caret(cx), inside);
}

#[gpui::test]
fn left_at_the_start_stays_there(cx: &mut TestAppContext) {
    assert_eq!(Writing::after("$x$ a", 0, "left", cx), "|$x$ a");
}

/// Quá dài để thu nhỏ mà còn đọc được thì hiện mã.
#[gpui::test]
fn a_formula_too_long_to_read_shows_its_source(cx: &mut TestAppContext) {
    let long = "x + ".repeat(400) + "y";
    let w = Writing::on(&format!("a ${long}$ b $k$\n\n$$\n{long}\n$$\n"), cx);
    assert_eq!(w.drawn(cx), ["k"]);
}

/// Bài ngẫu nhiên: gõ, ghép dấu, xóa vùng chọn đúng từng byte, hoàn tác về đúng bản đầu. Chạy lâu hơn:
/// `ZBOOK_SIM_SEEDS=300 cargo test -p zbook-ui --test shell random_edits`.
#[gpui::test]
fn random_edits(cx: &mut TestAppContext) {
    let seeds = std::env::var("ZBOOK_SIM_SEEDS").ok();
    let seeds = seeds.map_or(6, |n| n.parse().unwrap());
    for seed in 1..=seeds {
        random_edit(seed, cx);
    }
}

const PARTS: &[&str] = &[
    "Cho $X$ và $\\frac{a}{b}$, giá từ $5 đến $10.\n",
    "đường $\\text{đường thẳng}$ ở giữa **đậm $a*b$** xong\n",
    "$$\n\\sum_i x_i\n- b\n$$\n",
    "$$x + y$$\n",
    "\n",
    "chữ $$y$$ giữa $z$",
    "- mục $\\alpha$\n- $x$\n",
    "> trích $q$ đ\n",
    "```\n$$\n$a$\n```\n",
    "| a | $b$ |\n|---|---|\n| 1 | 2 |\n",
    "# Đề $\\beta$\n",
    "$$\n$$\n",
    "$$\nđ\n",
    "`$a$` mã *nghiêng $x_1$*\n",
];
const MOVES: &[&str] = &[
    "left",
    "right",
    "up",
    "down",
    "home",
    "end",
    "shift-left",
    "shift-right",
    "shift-up",
    "shift-down",
    "ctrl-left",
    "ctrl-right",
    "ctrl-shift-left",
    "ctrl-shift-right",
];
const EDITS: &[&str] = &[
    "backspace",
    "delete",
    "ctrl-backspace",
    "ctrl-delete",
    "enter",
    "shift-enter",
    "tab",
    "shift-tab",
    "ctrl-z",
    "ctrl-shift-z",
    "ctrl-m",
    "ctrl-b",
    "ctrl-v",
    "ctrl-x",
];
const TYPED: &[&str] = &[
    "$", "$$", "a", "đ", "ế", " ", "{", "\\", "*", "_", "`", "-", "\n",
];

struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }

    fn pick(&mut self, from: &[&'static str]) -> &'static str {
        from[self.below(from.len())]
    }
}

/// Vẽ công thức vừa hiện ra rồi mới vẽ khung hình có nó.
fn frame(w: &Writing, cx: &mut TestAppContext) {
    for _ in 0..2 {
        cx.run_until_parked();
        w.app.on(cx, |window, cx| window.render_frame(cx));
    }
}

fn random_edit(seed: u64, cx: &mut TestAppContext) {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let first: String = (0..dice.below(8) + 2).map(|_| dice.pick(PARTS)).collect();
    let w = Writing::on(&first, cx);
    cx.write_to_clipboard(ClipboardItem::new_string("dán $p$ \n$$\nq\n$$".into()));
    let mut log = Vec::new();
    let press = |key: &'static str, cx: &mut TestAppContext| {
        let key = gpui::Keystroke::parse(key).unwrap();
        w.app
            .on(cx, |window, cx| window.dispatch_keystroke(key, cx));
    };
    for _ in 0..60 {
        let (before, chosen) = (w.text(cx), w.selected(cx));
        let replaced =
            |by: &str| format!("{}{by}{}", &before[..chosen.start], &before[chosen.end..]);
        let expect = match dice.below(10) {
            0..=2 => {
                let key = dice.pick(MOVES);
                log.push(key.to_owned());
                press(key, cx);
                Some(before.clone())
            }
            3..=5 => {
                let key = dice.pick(EDITS);
                log.push(key.to_owned());
                press(key, cx);
                let deletes = ["backspace", "delete", "ctrl-backspace", "ctrl-delete"];
                (deletes.contains(&key) && !chosen.is_empty()).then(|| replaced(""))
            }
            6 | 7 => {
                let text = dice.pick(TYPED);
                log.push(format!("gõ {text:?}"));
                w.commit(text, cx);
                Some(replaced(text))
            }
            8 => {
                log.push("ghép".to_owned());
                for text in ["d", "du", "dươ", "đươ"] {
                    w.editor(cx, |e, window, cx| {
                        let end = text.encode_utf16().count();
                        e.replace_and_mark_text_in_range(None, text, Some(end..end), window, cx);
                    });
                    frame(&w, cx);
                }
                w.commit("đường", cx);
                Some(replaced("đường"))
            }
            _ => {
                let all = w.formulas(cx);
                if !all.is_empty() {
                    let (at, place) = all[dice.below(all.len())];
                    log.push(format!("bấm {at}"));
                    w.app.click(place.center(), ClickOptions::default(), cx);
                }
                Some(before.clone())
            }
        };
        if let Some(expect) = expect {
            assert_eq!(w.text(cx), expect, "seed {seed} {log:?}");
        }
        frame(&w, cx);
    }
    for _ in 0..200 {
        press("ctrl-z", cx);
    }
    assert_eq!(w.text(cx), first, "hoàn tác, seed {seed} {log:?}");
}
