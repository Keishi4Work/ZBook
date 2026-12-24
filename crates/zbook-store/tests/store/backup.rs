//! 07 mục 12.1.

use crate::library::anchor;
use crate::support::{Db, NOW, count};
use std::fs;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use zbook_core::PageIx;
use zbook_core::query::Query;
use zbook_store::backup::{self, BackupKind, KEEP_DAILY, KEEP_PRE_MIGRATION, USERDATA_JSON};
use zbook_store::index::Match;
use zbook_store::progress::{self, ReadSource};
use zbook_store::{
    Fts5, Paths, Scope, Store, TextDb, UserDb, doc, index, mark, open_connections, project, search,
};

const DAY: i64 = 86_400_000;

/// Đè rác lên phần giữa file, sau khi mọi kết nối đã đóng.
fn scribble(path: &Path, from: u64) {
    let mut f = fs::OpenOptions::new().write(true).open(path).unwrap();
    let len = f.metadata().unwrap().len();
    f.seek(SeekFrom::Start(from)).unwrap();
    f.write_all(&vec![0xa5; (len - from) as usize]).unwrap();
}

#[test]
fn keeps_seven_daily_and_three_pre_migration() {
    let db = Db::new();
    db.project("p");
    let dir = &db.paths.backups;
    assert!(backup::daily_due(&db.user, dir, NOW).unwrap());
    for i in 0..10 {
        backup::create(&db.user, dir, BackupKind::Daily, NOW + i * DAY).unwrap();
        backup::create(&db.user, dir, BackupKind::PreMigration, NOW + i * DAY).unwrap();
    }
    let files = backup::list(dir).unwrap();
    let of = |k| files.iter().filter(|f| f.kind == k).collect::<Vec<_>>();
    assert_eq!(of(BackupKind::Daily).len(), KEEP_DAILY);
    assert_eq!(of(BackupKind::PreMigration).len(), KEEP_PRE_MIGRATION);
    let newest = of(BackupKind::Daily)[0].taken_at_ms().unwrap();
    assert_eq!(newest, (NOW + 9 * DAY) / 1000 * 1000);
    assert!(!backup::daily_due(&db.user, dir, NOW + 9 * DAY).unwrap());
    assert!(backup::daily_due(&db.user, dir, NOW + 11 * DAY).unwrap());
    let leftovers = fs::read_dir(dir).unwrap().count();
    assert_eq!(
        leftovers,
        KEEP_DAILY + KEEP_PRE_MIGRATION + 1,
        "chỉ thêm userdata.json"
    );
}

#[test]
fn userdata_json_is_readable_without_the_app() {
    let db = Db::new();
    let p = db.project("p");
    let d = db.doc(p, "a", &["x"; 3]);
    let m = mark::add(
        &db.user,
        mark::MarkKind::Highlight,
        &anchor("a", (1, 0), (1, 2)),
        Some(1),
        NOW,
    )
    .unwrap();
    db.user
        .execute(
            "INSERT INTO attempt(uuid, doc_id, page, anchor_json, learner_text, created_at)
             VALUES('at', ?1, 0, '{}', 'lời của tôi', 5)",
            [d.0],
        )
        .unwrap();
    backup::create(&db.user, &db.paths.backups, BackupKind::Daily, NOW).unwrap();
    let json = fs::read(db.paths.backups.join(USERDATA_JSON)).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&json).unwrap();
    let out = &v["docs"][0];
    assert_eq!(out["hash"], crate::support::hash("a").to_hex());
    assert_eq!(out["marks"][0]["uuid"], m.uuid);
    assert_eq!(out["marks"][0]["page"], 2, "đếm từ 1 cho người đọc");
    assert_eq!(out["marks"][0]["anchor"]["quote"], "trích");
    assert_eq!(out["pages"][0]["read"], true);
    assert_eq!(out["attempts"][0]["learner_text"], "lời của tôi");
    assert_eq!(v["projects"][0]["docs"][0], out["hash"]);
}

/// Kịch bản đầy đủ: sao lưu, làm thêm, DB hỏng, mở lại. Id bị cấp lại sau khi khôi phục nhưng chữ không lẫn.
#[test]
fn corrupt_user_db_is_restored_from_backup() {
    let db = Db::new();
    let p = db.project("p");
    let a = db.doc(p, "a", &["alpha mot", "alpha hai"]);
    progress::mark_read(&db.user, a, [PageIx(0)], ReadSource::Auto, NOW).unwrap();
    backup::create(&db.user, &db.paths.backups, BackupKind::Daily, NOW).unwrap();
    let lost = db.doc(p, "sau sao luu", &["beta rieng"]);
    let paths = db.paths.clone();
    let dir = db.close();
    scribble(&paths.user_db, 0);

    let db = Db::at(dir);
    let UserDb::Restored { taken_at, kept, .. } = &db.report.user else {
        panic!("{:?}", db.report.user);
    };
    assert_eq!(*taken_at, Some(NOW / 1000 * 1000));
    assert!(kept.as_ref().unwrap().exists(), "giữ file hỏng");
    assert!(db.report.reconciled.store_changed);
    assert_eq!(db.report.reconciled.dropped, 1);
    assert_eq!(progress::of_doc(&db.user, a).unwrap().read, 1);
    assert_eq!(
        count(&db.text, "SELECT count(*) FROM page"),
        2,
        "chữ cũ không phải OCR lại"
    );

    let new = db.doc(p, "cuon khac", &["gamma"]);
    assert_eq!(new, lost, "SQLite cấp lại số cũ");
    let hits = |q: &str| {
        search::first_hits(&Fts5(&db.reader()), &Query::parse(q), Scope::All)
            .unwrap()
            .len()
    };
    assert_eq!((hits("beta"), hits("gamma"), hits("alpha")), (0, 1, 2));
}

