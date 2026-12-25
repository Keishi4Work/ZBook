//! Dữ liệu của tab Tiến độ mà danh sách trong bộ nhớ chưa có (docs/ui/system.md mục 2).

use gpui::SharedString;
use std::ops::Range;
use zbook_core::anchor::LinkTarget;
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
    /// Chỗ của đoạn, để bấm vào là tới đúng nó.
    pub link: LinkTarget,
    /// Chữ trong sách.
    pub text: SharedString,
    /// Lời người học đã diễn đạt.
    pub said: Option<SharedString>,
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
        (of(|p| p.said.is_some()), of(|p| p.stuck))
    }
}

// Tập trang là danh sách khoảng tăng dần, không chồng và không chạm nhau.

pub fn count(ranges: &[Range<u32>]) -> u32 {
    ranges.iter().map(|r| r.end - r.start).sum()
}

/// Phần của `ranges` nằm trong `pages`.
pub fn overlap(ranges: &[Range<u32>], pages: &Range<u32>) -> Vec<Range<u32>> {
    ranges
        .iter()
        .map(|r| r.start.max(pages.start)..r.end.min(pages.end))
        .filter(|r| r.start < r.end)
        .collect()
}

/// Như [`overlap`], đếm lại từ đầu `pages`.
pub fn within(ranges: &[Range<u32>], pages: &Range<u32>) -> Vec<Range<u32>> {
    overlap(ranges, pages)
        .into_iter()
        .map(|r| r.start - pages.start..r.end - pages.start)
        .collect()
}

pub fn cut(ranges: &[Range<u32>], pages: &Range<u32>) -> Vec<Range<u32>> {
    ranges
        .iter()
        .flat_map(|r| {
            [
                r.start..r.end.min(pages.start),
                r.start.max(pages.end)..r.end,
            ]
        })
        .filter(|r| r.start < r.end)
        .collect()
}

pub fn join(ranges: &[Range<u32>], pages: &Range<u32>) -> Vec<Range<u32>> {
    let mut all: Vec<Range<u32>> = ranges.iter().chain([pages]).cloned().collect();
    all.retain(|r| r.start < r.end);
    all.sort_by_key(|r| r.start);
    let mut out: Vec<Range<u32>> = Vec::with_capacity(all.len());
    for r in all {
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_sets_stay_sorted_and_merged() {
        assert_eq!(join(&[0..5, 10..20], &(5..10)), [0..20]);
        assert_eq!(join(&[10..20], &(0..3)), [0..3, 10..20]);
        assert_eq!(join(&[0..5], &(2..3)), [0..5]);
        assert_eq!(cut(&[0..20], &(5..10)), [0..5, 10..20]);
        assert_eq!(cut(&[0..5, 10..20], &(3..12)), [0..3, 12..20]);
        assert!(cut(&[3..5], &(0..9)).is_empty());
    }

    #[test]
    fn a_chapter_only_sees_its_own_pages() {
        assert_eq!(within(&[0..142, 172..198], &(120..159)), [0..22]);
        assert_eq!(within(&[0..142, 172..198], &(140..180)), [0..2, 32..40]);
        assert!(within(&[0..10], &(10..20)).is_empty());
    }
}
