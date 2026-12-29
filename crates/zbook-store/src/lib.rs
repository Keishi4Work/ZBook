//! SQLite, thư mục project, sao lưu (07 mục 3, 6, 12.1).
//!
//! Hai lớp:
//! - Các module `project`, `doc`, `note`, `page`, `progress`, `mark`, `search`… là hàm SQL thuần nhận
//!   `&Connection`. Không luồng, không trạng thái, test trực tiếp được.
//! - [`Store`] giữ các luồng và kết nối, chạy các hàm đó đúng chỗ:
//!
//! ```ignore
//! let (store, report) = Store::open(&data_dir, |line| eprintln!("{line}"))?;
//! let docs = store.read(move |c| doc::list(c, project)).await?;
//! store.user(move |c| doc::remove(c, project, id, now_ms())).await?;
//! let turn = store.new_search();
//! let hits = store.search(turn, move |c| search::first_hits(&Fts5(c), &query, scope)).await?;
//! ```
//!
//! Hàm ghi bảng của `zbook.db` chạy trong [`Store::user`], của `text.db` trong [`Store::text`]. Hàm đọc chạy
//! trong [`Store::read`], nơi thấy cả hai DB.

pub mod backup;
pub mod clear;
pub mod doc;
mod error;
pub mod evidence;
pub mod folder;
pub mod geom;
pub mod index;
pub mod mark;
pub mod meta;
pub mod note;
pub mod notes;
mod open;
mod order;
pub mod page;
pub mod passage;
pub mod progress;
pub mod project;
pub mod project_file;
pub mod reconcile;
pub mod schema;
pub mod search;
mod service;
pub mod turn;
mod util;

pub use error::{Error, Result};
pub use index::{Fts5, PageHit, Scope, TextIndex};
pub use open::{OpenReport, Paths, TextDb, UserDb, open_connections};
pub use rusqlite::Connection;
pub use service::{Generation, Reply, Store};
pub use util::{clean_path, note_key, now_ms, path_key, write_atomic};
