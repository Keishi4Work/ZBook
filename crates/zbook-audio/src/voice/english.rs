//! Giọng chuyên tiếng Anh: Phonon 31M của Gradium. Chạy bằng CPU, trong tiến trình con riêng.

use super::aac::{self, Frames, RATE};
use super::engine::{Engine, Pcm, Session};
use super::say::{core, joint, prepare};
use super::speaker::{Mark, Voice, marks, trim, unpack};
use crate::script::is_vietnamese;
use anyhow::{Context as _, Result, bail, ensure};
use ptts::plan;
use ptts::preprocess::{Lang, Normalize};
use ptts::synth::{DeviceKind, Quant, SpeechOptions, Synth};
use ptts::tok::Tok;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use zbook_core::text::quality::is_english_marker;

/// Bốn luồng chỉ nhanh thêm 8%, mà chiếm gấp đôi CPU của phần còn lại trong máy.
const MAX_THREADS: usize = 2;
/// Bù cho nhỏ tiếng hơn VieNeu khoảng 2 dB, để sách hai thứ tiếng không phải vặn loa.
const GAIN: f32 = 1.25;
/// Mẫu tiếng trong một khung của model: 80 ms ở 24 kHz.
const FRAME: usize = 1920;
/// Câu ngắn hơn chừng này được gộp chung một lượt đọc.
const MAX_TOKENS: usize = 50;
const NORMALIZE: Normalize = Normalize::for_lang(Lang::En);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnglishFiles {
    pub model: PathBuf,
    pub tokenizer: PathBuf,
    /// Thư mục chứa các file giọng.
    pub voices: PathBuf,
    /// `libaudiocpp` và model căn chữ. Không có thì chỉ biết câu nào đang đọc.
    pub aligner: Option<(PathBuf, PathBuf)>,
}

pub struct EnglishSpeaker {
    synth: Synth,
    tokens: Tok,
    files: EnglishFiles,
    threads: usize,
    /// Chỉ nạp khi có câu cần căn: xuất file không cần.
    aligner: Option<Session>,
}

impl EnglishSpeaker {
    pub fn load(files: EnglishFiles, threads: usize) -> Result<Self> {
        xn::set_num_threads(threads.min(MAX_THREADS));
        let config = serde_json::from_str(include_str!("../../assets/phonon-31m-en.json"))?;
        let synth = Synth::builder(config, &files.model, NORMALIZE)
            .tokenizer_file(&files.tokenizer)
            .device(DeviceKind::Cpu)
            .quant(Quant::Q80)
            .build()
            .with_context(|| format!("không nạp được {}", files.model.display()))?;
        ensure!(
            synth.sample_rate() * 2 == RATE,
            "giọng tiếng Anh sai tần số"
        );
        Ok(Self {
            synth,
            tokens: Tok::open(&files.tokenizer)?,
            files,
            threads,
            aligner: None,
        })
    }

    pub fn speak(&mut self, words: &[&str], voice: &Voice) -> Result<Frames> {
        let Voice::English { file } = voice else {
            bail!("giọng này không phải của Phonon");
        };
        let text = text(words);
        if !text.contains(char::is_alphanumeric) {
            return Ok(Frames::default());
        }
        if !self.synth.voices().iter().any(|v| v == file) {
            self.synth
                .add_voice_file(file, &self.files.voices.join(file))?;
        }
        let samples = self.whole(&text, file)?;
        let pcm = trim(Pcm {
            samples: double(&samples),
            rate: RATE,
        });
        ensure!(!pcm.samples.is_empty(), "model không ra tiếng");
        Ok(aac::encode(&pcm.samples)?.0)
    }

