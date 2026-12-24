//! Sao lưu và khôi phục `zbook.db` (07 mục 12.1).

use crate::error::{Error, Result};
use crate::schema::{self, USER_DB, USER_MIGRATIONS};
use crate::util::{all, now_ms, tmp_beside, user_schema, write_atomic};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use zbook_core::DocHash;

pub const KEEP_DAILY: usize = 7;
pub const KEEP_PRE_MIGRATION: usize = 3;
pub const USERDATA_JSON: &str = "userdata.json";
const PRE_MIGRATION_SUFFIX: &str = "-truoc-nang-cap";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupKind {
    Daily,
    PreMigration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupFile {
    pub path: PathBuf,
    pub kind: BackupKind,
    /// `YYYYMMDD-HHMMSS` theo giờ máy.
    pub stamp: String,
    pub schema: u32,
}

impl BackupFile {
    /// `zbook-<ngày-giờ>-v<schema>.db`; bản trước nâng cấp có thêm đuôi, để đếm riêng.
    fn parse(path: PathBuf) -> Option<Self> {
        let name = path
            .file_name()?
            .to_str()?
            .strip_prefix("zbook-")?
            .strip_suffix(".db")?;
        let (name, kind) = match name.strip_suffix(PRE_MIGRATION_SUFFIX) {
            Some(n) => (n, BackupKind::PreMigration),
            None => (name, BackupKind::Daily),
        };
        let (stamp, schema) = name.split_once("-v")?;
        let ok = stamp.len() == 15
            && stamp.bytes().enumerate().all(|(i, b)| {
                if i == 8 {
                    b == b'-'
                } else {
                    b.is_ascii_digit()
                }
            });
        if !ok {
            return None;
        }
        Some(Self {
            kind,
            stamp: stamp.to_owned(),
            schema: schema.parse().ok()?,
            path,
        })
    }

    /// Giờ sao lưu, để báo "mất từ thời điểm nào".
    pub fn taken_at_ms(&self) -> Option<i64> {
        let s = &self.stamp;
        let iso = format!(
            "{}-{}-{} {}:{}:{}",
            &s[0..4],
            &s[4..6],
            &s[6..8],
            &s[9..11],
            &s[11..13],
            &s[13..15]
        );
        let conn = Connection::open_in_memory().ok()?;
        conn.query_row("SELECT unixepoch(?1, 'utc') * 1000", [iso], |r| r.get(0))
            .ok()?
    }
}

/// Mới nhất trước.
pub fn list(backups_dir: &Path) -> Result<Vec<BackupFile>> {
    let entries = match fs::read_dir(backups_dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(Error::io(backups_dir)(e)),
    };
    let mut out: Vec<_> = entries
        .filter_map(|e| BackupFile::parse(e.ok()?.path()))
        .collect();
    out.sort_by(|a, b| (&b.stamp, &b.path).cmp(&(&a.stamp, &a.path)));
    Ok(out)
}

fn local_stamp(conn: &Connection, at_ms: i64) -> Result<String> {
    Ok(conn.query_row(
        "SELECT strftime('%Y%m%d-%H%M%S', ?1 / 1000, 'unixepoch', 'localtime')",
        [at_ms],
        |r| r.get(0),
    )?)
}

/// Hôm nay (theo giờ máy) chưa có bản sao lưu hằng ngày nào.
pub fn daily_due(conn: &Connection, backups_dir: &Path, now: i64) -> Result<bool> {
    let today = local_stamp(conn, now)?;
    Ok(!list(backups_dir)?
        .iter()
        .any(|b| b.kind == BackupKind::Daily && b.stamp[..8] == today[..8]))
}

/// Tạo một bản sao lưu, kèm `userdata.json`, rồi xóa bớt bản cũ. `conn` không được đang trong giao dịch.
///
/// Bản mới được `quick_check` trước khi mang tên chính thức, nên DB đã hỏng ngầm không đẩy mất bản tốt.
pub fn create(
    conn: &Connection,
    backups_dir: &Path,
    kind: BackupKind,
    now: i64,
) -> Result<PathBuf> {
    fs::create_dir_all(backups_dir).map_err(Error::io(backups_dir))?;
    let db = user_schema(conn);
    let version: String = conn.query_row(
        &format!("SELECT value FROM {db}.meta WHERE key='schema'"),
        [],
        |r| r.get(0),
    )?;
    let suffix = match kind {
        BackupKind::Daily => "",
        BackupKind::PreMigration => PRE_MIGRATION_SUFFIX,
    };
    let stamp = local_stamp(conn, now)?;
    let path = backups_dir.join(format!("zbook-{stamp}-v{version}{suffix}.db"));
    let tmp = tmp_beside(&path);

    let write = || -> Result<()> {
        let tmp_str = tmp
            .to_str()
            .ok_or_else(|| Error::Invalid("đường dẫn sao lưu không phải Unicode".into()))?;
        conn.execute(&format!("VACUUM {db} INTO ?1"), [tmp_str])?;
        usable(&tmp)?;
        sync(&tmp)?;
        fs::rename(&tmp, &path).map_err(Error::io(&path))
    };
    if let Err(e) = write() {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    // Schema cũ hơn mã đang chạy thì chưa chắc đọc được bằng các câu truy vấn hiện tại.
    if version.parse() == Ok(USER_MIGRATIONS.last().map_or(0, |m| m.to)) {
        write_atomic(
            &backups_dir.join(USERDATA_JSON),
            &serde_json::to_vec_pretty(&user_data(conn, now)?)?,
        )?;
    }
    prune(backups_dir)?;
    Ok(path)
}

fn prune(backups_dir: &Path) -> Result<()> {
    let files = list(backups_dir)?;
    for (kind, keep) in [
        (BackupKind::Daily, KEEP_DAILY),
        (BackupKind::PreMigration, KEEP_PRE_MIGRATION),
    ] {
        for old in files.iter().filter(|b| b.kind == kind).skip(keep) {
            // Không xóa được (đang bị app khác mở) thì lần sau xóa.
            let _ = fs::remove_file(&old.path);
        }
    }
    Ok(())
}

/// `VACUUM INTO` không gọi fsync cho file đích.
fn sync(path: &Path) -> Result<()> {
    fs::OpenOptions::new()
        .write(true)
        .open(path)
        .and_then(|f| f.sync_all())
        .map_err(Error::io(path))
}

/// File là một `zbook.db` lành và app này đọc được.
fn usable(path: &Path) -> Result<()> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let bad = schema::quick_check(&conn, None)?;
    if let Some(first) = bad.first() {
        return Err(Error::Corrupt(first.clone()));
    }
    let found = schema::version(&conn)?;
    let known = USER_MIGRATIONS.last().map_or(0, |m| m.to);
    match found {
        0 => Err(Error::Corrupt("bản sao lưu trống".into())),
        v if v > known => Err(Error::NewerSchema {
            db: USER_DB,
            found,
            known,
        }),
        _ => Ok(()),
    }
}

/// Chép bản sao lưu lành mới nhất vào `target`. `None` khi không còn bản nào dùng được.
///
/// Nơi gọi phải dời file hỏng cùng `-wal`, `-shm` của nó đi trước.
pub(crate) fn restore_latest(backups_dir: &Path, target: &Path) -> Result<Option<Restored>> {
    let mut unread: Option<(PathBuf, Error)> = None;
    for b in list(backups_dir)? {
        let tmp = tmp_beside(target);
        let copied = match read_backup(&b.path) {
            Ok(bytes) => {
                // Chỗ đích không ghi được (đĩa đầy) thì bản cũ hơn cũng không cứu được gì
                if let Err(e) = write_new(&tmp, &bytes) {
                    let _ = fs::remove_file(&tmp);
                    return Err(e);
                }
                usable(&tmp)
            }
            Err(e) => Err(e),
        };
        match copied {
            Ok(()) => {
                fs::rename(&tmp, target).map_err(Error::io(target))?;
                return Ok(Some(Restored {
                    file: b,
                    unread: unread.map(|(path, _)| path),
                }));
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                if !matches!(e, Error::Corrupt(_) | Error::NewerSchema { .. }) {
                    unread.get_or_insert((b.path, e));
                }
            }
        }
    }
    // Không bản nào dùng được mà có bản chưa đọc nổi: lỗi có thể là tạm thời. Mở kho trống lúc này rồi lần
    // sau thấy kho trống "lành" thì không bao giờ khôi phục nữa.
    match unread {
        Some((_, e)) => Err(e),
        None => Ok(None),
    }
}

pub(crate) struct Restored {
    pub file: BackupFile,
    /// Bản mới hơn đã phải bỏ qua vì không đọc được, vẫn còn ở chỗ cũ.
    pub unread: Option<PathBuf>,
}

fn read_backup(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).map_err(Error::io(path))
}

