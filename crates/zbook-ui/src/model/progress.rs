//! Dữ liệu của tab Tiến độ mà danh sách trong bộ nhớ chưa có (docs/ui/system.md mục 2).

use gpui::SharedString;
use std::ops::Range;
use zbook_core::{DocId, PageIx};

/// Mục cấp 1 của mục lục PDF.
#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    pub title: SharedString,
    pub pages: Range<u32>,
}

/// Một đoạn người học đã diễn đạt, có thể còn đánh dấu vướng.
#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    pub id: i64,
    pub doc: DocId,
    pub page: PageIx,
    pub text: SharedString,
    pub said: bool,
    pub stuck: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProgressData {
    /// PDF không có mục lục thì vắng mặt.
    pub chapters: Vec<(DocId, Vec<Chapter>)>,
    pub passages: Vec<Passage>,
}

impl ProgressData {
    pub fn chapters(&self, doc: DocId) -> &[Chapter] {
        let found = self.chapters.iter().find(|c| c.0 == doc);
        found.map_or(&[], |c| &c.1)
    }

    /// Số đoạn đã diễn đạt và còn vướng trong một khoảng trang.
    pub fn counts(&self, doc: DocId, pages: Option<&Range<u32>>) -> (usize, usize) {
        let here = |p: &&Passage| p.doc == doc && pages.is_none_or(|r| r.contains(&p.page.0));
        let of =
            |f: fn(&Passage) -> bool| (self.passages.iter()).filter(here).filter(|p| f(p)).count();
        (of(|p| p.said), of(|p| p.stuck))
    }
}

/// Phần của `read` nằm trong `pages`, đếm lại từ đầu khoảng đó.
pub fn within(read: &[Range<u32>], pages: &Range<u32>) -> Vec<Range<u32>> {
    read.iter()
        .map(|r| r.start.max(pages.start)..r.end.min(pages.end))
        .filter(|r| r.start < r.end)
        .map(|r| r.start - pages.start..r.end - pages.start)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chapter_only_sees_its_own_pages() {
        assert_eq!(within(&[0..142, 172..198], &(120..159)), [0..22]);
        assert_eq!(within(&[0..142, 172..198], &(140..180)), [0..2, 32..40]);
        assert!(within(&[0..10], &(10..20)).is_empty());
    }
}
