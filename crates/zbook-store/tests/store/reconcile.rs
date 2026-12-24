//! 07 mục 3.6.

use crate::support::{Db, NOW, content, count, hash, new_doc};
use rusqlite::Connection;
use zbook_core::query::Query;
use zbook_core::{DocId, PageIx};
use zbook_store::index::page_id;
use zbook_store::reconcile::reconcile;
use zbook_store::{Fts5, PageHit, Scope, doc, note, page, search};

fn found(db: &Db, q: &str) -> Vec<(DocId, u32)> {
    search::first_hits(&Fts5(&db.reader()), &Query::parse(q), Scope::All)
        .unwrap()
        .into_iter()
        .map(|PageHit { doc, page, .. }| (doc, page.0))
        .collect()
}

/// Dòng trong `page` và `page_fts` phải khớp nhau từng số một.
fn assert_consistent(text: &Connection) {
    assert_eq!(
        count(
            text,
            "SELECT count(*) FROM page WHERE page_id <> doc_id * 100000 + page"
        ),
        0
    );
    assert_eq!(
        count(
            text,
            "SELECT count(*) FROM page_fts WHERE rowid NOT IN (SELECT page_id FROM page WHERE text IS NOT NULL)"
        ),
        0
    );
    assert_eq!(
        count(text, "SELECT count(*) FROM page_fts"),
        count(text, "SELECT count(*) FROM page WHERE text IS NOT NULL")
    );
}

fn set_doc_id(user: &Connection, from: DocId, to: i64) {
    user.execute_batch(&format!(
        "PRAGMA foreign_keys=OFF;
         UPDATE doc SET id = {to} WHERE id = {0};
         UPDATE doc_path SET doc_id = {to} WHERE doc_id = {0};
         UPDATE project_doc SET doc_id = {to} WHERE doc_id = {0};
         PRAGMA foreign_keys=ON;",
        from.0
    ))
    .unwrap();
}

/// Hai cuốn đổi số cho nhau: chữ phải đi theo hash, không theo số.
#[test]
fn swapped_ids_follow_the_hash() {
    let db = Db::new();
    let p = db.project("p");
    let a = db.doc(p, "a", &["chuoi rieng alpha", "trang hai"]);
    let b = db.doc(p, "b", &["chuoi rieng beta"]);
    set_doc_id(&db.user, a, 900);
    set_doc_id(&db.user, b, a.0);
    set_doc_id(&db.user, DocId(900), b.0);

    let db = db.reopen();
    let mut moved = db.report.reconciled.moved.clone();
    moved.sort();
    assert_eq!(moved, [(a, b), (b, a)]);
    assert_eq!(found(&db, "alpha"), [(b, 0)]);
    assert_eq!(found(&db, "beta"), [(a, 0)]);
    assert_eq!(
        page::text(&db.text, b, PageIx(1)).unwrap().unwrap().text,
        "trang hai"
    );
    assert_consistent(&db.text);

    let again = reconcile(&db.user, &db.text).unwrap();
    assert!(again.moved.is_empty() && again.dropped == 0 && again.incomplete.is_empty());
}

/// Số cũ được cấp cho một cuốn mới: cuốn mới không được thừa hưởng chữ của cuốn cũ.
#[test]
fn reused_id_does_not_inherit_text() {
    let db = Db::new();
    let p = db.project("p");
    let a = db.doc(p, "a", &["bi mat cua cuon cu"]);
    db.user
        .execute("UPDATE doc SET hash = ?1", [hash("cuon moi").0])
        .unwrap();

    let db = db.reopen();
    assert_eq!(db.report.reconciled.dropped, 1);
    assert_eq!(db.report.reconciled.incomplete, [a]);
    assert!(found(&db, "bi mat").is_empty());
    assert_eq!(count(&db.text, "SELECT count(*) FROM page"), 0);
    assert_eq!(page::docs_to_open(&db.reader()).unwrap(), [a]);
}

#[test]
fn unknown_hash_and_orphan_pages_are_dropped() {
    let db = Db::new();
    let p = db.project("p");
    let keep = db.doc(p, "giu", &["giu lai"]);
    page::begin_doc(&db.text, DocId(50), &hash("la"), &[(1.0, 1.0)]).unwrap();
    page::write_ready(&db.text, &content(DocId(50), 0, "la hoac")).unwrap();
    page::begin_doc(&db.text, DocId(60), &hash("mo coi"), &[(1.0, 1.0)]).unwrap();
    db.text
        .execute("DELETE FROM doc_ref WHERE doc_id = 60", [])
        .unwrap();

    let db = db.reopen();
    assert_eq!(db.report.reconciled.dropped, 2);
    assert_eq!(found(&db, "giu"), [(keep, 0)]);
    assert_consistent(&db.text);
}

