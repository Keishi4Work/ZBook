//! Chọn chữ trên trang: hàm thuần trên hộp ký tự (07 mục 7.2). PDF có chữ và trang OCR dùng chung.

use super::source::{Highlight, PageText};
use std::ops::Range;
use zbook_core::PageIx;
use zbook_core::anchor::TextPos;

const UNIT: f32 = 65535.0;

/// Vùng chọn theo khe giữa các ký tự: `ch` là số ký tự đứng trước con trỏ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: TextPos,
    pub head: TextPos,
}

impl From<&Highlight> for Selection {
    fn from(mark: &Highlight) -> Self {
        Self {
            anchor: mark.start,
            head: mark.end,
        }
    }
}

impl Selection {
    pub fn is_empty(self) -> bool {
        self.anchor == self.head
    }

    pub fn at(pos: TextPos) -> Self {
        Self {
            anchor: pos,
            head: pos,
        }
    }

    pub fn ordered(self) -> (TextPos, TextPos) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }

    /// Phần nằm trên một trang có `len` ký tự. `None` khi không chạm trang này.
    pub fn on_page(self, page: PageIx, len: u32) -> Option<Range<u32>> {
        let (start, end) = self.ordered();
        if page < start.page || page > end.page {
            return None;
        }
        let from = if page == start.page { start.ch } else { 0 };
        let to = if page == end.page { end.ch } else { len };
        (from < to.min(len)).then(|| from..to.min(len))
    }
}

/// Khe chữ gần điểm `at` nhất; `at` tính theo phần của trang, `aspect` là rộng chia cao.
///
/// Dòng gần nhất được chọn trước, rồi mới tới ký tự trong dòng: rê ngoài lề vẫn chọn đúng dòng đang ngang tay.
pub fn hit(text: &PageText, at: [f32; 2], aspect: f32) -> Option<u32> {
    let [x, y] = [at[0] * UNIT, at[1] * UNIT];
    let away = |v: f32, a: u16, b: u16| (f32::from(a) - v).max(v - f32::from(b)).max(0.0);
    let (ix, b) = text
        .boxes
        .iter()
        .enumerate()
        .filter(|(i, _)| text.chars.get(*i).is_some_and(|c| *c != '\n'))
        .min_by(|(_, a), (_, b)| {
            // Lệch dọc đắt gấp bốn lệch ngang, nhưng cột bên kia vẫn xa hơn dòng ngay cạnh.
            let cost = |r: &[u16; 4]| away(x, r[0], r[2]) * aspect + away(y, r[1], r[3]) * 4.0;
            cost(a).total_cmp(&cost(b))
        })?;
    let middle = (f32::from(b[0]) + f32::from(b[2])) / 2.0;
    Some(ix as u32 + u32::from(x > middle))
}

/// Điểm có nằm trong một khung của đoạn không.
pub fn contains(text: &PageText, range: Range<u32>, [x, y]: [f32; 2]) -> bool {
    line_rects(text, range)
        .iter()
        .any(|r| (r[0]..=r[2]).contains(&x) && (r[1]..=r[3]).contains(&y))
}

/// Từ chứa khe `ch`: nhấn đúp.
pub fn word_at(text: &PageText, ch: u32) -> Range<u32> {
    let is_word = |i: usize| text.chars.get(i).is_some_and(|c| c.is_alphanumeric());
    span_at(text, ch, is_word)
}

/// Dòng chứa khe `ch`: nhấn ba lần.
pub fn line_at(text: &PageText, ch: u32) -> Range<u32> {
    span_at(text, ch, |i| text.chars.get(i).is_some_and(|c| *c != '\n'))
}

fn span_at(text: &PageText, ch: u32, inside: impl Fn(usize) -> bool) -> Range<u32> {
    let at = (ch as usize).min(text.chars.len());
    let start = (0..at)
        .rev()
        .take_while(|i| inside(*i))
        .last()
        .unwrap_or(at);
    let end = (at..text.chars.len())
        .take_while(|i| inside(*i))
        .last()
        .map_or(at, |i| i + 1);
    start as u32..end as u32
}

