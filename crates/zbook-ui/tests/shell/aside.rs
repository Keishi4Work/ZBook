//! Khối "Từ AI" và chip nguồn trong ghi chú: dán, chép, cắt mà không lẫn với lời của mình hay chữ của PDF.

use crate::note::Writing;
use gpui::{ClipboardItem, MouseButton, TestAppContext, point, px};
use gpui_kit::test::{TestEventExt, TestWindowExt};
use zbook_core::PageIx;
use zbook_core::anchor::{NoteLink, PageLink, ai_block, is_ai_block, scan_note};

const LINK: &str = "[Giáo trình, tr. 4](zbook://doc/0000000000000001?p=4&s=0&e=9&r=1)";
const GONE: &str = "[Sách mất, tr. 9](zbook://doc/00000000000000ff?p=9)";
const AI: &str = "> [!ai] Từ AI, Giải nghĩa “x”\n> lời AI\n> [Giáo trình, tr. 1](zbook://doc/0000000000000001?p=1)";

fn random(seed: &mut u64, n: usize) -> usize {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*seed >> 33) as usize % n
}

fn select(w: &Writing, a: usize, b: usize, cx: &mut TestAppContext) {
    w.editor(cx, |e, _, cx| e.set_selection(a..b, cx));
    w.app.settle(cx);
}

fn copy(text: &str, cx: &mut TestAppContext) {
    cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
}

fn copied(cx: &mut TestAppContext) -> String {
    cx.read_from_clipboard()
        .and_then(|c| c.text())
        .unwrap_or_default()
}

fn place(w: &Writing, at: usize, cx: &mut TestAppContext) -> gpui::Bounds<gpui::Pixels> {
    w.editor(cx, |e, _, _| e.bounds_for_offset(at)).unwrap()
}

fn sweep(w: &Writing, start: usize, end: usize, cx: &mut TestAppContext) {
    let (a, b) = (place(w, start, cx), place(w, end, cx));
    let (from, to) = (
        point(a.left() + px(0.5), a.center().y),
        point(b.left() + px(0.5), b.center().y),
    );
    w.app.on(cx, |window, cx| {
        window.pointer_move(from, None, cx);
        window.pointer_down(from, MouseButton::Left, cx);
        window.pointer_move(to, Some(MouseButton::Left), cx);
    });
    w.app.on(cx, |window, cx| {
        window.pointer_up(to, MouseButton::Left, cx)
    });
    w.app.settle(cx);
}

/// fcitx5: đang ghép "việ" mà dán lời AI, rồi bộ gõ chốt "việc".
#[gpui::test]
fn a_block_pasted_mid_word_waits_for_the_word(cx: &mut TestAppContext) {
    let w = Writing::on("làm \n\nba", cx);
    w.put_caret("làm ".len(), cx);
    w.compose("việ", cx);
    copy(AI, cx);
    w.app.press("ctrl-v", cx);
    w.compose("việc", cx);
    w.commit("việc", cx);
    assert_eq!(w.text(cx).matches("việ").count(), 1, "{}", w.text(cx));
    assert!(w.text(cx).starts_with("làm việc\n"), "{}", w.text(cx));
}

