//! Kho của một cuốn sách đang nghe: một tệp SQLite gồm bố cục từng trang và tiếng từng câu.
//!
//! Mọi thứ ở đây làm lại được từ PDF, nên tệp hỏng thì xóa và làm lại từ đầu.

use crate::script::Layout;
use crate::voice::aac::{FRAME, Frames, RATE};
use crate::voice::{Mark, Speech};
use crate::worker::Look;
use anyhow::{Context as _, Result};
use rusqlite::{Connection, OptionalExtension as _, params};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Đổi bảng thì tăng số này: tệp cũ được bỏ đi.
const VERSION: i64 = 2;

pub struct Shelf {
    conn: Connection,
}

/// Một câu cùng giọng, cùng cách đọc thì có cùng khóa, dù nằm ở trang nào.
pub type Key = [u8; 32];

fn json(value: &impl serde::Serialize) -> Result<Vec<u8>> {
    Ok(zstd::bulk::compress(&serde_json::to_vec(value)?, 3)?)
}

fn unjson<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    Ok(serde_json::from_slice(&zstd::decode_all(bytes)?)?)
}

fn broken(e: &anyhow::Error) -> bool {
    use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
    let code = |e: &rusqlite::Error| e.sqlite_error_code();
    matches!(
        e.downcast_ref().and_then(code),
        Some(DatabaseCorrupt | NotADatabase)
    )
}

