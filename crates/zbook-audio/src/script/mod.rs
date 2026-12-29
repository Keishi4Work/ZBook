//! Lọc nội dung PDF rồi tách câu để đọc thành tiếng (`docs/11-nghe-sach.md`).
//!
//! Mọi thứ ở đây là hàm thuần trên chữ và tọa độ: cùng đầu vào thì ra cùng câu, nên câu không cần lưu.

mod book;
mod chapters;
mod furniture;
mod page;
mod regions;
mod sentences;

pub use book::{Passage, Script};
pub use chapters::{Chapter, chapters};
pub use furniture::furniture;
pub use page::{Line, Page, Rect, Token};
pub use regions::{Block, Carry, Found, Kind, Label, Layout, blocks};
pub use sentences::{Book, Choice, Pause, Sentence, Span, Word, is_vietnamese, sentences};
