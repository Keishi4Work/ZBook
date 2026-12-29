//! Chương của sách: từ mục lục trong file nếu có, không thì tìm bằng chữ và cỡ chữ của cả sách.

use super::furniture::{Row, rows};
use super::page::Page;
use super::sentences::Book;
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;
use zbook_pdf::OutlineItem;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chapter {
    pub title: String,
    /// Trang bắt đầu, đếm từ 0.
    pub page: u32,
}

fn any_case(p: &str) -> Regex {
    RegexBuilder::new(p)
        .case_insensitive(true)
        .build()
        .expect("mẫu cố định")
}

static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    any_case(r"^(chương|chapter|phần|part|bài|phụ lục|appendix)\s*([\dIVXLC]+|[A-Z])\b(?P<r>.*)")
});
static PART: LazyLock<Regex> = LazyLock::new(|| any_case(r"^(phần|part)\b|^[IVX]+[.\s]"));
static FRONT: LazyLock<Regex> = LazyLock::new(|| {
    any_case(concat!(
        r"^\W*(lời nói đầu|lời mở đầu|(phần )?mở đầu|lời cảm ơn|kết luận|preface|introduction|foreword|conclusions?",
        r"|epilogue|acknowledge?ments?|giới thiệu|tài liệu tham khảo|references|bibliography)\W*$"
    ))
});
/// Mục của file không phải chương để nghe.
static NOT_READ: LazyLock<Regex> = LazyLock::new(|| {
    any_case(concat!(
        r"^\W*(notation|(table of )?contents|list of .*|danh mục.*|mục lục|chỉ mục|index|references|bibliography",
        r"|tài liệu tham khảo|cover|bìa|title page|half title|copyright.*)\W*$"
    ))
});
static CONTENTS_LINE: LazyLock<Regex> = LazyLock::new(|| any_case(r"(\.\s?){4,}|\s\d{1,4}$"));
static NUMBERED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{1,2})\.?\s+\p{Lu}").expect("mẫu cố định"));

/// Rỗng khi không tìm ra: người gọi tự cắt theo thời lượng.
pub fn chapters(
    pages: &[Page],
    furniture: &[HashSet<usize>],
    book: &Book,
    outline: &[OutlineItem],
) -> Vec<Chapter> {
    let mut found = from_outline(outline, pages.len());
    if found.len() < 2 {
        found = from_text(pages, furniture, book);
    }
    // Hai chương cùng trang thì giữ tên đầu
    let mut by_page = BTreeMap::new();
    for c in found {
        by_page.entry(c.page).or_insert(c.title);
    }
    by_page
        .into_iter()
        .map(|(page, title)| Chapter { title, page })
        .collect()
}

/// Cấp 1 không phải lúc nào cũng là chương: có sách mà cấp 1 là "Phần", chương nằm ở cấp 2.
fn from_outline(outline: &[OutlineItem], pages: usize) -> Vec<Chapter> {
    let top = outline.iter().map(|o| o.level).min().unwrap_or(0);
    let mut out = Vec::new();
    for (i, o) in outline.iter().enumerate() {
        let title = o.title.split_whitespace().collect::<Vec<_>>().join(" ");
        let child = outline.get(i + 1).is_some_and(|n| n.level > o.level);
        let part = |t: &str| PART.is_match(t.trim());
        let wanted = if o.level == top {
            !(child && part(&title))
        } else {
            let parent = outline[..i].iter().rev().find(|p| p.level == top);
            o.level == top + 1 && parent.is_some_and(|p| part(&p.title))
        };
        let page = o.page.map(|p| p.0).filter(|&p| (p as usize) < pages);
        if let Some(page) =
            page.filter(|_| wanted && !title.is_empty() && !NOT_READ.is_match(&title))
        {
            out.push(Chapter { title, page });
        }
    }
    out
}

struct Candidate {
    page: u32,
    kind: Clue,
    size: f32,
    title: String,
}

#[derive(Clone, PartialEq)]
enum Clue {
    /// "Chương 3", "Bài 3"…: chữ đầu, viết thường.
    Named(String),
    Front,
    Big,
}

