//! Những thứ phải tải về mới nghe được, và các giọng có sẵn trong app.

use crate::voice::{Cast, Voice};
use serde::Deserialize;
use std::sync::LazyLock;

/// Một file trên mạng, ghim đúng bản đã thử.
#[derive(Debug)]
pub struct Part {
    /// Tên trên máy.
    pub file: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// Mỗi gói tải một lần.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kit {
    /// Đủ để nghe và xuất file.
    Voice,
    /// Thêm giọng chuyên đọc tiếng Anh.
    English,
    /// Thêm mốc từng từ, để tô sáng theo từ.
    Words,
}

/// VieNeu v3 Turbo, Apache-2.0.
pub const SPEAKER: Part = Part {
    file: "vieneu-v3-turbo-q8_0.gguf",
    url: "https://huggingface.co/pnnbao-ump/VieNeu-TTS-v3-Turbo/resolve/b5daee790bf7f94da74232259b4d8388dd2b80a7/gguf/vieneu-v3-turbo-q8_0.gguf",
    size: 187_917_664,
    sha256: "a60569e5d7dd6f24cbb7bb2e7c472bb988ad19563a4e78f0cc67cc53fd189bb4",
};

/// Từ điển phát âm của sea-g2p, Apache-2.0.
pub const DICTIONARY: Part = Part {
    file: "sea_g2p.bin",
    url: "https://raw.githubusercontent.com/pnnbao97/sea-g2p/2bc1c28968e50f03dd9ce937c0069800306cddef/python/sea_g2p/sea_g2p.bin",
    size: 62_829_820,
    sha256: "4346e690d0711ebc5231e7a42c5c88aaf6e40377e894b4617c018fd81c6f4096",
};

/// PP-DocLayoutV4, Apache-2.0: chỗ nào trên trang là thân bài, chỗ nào là chú thích, bảng, số trang.
pub const LAYOUT: Part = Part {
    file: "pp-doclayout-v4.onnx",
    url: "https://huggingface.co/PaddlePaddle/PP-DocLayoutV4_onnx/resolve/beb3488e0d7f3a3610d5dc9c2277de8fbdf40d1c/inference.onnx",
    size: 136_832_715,
    sha256: "47e158c877ba082674a00463e01a52aa84917f3ba5a2c77731688c85eb4b6e75",
};

/// Cohere Transcribe 2.0 Nano, Apache-2.0.
pub const ALIGNER: Part = Part {
    file: "cohere-transcribe-2.0-nano-q8_0.gguf",
    url: "https://huggingface.co/audio-cpp/audio.cpp-gguf/resolve/b0cc520b36ebcf0434a97184224a670677379895/Cohere-Transcribe-2-GGUF/cohere-transcribe-2.0-nano-q8_0.gguf",
    size: 544_394_400,
    sha256: "c2df7d2113cb12d230e04153ffc3610284f69d5eeb7b7f9735492ce5ef039fbe",
};

/// Phonon 31M của Gradium, Apache-2.0.
pub const ENGLISH: Part = Part {
    file: "phonon-31m-en-q8.gguf",
    url: "https://huggingface.co/gradium/phonon-31m-en/resolve/a924866d9e6e2ad91fc3c797d3ef28587f021026/model.q8.gguf",
    size: 64_512_352,
    sha256: "a7d9aad2cd6dc66473f24a08bc6d2939030ef4d751ef82349361fbef3272dbae",
};

pub const ENGLISH_TOKENS: Part = Part {
    file: "phonon-31m-en-tokenizer.json",
    url: "https://huggingface.co/gradium/phonon-31m-en/resolve/a924866d9e6e2ad91fc3c797d3ef28587f021026/tokenizer.json",
    size: 277_967,
    sha256: "691a00068fa7b989f2f3e5ae5daa2d1a5bb319f2d5360deafcfb19a8bb6e7936",
};

/// Một giọng trong bộ giọng của Phonon, Apache-2.0.
macro_rules! phonon_voice {
    ($name:literal, $id:literal, $sha256:literal) => {
        Part {
            file: concat!("phonon-", $name, ".safetensors"),
            url: concat!(
                "https://huggingface.co/gradium/phonon-voices/resolve/6eb682034a8b7ddf8b0cc14664975b93f1bcb403/voices/",
                $id,
                ".safetensors"
            ),
            size: 256_136,
            sha256: $sha256,
        }
    };
}

const ENGLISH_KIT: &[Part] = &[
    ENGLISH,
    ENGLISH_TOKENS,
    phonon_voice!(
        "preston",
        "qIxlZ7Ei8KvWlyQH",
        "6e04b84d3ae8751b22bca0a4f63936f9cb648f4f2182b2d0788071ea1c0b68a1"
    ),
    phonon_voice!(
        "trevor",
        "0zLApsZfVLLNaEGl",
        "dc1341c8937af5534e6bbcc5c0fc5e7c10312229b59061228074f93683fe2261"
    ),
    phonon_voice!(
        "delia",
        "nGzMHMPAWGaJFHOo",
        "a0c3dcb91b2247eca56536be9ae8e8becc1c807b1136c5fe101552d6a155b24a"
    ),
    phonon_voice!(
        "everly",
        "vjFyp2BcCyTlUmYb",
        "958ea94da14f46dd48c7f64adac11ed2ad2aa45f7ccd165dfebab5272664402e"
    ),
    phonon_voice!(
        "spencer",
        "JOW0vchyswkQUMDS",
        "cc9ac1107b0ffce282374a19beb7bfa95847724e6b7afbac991b4ae4277d5e6d"
    ),
    phonon_voice!(
        "hugh",
        "YyKcxPG7iIgS3jsK",
        "3169d74b47a54d1eb15e4c243f56393abe9fe90c7e1c308ecf96ee67618b152a"
    ),
    phonon_voice!(
        "imogen",
        "gDT1nz7Ie36ZhL-C",
        "1980ab3c35fa98a25b5f3b5e643fd852e14ca8a12a4a26b06aaf1abf2a8c68b1"
    ),
    phonon_voice!(
        "maeve",
        "6PWnV0Nq4wu7RVBT",
        "56494ee67d533ad227ff0dfd0b1c13ff5aa91f1ad6e596e66c2986ba3005e844"
    ),
];

