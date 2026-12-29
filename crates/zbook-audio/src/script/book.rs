//! Cả cuốn sách nhìn từ phía người nghe: chữ của mọi trang có ngay, vùng bố cục tới dần theo từng trang.

use super::chapters::{Chapter, chapters};
use super::furniture::furniture;
use super::page::Page;
use super::regions::{Block, Carry, Kind, Layout, blocks};
use super::sentences::{Book, Choice, Sentence, Span, sentences};
use std::collections::HashSet;
use std::ops::Range;
use zbook_pdf::OutlineItem;

/// Các câu đã chắc chắn của một dãy trang.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Passage {
    pub sentences: Vec<Sentence>,
    /// Trang đầu tiên chưa có vùng bố cục, hoặc số trang của sách. Câu dở dang ở ngay trước đó chưa nằm trong
    /// `sentences`.
    pub end: u32,
}

pub struct Script {
    pages: Vec<Page>,
    furniture: Vec<HashSet<usize>>,
    book: Book,
    layouts: Vec<Option<Layout>>,
    chapters: Vec<Chapter>,
    choice: Choice,
}

impl Script {
    pub fn new(pages: Vec<Page>, outline: &[OutlineItem], choice: Choice) -> Self {
        let furniture = furniture(&pages);
        let book = Book::learn(&pages);
        let chapters = chapters(&pages, &furniture, &book, outline);
        Self {
            layouts: vec![None; pages.len()],
            pages,
            furniture,
            book,
            chapters,
            choice,
        }
    }

    pub fn page_count(&self) -> u32 {
        self.pages.len() as u32
    }

    pub fn chapters(&self) -> &[Chapter] {
        &self.chapters
    }

    pub fn has_layout(&self, page: u32) -> bool {
        self.layouts.get(page as usize).is_some_and(Option::is_some)
    }

    pub fn set_layout(&mut self, page: u32, layout: Layout) {
        if let Some(slot) = self.layouts.get_mut(page as usize) {
            *slot = Some(layout);
        }
    }

    fn blocks(&self, pages: Range<u32>) -> Vec<(&Page, Vec<Block>)> {
        let mut carry = Carry::default();
        pages
            .map(|p| {
                let p = p as usize;
                let page = &self.pages[p];
                let layout = self.layouts[p].as_ref();
                (page, blocks(page, layout, &self.furniture[p], &mut carry))
            })
            .collect()
    }

    /// Câu từ đầu trang `from` tới hết dãy trang liền nhau đã có vùng bố cục. Đoạn vắt từ trang trước sang thì tính
    /// từ đầu câu, nếu trang trước cũng đã có.
    pub fn read(&self, from: u32) -> Passage {
        let count = self.page_count();
        let end = (from..count)
            .find(|&p| !self.has_layout(p))
            .unwrap_or(count);
        if from >= end {
            return Passage {
                sentences: Vec::new(),
                end: from.min(count),
            };
        }
        let first = if from > 0 && self.has_layout(from - 1) {
            from - 1
        } else {
            from
        };
        let mut all = sentences(&self.blocks(first..end), &self.book, self.choice);
        all.retain(|s| s.last_page() >= from);
        if end < count {
            // Đoạn cuối còn có thể nối sang trang sau, và tiêu đề cuối có thể được nối thêm tên
            let open = all
                .iter()
                .rposition(|s| s.last_page() + 1 < end)
                .map_or(0, |i| i + 1);
            let settled = all[open..]
                .iter()
                .rposition(|s| s.pause > super::Pause::Sentence);
            let keep = settled.map_or(open, |i| {
                // Bỏ trọn đoạn cuối cùng
                let last = open + i;
                all[..last]
                    .iter()
                    .rposition(|s| s.pause > super::Pause::Sentence)
                    .map_or(0, |j| j + 1)
            });
            all.truncate(keep);
        }
        Passage {
            sentences: all,
            end,
        }
    }

    /// Những chỗ của trang không được đọc, để làm mờ khi đang nghe. Rỗng khi trang chưa có vùng bố cục.
    pub fn skipped(&self, page: u32) -> Vec<Span> {
        if !self.has_layout(page) {
            return Vec::new();
        }
        let from = if page > 0 && self.has_layout(page - 1) {
            page - 1
        } else {
            page
        };
        let Some((page, blocks)) = self.blocks(from..page + 1).pop() else {
            return Vec::new();
        };
        let mut out: Vec<Span> = Vec::new();
        let silent = |b: &&Block| !self.choice.reads(b.kind) && b.kind != Kind::Formula;
        for w in blocks
            .iter()
            .filter(silent)
            .flat_map(|b| &b.words)
            .map(|&i| &page.tokens[i])
        {
            match out.last_mut() {
                Some(s) if w.chars.start >= s.chars.end && w.chars.start - s.chars.end <= 1 => {
                    s.chars.end = w.chars.end;
                }
                _ => out.push(Span {
                    page: w.page,
                    chars: w.chars.clone(),
                }),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::page::tests::page;
    use super::super::regions::Label;
    use super::super::regions::tests::layout;
    use super::*;

    const ALL: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

    fn texts(p: &Passage) -> Vec<String> {
        p.sentences.iter().map(Sentence::text).collect()
    }

    fn script() -> Script {
        let pages = vec![
            page(
                0,
                &[
                    ("Đoạn một đã xong.", 0.1, 0.1, 10.0),
                    ("Đoạn hai còn chạy", 0.1, 0.3, 10.0),
                ],
            ),
            page(
                1,
                &[
                    ("tiếp sang đây.", 0.1, 0.1, 10.0),
                    ("Rồi tới đoạn ba.", 0.1, 0.3, 10.0),
                ],
            ),
            page(2, &[("Đoạn bốn.", 0.1, 0.1, 10.0)]),
        ];
        Script::new(pages, &[], Choice::default())
    }

    #[test]
    fn only_settled_paragraphs_come_out_before_the_next_page_is_known() {
        let mut s = script();
        assert_eq!(s.read(0), Passage::default());
        s.set_layout(0, layout(&[(Label::Text, ALL)]));
        let first = s.read(0);
        assert_eq!(
            (texts(&first), first.end),
            (vec!["Đoạn một đã xong.".to_owned()], 1)
        );
        s.set_layout(1, layout(&[(Label::Text, ALL)]));
        s.set_layout(2, layout(&[(Label::Text, ALL)]));
        let all = s.read(0);
        assert_eq!(
            texts(&all),
            [
                "Đoạn một đã xong.",
                "Đoạn hai còn chạy tiếp sang đây.",
                "Rồi tới đoạn ba.",
                "Đoạn bốn.",
            ]
        );
        assert_eq!(all.end, 3);
        // Bắt đầu ở giữa thì câu vắt trang vẫn trọn
        assert_eq!(texts(&s.read(1))[0], "Đoạn hai còn chạy tiếp sang đây.");
    }

    #[test]
    fn skipped_parts_of_a_page_are_known() {
        let mut s = script();
        s.set_layout(
            0,
            layout(&[
                (Label::Text, [0.0, 0.0, 1.0, 0.2]),
                (Label::Footnote, [0.0, 0.25, 1.0, 0.4]),
            ]),
        );
        assert_eq!(
            s.skipped(0),
            [Span {
                page: 0,
                chars: 18..35
            }]
        );
        assert!(s.skipped(1).is_empty());
    }
}