fn from_text(pages: &[Page], furniture: &[HashSet<usize>], book: &Book) -> Vec<Chapter> {
    let body = book.body;
    let mut found: Vec<Candidate> = Vec::new();
    let mut numbered: Vec<(u32, u32, String)> = Vec::new();
    let none = HashSet::new();
    for (at, page) in pages.iter().enumerate() {
        let rows = rows(&page.lines, furniture.get(at).unwrap_or(&none));
        let lines: usize = rows.iter().map(|r| r.lines.len()).sum();
        let contents = rows
            .iter()
            .flat_map(|r| &r.lines)
            .filter(|&&i| CONTENTS_LINE.is_match(&page.lines[i].text))
            .count();
        if contents > 5 && contents as f32 > 0.4 * lines as f32 {
            continue;
        }
        let size = |r: &Row| {
            r.lines
                .iter()
                .map(|&i| page.lines[i].size)
                .fold(0.0, f32::max)
        };
        let bold = |r: &Row| r.lines.iter().any(|&i| page.lines[i].bold);
        let at = at as u32;
        for (k, r) in rows.iter().enumerate() {
            let (text, size) = (r.text.trim(), size(r));
            if let Some(m) = NUMBERED.captures(text) {
                let title = text.chars().count() < 100 && !text.ends_with(['.', ';', ',']);
                if title && size >= 1.2 * body && (bold(r) || size >= 1.3 * body) {
                    numbered.extend(m[1].parse().ok().map(|n| (at, n, text.to_owned())));
                }
            } else if let (Ok(n @ 1..=99), Some(next)) = (text.parse(), rows.get(k + 1))
                && k < 3
                && size >= 1.8 * body
            {
                numbered.push((at, n, format!("{text}. {}", next.text.trim())));
            }
        }
        for (k, r) in rows.iter().take(7).enumerate() {
            let (text, size) = (r.text.trim(), size(r));
            if r.y0 > 0.6 || text.chars().count() > 120 {
                continue;
            }
            let strong = size >= 1.15 * body || bold(r) || text == text.to_uppercase();
            let named = NAMED.captures(text).filter(|m| {
                let rest = &m["r"];
                let loud = rest.to_uppercase() == rest && rest.chars().count() > 4;
                (strong || loud)
                    && !rest.ends_with(['.', ';', ','])
                    && !rest.trim_start().starts_with(char::is_lowercase)
            });
            let letters = text.chars().filter(|c| c.is_alphabetic()).count();
            let kind = if let Some(m) = named {
                Clue::Named(m[1].to_lowercase())
            } else if FRONT.is_match(text) && strong {
                Clue::Front
            } else if size >= 1.5 * body && letters > 3 && k < 4 {
                Clue::Big
            } else {
                continue;
            };
            found.push(Candidate {
                page: at,
                title: title_of(&rows, k, &kind),
                kind,
                size,
            });
            break;
        }
    }
    choose(found, numbered)
}

/// "Chương 3" đứng một mình thì lấy thêm hàng dưới làm tên.
fn title_of(rows: &[Row], at: usize, kind: &Clue) -> String {
    let text = rows[at].text.trim();
    let alone = matches!(kind, Clue::Named(_)) && text.split_whitespace().count() <= 2;
    match rows
        .get(at + 1)
        .filter(|n| alone && n.text.chars().count() < 100)
    {
        Some(next) => format!(
            "{}. {}",
            text.trim_end_matches(['.', ':']),
            next.text.trim()
        ),
        None => text.to_owned(),
    }
}

fn choose(found: Vec<Candidate>, numbered: Vec<(u32, u32, String)>) -> Vec<Chapter> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for c in &found {
        if let Clue::Named(n) = &c.kind
            && matches!(n.as_str(), "chương" | "chapter" | "bài")
        {
            *counts.entry(n).or_default() += 1;
        }
    }
    let best = counts
        .into_iter()
        .max_by_key(|&(name, n)| (n, name))
        .filter(|&(_, n)| n >= 2);
    let best = best.map(|(name, _)| name.to_owned());
    let run = longest_run(&numbered);
    let kept: Vec<Chapter> = if let Some(name) = best {
        let extra = ["phụ lục", "appendix", "phần", "part"];
        let wanted = |c: &Candidate| match &c.kind {
            Clue::Named(n) => *n == name || extra.contains(&n.as_str()),
            Clue::Front => true,
            Clue::Big => false,
        };
        found.into_iter().filter(wanted).map(chapter).collect()
    } else if run.len() >= 4 {
        let front = found
            .into_iter()
            .filter(|c| c.kind == Clue::Front)
            .map(chapter);
        run.into_iter().chain(front).collect()
    } else {
        let mut sizes: BTreeMap<i32, usize> = BTreeMap::new();
        for c in found.iter().filter(|c| !matches!(c.kind, Clue::Named(_))) {
            *sizes.entry(c.size.round() as i32).or_default() += 1;
        }
        let top = sizes
            .into_iter()
            .rev()
            .find(|&(_, n)| n >= 3)
            .map(|(size, _)| size as f32 - 1.0);
        found
            .into_iter()
            .filter(|c| top.map_or(c.kind != Clue::Big, |top| c.size >= top))
            .map(chapter)
            .collect()
    };
    kept.into_iter()
        .filter(|c| !NOT_READ.is_match(&c.title))
        .collect()
}

