//! Nén AAC-LC từng câu ngay khi tạo xong, để xuất file chỉ còn là ghép khung.

use anyhow::{Result, anyhow, ensure};
use fdk_aac::dec::{Decoder as Fdk, DecoderError, Transport as From};
use fdk_aac::enc::{
    AudioObjectType, BitRate, ChannelMode, Encoder, EncoderParams, Transport as Into,
};

/// Tần số của VieNeu, và của mọi thứ sau nó.
pub const RATE: u32 = 48_000;
/// Số mẫu trong một khung.
pub const FRAME: usize = 1024;
/// Giọng đọc một kênh nghe đã kín ở mức này: khoảng 29 MB mỗi giờ.
const BITS: u32 = 64_000;
/// AudioSpecificConfig của AAC-LC, 48 kHz, một kênh.
pub const CONFIG: [u8; 2] = [0x11, 0x88];

fn err(e: impl std::fmt::Display) -> anyhow::Error {
    anyhow!("AAC: {e}")
}

/// Các khung liền nhau. Khung nào cũng giải nén được sau khung của câu khác, vì câu nào cũng mở và kết bằng im lặng.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frames {
    pub data: Vec<u8>,
    /// Số byte của từng khung.
    pub sizes: Vec<u16>,
}

impl Frames {
    pub fn len(&self) -> usize {
        self.sizes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sizes.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &[u8]> {
        let mut at = 0;
        self.sizes.iter().map(move |&n| {
            let from = at;
            at += usize::from(n);
            &self.data[from..at]
        })
    }

    /// Số khung, cỡ từng khung, rồi dữ liệu.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(4 + self.sizes.len() * 2 + self.data.len());
        out.extend((self.sizes.len() as u32).to_le_bytes());
        out.extend(self.sizes.iter().flat_map(|n| n.to_le_bytes()));
        out.extend(&self.data);
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let (count, rest) = bytes
            .split_first_chunk::<4>()
            .ok_or_else(|| anyhow!("khung tiếng bị cụt"))?;
        let head = u32::from_le_bytes(*count) as usize * 2;
        ensure!(rest.len() >= head, "khung tiếng bị cụt");
        let (sizes, data) = rest.split_at(head);
        let sizes: Vec<u16> = sizes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect();
        let total: usize = sizes.iter().map(|&n| usize::from(n)).sum();
        ensure!(total == data.len(), "khung tiếng lệch độ dài");
        Ok(Self {
            data: data.to_vec(),
            sizes,
        })
    }
}

/// Nén trọn một câu. Trả về thêm số mẫu im lặng mà bộ nén chèn ở đầu.
pub fn encode(samples: &[f32]) -> Result<(Frames, usize)> {
    let encoder = Encoder::new(EncoderParams {
        bit_rate: BitRate::Cbr(BITS),
        sample_rate: RATE,
        transport: Into::Raw,
        channels: ChannelMode::Mono,
        audio_object_type: AudioObjectType::Mpeg4LowComplexity,
    })
    .map_err(err)?;
    let info = encoder.info().map_err(err)?;
    ensure!(info.frameLength as usize == FRAME, "khung AAC lạ");
    let delay = info.nDelay as usize;
    let mut pcm: Vec<i16> = samples
        .iter()
        .map(|s| (s.clamp(-1.0, 1.0) * 32767.0).round() as i16)
        .collect();
    pcm.resize((pcm.len() + delay).next_multiple_of(FRAME), 0);
    let mut frames = Frames::default();
    let mut buf = [0u8; 2048];
    for chunk in pcm.chunks(FRAME) {
        let mut at = 0;
        while at < chunk.len() {
            let r = encoder.encode(&chunk[at..], &mut buf).map_err(err)?;
            ensure!(r.input_consumed > 0 || r.output_size > 0, "bộ nén đứng yên");
            at += r.input_consumed;
            if r.output_size > 0 {
                frames.data.extend(&buf[..r.output_size]);
                frames.sizes.push(u16::try_from(r.output_size)?);
            }
        }
    }
    ensure!(
        frames.len() * FRAME == pcm.len(),
        "bộ nén ra {} khung cho {} mẫu",
        frames.len(),
        pcm.len()
    );
    Ok((frames, delay))
}

