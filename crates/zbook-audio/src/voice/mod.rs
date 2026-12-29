//! Từ một câu tới tiếng đã nén kèm mốc từng từ (`docs/11-nghe-sach.md`).

pub mod aac;
mod cut;
mod engine;
mod english;
mod say;
mod speaker;

pub use engine::Gpu;
pub use english::{EnglishFiles, EnglishSpeaker, sounds_english};
pub use speaker::{Cast, Files, Mark, Speaker, Speech, Voice};
