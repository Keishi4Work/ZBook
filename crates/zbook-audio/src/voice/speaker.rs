//! Một câu vào, tiếng đã nén kèm mốc từng từ ra. Chạy trong tiến trình con làm giọng.

use super::aac::{self, Decoder, FRAME, Frames, RATE};
use super::cut::{Rest, cut};
use super::engine::{Engine, Gpu, Pcm, Session};
use super::say::{groups, has_vietnamese, prepare, spoken};
use crate::script::is_vietnamese;
use anyhow::{Context as _, Result, bail, ensure};
use sea_g2p_rs::g2p::G2PEngine;
use sea_g2p_rs::lang::vi::Normalizer;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Dưới mức này là im lặng, tính trên từng ô 10 ms.
const QUIET: f32 = 0.004;
/// Chừa lại ở hai đầu khi cắt im lặng, để không cụt phụ âm gió.
const KEEP_HEAD_MS: usize = 40;
const KEEP_TAIL_MS: usize = 80;
/// Model ra tối đa 300 khung 80 ms, tức 24 giây, cho mỗi hơi.
const LONGEST_MS: usize = 23_900;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Files {
    /// `libaudiocpp`.
    pub library: PathBuf,
    pub model: PathBuf,
    /// `sea_g2p.bin`.
    pub dictionary: PathBuf,
    /// Model căn chữ. Không có thì chỉ biết câu nào đang đọc, không biết từ nào.
    pub aligner: Option<PathBuf>,
    /// `None`: chạy bằng CPU.
    pub gpu: Option<Gpu>,
}

/// Một giọng, và model nào đọc bằng giọng đó.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Voice {
    /// VieNeu: nội dung hai file tả một giọng có sẵn.
    Viet { codes: String, speaker: String },
    /// Phonon, chỉ đọc tiếng Anh: tên file giọng trong gói đã tải.
    English { file: String },
}

/// Hai người đọc một cuốn sách.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cast {
    pub main: Voice,
    /// Chỉ dùng khi đã tải gói tiếng Anh.
    pub english: Voice,
}

impl Voice {
    pub fn read(dir: &Path) -> Result<Self> {
        let read = |name: &str| {
            let path = dir.join(name);
            std::fs::read_to_string(&path)
                .with_context(|| format!("không đọc được {}", path.display()))
        };
        Ok(Self::Viet {
            codes: read("ref_codes.txt")?,
            speaker: read("speaker.emb.txt")?,
        })
    }
}

/// Các từ in từ `first` tới hết `last` được đọc trong khoảng này, tính từ đầu tiếng của câu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub first: u16,
    pub last: u16,
    pub start_ms: u32,
    pub end_ms: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Speech {
    /// Rỗng khi câu không có gì để đọc.
    pub frames: Frames,
    /// `None` khi chưa căn. Rỗng khi căn không được.
    pub marks: Option<Vec<Mark>>,
}

pub struct Speaker {
    normalizer: Normalizer,
    g2p: G2PEngine,
    voice: Session,
    aligner: Option<Session>,
}

impl Speaker {
    pub fn load(files: &Files, threads: usize) -> Result<Self> {
        let dictionary = files
            .dictionary
            .to_str()
            .context("đường dẫn từ điển không phải UTF-8")?;
        let g2p =
            G2PEngine::new(dictionary).with_context(|| format!("không mở được {dictionary}"))?;
        let engine = Engine::load(&files.library)?;
        // Thiếu phần tô từ thì vẫn nghe được
        let aligner = files.aligner.as_ref().and_then(|model| {
            engine
                .open(model, "cohere_asr2", "align", threads, None)
                .inspect_err(|e| eprintln!("nghe sách: không mở được model căn chữ: {e:#}"))
                .ok()
        });
        Ok(Self {
            normalizer: Normalizer::new("vi", Some(dictionary)),
            g2p,
            voice: engine.open(&files.model, "vieneu_v3_turbo", "tts", threads, files.gpu)?,
            aligner,
        })
    }

