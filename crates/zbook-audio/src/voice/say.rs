//! Chữ in thành chữ đọc: chữa những gì sea-g2p đọc sai, rồi nối từng từ in với các từ được đọc ra để tô sáng.

use crate::script::is_vietnamese;
use regex::Regex;
use std::ops::Range;
use std::sync::LazyLock;

/// Viết tắt, cách đọc tiếng Việt, cách đọc tiếng Anh. So khớp không kể hoa thường, sau khi bỏ dấu bọc ngoài.
const SHORT: &[(&str, &str, &str)] = &[
    ("e.g.", "ví dụ", "for example"),
    ("eg.", "ví dụ", "for example"),
    ("i.e.", "tức là", "that is"),
    ("ie.", "tức là", "that is"),
    ("etc.", "vân vân", "et cetera"),
    ("v.v.", "vân vân", "et cetera"),
    ("v.v", "vân vân", "et cetera"),
    ("cf.", "so sánh", "compare"),
    ("vs.", "so với", "versus"),
    ("vs", "so với", "versus"),
    ("w.r.t.", "đối với", "with respect to"),
    ("a.k.a.", "còn gọi là", "also known as"),
    ("tr.cn.", "trước công nguyên", "b c"),
    ("dr.", "doctor", "doctor"),
    ("mr.", "mister", "mister"),
    ("mrs.", "missus", "missus"),
    ("prof.", "professor", "professor"),
    ("figs.", "hình", "figures"),
    ("eqs.", "phương trình", "equations"),
    (
        "đhqghn",
        "đại học quốc gia hà nội",
        "đại học quốc gia hà nội",
    ),
    (
        "đhqg-hcm",
        "đại học quốc gia thành phố hồ chí minh",
        "đại học quốc gia thành phố hồ chí minh",
    ),
    ("đhqg", "đại học quốc gia", "đại học quốc gia"),
];

/// Chỉ là viết tắt khi đứng ngay trước một số: "p. 45", "tr. 12".
const BEFORE_NUMBER: &[(&str, &str, &str)] = &[
    ("tr.", "trang", "page"),
    ("p.", "trang", "page"),
    ("pp.", "trang", "pages"),
    ("fig.", "hình", "figure"),
    ("eq.", "phương trình", "equation"),
    ("sec.", "mục", "section"),
    ("ch.", "chương", "chapter"),
    ("chap.", "chương", "chapter"),
    ("vol.", "tập", "volume"),
    ("no.", "số", "number"),
    ("nos.", "số", "numbers"),
];

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("mẫu cố định")
}

static URL: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^(?:https?://|www\.)\S+$|^(?:[a-z0-9-]+\.)+[a-z]{2,}/\S*$|^(?:doi:)?10\.\d{4,}/\S+$")
});
/// "[12]", "[3-5]", "[1],[2]"
static CITE: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?:\[[1-9]\d{0,3}(?:[-–,;][1-9]\d{0,3})*\][,;–-]?)+$"));
static CITE_PART: LazyLock<Regex> =
    LazyLock::new(|| re(r"^[1-9]\d{0,3}(?:[-–][1-9]\d{0,3})?[,;]?$"));
/// "U.S.", "P.S": viết tắt có chấm giữa từng chữ cái.
static DOTTED: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:\p{Lu}\.){2,}\p{Lu}?$"));

/// Sau những từ này, "[1, 2]" là một khoảng số chứ không phải trích dẫn.
const INTERVAL: &[&str] = &["khoảng", "đoạn", "interval", "range", "=", "∈"];

const BULLETS: &[char] = &[
    '•', '▪', '◦', '●', '■', '□', '○', '►', '➢', '✓', '·', '*', '¶', '§',
];

fn open(c: char) -> bool {
    matches!(c, '(' | '[' | '{' | '"' | '\'' | '“' | '‘' | '«' | '„')
}

fn close(c: char) -> bool {
    matches!(
        c,
        ')' | ']' | '}' | '"' | '\'' | '”' | '’' | '»' | ',' | ';' | ':' | '?' | '!' | '…'
    )
}

