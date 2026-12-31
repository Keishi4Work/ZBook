//! `listen.json`: giọng, tốc độ và cách tô chỗ đang đọc.

use crate::log::Log;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use zbook_store::write_atomic;
use zbook_ui::listen::{Paint, RATES, english_reader, reader};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub reader: String,
    /// Giọng đọc các câu tiếng Anh, khi đã tải gói tiếng Anh.
    pub english_reader: String,
    pub rate: f64,
    pub paint: Paint,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            reader: reader("").id.clone(),
            english_reader: english_reader("").id.clone(),
            rate: 1.0,
            paint: Paint::default(),
        }
    }
}

impl Config {
    fn file(dir: &Path) -> PathBuf {
        dir.join("listen.json")
    }

    /// File hỏng thì dùng mặc định: chỉ mất công chọn lại giọng.
    pub fn read(dir: &Path, log: &Log) -> Self {
        let Ok(bytes) = std::fs::read(Self::file(dir)) else {
            return Self::default();
        };
        let mut config: Self = serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            log.line(&format!("listen.json: {e}"));
            Self::default()
        });
        // Giọng đã bỏ khỏi app, hoặc số ai đó sửa tay
        config.reader = reader(&config.reader).id.clone();
        config.english_reader = english_reader(&config.english_reader).id.clone();
        if !RATES.contains(&config.rate) {
            config.rate = 1.0;
        }
        config
    }

    pub fn write(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)?;
        write_atomic(&Self::file(dir), &serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strange_file_never_stops_the_app() {
        let dir = tempfile::tempdir().unwrap();
        let log = Log::open(dir.path());
        assert_eq!(Config::read(dir.path(), &log), Config::default());
        let odd = r#"{"reader": "khong-co", "english_reader": "x", "rate": 99, "paint": "sentence", "moi": 1}"#;
        std::fs::write(dir.path().join("listen.json"), odd).unwrap();
        let config = Config::read(dir.path(), &log);
        let want = Config {
            paint: Paint::Sentence,
            ..Config::default()
        };
        assert_eq!(config, want);
        std::fs::write(dir.path().join("listen.json"), "hỏng").unwrap();
        assert_eq!(Config::read(dir.path(), &log), Config::default());
        want.write(dir.path()).unwrap();
        assert_eq!(Config::read(dir.path(), &log), want);
    }
}
