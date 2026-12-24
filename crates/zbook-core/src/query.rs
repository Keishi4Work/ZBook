//! Phân tích ô tìm và sinh biểu thức FTS5 (07 mục 6.2).

use crate::text::normalize::{
    Form, Token, is_invisible, line_join, normalize, normalize_str, token_slices,
};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Column {
    Body,
    Fold,
}

/// Ô tìm đã phân tích. Không bao giờ nối chữ người dùng thẳng vào cú pháp FTS5.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// Cả ô nằm trong dấu ngoặc kép: khớp chính xác, từ cuối không phải tiền tố, không chạy S3.
    pub exact: bool,
    pub terms: Vec<Term>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Term {
    /// Dạng `Form::Body`.
    pub body: String,
    /// Dạng `Form::Fold`.
    pub fold: String,
    pub has_diacritics: bool,
}

impl Query {
    pub fn parse(input: &str) -> Self {
        let (inner, exact) = match quoted(input.trim()) {
            Some(inner) => (inner, true),
            None => (input, false),
        };
        let body = normalize_str(inner, Form::Body);
        let terms = token_slices(&body)
            .map(|t| {
                let fold = normalize_str(t.text, Form::Fold);
                Term {
                    has_diacritics: fold != t.text,
                    body: t.text.to_owned(),
                    fold,
                }
            })
            .collect();
        Self { exact, terms }
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// Các cột phải hỏi theo thứ tự ưu tiên: có từ mang dấu thì `Body` rồi `Fold`, không thì chỉ `Fold`.
    /// Ô `exact` có dấu thì phải đúng dấu, nên chỉ `Body` (`docs/ui/search.md` mục 3).
    pub fn columns(&self) -> &'static [Column] {
        match (self.has_diacritics(), self.exact) {
            (false, _) => &[Column::Fold],
            (true, false) => &[Column::Body, Column::Fold],
            (true, true) => &[Column::Body],
        }
    }

    /// Cụm, từ cuối là tiền tố trừ khi `exact`. Ví dụ `fold:"ky vong co dieu k"*`.
    pub fn phrase_match(&self, col: Column) -> Option<String> {
        if self.is_empty() {
            return None;
        }
        let words: Vec<&str> = self.terms.iter().map(|t| t.get(col)).collect();
        Some(fts_phrase(col, &words.join(" "), !self.exact))
    }

    /// `AND` các từ (bước S3), từ cuối vẫn là tiền tố. `None` khi `exact` hoặc dưới 2 từ.
    pub fn all_terms_match(&self, col: Column) -> Option<String> {
        let last = self.terms.len().checked_sub(1)?;
        if self.exact || last == 0 {
            return None;
        }
        let parts: Vec<String> = (self.terms.iter().enumerate())
            .map(|(i, t)| fts_phrase(col, t.get(col), i == last))
            .collect();
        Some(parts.join(" AND "))
    }

