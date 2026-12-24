//! Chuyển động theo thời gian của executor, nên test điều khiển được đồng hồ.

use super::tokens::Motion;
use std::time::Duration;

pub type Instant = std::time::Instant;

/// `cubic-bezier(x1, y1, x2, y2)` như CSS.
pub fn ease([x1, y1, x2, y2]: [f32; 4], x: f32) -> f32 {
    // Hai đầu phải đúng tuyệt đối để kích thước cuối không lệch một phần nghìn pixel
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let at = |a: f32, b: f32, t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    // Chia đôi: đủ chính xác và không phụ thuộc đạo hàm bằng 0 ở hai đầu.
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if at(x1, x2, mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    at(y1, y2, (lo + hi) / 2.0)
}

/// Một giá trị đi từ `from` tới `to`.
#[derive(Clone, Copy, Debug)]
pub struct Tween<T> {
    pub from: T,
    pub to: T,
    start: Instant,
    motion: Motion,
}

pub trait Lerp: Copy {
    fn lerp(self, to: Self, t: f32) -> Self;
}

impl Lerp for f32 {
    fn lerp(self, to: Self, t: f32) -> Self {
        self + (to - self) * t
    }
}

impl Lerp for gpui::Bounds<gpui::Pixels> {
    fn lerp(self, to: Self, t: f32) -> Self {
        let mix = |a: gpui::Pixels, b: gpui::Pixels| a + (b - a) * t;
        gpui::Bounds {
            origin: gpui::point(
                mix(self.origin.x, to.origin.x),
                mix(self.origin.y, to.origin.y),
            ),
            size: gpui::size(
                mix(self.size.width, to.size.width),
                mix(self.size.height, to.size.height),
            ),
        }
    }
}

impl<T: Lerp> Tween<T> {
    pub fn new(from: T, to: T, motion: Motion, now: Instant) -> Self {
        Self {
            from,
            to,
            start: now,
            motion,
        }
    }

    pub fn value(&self, now: Instant) -> T {
        let ms = now.saturating_duration_since(self.start).as_secs_f32() * 1000.0;
        let x = if self.motion.ms == 0 {
            1.0
        } else {
            ms / self.motion.ms as f32
        };
        self.from.lerp(self.to, ease(self.motion.curve, x))
    }

    pub fn done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= Duration::from_millis(self.motion.ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::tokens::motion;

    #[test]
    fn curve_matches_css_endpoints_and_midpoint() {
        let c = motion::LAYOUT.curve;
        assert!(ease(c, 0.0).abs() < 1e-3 && (ease(c, 1.0) - 1.0).abs() < 1e-3);
        // cubic-bezier(.4,0,.2,1) ở 0,5 là khoảng 0,776
        assert!((ease(c, 0.5) - 0.776).abs() < 0.01, "{}", ease(c, 0.5));
        assert!((ease(motion::FAST.curve, 0.3) - 0.3).abs() < 1e-3);
    }

    #[test]
    fn tween_ends_exactly_on_time() {
        let t0 = Instant::now();
        let t = Tween::new(0.0, 100.0, motion::LAYOUT, t0);
        assert_eq!(t.value(t0), 0.0);
        assert!(!t.done(t0 + Duration::from_millis(199)));
        assert!(t.done(t0 + Duration::from_millis(200)));
        assert_eq!(t.value(t0 + Duration::from_millis(200)), 100.0);
    }
}
