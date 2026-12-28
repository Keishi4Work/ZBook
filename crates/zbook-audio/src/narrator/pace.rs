//! Cần sẵn bao nhiêu tiếng thì mới phát, để máy chậm không làm tiếng khựng giữa chừng (`docs/11-nghe-sach.md`).

/// Lúc rảnh tạo dư chừng này giây.
pub const AHEAD: f64 = 300.0;
/// Đang nghe mà phần sẵn có dưới mức này thì OCR và việc AI không ai chờ phải nhường.
pub const HUNGRY: f64 = 60.0;
/// Chờ quá chừng này giây thì không tự bật tiếng nữa, chỉ báo là nghe được rồi.
pub const PATIENCE: f64 = 15.0;
/// Chưa đo lần nào thì coi như máy vừa đủ nhanh: đệm một phút thay vì hứa quá.
const GUESS: f64 = 1.4;

/// Tốc độ tạo tiếng của máy: số giây tiếng làm được trong một giây.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Speed(Option<f64>);

impl Speed {
    pub fn known(self) -> Option<f64> {
        self.0
    }

    pub fn or_guess(self) -> f64 {
        self.0.unwrap_or(GUESS)
    }

    /// Câu dài đáng tin hơn câu ngắn, nên nặng cân hơn.
    pub fn learn(&mut self, audio: f64, wall: f64) {
        if audio < 0.5 || wall <= 0.0 {
            return;
        }
        let now = audio / wall;
        let weight = (audio / 40.0).clamp(0.02, 0.3);
        self.0 = Some(match self.0 {
            // Tính trung bình theo thời gian máy cho mỗi giây tiếng, để một lần máy bận kéo xuống đúng mức
            Some(old) => 1.0 / ((1.0 - weight) / old + weight / now),
            None => now,
        });
    }
}

/// Số giây tiếng phải có sẵn. `rest`: phần còn lại của mục đang nghe.
pub fn cushion(speed: f64, rate: f64, rest: f64) -> f64 {
    let q = speed / rate;
    let need = if q >= 1.5 {
        10.0 * rate
    } else if q >= 1.1 {
        60.0 * rate
    } else {
        rest * (1.0 - q).max(0.0) * 1.25 + 90.0 * rate
    };
    need.min(rest)
}

/// Còn chờ mấy giây nữa thì đủ `need`.
pub fn wait(speed: f64, ready: f64, need: f64) -> f64 {
    ((need - ready) / speed.max(0.05)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slower_machines_need_more_ready_sound() {
        assert_eq!(cushion(3.0, 1.0, 600.0), 10.0);
        assert_eq!(cushion(3.0, 1.5, 600.0), 15.0);
        assert_eq!(cushion(1.3, 1.0, 600.0), 60.0);
        assert_eq!(cushion(0.6, 1.0, 600.0), 390.0);
        // Mục ngắn thì không đòi nhiều hơn cả mục
        assert_eq!(cushion(0.6, 1.0, 30.0), 30.0);
        assert_eq!(wait(0.5, 10.0, 40.0), 60.0);
        assert_eq!(wait(0.5, 50.0, 40.0), 0.0);
    }

    #[test]
    fn one_busy_moment_lowers_the_speed_but_does_not_take_over() {
        let mut s = Speed::default();
        s.learn(0.1, 1.0);
        assert_eq!(s.known(), None);
        for _ in 0..10 {
            s.learn(6.0, 2.0);
        }
        assert!((s.or_guess() - 3.0).abs() < 1e-9);
        s.learn(6.0, 12.0);
        let hit = s.or_guess();
        assert!(hit > 1.2 && hit < 2.5, "{hit}");
        for _ in 0..40 {
            s.learn(6.0, 12.0);
        }
        assert!(s.or_guess() < 0.55);
    }
}