impl Kit {
    pub const ALL: [Self; 3] = [Self::Voice, Self::English, Self::Words];

    pub fn id(self) -> &'static str {
        match self {
            Self::Voice => "voice",
            Self::English => "english",
            Self::Words => "words",
        }
    }

    pub fn parts(self) -> &'static [Part] {
        const VOICE: &[Part] = &[SPEAKER, DICTIONARY, LAYOUT];
        const WORDS: &[Part] = &[ALIGNER];
        match self {
            Self::Voice => VOICE,
            Self::English => ENGLISH_KIT,
            Self::Words => WORDS,
        }
    }

    pub fn size(self) -> u64 {
        self.parts().iter().map(|p| p.size).sum()
    }
}

/// Một giọng để người dùng chọn.
#[derive(Debug, Deserialize)]
pub struct Reader {
    pub id: String,
    pub name: String,
    pub female: bool,
    /// "Bắc", "Trung" hoặc "Nam". Giọng tiếng Anh thì "Mỹ" hoặc "Anh".
    pub region: String,
    pub style: String,
    #[serde(flatten)]
    pub voice: Voice,
}

impl Reader {
    pub fn is_english(&self) -> bool {
        matches!(self.voice, Voice::English { .. })
    }
}

fn list(json: &str) -> Vec<Reader> {
    serde_json::from_str(json).expect("danh sách giọng sai định dạng")
}

/// Giọng của VieNeu: đọc tiếng Việt, và câu Việt có xen tiếng Anh.
static READERS: LazyLock<Vec<Reader>> =
    LazyLock::new(|| list(include_str!("../assets/voices.json")));

/// Giọng của Phonon: chỉ đọc tiếng Anh. Giọng đầu là mặc định.
static ENGLISH_READERS: LazyLock<Vec<Reader>> =
    LazyLock::new(|| list(include_str!("../assets/voices-en.json")));

/// Giọng mặc định của chính VieNeu.
const DEFAULT: &str = "minh_quan_pro";

pub fn readers() -> &'static [Reader] {
    &READERS
}

/// Giọng mang tên này. Không còn giọng đó thì là giọng mặc định.
pub fn reader(id: &str) -> &'static Reader {
    let find = |id: &str| READERS.iter().find(|r| r.id == id);
    find(id).or_else(|| find(DEFAULT)).unwrap_or(&READERS[0])
}

pub fn english_readers() -> &'static [Reader] {
    &ENGLISH_READERS
}

/// Giọng tiếng Anh mang tên này. Không còn giọng đó thì là giọng mặc định.
pub fn english_reader(id: &str) -> &'static Reader {
    let found = ENGLISH_READERS.iter().find(|r| r.id == id);
    found.unwrap_or(&ENGLISH_READERS[0])
}

/// Giọng mang tên này, trong cả hai danh sách.
pub fn any_reader(id: &str) -> &'static Reader {
    let english = ENGLISH_READERS.iter().find(|r| r.id == id);
    english.unwrap_or_else(|| reader(id))
}

/// Hai người đọc theo `id` của họ.
pub fn cast(main: &str, english: &str) -> Cast {
    Cast {
        main: reader(main).voice.clone(),
        english: english_reader(english).voice.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voices_and_parts_are_usable() {
        assert_eq!(readers().len(), 25);
        assert_eq!(reader("khong-co").id, DEFAULT);
        for r in readers() {
            let Voice::Viet { codes, speaker } = &r.voice else {
                panic!("{}", r.id);
            };
            assert_eq!(speaker.split(',').count(), 192, "{}", r.id);
            assert!(codes.split_whitespace().count() > 100, "{}", r.id);
            assert!(["Bắc", "Trung", "Nam"].contains(&&*r.region), "{}", r.id);
        }
        assert_eq!(english_reader("khong-co").id, "preston");
        assert_eq!(english_readers().len() + 2, ENGLISH_KIT.len());
        for r in english_readers() {
            let Voice::English { file } = &r.voice else {
                panic!("{}", r.id);
            };
            assert!(ENGLISH_KIT.iter().any(|p| p.file == file), "{file}");
            assert!(["Mỹ", "Anh"].contains(&&*r.region), "{}", r.id);
            assert!(readers().iter().all(|other| other.id != r.id), "{}", r.id);
        }
        for part in Kit::ALL.iter().flat_map(|k| k.parts()) {
            assert!(part.url.starts_with("https://") && part.sha256.len() == 64);
        }
    }
}
