//! Mở kho: tạo hoặc nâng cấp hai DB, cứu DB hỏng, rồi đối chiếu (07 mục 3, 12.1).

use crate::backup::{self, BackupKind};
use crate::error::{Error, Result};
use crate::reconcile::{Reconciled, reconcile, reset_store_uuid};
use crate::schema::{self, TEXT_DB, TEXT_MIGRATIONS, USER_DB, USER_MIGRATIONS};
use crate::{index, meta};
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};

/// Vị trí các file trong `<data_dir>`.
#[derive(Clone, Debug)]
pub struct Paths {
    pub user_db: PathBuf,
    pub text_db: PathBuf,
    pub backups: PathBuf,
}

impl Paths {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            user_db: data_dir.join(USER_DB),
            text_db: data_dir.join(TEXT_DB),
            backups: data_dir.join("backups"),
        }
    }
}

/// Chuyện đã xảy ra với `zbook.db`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UserDb {
    Opened,
    Created,
    /// File cũ hỏng, đã mở bản sao lưu. Phải báo người dùng mất dữ liệu từ `taken_at`.
    Restored {
        backup: PathBuf,
        taken_at: Option<i64>,
        /// File hỏng được giữ lại ở đây; `None` khi file cũ đã biến mất.
        kept: Option<PathBuf>,
    },
    /// File cũ hỏng và không có bản sao lưu nào dùng được: đang là kho trống. Phải báo người dùng.
    Lost {
        kept: PathBuf,
    },
}

