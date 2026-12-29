//! Đổi tốc độ mà giữ cao độ (WSOLA): ghép các khúc 30 ms, mỗi khúc lấy ở chỗ sóng khớp nhất với khúc trước. Hợp với
//! giọng nói, không cần thư viện ngoài, và biết đúng mẫu nào của tiếng gốc đang ra loa.

use crate::voice::aac::RATE;

/// Mỗi lần ra chừng này mẫu: 15 ms.
pub const HOP: usize = RATE as usize * 15 / 1000;
/// Tìm chỗ khớp trong khoảng này về hai phía: 10 ms, dài hơn một chu kỳ của giọng trầm nhất là 80 Hz.
const REACH: usize = RATE as usize / 100;
/// Bước dò thô, theo mẫu.
const COARSE: usize = 8;

pub struct Stretcher {
    input: Vec<f32>,
    /// Vị trí của `input[0]` trong dòng tiếng gốc.
    base: u64,
    /// Chỗ mà khúc trước sẽ chạy tiếp nếu không nhảy.
    follow: u64,
    /// Chỗ cần tới theo đúng tốc độ.
    want: f64,
    rate: f64,
}

impl Stretcher {
    pub fn new(rate: f64) -> Self {
        Self {
            input: Vec::new(),
            base: 0,
            follow: 0,
            want: 0.0,
            rate,
        }
    }

    /// Đổi được giữa chừng, không có tiếng lụp bụp.
    pub fn set_rate(&mut self, rate: f64) {
        self.rate = rate;
    }

    pub fn feed(&mut self, samples: &[f32]) {
        self.input.extend_from_slice(samples);
    }

    /// Số mẫu gốc đã nhận.
    pub fn fed(&self) -> u64 {
        self.base + self.input.len() as u64
    }

    fn at(&self, from: u64, len: usize) -> Option<&[f32]> {
        let from = from.checked_sub(self.base)? as usize;
        self.input.get(from..from + len)
    }

    /// Viết đủ một khúc ra và trả về vị trí của nó trong tiếng gốc. `None`: cần thêm tiếng vào.
    pub fn pull(&mut self, out: &mut [f32; HOP]) -> Option<u64> {
        let want = self.want.round() as u64;
        // Chỗ xa nhất có thể phải đọc
        let need = (want + (REACH + HOP) as u64).max(self.follow + HOP as u64);
        if self.fed() < need {
            return None;
        }
        let from = self.best(want);
        let (tail, head) = (self.at(self.follow, HOP)?, self.at(from, HOP)?);
        for (i, (o, (a, b))) in out.iter_mut().zip(tail.iter().zip(head)).enumerate() {
            let t = (i as f32 + 0.5) / HOP as f32;
            // Hai khúc giống nhau nên cộng theo biên độ, tổng luôn bằng 1
            let up = 0.5 - 0.5 * (t * std::f32::consts::PI).cos();
            *o = a * (1.0 - up) + b * up;
        }
        self.follow = from + HOP as u64;
        self.want = want as f64 + HOP as f64 * self.rate;
        let old = self
            .follow
            .min((self.want as u64).saturating_sub(REACH as u64));
        let drop = (old - self.base.min(old)) as usize;
        // Dồn bộ đệm từng quãng dài, không phải mỗi khúc một lần
        if drop > RATE as usize {
            self.input.drain(..drop);
            self.base += drop as u64;
        }
        Some(from)
    }

    fn best(&self, want: u64) -> u64 {
        // Tốc độ thường: khúc kế tiếp chính là chỗ cần tới, tiếng ra y hệt tiếng vào
        if want == self.follow {
            return want;
        }
        let Some(tail) = self.at(self.follow, HOP) else {
            return want;
        };
        let score = |from: u64, step: usize| -> f32 {
            let Some(head) = self.at(from, HOP) else {
                return f32::NEG_INFINITY;
            };
            let (mut dot, mut power) = (0.0, 1e-6);
            for (a, b) in tail.iter().zip(head).step_by(step) {
                dot += a * b;
                power += b * b;
            }
            dot / f32::sqrt(power)
        };
        let find = |from: u64, to: u64, step: usize| {
            (from..=to)
                .step_by(step)
                .map(|p| (score(p, step), p))
                .fold((f32::NEG_INFINITY, want), |best, x| {
                    if x.0 > best.0 { x } else { best }
                })
                .1
        };
        let low = want.saturating_sub(REACH as u64).max(self.base);
        let rough = find(low, want + REACH as u64, COARSE);
        let near = COARSE as u64;
        find(
            rough.saturating_sub(near).max(low),
            (rough + near).min(want + REACH as u64),
            1,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| {
                let t = i as f32 / RATE as f32 * std::f32::consts::TAU;
                (t * 130.0).sin() * 0.4 + (t * 260.0).sin() * 0.2 + (t * 390.0).sin() * 0.1
            })
            .collect()
    }

    fn run(rate: f64, input: &[f32]) -> (Vec<f32>, Vec<u64>) {
        let mut s = Stretcher::new(rate);
        let (mut out, mut places) = (Vec::new(), Vec::new());
        let mut block = [0.0; HOP];
        for part in input.chunks(1024) {
            s.feed(part);
            while let Some(at) = s.pull(&mut block) {
                out.extend(block);
                places.push(at);
            }
        }
        (out, places)
    }

    fn crossings(x: &[f32]) -> usize {
        x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
    }

    #[test]
    fn normal_speed_changes_nothing() {
        let input = voice(RATE as usize);
        let (out, places) = run(1.0, &input);
        assert!(out.len() > input.len() - 2 * HOP - REACH);
        for (a, b) in out.iter().zip(&input) {
            assert!((a - b).abs() < 1e-6);
        }
        assert!(
            places
                .iter()
                .enumerate()
                .all(|(i, &p)| p == (i * HOP) as u64)
        );
    }

    #[test]
    fn faster_and_slower_keep_the_pitch_and_the_level() {
        let input = voice(RATE as usize * 4);
        for rate in [0.75, 1.25, 1.5, 2.0] {
            let (out, places) = run(rate, &input);
            let ratio = input.len() as f64 / out.len() as f64;
            assert!((ratio / rate - 1.0).abs() < 0.02, "{rate}: {ratio}");
            // 130 lần mỗi giây tiếng ra, không phải 130 × tốc độ
            let pitch = crossings(&out) as f64 * f64::from(RATE) / out.len() as f64;
            assert!((pitch - 130.0).abs() < 4.0, "{rate}: {pitch} Hz");
            let level = |x: &[f32]| (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt();
            assert!((level(&out) / level(&input) - 1.0).abs() < 0.05);
            for (i, &p) in places.iter().enumerate() {
                let want = i as f64 * HOP as f64 * rate;
                assert!((p as f64 - want).abs() <= REACH as f64 + 1.0);
            }
        }
    }

    #[test]
    fn speed_can_change_midway_without_a_click() {
        let input = voice(RATE as usize * 2);
        let mut s = Stretcher::new(1.0);
        s.feed(&input);
        let mut out = Vec::new();
        let mut block = [0.0; HOP];
        let mut n = 0;
        while s.pull(&mut block).is_some() {
            out.extend(block);
            n += 1;
            s.set_rate([1.0, 1.7, 0.8][n / 20 % 3]);
        }
        let jump = |x: &[f32]| {
            x.windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0, f32::max)
        };
        assert!(jump(&out) < jump(&input) * 1.3);
    }
}
