//! Đoạn đã diễn đạt và còn vướng, cho tab Tiến độ.

use crate::support::{Db, NOW, hash};
use zbook_core::PageIx;
use zbook_core::anchor::{Anchor, TextPos};
use zbook_store::mark::{self, MarkKind};
use zbook_store::{doc, passage};

fn anchor(file: &str, page: u32, ch: u32) -> Anchor {
    let at = |ch| TextPos {
        page: PageIx(page),
        ch,
    };
    Anchor {
        doc: hash(file),
        start: at(ch),
        end: at(ch + 3),
        text_rev: 1,
        quote: format!("{file} {page}"),
        before: String::new(),
        after: String::new(),
    }
}

fn say(db: &Db, id: i64, parent: Option<i64>, file: &str, page: u32, text: &str) {
    db.user
        .execute(
            "INSERT INTO attempt(id, uuid, parent_id, doc_id, page, anchor_json, learner_text, created_at)
             VALUES(?1, ?1, ?2, (SELECT id FROM doc WHERE hash = ?3), ?4, ?5, ?6, ?7)",
            (
                id,
                parent,
                hash(file).0,
                page,
                serde_json::to_string(&anchor(file, page, 0)).unwrap(),
                text,
                NOW,
            ),
        )
        .unwrap();
}

#[test]
fn passages_join_what_was_said_with_what_is_stuck() {
    let db = Db::new();
    let c = &db.user;
    let (p, other) = (db.project("p"), db.project("khac"));
    let a = db.doc(p, "a", &["1", "2", "3"]);
    let b = db.doc(p, "b", &["1"]);
    db.doc(other, "c", &["1"]);
    say(&db, 1, None, "a", 2, "lần đầu");
    say(&db, 2, Some(1), "a", 2, "sửa lại");
    say(&db, 3, None, "b", 0, "của b");
    say(&db, 4, None, "c", 0, "project khác");
    let stuck = |file, page| {
        mark::add(c, MarkKind::Stuck, &anchor(file, page, 0), None, NOW).unwrap();
    };
    stuck("b", 0);
    stuck("a", 0);
    mark::add(c, MarkKind::Highlight, &anchor("a", 1, 0), Some(1), NOW).unwrap();

    let list = || -> Vec<_> {
        (passage::in_project(c, p).unwrap().into_iter())
            .map(|x| (x.doc, x.anchor.start.page.0, x.said, x.stuck))
            .collect()
    };
    let said = |s: &str| Some(s.to_owned());
    assert_eq!(
        list(),
        [
            (a, 0, None, true),
            (a, 2, said("sửa lại"), false),
            (b, 0, said("của b"), true),
        ]
    );

    // Gỡ rồi hoàn tác bằng cùng id
    let ids: Vec<i64> = (passage::in_project(c, p).unwrap().iter())
        .map(|x| x.id)
        .collect();
    passage::set_stuck(c, ids[0], false, NOW).unwrap();
    passage::set_stuck(c, ids[2], false, NOW).unwrap();
    assert_eq!(
        list(),
        [(a, 2, said("sửa lại"), false), (b, 0, said("của b"), false)]
    );
    passage::set_stuck(c, ids[0], true, NOW).unwrap();
    assert_eq!(list()[0], (a, 0, None, true));

    // Đoạn chỉ mới diễn đạt: đánh dấu, gỡ, đặt lại vẫn là một dấu
    for on in [false, true, false, true] {
        passage::set_stuck(c, ids[1], on, NOW).unwrap();
        assert_eq!(list()[1], (a, 2, said("sửa lại"), on));
    }
    let marks = mark::list(c, a).unwrap();
    assert_eq!(
        marks.iter().filter(|m| m.anchor.start.page.0 == 2).count(),
        1
    );
    assert!(passage::set_stuck(c, 999, true, NOW).is_err());
    assert!(passage::set_stuck(c, -999, true, NOW).is_err());

    doc::remove(c, p, a, NOW).unwrap();
    assert_eq!(list(), [(b, 0, said("của b"), false)]);
}