/// Chuyện đã xảy ra với `text.db`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextDb {
    Opened,
    Created,
    /// Chỉ mục hỏng hoặc đang dựng lại dở. Chạy nền từ chữ đã trích, không OCR lại; tìm kiếm có thể thiếu.
    RebuildingIndex,
    /// Cả file hỏng: tạo mới, mọi PDF phải xử lý lại.
    Recreated {
        kept: PathBuf,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenReport {
    pub user: UserDb,
    pub text: TextDb,
    pub reconciled: Reconciled,
}

/// Hai kết nối ghi, đã nâng cấp và khớp nhau.
pub fn open_connections(paths: &Paths, now: i64) -> Result<(Connection, Connection, OpenReport)> {
    if let Some(dir) = paths.user_db.parent() {
        fs::create_dir_all(dir).map_err(Error::io(dir))?;
    }
    let (user, user_state) = open_user(paths, now)?;
    let (text, text_state) = open_text(&paths.text_db, now)?;
    let reconciled = reconcile(&user, &text)?;
    Ok((
        user,
        text,
        OpenReport {
            user: user_state,
            text: text_state,
            reconciled,
        },
    ))
}

fn is_missing_or_empty(path: &Path) -> Result<bool> {
    match fs::metadata(path) {
        Ok(m) => Ok(m.len() == 0),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(Error::io(path)(e)),
    }
}

fn open_user(paths: &Paths, now: i64) -> Result<(Connection, UserDb)> {
    let db = &paths.user_db;
    let had_file = db.exists();
    let kept = if is_missing_or_empty(db)? {
        // Có sao lưu mà thiếu file: lần khôi phục trước bị ngắt giữa chừng, hoặc file bị xóa nhầm.
        if backup::list(&paths.backups)?.is_empty() {
            let conn = schema::connect_user(db)?;
            schema::migrate(&conn, USER_DB, USER_MIGRATIONS)?;
            return Ok((conn, UserDb::Created));
        }
        had_file.then(|| set_aside(db, now)).transpose()?
    } else {
        match try_open_user(paths, now) {
            Ok(conn) => return Ok((conn, UserDb::Opened)),
            Err(Error::Corrupt(_)) => Some(set_aside(db, now)?),
            // Khóa, thiếu quyền, bản mới hơn: file không hỏng, đừng thay.
            Err(e) => return Err(e),
        }
    };

    let restored = backup::restore_latest(&paths.backups, db)?;
    let conn = schema::connect_user(db)?;
    schema::migrate(&conn, USER_DB, USER_MIGRATIONS)?;
    reset_store_uuid(&conn)?;
    let state = match (restored, kept) {
        (Some(b), kept) => UserDb::Restored {
            taken_at: b.taken_at_ms(),
            backup: b.path,
            kept,
        },
        (None, Some(kept)) => UserDb::Lost { kept },
        (None, None) => UserDb::Created,
    };
    Ok((conn, state))
}

fn try_open_user(paths: &Paths, now: i64) -> Result<Connection> {
    let conn = schema::connect_user(&paths.user_db)?;
    if let Some(bad) = schema::quick_check(&conn, None)?.into_iter().next() {
        return Err(Error::Corrupt(bad));
    }
    let latest = USER_MIGRATIONS.last().map_or(0, |m| m.to);
    let version = schema::version(&conn)?;
    if version > 0 && version < latest {
        backup::create(&conn, &paths.backups, BackupKind::PreMigration, now)?;
    }
    schema::migrate(&conn, USER_DB, USER_MIGRATIONS)?;
    Ok(conn)
}

fn open_text(db: &Path, now: i64) -> Result<(Connection, TextDb)> {
    let new = is_missing_or_empty(db)?;
    let kept = match try_open_text(db) {
        Ok((conn, _)) if new => return Ok((conn, TextDb::Created)),
        Ok((conn, rebuilding)) => {
            let state = if rebuilding {
                TextDb::RebuildingIndex
            } else {
                TextDb::Opened
            };
            return Ok((conn, state));
        }
        Err(Error::Corrupt(_)) => {
            // Dựng lại được nên chỉ giữ bản hỏng mới nhất, khỏi chiếm vài trăm MB mỗi lần.
            for old in set_aside_files(db)? {
                let _ = fs::remove_file(old);
            }
            set_aside(db, now)?
        }
        Err(e) => return Err(e),
    };
    let (conn, _) = try_open_text(db)?;
    Ok((conn, TextDb::Recreated { kept }))
}

/// Các bảng thường của `text.db`; còn lành thì chỉ mục dựng lại được.
const TEXT_TABLES: [&str; 6] = [
    "meta",
    "doc_ref",
    "page",
    "note_text",
    "note_link",
    "key_points",
];

fn try_open_text(db: &Path) -> Result<(Connection, bool)> {
    let conn = schema::connect_text(db)?;
    schema::migrate(&conn, TEXT_DB, TEXT_MIGRATIONS)?;
    let rebuild = needs_check(&conn)? && {
        let bad = match schema::quick_check(&conn, None) {
            Ok(bad) => bad,
            Err(Error::Corrupt(e)) => vec![e],
            Err(e) => return Err(e),
        };
        if !bad.is_empty() {
            for t in TEXT_TABLES {
                if let Some(e) = schema::quick_check(&conn, Some(t))?.into_iter().next() {
                    return Err(Error::Corrupt(e));
                }
            }
            index::start_rebuild(&conn)?;
        }
        true
    };
    if rebuild {
        meta::set(&conn, CHECK_NEXT_OPEN, None)?;
    }
    // Từ đây tới lúc đóng êm, lần mở sau phải kiểm tra.
    let pending = index::rebuild_pending(&conn)?;
    Ok((conn, pending))
}

const CHECK_NEXT_OPEN: &str = "check_next_open";

fn needs_check(_conn: &Connection) -> Result<bool> {
    Ok(true)
}

fn set_aside_prefix(db: &Path) -> String {
    format!(
        "{}.hong-",
        db.file_name().unwrap_or_default().to_string_lossy()
    )
}

fn set_aside_files(db: &Path) -> Result<Vec<PathBuf>> {
    let Some(dir) = db.parent() else {
        return Ok(Vec::new());
    };
    let prefix = set_aside_prefix(db);
    Ok(fs::read_dir(dir)
        .map_err(Error::io(dir))?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(&prefix))
        })
        .collect())
}

/// Dời file hỏng sang tên khác, cùng `-wal` và `-shm`: file cũ còn cứu được bằng tay, và WAL cũ không bị áp
/// nhầm vào file mới.
fn set_aside(db: &Path, now: i64) -> Result<PathBuf> {
    let name = db.file_name().unwrap_or_default().to_string_lossy();
    let kept = db.with_file_name(format!("{}{now}", set_aside_prefix(db)));
    for suffix in ["-wal", "-shm", ""] {
        let from = db.with_file_name(format!("{name}{suffix}"));
        let to = PathBuf::from(format!("{}{suffix}", kept.display()));
        match fs::rename(&from, &to) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(Error::io(from)(e)),
        }
    }
    Ok(kept)
}
