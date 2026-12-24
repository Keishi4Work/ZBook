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
        /// Bản sao lưu mới hơn mà không đọc được. Phải báo người dùng.
        unread: Option<PathBuf>,
    },
    /// File cũ hỏng hoặc mất, và không bản sao lưu nào dùng được: đang là kho trống. Phải báo người dùng.
    Lost {
        /// `None` khi file cũ đã biến mất.
        kept: Option<PathBuf>,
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
    let mut trust = Trust::Session;
    loop {
        let (text, text_state) = open_text(&paths.text_db, now, trust)?;
        match reconcile(&user, &text) {
            Ok(reconciled) => {
                let report = OpenReport {
                    user: user_state,
                    text: text_state,
                    reconciled,
                };
                return Ok((user, text, report));
            }
            // `zbook.db` vừa qua `quick_check`, nên chỗ hỏng nằm ở `text.db`.
            Err(Error::Corrupt(_)) if trust != Trust::Nothing => {
                trust = match trust {
                    Trust::Session => Trust::AfterCheck,
                    _ => Trust::Nothing,
                };
            }
            Err(e) => return Err(e),
        }
    }
}

/// Tin `text.db` tới mức nào. File này có thể vài trăm MB và `quick_check` phải đọc hết, nên không chạy mọi lần.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trust {
    /// Phiên trước đóng êm và mới kiểm trong [`CHECK_EVERY_MS`] thì khỏi kiểm.
    Session,
    /// Luôn chạy `quick_check`.
    AfterCheck,
    /// Đã kiểm mà vẫn lỗi: thay cả file.
    Nothing,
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
        // Luôn dời, kể cả khi file chính không còn: `-wal` sót lại sẽ bị SQLite áp lên bản sao lưu vừa chép.
        let kept = set_aside(db, now)?;
        had_file.then_some(kept)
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
            taken_at: b.file.taken_at_ms(),
            backup: b.file.path,
            kept,
            unread: b.unread,
        },
        (None, kept) => UserDb::Lost { kept },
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

fn open_text(db: &Path, now: i64, trust: Trust) -> Result<(Connection, TextDb)> {
    let new = is_missing_or_empty(db)?;
    let opened = if trust == Trust::Nothing {
        Err(Error::Corrupt("không đối chiếu được".into()))
    } else {
        try_open_text(db, now, trust)
    };
    let kept = match opened {
        Ok((conn, _)) if new => return Ok((conn, TextDb::Created)),
        Ok((conn, true)) => return Ok((conn, TextDb::RebuildingIndex)),
        Ok((conn, false)) => return Ok((conn, TextDb::Opened)),
        Err(Error::Corrupt(_)) => {
            // Dựng lại được nên chỉ giữ bản hỏng mới nhất, khỏi chiếm vài trăm MB mỗi lần.
            for old in set_aside_files(db)? {
                let _ = fs::remove_file(old);
            }
            set_aside(db, now)?
        }
        Err(e) => return Err(e),
    };
    let (conn, _) = try_open_text(db, now, Trust::Session)?;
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

/// Trả về kết nối và việc chỉ mục có đang phải dựng lại không.
fn try_open_text(db: &Path, now: i64, trust: Trust) -> Result<(Connection, bool)> {
    let conn = schema::connect_text(db)?;
    let (from, _) = schema::migrate(&conn, TEXT_DB, TEXT_MIGRATIONS)?;
    if from == 0 {
        meta::set(&conn, CHECKED_AT, Some(&now.to_string()))?;
    } else if trust == Trust::AfterCheck || check_due(&conn, now)? {
        check_text(&conn)?;
        meta::set(&conn, CHECKED_AT, Some(&now.to_string()))?;
    }
    meta::set(&conn, IN_USE, Some("1"))?;
    let rebuilding = index::rebuild_pending(&conn)?;
    Ok((conn, rebuilding))
}

/// Có khóa này nghĩa là phiên trước không đóng êm, hoặc đã gặp dữ liệu hỏng.
const IN_USE: &str = "in_use";
const CHECKED_AT: &str = "checked_at";
const CHECK_EVERY_MS: i64 = 7 * 24 * 3600 * 1000;

/// Gọi khi đóng kho mà không gặp dữ liệu hỏng: lần mở sau khỏi `quick_check`.
pub(crate) fn mark_closed(text: &Connection) -> Result<()> {
    meta::set(text, IN_USE, None)
}

fn check_due(text: &Connection, now: i64) -> Result<bool> {
    let last: Option<i64> = meta::get(text, CHECKED_AT)?.and_then(|v| v.parse().ok());
    Ok(meta::get(text, IN_USE)?.is_some()
        || last.is_none_or(|t| !(0..CHECK_EVERY_MS).contains(&(now - t))))
}

/// `quick_check` cả file. Chỉ chỉ mục hỏng thì ra lệnh dựng lại; bảng thường hỏng thì báo `Corrupt`.
fn check_text(text: &Connection) -> Result<()> {
    let healthy = match schema::quick_check(text, None) {
        Ok(bad) => bad.is_empty(),
        Err(Error::Corrupt(_)) => false,
        Err(e) => return Err(e),
    };
    if healthy {
        return Ok(());
    }
    for t in TEXT_TABLES {
        if let Some(bad) = schema::quick_check(text, Some(t))?.into_iter().next() {
            return Err(Error::Corrupt(bad));
        }
    }
    index::start_rebuild(text)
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