    /// Tên thiết bị đang làm giọng.
    pub fn device(&self) -> String {
        self.voice.device()
    }

    /// `words`: các từ in của câu, theo đúng thứ tự.
    pub fn speak(&mut self, words: &[&str], voice: &Voice) -> Result<Frames> {
        let Voice::Viet { codes, speaker } = voice else {
            bail!("giọng này không phải của VieNeu");
        };
        let (_, normalized) = self.reading(words);
        let said = spoken(&normalized);
        let phonemes = self.g2p.phonemize(&normalized);
        if said.is_empty() || phonemes.trim().is_empty() {
            return Ok(Frames::default());
        }
        let codes = codes.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut pcm = Pcm {
            samples: Vec::new(),
            rate: RATE,
        };
        let mut quiet = 0;
        for (phonemes, rest) in self.breaths(&normalized, phonemes) {
            let part = self.voice.speak(
                &phonemes,
                &[
                    ("reference_codes", &codes),
                    ("speaker_embedding", speaker.trim()),
                    // Cùng câu thì cùng tiếng
                    ("seed", "1"),
                    // Đã tự chia rồi: đừng cắt thêm
                    ("text_chunk_size", "1000000"),
                ],
            )?;
            ensure!(part.rate == RATE, "giọng ra {} Hz, cần {RATE}", part.rate);
            // Chạm trần của model thì phần sau đã bị bỏ mà thư viện không báo
            ensure!(
                part.samples.len() < LONGEST_MS * RATE as usize / 1000,
                "câu quá dài cho một hơi"
            );
            let part = trim(part);
            // Card đồ họa hỏng có thể trả về im lặng thay vì báo lỗi
            ensure!(!part.samples.is_empty(), "model không ra tiếng");
            pcm.samples.resize(pcm.samples.len() + quiet, 0.0);
            pcm.samples.extend(part.samples);
            quiet = (rest.ms() - KEEP_HEAD_MS - KEEP_TAIL_MS) * RATE as usize / 1000;
        }
        Ok(aac::encode(&pcm.samples)?.0)
    }

    /// Phiên âm của từng phần đọc liền một hơi. `whole` là phiên âm của cả câu.
    fn breaths(&self, normalized: &str, whole: String) -> Vec<(String, Rest)> {
        let words: Vec<&str> = normalized.split_whitespace().collect();
        let mut sizes: Vec<usize> = whole
            .split_whitespace()
            .map(|p| p.chars().count() + 1)
            .collect();
        if sizes.len() != words.len() {
            // Có từ lạ được đánh vần thành nhiều âm: chia theo số chữ
            let ratio = whole.chars().count() as f32 / normalized.chars().count().max(1) as f32;
            sizes = words
                .iter()
                .map(|w| (w.chars().count() as f32 * ratio) as usize + 1)
                .collect();
        }
        let parts = cut(&words, &sizes);
        if parts.len() == 1 {
            return vec![(whole, Rest::Mark)];
        }
        parts
            .into_iter()
            .map(|(range, rest)| (self.g2p.phonemize(&words[range].join(" ")), rest))
            .filter(|(phonemes, _)| phonemes.chars().any(char::is_alphanumeric))
            .collect()
    }

    /// Mốc từng từ cho tiếng đã tạo. `None` khi không có model căn chữ.
    pub fn align(&mut self, words: &[&str], frames: &Frames) -> Result<Option<Vec<Mark>>> {
        let (prepared, normalized) = self.reading(words);
        let said = spoken(&normalized);
        let Some(aligner) = self.aligner.as_mut() else {
            return Ok(None);
        };
        if said.is_empty() || frames.is_empty() {
            return Ok(Some(Vec::new()));
        }
        marks(aligner, &prepared, &said, &unpack(frames)?).map(Some)
    }

