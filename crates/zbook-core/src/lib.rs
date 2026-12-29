//! Lõi nghiệp vụ của Zbook: kiểu dữ liệu và quy tắc thuần.
//!
//! Không I/O, không thread, không GPUI (`docs/07-architecture.md` mục 2.2). Mọi crate khác dựa vào
//! chữ ký ở đây, nên đổi chữ ký công khai là đổi hợp đồng giữa các crate.

pub mod anchor;
pub mod gate;
pub mod guide;
pub mod ids;
pub mod links;
pub mod query;
pub mod reading;
pub mod text;
pub mod tuning;
pub mod verdict;
pub mod verify;
pub mod workspace;

pub use ids::{DocHash, DocId, FolderId, NoteId, PageIx, ProjectId};
