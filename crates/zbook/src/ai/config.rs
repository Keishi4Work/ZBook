//! `ai.json`: bật tắt, file model đã chọn, và bậc chạy được của từng model.

use crate::log::Log;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use zbook_ai::server::Remembered;
use zbook_store::write_atomic;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    /// Nạp sẵn model khi mở app, giữ nó trong lúc người dùng còn ở trong app.
    pub preload: bool,
    pub model: Option<Chosen>,
    /// Mọi file model đã kiểm, theo `id`: đổi qua lại không phải tải hay kiểm lại.
    pub files: BTreeMap<String, Chosen>,
    /// Model nào được tải vào thư mục khác chỗ của app.
    pub dirs: BTreeMap<String, PathBuf>,
    /// Theo `id` của model.
    machine: BTreeMap<String, Remembered>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            preload: true,
            model: None,
            files: BTreeMap::new(),
            dirs: BTreeMap::new(),
            machine: BTreeMap::new(),
        }
    }
}

/// File đã qua kiểm SHA-256. Cỡ và giờ sửa còn nguyên thì lần mở sau không phải đọc lại vài GB.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen {
    pub id: String,
    pub path: PathBuf,
    size: u64,
    modified_ms: u64,
}

fn stamp(path: &Path) -> std::io::Result<(u64, u64)> {
    let meta = std::fs::metadata(path)?;
    let modified = meta.modified()?.duration_since(UNIX_EPOCH);
    Ok((meta.len(), modified.map_or(0, |d| d.as_millis() as u64)))
}

impl Chosen {
    pub fn new(id: &str, path: &Path) -> std::io::Result<Self> {
        let (size, modified_ms) = stamp(path)?;
        Ok(Self {
            id: id.to_owned(),
            path: path.to_owned(),
            size,
            modified_ms,
        })
    }

    pub fn unchanged(&self) -> bool {
        stamp(&self.path).is_ok_and(|now| now == (self.size, self.modified_ms))
    }
}

impl Config {
    fn file(dir: &Path) -> PathBuf {
        dir.join("ai.json")
    }

    /// File hỏng thì dùng mặc định: chỉ mất công chọn lại model.
    pub fn read(dir: &Path, log: &Log) -> Self {
        let Ok(bytes) = std::fs::read(Self::file(dir)) else {
            return Self::default();
        };
        serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            log.line(&format!("ai.json: {e}"));
            Self::default()
        })
    }

    pub fn write(&self, dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir)?;
        write_atomic(&Self::file(dir), &serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }

    pub fn remembered(&self, model: &str) -> Remembered {
        self.machine.get(model).cloned().unwrap_or_default()
    }

    /// `true`: có gì mới để ghi.
    pub fn remember(&mut self, model: &str, now: Remembered) -> bool {
        if self.machine.get(model) == Some(&now) || now == Remembered::default() {
            return false;
        }
        self.machine.insert(model.to_owned(), now);
        true
    }
}
