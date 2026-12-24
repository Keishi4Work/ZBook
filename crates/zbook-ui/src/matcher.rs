//! Xếp hạng tên file cho `Ctrl+P` (docs/ui/library.md, mục Mở nhanh). Thuần, không GPUI.

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use std::ops::Range;
use zbook_core::text::normalize::{Form, Normalized, normalize, normalize_str};

/// Khớp mờ chỉ thử khi câu hỏi đủ dài, để hai chữ cái không ra cả danh sách.
const FUZZY_MIN: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// Khớp từ đầu tên.
    Prefix,
    /// Khớp giữa tên.
    Inside,
    /// Khớp chữ đầu của các từ.
    Initials,
    /// Gần đúng: gõ sai hoặc sai thứ tự.
    Fuzzy,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// Vị trí trong danh sách đưa vào.
    pub index: usize,
    pub tier: Tier,
    /// Khoảng byte của chữ khớp trong tên gốc.
    pub ranges: Vec<Range<usize>>,
}

/// Danh sách đưa vào phải xếp sẵn theo lần dùng gần nhất: cùng hạng thì giữ thứ tự đó.
pub fn rank(titles: &[&str], query: &str) -> Vec<Hit> {
    let query = normalize_str(query, Form::Fold);
    let query = query.trim();
    if query.is_empty() {
        return titles
            .iter()
            .enumerate()
            .map(|(index, _)| Hit {
                index,
                tier: Tier::Prefix,
                ranges: Vec::new(),
            })
            .collect();
    }
    let folded: Vec<Normalized> = titles.iter().map(|t| normalize(t, Form::Fold)).collect();
    let mut hits: Vec<Hit> = folded
        .iter()
        .enumerate()
        .filter_map(|(index, title)| {
            let (tier, chars) = classify(&title.text, query)?;
            Some(Hit {
                index,
                tier,
                ranges: to_bytes(titles[index], title, chars),
            })
        })
        .collect();
    hits.sort_by_key(|h| h.tier);
    if hits.is_empty() && query.chars().count() >= FUZZY_MIN {
        return fuzzy(titles, &folded, query);
    }
    hits
}

fn classify(title: &str, query: &str) -> Option<(Tier, Vec<Range<u32>>)> {
    if let Some(at) = title.find(query) {
        let start = title[..at].chars().count() as u32;
        let len = query.chars().count() as u32;
        let tier = if at == 0 { Tier::Prefix } else { Tier::Inside };
        return Some((tier, vec![start..start + len]));
    }
    initials(title, query).map(|r| (Tier::Initials, r))
}

fn initials(title: &str, query: &str) -> Option<Vec<Range<u32>>> {
    let mut wanted = query.chars().filter(|c| !c.is_whitespace()).peekable();
    let mut found = Vec::new();
    let mut in_word = false;
    for (i, c) in title.chars().enumerate() {
        let word = c.is_alphanumeric();
        if word && !in_word && wanted.peek() == Some(&c) {
            wanted.next();
            found.push(i as u32..i as u32 + 1);
        }
        in_word = word;
    }
    wanted.peek().is_none().then_some(found)
}

fn fuzzy(titles: &[&str], folded: &[Normalized], query: &str) -> Vec<Hit> {
    let mut matcher = Matcher::new(Config::DEFAULT);
    let pattern = Pattern::parse(query, CaseMatching::Ignore, Normalization::Never);
    let mut scored: Vec<(u32, Hit)> = folded
        .iter()
        .enumerate()
        .filter_map(|(index, title)| {
            let mut buf = Vec::new();
            let mut at = Vec::new();
            let score =
                pattern.indices(Utf32Str::new(&title.text, &mut buf), &mut matcher, &mut at)?;
            at.sort_unstable();
            at.dedup();
            let ranges = to_bytes(
                titles[index],
                title,
                at.into_iter().map(|i| i..i + 1).collect(),
            );
            Some((
                score,
                Hit {
                    index,
                    tier: Tier::Fuzzy,
                    ranges,
                },
            ))
        })
        .collect();
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    scored.into_iter().map(|(_, hit)| hit).collect()
}

/// Khoảng ký tự trong chuỗi đã bỏ dấu, đổi về khoảng byte của tên gốc, gộp các khoảng liền nhau.
fn to_bytes(title: &str, folded: &Normalized, chars: Vec<Range<u32>>) -> Vec<Range<usize>> {
    let offsets: Vec<usize> = title
        .char_indices()
        .map(|(i, _)| i)
        .chain([title.len()])
        .collect();
    let mut out: Vec<Range<usize>> = Vec::new();
    for range in chars {
        let source = folded.to_source(range);
        let bytes = offsets[source.start as usize]..offsets[source.end as usize];
        match out.last_mut() {
            Some(last) if last.end == bytes.start => last.end = bytes.end,
            _ => out.push(bytes),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TITLES: [&str; 6] = [
        "Bài tập có lời giải",
        "Kỳ vọng có điều kiện",
        "Bài giảng tuần 5",
        "Giáo trình Xác suất",
        "Probability notes",
        "Đề thi các năm (scan)",
    ];

    fn names(query: &str) -> Vec<&'static str> {
        rank(&TITLES, query)
            .into_iter()
            .map(|h| TITLES[h.index])
            .collect()
    }

    fn marked(query: &str) -> Vec<&'static str> {
        let hit = rank(&TITLES, query).remove(0);
        hit.ranges
            .into_iter()
            .map(|r| &TITLES[hit.index][r])
            .collect()
    }

    #[test]
    fn typing_without_accents_finds_accented_names() {
        assert_eq!(names("ky vong"), ["Kỳ vọng có điều kiện"]);
        assert_eq!(marked("ky vong"), ["Kỳ vọng"]);
        assert_eq!(names("de thi"), ["Đề thi các năm (scan)"]);
        assert_eq!(marked("de"), ["Đề"]);
        assert_eq!(names("ĐỀ THI"), ["Đề thi các năm (scan)"]);
    }

    #[test]
    fn prefix_then_inside_then_initials() {
        assert_eq!(names("bai"), ["Bài tập có lời giải", "Bài giảng tuần 5"]);
        assert_eq!(names("bt"), ["Bài tập có lời giải", "Bài giảng tuần 5"]);
        assert_eq!(marked("bt"), ["B", "t"]);
        // "gi" có ở đầu "Giáo trình", ở giữa "lời giải" và "giảng"
        assert_eq!(names("gi")[0], "Giáo trình Xác suất");
    }

    #[test]
    fn decomposed_titles_mark_the_right_bytes() {
        let nfd = "Ky\u{300} vo\u{323}ng";
        let hit = rank(&[nfd], "ky vong").remove(0);
        assert_eq!(&nfd[hit.ranges[0].clone()], nfd);
    }

    #[test]
    fn fuzzy_only_as_a_last_resort() {
        assert_eq!(names("xac giao"), ["Giáo trình Xác suất"]);
        assert!(names("zq").is_empty());
        assert!(names("định lý 4.5").is_empty());
    }

    #[test]
    fn empty_query_keeps_recency() {
        assert_eq!(names("  ").len(), TITLES.len());
        assert_eq!(names("")[0], TITLES[0]);
    }
}
