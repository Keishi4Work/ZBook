//! Từ một câu tới tiếng đã nén kèm mốc từng từ (`docs/11-nghe-sach.md`).

pub mod aac;
mod cut;
mod engine;
mod say;
mod speaker;

pub use engine::Gpu;
pub use speaker::{Files, Mark, Speaker, Speech, Voice};
