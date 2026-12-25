//! Đoạn mà một thẻ AI nói về. Chữ của trang có thể đổi khi file có bản mới hay trang được nhận dạng lại, nên đoạn được
//! tìm lại bằng chính chữ của nó, ở đúng các trang nó từng nằm.

use super::Selection;
use super::cards::find_quote;
use std::ops::Range;
use zbook_core::PageIx;
use zbook_core::anchor::TextPos;

pub(super) struct About {
    /// Mỗi trang một phần, theo thứ tự. Luôn có ít nhất một.
    parts: Vec<Part>,
}

struct Part {
    page: PageIx,
    /// `None`: lúc chọn chưa đọc được chữ của trang này, nên chữ đổi rồi thì không có gì để tìm lại.
    text: Option<String>,
    at: Range<u32>,
    found: bool,
}

impl About {
    pub fn new<'a>(at: Selection, chars: impl Fn(PageIx) -> Option<&'a [char]>) -> Self {
        let (start, end) = at.ordered();
        let part = |page| {
            let (page, chars) = (PageIx(page), chars(PageIx(page)));
            let from = if page == start.page { start.ch } else { 0 };
            let to = if page == end.page { end.ch } else { u32::MAX };
            let (text, at) = match chars {
                Some(chars) => take(chars, &(from..to)),
                None => (None, from..to),
            };
            Part {
                page,
                text,
                at,
                found: true,
            }
        };
        let parts = (start.page.0..=end.page.0).map(part).collect();
        Self { parts }
    }

    /// `None`: chưa thấy đủ đoạn trong chữ hiện tại.
    pub fn place(&self) -> Option<Selection> {
        let (first, last) = (self.parts.first()?, self.parts.last()?);
        let at = |part: &Part, ch| TextPos {
            page: part.page,
            ch,
        };
        (self.parts.iter().all(|p| p.found)).then(|| Selection {
            anchor: at(first, first.at.start),
            head: at(last, last.at.end),
        })
    }

    /// Trang chứa đầu đoạn, theo lần cuối còn thấy nó.
    pub fn page(&self) -> PageIx {
        self.parts[0].page
    }

    /// Các trang cần có chữ mới tìm lại được đoạn.
    pub fn missing(&self) -> impl Iterator<Item = PageIx> {
        self.parts.iter().filter(|p| !p.found).map(|p| p.page)
    }

    /// File có bản mới: chữ cũ không còn làm chứng được nữa.
    pub fn lose(&mut self) {
        self.parts.iter_mut().for_each(|p| p.found = false);
    }

    /// Chữ của trang vừa được đọc. `true`: chỗ của đoạn đã khác lần trước.
    pub fn follow(&mut self, page: PageIx, chars: &[char]) -> bool {
        let (was, last) = (self.place(), self.parts.len() - 1);
        for (i, part) in self.parts.iter_mut().enumerate() {
            if part.page != page {
                continue;
            }
            let now = take(chars, &part.at);
            let Some(text) = &part.text else {
                if part.found {
                    (part.text, part.at) = now;
                }
                continue;
            };
            // Đoạn qua trang thì mỗi phần phải chạm mép trang, nếu không ở giữa đã có chữ lạ chen vào
            let blank = |chars: &[char]| chars.iter().all(|c| c.is_whitespace());
            let whole = |at: &Range<u32>| {
                (i == last || blank(&chars[at.end as usize..]))
                    && (i == 0 || blank(&chars[..at.start as usize]))
            };
            if part.found && now.0.as_ref() == Some(text) && whole(&now.1) {
                continue;
            }
            // Phần không có chữ (trang ảnh, hay đoạn chạm mép trang) thì không có gì để tìm, miễn là chỗ đó vẫn trống
            if text.trim().is_empty() {
                let (from, to) = (now.1.start as usize, now.1.end as usize);
                let from = if i == 0 { from } else { 0 };
                let to = if i == last { to } else { chars.len() };
                part.found = blank(&chars[from..to]);
                if part.found {
                    (part.text, part.at) = now;
                }
                continue;
            }
            let found = find_quote(chars, text, part.at.start).filter(whole);
            part.found = found.is_some();
            if let Some(at) = found {
                (part.text, part.at) = take(chars, &at);
            }
        }
        self.place() != was
    }
}