    /// Đọc trọn câu. Model có lúc không biết dừng: nó bị ngắt ở trần mà không báo gì, nên tiếng chạm trần là hỏng.
    fn whole(&self, text: &str, file: &str) -> Result<Vec<f32>> {
        let rate = f64::from(self.synth.sample_rate()) / FRAME as f64;
        let chunks = plan::chunks(&self.tokens, text, NORMALIZE, MAX_TOKENS, rate)?;
        // Nhiều đoạn thì không biết đoạn nào chạm trần
        let most = match &chunks[..] {
            [one] => one.frame_budget * FRAME,
            _ => usize::MAX,
        };
        // Cùng câu thì cùng tiếng, trừ khi phải thử lại
        for seed in 1..=3 {
            let options = SpeechOptions::default().voice(file).seed(seed);
            let options = options.max_tokens_per_chunk(MAX_TOKENS);
            let samples = self.synth.say_with(text, &options)?;
            if samples.len() + FRAME < most {
                return Ok(samples);
            }
        }
        bail!("model đọc mãi không dừng");
    }

    /// Mốc từng từ cho tiếng đã tạo. `None` khi không có model căn chữ.
    pub fn align(&mut self, words: &[&str], frames: &Frames) -> Result<Option<Vec<Mark>>> {
        let Some((library, model)) = &self.files.aligner else {
            return Ok(None);
        };
        let prepared = readable(words);
        let said = spoken(&NORMALIZE.apply(&text(words)));
        if said.is_empty() || frames.is_empty() {
            return Ok(Some(Vec::new()));
        }
        let aligner = match &mut self.aligner {
            Some(aligner) => aligner,
            none => {
                let engine = Engine::load(library)?;
                none.insert(engine.open(model, "cohere_asr2", "align", self.threads, None)?)
            }
        };
        marks(aligner, &prepared, &said, &unpack(frames)?).map(Some)
    }
}

/// Chữ đưa cho Phonon, mỗi từ in một chuỗi. Nó đọc thẳng chữ in, tự đổi số và ký hiệu; ở đây chỉ sửa những chỗ nó đọc
/// sai hoặc nghỉ sai.
fn readable(words: &[&str]) -> Vec<String> {
    let dashed: Vec<String> = words.iter().map(|w| dashes(w)).collect();
    // "(i)" chỉ chắc là số thứ tự khi có "(ii)": "the current (i)" là một ký hiệu
    let listed = |number: &str| words.iter().any(|w| w.starts_with(number));
    let (ones, fives) = (listed("(ii)"), listed("(iv)"));
    // "domains—e.g.," là hai từ dính nhau
    let pieces = dashed.iter().enumerate().flat_map(|(at, word)| {
        let whole = !word.contains(char::is_alphanumeric);
        let pieces: Vec<&str> = match whole {
            true => vec![word],
            false => word.split('—').filter(|w| !w.is_empty()).collect(),
        };
        let counts =
            at == 0 || (word.starts_with("(i)") && ones) || (word.starts_with("(v)") && fives);
        pieces
            .into_iter()
            .map(move |piece| (at, tidy(piece, counts)))
    });
    let (owners, pieces): (Vec<usize>, Vec<String>) = pieces.unzip();
    let pieces: Vec<&str> = pieces.iter().map(String::as_str).collect();
    let mut out = vec![String::new(); words.len()];
    for (at, said) in owners.into_iter().zip(prepare(&pieces, false)) {
        if !out[at].is_empty() && !said.is_empty() {
            out[at].push_str(" — ");
        }
        // Bộ chuẩn hóa của Phonon bỏ được mọi dấu trừ chữ này
        out[at].push_str(&said.replace('đ', "d").replace('Đ', "D"));
    }
    for (at, said) in out.iter_mut().enumerate() {
        let word = &dashed[at];
        if !said.is_empty() && word.contains(char::is_alphanumeric) {
            // "the copy— which": gạch ngang ở mép từ cũng là chỗ nghỉ
            if word.starts_with('—') {
                said.insert_str(0, "— ");
            }
            if word.ends_with('—') {
                said.push_str(" —");
            }
        }
        if is_initial(words, at) {
            // "J. R. Smith": dấu chấm sau tên viết tắt làm nó nghỉ như hết câu
            said.truncate(said.trim_end_matches('.').len());
        }
    }
    out
}

