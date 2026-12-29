//! Schema, PRAGMA và nâng cấp của hai DB (07 mục 3.2, 3.3).

use crate::error::{Error, Result};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::path::Path;
use std::time::Duration;

/// Một bước nâng cấp. Bước đầu (`to = 1`) tạo DB mới, nên DB mới và DB cũ đi cùng một đường.
#[derive(Clone, Copy, Debug)]
pub struct Migration {
    pub to: u32,
    pub sql: &'static str,
}

pub const USER_DB: &str = "zbook.db";
pub const TEXT_DB: &str = "text.db";

/// Các bước của `zbook.db`. Thêm bước mới ở cuối, không sửa bước cũ.
pub const USER_MIGRATIONS: &[Migration] = &[
    Migration {
        to: 1,
        sql: include_str!("sql/zbook_v1.sql"),
    },
    Migration {
        to: 2,
        sql: include_str!("sql/zbook_v2.sql"),
    },
    Migration {
        to: 3,
        sql: include_str!("sql/zbook_v3.sql"),
    },
    Migration {
        to: 4,
        sql: include_str!("sql/zbook_v4.sql"),
    },
];

/// Các bước của `text.db`.
pub const TEXT_MIGRATIONS: &[Migration] = &[Migration {
    to: 1,
    sql: include_str!("sql/text_v1.sql"),
}];

pub(crate) const FTS_PAGE_DDL: &str = "CREATE VIRTUAL TABLE page_fts USING fts5(
  body, fold, content='', contentless_delete=1,
  tokenize=\"unicode61 remove_diacritics 0\", prefix='1 2 3')";
pub(crate) const FTS_NOTE_DDL: &str = "CREATE VIRTUAL TABLE note_fts USING fts5(
  body, fold, content='', contentless_delete=1,
  tokenize=\"unicode61 remove_diacritics 0\", prefix='1 2 3')";

/// Phiên bản hiện có; 0 là DB trống.
pub fn version(conn: &Connection) -> Result<u32> {
    let tables: i64 =
        conn.query_row("SELECT count(*) FROM main.sqlite_schema", [], |r| r.get(0))?;
    if tables == 0 {
        return Ok(0);
    }
    let has_meta: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM main.sqlite_schema WHERE type='table' AND name='meta')",
        [],
        |r| r.get(0),
    )?;
    let v: Option<String> = if has_meta {
        conn.query_row("SELECT value FROM main.meta WHERE key='schema'", [], |r| {
            r.get(0)
        })
        .optional()?
    } else {
        None
    };
    v.and_then(|v| v.parse().ok())
        .ok_or_else(|| Error::Corrupt("không có số phiên bản schema".into()))
}

/// Chạy các bước còn thiếu, mỗi bước một giao dịch. Trả về `(cũ, mới)`.
///
/// `foreign_keys` tắt trong lúc chạy vì cách đổi bảng của SQLite là tạo bảng mới rồi đổi tên; khóa ngoại được
/// kiểm lại trước khi commit.
pub fn migrate(conn: &Connection, db: &'static str, steps: &[Migration]) -> Result<(u32, u32)> {
    let from = version(conn)?;
    let known = steps.last().map_or(0, |m| m.to);
    if from > known {
        return Err(Error::NewerSchema {
            db,
            found: from,
            known,
        });
    }
    conn.pragma_update(None, "foreign_keys", false)?;
    let run = || -> Result<()> {
        for step in steps.iter().filter(|m| m.to > from) {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(step.sql)?;
            tx.execute(
                "INSERT INTO meta(key, value) VALUES('schema', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [step.to.to_string()],
            )?;
            let broken: i64 =
                tx.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
                    r.get(0)
                })?;
            if broken > 0 {
                return Err(Error::Invalid(format!(
                    "nâng cấp {db} lên {} làm hỏng {broken} khóa ngoại",
                    step.to
                )));
            }
            tx.commit()?;
        }
        Ok(())
    };
    let out = run();
    conn.pragma_update(None, "foreign_keys", true)?;
    out?;
    Ok((from, known.max(from)))
}

/// Kết nối ghi `zbook.db`, chưa nâng cấp.
pub(crate) fn connect_user(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    common(&conn)?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;",
    )?;
    Ok(conn)
}

/// Kết nối ghi `text.db`, chưa nâng cấp. `page_size` chỉ có tác dụng khi file còn trống.
pub(crate) fn connect_text(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    common(&conn)?;
    conn.execute_batch(
        "PRAGMA page_size=8192; PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;
         PRAGMA cache_size=-16384;",
    )?;
    Ok(conn)
}