/// Dán lời AI ở mọi chỗ: chữ cũ còn đủ và đúng thứ tự, khối đứng riêng, một lần hoàn tác là về như cũ.
#[gpui::test]
fn a_block_pastes_whole_anywhere(cx: &mut TestAppContext) {
    let whole = format!(
        "---\ntitle: x\n---\n\n# Kỳ vọng\nđoạn một\nhai\n\n- a\n- b\n\n  con\n- c\n\n> trích\n> {LINK}\n\nlời mình\n\n| a | b |\n|---|---|\n| c | d |\n\n```\nmã\n\nmã 2\n```\n\n$$\nx\n\ny\n$$\n\n1. một\n2. hai\n\n   \n\n{AI}\n\ncuối"
    );
    let texts = [
        whole.as_str(),
        "",
        "\n",
        "\n\n\n",
        "một",
        "một\n",
        "> trích\nliền",
        "```\nchưa đóng",
        "# A",
        "$$\nx",
        "- a\n\n\n- b\n",
        "| a |\n|---|",
    ];
    let mut wrong = Vec::new();
    for text in texts {
        let w = Writing::on(text, cx);
        let step = if text.len() > 100 { 3 } else { 1 };
        for at in (0..=text.len())
            .filter(|i| text.is_char_boundary(*i))
            .step_by(step)
        {
            w.editor(cx, |e, _, cx| e.set_cursor(at, cx));
            copy(AI, cx);
            w.app.on(cx, |window, cx| window.press("ctrl-v", cx));
            cx.run_until_parked();
            let now = w.text(cx);
            let Some(start) = (0..now.len()).find(|i| {
                now.is_char_boundary(*i) && now[*i..].starts_with(AI) && {
                    let mut rest = now.clone();
                    rest.replace_range(*i..*i + AI.len(), "");
                    rest.replace('\n', "") == text.replace('\n', "")
                }
            }) else {
                wrong.push(format!("mất chữ: {text:?} {at} {now:?}"));
                continue;
            };
            let line_after = now[start + AI.len()..].lines().nth(1).unwrap_or("");
            let before = now[..start].trim_end_matches('\n').len();
            let open_code =
                text.matches("```").count() % 2 == 1 || text.matches("$$").count() % 2 == 1;
            if start > 0 && before > 0 && start - before < 2 || !line_after.trim().is_empty() {
                wrong.push(format!("dính: {text:?} {at} {now:?}"));
            }
            if !open_code {
                let (old, new) = (scan_note(text), scan_note(&now));
                let quotes = |l: &[NoteLink]| {
                    l.iter()
                        .map(|l| l.quote.clone())
                        .filter(|q| !q.is_empty())
                        .collect::<Vec<_>>()
                };
                if quotes(&old) != quotes(&new) {
                    wrong.push(format!("trích: {text:?} {at} {now:?}"));
                }
            }
            w.app.on(cx, |window, cx| window.press("ctrl-z", cx));
            cx.run_until_parked();
            if w.text(cx) != text {
                wrong.push(format!("hoàn tác: {text:?} {at} {:?}", w.text(cx)));
                w.editor(cx, |e, _, cx| e.set_text(text, cx));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} lỗi, vài lỗi đầu: {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(6)]
    );
}

/// Dán lúc đang chọn chữ: không chữ nào mất.
#[gpui::test]
fn pasting_a_block_keeps_the_selected_words(cx: &mut TestAppContext) {
    let text = "một hai\n\nba bốn";
    let w = Writing::on(text, cx);
    for (a, b) in [(0, text.len()), (0, 5), (5, 14)] {
        select(&w, a, b, cx);
        copy(AI, cx);
        w.app.press("ctrl-v", cx);
        assert_eq!(
            w.text(cx).replace(AI, "").replace('\n', ""),
            text.replace('\n', "")
        );
        w.app.press("ctrl-z", cx);
        assert_eq!(w.text(cx), text);
    }
}

/// Dán xong thì chữ tới chỗ lưu, gõ tiếp kiểu Unikey và fcitx5 đều rơi vào dòng trống dưới khối.
#[gpui::test]
fn typing_goes_on_under_the_block(cx: &mut TestAppContext) {
    for unikey in [true, false] {
        let w = Writing::on("một hai\n\nba", cx);
        w.put_caret(4, cx);
        copy(AI, cx);
        w.app.press("ctrl-v", cx);
        assert_eq!(w.last_edit(), Some(w.text(cx)));
        if unikey {
            for ch in ["v", "i", "e"] {
                w.app.typed(ch, cx);
            }
            w.app.press("backspace", cx);
            w.app.typed("ệ", cx);
            w.app.typed("c", cx);
        } else {
            w.compose("vie", cx);
            w.compose("việc", cx);
            w.commit("việc", cx);
        }
        assert_eq!(w.text(cx), format!("một hai\n\n{AI}\n\nviệc\n\nba"));
        for _ in 0..12 {
            w.app.press("ctrl-z", cx);
        }
        assert_eq!(w.text(cx), "một hai\n\nba");
    }
}

/// Chọn và chép mọi khoảng của dòng có chip: ra đúng markdown, không có NBSP.
#[gpui::test]
fn copying_across_chips_gives_markdown(cx: &mut TestAppContext) {
    let text = format!("a {LINK} b {GONE}\n\n> {LINK}");
    let w = Writing::on(&text, cx);
    let cuts: Vec<_> = (0..=text.len())
        .filter(|i| text.is_char_boundary(*i))
        .collect();
    let mut seed = 5;
    for _ in 0..80 {
        let (a, b) = (
            cuts[random(&mut seed, cuts.len())],
            cuts[random(&mut seed, cuts.len())],
        );
        let (a, b) = (a.min(b), a.max(b));
        if a == b {
            continue;
        }
        select(&w, a, b, cx);
        w.app.on(cx, |window, cx| window.press("ctrl-c", cx));
        let got = copied(cx);
        assert!(
            !got.contains('\u{a0}') && got.ends_with(&text[a..b]),
            "{a} {b} {got:?}"
        );
    }
}

/// Bôi đen cả thẻ "Từ AI" bằng chuột, chép rồi dán xuống dưới: vẫn phải là lời AI.
#[gpui::test]
fn a_card_copied_by_mouse_is_still_ai(cx: &mut TestAppContext) {
    let text = format!("đầu\n\n{AI}\n\ncuối");
    let w = Writing::on(&text, cx);
    let start = text.find("Từ AI").unwrap();
    let end = text.find("\n\ncuối").unwrap();
    sweep(&w, start, end, cx);
    w.app.press("ctrl-c", cx);
    let got = copied(cx);
    assert!(
        scan_note(&got).iter().all(|l| l.quote.is_empty()),
        "lời AI thành trích dẫn: {got:?}"
    );
    assert!(is_ai_block(&got), "{got:?}");
}

/// Chỉ bôi đen phần thân của thẻ.
#[gpui::test]
fn part_of_a_card_is_still_ai(cx: &mut TestAppContext) {
    let text = format!("đầu\n\n{AI}\n\ncuối");
    let w = Writing::on(&text, cx);
    sweep(
        &w,
        text.find("lời AI").unwrap(),
        text.find("\n\ncuối").unwrap(),
        cx,
    );
    w.app.press("ctrl-c", cx);
    w.put_caret(text.len(), cx);
    w.app.press("enter enter ctrl-v", cx);
    let now = w.text(cx);
    assert_eq!(now.matches("> [!ai]").count(), 2, "{now}");
    let quotes: Vec<_> = scan_note(&now).into_iter().map(|l| l.quote).collect();
    assert!(quotes.iter().all(String::is_empty), "{quotes:?}");
}

/// Cắt cả thẻ bằng chuột rồi dán chỗ khác.
#[gpui::test]
fn a_card_can_be_cut_and_pasted(cx: &mut TestAppContext) {
    let text = format!("đầu\n\n{AI}\n\ncuối");
    let w = Writing::on(&text, cx);
    sweep(
        &w,
        text.find("Từ AI").unwrap(),
        text.find("\n\ncuối").unwrap(),
        cx,
    );
    w.app.press("ctrl-x", cx);
    let left = w.text(cx);
    w.put_caret(left.len(), cx);
    w.app.press("enter enter ctrl-v", cx);
    let now = w.text(cx);
    let quotes: Vec<_> = scan_note(&now).into_iter().map(|l| l.quote).collect();
    assert!(quotes.iter().all(String::is_empty), "{quotes:?}\n{now}");
}

/// Dán khi thẻ được viết với `-` (gập sẵn như Obsidian): chữ còn thấy được không.
#[gpui::test]
fn a_folded_card_can_be_seen(cx: &mut TestAppContext) {
    let text = "đầu\n\n> [!ai]- Từ AI\n> lời AI\n\ncuối";
    let w = Writing::on(text, cx);
    let row = place(&w, text.find("lời AI").unwrap(), cx);
    assert!(row.size.height > px(0.0), "{row:?}");
}

/// Tên PDF bắt đầu bằng `!`: khối vẫn là khối AI, và trích dẫn PDF vẫn có liên kết.
#[gpui::test]
fn a_title_may_start_with_a_bang(cx: &mut TestAppContext) {
    let source = PageLink {
        doc_prefix: [1; 8],
        title: "!Đề cương".into(),
        page: PageIx(3),
    };
    let block = ai_block("Từ AI", &["lời".into()], &[source]);
    let w = Writing::on("một hai", cx);
    w.put_caret(4, cx);
    copy(&block, cx);
    w.app.press("ctrl-v", cx);
    assert_eq!(w.text(cx), format!("một hai\n\n{block}\n\n"));
}

/// Cắt từ tiêu đề tới giữa khối: những dòng còn lại vẫn là lời của AI.
#[gpui::test]
fn cutting_the_top_of_a_card_keeps_the_rest_marked(cx: &mut TestAppContext) {
    let text = format!("đầu\n\n{AI}\n\ncuối");
    let w = Writing::on(&text, cx);
    let end = text.find("lời AI").unwrap();
    select(&w, text.find("Từ AI").unwrap(), end, cx);
    w.app.press("ctrl-x", cx);
    let now = w.text(cx);
    assert!(now.contains("> [!ai] lời AI\n"), "{now:?}");
    assert!(scan_note(&now).iter().all(|l| l.quote.is_empty()));
    w.app.press("ctrl-z", cx);
    assert_eq!(w.text(cx), text);
}
