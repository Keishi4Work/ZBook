//! Đoạn đã diễn đạt và còn vướng, cho tab Tiến độ.

use crate::support::{Db, NOW, hash};
use zbook_core::anchor::{Anchor, TextPos};
use zbook_core::{NoteId, PageIx};
use zbook_store::mark::{self, MarkKind};
use zbook_store::passage::{self, Attempt};
use zbook_store::{doc, note};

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

fn say(db: &Db, parent: Option<i64>, file: &str, page: u32, text: &str) -> i64 {
    let attempt = Attempt {
        anchor: anchor(file, page, 0),
        said: text.to_owned(),
        parent,
        note: None,
        headline: Some("match"),
        result: Some("{}".to_owned()),
    };
    passage::say(&db.user, &attempt, NOW).unwrap()
}

#[test]
fn passages_join_what_was_said_with_what_is_stuck() {
    let db = Db::new();
    let c = &db.user;
    let (p, other) = (db.project("p"), db.project("khac"));
    let a = db.doc(p, "a", &["1", "2", "3"]);
    let b = db.doc(p, "b", &["1"]);
    db.doc(other, "c", &["1"]);
    let first = say(&db, None, "a", 2, "lần đầu");
    say(&db, Some(first), "a", 2, "sửa lại");
    say(&db, None, "b", 0, "của b");
    say(&db, None, "c", 0, "project khác");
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

#[test]
fn marking_the_same_passage_again_is_one_mark() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let a = db.doc(p, "a", &["1", "2"]);
    let list = || -> Vec<(i64, u32)> {
        (passage::stuck_in_doc(c, a).unwrap().into_iter())
            .map(|(id, anchor)| (id, anchor.start.page.0))
            .collect()
    };
    let one = passage::mark_stuck(c, &anchor("a", 1, 0), NOW).unwrap();
    let two = passage::mark_stuck(c, &anchor("a", 0, 0), NOW).unwrap();
    assert_eq!(list(), [(two, 0), (one, 1)]);
    assert_eq!(
        passage::mark_stuck(c, &anchor("a", 1, 0), NOW).unwrap(),
        one
    );
    passage::set_stuck(c, one, false, NOW).unwrap();
    assert_eq!(list(), [(two, 0)]);
    // Vướng lại sau khi đã rõ: vẫn là dấu cũ
    assert_eq!(
        passage::mark_stuck(c, &anchor("a", 1, 0), NOW).unwrap(),
        one
    );
    assert_eq!(list(), [(two, 0), (one, 1)]);
    assert!(passage::mark_stuck(c, &anchor("la", 0, 0), NOW).is_err());
}

#[test]
fn words_outlive_the_note_they_were_written_in() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    db.doc(p, "a", &["1"]);
    let id = note::create(c, p, "a.md", "a").unwrap();
    let attempt = |note| Attempt {
        anchor: anchor("a", 0, 0),
        said: "lời của tôi".to_owned(),
        parent: None,
        note: Some(note),
        headline: None,
        result: None,
    };
    let kept = |id: i64| -> Option<i64> {
        let sql = "SELECT note_id FROM attempt WHERE id = ?1";
        c.query_row(sql, [id], |r| r.get(0)).unwrap()
    };
    let one = passage::say(c, &attempt(id), NOW).unwrap();
    assert_eq!(kept(one), Some(id.0));
    let gone = passage::say(c, &attempt(NoteId(999)), NOW).unwrap();
    assert_eq!(kept(gone), None);
    assert_eq!(passage::in_project(c, p).unwrap().len(), 1);
}

/// Trang được nhận dạng lại, chữ dời chỗ: đoạn khác ở đúng vị trí cũ thì có dấu riêng của nó.
#[test]
fn another_passage_at_the_same_place_gets_its_own_mark() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let d = db.doc(p, "a", &["mot hai ba bon"]);
    let at = |quote: &str| {
        let texts = zbook_store::page::DocTexts::new(&db.text, d).unwrap();
        let pos = |ch| TextPos {
            page: PageIx(0),
            ch,
        };
        let anchor = Anchor::capture(&texts, hash("a"), pos(4), pos(7)).unwrap();
        assert_eq!(anchor.quote, quote);
        anchor
    };
    let hai = at("hai");
    let one = passage::mark_stuck(c, &hai, NOW).unwrap();
    let text = crate::support::content(d, 0, "xyz mot hai ba bon");
    zbook_store::page::write_ready(&db.text, &text).unwrap();
    let two = passage::mark_stuck(c, &at("mot"), NOW).unwrap();
    assert_ne!(one, two);
    let said = passage::Attempt {
        anchor: hai,
        said: "lời của tôi".into(),
        parent: None,
        note: None,
        headline: None,
        result: None,
    };
    passage::say(c, &said, NOW).unwrap();
    let list = passage::in_project(c, p).unwrap();
    let list: Vec<_> = (list.iter())
        .map(|p| (&*p.anchor.quote, p.said.is_some(), p.stuck))
        .collect();
    assert_eq!(list, [("hai", true, true), ("mot", false, true)]);
}