/// Khung im lặng cho quãng nghỉ.
pub fn silence(frames: usize) -> Result<Frames> {
    let one = encode(&[0.0; FRAME * 4])?.0;
    let last = one.iter().last().unwrap_or_default().to_vec();
    Ok(Frames {
        data: last.repeat(frames),
        sizes: vec![last.len() as u16; frames],
    })
}

pub struct Decoder {
    inner: Fdk,
}

impl Decoder {
    pub fn new() -> Result<Self> {
        let mut inner = Fdk::new(From::Raw);
        inner.config_raw(&CONFIG).map_err(err)?;
        // Mặc định bộ giải nén chép một kênh thành hai
        inner.set_max_output_channels(1).map_err(err)?;
        Ok(Self { inner })
    }

    /// Mỗi khung vào cho đúng [`FRAME`] mẫu ra.
    pub fn decode(&mut self, frame: &[u8], out: &mut [i16; FRAME]) -> Result<()> {
        let taken = self.inner.fill(frame).map_err(err)?;
        ensure!(taken == frame.len(), "khung AAC quá dài");
        self.inner
            .decode_frame(out)
            .map_err(|e: DecoderError| err(e.message()))
    }

    /// Số mẫu mà riêng bộ giải nén này trả muộn, biết sau khung đầu tiên. Trình phát khác không có.
    pub fn lag(&self) -> usize {
        self.inner.stream_info().outputDelay as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.5)
            .collect()
    }

    fn decode_all<'a>(frames: impl IntoIterator<Item = &'a [u8]>) -> (Vec<f32>, usize) {
        let mut d = Decoder::new().unwrap();
        let mut out = Vec::new();
        let mut buf = [0; FRAME];
        for f in frames {
            d.decode(f, &mut buf).unwrap();
            out.extend(buf.iter().map(|&s| f32::from(s) / 32768.0));
        }
        (out, d.lag())
    }

    /// Chỗ `needle` khớp nhất trong `hay`.
    fn best_shift(hay: &[f32], needle: &[f32], range: std::ops::Range<usize>) -> usize {
        range
            .max_by(|&a, &b| {
                let dot =
                    |s: usize| -> f32 { needle.iter().zip(&hay[s..]).map(|(x, y)| x * y).sum() };
                dot(a).total_cmp(&dot(b))
            })
            .unwrap()
    }

    #[test]
    fn sound_comes_back_after_the_stated_delay_even_when_sentences_are_joined() {
        // Tiếng bật lên ở giữa nên chỗ khớp là duy nhất
        let mut a = vec![0.0; 3000];
        a.extend(
            tone(20_000)
                .iter()
                .enumerate()
                .map(|(i, s)| s * (1.0 - i as f32 / 20_000.0)),
        );
        let (first, delay) = encode(&a).unwrap();
        let (second, _) = encode(&a).unwrap();
        let gap = silence(7).unwrap();
        let (joined, lag) = decode_all(first.iter().chain(gap.iter()).chain(second.iter()));
        assert_eq!(joined.len(), (first.len() + 7 + second.len()) * FRAME);
        let start = (first.len() + 7) * FRAME;
        for from in [0, start] {
            let got = best_shift(&joined[from..], &a, 0..4096);
            assert!(
                got.abs_diff(delay + lag) <= 1,
                "từ {from}: {got}, nén {delay}, giải {lag}"
            );
        }
        let quiet = &joined[(first.len() + 3) * FRAME..start];
        assert!(quiet.iter().all(|s| s.abs() < 1e-3));
    }

    #[test]
    fn frames_survive_storage_and_damage_is_noticed() {
        let (f, _) = encode(&tone(5000)).unwrap();
        let bytes = f.to_bytes();
        assert_eq!(Frames::from_bytes(&bytes).unwrap(), f);
        for cut in [0, 3, 5, bytes.len() - 1] {
            assert!(Frames::from_bytes(&bytes[..cut]).is_err());
        }
        assert!(Frames::from_bytes(&[255; 9]).is_err());
    }
}