#[test]
fn a_bad_backup_falls_back_to_an_older_one() {
    let db = Db::new();
    db.project("cu");
    let good = backup::create(&db.user, &db.paths.backups, BackupKind::Daily, NOW).unwrap();
    db.project("moi");
    let bad = backup::create(&db.user, &db.paths.backups, BackupKind::Daily, NOW + DAY).unwrap();
    let paths = db.paths.clone();
    let dir = db.close();
    scribble(&bad, 100);
    scribble(&paths.user_db, 100);
    let db = Db::at(dir);
    assert!(matches!(&db.report.user, UserDb::Restored { backup, .. } if *backup == good));
    assert_eq!(project::list(&db.user).unwrap().len(), 1);
    // Mở lần nữa thì bình thường.
    assert_eq!(db.reopen().report.user, UserDb::Opened);
}

#[test]
fn no_usable_backup_starts_empty_and_says_so() {
    let db = Db::new();
    db.project("p");
    let paths = db.paths.clone();
    let dir = db.close();
    scribble(&paths.user_db, 0);
    let db = Db::at(dir);
    let UserDb::Lost { kept } = &db.report.user else {
        panic!("{:?}", db.report.user);
    };
    assert!(kept.as_ref().unwrap().exists());
    assert!(project::list(&db.user).unwrap().is_empty());
}

/// Phiên trước sập nên còn `-wal`, rồi file chính bị xóa: WAL cũ không được áp lên bản sao lưu.
#[test]
fn a_stale_wal_is_not_replayed_onto_the_backup() {
    let db = Db::new();
    db.project("trong sao lưu");
    backup::create(&db.user, &db.paths.backups, BackupKind::Daily, NOW).unwrap();
    db.project("chỉ có trong WAL");
    let paths = db.paths.clone();
    let wal = paths.user_db.with_file_name("zbook.db-wal");
    let stale = fs::read(&wal).unwrap();
    assert!(!stale.is_empty());
    let dir = db.close();
    fs::remove_file(&paths.user_db).unwrap();
    fs::write(&wal, stale).unwrap();
    let db = Db::at(dir);
    assert!(matches!(db.report.user, UserDb::Restored { .. }));
    let names: Vec<_> = project::list(&db.user).unwrap();
    assert_eq!(names.len(), 1);
}