    /// Chữ đưa cho sea-g2p theo từng từ in, và chữ nó trả về.
    fn reading(&self, words: &[&str]) -> (Vec<String>, String) {
        let prepared = prepare(words, has_vietnamese(words));
        let text: Vec<&str> = prepared
            .iter()
            .map(String::as_str)
            .filter(|w| !w.is_empty())
            .collect();
        let normalized = self.normalizer.normalize(&text.join(" "), true);
        (prepared, normalized)
    }
}

/// Tiếng đã nén trở lại thành mẫu, bỏ phần trễ của bộ nén: mốc từ tính từ khung đầu.
pub(super) fn unpack(frames: &Frames) -> Result<Pcm> {
    let mut decoder = Decoder::new()?;
    let mut samples = Vec::with_capacity(frames.len() * FRAME);
    let mut buf = [0; FRAME];
    for frame in frames.iter() {
        decoder.decode(frame, &mut buf)?;
        samples.extend(buf.iter().map(|&s| f32::from(s) / 32768.0));
    }
    samples.drain(..decoder.lag().min(samples.len()));
    Ok(Pcm {
        samples,
        rate: RATE,
    })
}

pub(super) fn marks(
    aligner: &mut Session,
    prepared: &[String],
    said: &[String],
    pcm: &Pcm,
) -> Result<Vec<Mark>> {
    let language = if said.iter().any(|w| w.chars().any(is_vietnamese)) {
        "vi"
    } else {
        "en"
    };
    let heard = aligner.align(&said.join(" "), language, pcm)?;
    ensure!(
        heard.len() == said.len(),
        "căn ra {} từ, cần {}",
        heard.len(),
        said.len()
    );
    let ms = |sample: i64| {
        let at = (sample.max(0) as usize).min(pcm.samples.len());
        (at as u64 * 1000 / u64::from(pcm.rate)) as u32
    };
    groups(prepared, said)
        .into_iter()
        .map(|g| {
            Ok(Mark {
                first: u16::try_from(g.printed.start)?,
                last: u16::try_from(g.printed.end - 1)?,
                start_ms: ms(heard[g.spoken.start].start),
                end_ms: ms(heard[g.spoken.end - 1].end),
            })
        })
        .collect()
}

/// Bỏ im lặng ở hai đầu: quãng nghỉ giữa các câu do app đặt.
pub(super) fn trim(mut pcm: Pcm) -> Pcm {
    let window = pcm.rate as usize / 100;
    if window == 0 {
        return pcm;
    }
    let loud: Vec<bool> = pcm
        .samples
        .chunks(window)
        .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt() > QUIET)
        .collect();
    let Some((first, last)) = loud
        .iter()
        .position(|&l| l)
        .zip(loud.iter().rposition(|&l| l))
    else {
        pcm.samples.clear();
        return pcm;
    };
    let from = (first * window).saturating_sub(KEEP_HEAD_MS * window / 10);
    let to = ((last + 1) * window + KEEP_TAIL_MS * window / 10).min(pcm.samples.len());
    pcm.samples.truncate(to);
    pcm.samples.drain(..from);
    // Chỗ cắt có thể rơi vào giữa một dao động nhỏ
    let n = pcm.samples.len();
    let ramp = window.min(n / 2);
    for i in 0..ramp {
        let gain = i as f32 / ramp as f32;
        pcm.samples[i] *= gain;
        pcm.samples[n - 1 - i] *= gain;
    }
    pcm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_is_cut_but_the_edges_keep_some_room() {
        let mut samples = vec![0.0005; 48_000];
        samples.extend(vec![0.3; 24_000]);
        samples.extend(vec![0.0; 48_000]);
        let out = trim(Pcm {
            samples,
            rate: RATE,
        });
        assert_eq!(
            out.samples.len(),
            24_000 + 48 * (KEEP_HEAD_MS + KEEP_TAIL_MS)
        );
        assert!(out.samples[0] == 0.0 && out.samples[48 * KEEP_HEAD_MS] == 0.3);
        let quiet = trim(Pcm {
            samples: vec![0.0; 9_000],
            rate: RATE,
        });
        assert!(quiet.samples.is_empty());
    }
}