/// Chữ trong một khoảng, và khoảng đó sau khi cắt cho vừa trang.
fn take(chars: &[char], at: &Range<u32>) -> (Option<String>, Range<u32>) {
    let end = (at.end as usize).min(chars.len());
    let start = (at.start as usize).min(end);
    let text = chars[start..end].iter().collect();
    (Some(text), start as u32..end as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(text: &str) -> Vec<char> {
        text.chars().collect()
    }

    fn select(from: (u32, u32), to: (u32, u32)) -> Selection {
        let at = |(page, ch)| TextPos {
            page: PageIx(page),
            ch,
        };
        Selection {
            anchor: at(from),
            head: at(to),
        }
    }

    #[test]
    fn a_passage_is_followed_by_its_words() {
        let old = page("Một Hai câu ở đây");
        let mut about = About::new(select((2, 4), (2, 11)), |_| Some(&old));
        // Trang khác, hoặc chữ vẫn ở chỗ cũ
        assert!(!about.follow(PageIx(1), &page("khác hẳn")));
        assert!(!about.follow(PageIx(2), &page("Một Hai câu, thêm")));
        assert!(about.follow(PageIx(2), &page("Thêm vào. Một Hai\ncâu ở đây")));
        assert_eq!(about.place(), Some(select((2, 14), (2, 21))));
        assert!(about.follow(PageIx(2), &page("bỏ rồi")));
        assert_eq!(about.place(), None);
        assert!(!about.follow(PageIx(2), &page("vẫn không có")));
        assert!(about.follow(PageIx(2), &page("Hai câu")));
        assert_eq!(about.place(), Some(select((2, 0), (2, 7))));
    }

    #[test]
    fn a_passage_over_two_pages_stays_whole() {
        let (one, two) = (page("đầu trang. Câu bắt đầu\n"), page("rồi hết. Câu sau"));
        let chars = |page: PageIx| Some(if page.0 == 2 { &*one } else { &*two });
        let selection = select((2, 11), (3, 8));
        let mut about = About::new(selection, chars);
        about.lose();
        assert_eq!(about.missing().collect::<Vec<_>>(), [PageIx(2), PageIx(3)]);
        assert!(!about.follow(PageIx(2), &one), "còn nửa sau");
        assert!(about.follow(PageIx(3), &two));
        assert_eq!(about.place(), Some(selection));
        // Có câu mới chen vào giữa hai nửa: không còn là đoạn đó
        assert!(about.follow(PageIx(2), &page("đầu trang. Câu bắt đầu xen vào")));
        assert_eq!(about.place(), None);
    }

    #[test]
    fn a_page_without_words_does_not_lose_the_passage() {
        let (one, two) = (page("Trước hình"), page("sau hình"));
        let chars = |page: PageIx| match page.0 {
            2 => Some(&*one),
            4 => Some(&*two),
            _ => Some(&[] as &[char]),
        };
        let mut about = About::new(select((2, 0), (4, 3)), chars);
        about.lose();
        for ix in 2..5 {
            about.follow(PageIx(ix), chars(PageIx(ix)).unwrap());
        }
        assert_eq!(about.place(), Some(select((2, 0), (4, 3))));
        // Trang giữa chưa đọc kịp lúc chọn: lấy cả trang khi chữ tới
        let mut about = About::new(select((2, 0), (4, 3)), |page| match page.0 {
            3 => None,
            _ => chars(page),
        });
        let middle = page("chữ của trang giữa");
        about.follow(PageIx(3), &middle);
        about.lose();
        for (ix, text) in [(2, &one), (3, &middle), (4, &two)] {
            about.follow(PageIx(ix), text);
        }
        assert!(about.place().is_some());
    }

    #[test]
    fn words_added_where_there_were_none_are_not_the_passage() {
        let (one, two) = (page("cuối trang"), page("rồi hết. Câu sau"));
        let chars = |page: PageIx| Some(if page.0 == 2 { &*one } else { &*two });
        // Bắt đầu kéo ngay sau chữ cuối của trang 2
        let selection = select((2, 10), (3, 8));
        let mut about = About::new(selection, chars);
        about.lose();
        about.follow(PageIx(3), &two);
        assert!(about.follow(PageIx(2), &one));
        assert_eq!(about.place(), Some(selection));
        assert!(about.follow(PageIx(2), &page("cuối trang và một đoạn mới")));
        assert_eq!(about.place(), None);
    }

    #[test]
    fn words_never_read_are_never_claimed() {
        let mut about = About::new(select((2, 4), (2, 11)), |_| None);
        assert!(about.place().is_some());
        about.lose();
        assert!(!about.follow(PageIx(2), &page("Một Hai câu ở đây")));
        assert_eq!(about.place(), None);
    }
}
