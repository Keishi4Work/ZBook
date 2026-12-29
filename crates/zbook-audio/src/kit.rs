//! Những thứ phải tải về mới nghe được, và các giọng có sẵn trong app.

use crate::voice::Voice;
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

impl Kit {
    pub const ALL: [Self; 2] = [Self::Voice, Self::Words];

    pub fn id(self) -> &'static str {
        match self {
            Self::Voice => "voice",
            Self::Words => "words",
        }
    }

    pub fn parts(self) -> &'static [Part] {
        const VOICE: &[Part] = &[SPEAKER, DICTIONARY, LAYOUT];
        const WORDS: &[Part] = &[ALIGNER];
        match self {
            Self::Voice => VOICE,
            Self::Words => WORDS,
        }
    }

    pub fn size(self) -> u64 {
        self.parts().iter().map(|p| p.size).sum()
    }
}

/// Một giọng của VieNeu.
#[derive(Debug, Deserialize)]
pub struct Reader {
    pub id: String,
    pub name: String,
    pub female: bool,
    /// "Bắc", "Trung" hoặc "Nam".
    pub region: String,
    pub style: String,
    #[serde(flatten)]
    pub voice: Voice,
}

static READERS: LazyLock<Vec<Reader>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/voices.json")).expect("voices.json sai định dạng")
});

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voices_and_parts_are_usable() {
        assert_eq!(readers().len(), 25);
        assert_eq!(reader("khong-co").id, DEFAULT);
        for r in readers() {
            assert_eq!(r.voice.speaker.split(',').count(), 192, "{}", r.id);
            assert!(r.voice.codes.split_whitespace().count() > 100, "{}", r.id);
            assert!(["Bắc", "Trung", "Nam"].contains(&&*r.region), "{}", r.id);
        }
        for part in Kit::ALL.iter().flat_map(|k| k.parts()) {
            assert!(part.url.starts_with("https://") && part.sha256.len() == 64);
        }
    }
}