pub fn has_vietnamese(words: &[&str]) -> bool {
    words.iter().any(|w| w.chars().any(is_vietnamese))
}

/// Mỗi từ in thành chuỗi đưa cho bước đổi số và ký hiệu thành chữ. Rỗng: không đọc.
pub fn prepare(words: &[&str], vietnamese: bool) -> Vec<String> {
    let pick = |vi: &str, en: &str| if vietnamese { vi } else { en }.to_owned();
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    let mut i = 0;
    while i < words.len() {
        let word = words[i];
        let before = i.checked_sub(1).map(|b| words[b].to_lowercase());
        let interval = before.as_deref().is_some_and(|w| INTERVAL.contains(&w));
        if let Some(n) = citation(&words[i..]).filter(|_| !interval) {
            // Dấu câu đứng sau chỗ trích dẫn vẫn phải ngắt giọng: "như trước [12]."
            let tail: String = words[i + n - 1]
                .chars()
                .rev()
                .take_while(|c| ".,;:?!".contains(*c))
                .collect();
            if let Some(last) = out.iter_mut().rev().find(|w| !w.is_empty())
                && !last.ends_with(|c: char| ".,;:?!".contains(c))
            {
                last.extend(tail.chars().rev());
            }
            out.extend(std::iter::repeat_n(String::new(), n));
            i += n;
            continue;
        }
        let body = word.trim_start_matches(open);
        let head = &word[..word.len() - body.len()];
        let core = body.trim_end_matches(close);
        let tail = &body[core.len()..];
        let numbered = words.get(i + 1).is_some_and(|w| {
            w.trim_start_matches(open)
                .starts_with(|c: char| c.is_ascii_digit())
        });
        let last = i + 1 == words.len();
        let lower = core.to_lowercase();
        // "et al." là hai từ in nhưng một cách đọc
        if lower == "et"
            && words
                .get(i + 1)
                .is_some_and(|w| w.trim_end_matches(close).trim_end_matches('.') == "al")
        {
            let next = words[i + 1];
            let end = if i + 2 == words.len() { "." } else { "" };
            let tail: String = next
                .chars()
                .skip_while(|c| c.is_alphabetic() || *c == '.')
                .collect();
            out.push(format!("{head}{}", pick("và", "and")));
            out.push(format!("{}{tail}{end}", pick("cộng sự", "others")));
            i += 2;
            continue;
        }
        let find = |table: &[(&str, &str, &str)]| {
            table
                .iter()
                .find(|(short, ..)| *short == lower)
                .map(|(_, vi, en)| pick(vi, en))
        };
        let said = if core.chars().all(|c| BULLETS.contains(&c)) && tail.is_empty() {
            Some(String::new())
        } else if let Some(said) = find(SHORT).or_else(|| find(BEFORE_NUMBER).filter(|_| numbered))
        {
            // Dấu chấm của chữ viết tắt cũng là dấu hết câu khi nó đứng cuối
            let stop = if last && core.ends_with('.') { "." } else { "" };
            Some(format!("{said}{stop}"))
        } else if URL.is_match(core.trim_end_matches('.')) {
            let stop = if core.ends_with('.') { "." } else { "" };
            Some(format!("{}{stop}", pick("đường dẫn", "link")))
        } else if DOTTED.is_match(core) {
            let stop = if last && core.ends_with('.') { "." } else { "" };
            Some(format!("{}{stop}", core.replace('.', "")))
        } else {
            core.strip_prefix('#')
                .filter(|rest| rest.starts_with(|c: char| c.is_alphanumeric()))
                .map(|rest| {
                    if matches!(before.as_deref(), Some("số" | "number")) {
                        rest.to_owned()
                    } else if rest.starts_with(|c: char| c.is_ascii_digit()) {
                        format!("{} {rest}", pick("số", "number"))
                    } else {
                        hashtag(rest)
                    }
                })
        };
        out.push(match said {
            Some(said) if said.is_empty() => said,
            Some(said) => format!("{head}{said}{tail}"),
            None => word.to_owned(),
        });
        i += 1;
    }
    out
}

