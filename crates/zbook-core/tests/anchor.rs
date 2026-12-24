//! Tìm lại đoạn đã trích (N10), gồm cả sau khi nhận dạng lại làm đổi chữ.

use proptest::prelude::*;
use std::time::Instant;
use zbook_core::anchor::{
    Anchor, PageText, PageTexts, Resolved, TextPos, excerpt, parse_link, resolve, scan_note,
    to_markdown,
};
use zbook_core::tuning::ANCHOR_QUOTE_MAX;
use zbook_core::{DocHash, PageIx};

const DOC: DocHash = DocHash([7; 32]);

/// (chữ, text_rev) của từng trang; `None` là trang chưa nhận dạng.
struct Book(Vec<Option<(String, u32)>>);

impl PageTexts for Book {
    fn page_text(&self, page: PageIx) -> Option<PageText> {
        let (text, text_rev) = self.0.get(page.0 as usize)?.clone()?;
        Some(PageText { text, text_rev })
    }

    fn page_count(&self) -> u32 {
        self.0.len() as u32
    }
}

fn book(pages: &[&str], rev: u32) -> Book {
    Book(pages.iter().map(|p| Some((p.to_string(), rev))).collect())
}

fn pos(page: u32, ch: usize) -> TextPos {
    TextPos {
        page: PageIx(page),
        ch: ch as u32,
    }
}

/// Chọn lần xuất hiện thứ `nth` của `quote` ở trang `page`.
fn select(book: &Book, page: u32, quote: &str, nth: usize) -> Anchor {
    let text = book.page_text(PageIx(page)).unwrap().text;
    let (byte, _) = text.match_indices(quote).nth(nth).unwrap();
    let start = text[..byte].chars().count();
    let end = start + quote.chars().count();
    Anchor::capture(book, DOC, pos(page, start), pos(page, end)).unwrap()
}

fn find(book: &Book, a: &Anchor) -> Resolved {
    resolve(
        book, a.start, a.end, a.text_rev, &a.quote, &a.before, &a.after,
    )
}

/// Như khi bấm link trong note: chỉ có link và chữ trong khối trích.
fn find_from_note(book: &Book, a: &Anchor) -> Resolved {
    let links = scan_note(&to_markdown(a, "Giáo trình"));
    let t = links[0].target;
    assert_eq!(t.doc_prefix, a.doc.prefix());
    resolve(book, t.start, t.end, t.text_rev, &links[0].quote, "", "")
}

fn chars(book: &Book, start: TextPos, end: TextPos) -> String {
    let text = |p: PageIx| book.page_text(p).unwrap().text;
    if start.page == end.page {
        let len = (end.ch - start.ch) as usize;
        return text(start.page)
            .chars()
            .skip(start.ch as usize)
            .take(len)
            .collect();
    }
    let mut out: String = text(start.page).chars().skip(start.ch as usize).collect();
    for p in start.page.0 + 1..end.page.0 {
        out += &text(PageIx(p));
    }
    out + &text(end.page)
        .chars()
        .take(end.ch as usize)
        .collect::<String>()
}

/// (chữ ở chỗ tìm thấy, điểm); `None` khi chỉ mở được trang.
fn moved(book: &Book, r: Resolved) -> Option<(String, f32)> {
    match r {
        Resolved::Moved { start, end, score } => Some((chars(book, start, end), score)),
        Resolved::PageOnly(_) => None,
        Resolved::Exact { .. } => panic!("không được coi là vị trí cũ: {r:?}"),
    }
}

const PAGE: &str = "Chương 3. Kỳ vọng có điều kiện\nĐịnh nghĩa 3.1. Cho X khả tích, kỳ vọng có điều kiện là phép\n\
    chiếu trực giao lên không gian con các hàm đo được.\nVí dụ. Gieo hai con xúc xắc, tính kỳ vọng của tổng.\n\
    Ví dụ. Gieo ba con xúc xắc, tính kỳ vọng của tổng.";