/// Khác `fs::copy` ở chỗ không chép quyền: bản sao lưu chỉ đọc vẫn phải ra một file ghi được.
fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut out = fs::File::create_new(path).map_err(Error::io(path))?;
    out.write_all(bytes).map_err(Error::io(path))?;
    out.sync_all().map_err(Error::io(path))
}

/// Nội dung `userdata.json`: đọc được khi không có app, khóa theo hash của PDF.
#[derive(Serialize)]
struct UserData {
    format: u32,
    exported_at: i64,
    projects: Vec<ProjectOut>,
    docs: Vec<DocOut>,
}

#[derive(Serialize)]
struct ProjectOut {
    uuid: String,
    name: String,
    folder: String,
    removed: bool,
    docs: Vec<DocHash>,
}

#[derive(Serialize)]
struct DocOut {
    hash: DocHash,
    title: String,
    page_count: Option<u32>,
    finished_at: Option<i64>,
    pages: Vec<PageOut>,
    marks: Vec<MarkOut>,
    attempts: Vec<AttemptOut>,
}

/// `page` đếm từ 1 vì file này để người đọc.
#[derive(Serialize)]
struct PageOut {
    page: u32,
    dwell_ms: i64,
    read: bool,
    source: Option<String>,
    skipped: bool,
}