/// Số từ của chỗ trích dẫn đứng ở đầu dãy: "[12]" là một, "[3, 5]" là hai.
fn citation(words: &[&str]) -> Option<usize> {
    let bare = |w: &str| {
        w.trim_end_matches(['.', ':', '?', '!', ',', ';'])
            .to_owned()
    };
    if CITE.is_match(&bare(words[0])) {
        return Some(1);
    }
    let first = words[0].strip_prefix('[')?;
    if !CITE_PART.is_match(first) {
        return None;
    }
    for (n, word) in words.iter().enumerate().skip(1).take(12) {
        if let Some(inner) = bare(word).strip_suffix(']') {
            return CITE_PART.is_match(inner).then_some(n + 1);
        }
        if !CITE_PART.is_match(word) {
            return None;
        }
    }
    None
}

/// "HọcMáy_cơBản" thành "Học Máy cơ Bản". Chuỗi toàn chữ hoa giữ nguyên: "#AI".
fn hashtag(tag: &str) -> String {
    let mut out = String::with_capacity(tag.len() + 4);
    let chars: Vec<char> = tag.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if c == '_' {
            out.push(' ');
            continue;
        }
        if i > 0 && c.is_uppercase() {
            let before = chars[i - 1];
            let after = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            if before.is_lowercase() || before.is_ascii_digit() || (before.is_uppercase() && after)
            {
                out.push(' ');
            }
        }
        out.push(c);
    }
    out
}

/// Các từ in `printed` được đọc thành các từ `spoken`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub printed: Range<usize>,
    pub spoken: Range<usize>,
}

/// Các từ thật sự được đọc trong chữ mà sea-g2p trả về.
pub fn spoken(normalized: &str) -> Vec<String> {
    normalized
        .replace("<en>", " ")
        .replace("</en>", " ")
        .split_whitespace()
        .map(core)
        .filter(|w| !w.is_empty())
        .collect()
}