fn is_initial(words: &[&str], at: usize) -> bool {
    const TITLED: [&str; 7] = [
        "appendix", "chapter", "figure", "lemma", "part", "section", "table",
    ];
    let capital = |w: &str| w.starts_with(char::is_uppercase);
    let word = words[at];
    let before = at.checked_sub(1).map(|b| words[b].to_lowercase());
    word.len() == 2
        && word.ends_with('.')
        && capital(word)
        && words.get(at + 1).is_some_and(|w| capital(w))
        // "A. Background" là tiêu đề, "Appendix B. Proofs" cũng vậy
        && match before {
            None => words.len() > 5,
            Some(before) => !TITLED.contains(&&*before),
        }
}

/// Hai gạch nối gõ thay cho gạch ngang dài: "word--word". Tham số như "--release" thì giữ nguyên.
fn dashes(word: &str) -> String {
    let (before, after) = match word.split_once("--") {
        Some(parts) if !parts.1.starts_with('-') => parts,
        _ => return word.to_owned(),
    };
    let alone = before.is_empty() && after.is_empty();
    if alone || before.ends_with(|c: char| c.is_alphanumeric() || ".,;?!)]”\"’".contains(c)) {
        return format!("{before}—{after}");
    }
    word.to_owned()
}

/// `counts`: "(i)" hay "(v)" ở đây là số thứ tự.
fn tidy(word: &str, counts: bool) -> String {
    const ROMAN: [&str; 9] = ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix"];
    /// Số đứng ngay sau những chữ này là số thật, không phải số của ghi chú chân trang.
    const COUNTED: [&str; 28] = [
        "algorithm",
        "appendix",
        "approx",
        "chap",
        "chapter",
        "corollary",
        "equation",
        "example",
        "exercise",
        "figs",
        "figure",
        "item",
        "lemma",
        "line",
        "note",
        "page",
        "part",
        "prop",
        "refs",
        "sect",
        "section",
        "secs",
        "spec",
        "step",
        "table",
        "tabs",
        "theorem",
        "version",
    ];
    // "(ii)" đọc là "hai"
    if let Some((number, tail)) = word.strip_prefix('(').and_then(|w| w.split_once(')'))
        && let Some(n) = ROMAN.iter().position(|r| *r == number)
        && (number.len() > 1 || counts)
    {
        return format!("({}){tail}", n + 1);
    }
    let word = word.replace("§§", "sections ").replace('§', "section ");
    // "before.7": số nhỏ trên đầu dòng, dính vào sau dấu câu. Chỉ bỏ khi chắc: thà đọc thừa còn hơn mất một con số
    let body = word.trim_end_matches(|c: char| c.is_ascii_digit());
    let text = body.trim_end_matches(|c: char| ".,;?!)]”\"".contains(c));
    let last = text.rsplit(|c: char| !c.is_alphabetic()).next();
    let last = last.unwrap_or_default();
    let after_text = last.chars().count() > 3
        && last.chars().all(char::is_lowercase)
        && !COUNTED.contains(&last);
    let note = (1..=3).contains(&(word.len() - body.len()))
        && body.len() > text.len()
        && (after_text || body[text.len()..].contains(']'));
    if note { body.to_owned() } else { word }
}

