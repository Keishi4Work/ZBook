//! Phần AI nhìn từ giao diện (07 mục 9). Tắt AI hay chưa có model thì đọc, tìm và ghi chú vẫn đủ.

use anyhow::Result;
use gpui::{App, Task};
use std::path::PathBuf;
use std::sync::Arc;
use zbook_ai::retrieve::PassageSource;
use zbook_ai::tutor::Tutor;
use zbook_core::anchor::TextPos;
use zbook_core::gate::PassageSet;
use zbook_core::{DocId, ProjectId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AiState {
    /// Người dùng tắt AI.
    Off,
    /// Bản cài này không có `llama-server`.
    NoRuntime,
    #[default]
    NoModel,
    /// Đang kiểm file model người dùng vừa chọn.
    Checking,
    /// Có đủ, chưa chạy: lượt hỏi đầu tiên sẽ khởi động.
    Idle,
    Starting,
    Ready,
    Busy,
    /// Hỏng nhiều lần liền, chờ bấm "Thử lại".
    Failed,
}

impl AiState {
    /// Hỏi được ngay, kể cả khi còn phải chờ khởi động.
    pub fn can_ask(self) -> bool {
        matches!(self, Self::Idle | Self::Starting | Self::Ready | Self::Busy)
    }

    /// Model đã nằm trong bộ nhớ.
    pub fn is_up(self) -> bool {
        matches!(self, Self::Ready | Self::Busy)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speed {
    #[default]
    Full,
    /// GPU thiếu bộ nhớ nên một phần chạy bằng CPU.
    Partly,
    /// Không dùng được GPU.
    Cpu,
}

impl Speed {
    /// Vì sao chậm, để nói với người dùng.
    pub fn why_slow(self) -> Option<&'static str> {
        match self {
            Self::Full => None,
            Self::Partly => Some(crate::strings::AI_SLOWER),
            Self::Cpu => Some(crate::strings::AI_ON_CPU),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelFile {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AiInfo {
    pub state: AiState,
    pub model: Option<ModelFile>,
    pub speed: Speed,
}

/// Đoạn đang bôi đen.
#[derive(Clone, Debug, PartialEq)]
pub struct Selected {
    /// Các câu chạm vào vùng bôi đen, thêm câu hai bên khi còn ngắn: đủ ngữ cảnh để hỏi.
    pub passages: PassageSet,
    /// Chỉ các câu chạm vào vùng bôi đen: phần người học nhờ kiểm. Ngoài phần này thì không tính là "còn thiếu".
    pub exact: PassageSet,
    /// Đúng chữ người dùng bôi đen, gọn thành một dòng.
    pub term: String,
    /// Bôi đen dài quá mức đọc một lần: hai phần trên chỉ có đoạn đầu.
    pub cut: bool,
}

pub trait AiService: 'static {
    fn info(&self) -> AiInfo;

    /// Báo mỗi khi [`Self::info`] đổi. Chỉ một nơi nghe.
    fn changes(&self) -> Option<flume::Receiver<()>>;

    /// Lấy lại cho mỗi câu hỏi mới: đổi model thì nó khác.
    fn tutor(&self) -> Tutor;

    /// Tìm trong mọi PDF của project, cho câu hỏi tự gõ.
    fn library(&self, project: ProjectId) -> Arc<dyn PassageSource>;

    fn selected(&self, doc: DocId, span: (TextPos, TextPos), cx: &App) -> Task<Result<Selected>>;

    /// Dùng file model có sẵn, tại chỗ. Đọc hết vài GB để kiểm nên mất vài chục giây.
    fn choose_model(&self, path: PathBuf, cx: &App) -> Task<Result<()>>;

    fn set_enabled(&self, on: bool);

    fn retry(&self);
}