    /// Mọi chỗ khớp trong một trang, theo ký tự của `text` gốc, để tô sáng và cắt đoạn trích.
    /// Khớp cụm trước; không có cụm nào thì từng từ. Chỗ khớp đúng dấu có `accent_exact`.
    /// Từ cuối gõ dở thì chỉ tô phần đã gõ.
    pub fn find_in(&self, text: &str) -> Vec<Hit> {
        if self.is_empty() {
            return Vec::new();
        }
        let fold = normalize(text, Form::Fold);
        let words: Vec<Token<'_>> = token_slices(&fold.text).collect();
        let n = self.terms.len();
        let all_match = |col, words: &[Token<'_>]| {
            (words.iter().enumerate()).all(|(k, w)| self.matches(k, col, w.text))
        };
        let phrases: Vec<usize> = (0..(words.len() + 1).saturating_sub(n))
            .filter(|&i| all_match(Column::Fold, &words[i..i + n]))
            .collect();
        // (từ khớp trong trang, từ trong ô tìm)
        let mut loose: Vec<(usize, usize)> = Vec::new();
        if phrases.is_empty() && !self.exact && n > 1 {
            for (i, w) in words.iter().enumerate() {
                if let Some(k) = (0..n).find(|&k| self.matches(k, Column::Fold, w.text)) {
                    loose.push((i, k));
                }
            }
        }
        if phrases.is_empty() && loose.is_empty() {
            return Vec::new();
        }

        let body = normalize_str(text, Form::Body);
        let accented: Vec<Token<'_>> = token_slices(&body).collect();
        let hit = |from: usize, to: usize, k: usize, accent_exact: bool, phrase: bool| {
            let end = if self.is_prefix(k) {
                words[to].range.start + self.terms[k].fold.chars().count() as u32
            } else {
                words[to].range.end
            };
            Hit {
                range: fold.to_source(words[from].range.start..end),
                accent_exact,
                phrase,
            }
        };
        if !loose.is_empty() {
            return (loose.into_iter())
                .map(|(i, k)| {
                    let word = accented.get(i).map_or("", |w| w.text);
                    let same = |k| self.matches(k, Column::Body, word);
                    hit(i, i, k, (0..n).any(same), false)
                })
                .collect();
        }

        // Cụm có thể gối lên nhau ("kỳ kỳ" trong "ky kỳ kỳ"): chọn chỗ đúng dấu trước.
        let (exact, near): (Vec<usize>, Vec<usize>) = (phrases.into_iter())
            .partition(|&i| (accented.get(i..i + n)).is_some_and(|w| all_match(Column::Body, w)));
        let mut picked: Vec<(usize, bool)> = Vec::new();
        for i in exact {
            if picked.last().is_none_or(|p| p.0 + n <= i) {
                picked.push((i, true));
            }
        }
        if !(self.exact && self.has_diacritics()) {
            for i in near {
                let at = picked.partition_point(|p| p.0 < i);
                let free_before = at == 0 || picked[at - 1].0 + n <= i;
                if free_before && picked.get(at).is_none_or(|p| i + n <= p.0) {
                    picked.insert(at, (i, false));
                }
            }
        }
        (picked.into_iter())
            .map(|(i, same)| hit(i, i + n - 1, n - 1, same, true))
            .collect()
    }

    fn has_diacritics(&self) -> bool {
        self.terms.iter().any(|t| t.has_diacritics)
    }

    fn is_prefix(&self, k: usize) -> bool {
        !self.exact && k + 1 == self.terms.len()
    }

    /// Từ thứ `k` của ô tìm có khớp `word` không, đúng như FTS5 khớp.
    fn matches(&self, k: usize, col: Column, word: &str) -> bool {
        let term = self.terms[k].get(col);
        if self.is_prefix(k) {
            word.starts_with(term)
        } else {
            word == term
        }
    }
}

impl Term {
    fn get(&self, col: Column) -> &str {
        match col {
            Column::Body => &self.body,
            Column::Fold => &self.fold,
        }
    }
}

/// Phần trong ngoặc kép nếu cả ô nằm trong đúng một cặp ngoặc.
fn quoted(s: &str) -> Option<&str> {
    let is_quote = |c: char| matches!(c, '"' | '“' | '”' | '„');
    let inner = s.strip_prefix(is_quote)?.strip_suffix(is_quote)?;
    (!inner.contains(is_quote)).then_some(inner)
}

fn fts_phrase(col: Column, words: &str, prefix: bool) -> String {
    let col = match col {
        Column::Body => "body",
        Column::Fold => "fold",
    };
    let star = if prefix { "*" } else { "" };
    format!("{col}:\"{}\"{star}", words.replace('"', "\"\""))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub range: Range<u32>,
    pub accent_exact: bool,
    /// Khớp cả cụm (true) hay chỉ một từ của ô tìm (false).
    pub phrase: bool,
}

/// Đoạn trích quanh một chỗ khớp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snippet {
    /// Một dòng, `\n` đã thành dấu cách, có `…` ở đầu hoặc cuối khi bị cắt.
    pub text: String,
    /// Khoảng ký tự trong `text` cần tô.
    pub marks: Vec<Range<u32>>,
}

