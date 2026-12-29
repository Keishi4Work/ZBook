//! Thư mục trong project: cây, dời, gỡ, `project.json`, và nâng cấp kho của bản 0.1.0-12.

use crate::support::{Db, NOW, count};
use std::path::Path;
use zbook_core::{FolderId, ProjectId};
use zbook_store::{doc, folder, note, project, project_file, schema};

fn paths(db: &Db, p: ProjectId) -> Vec<String> {
    let all = folder::list(&db.user, p).unwrap();
    all.into_iter().map(|f| f.rel_path).collect()
}

fn folder_of(db: &Db, p: ProjectId, d: zbook_core::DocId) -> Option<FolderId> {
    let all = doc::list(&db.user, p).unwrap();
    all.into_iter().find(|x| x.doc.id == d).unwrap().folder
}

#[test]
fn renaming_a_folder_takes_everything_inside_along() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let deep = folder::ensure(c, p, "Toán/Chương 1").unwrap();
    assert_eq!(paths(&db, p), ["Toán", "Toán/Chương 1"]);
    assert_eq!(folder::ensure(c, p, "toán/chương 1").unwrap(), deep);
    folder::ensure(c, p, "Toán cao cấp").unwrap();
    let n = note::create(c, p, "Toán/Chương 1/a.md", "a").unwrap();
    let out = note::create(c, p, "Toán cao cấp/b.md", "b").unwrap();
    let d = db.doc(p, "sách", &["x"]);
    folder::put_doc(c, p, d, Some(deep), None).unwrap();

    let top = folder::find(c, p, "Toán").unwrap().unwrap().id;
    assert!(folder::rename(c, top, "Toán/Chương 1/Toán").is_err());
    assert!(folder::rename(c, top, "TOÁN CAO CẤP").is_err());
    folder::rename(c, top, "Kho/Giải tích").unwrap();
    assert_eq!(
        paths(&db, p),
        [
            "Kho/Giải tích",
            "Kho/Giải tích/Chương 1",
            "Toán cao cấp",
            "Kho"
        ]
    );
    let rel = |id| note::get(c, id).unwrap().unwrap().rel_path;
    assert_eq!(rel(n), "Kho/Giải tích/Chương 1/a.md");
    assert_eq!(rel(out), "Toán cao cấp/b.md");
    assert_eq!(
        folder_of(&db, p, d),
        Some(deep),
        "PDF theo id nên không đổi"
    );

    let long = "x/".repeat(folder::MAX_DEPTH);
    assert!(folder::rename(c, top, &format!("{long}y")).is_err());
    for bad in ["", "..", "a/../b", "/a", "a//b", ".git/x", "a\\b"] {
        assert!(folder::ensure(c, p, bad).is_err(), "{bad}");
    }
}

#[test]
fn removing_a_folder_lifts_its_pdfs_and_nothing_else_is_lost() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let b = folder::ensure(c, p, "A/B").unwrap();
    let a = folder::find(c, p, "A").unwrap().unwrap().id;
    let d = db.doc(p, "sách", &["x"]);
    let gone = db.doc(p, "đã gỡ", &["x"]);
    for id in [d, gone] {
        folder::put_doc(c, p, id, Some(b), None).unwrap();
    }
    doc::remove(c, p, gone, NOW).unwrap();
    assert!(folder::empty(c, p).unwrap().is_empty());
    assert!(folder::remove(c, a).is_err(), "còn thư mục con");
    let n = note::create(c, p, "A/B/a.md", "a").unwrap();
    assert!(folder::remove(c, b).is_err(), "còn ghi chú");
    note::remove(c, n, NOW).unwrap();
    folder::remove(c, b).unwrap();
    assert_eq!(folder_of(&db, p, d), Some(a));
    doc::restore(c, p, gone).unwrap();
    assert_eq!(folder_of(&db, p, gone), Some(a));
    folder::remove(c, a).unwrap();
    assert_eq!(folder_of(&db, p, d), None);
    folder::ensure(c, p, "trống").unwrap();
    assert_eq!(folder::empty(c, p).unwrap().len(), 1);

    let other = db.project("q");
    let f = folder::ensure(c, other, "Q").unwrap();
    assert!(
        folder::put_doc(c, p, d, Some(f), None).is_err(),
        "khác project"
    );
}

#[test]
fn project_json_rebuilds_the_tree() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let d = db.doc(p, "sách", &["x"]);
    let plain = project_file::build(c, p).unwrap();
    let json = serde_json::to_string(&plain).unwrap();
    assert!(
        !json.contains("folder"),
        "không có thư mục thì file y như bản cũ"
    );

    let f = folder::ensure(c, p, "A/B").unwrap();
    folder::ensure(c, p, "trống").unwrap();
    folder::put_doc(c, p, d, Some(f), None).unwrap();
    let mut file = project_file::build(c, p).unwrap();
    file.folders.push("../ngoài".into());

    let fresh = Db::new();
    let (q, _) = project_file::open_folder(
        &fresh.user,
        Path::new("/noi khac/p"),
        Some(&file),
        |_| false,
        NOW,
    )
    .unwrap();
    assert_eq!(paths(&fresh, q), ["A", "A/B", "trống"]);
    let got = doc::list(&fresh.user, q).unwrap();
    let at = folder::find(&fresh.user, q, "A/B").unwrap().unwrap().id;
    assert_eq!(got[0].folder, Some(at));
}