impl Shelf {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::try_open(path).or_else(|e| {
            // Hết chỗ trống hay đang bị khóa thì tệp vẫn tốt, trong đó có thể là nhiều giờ làm giọng
            if !broken(&e) {
                return Err(e);
            }
            eprintln!("nghe sách: bỏ {} vì {e:#}", path.display());
            Self::remove(path)?;
            Self::try_open(path)
        })
    }

    fn try_open(path: &Path) -> Result<Self> {
        let conn =
            Connection::open(path).with_context(|| format!("không mở được {}", path.display()))?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version == 1 {
            // Bản trước để thư viện cắt câu bừa, giọng nghỉ giữa từ. Tiếng làm lại hết, bố cục trang vẫn đúng
            conn.execute_batch(&format!(
                "BEGIN IMMEDIATE; DELETE FROM speech; PRAGMA user_version = {VERSION}; COMMIT;"
            ))?;
        } else if version != VERSION {
            conn.execute_batch(&format!(
                "BEGIN IMMEDIATE;
                 DROP TABLE IF EXISTS page;
                 DROP TABLE IF EXISTS speech;
                 CREATE TABLE page (
                     page INTEGER PRIMARY KEY,
                     look BLOB,
                     layout BLOB
                 );
                 CREATE TABLE speech (
                     key BLOB PRIMARY KEY,
                     frames INTEGER NOT NULL,
                     marks BLOB,
                     sound BLOB NOT NULL
                 );
                 PRAGMA user_version = {VERSION};
                 COMMIT;"
            ))?;
        }
        // Đi hết hai bảng mà không đọc tiếng, để tệp hỏng giữa chừng lộ ra ngay lúc còn thay được
        conn.query_row(
            "SELECT (SELECT count(layout) FROM page), (SELECT sum(frames) FROM speech)",
            [],
            |_| Ok(()),
        )?;
        Ok(Self { conn })
    }

    pub fn path(&self) -> PathBuf {
        self.conn.path().map(PathBuf::from).unwrap_or_default()
    }

    /// Xóa hẳn mọi thứ của cuốn sách này. Chưa có tệp thì thôi.
    pub fn remove(path: &Path) -> Result<()> {
        for tail in ["", "-wal", "-shm"] {
            let mut name = path.as_os_str().to_owned();
            name.push(tail);
            match std::fs::remove_file(PathBuf::from(name)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Ok(())
    }

    pub fn looks(&self) -> Result<Vec<(u32, Look)>> {
        let mut query = self
            .conn
            .prepare("SELECT page, look FROM page WHERE look IS NOT NULL")?;
        let rows = query.query_map([], |r| Ok((r.get(0)?, r.get::<_, Vec<u8>>(1)?)))?;
        rows.map(|r| {
            let (page, look) = r?;
            Ok((page, unjson(&look)?))
        })
        .collect()
    }

    pub fn put_looks(&mut self, first: u32, looks: &[Look]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (page, look) in (first..).zip(looks) {
            tx.execute(
                "INSERT INTO page (page, look) VALUES (?1, ?2)
                 ON CONFLICT (page) DO UPDATE SET look = ?2",
                params![page, json(look)?],
            )?;
        }
        Ok(tx.commit()?)
    }

    pub fn layouts(&self) -> Result<Vec<(u32, Layout)>> {
        let mut query = self
            .conn
            .prepare("SELECT page, layout FROM page WHERE layout IS NOT NULL")?;
        let rows = query.query_map([], |r| Ok((r.get(0)?, r.get::<_, Vec<u8>>(1)?)))?;
        rows.map(|r| {
            let (page, layout) = r?;
            Ok((page, unjson(&layout)?))
        })
        .collect()
    }

    pub fn put_layout(&self, page: u32, layout: &Layout) -> Result<()> {
        self.conn.execute(
            "INSERT INTO page (page, layout) VALUES (?1, ?2)
             ON CONFLICT (page) DO UPDATE SET layout = ?2",
            params![page, json(layout)?],
        )?;
        Ok(())
    }

    pub fn speech(&self, key: &Key) -> Result<Option<Speech>> {
        let row = self
            .conn
            .prepare_cached("SELECT sound, marks FROM speech WHERE key = ?1")?
            .query_row([key.as_slice()], |r| {
                Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Option<Vec<u8>>>(1)?))
            })
            .optional()?;
        row.map(|(sound, marks)| {
            Ok(Speech {
                frames: Frames::from_bytes(&sound)?,
                marks: marks.map(|m| serde_json::from_slice(&m)).transpose()?,
            })
        })
        .transpose()
    }

    /// Số khung và việc đã có mốc từ hay chưa, không đọc tiếng.
    pub fn has(&self, key: &Key) -> Result<Option<(usize, bool)>> {
        Ok(self
            .conn
            .prepare_cached("SELECT frames, marks IS NOT NULL FROM speech WHERE key = ?1")?
            .query_row([key.as_slice()], |r| {
                Ok((r.get::<_, u32>(0)? as usize, r.get(1)?))
            })
            .optional()?)
    }

    pub fn put_speech(&self, key: &Key, speech: &Speech) -> Result<()> {
        let marks = speech.marks.as_ref().map(serde_json::to_vec).transpose()?;
        self.conn
            .prepare_cached(
                "INSERT OR REPLACE INTO speech (key, frames, marks, sound) VALUES (?1, ?2, ?3, ?4)",
            )?
            .execute(params![
                key.as_slice(),
                speech.frames.len() as i64,
                marks,
                speech.frames.to_bytes()
            ])?;
        Ok(())
    }

    pub fn put_marks(&self, key: &Key, marks: &[Mark]) -> Result<()> {
        self.conn.execute(
            "UPDATE speech SET marks = ?2 WHERE key = ?1",
            params![key.as_slice(), serde_json::to_vec(marks)?],
        )?;
        Ok(())
    }

    /// Tổng tiếng đã tạo.
    pub fn duration(&self) -> Result<Duration> {
        let frames: i64 =
            self.conn
                .query_row("SELECT coalesce(sum(frames), 0) FROM speech", [], |r| {
                    r.get(0)
                })?;
        Ok(Duration::from_secs_f64(
            frames as f64 * FRAME as f64 / f64::from(RATE),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speech() -> Speech {
        Speech {
            frames: Frames {
                data: vec![1, 2, 3, 4, 5],
                sizes: vec![2, 3],
            },
            marks: None,
        }
    }

    #[test]
    fn what_was_made_is_still_there_after_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("audio/a.db");
        let look = Look {
            text: "x".into(),
            styles: Vec::new(),
            height: 800.0,
        };
        {
            let mut s = Shelf::open(&path).unwrap();
            s.put_looks(3, &[look.clone(), look.clone()]).unwrap();
            s.put_layout(3, &Layout::default()).unwrap();
            s.put_speech(&[7; 32], &speech()).unwrap();
        }
        let s = Shelf::open(&path).unwrap();
        assert_eq!(s.looks().unwrap(), vec![(3, look.clone()), (4, look)]);
        assert_eq!(s.layouts().unwrap(), vec![(3, Layout::default())]);
        assert_eq!(s.speech(&[7; 32]).unwrap(), Some(speech()));
        assert_eq!(s.has(&[7; 32]).unwrap(), Some((2, false)));
        assert_eq!(s.speech(&[8; 32]).unwrap(), None);
        let mark = Mark {
            first: 0,
            last: 0,
            start_ms: 1,
            end_ms: 2,
        };
        s.put_marks(&[7; 32], &[mark]).unwrap();
        assert_eq!(s.speech(&[7; 32]).unwrap().unwrap().marks, Some(vec![mark]));
        assert_eq!(s.duration().unwrap().as_millis(), 42);
    }

    #[test]
    fn sound_of_the_first_version_is_made_again_but_layouts_stay() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.db");
        let s = Shelf::open(&path).unwrap();
        s.put_layout(3, &Layout::default()).unwrap();
        s.put_speech(&[1; 32], &speech()).unwrap();
        s.conn.pragma_update(None, "user_version", 1).unwrap();
        drop(s);
        for _ in 0..2 {
            let s = Shelf::open(&path).unwrap();
            assert_eq!(s.has(&[1; 32]).unwrap(), None);
            assert_eq!(s.layouts().unwrap().len(), 1);
        }
    }

    #[test]
    fn a_busy_file_is_not_thrown_away() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.db");
        let shelf = Shelf::open(&path).unwrap();
        shelf.put_speech(&[1; 32], &speech()).unwrap();
        // Bản của app cũ, đang bị một chương trình khác giữ
        shelf.conn.pragma_update(None, "user_version", 0).unwrap();
        shelf.conn.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert!(Shelf::open(&path).is_err());
        shelf.conn.execute_batch("ROLLBACK").unwrap();
        assert_eq!(shelf.has(&[1; 32]).unwrap(), Some((2, false)));
    }

    #[test]
    fn a_broken_file_is_replaced_and_removal_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.db");
        std::fs::write(&path, b"khong phai sqlite, ma dai hon mot chut cho chac").unwrap();
        let s = Shelf::open(&path).unwrap();
        s.put_speech(&[1; 32], &speech()).unwrap();
        drop(s);
        // Hỏng từ trang thứ hai, phần đầu tệp vẫn đúng
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[4096..].fill(0xA5);
        std::fs::write(&path, bytes).unwrap();
        let s = Shelf::open(&path).unwrap();
        assert_eq!(s.has(&[1; 32]).unwrap(), None);
        drop(s);
        Shelf::remove(&path).unwrap();
        Shelf::remove(&path).unwrap();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
