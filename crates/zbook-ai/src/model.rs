//! Danh sách model đã kiểm thử, đọc từ `assets/models.toml`.

use std::{fs::File, io::Read, path::Path, sync::LazyLock};

use serde::Deserialize;
use sha2::{Digest, Sha256};

/// Bản `llama-server` đóng kèm app.
pub const LLAMA_BUILD: u32 = 12939;

static MODELS: LazyLock<Vec<ModelProfile>> = LazyLock::new(|| {
    parse(include_str!("../../../assets/models.toml")).expect("assets/models.toml sai định dạng")
});

/// Một bậc trong thang VRAM.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rung {
    /// Số lớp nằm trên GPU; 0 là chạy hoàn toàn bằng CPU.
    pub ngl: u32,
    pub ctx: u32,
}

impl Rung {
    pub fn is_cpu(self) -> bool {
        self.ngl == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sampling {
    pub temperature: f64,
    pub top_p: f64,
    pub top_k: u32,
    pub min_p: f64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelProfile {
    pub id: String,
    /// Tên hiện trên giao diện.
    pub name: String,
    #[serde(default)]
    pub default: bool,
    pub file: String,
    pub sha256: String,
    /// Trang phát hành, để xem giấy phép hoặc tự tải.
    pub page: String,
    pub url: String,
    pub size: u64,
    /// VRAM dùng ở bậc nhanh nhất.
    pub vram_gb: f32,
    pub license: String,
    /// Bản llama.cpp cũ nhất chạy đúng model này.
    pub min_build: u32,
    pub ladder: Vec<Rung>,
    pub sampling: Sampling,
    /// Gửi thêm `thinking_budget_tokens: 0` khi request có schema.
    pub thinking_budget_zero: bool,
    /// Model có được dùng để xét câu diễn đạt lại không (N13).
    pub paraphrase_judge: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum ModelFileError {
    #[error("File này không phải bản Zbook đã kiểm thử")]
    NotTested,
    #[error("không đọc được file model: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelsFile {
    model: Vec<ModelProfile>,
}

fn parse(text: &str) -> Result<Vec<ModelProfile>, toml::de::Error> {
    Ok(toml::from_str::<ModelsFile>(text)?.model)
}

pub fn models() -> &'static [ModelProfile] {
    &MODELS
}

pub fn default_model() -> &'static ModelProfile {
    MODELS.iter().find(|m| m.default).unwrap_or(&MODELS[0])
}

pub fn find(id: &str) -> Option<&'static ModelProfile> {
    MODELS.iter().find(|m| m.id == id)
}

/// Nhận diện file người dùng chọn bằng SHA-256, không dựa vào tên file.
/// Đọc hết vài GB nên phải gọi ở luồng nền.
pub fn identify_file(
    path: &Path,
    among: &'static [ModelProfile],
) -> Result<&'static ModelProfile, ModelFileError> {
    let sum = sha256_hex(File::open(path)?)?;
    (among.iter())
        .find(|m| m.sha256 == sum)
        .ok_or(ModelFileError::NotTested)
}

pub(crate) fn sha256_hex(mut reader: impl Read) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_list_is_usable() {
        assert_eq!(models().iter().filter(|m| m.default).count(), 1);
        assert_eq!(default_model().id, "bolt-e4b-q4_k_m");
        for m in models() {
            assert!(
                m.sha256.len() == 64 && m.sha256.bytes().all(|b| b"0123456789abcdef".contains(&b))
            );
            assert!(m.min_build <= LLAMA_BUILD);
            assert!(m.url.starts_with(&m.page) && m.url.ends_with(&m.file));
            assert_eq!(
                m.ladder.iter().position(|r| r.is_cpu()),
                Some(m.ladder.len() - 1)
            );
        }
        assert!(models().iter().all(|m| m.thinking_budget_zero));
    }

    #[test]
    fn sha256_is_streamed_correctly() {
        assert_eq!(
            sha256_hex(&b"abc"[..]).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn unknown_file_is_refused() {
        let path = std::env::temp_dir().join(format!("zbook-model-{}.gguf", std::process::id()));
        std::fs::write(&path, b"GGUF").unwrap();
        let err = identify_file(&path, models()).unwrap_err();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(err.to_string(), "File này không phải bản Zbook đã kiểm thử");
        assert!(matches!(
            identify_file(&path, models()),
            Err(ModelFileError::Io(_))
        ));
    }
}
