//! Nới đoạn bôi đen ra tới ranh giới câu: model cần cả câu để trích, và một thuật ngữ cần câu chứa nó.

use std::ops::Range;
use zbook_ai::retrieve::WINDOW;
use zbook_core::verify::split_sentences;

/// Bôi đen dài hơn số trang này thì chỉ lấy các trang đầu.
pub const PAGES: usize = 3;
/// Đoạn ngắn hơn mức này thì thêm câu ở hai bên cho đủ ngữ cảnh.
const ENOUGH: usize = 400;

/// Khoảng byte của các ký tự từ `from` tới trước `to`.
pub fn bytes(text: &str, from: u32, to: u32) -> Range<usize> {
    let at = |ch: u32| {
        let mut starts = text.char_indices().map(|(i, _)| i);
        starts.nth(ch as usize).unwrap_or(text.len())
    };
    let start = at(from);
    start..at(to).max(start)
}

/// Các câu chạm vào `chosen`. Dài hơn [`WINDOW`] ký tự thì cắt ở đuôi.
pub fn sentences(text: &str, chosen: Range<usize>) -> Range<usize> {
    widen(text, chosen, 0)
}

/// Như [`sentences`], thêm câu liền kề khi còn ngắn.
pub fn context(text: &str, chosen: Range<usize>) -> Range<usize> {
    widen(text, chosen, ENOUGH)
}

fn widen(text: &str, chosen: Range<usize>, enough: usize) -> Range<usize> {
    let all = split_sentences(text);
    let touches = |s: &Range<usize>| s.start < chosen.end && s.end > chosen.start;
    let Some(mut first) = all.iter().position(touches) else {
        return chosen;
    };
    let mut last = all.iter().rposition(touches).unwrap_or(first);
    let length = |first: usize, last: usize| text[all[first].start..all[last].end].chars().count();
    while last > first && length(first, last) > WINDOW {
        last -= 1;
    }
    while length(first, last) < enough {
        let before = first.checked_sub(1).filter(|f| length(*f, last) <= WINDOW);
        first = before.unwrap_or(first);
        let after = Some(last + 1).filter(|l| *l < all.len() && length(first, *l) <= WINDOW);
        last = after.unwrap_or(last);
        if before.is_none() && after.is_none() {
            break;
        }
    }
    all[first].start..all[last].end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_term_brings_its_neighbours() {
        let long =
            "Câu dài này nói chuyện khác và chỉ để lấp chỗ cho đủ độ dài cần thiết. ".repeat(6);
        let text = format!("{long}Kỳ vọng là trung bình có trọng số. {long}");
        let at = text.find("Kỳ vọng").unwrap();
        let from = text[..at].chars().count() as u32;
        let chosen = bytes(&text, from, from + 7);
        assert_eq!(&text[chosen.clone()], "Kỳ vọng");
        let only = &text[sentences(&text, chosen.clone())];
        assert_eq!(only, "Kỳ vọng là trung bình có trọng số.");
        let around = &text[context(&text, chosen)];
        assert!(around.contains("trung bình có trọng số."));
        let len = around.chars().count();
        assert!((ENOUGH..=WINDOW).contains(&len), "{len}");
        assert!(around.starts_with("Câu dài") && around.ends_with("cần thiết."));
    }

    #[test]
    fn short_pages_and_long_selections_stay_in_bounds() {
        let text = "Một câu. Hai câu.";
        assert_eq!(context(text, bytes(text, 0, 3)), 0..text.len());
        assert_eq!(bytes(text, 5, u32::MAX).end, text.len());
        assert_eq!(bytes(text, 90, 99), text.len()..text.len());
        assert_eq!((sentences("", 0..0), context("", 0..0)), (0..0, 0..0));
        let long = "Câu này có đúng ba mươi ký tự. ".repeat(100);
        let all = sentences(&long, 0..long.len());
        assert!(long[all.clone()].chars().count() <= WINDOW && all.end > 1_000);
    }
}
