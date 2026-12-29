//! Hàng câu đang chờ phát: giải nén, chèn quãng nghỉ, đổi tốc độ, và nhớ mỗi khúc ra loa thuộc câu nào.

use super::stretch::{HOP, Stretcher};
use crate::voice::Speech;
use crate::voice::aac::{Decoder, FRAME, RATE};
use anyhow::Result;
use std::collections::VecDeque;
use std::sync::Arc;

/// Chỗ đang nghe: câu thứ mấy và mấy mili giây từ đầu tiếng của câu, gồm cả quãng nghỉ sau nó.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub index: usize,
    pub ms: u32,
}

struct Item {
    speech: Arc<Speech>,
    /// Khung kế tiếp phải giải nén, và chỗ dữ liệu của nó.
    frame: usize,
    byte: usize,
    /// Số khung im lặng còn phải chèn.
    gap: usize,
}

pub struct Deck {
    items: VecDeque<Item>,
    /// Câu và mẫu đầu tiên của nó trong dòng tiếng gốc.
    starts: VecDeque<(u64, usize)>,
    /// Tổng số mẫu của mọi câu đã xếp vào.
    total: u64,
    decoder: Decoder,
    /// Số mẫu đầu dòng còn phải bỏ vì bộ giải nén trả muộn. `None`: chưa giải nén khung nào.
    late: Option<usize>,
    stretch: Stretcher,
    rate: f64,
    /// Đã đẩy nốt phần cuối ra.
    ended: bool,
}

impl Deck {
    pub fn new(rate: f64) -> Result<Self> {
        Ok(Self {
            items: VecDeque::new(),
            starts: VecDeque::new(),
            total: 0,
            decoder: Decoder::new()?,
            late: None,
            stretch: Stretcher::new(rate),
            rate,
            ended: false,
        })
    }

    pub fn push(&mut self, index: usize, speech: Arc<Speech>, gap: usize) {
        self.ended = false;
        self.starts.push_back((self.total, index));
        self.total += ((speech.frames.len() + gap) * FRAME) as u64;
        self.items.push_back(Item {
            speech,
            frame: 0,
            byte: 0,
            gap,
        });
    }

    /// Bỏ hết, để phát từ chỗ khác.
    pub fn clear(&mut self) -> Result<()> {
        *self = Self::new(self.rate)?;
        Ok(())
    }

    pub fn set_rate(&mut self, rate: f64) {
        self.rate = rate;
        self.stretch.set_rate(rate);
    }

    /// Số giây tiếng gốc đã xếp vào mà chưa ra.
    pub fn left(&self) -> f64 {
        let waiting: usize = self
            .items
            .iter()
            .map(|i| i.speech.frames.len() - i.frame + i.gap)
            .sum();
        (waiting * FRAME) as f64 / f64::from(RATE)
    }

    /// Khúc kế tiếp và chỗ của nó. `None` khi các câu đã xếp vào chưa đủ.
    pub fn pull(&mut self, out: &mut [f32; HOP]) -> Result<Option<Place>> {
        loop {
            if let Some(at) = self.stretch.pull(out) {
                return Ok(Some(self.place(at)));
            }
            if !self.decode()? {
                return Ok(None);
            }
        }
    }

    /// Hết sách: đẩy nốt phần còn nằm trong các bộ đệm ra bằng im lặng. Gọi lại thì không thêm gì, nếu không
    /// loa sẽ nhận im lặng mãi và không bao giờ hết.
    pub fn finish(&mut self) {
        if std::mem::replace(&mut self.ended, true) {
            return;
        }
        if self.late.is_some() && self.items.is_empty() {
            let short = self.total.saturating_sub(self.stretch.fed()) as usize;
            self.stretch
                .feed(&vec![0.0; short + 2 * HOP + RATE as usize / 50]);
        }
    }

    fn place(&mut self, at: u64) -> Place {
        while self.starts.get(1).is_some_and(|next| next.0 <= at) {
            self.starts.pop_front();
        }
        let (start, index) = self.starts.front().copied().unwrap_or_default();
        Place {
            index,
            ms: (at.saturating_sub(start) * 1000 / u64::from(RATE)) as u32,
        }
    }