/// Kết nối đọc: `text.db` là `main`, `zbook.db` gắn dưới tên `u`. Cả hai chỉ đọc, vì DB được `ATTACH` theo
/// quyền của kết nối.
pub fn connect_read(text_db: &Path, user_db: &Path, cache_kib: u32) -> Result<Connection> {
    let conn = Connection::open_with_flags(
        text_db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    common(&conn)?;
    conn.pragma_update(None, "cache_size", -i64::from(cache_kib))?;
    let user = user_db
        .to_str()
        .ok_or_else(|| Error::Invalid("đường dẫn kho không phải Unicode".into()))?;
    conn.execute("ATTACH DATABASE ?1 AS u", [user])?;
    Ok(conn)
}

fn common(conn: &Connection) -> Result<()> {
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.set_prepared_statement_cache_capacity(64);
    Ok(())
}

/// Các dòng `quick_check` báo lỗi; rỗng là tốt. `table` thu hẹp vào một bảng và chỉ mục của nó.
pub(crate) fn quick_check(conn: &Connection, table: Option<&str>) -> Result<Vec<String>> {
    let sql = match table {
        Some(t) => format!("PRAGMA main.quick_check('{t}')"),
        None => "PRAGMA main.quick_check".to_owned(),
    };
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let mut bad = Vec::new();
    for row in rows {
        let row = row?;
        if row != "ok" {
            bad.push(row);
        }
    }
    Ok(bad)
}

#[cfg(test)]
mod tests {
    use super::*;

    const V2: Migration = Migration {
        to: 2,
        sql: "CREATE TABLE extra(id INTEGER PRIMARY KEY, project_id INTEGER REFERENCES project(id));",
    };
    /// Đổi bảng theo cách của SQLite: tạo mới, chép, xóa cũ, đổi tên.
    const V3: Migration = Migration {
        to: 3,
        sql: "CREATE TABLE extra_new(id INTEGER PRIMARY KEY, project_id INTEGER REFERENCES project(id), n TEXT);
              INSERT INTO extra_new(id, project_id) SELECT id, project_id FROM extra;
              DROP TABLE extra; ALTER TABLE extra_new RENAME TO extra;",
    };

    fn schema_of(conn: &Connection) -> Vec<(String, String)> {
        let mut s = conn
            .prepare("SELECT name, sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY name")
            .unwrap();
        s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// Mọi phiên bản cũ đã phát hành nâng lên được bản mới nhất, và ra đúng schema như DB tạo mới.
    #[test]
    fn every_released_version_upgrades_to_latest() {
        for (db, steps) in [(USER_DB, USER_MIGRATIONS), (TEXT_DB, TEXT_MIGRATIONS)] {
            let fresh = Connection::open_in_memory().unwrap();
            migrate(&fresh, db, steps).unwrap();
            for upto in 1..=steps.len() {
                let old = Connection::open_in_memory().unwrap();
                migrate(&old, db, &steps[..upto]).unwrap();
                assert_eq!(version(&old).unwrap(), steps[upto - 1].to);
                migrate(&old, db, steps).unwrap();
                assert_eq!(version(&old).unwrap(), steps.last().unwrap().to);
                assert_eq!(schema_of(&old), schema_of(&fresh), "{db} từ bản {upto}");
            }
            // Số bước phải liền nhau, vì `migrate` so bằng số.
            for (i, m) in steps.iter().enumerate() {
                assert_eq!(m.to as usize, i + 1);
            }
        }
    }

    #[test]
    fn runner_applies_missing_steps_and_keeps_data() {
        let conn = Connection::open_in_memory().unwrap();
        let v1 = USER_MIGRATIONS[0];
        assert_eq!(migrate(&conn, USER_DB, &[v1, V2]).unwrap(), (0, 2));
        conn.execute_batch(
            "INSERT INTO project(id, uuid, name, folder, sort_key) VALUES(7, 'u', 'n', '/f', 'a');
             INSERT INTO extra(id, project_id) VALUES(1, 7);",
        )
        .unwrap();
        assert_eq!(migrate(&conn, USER_DB, &[v1, V2, V3]).unwrap(), (2, 3));
        let p: i64 = conn
            .query_row("SELECT project_id FROM extra", [], |r| r.get(0))
            .unwrap();
        assert_eq!(p, 7);
        assert_eq!(migrate(&conn, USER_DB, &[v1, V2, V3]).unwrap(), (3, 3));
    }

    #[test]
    fn failed_step_leaves_previous_version() {
        let conn = Connection::open_in_memory().unwrap();
        let v1 = USER_MIGRATIONS[0];
        migrate(&conn, USER_DB, &[v1]).unwrap();
        let bad = Migration {
            to: 2,
            sql: "CREATE TABLE half(a); SELECT * FROM khong_co;",
        };
        assert!(migrate(&conn, USER_DB, &[v1, bad]).is_err());
        assert_eq!(version(&conn).unwrap(), 1);
        assert!(!schema_of(&conn).iter().any(|(n, _)| n == "half"));

        let orphan = Migration {
            to: 2,
            sql: "INSERT INTO doc_path(doc_id, path, size, mtime, seen_at) VALUES(99, 'x', 0, 0, 0);",
        };
        assert!(migrate(&conn, USER_DB, &[v1, orphan]).is_err());
        assert_eq!(version(&conn).unwrap(), 1);
        let fk: bool = conn
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
        assert!(fk, "khóa ngoại phải bật lại sau khi nâng cấp hỏng");
    }

    #[test]
    fn newer_schema_is_refused() {
        let conn = Connection::open_in_memory().unwrap();
        let v1 = USER_MIGRATIONS[0];
        migrate(&conn, USER_DB, &[v1, V2]).unwrap();
        assert!(matches!(
            migrate(&conn, USER_DB, &[v1]),
            Err(Error::NewerSchema {
                found: 2,
                known: 1,
                ..
            })
        ));
    }
}