#[test]
fn unchanged_page_keeps_the_place() {
    let b = book(&[PAGE, PAGE], 1);
    let a = select(&b, 1, "phép\nchiếu trực giao", 0);
    let exact = Resolved::Exact {
        start: a.start,
        end: a.end,
    };
    assert_eq!(find(&b, &a), exact);
    assert_eq!(find_from_note(&b, &a), exact);
    // Người dùng sửa chữ trong khối trích, thêm lời, hoặc bớt bớt: vị trí vẫn đúng vì trang chưa đổi
    for quote in [
        "phép chiêu trực giao",
        "phép chiếu",
        "Nhớ: phép chiếu trực giao, xem lại",
        "",
    ] {
        let got = resolve(&b, a.start, a.end, 1, quote, "", "");
        assert_eq!(got, exact, "{quote}");
    }
    let note = to_markdown(&a, "GT").replace("trực giao", "**trực** ==giao==");
    assert_eq!(scan_note(&note)[0].quote, "phép chiếu trực giao");
}

#[test]
fn captures_context() {
    let b = book(&[PAGE, "ab"], 4);
    let a = select(&b, 0, "chiếu trực giao", 0);
    assert_eq!(a.text_rev, 4);
    assert!("X khả tích, kỳ vọng có điều kiện là phép\n".ends_with(&a.before));
    assert_eq!(a.before.chars().count(), 32);
    assert_eq!(a.after, " lên không gian con các hàm đo đ");
    let a = Anchor::capture(&b, DOC, pos(1, 0), pos(1, 2)).unwrap();
    assert_eq!((a.before.as_str(), a.after.as_str()), ("", ""));
    for (start, end) in [
        (pos(1, 1), pos(1, 1)),
        (pos(1, 2), pos(1, 1)),
        (pos(1, 0), pos(1, 3)),
        (pos(9, 0), pos(9, 1)),
        (pos(1, 0), pos(0, 1)),
    ] {
        assert_eq!(Anchor::capture(&b, DOC, start, end), None);
    }
}

#[test]
fn text_shifted_after_new_ocr() {
    let old = book(&[PAGE], 1);
    let new = book(&[&format!("Trang 41 — Xác suất\n{PAGE}")], 2);
    for quote in ["phép\nchiếu trực giao", "Định nghĩa 3.1.", "đo được."] {
        let a = select(&old, 0, quote, 0);
        for got in [find(&new, &a), find_from_note(&new, &a)] {
            assert_eq!(moved(&new, got), Some((quote.to_owned(), 1.0)));
        }
    }
}

#[test]
fn letters_changed_after_new_ocr() {
    let old = book(&[PAGE], 1);
    let quote = "kỳ vọng có điều kiện là phép\nchiếu trực giao lên không gian con";
    let a = select(&old, 0, quote, 0);
    // (chữ mới của đoạn, điểm thấp nhất chấp nhận)
    for (text, score) in [
        // Chỉ rơi dấu: bước 2
        (
            "ky vong có dieu kiện là phép\nchiếu trực giao lên không gian con",
            1.0,
        ),
        // Đổi chỗ xuống dòng, thêm gạch nối
        (
            "kỳ vọng có điều\nkiện là phép chiếu trực giao lên không gi-\nan con",
            1.0,
        ),
        // Sai, thiếu, thừa vài chữ cái
        (
            "kỳ vọnq có đi ều kiên là phép\nchiêu trưc giao 1ên không gian con",
            0.85,
        ),
        (
            "kỳ vọng có điều kiện 1à phép\nchíếu trực gíao lên khong gían con",
            0.85,
        ),
    ] {
        let new = book(&[&PAGE.replace(quote, text)], 2);
        for got in [find(&new, &a), find_from_note(&new, &a)] {
            let (found, got_score) = moved(&new, got).expect(text);
            assert_eq!(found, text);
            assert!((score..=1.0).contains(&got_score), "{got_score}");
        }
    }
}

#[test]
fn too_different_opens_the_page() {
    let old = book(&["a", PAGE], 1);
    let a = select(&old, 1, "chiếu trực giao lên không gian con", 0);
    let page = Resolved::PageOnly(PageIx(1));
    let garbage = PAGE.replace("chiếu trực giao lên", "ch!ê'u tr~~c g||o l33");
    assert_eq!(find(&book(&["a", &garbage], 2), &a), page);
    assert_eq!(find(&book(&["a", ""], 2), &a), page);
    assert_eq!(find(&Book(vec![None, None]), &a), page);
    // Không có chữ trích để đối chiếu thì không đoán
    assert_eq!(resolve(&old, a.start, a.end, 9, " \n", "", ""), page);
    // Link trỏ quá cuối file
    assert_eq!(
        resolve(&old, pos(50, 0), pos(50, 9), 1, "x", "", ""),
        Resolved::PageOnly(PageIx(1))
    );
    let none = resolve(&Book(vec![]), pos(5, 0), pos(5, 9), 1, "x", "", "");
    assert_eq!(none, Resolved::PageOnly(PageIx(0)));
}

