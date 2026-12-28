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

/// Kho của bản 0.1.0-12 (schema 2) lên schema 3: không mất dòng nào, có bản sao lưu trước khi đổi.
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
    assert_eq!(schema::version(&db.user).unwrap(), 3);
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
