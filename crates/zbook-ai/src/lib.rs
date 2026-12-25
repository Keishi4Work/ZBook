//! AI dạy học chạy local: vòng đời `llama-server`, thao tác Hỏi, Kiểm tra ý hiểu, Giải nghĩa.
//! Không phụ thuộc `gpui` hay `zbook-store`: nguồn đoạn và nhật ký vào qua trait hẹp,
//! nên từ đây không có đường nào ghi vào note.

pub mod backend;
pub mod download;
pub mod json_stream;
pub mod model;
pub mod net;
pub mod prompt;
pub mod retrieve;
pub mod scripted;
pub mod server;
pub mod tutor;