#[test]
fn several_matches() {
    let old = book(&[PAGE], 1);
    let new_text = format!("Tiêu đề chạy dài hơn trước rất nhiều\n{PAGE}");
    let new = book(&[&new_text], 2);
    let quote = "con xúc xắc, tính kỳ vọng";
    for (nth, lead) in [(0, "Gieo hai "), (1, "Gieo ba ")] {
        let a = select(&old, 0, quote, nth);
        // Ngữ cảnh phân xử, dù chỗ kia có thể gần vị trí cũ hơn
        let Resolved::Moved { start, .. } = find(&new, &a) else {
            panic!("phải tìm lại được")
        };
        let lead_at = pos(0, start.ch as usize - lead.chars().count());
        assert_eq!(chars(&new, lead_at, start), lead);
    }
    // Không có ngữ cảnh (link trong note): gần vị trí cũ nhất
    let near = "x kỳ vọng x kỳ vọng x kỳ vọng x";
    let b = book(&[near], 2);
    for (old_at, want) in [(0, 2), (13, 12), (30, 22)] {
        let got = resolve(&b, pos(0, old_at), pos(0, old_at + 7), 1, "kỳ vọng", "", "");
        let want = Resolved::Moved {
            start: pos(0, want),
            end: pos(0, want + 7),
            score: 1.0,
        };
        assert_eq!(got, want);
    }
    // Trọn từ trước, nằm giữa từ khác sau
    let b = book(&["ban an bạn"], 2);
    let got = resolve(&b, pos(0, 0), pos(0, 2), 1, "an", "", "");
    assert_eq!(moved(&b, got), Some(("an".into(), 1.0)));
}

#[test]
fn across_pages() {
    let old = book(
        &["đầu", "một hai ba bốn năm", "sáu bảy tám chín mười", "cuối"],
        1,
    );
    let a = Anchor::capture(&old, DOC, pos(1, 11), pos(2, 11)).unwrap();
    assert_eq!(a.quote, "bốn năm\nsáu bảy tám");
    assert_eq!(a.before, "một hai ba ");
    assert_eq!(
        find(&old, &a),
        Resolved::Exact {
            start: a.start,
            end: a.end
        }
    );
    assert_eq!(
        find_from_note(&old, &a),
        Resolved::Exact {
            start: a.start,
            end: a.end
        }
    );

    let new = book(
        &[
            "đầu",
            "[1] một hai ba bốn năm",
            "sáu bảy tám chín mười",
            "cuối",
        ],
        2,
    );
    let want = Resolved::Moved {
        start: pos(1, 15),
        end: pos(2, 11),
        score: 1.0,
    };
    assert_eq!(find(&new, &a), want);
    assert_eq!(find_from_note(&new, &a), want);
    // Dừng đúng cuối trang thì `end` ở trang đó, không phải ký tự 0 của trang sau
    let a = Anchor::capture(&old, DOC, pos(1, 11), pos(1, 18)).unwrap();
    assert_eq!(
        find(&new, &a),
        Resolved::Moved {
            start: pos(1, 15),
            end: pos(1, 22),
            score: 1.0
        }
    );
}

#[test]
fn neighbour_pages() {
    let old = book(&["trang đầu", PAGE, "trang sau"], 1);
    let a = select(&old, 1, "phép\nchiếu trực giao lên không gian con", 0);
    let short = select(&old, 1, "Chương 3", 0);
    for place in [0, 2] {
        let mut pages = ["không có gì", "ở trang này nữa", "chỉ có vài chữ"];
        pages[place] = PAGE;
        let new = book(&pages, 2);
        let got = find_from_note(&new, &a);
        assert!(matches!(got, Resolved::Moved { start, .. } if start.page.0 as usize == place));
        assert_eq!(moved(&new, got).unwrap().0, a.quote);
        // Đoạn quá ngắn, không có ngữ cảnh: khớp ở trang kề dễ là trùng ngẫu nhiên
        assert_eq!(find_from_note(&new, &short), Resolved::PageOnly(PageIx(1)));
        assert_eq!(moved(&new, find(&new, &short)).unwrap().0, "Chương 3");
    }
    // Trang cách hai trang thì không tìm
    let far = book(&["a", "b", "c", PAGE], 2);
    assert_eq!(find(&far, &a), Resolved::PageOnly(PageIx(1)));
}