/// Cắt khoảng `width` ký tự quanh `hits[focus]`, không cắt giữa từ. Chỗ khớp nằm gần đầu đoạn để còn
/// thấy được khi danh sách hẹp.
pub fn snippet(text: &str, hits: &[Hit], focus: usize, width: usize) -> Snippet {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let hit = hits.get(focus).map_or(0..0, |h| {
        let start = (h.range.start as usize).min(len);
        start..(h.range.end as usize).clamp(start, len)
    });

    let lead = (width / 4).min(width.saturating_sub(hit.len()));
    let mut from = hit.start.saturating_sub(lead);
    if from > 0 {
        from = (from..hit.start)
            .find(|&p| chars[p - 1].is_whitespace())
            .or_else(|| (from..hit.start).find(|&p| !splits_word(&chars, p)))
            .unwrap_or(hit.start);
    }
    let mut to = (from + width).clamp(hit.end, len);
    if to < len {
        to = (hit.end.max(from + 1)..=to)
            .rev()
            .find(|&p| chars[p].is_whitespace())
            .or_else(|| (hit.end..=to).rev().find(|&p| !splits_word(&chars, p)))
            .unwrap_or(to);
    }
    while from < to && chars[from].is_whitespace() {
        from += 1;
    }
    while to > from && chars[to - 1].is_whitespace() {
        to -= 1;
    }

    let mut out: Vec<char> = Vec::with_capacity(to - from + 2);
    if chars[..from].iter().any(|c| !c.is_whitespace()) {
        out.push('…');
    }
    // Vị trí trong `out` của từng ký tự từ `from` đến `to`.
    let mut at: Vec<u32> = Vec::with_capacity(to - from + 1);
    let mut i = from;
    while i < to {
        let next = line_join(&chars, i).filter(|j| *j <= to);
        let skip = next.is_some() || is_invisible(chars[i]);
        let end = next.unwrap_or(i + 1);
        at.resize(end - from, out.len() as u32);
        if !skip {
            if !chars[i].is_whitespace() {
                out.push(chars[i]);
            } else if out.last().is_some_and(|c| *c != ' ') {
                out.push(' ');
            }
        }
        i = end;
    }
    at.push(out.len() as u32);
    if chars[to..].iter().any(|c| !c.is_whitespace()) {
        out.push('…');
    }

    let marks = (hits.iter())
        .filter_map(|h| {
            let start = (h.range.start as usize).clamp(from, to) - from;
            let end = (h.range.end as usize).clamp(from, to) - from;
            let mark = at[start]..at[end];
            (mark.start < mark.end).then_some(mark)
        })
        .collect();
    Snippet {
        text: out.into_iter().collect(),
        marks,
    }
}