/// Khung của vùng chọn, mỗi dòng một khung, theo phần của trang.
pub fn line_rects(text: &PageText, range: Range<u32>) -> Vec<[f32; 4]> {
    let mut out = Vec::new();
    let mut line: Option<[u16; 4]> = None;
    for i in range.start as usize..range.end as usize {
        let (Some(ch), Some(b)) = (text.chars.get(i), text.boxes.get(i)) else {
            break;
        };
        if *ch == '\n' {
            out.extend(line.take());
            continue;
        }
        line = Some(match line {
            // PDF nhiều cột đôi khi thiếu ký tự xuống dòng: nhảy hẳn sang độ cao khác thì là dòng mới.
            Some(l) if b[1] < l[3] && b[3] > l[1] => [
                l[0].min(b[0]),
                l[1].min(b[1]),
                l[2].max(b[2]),
                l[3].max(b[3]),
            ],
            Some(l) => {
                out.push(l);
                *b
            }
            None => *b,
        });
    }
    out.extend(line);
    out.into_iter()
        .map(|r| r.map(|v| f32::from(v) / UNIT))
        .collect()
}

pub fn selected_text<'a>(
    selection: Selection,
    page_text: impl Fn(PageIx) -> Option<&'a PageText>,
) -> String {
    let (start, end) = selection.ordered();
    let mut out = String::new();
    for page in (start.page.0..=end.page.0).map(PageIx) {
        let Some(text) = page_text(page) else {
            continue;
        };
        if let Some(r) = selection.on_page(page, text.chars.len() as u32) {
            out.extend(&text.chars[r.start as usize..r.end as usize]);
        }
    }
    out.trim_end_matches('\n').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hai dòng "ab" và "cd", mỗi ký tự rộng 0,1 trang và cao 0,1 trang.
    fn page() -> PageText {
        let cell = |col: u16, row: u16| {
            let u = 6553;
            [col * u, row * 2 * u, (col + 1) * u, (row * 2 + 1) * u]
        };
        let end = |row: u16| [13106, row * 13106, 13106, row * 13106 + 6553];
        PageText {
            chars: "ab\ncd\n".chars().collect(),
            boxes: vec![
                cell(0, 0),
                cell(1, 0),
                end(0),
                cell(0, 1),
                cell(1, 1),
                end(1),
            ],
        }
    }

    fn pos(page: u32, ch: u32) -> TextPos {
        TextPos {
            page: PageIx(page),
            ch,
        }
    }

    #[test]
    fn hit_picks_gap_nearest_to_pointer() {
        let p = page();
        assert_eq!(hit(&p, [0.01, 0.05], 0.7), Some(0));
        assert_eq!(hit(&p, [0.09, 0.05], 0.7), Some(1));
        // Rê ra lề phải: cuối dòng, không rơi xuống dòng dưới.
        assert_eq!(hit(&p, [0.95, 0.05], 0.7), Some(2));
        assert_eq!(hit(&p, [0.95, 0.25], 0.7), Some(5));
        assert_eq!(hit(&PageText::default(), [0.5, 0.5], 0.7), None);
    }

    #[test]
    fn double_and_triple_click_spans() {
        let p = PageText {
            chars: "kỳ vọng, có\nđiều".chars().collect(),
            boxes: vec![[0; 4]; 16],
        };
        assert_eq!(word_at(&p, 4), 3..7);
        assert_eq!(word_at(&p, 0), 0..2);
        assert_eq!(word_at(&p, 7), 3..7);
        assert_eq!(line_at(&p, 4), 0..11);
        assert_eq!(line_at(&p, 16), 12..16);
    }

    #[test]
    fn rects_follow_lines() {
        let rects = line_rects(&page(), 1..4);
        assert_eq!(rects.len(), 2);
        assert!((rects[0][0] - 0.1).abs() < 0.001 && (rects[0][2] - 0.2).abs() < 0.001);
        assert!((rects[1][1] - 0.2).abs() < 0.001 && (rects[1][2] - 0.1).abs() < 0.001);
    }

    #[test]
    fn text_spans_pages_in_either_direction() {
        let p = page();
        let backwards = Selection {
            anchor: pos(1, 2),
            head: pos(0, 3),
        };
        assert_eq!(selected_text(backwards, |_| Some(&p)), "cd\nab");
        assert_eq!(backwards.on_page(PageIx(2), 6), None);
        assert_eq!(Selection::at(pos(0, 2)).on_page(PageIx(0), 6), None);
    }
}