/// `begin_doc` tự bảo vệ kể cả khi chưa đối chiếu.
#[test]
fn begin_doc_never_mixes_two_books() {
    let db = Db::new();
    let p = db.project("p");
    let a = db.doc(p, "a", &["chu cua a"]);
    page::begin_doc(&db.text, a, &hash("khac"), &[(1.0, 1.0)]).unwrap();
    assert_eq!(page::text(&db.text, a, PageIx(0)).unwrap(), None);
    assert!(found(&db, "chu cua").is_empty());
    page::begin_doc(&db.text, DocId(77), &hash("khac"), &[(1.0, 1.0)]).unwrap();
    assert_eq!(count(&db.text, "SELECT count(*) FROM doc_ref"), 1);
    assert_eq!(count(&db.text, "SELECT count(*) FROM page"), 1);
}

#[test]
fn missing_doc_ref_and_wrong_page_count_need_work() {
    let db = Db::new();
    let p = db.project("p");
    let missing = db.doc(p, "thieu ref", &["x"]);
    let short = db.doc(p, "thieu trang", &["mot", "hai", "ba"]);
    let fine = db.doc(p, "du", &["day du"]);
    let new = doc::add(&db.user, p, &new_doc("chua mo"), NOW).unwrap().0;
    page::drop_doc(&db.text, missing).unwrap();
    db.text
        .execute(
            "DELETE FROM page WHERE page_id = ?1",
            [page_id(short, PageIx(1))],
        )
        .unwrap();

    let db = db.reopen();
    assert_eq!(db.report.reconciled.incomplete, [missing, short]);
    assert_eq!(
        page::docs_to_open(&db.reader()).unwrap(),
        [missing, short, new]
    );

    // Mở lại file: chỉ trang thiếu phải làm, trang đã xong giữ nguyên.
    page::begin_doc(&db.text, short, &hash("thieu trang"), &[(1.0, 1.0); 3]).unwrap();
    let states: Vec<_> = page::list(&db.text, short)
        .unwrap()
        .iter()
        .map(|p| p.state)
        .collect();
    use page::PageState::{Pending, Ready};
    assert_eq!(states, [Ready, Pending, Ready]);
    assert!(!page::docs_to_open(&db.reader()).unwrap().contains(&short));
    assert!(!page::docs_to_open(&db.reader()).unwrap().contains(&fine));
}

#[test]
fn stale_notes_leave_the_index() {
    let db = Db::new();
    let p = db.project("p");
    let link = format!(
        "[x](zbook://doc/{}?p=3&s=1&e=4&r=1)",
        &hash("a").to_hex()[..16]
    );
    let ids: Vec<_> = ["du.md", "lech.md", "da xoa.md", "la.md"]
        .iter()
        .map(|f| {
            let id = note::create(&db.user, p, f, f).unwrap();
            note::set_content_hash(&db.user, id, [1; 32]).unwrap();
            note::index(
                &db.text,
                id,
                p,
                [1; 32],
                &format!("noi dung ghi chu\n{link}"),
            )
            .unwrap();
            id
        })
        .collect();
    note::set_content_hash(&db.user, ids[1], [2; 32]).unwrap();
    note::remove(&db.user, ids[2], NOW).unwrap();
    db.user
        .execute("DELETE FROM note WHERE id = ?1", [ids[3].0])
        .unwrap();

    let db = db.reopen();
    assert_eq!(db.report.reconciled.stale_notes, 3);
    for t in ["note_text", "note_fts", "note_link"] {
        assert_eq!(
            count(&db.text, &format!("SELECT count(*) FROM {t}")),
            1,
            "{t}"
        );
    }
    let todo: Vec<_> = note::to_index(&db.reader())
        .unwrap()
        .into_iter()
        .map(|n| n.id)
        .collect();
    assert_eq!(todo, [ids[1]]);
}

#[test]
fn store_uuid_is_shared_and_change_is_reported() {
    let db = Db::new();
    assert!(!db.report.reconciled.store_changed);
    let db = db.reopen();
    assert!(!db.report.reconciled.store_changed);
    let uuid = |c: &Connection| -> String {
        c.query_row("SELECT value FROM meta WHERE key='store_uuid'", [], |r| {
            r.get(0)
        })
        .unwrap()
    };
    assert_eq!(uuid(&db.user), uuid(&db.text));
    db.user
        .execute("UPDATE meta SET value='khac' WHERE key='store_uuid'", [])
        .unwrap();
    let db = db.reopen();
    assert!(db.report.reconciled.store_changed);
    assert_eq!(uuid(&db.text), "khac");
}
