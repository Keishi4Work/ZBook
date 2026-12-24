//! Thứ tự OCR và lúc nào được OCR (07 mục 5.3). Hàm thuần, không đọc đồng hồ.

use std::cmp::Reverse;
use std::time::{Duration, Instant};
use zbook_core::{DocId, PageIx};

/// Số trang kế tiếp trang đang xem được làm trước.
pub const AHEAD: u32 = 5;

/// Trang đang xem ở một pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub doc: DocId,
    pub page: PageIx,
}

/// Trang nên làm tiếp trong các trang đang chờ.
///
/// `views`: pane đang focus đứng trước. `order`: file theo thứ tự trong project; file không có trong đó xếp cuối.
/// Thứ tự: trang đang xem, [`AHEAD`] trang kế, phần còn lại của file đang mở (từ chỗ đang xem trở đi, rồi mới tới
/// các trang trước đó), file khác.
pub fn next_ocr(
    waiting: impl IntoIterator<Item = (DocId, PageIx)>,
    views: &[View],
    order: &[DocId],
) -> Option<(DocId, PageIx)> {
    waiting
        .into_iter()
        .min_by_key(|&(doc, page)| rank(doc, page, views, order))
}

fn rank(
    doc: DocId,
    page: PageIx,
    views: &[View],
    order: &[DocId],
) -> (u8, usize, Reverse<bool>, u32) {
    let viewed = views
        .iter()
        .enumerate()
        .filter(|(_, v)| v.doc == doc)
        .map(|(pane, v)| {
            let after = page >= v.page;
            let tier = match page.0.checked_sub(v.page.0) {
                Some(0) => 0,
                Some(d) if d <= AHEAD => 1,
                _ => 2,
            };
            (tier, pane, Reverse(after), page.0)
        });
    viewed.min().unwrap_or_else(|| {
        let at = order.iter().position(|&d| d == doc).unwrap_or(usize::MAX);
        (3, at, Reverse(false), page.0)
    })
}

/// Lúc nào được phát trang OCR mới. Trang đang chạy luôn được làm nốt.
#[derive(Clone, Copy, Debug)]
pub struct OcrGate {
    paused: bool,
    ai_busy: bool,
    /// Trước lúc này thì chưa chạy lại, vì AI vừa trả lời xong thường được hỏi tiếp.
    quiet_until: Option<Instant>,
    resume_after: Duration,
}

impl OcrGate {
    pub fn new(resume_after: Duration) -> Self {
        Self {
            paused: false,
            ai_busy: false,
            quiet_until: None,
            resume_after,
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    pub fn set_ai_busy(&mut self, busy: bool, now: Instant) {
        if self.ai_busy && !busy {
            self.quiet_until = Some(now + self.resume_after);
        }
        self.ai_busy = busy;
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    /// Đang nhường AI, kể cả lúc nghỉ thêm sau khi AI xong.
    pub fn yielding(&self, now: Instant) -> bool {
        self.ai_busy || self.quiet_until.is_some_and(|t| now < t)
    }

    pub fn open(&self, now: Instant) -> bool {
        !self.paused && !self.yielding(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: DocId = DocId(10);
    const B: DocId = DocId(11);
    const C: DocId = DocId(12);

    fn view(doc: DocId, page: u32) -> View {
        View {
            doc,
            page: PageIx(page),
        }
    }

    /// Lấy hết hàng đợi theo thứ tự.
    fn drain(pages: &[(DocId, u32)], views: &[View], order: &[DocId]) -> Vec<(DocId, u32)> {
        let mut left: Vec<_> = pages.iter().map(|&(d, p)| (d, PageIx(p))).collect();
        std::iter::from_fn(|| {
            let next = next_ocr(left.iter().copied(), views, order)?;
            left.retain(|&p| p != next);
            Some((next.0, next.1.0))
        })
        .collect()
    }

    #[test]
    fn viewed_page_then_five_ahead_then_rest_then_other_docs() {
        let mut pages: Vec<_> = (0..12).map(|p| (A, p)).collect();
        pages.extend([(B, 1), (B, 0), (C, 0)]);
        let got = drain(&pages, &[view(A, 3)], &[C, A, B]);
        let a = |p| (A, p);
        let want = [3, 4, 5, 6, 7, 8, 9, 10, 11, 0, 1, 2].map(a);
        assert_eq!(got[..12], want);
        assert_eq!(got[12..], [(C, 0), (B, 0), (B, 1)]);
    }

    #[test]
    fn focused_pane_wins_but_both_visible_pages_come_first() {
        let pages = [(A, 0), (A, 1), (A, 20), (B, 4), (B, 5)];
        let got = drain(&pages, &[view(B, 4), view(A, 0)], &[A, B]);
        assert_eq!(got, [(B, 4), (A, 0), (B, 5), (A, 1), (A, 20)]);
    }

    #[test]
    fn same_file_in_both_panes() {
        let pages: Vec<_> = [2, 9, 10, 40].map(|p| (A, p)).into();
        assert_eq!(
            drain(&pages, &[view(A, 40), view(A, 9)], &[A]),
            [40, 9, 10, 2].map(|p| (A, p))
        );
    }

    #[test]
    fn jumping_changes_only_the_next_page() {
        let waiting = || (0..100).map(|p| (A, PageIx(p)));
        assert_eq!(
            next_ocr(waiting(), &[view(A, 0)], &[A]),
            Some((A, PageIx(0)))
        );
        assert_eq!(
            next_ocr(waiting(), &[view(A, 70)], &[A]),
            Some((A, PageIx(70)))
        );
        assert_eq!(next_ocr(waiting(), &[], &[A]), Some((A, PageIx(0))));
        assert_eq!(next_ocr([], &[view(A, 0)], &[A]), None);
    }

    #[test]
    fn gate_waits_two_seconds_after_ai() {
        let t0 = Instant::now();
        let mut gate = OcrGate::new(Duration::from_secs(2));
        assert!(gate.open(t0));
        gate.set_ai_busy(true, t0);
        assert!(!gate.open(t0 + Duration::from_secs(60)));
        let done = t0 + Duration::from_secs(60);
        gate.set_ai_busy(false, done);
        assert!(gate.yielding(done + Duration::from_millis(1999)));
        assert!(gate.open(done + Duration::from_secs(2)));
        gate.set_paused(true);
        assert!(!gate.open(done + Duration::from_secs(9)));
    }
}