    fn decode(&mut self) -> Result<bool> {
        while self
            .items
            .front()
            .is_some_and(|i| i.gap == 0 && i.frame == i.speech.frames.len())
        {
            self.items.pop_front();
        }
        let Some(item) = self.items.front_mut() else {
            return Ok(false);
        };
        let mut pcm = [0i16; FRAME];
        if let Some(&size) = item.speech.frames.sizes.get(item.frame) {
            let end = item.byte + usize::from(size);
            self.decoder
                .decode(&item.speech.frames.data[item.byte..end], &mut pcm)?;
            (item.frame, item.byte) = (item.frame + 1, end);
        } else {
            // Khung im lặng thật, để phần dư của câu trước được giải ra
            let quiet = quiet_frame()?;
            self.decoder.decode(quiet, &mut pcm)?;
            item.gap -= 1;
        }
        let late = self.late.get_or_insert(self.decoder.lag());
        let skip = (*late).min(FRAME);
        *late -= skip;
        let samples = pcm.map(|s| f32::from(s) / 32768.0);
        self.stretch.feed(&samples[skip..]);
        Ok(true)
    }
}

fn quiet_frame() -> Result<&'static [u8]> {
    static QUIET: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    if let Some(q) = QUIET.get() {
        return Ok(q);
    }
    let made = crate::voice::aac::silence(1)?.data;
    Ok(QUIET.get_or_init(|| made))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::aac::encode;

    /// Câu có tiếng bật lên ở mẫu `at`.
    fn speech(at: usize, len: usize) -> (Arc<Speech>, usize) {
        let mut x = vec![0.0; len];
        for (i, s) in x[at..].iter_mut().enumerate() {
            *s = (i as f32 * 0.06).sin() * 0.5;
        }
        let (frames, delay) = encode(&x).unwrap();
        let marks = None;
        (Arc::new(Speech { frames, marks }), at + delay)
    }

    fn drain(deck: &mut Deck) -> Vec<(Place, [f32; HOP])> {
        let mut out = Vec::new();
        let mut block = [0.0; HOP];
        while let Some(p) = deck.pull(&mut block).unwrap() {
            out.push((p, block));
        }
        out
    }

    #[test]
    fn sound_is_reported_at_the_place_where_it_is_heard() {
        for rate in [1.0, 1.5] {
            let mut deck = Deck::new(rate).unwrap();
            let (a, on_a) = speech(24_000, 48_000);
            let (b, on_b) = speech(12_000, 30_000);
            deck.push(7, a.clone(), 20);
            deck.push(8, b, 20);
            let secs = deck.left();
            let mut all = drain(&mut deck);
            deck.finish();
            all.extend(drain(&mut deck));
            deck.finish();
            assert!(drain(&mut deck).is_empty(), "hết rồi mà vẫn còn tiếng");
            let heard = all.len() as f64 * HOP as f64 / f64::from(RATE) * rate;
            assert!((heard - secs).abs() < 0.12, "{heard} {secs}");
            for (index, on) in [(7, on_a), (8, on_b)] {
                let first = all
                    .iter()
                    .find(|(p, b)| p.index == index && b.iter().any(|s| s.abs() > 0.1))
                    .unwrap();
                let want = on as f64 * 1000.0 / f64::from(RATE);
                let got = f64::from(first.0.ms);
                // Khúc dài 15 ms, và khi đổi tốc độ còn dò thêm 10 ms
                assert!(
                    (got - want).abs() < 32.0,
                    "câu {index}: {got} thay vì {want}"
                );
            }
        }
    }

    #[test]
    fn clearing_starts_over_with_the_same_speed() {
        let mut deck = Deck::new(2.0).unwrap();
        let (a, _) = speech(0, 48_000);
        deck.push(0, a.clone(), 5);
        assert!(!drain(&mut deck).is_empty());
        deck.clear().unwrap();
        assert!(drain(&mut deck).is_empty() && deck.left() == 0.0);
        deck.push(3, a, 5);
        let all = drain(&mut deck);
        assert_eq!(all[0].0, Place { index: 3, ms: 0 });
        assert!(all.len() * HOP < 40_000);
    }
}
