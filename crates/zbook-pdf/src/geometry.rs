//! Hệ tọa độ chung (07 mục 3.4): gốc trên trái, trang đã xoay và cắt theo CropBox, mỗi chiều `0..=65535`.

/// `[x0, y0, x1, y1]` của một ký tự.
pub type CharBox = [u16; 4];

/// Đổi tỉ lệ 0..1 sang `u16`.
pub fn to_unit(v: f32) -> u16 {
    (v.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// Khung của trang trong tọa độ PDF, đủ để đổi điểm sang tọa độ hiển thị.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Frame {
    pub left: f32,
    pub bottom: f32,
    pub right: f32,
    pub top: f32,
    /// Số lần xoay 90 độ theo chiều kim đồng hồ, 0 đến 3.
    pub quarter_turns: u8,
}

impl Frame {
    /// Điểm PDF sang (x, y) tỉ lệ trên trang hiển thị. Ngoài trang thì ngoài khoảng 0..1.
    pub fn map(&self, x: f32, y: f32) -> (f32, f32) {
        let w = (self.right - self.left).max(f32::EPSILON);
        let h = (self.top - self.bottom).max(f32::EPSILON);
        match self.quarter_turns {
            0 => ((x - self.left) / w, (self.top - y) / h),
            1 => ((y - self.bottom) / h, (x - self.left) / w),
            2 => ((self.right - x) / w, (y - self.bottom) / h),
            _ => ((self.top - y) / h, (self.right - x) / w),
        }
    }

    /// Hình chữ nhật PDF sang `[x0, y0, x1, y1]` tỉ lệ, đã xếp đúng thứ tự.
    pub fn map_rect(&self, left: f32, bottom: f32, right: f32, top: f32) -> [f32; 4] {
        let (ax, ay) = self.map(left, bottom);
        let (bx, by) = self.map(right, top);
        [ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)]
    }
}

/// Phủ trên lưới 64 × 64, để nhiều dải ảnh chồng nhau không bị cộng hai lần.
pub(crate) struct Coverage {
    cells: [u64; 64],
}

impl Coverage {
    pub fn new() -> Self {
        Self { cells: [0; 64] }
    }

    pub fn add(&mut self, r: [f32; 4]) {
        // Ô được tính khi tâm ô nằm trong hình.
        let span = |a: f32, b: f32| {
            let from = (a * 64.0 - 0.5).ceil().clamp(0.0, 64.0) as u32;
            let to = (b * 64.0 - 0.5).floor().clamp(-1.0, 63.0) as i32 + 1;
            (from, (to.max(0) as u32).max(from))
        };
        let (x0, x1) = span(r[0], r[2]);
        let (y0, y1) = span(r[1], r[3]);
        if x1 == x0 {
            return;
        }
        let bits = (u64::MAX >> (64 - (x1 - x0))) << x0;
        for row in &mut self.cells[y0 as usize..y1 as usize] {
            *row |= bits;
        }
    }

    pub fn ratio(&self) -> f32 {
        self.cells.iter().map(|r| r.count_ones()).sum::<u32>() as f32 / 4096.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_follow_clockwise_rotation() {
        let frame = |quarter_turns| Frame {
            left: 10.0,
            bottom: 20.0,
            right: 110.0,
            top: 220.0,
            quarter_turns,
        };
        // Góc trên trái của trang chưa xoay đi: trên trái, trên phải, dưới phải, dưới trái.
        for (turns, want) in [
            (0, (0.0, 0.0)),
            (1, (1.0, 0.0)),
            (2, (1.0, 1.0)),
            (3, (0.0, 1.0)),
        ] {
            assert_eq!(frame(turns).map(10.0, 220.0), want, "xoay {turns}");
        }
    }

    #[test]
    fn coverage_counts_overlap_once() {
        let mut c = Coverage::new();
        c.add([0.0, 0.0, 1.0, 0.5]);
        c.add([0.0, 0.25, 1.0, 0.5]);
        assert_eq!(c.ratio(), 0.5);
        c.add([-1.0, -1.0, 2.0, 2.0]);
        assert_eq!(c.ratio(), 1.0);
        let mut empty = Coverage::new();
        empty.add([2.0, 2.0, 3.0, 3.0]);
        assert_eq!(empty.ratio(), 0.0);
    }
}
