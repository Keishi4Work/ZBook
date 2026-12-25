//! Phần sách người học xin tóm tắt: trang hoặc mục được gọi tên trong câu, không thì mục đang đọc.

use std::ops::Range;
use zbook_core::PageIx;
use zbook_core::verify::words;
use zbook_pdf::OutlineItem;

/// Mục bắt đầu dưới mức này của trang thì phần trên của trang vẫn thuộc mục trước.
const TOP: f32 = 0.12;
/// Tên mục trong mục lục hay thiếu số thứ tự, nên dòng trên trang được dài hơn chừng này ký tự.
const NUMBERING: usize = 12;

const UNITS: [&str; 9] = [
    "chuong", "chapter", "phan", "part", "bai", "muc", "section", "lesson", "unit",
];
const CHAPTER: [&str; 2] = ["chuong", "chapter"];
const PAGE: [&str; 5] = ["trang", "tr", "page", "pages", "pp"];
/// Đứng trước tên loại tài liệu, hoặc "này" đứng sau nó, thì là cả cuốn.
const ALL: [&str; 6] = ["ca", "toan bo", "het", "whole", "entire", "this"];
const BOOK: [&str; 9] = [
    "file", "sach", "cuon", "quyen", "tai lieu", "bai bao", "book", "document", "paper",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    /// Tên mục. `None`: chỉ là các trang liền nhau.
    pub title: Option<String>,
    pub pages: Range<u32>,
    /// Mục con, làm dàn ý.
    pub items: Vec<(String, PageIx)>,
    /// Tên mục kế tiếp, khi nó bắt đầu giữa trang cuối.
    pub next: Option<String>,
}

/// `here`: trang đang đọc và phần của trang nằm trên chỗ đó.
pub fn find(question: &str, outline: &[OutlineItem], here: (PageIx, f32), count: u32) -> Section {
    let tree = Tree::new(outline, count);
    let asked = words(question);
    if let Some(pages) = pages(&asked, count) {
        return tree.span(pages);
    }
    if is_this_page(&asked) {
        return tree.span(here.0.0..here.0.0 + 1);
    }
    if let Some(at) = tree.numbered(&asked).or_else(|| tree.named(&asked)) {
        return tree.section(at);
    }
    let chapter = asked.iter().any(|w| CHAPTER.contains(&w.as_str()));
    if !chapter && is_whole(&asked) {
        return tree.span(0..count);
    }
    match tree.at(here) {
        Some(at) if chapter => tree.section(tree.chapter(at)),
        Some(at) => tree.section(at),
        None => tree.span(here.0.0..here.0.0 + 1),
    }
}

fn is_whole(asked: &[String]) -> bool {
    let asked = format!(" {} ", asked.join(" "));
    BOOK.iter().any(|book| {
        let all = |all: &&str| asked.contains(&format!(" {all} {book} "));
        ALL.iter().any(all) || asked.contains(&format!(" {book} nay "))
    })
}

/// "trang này", "trang đang đọc", "this page".
fn is_this_page(asked: &[String]) -> bool {
    asked.windows(2).any(|w| {
        let (a, b) = (w[0].as_str(), w[1].as_str());
        a == "trang" && matches!(b, "nay" | "dang" | "hien") || a == "this" && b == "page"
    })
}

/// "trang 12", "trang 12 đến 15", "tr. 12-15".
fn pages(asked: &[String], count: u32) -> Option<Range<u32>> {
    let at = asked.iter().position(|w| PAGE.contains(&w.as_str()))?;
    let mut rest = asked[at + 1..].iter();
    let first: u32 = rest.next()?.parse().ok()?;
    let mut last = rest.next();
    if last.is_some_and(|w| matches!(w.as_str(), "den" | "toi" | "to")) {
        last = rest.next();
    }
    let last = last.and_then(|w| w.parse().ok()).unwrap_or(first);
    let pages = first.checked_sub(1)?..last.max(first).min(count);
    (!pages.is_empty()).then_some(pages)
}

