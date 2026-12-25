//! Xóa dữ liệu học của một PDF theo từng loại.

use crate::library::anchor;
use crate::support::{Db, NOW, count, hash};
use std::path::Path;
use zbook_core::{DocId, PageIx};
use zbook_store::clear::{self, Kept, Kinds};
use zbook_store::mark::{self, MarkKind};
use zbook_store::passage::{self, Attempt};
use zbook_store::progress::{self, DocView, ReadSource};
use zbook_store::{doc, note};

fn say(db: &Db, file: &str, parent: Option<i64>) -> i64 {
    let attempt = Attempt {
        anchor: anchor(file, (0, 0), (0, 3)),
        said: "lời em".to_owned(),
        parent,
        note: None,
        headline: None,
        result: None,
    };
    passage::say(&db.user, &attempt, NOW).unwrap()
}

fn turn(db: &Db, doc: DocId, attempt: Option<i64>) {
    db.user
        .execute(
            "INSERT INTO ai_turn(op, session_uuid, attempt_id, doc_id, outcome, created_at)
             VALUES('check', 's', ?1, ?2, 'answered', 1)",
            (attempt, doc.0),
        )
        .unwrap();
}

/// Mỗi PDF có đủ mọi loại dữ liệu.
fn fill(db: &Db, id: DocId, file: &str) -> i64 {
    let c = &db.user;
    mark::add(
        c,
        MarkKind::Highlight,
        &anchor(file, (0, 0), (0, 3)),
        Some(1),
        NOW,
    )
    .unwrap();
    mark::add(c, MarkKind::Stuck, &anchor(file, (1, 0), (1, 3)), None, NOW).unwrap();
    progress::add_dwell(c, id, PageIx(2), 900, NOW).unwrap();
    progress::set_skipped(c, id, [PageIx(1)], true, NOW).unwrap();
    let view = DocView {
        page: PageIx(2),
        y_frac: 0.0,
        zoom: 1.0,
        fit: String::new(),
    };
    progress::save_view(c, id, &view, NOW).unwrap();
    doc::set_finished(c, id, Some(NOW)).unwrap();
    let first = say(db, file, None);
    turn(db, id, Some(first));
    say(db, file, Some(first))
}

const FULL: Kept = Kept {
    highlights: 1,
    stuck: 1,
    read_pages: 1,
    progress: true,
    attempts: 2,
    turns: 1,
};

#[test]
fn only_the_chosen_kinds_of_one_book_go() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let a = db.doc(p, "a", &["1", "2", "3"]);
    let b = db.doc(p, "b", &["1", "2", "3"]);
    fill(&db, a, "a");
    fill(&db, b, "b");
    assert_eq!(clear::kept(c, a).unwrap(), FULL);

    clear::clear(c, a, Kinds::default()).unwrap();
    assert_eq!(clear::kept(c, a).unwrap(), FULL);

    let progress = Kinds {
        progress: true,
        ..Kinds::default()
    };
    clear::clear(c, a, progress).unwrap();
    let left = Kept {
        read_pages: 0,
        progress: false,
        ..FULL
    };
    assert_eq!(clear::kept(c, a).unwrap(), left);
    assert!(progress::pages(c, a).unwrap().is_empty());
    assert_eq!(progress::view(c, a).unwrap(), None);

    let marks = Kinds {
        marks: true,
        ..Kinds::default()
    };
    clear::clear(c, a, marks).unwrap();
    let left = Kept {
        highlights: 0,
        stuck: 0,
        ..left
    };
    assert_eq!(clear::kept(c, a).unwrap(), left);

    let ai = Kinds {
        ai: true,
        ..Kinds::default()
    };
    clear::clear(c, a, ai).unwrap();
    assert_eq!(clear::kept(c, a).unwrap(), Kept::default());
    assert_eq!(clear::kept(c, b).unwrap(), FULL);
    assert_eq!(passage::expressed(c, p).unwrap(), 1);
    assert_eq!(doc::list(c, p).unwrap().len(), 2);
}

/// Thẻ còn mở giữ số của lần diễn đạt vừa bị xóa: lời mới vẫn phải lưu được.
#[test]
fn words_said_after_a_clear_are_still_kept() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let a = db.doc(p, "a", &["1", "2", "3"]);
    let b = db.doc(p, "b", &["1"]);
    let last = fill(&db, a, "a");
    // Dữ liệu lạ: dòng của PDF khác trỏ sang PDF này
    say(&db, "b", Some(last));
    turn(&db, b, Some(last));
    let all = Kinds {
        marks: true,
        progress: true,
        ai: true,
    };
    clear::clear(c, a, all).unwrap();
    assert_eq!(count(c, "SELECT count(*) FROM attempt"), 1);
    assert_eq!(count(c, "SELECT count(*) FROM ai_turn"), 1);
    say(&db, "a", Some(last));
    assert_eq!(clear::kept(c, a).unwrap().attempts, 1);
}

#[test]
fn links_in_notes_still_find_the_book() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let a = db.doc(p, "a", &["1", "2", "3"]);
    let companion = note::create(c, p, "a.md", "a").unwrap();
    doc::set_companion(c, p, a, Some(companion)).unwrap();
    doc::replace(c, a, &hash("a2"), Path::new("/pdf/a.pdf"), 7, 9, NOW).unwrap();
    let all = Kinds {
        marks: true,
        progress: true,
        ai: true,
    };
    clear::clear(c, a, all).unwrap();
    for old in ["a", "a2"] {
        let found = doc::find_by_prefix(c, hash(old).prefix()).unwrap();
        assert_eq!(found, Some(a), "{old}");
    }
    let d = doc::list(c, p).unwrap().remove(0);
    assert_eq!(
        (d.companion_note, d.doc.title),
        (Some(companion), "a".to_owned())
    );
}