#[test]
fn broken_link_position_falls_back_to_the_quote() {
    let b = book(&[PAGE], 1);
    let a = select(&b, 0, "phép\nchiếu trực giao", 0);
    for (s, e) in [(0, 5), (5, 5), (90_000, 90_010)] {
        let got = resolve(&b, pos(0, s), pos(0, e), 1, &a.quote, "", "");
        assert_eq!(moved(&b, got).unwrap().0, a.quote);
    }
}

/// Dựng lại `text.db` thì `text_rev` về 1 dù chữ đã lệch: không được tin vị trí cũ.
#[test]
fn same_revision_but_shifted_text() {
    let a = select(&book(&[PAGE], 1), 0, "phép\nchiếu trực giao", 0);
    let new = book(&[&format!("3 {PAGE}")], 1);
    for got in [find(&new, &a), find_from_note(&new, &a)] {
        assert_eq!(moved(&new, got).unwrap().0, a.quote);
    }
}

/// Trang dài với câu khác nhau, để khớp mờ có việc thật.
fn long_page(seed: usize, len: usize) -> String {
    let words = [
        "kỳ", "vọng", "điều", "kiện", "không", "gian", "hàm", "đo", "được", "biến", "ngẫu",
        "nhiên", "phương", "sai", "hội", "tụ", "theorem", "measure", "xác", "suất", "tích", "phân",
    ];
    let mut out = String::new();
    let mut state = seed * 7_919 + 13;
    while out.chars().count() < len {
        state = (state * 1_103_515_245 + 12_345) % 2_147_483_648;
        out += words[state / 65_536 % words.len()];
        out.push(if state / 4_096 % 11 == 0 { '\n' } else { ' ' });
    }
    out.chars().take(len).collect()
}

#[test]
fn quote_longer_than_the_limit() {
    let text = long_page(1, 5_000);
    let old = book(&[&text], 1);
    let a = Anchor::capture(&old, DOC, pos(0, 500), pos(0, 4_100)).unwrap();
    assert_eq!(a.quote.chars().count(), ANCHOR_QUOTE_MAX);
    assert_eq!(
        find_from_note(&old, &a),
        Resolved::Exact {
            start: a.start,
            end: a.end
        }
    );
    // Trích vào note thì không được cắt chữ người dùng đã chọn, và link vẫn dẫn về đúng đoạn
    let block = excerpt(&old, DOC, "Giáo trình", a.start, a.end).unwrap();
    let link = scan_note(&block).remove(0);
    let whole: String = text.chars().skip(500).take(3_600).collect();
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    assert_eq!(flat(&link.quote), flat(&whole));
    let new = book(&[&format!("Đầu trang {text}")], 2);
    let t = link.target;
    let found = resolve(&new, t.start, t.end, t.text_rev, &link.quote, "", "");
    assert!(
        matches!(found, Resolved::Moved { start, end, .. } if (start, end) == (pos(0, 510), pos(0, 4_110))),
        "{found:?}"
    );
    let want = Resolved::Moved {
        start: pos(0, 510),
        end: pos(0, 4_110),
        score: 1.0,
    };
    assert_eq!(find(&new, &a), want);
}