fn text(words: &[&str]) -> String {
    let words = readable(words);
    let words: Vec<&str> = (words.iter().map(String::as_str))
        .filter(|w| !w.is_empty())
        .collect();
    // Bộ chuẩn hóa đổi gạch ngang dài thành dấu cách, tức là mất chỗ nghỉ
    let mut out = String::new();
    for word in words.join(" ").split(' ') {
        if matches!(word, "—" | "–") {
            if !out.is_empty() && !out.ends_with(|c| ".,;:?!([{“‘«".contains(c)) {
                out.push(',');
            }
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

fn spoken(normalized: &str) -> Vec<String> {
    (normalized.split(joint).map(core))
        .filter(|w| !w.is_empty())
        .collect()
}

/// Gấp đôi tần số: 24 kHz thành 48 kHz, là mức mà cả app dùng. Mẫu cũ giữ nguyên, mẫu xen giữa nội suy bằng sinc có
/// cửa sổ Hann.
fn double(samples: &[f32]) -> Vec<f32> {
    const HALF: usize = 16;
    let taps: [f32; HALF] = std::array::from_fn(|i| {
        let x = i as f32 + 0.5;
        let window = 0.5 + 0.5 * (std::f32::consts::PI * x / HALF as f32).cos();
        window * (std::f32::consts::PI * x).sin() / (std::f32::consts::PI * x)
    });
    // Để dòng một chiều đi qua nguyên vẹn
    let gain = GAIN / (2.0 * taps.iter().sum::<f32>());
    let at = |i: Option<usize>| i.and_then(|i| samples.get(i)).copied().unwrap_or(0.0);
    let mut out = Vec::with_capacity(samples.len() * 2);
    for (n, sample) in samples.iter().enumerate() {
        let between: f32 = (taps.iter().enumerate())
            .map(|(k, tap)| tap * (at(n.checked_sub(k)) + at(Some(n + 1 + k))))
            .sum();
        out.extend([sample * GAIN, between * gain].map(|s| s.clamp(-1.0, 1.0)));
    }
    out
}

/// Câu này nên giao cho giọng tiếng Anh không. `english_book`: cả cuốn là tiếng Anh.
///
/// Câu Việt có xen từ tiếng Anh thì giữ một giọng từ đầu tới cuối. Câu quá ngắn để đoán, như "MapReduce", theo tiếng
/// của cuốn sách.
pub fn sounds_english(words: &[&str], english_book: bool) -> bool {
    /// Ít hơn chừng này từ thì phải rõ hẳn mới đoán.
    const SURE: usize = 6;
    let (mut all, mut english, mut vietnamese, mut named) = (0, 0, 0, true);
    for printed in words.iter().flat_map(|w| w.split(joint)) {
        let word = core(printed);
        if word.is_empty() || !word.chars().any(char::is_alphabetic) {
            continue;
        }
        all += 1;
        if word.chars().any(is_vietnamese) {
            vietnamese += 1;
            named &= printed
                .chars()
                .find(|c| c.is_alphabetic())
                .is_some_and(char::is_uppercase);
        } else if is_english_marker(&word) {
            english += 1;
        }
    }
    if vietnamese > 0 {
        // "Nguyễn Văn An wrote the first version.", hoặc "café"
        return english_book && (vietnamese * 2 <= all || (all < SURE && named));
    }
    let sure = match all {
        ..SURE => english >= 2 && english * 2 >= all,
        _ => english * 8 >= all,
    };
    english_book || sure
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sounds(text: &str, book: bool) -> bool {
        sounds_english(&text.split(' ').collect::<Vec<_>>(), book)
    }

    #[test]
    fn each_sentence_goes_to_the_voice_that_can_read_it() {
        for text in [
            "The memory of what we read is not a copy of the page.",
            "It is the attempt to recall that makes learning last.",
            "Why does this matter?",
        ] {
            assert!(sounds(text, false) && sounds(text, true), "{text}");
        }
        for text in [
            "Trong chương này ta dùng MapReduce và the reduce phase of the job.",
            "Hàm loss được tính bằng cross-entropy trên toàn bộ batch.",
            "Mục lục này do biên tập viên soạn lại.",
        ] {
            assert!(!sounds(text, false), "{text}");
        }
        // Quá ngắn, hoặc không có dấu hiệu gì: theo cuốn sách
        for text in [
            "MapReduce",
            "Why?",
            "Chapter 3",
            "Bai tap nay kho qua di thoi nhe",
        ] {
            assert!(!sounds(text, false) && sounds(text, true), "{text}");
        }
        // Tên Việt trong sách tiếng Anh không làm đổi giọng
        assert!(sounds("The idea came from Nguyễn Văn An in 1998.", true));
        assert!(sounds("Nguyễn Văn Ánh", true));
        for text in ["Cuốn sách này được dịch từ tiếng Anh.", "Cảm ơn rất nhiều."]
        {
            assert!(!sounds(text, true), "{text}");
        }
    }

    #[test]
    fn twice_the_rate_keeps_the_same_wave() {
        let wave = |i: usize, rate: f32| {
            0.5 * (2.0 * std::f32::consts::PI * 3000.0 * i as f32 / rate).sin()
        };
        let slow: Vec<f32> = (0..2400).map(|i| wave(i, 24_000.0)).collect();
        let fast = double(&slow);
        assert_eq!(fast.len(), 4800);
        for (i, got) in fast.iter().enumerate().skip(100).take(4600) {
            let want = GAIN * wave(i, 48_000.0);
            assert!((got - want).abs() < 0.01, "{i}: {got} và {want}");
        }
    }

    #[test]
    fn numbers_and_symbols_are_said_in_english() {
        let words: Vec<&str> = "Smith et al. (2019) ran 12 km/h [4], i.e. 25% faster."
            .split(' ')
            .collect();
        let said = NORMALIZE.apply(&text(&words)).into_owned();
        assert!(said.contains("and others"), "{said}");
        assert!(said.contains("that is") && !said.contains('['), "{said}");
        assert!(!said.chars().any(is_vietnamese), "{said}");
        let name = NORMALIZE
            .apply(&text(&["Nguyễn", "Đạt", "wrote", "it."]))
            .into_owned();
        assert!(name.is_ascii(), "{name}");
        let initials = "Written by J. R. Smith in part I.".split(' ');
        let initials = text(&initials.collect::<Vec<_>>());
        assert_eq!(initials, "Written by J R Smith in part I.");
    }

    #[test]
    fn printed_habits_are_not_read_out() {
        for (printed, said) in [
            (
                "some domains—e.g., images",
                "some domains, for example, images",
            ),
            ("as before.7 We go", "as before. We go"),
            ("in 2018].4", "in 2018]."),
            ("see Fig.3 and p.12", "see Fig.3 and p.12"),
            ("version 1.5 of Python3", "version 1.5 of Python3"),
            ("(ii) the data", "(2) the data"),
            (
                "the harms (§5.1: fairness)",
                "the harms (section 5.1: fairness)",
            ),
            ("the model — a net — learns", "the model, a net, learns"),
            ("the copy— which fades", "the copy, which fades"),
            ("the copy —which fades", "the copy, which fades"),
            ("said \"yes\" — and left", "said \"yes\", and left"),
            ("it grew 40% — more", "it grew 40%, more"),
            ("one word--another -- here", "one word, another, here"),
            ("run it with --release now", "run it with --release now"),
            ("Really? — yes", "Really? yes"),
            (
                "the current (i) and speed (v)",
                "the current (i) and speed (v)",
            ),
            ("we (i) read and (ii) write", "we (1) read and (2) write"),
            ("see section.3 of it", "see section.3 of it"),
            (
                "Sept.11 and Table.3 at localhost:80",
                "Sept.11 and Table.3 at localhost:80",
            ),
            ("Appendix B. Proofs", "Appendix B. Proofs"),
            ("A. Background", "A. Background"),
        ] {
            assert_eq!(text(&printed.split(' ').collect::<Vec<_>>()), said);
        }
        let said = NORMALIZE.apply("the harms (section 5.10: fairness)");
        assert!(said.contains("section 5 point 10"), "{said}");
    }
}