fn splits_word(chars: &[char], p: usize) -> bool {
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric());
    word(chars.get(p.wrapping_sub(1))) && word(chars.get(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// Chữ gốc của từng chỗ khớp.
    fn hits(query: &str, text: &str) -> Vec<(String, bool, bool)> {
        let chars: Vec<char> = text.chars().collect();
        (Query::parse(query).find_in(text).into_iter())
            .map(|h| {
                let s = &chars[h.range.start as usize..h.range.end as usize];
                (s.iter().collect(), h.accent_exact, h.phrase)
            })
            .collect()
    }

    fn texts(query: &str, text: &str) -> Vec<String> {
        hits(query, text).into_iter().map(|h| h.0).collect()
    }

    #[test]
    fn parses_terms() {
        let q = Query::parse("  Kỳ vọng, có-điều ");
        assert!(!q.exact);
        let bodies: Vec<_> = q.terms.iter().map(|t| t.body.as_str()).collect();
        assert_eq!(bodies, ["kỳ", "vọng", "có", "điều"]);
        assert_eq!(q.terms[3].fold, "dieu");
        assert!(q.terms[3].has_diacritics);
        assert!(!Query::parse("ky vong").terms[0].has_diacritics);

        for (input, exact) in [
            ("\"kỳ vọng\"", true),
            (" “kỳ vọng” ", true),
            ("\"kỳ vọng", false),
            ("\"kỳ\" \"vọng\"", false),
            ("kỳ vọng", false),
        ] {
            let q = Query::parse(input);
            assert_eq!((q.exact, q.terms.len()), (exact, 2), "{input}");
        }
        for empty in ["", "  ", "\"", "\"\"", "?!...", "*", "( ) : ^", "—“”"] {
            let q = Query::parse(empty);
            assert!(q.is_empty(), "{empty}");
            assert_eq!(q.phrase_match(Column::Fold), None);
            assert_eq!(q.all_terms_match(Column::Fold), None);
            assert!(q.find_in("chữ bất kỳ ?!").is_empty());
        }
    }

    #[test]
    fn builds_fts_expressions() {
        use Column::*;
        let q = Query::parse("ky vong co dieu k");
        assert_eq!(q.columns(), [Fold]);
        assert_eq!(
            q.phrase_match(Fold).unwrap(),
            r#"fold:"ky vong co dieu k"*"#
        );
        let q = Query::parse("Đường đi");
        assert_eq!(q.columns(), [Body, Fold]);
        assert_eq!(q.phrase_match(Body).unwrap(), r#"body:"đường đi"*"#);
        assert_eq!(
            q.all_terms_match(Fold).unwrap(),
            r#"fold:"duong" AND fold:"di"*"#
        );
        let q = Query::parse("\"đường đi\"");
        assert_eq!(q.columns(), [Body]);
        assert_eq!(q.phrase_match(Body).unwrap(), r#"body:"đường đi""#);
        assert_eq!(q.all_terms_match(Body), None);
        assert_eq!(Query::parse("một").all_terms_match(Body), None);
        // Cú pháp FTS5 trong ô tìm chỉ là chữ.
        assert_eq!(
            Query::parse(r#"a" OR body:b* NEAR(c)"#)
                .phrase_match(Fold)
                .unwrap(),
            r#"fold:"a or body b near c"*"#
        );
    }

    /// N6.
    #[test]
    fn finds_with_or_without_diacritics() {
        let text = "Kỳ vọng của X. Con đường này, không phải duong.\nKY VỌNG có điều kiện";
        assert_eq!(texts("ky vong", text), ["Kỳ vọng", "KY VỌNG"]);
        assert_eq!(texts("duong", text), ["đường", "duong"]);
        assert_eq!(
            hits("đường", text),
            [("đường".into(), true, true), ("duong".into(), false, true)]
        );
        assert_eq!(texts("\"đường\"", text), ["đường"]);
        assert_eq!(texts("\"duong\"", text), ["đường", "duong"]);
        assert_eq!(texts("kỳ vọ", text), ["Kỳ vọ", "KY VỌ"]);
        assert_eq!(texts("\"kỳ vọ\"", text), Vec::<String>::new());
        assert_eq!(texts("vong ky", "vọng kỳ, kỳ vọng"), ["vọng kỳ"]);
        assert_eq!(texts("kỳ kỳ", "ky kỳ kỳ ky ky"), ["kỳ kỳ", "ky ky"]);
    }

    #[test]
    fn phrase_needs_consecutive_words() {
        let text = "điều kiện của kỳ; vọng có\nđiều kiện";
        assert_eq!(texts("kỳ vọng", text), ["kỳ; vọng"]);
        assert_eq!(texts("có điều", text), ["có\nđiều"]);
        // Không có cụm: từng từ, theo thứ tự trong trang
        let got = hits("kiện kỳ", text);
        assert!(got.iter().all(|h| !h.2));
        assert_eq!(texts("kiện kỳ", text), ["kiện", "kỳ", "kiện"]);
        assert_eq!(texts("\"kiện kỳ\"", text), Vec::<String>::new());
        assert_eq!(
            texts("đường ray", "ray rayon duong"),
            ["ray", "ray", "duong"]
        );
    }

    #[test]
    fn finds_in_messy_source() {
        assert_eq!(texts("chuyenđổi", "sự chuyển-\nđổi số"), ["chuyển-\nđổi"]);
        assert_eq!(texts("definite", "a deﬁnite one"), ["deﬁnite"]);
        assert_eq!(texts("vọng", "ky\u{300} vo\u{323}ng."), ["vo\u{323}ng"]);
        assert_eq!(hits("vọng", "vo\u{323}ng")[0].1, true);
        assert_eq!(texts("ky", "\u{f0b7}Kỳ"), ["Kỳ"]);
    }

    fn cut(query: &str, text: &str, focus: usize, width: usize) -> (String, Vec<String>) {
        let s = snippet(text, &Query::parse(query).find_in(text), focus, width);
        let chars: Vec<char> = s.text.chars().collect();
        let marks = (s.marks.iter())
            .map(|m| {
                chars[m.start as usize..m.end as usize]
                    .iter()
                    .collect::<String>()
            })
            .collect();
        (s.text, marks)
    }

    #[test]
    fn cuts_snippets() {
        let text = "Một hai ba bốn năm sáu\nbảy tám chín mười mười-một mười-hai";
        assert_eq!(
            cut("sáu bảy", text, 0, 24),
            ("…năm sáu bảy tám chín…".into(), vec!["sáu bảy".into()])
        );
        assert_eq!(
            cut("một", text, 0, 12),
            ("Một hai ba…".into(), vec!["Một".into()])
        );
        assert_eq!(cut("một", text, 1, 400).0, text.replace('\n', " "));
        assert_eq!(cut("một", text, 1, 400).1, ["Một", "một"]);
        assert_eq!(
            cut("đổi", "sự chuyển-\nđổi", 0, 40),
            ("sự chuyển-\nđổi".replace("-\n", ""), vec![])
        );
        assert_eq!(
            cut("chuyểnđổi", "sự chuyển-\nđổi số", 0, 40).1,
            ["chuyểnđổi"]
        );
        assert_eq!(cut("x", "", 0, 40), (String::new(), vec![]));
        // Chỗ khớp dài hơn bề rộng vẫn giữ trọn
        assert_eq!(cut("hai ba bốn", text, 0, 4).1, ["hai ba bốn"]);
    }

    proptest! {
        #[test]
        fn expressions_never_leak_syntax(input in any::<String>()) {
            let q = Query::parse(&input);
            for col in [Column::Body, Column::Fold] {
                for m in [q.phrase_match(col), q.all_terms_match(col)].into_iter().flatten() {
                    // Ngoài ngoặc kép chỉ có tên cột, `*` và AND.
                    let outside: String = m.split('"').step_by(2).collect();
                    let left = outside.replace("body:", "").replace("fold:", "").replace(" AND ", "");
                    prop_assert!(left.chars().all(|c| c == '*'), "{}", m);
                }
            }
        }

        /// Từ có trong trang thì luôn tìm ra, và chỗ tô chứa đúng từ đó.
        #[test]
        fn finds_every_word(words in proptest::collection::vec("[a-zA-ZđĐàáảãạêếệôốộơớợưứự]{1,6}", 1..12), pick in 0usize..12) {
            let word = &words[pick % words.len()];
            let text = words.join(" \n");
            let lower = normalize_str(word, Form::Body);
            for q in [word.clone(), normalize_str(word, Form::Fold)] {
                let hits = Query::parse(&q).find_in(&text);
                let chars: Vec<char> = text.chars().collect();
                let found = hits.iter().any(|h| {
                    let s = &chars[h.range.start as usize..h.range.end as usize];
                    normalize_str(&s.iter().collect::<String>(), Form::Body) == lower
                });
                prop_assert!(found);
            }
        }

        #[test]
        fn snippets_stay_in_bounds(
            text in "[a-cđế \n,-]{0,80}", query in "[a-cđế ]{1,6}", focus in 0usize..4, width in 0usize..50,
        ) {
            let hits = Query::parse(&query).find_in(&text);
            let s = snippet(&text, &hits, focus, width);
            let len = s.text.chars().count() as u32;
            prop_assert!(!s.text.contains('\n'));
            prop_assert!(s.marks.iter().all(|m| m.start < m.end && m.end <= len));
            if let Some(h) = hits.get(focus) {
                prop_assert!(!s.marks.is_empty());
                prop_assert!(len as usize <= width.max(h.range.len()) + 2);
            }
        }
    }
}
