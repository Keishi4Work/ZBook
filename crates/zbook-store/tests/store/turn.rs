//! Nhật ký lượt AI.

use crate::support::{Db, NOW};
use zbook_core::gate::SourceRef;
use zbook_core::{DocId, PageIx};
use zbook_store::turn::{self, Turn};

#[test]
fn a_turn_keeps_what_was_asked_and_what_was_shown() {
    let db = Db::new();
    let project = db.project("p");
    let doc = db.doc(project, "a", &["1", "2"]);
    let page = |page, is_read| SourceRef {
        doc,
        page: PageIx(page),
        is_read,
    };
    let mut turn = Turn {
        project,
        op: "ask",
        session: "phien".into(),
        turn: 1,
        trigger: "start",
        attempt: None,
        doc,
        page: Some(PageIx(1)),
        anchor: None,
        input: Some("Vì sao?".into()),
        output: r#"[{"question":"Biết Y rồi thì sao?"}]"#.into(),
        outcome: "answered",
        pages: vec![page(1, true)],
        model: Some("bolt".into()),
        prompt: 1,
        took_ms: 1_200,
    };
    turn::log(&db.user, &turn, NOW).unwrap();
    // Lần diễn đạt hay PDF không còn thì lượt vẫn được ghi
    turn.pages = vec![page(0, true), page(1, false)];
    (turn.turn, turn.attempt, turn.doc) = (2, Some(99), DocId(99));
    turn::log(&db.user, &turn, NOW).unwrap();
    let rows = (db.user)
        .prepare(
            "SELECT turn_no, used_unread, pages_json, doc_id, attempt_id, timing_json ->> 'total_ms'
             FROM ai_turn WHERE session_uuid = 'phien' ORDER BY turn_no",
        )
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, bool>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<i64>>(3)?,
                r.get::<_, Option<i64>>(4)?,
                r.get::<_, i64>(5)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let id = doc.0;
    let expected = [
        (1, false, format!("[[{id},1,true]]"), Some(id), None, 1_200),
        (
            2,
            true,
            format!("[[{id},0,true],[{id},1,false]]"),
            None,
            None,
            1_200,
        ),
    ];
    assert_eq!(rows, expected);
}