struct Entry<'a> {
    title: &'a str,
    words: Vec<String>,
    level: u8,
    page: u32,
    y: f32,
}

struct Tree<'a> {
    entries: Vec<Entry<'a>>,
    count: u32,
}

impl<'a> Tree<'a> {
    fn new(outline: &'a [OutlineItem], count: u32) -> Self {
        let entry = |item: &'a OutlineItem| {
            Some(Entry {
                title: item.title.trim(),
                words: words(&item.title),
                level: item.level,
                page: item.page.filter(|p| p.0 < count)?.0,
                y: item.y.unwrap_or(0.0),
            })
        };
        let entries = outline.iter().filter_map(entry);
        let entries = entries.filter(|e| !e.title.is_empty()).collect();
        Self { entries, count }
    }

    /// Mục đầu tiên sau `at` không nằm trong nó.
    fn end(&self, at: usize) -> usize {
        let after = self.entries.iter().skip(at + 1);
        let inside = after.take_while(|e| e.level > self.entries[at].level);
        at + 1 + inside.count()
    }

    /// Các mục con trực tiếp của khoảng này.
    fn items(&self, range: Range<usize>) -> Vec<(String, PageIx)> {
        let inside = &self.entries[range];
        let level = inside.iter().map(|e| e.level).min().unwrap_or(0);
        let level = inside.iter().filter(|e| e.level == level);
        level.map(|e| (e.title.into(), PageIx(e.page))).collect()
    }

    fn section(&self, at: usize) -> Section {
        let (entry, end) = (&self.entries[at], self.end(at));
        // Có sách để mục cuối trỏ ngược lên đầu: chỗ đó không phải điểm kết thúc
        let mut later = self.entries[end..].iter();
        let next = later.find(|e| (e.page, e.y) > (entry.page, entry.y));
        let shares = |e: &&Entry| e.y > TOP || e.page == entry.page;
        let last = next.map_or(self.count, |e| e.page + u32::from(shares(&e)));
        Section {
            title: Some(entry.title.to_owned()),
            pages: entry.page..last.max(entry.page + 1),
            items: self.items(at + 1..end),
            next: next.filter(shares).map(|e| e.title.to_owned()),
        }
    }

    /// Các trang liền nhau. Dàn ý là các mục bắt đầu trong đó.
    fn span(&self, pages: Range<u32>) -> Section {
        let whole = pages == (0..self.count);
        // Cả cuốn bọc trong một mục mang tên sách thì dàn ý là các mục bên trong
        let items = match self.wrapper() {
            Some(_) if whole => self.items(1..self.entries.len()),
            _ if whole => self.items(0..self.entries.len()),
            _ => (self.entries.iter().filter(|e| pages.contains(&e.page)))
                .map(|e| (e.title.into(), PageIx(e.page)))
                .collect(),
        };
        Section {
            title: None,
            pages,
            items,
            next: None,
        }
    }

    /// Mục đầu tiên, khi nó bọc mọi mục khác.
    fn wrapper(&self) -> Option<usize> {
        (self.entries.len() > 1 && self.end(0) == self.entries.len()).then_some(0)
    }

    /// Mục chứa chỗ đang đọc: bắt đầu gần nhất mà không ở sau nó.
    fn at(&self, (page, y): (PageIx, f32)) -> Option<usize> {
        let before = |e: &Entry| (e.page, e.y) <= (page.0, y);
        let before = (self.entries.iter().enumerate()).filter(|(_, e)| before(e));
        let key = |e: &Entry| (e.page, e.y.max(0.0).to_bits());
        before.max_by_key(|(_, e)| key(e)).map(|(i, _)| i)
    }

    /// Chương chứa mục `at`.
    fn chapter(&self, at: usize) -> usize {
        let mut up = at;
        for i in (0..at).rev() {
            if self.entries[i].level < self.entries[up].level && Some(i) != self.wrapper() {
                up = i;
            }
        }
        up
    }

    /// "chương 4", "mục 4.3": số đứng ngay sau tên loại mục.
    fn numbered(&self, asked: &[String]) -> Option<usize> {
        let is_number = |w: &&String| w.chars().all(|c| c.is_ascii_digit());
        let unit = |w: &[String]| UNITS.contains(&w[0].as_str()) && is_number(&&w[1]);
        let at = asked.windows(2).position(unit)?;
        let number: Vec<_> = asked[at + 1..].iter().take_while(is_number).collect();
        let same = |e: &Entry| {
            let skip = usize::from(e.words.first().is_some_and(|w| UNITS.contains(&w.as_str())));
            let own: Vec<_> = e.words[skip..].iter().take_while(is_number).collect();
            own == number
        };
        let found = self.entries.iter().enumerate().filter(|(_, e)| same(e));
        found.min_by_key(|(_, e)| e.level).map(|(i, _)| i)
    }

    /// Câu hỏi nhắc trọn tên một mục.
    fn named(&self, asked: &[String]) -> Option<usize> {
        let asked = format!(" {} ", asked.join(" "));
        let name = |e: &Entry| {
            let number =
                |w: &&String| UNITS.contains(&w.as_str()) || w.chars().all(|c| c.is_ascii_digit());
            let words: Vec<_> = e.words.iter().skip_while(number).cloned().collect();
            let name = words.join(" ");
            (words.len() > 1 && asked.contains(&format!(" {name} "))).then_some(name.len())
        };
        let found = self.entries.iter().enumerate();
        let found = found.filter_map(|(i, e)| Some((i, name(e)?)));
        // Tên dài nhất, trùng nhau thì mục đứng trước
        found
            .max_by_key(|(i, len)| (*len, std::cmp::Reverse(*i)))
            .map(|(i, _)| i)
    }
}