/// Kho của bản 0.1.0-12 (schema 2) lên bản mới nhất: không mất dòng nào, có bản sao lưu trước khi đổi.
#[test]
fn a_database_from_the_previous_release_upgrades_in_place() {
    let dir = tempfile::tempdir().unwrap();
    {
        let c = rusqlite::Connection::open(dir.path().join(schema::USER_DB)).unwrap();
        schema::migrate(&c, schema::USER_DB, &schema::USER_MIGRATIONS[..2]).unwrap();
        c.execute_batch(
            "INSERT INTO project(id, uuid, name, folder, sort_key)
               VALUES(1, 'u', 'Xác suất', '/p', 'm');
             INSERT INTO doc(id, hash, title, size, added_at) VALUES(7, zeroblob(32), 'sách', 9, 1);
             INSERT INTO note(id, project_id, rel_path, path_key, title, sort_key)
               VALUES(3, 1, 'a.md', 'a.md', 'a', 'm');
             INSERT INTO project_doc(project_id, doc_id, sort_key, companion_note_id)
               VALUES(1, 7, 'k', 3);",
        )
        .unwrap();
    }
    let db = Db::at(dir);
    assert_eq!(schema::version(&db.user).unwrap(), 4);
    let p = project::list(&db.user).unwrap().remove(0);
    let docs = doc::list(&db.user, p.id).unwrap();
    assert_eq!((docs.len(), docs[0].folder), (1, None));
    assert_eq!(docs[0].sort_key, "k");
    assert_eq!(docs[0].companion_note.map(|n| n.0), Some(3));
    assert_eq!(note::list(&db.user, p.id).unwrap().len(), 1);
    assert_eq!(count(&db.user, "SELECT count(*) FROM folder"), 0);
    let backups = std::fs::read_dir(db.dir.path().join("backups")).unwrap();
    assert!(backups.count() > 0, "phải sao lưu trước khi nâng cấp");
}

/// Kho của bản thử 28/12 (schema 3): mỗi loại còn dãy khóa riêng. Gom thành một cây thì giữ thứ tự của từng loại, và
/// thứ mới thêm luôn đứng cuối cả cây.
#[test]
fn three_orders_become_one() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    assert!(!folder::is_one_tree(c, p).unwrap());
    let old = folder::ensure(c, p, "Cũ").unwrap();
    let (a, b, gone) = (
        db.doc(p, "a", &["x"]),
        db.doc(p, "b", &["x"]),
        db.doc(p, "đã gỡ", &["x"]),
    );
    folder::put_doc(c, p, b, Some(old), None).unwrap();
    doc::remove(c, p, gone, NOW).unwrap();
    let n = note::create(c, p, "n.md", "n").unwrap();
    // Như bản cũ ghi: ba loại trùng khóa nhau
    for sql in [
        "UPDATE folder SET sort_key = 'a0'",
        "UPDATE note SET sort_key = 'a0'",
        "UPDATE project_doc SET sort_key = 'a' || (3 - doc_id)",
    ] {
        c.execute(sql, []).unwrap();
    }
    let pdf = folder::ensure(c, p, "PDF").unwrap();
    let homes = folder::Homes {
        pdf: Some(pdf),
        note: None,
    };
    folder::make_one_tree(c, p, homes).unwrap();
    assert!(folder::is_one_tree(c, p).unwrap());
    assert_eq!(folder::homes(c, p).unwrap(), homes);
    let docs = doc::list(c, p).unwrap();
    let at: Vec<_> = docs.iter().map(|d| (d.doc.id, d.folder)).collect();
    assert_eq!(
        at,
        [(b, Some(old)), (a, Some(pdf))],
        "đang xếp ở đâu thì ở đó"
    );
    let mut keys: Vec<_> = folder::list(c, p)
        .unwrap()
        .into_iter()
        .map(|f| f.sort_key)
        .collect();
    keys.extend(docs.into_iter().map(|d| d.sort_key));
    keys.push(note::get(c, n).unwrap().unwrap().sort_key);
    assert!(keys.is_sorted_by(|a, b| a < b), "{keys:?}");
    doc::restore(c, p, gone).unwrap();
    assert_eq!(
        folder_of(&db, p, gone),
        Some(pdf),
        "hoàn tác gỡ về cạnh các PDF khác"
    );

    let last = db.doc(p, "mới", &["x"]);
    let key = doc::list(c, p)
        .unwrap()
        .into_iter()
        .find(|d| d.doc.id == last);
    assert!(key.unwrap().sort_key > *keys.last().unwrap());
}

#[test]
fn a_home_survives_renames_and_undo_but_not_removal() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let id = folder::ensure(c, p, "Ghi chú").unwrap();
    let homes = folder::Homes {
        pdf: None,
        note: Some(id),
    };
    folder::set_homes(c, p, homes).unwrap();
    folder::rename(c, id, "Bài học").unwrap();
    assert_eq!(folder::homes(c, p).unwrap(), homes);
    let file = project_file::build(c, p).unwrap();
    assert_eq!(
        (file.note_folder.as_deref(), file.one_tree),
        (Some("Bài học"), true)
    );

    folder::remove(c, id).unwrap();
    assert_eq!(folder::homes(c, p).unwrap(), folder::Homes::default());
    assert_ne!(
        folder::ensure(c, p, "Khác").unwrap(),
        id,
        "số cũ không dùng lại"
    );
    assert_eq!(folder::bring_back(c, p, "Bài học", id).unwrap(), id);
    assert_eq!(folder::homes(c, p).unwrap(), homes);

    // Mở lại trên máy khác
    let fresh = Db::new();
    let at = Path::new("/noi khac/p");
    let (q, _) = project_file::open_folder(&fresh.user, at, Some(&file), |_| false, NOW).unwrap();
    assert!(folder::is_one_tree(&fresh.user, q).unwrap());
    let home = folder::homes(&fresh.user, q).unwrap().note.unwrap();
    let home = folder::get(&fresh.user, home).unwrap().unwrap();
    assert_eq!(home.rel_path, "Bài học");
}