/// Bản mới nhất không đọc được (ở đây: một thư mục trùng tên) thì dùng bản cũ hơn và nói ra; không còn bản nào
/// khác thì báo lỗi, không mở kho trống.
#[test]
fn an_unreadable_backup_does_not_block_older_ones() {
    let db = Db::new();
    db.project("p");
    let good = backup::create(&db.user, &db.paths.backups, BackupKind::Daily, NOW).unwrap();
    let mut read_only = fs::metadata(&good).unwrap().permissions();
    read_only.set_readonly(true);
    fs::set_permissions(&good, read_only).unwrap();
    let name = good.file_name().unwrap().to_string_lossy().into_owned();
    let bad = good.with_file_name(format!("zbook-2999{}", &name["zbook-2999".len()..]));
    fs::create_dir(&bad).unwrap();
    let paths = db.paths.clone();
    let dir = db.close();
    fs::write(&paths.user_db, b"rac").unwrap();
    let db = Db::at(dir);
    match &db.report.user {
        UserDb::Restored { backup, unread, .. } => {
            assert_eq!((backup, unread.as_ref()), (&good, Some(&bad)));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(project::list(&db.user).unwrap().len(), 1);
    db.project("ghi được");
}

/// Khôi phục bị ngắt sau khi dời file hỏng: lần sau vẫn thấy bản sao lưu.
#[test]
fn missing_or_empty_db_with_backups_is_restored() {
    let db = Db::new();
    db.project("p");
    backup::create(&db.user, &db.paths.backups, BackupKind::Daily, NOW).unwrap();
    let paths = db.paths.clone();
    let dir = db.close();
    fs::remove_file(&paths.user_db).unwrap();
    let db = Db::at(dir);
    assert!(matches!(
        db.report.user,
        UserDb::Restored { kept: None, .. }
    ));
    let dir = db.close();
    fs::write(&paths.user_db, b"").unwrap();
    let db = Db::at(dir);
    assert!(matches!(
        db.report.user,
        UserDb::Restored { kept: Some(_), .. }
    ));
    assert_eq!(project::list(&db.user).unwrap().len(), 1);
}

#[test]
fn newer_database_is_left_alone() {
    let db = Db::new();
    db.user
        .execute("UPDATE meta SET value = '99' WHERE key = 'schema'", [])
        .unwrap();
    let paths = db.paths.clone();
    let _dir = db.close();
    let before = fs::read(&paths.user_db).unwrap();
    assert!(matches!(
        open_connections(&paths, NOW),
        Err(zbook_store::Error::NewerSchema { found: 99, .. })
    ));
    assert_eq!(fs::read(&paths.user_db).unwrap(), before);
}

fn finish_rebuild(db: &Db) {
    while index::rebuild_step(&db.text, 2).unwrap() {}
}

/// Chỉ mục hỏng mà chữ còn: dựng lại từ `page.text`, không trang nào phải OCR lại.
#[test]
fn corrupt_fts_is_rebuilt_from_text() {
    for drop_all in [false, true] {
        let db = Db::new();
        let p = db.project("p");
        let d = db.doc(p, "a", &["kỳ vọng", "phương sai", "kỳ vọng nữa"]);
        let n = zbook_store::note::create(&db.user, p, "n.md", "n").unwrap();
        zbook_store::note::set_content_hash(&db.user, n, [1; 32]).unwrap();
        zbook_store::note::index(&db.text, n, p, [1; 32], "ghi chú kỳ vọng").unwrap();
        db.text.execute_batch("PRAGMA writable_schema=ON;").unwrap();
        // Hai mức: vài khối hỏng, và mất hẳn bảng bóng.
        let damage = if drop_all {
            "DROP TABLE page_fts_data;"
        } else {
            "UPDATE page_fts_data SET block = x'deadbeef' WHERE id > 10;"
        };
        db.text.execute_batch(damage).unwrap();

        let db = db.reopen();
        assert_eq!(
            db.report.text,
            TextDb::RebuildingIndex,
            "drop_all={drop_all}"
        );
        // Tắt giữa chừng thì lần sau làm tiếp.
        assert!(index::rebuild_step(&db.text, 1).unwrap());
        let db = db.reopen();
        assert_eq!(db.report.text, TextDb::RebuildingIndex);
        finish_rebuild(&db);
        let r = db.reader();
        let q = Query::parse("ky vong");
        let hits = search::first_hits(&Fts5(&r), &q, Scope::All).unwrap();
        let pages: Vec<_> = hits.iter().map(|h| (h.doc, h.page.0)).collect();
        assert_eq!(pages, [(d, 0), (d, 2)]);
        assert_eq!(
            search::notes(&r, &q, Match::Phrase, Scope::All, None, 5)
                .unwrap()
                .len(),
            1
        );
        drop(r);
        assert_eq!(db.reopen().report.text, TextDb::Opened);
    }
}

#[test]
fn corrupt_text_db_is_set_aside_and_recreated() {
    let db = Db::new();
    let p = db.project("p");
    let d = db.doc(p, "a", &["x", "y"]);
    let paths = db.paths.clone();
    let dir = db.close();
    scribble(&paths.text_db, 0);
    let db = Db::at(dir);
    let TextDb::Recreated { kept } = db.report.text.clone() else {
        panic!("{:?}", db.report.text);
    };
    assert!(kept.exists());
    assert_eq!(db.report.user, UserDb::Opened);
    assert_eq!(db.report.reconciled.incomplete, [d]);
    assert_eq!(doc::list(&db.user, p).unwrap().len(), 1);

    // Hỏng lần nữa: chỉ giữ một bản hỏng.
    let dir = db.close();
    scribble(&paths.text_db, 0);
    let paths2 = Paths::new(dir.path());
    let (_, _, report) = open_connections(&paths2, NOW + 5).unwrap();
    assert!(matches!(report.text, TextDb::Recreated { .. }));
    assert!(!kept.exists());
}

/// Đóng êm rồi file mới hỏng: lần mở sau không `quick_check`, nhưng đối chiếu vẫn vấp phải và thay file.
#[test]
fn damage_after_a_clean_close_is_still_caught() {
    let db = Db::new();
    let p = db.project("p");
    let texts: Vec<String> = (0..60)
        .map(|i| format!("trang {i} {}", "chu ".repeat(900)))
        .collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let d = db.doc(p, "a", &refs);
    let paths = db.paths.clone();
    let dir = db.close();
    let (store, _) = Store::open(dir.path(), |_| {}).unwrap();
    store.close();
    drop(store);
    // Chừa trang đầu (schema) để file vẫn mở được.
    scribble(&paths.text_db, 8192);
    let db = Db::at(dir);
    assert!(
        matches!(db.report.text, TextDb::Recreated { .. }),
        "{:?}",
        db.report.text
    );
    assert_eq!(db.report.user, UserDb::Opened);
    assert_eq!(db.report.reconciled.incomplete, [d]);
}