impl Section {
    /// Phần chữ của trang `page` thuộc mục này.
    pub fn trim<'a>(&self, page: u32, text: &'a str) -> &'a str {
        let start = (self.title.as_deref())
            .filter(|_| page == self.pages.start)
            .and_then(|title| line_of(title, text));
        let end = (self.next.as_deref())
            .filter(|_| page + 1 == self.pages.end)
            .and_then(|title| line_of(title, text));
        let start = start.unwrap_or(0);
        &text[start..end.filter(|end| *end > start).unwrap_or(text.len())]
    }
}

/// Chỗ bắt đầu của dòng mang tên mục. Tên còn có thể nằm ở đầu trang, nên lấy dòng cuối cùng khớp.
fn line_of(title: &str, text: &str) -> Option<usize> {
    let title = words(title).concat();
    let mut from = 0;
    let mut found = None;
    for line in text.split_inclusive('\n') {
        let letters = words(line).concat();
        if !title.is_empty()
            && letters.ends_with(&title)
            && letters.len() <= title.len() + NUMBERING
        {
            found = Some(from);
        }
        from += line.len();
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> Vec<OutlineItem> {
        let item = |(level, title, page, y): (u8, &str, u32, f32)| OutlineItem {
            title: title.into(),
            level,
            page: Some(PageIx(page)),
            y: Some(y),
        };
        [
            (0, "Giáo trình xác suất", 0, 0.0),
            (1, "Chương 1. Mở đầu", 1, 0.0),
            (2, "1.1 Biến cố", 1, 0.3),
            (2, "1.2 Xác suất có điều kiện", 3, 0.5),
            (3, "Định nghĩa", 3, 0.6),
            (3, "Ví dụ", 4, 0.1),
            (1, "Chương 2. Kỳ vọng", 6, 0.05),
            (2, "2.1 Trung bình có trọng số", 6, 0.4),
            (1, "Phụ lục", 9, 0.0),
        ]
        .map(item)
        .into()
    }

    fn asked(question: &str, page: u32, y: f32) -> (Option<String>, Range<u32>, Vec<u32>) {
        let found = find(question, &book(), (PageIx(page), y), 10);
        let items = found.items.iter().map(|i| i.1.0).collect();
        (found.title, found.pages, items)
    }

    #[test]
    fn the_part_being_read_unless_another_is_named() {
        let title = |t: &str| Some(t.to_owned());
        // Đang đọc giữa trang 4: còn trong 1.2, đã qua "Ví dụ"
        assert_eq!(asked("Tóm tắt", 4, 0.5), (title("Ví dụ"), 4..6, vec![]));
        assert_eq!(
            asked("Tóm tắt", 3, 0.55),
            (title("1.2 Xác suất có điều kiện"), 3..6, vec![3, 4])
        );
        assert_eq!(
            asked("tóm tắt chương này", 4, 0.5),
            (title("Chương 1. Mở đầu"), 1..6, vec![1, 3])
        );
        for question in [
            "Tóm tắt mục 1.2",
            "summarize section 1.2",
            "tóm tắt xác suất có điều kiện giúp tôi",
        ] {
            let found = asked(question, 8, 0.0);
            assert_eq!(found.0, title("1.2 Xác suất có điều kiện"), "{question}");
        }
        assert_eq!(
            asked("tóm tắt chương 2", 0, 0.0),
            (title("Chương 2. Kỳ vọng"), 6..9, vec![6])
        );
        // Không có chương 7 thì về chương đang đọc
        assert_eq!(
            asked("tóm tắt chương 7", 7, 0.0).0,
            title("Chương 2. Kỳ vọng")
        );
    }

    #[test]
    fn pages_and_whole_books() {
        assert_eq!(
            asked("Tóm tắt trang 4-6", 0, 0.0),
            (None, 3..6, vec![3, 3, 4])
        );
        assert_eq!(asked("tóm tắt trang 8 đến 20", 0, 0.0).1, 7..10);
        assert_eq!(asked("tóm tắt trang 3", 0, 0.0), (None, 2..3, vec![]));
        for question in [
            "tóm tắt cả file",
            "Summarize this paper",
            "tóm tắt sách này",
        ] {
            let found = asked(question, 4, 0.0);
            assert_eq!(found, (None, 0..10, vec![1, 6, 9]), "{question}");
        }
        let chapter = asked("tóm tắt toàn bộ chương này", 4, 0.0);
        assert_eq!(chapter.1, 1..6);
        // Không có mục lục
        let plain = find("tóm tắt", &[], (PageIx(4), 0.2), 10);
        assert_eq!(
            (plain.title, plain.pages, plain.items),
            (None, 4..5, vec![])
        );
        // Ngoài sách thì về chỗ đang đọc
        assert_eq!(asked("tóm tắt trang 90", 9, 0.0).0, Some("Phụ lục".into()));
    }

    #[test]
    fn this_page_is_one_page() {
        for question in [
            "Tóm tắt trang này",
            "tóm tắt trang đang đọc giúp tôi",
            "summarize this page",
        ] {
            assert_eq!(asked(question, 4, 0.5).1, 4..5, "{question}");
        }
    }

    #[test]
    fn only_the_words_of_the_section_are_kept() {
        let section = find("mục 1.1", &book(), (PageIx(0), 0.0), 10);
        assert_eq!(
            (section.pages.clone(), section.next.is_some()),
            (1..4, true)
        );
        let first = "Chương 1. Mở đầu\nLời dẫn.\n1.1 Biến cố\nMột biến cố là…";
        assert_eq!(section.trim(1, first), "1.1 Biến cố\nMột biến cố là…");
        assert_eq!(section.trim(2, first), first);
        let last = "Hết 1.1.\n1.2 Xác suất có điều kiện\nKhi biết B…";
        assert_eq!(section.trim(3, last), "Hết 1.1.\n");
        assert_eq!(
            section.trim(3, "Không thấy tên mục."),
            "Không thấy tên mục."
        );
    }
}
