//! Bố cục trang và điểm đọc: hàm thuần, không dính GPUI. Dùng `f64` vì sách dài cả triệu pixel.

use super::source::PageSize;
use std::ops::Range;
use zbook_core::PageIx;

/// Điểm trong tài liệu, không phụ thuộc mức zoom (07 mục 7.1).
///
/// `y_frac` là phần chiều cao của trang; khe dưới trang thì lớn hơn 1 một chút.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewAnchor {
    pub page: PageIx,
    pub y_frac: f64,
}

impl ViewAnchor {
    pub const START: Self = Self {
        page: PageIx(0),
        y_frac: 0.0,
    };
}

/// Vị trí mọi trang ở một mức zoom, theo pixel logic, tính từ đầu tài liệu.
#[derive(Clone, Debug, PartialEq)]
pub struct Pages {
    /// Mép trên và chiều cao.
    rows: Vec<(f64, f64)>,
    pub total: f64,
}

impl Pages {
    pub fn new(sizes: &[PageSize], zoom: f64, gap: f64) -> Self {
        let mut y = gap;
        let rows = sizes
            .iter()
            .map(|s| {
                let row = (y, f64::from(s.height) * zoom);
                y += row.1 + gap;
                row
            })
            .collect();
        Self { rows, total: y }
    }

    pub fn row(&self, page: PageIx) -> Option<(f64, f64)> {
        self.rows.get(page.0 as usize).copied()
    }

    /// Trang không còn (file thay bằng bản ngắn hơn) thì là cuối file.
    pub fn offset(&self, at: ViewAnchor) -> f64 {
        self.row(at.page)
            .map_or(self.total, |(top, height)| top + height * at.y_frac)
    }

    pub fn anchor(&self, offset: f64) -> ViewAnchor {
        let ix = self
            .rows
            .partition_point(|(top, _)| *top <= offset)
            .saturating_sub(1);
        let Some(&(top, height)) = self.rows.get(ix) else {
            return ViewAnchor::START;
        };
        ViewAnchor {
            page: PageIx(ix as u32),
            y_frac: (offset - top) / height.max(1.0),
        }
    }

    /// Các trang chạm vào khoảng `[from, to)`.
    pub fn visible(&self, from: f64, to: f64) -> Range<u32> {
        let start = self.rows.partition_point(|(top, h)| top + h <= from);
        let end = self.rows.partition_point(|(top, _)| *top < to);
        start as u32..end.max(start) as u32
    }

    /// Trang chiếm nhiều chỗ nhất trong khoảng `[from, to)`; bằng nhau thì trang trên.
    ///
    /// Không lấy trang ở giữa: slide thấp hơn nửa màn hình thì trang ở giữa là trang kế tiếp.
    pub fn main_page(&self, from: f64, to: f64) -> Option<PageIx> {
        let seen = |p: u32| {
            let (top, height) = self.rows[p as usize];
            (top + height).min(to) - top.max(from)
        };
        // Lệch dưới một pixel coi như bằng nhau.
        self.visible(from, to)
            .reduce(|best, p| if seen(p) > seen(best) + 1.0 { p } else { best })
            .map(PageIx)
    }

    /// Giữ vùng nhìn trong tài liệu. `center` là điểm giữa vùng nhìn cao `view`.
    pub fn clamp_center(&self, center: f64, view: f64) -> f64 {
        let half = view / 2.0;
        // Tài liệu ngắn hơn vùng nhìn thì dính mép trên.
        center.min(self.total - half).max(half)
    }
}

/// Vừa bề rộng, không quá `cap` để dòng chữ không quá dài trên màn hình rộng (ui/pdf.md mục 2).
pub fn fit_zoom(sizes: &[PageSize], width: f32, margin: f32, range: (f32, f32)) -> f32 {
    let widest = sizes.iter().map(|s| s.width).fold(0.0, f32::max);
    if widest <= 0.0 {
        return 1.0;
    }
    ((width - margin) / widest).clamp(range.0, range.1)
}

/// Bậc zoom kế tiếp theo hướng `up`.
pub fn step_zoom(now: f32, up: bool, steps: &[f32]) -> f32 {
    // Đứng sát một bậc coi như đang ở bậc đó, để lần bấm nào cũng thấy đổi.
    let next = if up {
        steps.iter().find(|s| **s > now * 1.01)
    } else {
        steps.iter().rev().find(|s| **s < now * 0.99)
    };
    next.copied().unwrap_or(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A4: PageSize = PageSize {
        width: 600.0,
        height: 800.0,
    };

    #[test]
    fn anchor_survives_zoom() {
        let sizes = vec![A4; 1000];
        let small = Pages::new(&sizes, 0.5, 12.0);
        let big = Pages::new(&sizes, 3.0, 12.0);
        let at = small.anchor(small.offset(ViewAnchor {
            page: PageIx(873),
            y_frac: 0.37,
        }));
        assert_eq!(at.page, PageIx(873));
        let back = big.anchor(big.offset(at));
        assert_eq!(back.page, PageIx(873));
        assert!((back.y_frac - 0.37).abs() < 1e-6);
    }

    #[test]
    fn visible_range_and_edges() {
        let p = Pages::new(&[A4; 3], 1.0, 10.0);
        assert_eq!(p.total, 2440.0);
        assert_eq!(p.visible(0.0, 10.0), 0..0);
        assert_eq!(p.visible(0.0, 11.0), 0..1);
        assert_eq!(p.visible(809.0, 821.0), 0..2);
        assert_eq!(p.visible(810.0, 820.0), 1..1);
        assert_eq!(p.clamp_center(0.0, 600.0), 300.0);
        assert_eq!(p.clamp_center(9999.0, 600.0), 2140.0);
        assert_eq!(p.clamp_center(9999.0, 5000.0), 2500.0);
        assert_eq!(Pages::new(&[], 1.0, 10.0).visible(0.0, 100.0), 0..0);
    }

    #[test]
    fn main_page_of_short_slides_is_the_top_one() {
        let slide = PageSize {
            width: 960.0,
            height: 300.0,
        };
        let p = Pages::new(&[slide; 5], 1.0, 10.0);
        // Màn hình cao 900, đang đứng ở đầu trang 1: thấy trọn trang 1 và 2.
        assert_eq!(p.main_page(310.0, 1210.0), Some(PageIx(1)));
        assert_eq!(p.main_page(600.0, 900.0), Some(PageIx(2)));
        assert_eq!(Pages::new(&[], 1.0, 10.0).main_page(0.0, 9.0), None);
    }

    #[test]
    fn zoom_fits_then_steps() {
        let range = (0.4, 1.25);
        assert_eq!(fit_zoom(&[A4], 628.0, 28.0, range), 1.0);
        assert_eq!(fit_zoom(&[A4], 2000.0, 28.0, range), 1.25);
        let steps = [0.5, 1.0, 1.5];
        assert_eq!(step_zoom(0.8, true, &steps), 1.0);
        assert_eq!(step_zoom(1.0, true, &steps), 1.5);
        assert_eq!(step_zoom(1.0, false, &steps), 0.5);
        assert_eq!(step_zoom(1.5, true, &steps), 1.5);
    }
}