fn chapter(c: Candidate) -> Chapter {
    Chapter {
        title: c.title,
        page: c.page,
    }
}

/// Chuỗi 1, 2, 3… dài nhất theo thứ tự trang.
fn longest_run(found: &[(u32, u32, String)]) -> Vec<Chapter> {
    let mut best: Vec<Chapter> = Vec::new();
    for start in (0..found.len()).filter(|&i| found[i].1 == 1) {
        let mut run: Vec<Chapter> = Vec::new();
        for (page, n, title) in &found[start..] {
            if *n as usize == run.len() + 1 {
                run.push(Chapter {
                    title: title.clone(),
                    page: *page,
                });
            }
        }
        if run.len() > best.len() {
            best = run;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::super::page::tests::page;
    use super::*;
    use zbook_core::PageIx;

    fn item(title: &str, level: u8, page: u32) -> OutlineItem {
        OutlineItem {
            title: title.into(),
            level,
            page: Some(PageIx(page)),
            y: None,
        }
    }

    fn found(pages: &[Page], outline: &[OutlineItem]) -> Vec<(u32, String)> {
        let furniture = vec![HashSet::new(); pages.len()];
        let all = chapters(pages, &furniture, &Book::learn(pages), outline);
        all.into_iter().map(|c| (c.page, c.title)).collect()
    }

    const BODY: &str = "Một dòng thân bài đủ dài để cỡ chữ này là phổ biến nhất.";

    #[test]
    fn outline_whose_top_level_is_parts_gives_the_second_level() {
        let pages: Vec<Page> = (0..9).map(|i| page(i, &[(BODY, 0.1, 0.3, 10.0)])).collect();
        let outline = [
            item("Mục lục", 0, 0),
            item("Phần I. Cơ sở", 0, 1),
            item("Xác suất", 1, 1),
            item("Biến cố", 2, 2),
            item("Biến ngẫu nhiên", 1, 3),
            item("Kết luận", 0, 8),
        ];
        let got = found(&pages, &outline);
        assert_eq!(
            got,
            [
                (1, "Xác suất".into()),
                (3, "Biến ngẫu nhiên".into()),
                (8, "Kết luận".into())
            ]
        );
    }

    #[test]
    fn named_chapters_are_found_without_an_outline() {
        let mut pages = Vec::new();
        for i in 0..12 {
            let name = format!("CHƯƠNG {}", i / 4 + 1);
            let title = ["KHÔNG GIAN MẪU", "KỲ VỌNG", "GIỚI HẠN"][i as usize / 4];
            let mut lines = vec![
                (BODY, 0.1, 0.4, 10.0),
                ("Chương 2 đã nói về điều này, xem lại.", 0.1, 0.5, 10.0),
            ];
            if i % 4 == 0 {
                lines.splice(
                    0..0,
                    [(name.as_str(), 0.4, 0.2, 14.0), (title, 0.4, 0.25, 14.0)],
                );
            }
            pages.push(page(i, &lines));
        }
        let got = found(&pages, &[]);
        assert_eq!(
            got,
            [
                (0, "CHƯƠNG 1. KHÔNG GIAN MẪU".into()),
                (4, "CHƯƠNG 2. KỲ VỌNG".into()),
                (8, "CHƯƠNG 3. GIỚI HẠN".into()),
            ]
        );
    }

    #[test]
    fn a_run_of_big_numbers_is_a_run_of_chapters() {
        let titles = ["1 Mở", "2 Đo", "7 Lạc", "3 Tính", "4 Kết"];
        let pages: Vec<Page> = (0..5)
            .map(|i| {
                page(
                    i,
                    &[(titles[i as usize], 0.1, 0.2, 18.0), (BODY, 0.1, 0.4, 10.0)],
                )
            })
            .collect();
        let got: Vec<u32> = found(&pages, &[]).into_iter().map(|c| c.0).collect();
        assert_eq!(got, [0, 1, 3, 4]);
    }
}