#[derive(Serialize)]
struct MarkOut {
    uuid: String,
    kind: String,
    page: u32,
    anchor: serde_json::Value,
    color: Option<i64>,
    resolved_at: Option<i64>,
    created_at: i64,
}

#[derive(Serialize)]
struct AttemptOut {
    uuid: String,
    page: u32,
    anchor: serde_json::Value,
    learner_text: String,
    headline: Option<String>,
    result: Option<serde_json::Value>,
    created_at: i64,
}

fn json(s: String) -> serde_json::Value {
    serde_json::from_str(&s).unwrap_or(serde_json::Value::String(s))
}

fn user_data(conn: &Connection, now: i64) -> Result<UserData> {
    let hash = |r: &rusqlite::Row<'_>, i| r.get::<_, [u8; 32]>(i).map(DocHash);
    let mut projects = Vec::new();
    for (id, mut p) in all(
        conn,
        "SELECT id, uuid, name, folder, removed_at IS NOT NULL FROM project ORDER BY sort_key",
        [],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                ProjectOut {
                    uuid: r.get(1)?,
                    name: r.get(2)?,
                    folder: r.get(3)?,
                    removed: r.get(4)?,
                    docs: Vec::new(),
                },
            ))
        },
    )? {
        p.docs = all(
            conn,
            "SELECT d.hash FROM project_doc pd JOIN doc d ON d.id = pd.doc_id
             WHERE pd.project_id = ?1 AND pd.removed_at IS NULL ORDER BY pd.sort_key",
            [id],
            |r| hash(r, 0),
        )?;
        projects.push(p);
    }
    let mut docs = Vec::new();
    for (id, mut d) in all(
        conn,
        "SELECT id, hash, title, page_count, finished_at FROM doc ORDER BY id",
        [],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                DocOut {
                    hash: hash(r, 1)?,
                    title: r.get(2)?,
                    page_count: r.get(3)?,
                    finished_at: r.get(4)?,
                    pages: Vec::new(),
                    marks: Vec::new(),
                    attempts: Vec::new(),
                },
            ))
        },
    )? {
        d.pages = all(
            conn,
            "SELECT page + 1, dwell_ms, is_read, source, skipped FROM page_read WHERE doc_id = ?1",
            [id],
            |r| {
                Ok(PageOut {
                    page: r.get(0)?,
                    dwell_ms: r.get(1)?,
                    read: r.get(2)?,
                    source: r.get(3)?,
                    skipped: r.get(4)?,
                })
            },
        )?;
        d.marks = all(
            conn,
            "SELECT uuid, kind, page + 1, anchor_json, color, resolved_at, created_at
             FROM mark WHERE doc_id = ?1 ORDER BY page, id",
            [id],
            |r| {
                Ok(MarkOut {
                    uuid: r.get(0)?,
                    kind: r.get(1)?,
                    page: r.get(2)?,
                    anchor: json(r.get(3)?),
                    color: r.get(4)?,
                    resolved_at: r.get(5)?,
                    created_at: r.get(6)?,
                })
            },
        )?;
        d.attempts = all(
            conn,
            "SELECT uuid, page + 1, anchor_json, learner_text, headline, result_json, created_at
             FROM attempt WHERE doc_id = ?1 ORDER BY id",
            [id],
            |r| {
                Ok(AttemptOut {
                    uuid: r.get(0)?,
                    page: r.get(1)?,
                    anchor: json(r.get(2)?),
                    learner_text: r.get(3)?,
                    headline: r.get(4)?,
                    result: r.get::<_, Option<String>>(5)?.map(json),
                    created_at: r.get(6)?,
                })
            },
        )?;
        docs.push(d);
    }
    Ok(UserData {
        format: 1,
        exported_at: now,
        projects,
        docs,
    })
}

/// Bản hằng ngày nếu tới hạn. Mở kết nối riêng vì `VACUUM` không chạy được trong giao dịch.
pub(crate) fn run_daily(user_db: &Path, backups_dir: &Path) -> Result<Option<PathBuf>> {
    let now = now_ms();
    let conn = open_source(user_db)?;
    if !daily_due(&conn, backups_dir, now)? {
        return Ok(None);
    }
    create(&conn, backups_dir, BackupKind::Daily, now).map(Some)
}

pub(crate) fn open_source(user_db: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(user_db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(conn)
}
