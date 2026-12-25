//! Viền sáng ở đoạn vừa được đưa tới: giữ một lúc rồi mờ dần (docs/ui/note.md, "Đi lại giữa ghi chú và nguồn").

use crate::theme::tokens::motion::{FLASH_FADE_MS, FLASH_HOLD_MS};
use std::time::{Duration, Instant};

const HOLD: Duration = Duration::from_millis(FLASH_HOLD_MS);
const FADE: Duration = Duration::from_millis(FLASH_FADE_MS);

/// `None`: chưa vẽ được lần nào nên chưa tính giờ.
#[derive(Default)]
pub struct Glow(Option<Instant>);

impl Glow {
    pub fn started(&self) -> bool {
        self.0.is_some()
    }

    /// Tính giờ từ lần gọi đầu.
    pub fn start(&mut self, now: Instant) {
        self.0.get_or_insert(now);
    }

    /// Độ sáng, từ 1 xuống 0. `None`: tắt.
    pub fn strength(&self, now: Instant, still: bool) -> Option<f32> {
        strength(self.0.map_or(Duration::ZERO, |since| now - since), still)
    }
}

/// Còn sáng bao nhiêu sau `past`. `still`: tắt chuyển động.
fn strength(past: Duration, still: bool) -> Option<f32> {
    if past >= HOLD + FADE {
        return None;
    }
    let faded = past.saturating_sub(HOLD).as_secs_f32() / FADE.as_secs_f32();
    Some(if still { 1.0 } else { 1.0 - faded })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_then_fades_then_ends() {
        let at = |ms| strength(Duration::from_millis(ms), false);
        assert_eq!((at(0), at(FLASH_HOLD_MS)), (Some(1.0), Some(1.0)));
        let half = at(FLASH_HOLD_MS + FLASH_FADE_MS / 2).unwrap();
        assert!((half - 0.5).abs() < 0.01, "{half}");
        assert_eq!(at(FLASH_HOLD_MS + FLASH_FADE_MS), None);
        // Tắt chuyển động: không mờ dần, chỉ biến mất
        let still = strength(Duration::from_millis(FLASH_HOLD_MS + 400), true);
        assert_eq!(still, Some(1.0));
    }
}
