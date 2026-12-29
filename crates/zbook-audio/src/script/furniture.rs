//! Đầu trang, chân trang và số trang: tìm bằng cách so mỗi trang với các trang lân cận, không cần model.

use super::page::{Line, Page};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// Số hàng xét ở mỗi mép.
const DEPTH: usize = 3;
/// So với bao nhiêu trang trước và sau.
const WINDOW: usize = 8;
/// Mép trên và mép dưới của trang.
const ZONE: f32 = 0.17;
/// Hai hàng giống nhau từ mức này thì coi là lặp.
const SAME: f32 = 0.85;

static DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").expect("mẫu cố định"));
static FIRST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{1,4})(.?.?)").expect("mẫu cố định"));
static LAST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[^\d.,])(\d{1,4})$").expect("mẫu cố định"));

/// Các dòng ngang hàng nhau.
#[derive(Clone, Debug)]
pub struct Row {
    pub lines: Vec<usize>,
    pub y0: f32,
    pub y1: f32,
    pub text: String,
}

pub fn rows(lines: &[Line], skip: &HashSet<usize>) -> Vec<Row> {
    let mut order: Vec<usize> = (0..lines.len()).filter(|i| !skip.contains(i)).collect();
    order.sort_by(|&a, &b| lines[a].rect[1].total_cmp(&lines[b].rect[1]));
    let mut out: Vec<Row> = Vec::new();
    for i in order {
        let [_, y0, _, y1] = lines[i].rect;
        let mid = (y0 + y1) / 2.0;
        match out.last_mut().filter(|r| r.y0 <= mid && mid <= r.y1) {
            Some(r) => {
                r.lines.push(i);
                r.y1 = r.y1.max(y1);
            }
            None => out.push(Row {
                lines: vec![i],
                y0,
                y1,
                text: String::new(),
            }),
        }
    }
    for r in &mut out {
        r.lines
            .sort_by(|&a, &b| lines[a].rect[0].total_cmp(&lines[b].rect[0]));
        let texts: Vec<&str> = r.lines.iter().map(|&i| lines[i].text.as_str()).collect();
        r.text = texts.join(" ");
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Number {
    Arabic(i32),
    Roman(i32),
}

impl Number {
    fn value(self) -> i32 {
        match self {
            Self::Arabic(v) | Self::Roman(v) => v,
        }
    }

    /// Độ lệch giữa số in trên trang và số thứ tự trang.
    fn shift(self, page: usize) -> Self {
        let page = page as i32;
        match self {
            Self::Arabic(v) => Self::Arabic(v - page),
            Self::Roman(v) => Self::Roman(v - page),
        }
    }
}

const TRIM: &[char] = &[' ', '|', '·', '•', '-', '–', '—', '.'];

fn norm(text: &str) -> Vec<char> {
    let low = text.to_lowercase();
    DIGITS
        .replace_all(&low, "#")
        .trim_matches(TRIM)
        .chars()
        .collect()
}

/// Số ở đầu hoặc cuối hàng, có thể dính chữ; hoặc số La Mã đứng một mình.
fn numbers(text: &str) -> Vec<Number> {
    let s = text.trim_matches(|c| TRIM.contains(&c) || "[]()".contains(c));
    let mut out = Vec::new();
    if let Some(m) = FIRST.captures(s) {
        let mut next = m[2].chars();
        let decimal = matches!(next.next(), Some('.' | ','))
            && next.next().is_some_and(|c| c.is_ascii_digit());
        if !m[2].starts_with(|c: char| c.is_ascii_digit()) && !decimal {
            out.extend(m[1].parse().ok().map(Number::Arabic));
        }
    }
    if let Some(m) = LAST.captures(s) {
        let v = m[1].parse().ok().map(Number::Arabic);
        out.extend(v.filter(|v| !out.contains(v)));
    }
    if s.len() < 8 {
        out.extend(roman(&s.to_lowercase()).map(Number::Roman));
    }
    out
}

fn roman(s: &str) -> Option<i32> {
    let digits: Option<Vec<i32>> = s
        .chars()
        .map(|c| {
            Some(match c {
                'i' => 1,
                'v' => 5,
                'x' => 10,
                'l' => 50,
                'c' => 100,
                'd' => 500,
                'm' => 1000,
                _ => return None,
            })
        })
        .collect();
    let d = digits.filter(|d| !d.is_empty())?;
    let less = |i: usize| d.get(i + 1).is_some_and(|n| *n > d[i]);
    Some(
        (0..d.len())
            .map(|i| if less(i) { -d[i] } else { d[i] })
            .sum(),
    )
}

struct Edge<'a> {
    row: &'a Row,
    top: bool,
    /// Thứ tự tính từ mép.
    depth: usize,
    key: Vec<char>,
    numbers: Vec<Number>,
}

/// Với mỗi trang, số thứ tự các dòng là đầu trang, chân trang hoặc số trang.
pub fn furniture(pages: &[Page]) -> Vec<HashSet<usize>> {
    let none = HashSet::new();
    let all: Vec<Vec<Row>> = pages.iter().map(|p| rows(&p.lines, &none)).collect();
    let edges: Vec<Vec<Edge<'_>>> = all.iter().map(|r| edges_of(r)).collect();
    let mut shifts: HashMap<Number, usize> = HashMap::new();
    // Hai trang sách trên một trang PDF: số tăng 2 mỗi trang
    let mut double: HashMap<i32, usize> = HashMap::new();
    for (p, page) in edges.iter().enumerate() {
        for n in page.iter().flat_map(|e| &e.numbers) {
            *shifts.entry(n.shift(p)).or_default() += 1;
            if let Number::Arabic(v) = n {
                *double.entry(v - 2 * p as i32).or_default() += 1;
            }
        }
    }
    let count = pages.len() as f32;
    let need = (count * 0.03).max(3.0);
    let need_double = (count * 0.2).max(3.0);
    let is_page_number = |p: usize, n: &Number| {
        shifts.get(&n.shift(p)).is_some_and(|&c| c as f32 >= need)
            || matches!(n, Number::Arabic(_))
                && double
                    .get(&(n.value() - 2 * p as i32))
                    .is_some_and(|&c| c as f32 >= need_double)
    };
    edges
        .iter()
        .enumerate()
        .map(|(p, page)| {
            page.iter()
                .filter(|e| {
                    let letters = e.row.text.chars().filter(|c| c.is_alphabetic()).count();
                    let alone = letters <= 2 || matches!(e.numbers.first(), Some(Number::Roman(_)));
                    let numbered = e.numbers.iter().any(|n| is_page_number(p, n));
                    numbered && (alone || e.depth == 0) || repeats(&edges, p, e) >= 2
                })
                .flat_map(|e| e.row.lines.iter().copied())
                .collect()
        })
        .collect()
}

fn edges_of(rows: &[Row]) -> Vec<Edge<'_>> {
    let edge = |row, top, depth| Edge {
        row,
        top,
        depth,
        key: norm(&row.text),
        numbers: numbers(&row.text),
    };
    let top = rows
        .iter()
        .take(DEPTH)
        .enumerate()
        .filter(|(_, r)| r.y1 < ZONE);
    let bottom = rows
        .iter()
        .rev()
        .take(DEPTH)
        .enumerate()
        .filter(|(_, r)| r.y0 > 1.0 - ZONE);
    top.map(|(i, r)| edge(r, true, i))
        .chain(bottom.map(|(i, r)| edge(r, false, i)))
        .collect()
}