/// Trường hợp nặng nhất: ba trang 5.000 ký tự, quote 2.000 ký tự, khớp mờ.
#[test]
fn fuzzy_match_is_fast() {
    let pages: Vec<String> = (0..3).map(|i| long_page(i, 5_000)).collect();
    let refs: Vec<&str> = pages.iter().map(String::as_str).collect();
    let old = book(&refs, 1);
    let a = Anchor::capture(&old, DOC, pos(1, 2_000), pos(1, 4_000)).unwrap();
    // Cứ 9 ký tự sai một
    let noisy: String = (pages[1].chars().enumerate())
        .map(|(i, c)| if i % 9 == 0 { '#' } else { c })
        .collect();
    let new = book(&[&pages[0], &noisy, &pages[2]], 2);
    let clock = Instant::now();
    let got = find(&new, &a);
    let took = clock.elapsed();
    let Resolved::Moved { start, end, score } = got else {
        panic!("{got:?}")
    };
    assert!(
        start.ch.abs_diff(2_000) <= 8 && end.ch.abs_diff(4_000) <= 8,
        "{start:?} {end:?}"
    );
    assert!((0.85..0.95).contains(&score), "{score}");
    // Rộng tay vì bản dev không tối ưu và máy CI chậm; bản release khoảng 1 ms.
    assert!(took.as_millis() < 1_000, "{took:?}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Nhận dạng lại làm sai rải rác tối đa khoảng 8% ký tự: vẫn về đúng chỗ, lệch tối đa một từ.
    #[test]
    fn finds_noisy_text(
        seed in 0usize..1_000, at in 0usize..1_500, len in 40usize..400, shift in 0usize..60,
        noise in proptest::collection::vec((0usize..2_000, 0u8..3), 0..120),
    ) {
        let text = long_page(seed, 2_000);
        let old = book(&[&text], 1);
        let a = Anchor::capture(&old, DOC, pos(0, at), pos(0, at + len)).unwrap();
        let mut new: Vec<String> = text.chars().map(String::from).collect();
        for (i, kind) in noise {
            // Giữ khoảng cách giữa các lỗi để không vượt ngưỡng 0,85 trong đoạn ngắn
            let i = i / 16 * 16;
            new[i] = match kind { 0 => String::new(), 1 => "~".into(), _ => format!("{}i", new[i]) };
        }
        let before: usize = new[..at].iter().map(|s| s.chars().count()).sum::<usize>() + shift;
        let new = book(&[&format!("{}{}", "=".repeat(shift), new.concat())], 2);
        match find(&new, &a) {
            Resolved::Moved { start, .. } => prop_assert!(
                (start.ch as usize).abs_diff(before) <= 8, "{:?} thay vì {}", start, before),
            other => prop_assert!(false, "{:?}", other),
        }
    }

    /// Trang chưa đổi: neo nào cũng về đúng chỗ, trực tiếp và qua note.
    #[test]
    fn unchanged_text_is_always_exact(seed in 0usize..1_000, at in 0usize..900, len in 1usize..900) {
        let b = book(&[&long_page(seed, 900), &long_page(seed + 1, 900)], 3);
        let end = at + len;
        let end = if end <= 900 { pos(0, end) } else { pos(1, end - 900) };
        let a = Anchor::capture(&b, DOC, pos(0, at), end).unwrap();
        let exact = Resolved::Exact { start: a.start, end: a.end };
        prop_assert_eq!(&find(&b, &a), &exact);
        prop_assert_eq!(&find_from_note(&b, &a), &exact);
    }

    #[test]
    fn never_panics(
        text in any::<String>(), s in 0u32..50, e in 0u32..50, p in 0u32..3, p2 in 0u32..5,
        quote in any::<String>(), before in any::<String>(), rev in 0u32..3,
    ) {
        let b = Book(vec![Some((text.clone(), 1)), None, Some((format!("{quote}{text}"), 2))]);
        let got = resolve(&b, pos(p, s as usize), pos(p2, e as usize), rev, &quote, &before, &text);
        if let Resolved::Moved { start, end, score } = got {
            prop_assert!(start < end && (0.85..=1.0).contains(&score));
            prop_assert!(!chars(&b, start, end).is_empty());
        }
    }
}

#[test]
fn link_in_a_note_survives_editing_around_it() {
    let b = book(&[PAGE], 1);
    let a = select(&b, 0, "Gieo ba con xúc xắc", 0);
    let note = format!(
        "# Bài 3\r\n\r\n{}\r\n\r\nLời của mình.\r\n",
        to_markdown(&a, "GT").replace('\n', "\r\n")
    );
    let links = scan_note(&note);
    assert_eq!((links.len(), links[0].line), (1, 3));
    assert_eq!(links[0].quote, "Gieo ba con xúc xắc");
    assert!(parse_link("zbook://doc/0707070707070707?p=1").is_some());
}