pub fn core(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

/// Chỗ một từ in được đọc thành nhiều từ: "state-of-the-art".
pub fn joint(c: char) -> bool {
    c.is_whitespace() || "-–—/".contains(c)
}

/// Nối theo dãy con chung dài nhất: chữ thường khớp thẳng, còn "12 km/h" và "mười hai ki lô mét trên giờ" kẹp giữa hai
/// từ khớp thì thành một nhóm.
pub fn groups(prepared: &[String], spoken: &[String]) -> Vec<Group> {
    let tokens: Vec<(usize, String)> = prepared
        .iter()
        .enumerate()
        .flat_map(|(i, w)| {
            w.split(joint)
                .map(core)
                .filter(|w| !w.is_empty())
                .map(move |w| (i, w))
        })
        .collect();
    let (n, m) = (tokens.len(), spoken.len());
    let mut best = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            best[i][j] = if tokens[i].1 == spoken[j] {
                best[i + 1][j + 1] + 1
            } else {
                best[i + 1][j].max(best[i][j + 1])
            };
        }
    }
    let mut out: Vec<Group> = Vec::new();
    let mut add = |tokens: &[(usize, String)], said: Range<usize>| {
        if said.is_empty() {
            return;
        }
        let (Some(first), Some(last)) = (tokens.first(), tokens.last()) else {
            // Tiếng thêm vào không ứng với từ nào: kéo dài từ trước
            if let Some(g) = out.last_mut() {
                g.spoken.end = said.end;
            }
            return;
        };
        match out.last_mut() {
            Some(g) if g.printed.end > first.0 => {
                g.printed.end = last.0 + 1;
                g.spoken.end = said.end;
            }
            _ => out.push(Group {
                printed: first.0..last.0 + 1,
                spoken: said,
            }),
        }
    };
    let (mut i, mut j) = (0, 0);
    let (mut gap_i, mut gap_j) = (0, 0);
    while i < n && j < m {
        if tokens[i].1 == spoken[j] && best[i][j] == best[i + 1][j + 1] + 1 {
            add(&tokens[gap_i..i], gap_j..j);
            add(&tokens[i..i + 1], j..j + 1);
            (i, j) = (i + 1, j + 1);
            (gap_i, gap_j) = (i, j);
        } else if best[i + 1][j] >= best[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    add(&tokens[gap_i..], gap_j..m);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> String {
        let words: Vec<&str> = text.split(' ').collect();
        let out = prepare(&words, has_vietnamese(&words));
        assert_eq!(out.len(), words.len(), "{text}");
        let out: Vec<String> = out.into_iter().filter(|w| !w.is_empty()).collect();
        out.join(" ")
    }

    #[test]
    fn abbreviations_follow_the_sentence_language() {
        for (text, want) in [
            ("Xem tr. 45 và hình 3.", "Xem trang 45 và hình 3."),
            ("Hàm lỗi, e.g. MSE, là gì", "Hàm lỗi, ví dụ MSE, là gì"),
            ("See Fig. 3 (p. 45).", "See figure 3 (page 45)."),
            (
                "Smith et al. (2019) vs. Jones",
                "Smith and others (2019) versus Jones",
            ),
            (
                "Theo Smith et al., điều này đúng",
                "Theo Smith và cộng sự, điều này đúng",
            ),
            ("cats, dogs, etc.", "cats, dogs, et cetera."),
            ("in the U.S. and the U.K.", "in the US and the UK."),
            // "no." trước chữ thường không phải là "số"
            ("I said no. Then", "I said no. Then"),
        ] {
            assert_eq!(said(text), want);
        }
    }

    #[test]
    fn citations_links_and_marks_are_not_spelled_out() {
        for (text, want) in [
            ("như trước [12]. Sau", "như trước. Sau"),
            ("như trước [3, 5, 7-9], còn", "như trước, còn"),
            ("as in [1],[2] we", "as in we"),
            ("khoảng [1, 2] là", "khoảng [1, 2] là"),
            ("lấy [0, 1] là", "lấy [0, 1] là"),
            ("tập [a, b] là", "tập [a, b] là"),
            ("Xem https://a.vn/x?y=1. Tiếp", "Xem đường dẫn. Tiếp"),
            ("Visit github.com/x/y, now", "Visit link, now"),
            ("• Điểm một", "Điểm một"),
            (
                "Về #MachineLearning và #học_máy",
                "Về Machine Learning và học máy",
            ),
            ("Thẻ #AI số #1", "Thẻ AI số 1"),
            ("C# và F#", "C# và F#"),
        ] {
            assert_eq!(said(text), want);
        }
    }

    fn pairs(words: &str, normalized: &str) -> Vec<(String, String)> {
        let words: Vec<&str> = words.split(' ').collect();
        let said = spoken(normalized);
        groups(&prepare(&words, has_vietnamese(&words)), &said)
            .into_iter()
            .map(|g| (words[g.printed].join(" "), said[g.spoken].join(" ")))
            .collect()
    }

    fn own(p: &[(&str, &str)]) -> Vec<(String, String)> {
        p.iter().map(|(a, b)| ((*a).into(), (*b).into())).collect()
    }

    #[test]
    fn numbers_and_units_stay_one_group() {
        assert_eq!(
            pairs(
                "Đi 12 km/h [4] là nhanh.",
                "đi mười hai ki lô mét trên giờ là nhanh."
            ),
            own(&[
                ("Đi", "đi"),
                ("12 km/h", "mười hai ki lô mét trên giờ"),
                ("là", "là"),
                ("nhanh.", "nhanh"),
            ])
        );
        assert_eq!(
            pairs(
                "trong state-of-the-art là GPT-4,",
                "trong state of the art là <en>g p t</en> bốn,"
            ),
            own(&[
                ("trong", "trong"),
                ("state-of-the-art", "state of the art"),
                ("là", "là"),
                ("GPT-4,", "g p t bốn"),
            ])
        );
    }

    #[test]
    fn groups_never_overlap() {
        let g = groups(
            &["một-hai".into(), "ba".into(), "bốn".into()],
            &spoken("một x ba y bốn z"),
        );
        for w in g.windows(2) {
            assert!(
                w[0].printed.end <= w[1].printed.start && w[0].spoken.end == w[1].spoken.start,
                "{g:?}"
            );
        }
        assert!(groups(&[], &spoken("a b")).is_empty());
        assert!(groups(&["".into()], &[]).is_empty());
    }
}