/// Số trang lân cận có hàng giống hệt ở cùng độ cao.
fn repeats(edges: &[Vec<Edge<'_>>], page: usize, e: &Edge<'_>) -> usize {
    if e.key.len() < 2 {
        return 0;
    }
    let near = page.saturating_sub(WINDOW)..(page + WINDOW + 1).min(edges.len());
    near.filter(|&q| q != page)
        .filter(|&q| {
            edges[q].iter().any(|o| {
                o.top == e.top
                    && (o.row.y0 - e.row.y0).abs() < 0.012
                    && ratio(&e.key, &o.key) >= SAME
            })
        })
        .count()
}

/// Độ giống nhau: hai lần chuỗi con chung dài nhất chia tổng độ dài.
fn ratio(a: &[char], b: &[char]) -> f32 {
    let total = (a.len() + b.len()) as f32;
    if 2.0 * a.len().min(b.len()) as f32 / total < SAME {
        return 0.0;
    }
    let mut row = vec![0u32; b.len() + 1];
    for x in a {
        let mut diagonal = 0;
        for (j, y) in b.iter().enumerate() {
            let up = row[j + 1];
            row[j + 1] = if x == y { diagonal + 1 } else { up.max(row[j]) };
            diagonal = up;
        }
    }
    2.0 * row[b.len()] as f32 / total
}

#[cfg(test)]
mod tests {
    use super::super::page::tests::page;
    use super::*;

    fn removed(pages: &[Page]) -> Vec<Vec<String>> {
        let f = furniture(pages);
        pages
            .iter()
            .zip(f)
            .map(|(p, f)| {
                let mut ix: Vec<_> = f.into_iter().collect();
                ix.sort_unstable();
                ix.iter().map(|&i| p.lines[i].text.clone()).collect()
            })
            .collect()
    }

    #[test]
    fn running_titles_and_page_numbers_go_but_body_stays() {
        let pages: Vec<Page> = (0..6)
            .map(|i| {
                let number = (i + 11).to_string();
                let body = format!(
                    "Nội dung riêng của trang {}",
                    ["một", "hai", "ba", "bốn", "năm", "sáu"][i as usize]
                );
                page(
                    i,
                    &[
                        ("Chương 2. Kỳ vọng", 0.1, 0.05, 9.0),
                        (&body, 0.1, 0.4, 11.0),
                        (&number, 0.5, 0.95, 9.0),
                    ],
                )
            })
            .collect();
        for (i, r) in removed(&pages).iter().enumerate() {
            assert_eq!(r, &["Chương 2. Kỳ vọng".to_owned(), (i + 11).to_string()]);
        }
    }

    #[test]
    fn roman_numbers_and_spreads() {
        assert_eq!(roman("xiv"), Some(14));
        assert_eq!(roman("abc"), None);
        assert_eq!(numbers("12.5 kg"), []);
        assert_eq!(numbers("Kỳ vọng 31"), [Number::Arabic(31)]);
        let pages: Vec<Page> = (0..5)
            .map(|i| {
                let (l, r) = ((10 + 2 * i).to_string(), (11 + 2 * i).to_string());
                page(
                    i,
                    &[
                        ("Chữ", 0.1, 0.4, 11.0),
                        (&l, 0.1, 0.95, 9.0),
                        (&r, 0.9, 0.95, 9.0),
                    ],
                )
            })
            .collect();
        assert!(removed(&pages).iter().all(|r| r.len() == 2));
    }

    #[test]
    fn a_year_at_the_edge_once_is_kept() {
        let pages: Vec<Page> = (0..5)
            .map(|i| {
                page(
                    i,
                    &[(
                        ["Năm 1945", "Mùa xuân", "Hà Nội", "Đêm", "Sáng"][i as usize],
                        0.1,
                        0.05,
                        11.0,
                    )],
                )
            })
            .collect();
        assert!(removed(&pages).iter().all(Vec::is_empty));
    }
}
