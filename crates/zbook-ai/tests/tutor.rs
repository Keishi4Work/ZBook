use std::sync::Arc;

use futures::StreamExt;
use futures::executor::block_on;
use zbook_ai::backend::{AiError, Op, Reason};
use zbook_ai::scripted::Scripted;
use zbook_ai::tutor::*;
use zbook_core::gate::{Passage, PassageSet, ReadScope, SourceRef};
use zbook_core::guide::{ExplainButton, Stop, Turn};
use zbook_core::ids::{DocId, PageIx};
use zbook_core::verdict::Label;

const SOURCE: &str =
    "Kỳ vọng là trung bình có trọng số theo xác suất. Nó không nhất thiết là giá trị hay gặp nhất.";
const POINTS: &str = r#"{"points":[{"source":"s1","idea":"Kỳ vọng là trung bình theo xác suất"}]}"#;
const COVERED: &str = r#"{"k1":{"covered_by":"h1","status":"co"}}"#;
const MATCH: &str =
    r#"{"h1":{"source":"s1","why":"Cùng nghĩa","status":"khop","wrong_phrase":""}}"#;
const SOLVE: &str = r#"{"steps":"Đọc câu 2","answer":"Trung bình theo xác suất"}"#;
const SAFE: &str = r#"{"quote":"hai khái niệm","status":"khong"}"#;
const LEAK: &str = r#"{"quote":"hai khái niệm","status":"co"}"#;
const POINT: &str = r#"{"answer_key":"Không, vì 3,5 không có trên mặt nào","sources":["s2"],"question":"Tung xúc xắc thì kỳ vọng có phải mặt nào không?"}"#;
const TRY: &str = "Kỳ vọng là mặt ra nhiều nhất.";
const OFF: &str = r#"{"h1":{"source":"s2","why":"Câu gốc nói điều khác về giá trị hay gặp","status":"lech"},"question":"Câu gốc phân biệt hai khái niệm nào?"}"#;

fn passages() -> PassageSet {
    let source = SourceRef {
        doc: DocId(1),
        page: PageIx(41),
        is_read: true,
    };
    PassageSet::from_selection(Passage {
        source,
        text: SOURCE.into(),
    })
}
fn run(s: TurnStream) -> Vec<TurnEvent> {
    block_on(s.collect())
}
fn check(
    replies: Vec<(Op, &'static str)>,
    learner: &str,
) -> (Vec<TurnEvent>, String, Vec<ClaimResult>) {
    let events = run(Tutor::new(Arc::new(Scripted::new(replies)), true).check(
        &CheckSession::new(passages()),
        learner.into(),
        false,
    ));
    let line = events.iter().find_map(|e| {
        if let TurnEvent::Headline(h) = e {
            Some(h.to_string())
        } else {
            None
        }
    });
    let claims = events
        .iter()
        .filter_map(|e| {
            if let TurnEvent::Claim(c) = e {
                Some(c.clone())
            } else {
                None
            }
        })
        .collect();
    (events, line.unwrap_or_default(), claims)
}
fn has_question(events: &[TurnEvent]) -> bool {
    events.iter().any(|e| matches!(e, TurnEvent::Question(_)))
}

const LEARNER: &str = "Nó giống điểm cân bằng của các kết quả.";

#[test]
fn correct_needs_two_agreeing_checks() {
    let twice = vec![
        (Op::KeyPoints, POINTS),
        (Op::CheckClaims, MATCH),
        (Op::CheckCoverage, COVERED),
        (Op::CheckClaims, MATCH),
        (Op::CheckCoverage, COVERED),
    ];
    assert_eq!(check(twice, LEARNER).1, "Đúng với đoạn này.");
    let doubt = r#"{"h1":{"source":"s2","why":"Khác","status":"trai","wrong_phrase":""}}"#;
    let differ = vec![
        (Op::KeyPoints, POINTS),
        (Op::CheckClaims, MATCH),
        (Op::CheckCoverage, COVERED),
        (Op::CheckClaims, doubt),
        (Op::CheckCoverage, COVERED),
    ];
    let (_, line, claims) = check(differ, LEARNER);
    assert_eq!(
        (line.contains("Đúng"), claims[0].label),
        (false, Label::Unsure)
    );
}

#[test]
fn wrong_phrase_is_underlined_in_the_learners_own_words() {
    let learner = "Đó là trung bình. Tức là giá trị hay xảy ra nhất!";
    let b = r#"{"h1":{"source":"s1","why":"Khớp","status":"khop","wrong_phrase":""},"h2":{"source":"s2","why":"Câu gốc nói không nhất thiết","status":"trai","wrong_phrase":"giá trị hay xảy ra nhất"}}"#;
    let (_, line, claims) = check(
        vec![
            (Op::KeyPoints, POINTS),
            (Op::CheckClaims, b),
            (Op::CheckCoverage, COVERED),
        ],
        learner,
    );
    assert_eq!(line, "Có 1 chỗ chưa khớp với tài liệu.");
    let c = claims.iter().find(|c| c.label == Label::Conflict).unwrap();
    assert_eq!(
        &learner[c.wrong.clone().unwrap()],
        "giá trị hay xảy ra nhất"
    );
    assert_eq!(
        c.source.as_ref().unwrap().text(),
        "Nó không nhất thiết là giá trị hay gặp nhất."
    );
}

#[test]
fn broken_json_never_becomes_a_verdict() {
    let (_, line, claims) = check(
        vec![
            (Op::CheckClaims, "{\"h1\":{\"why\":\"lặp lặp"),
            (Op::CheckClaims, ""),
        ],
        LEARNER,
    );
    assert_eq!(claims[0].label, Label::Unsure);
    assert!(line.starts_with("Mình chưa đủ căn cứ"));
}

#[test]
fn copied_text_does_not_call_the_model() {
    let (events, ..) = check(vec![], SOURCE);
    assert_eq!(events, [TurnEvent::Done(Outcome::Copied)]);
}

#[test]
fn ask_goes_through_three_turns() {
    let llm = Arc::new(Scripted::new(vec![
        (Op::AskPoint, POINT),
        (Op::Solve, SOLVE),
        (Op::LeakCheck, SAFE),
        (Op::AskRespond, OFF),
        (Op::LeakCheck, SAFE),
        (
            Op::AskRespond,
            r#"{"h1":{"source":"s2","why":"Đã tách hai khái niệm","status":"dung_huong"}}"#,
        ),
        (Op::LeakCheck, SAFE),
        (
            Op::AskExplain,
            r#"{"step":"Tách hai khái niệm","sentences":[{"source":"s2","text":"Hai thứ này khác nhau."},{"source":"s9","text":"Bịa."}]}"#,
        ),
    ]));
    let (tutor, s) = (
        Tutor::new(llm.clone(), true),
        AskSession::new("Kỳ vọng là gì?", passages()),
    );
    let one = run(tutor.ask(&s, AskEvent::Start));
    assert!(has_question(&one) && one.iter().any(|e| matches!(e, TurnEvent::Quote(_))));
    assert!(
        !format!("{one:?}").contains("3,5"),
        "answer_key không được ra ngoài"
    );
    assert_eq!(s.explain_button(), ExplainButton::InMenu);
    let two = run(tutor.ask(&s, AskEvent::Attempt(TRY.into())));
    assert!(has_question(&two) && two.iter().any(|e| matches!(e, TurnEvent::OffTrack(_))));
    assert_eq!(s.explain_button(), ExplainButton::Visible);
    assert_eq!(
        run(tutor.ask(&s, AskEvent::Attempt(TRY.into()))).last(),
        Some(&TurnEvent::Done(Outcome::Stopped(Stop::Match)))
    );
    let three = run(tutor.ask(&s, AskEvent::ExplainStep));
    assert_eq!(
        three
            .iter()
            .filter(|e| matches!(e, TurnEvent::Sentence { .. }))
            .count(),
        1
    );
    assert_eq!(s.turn(), Turn::Explain);
    let r = llm.requests();
    assert!(
        r.iter()
            .filter(|q| q.op() != Op::LeakCheck)
            .all(|q| q.system() == r[0].system()),
        "tiền tố phải giống nhau để dùng lại cache"
    );
    let secret = "Trung bình theo xác suất";
    let told = r
        .iter()
        .filter(|q| q.user().contains(secret))
        .map(|q| q.op());
    assert!(told.eq([Op::LeakCheck; 3]), "đáp án chỉ tới bước kiểm lộ");
    assert_eq!(r.iter().filter(|q| q.op() == Op::Solve).count(), 1);
}

#[test]
fn leaking_question_is_withheld_but_the_quote_stays() {
    let llm = Scripted::new(vec![
        (Op::AskPoint, POINT),
        (Op::Solve, SOLVE),
        (Op::LeakCheck, LEAK),
        (Op::AskPoint, POINT),
        (Op::Solve, SOLVE),
        (Op::LeakCheck, LEAK),
    ]);
    let s = AskSession::new("Kỳ vọng là gì?", passages());
    let events = run(Tutor::new(Arc::new(llm), true).ask(&s, AskEvent::Start));
    assert!(!has_question(&events));
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, TurnEvent::Quote(_)))
            .count(),
        1
    );
    assert_eq!(events.last(), Some(&TurnEvent::Done(Outcome::Answered)));
}

#[test]
fn failure_keeps_the_turn() {
    let llm = Scripted::default().then_fail(Op::AskPoint, AiError::Unavailable(Reason::Failed));
    let s = AskSession::new("Kỳ vọng là gì?", passages());
    assert!(matches!(
        run(Tutor::new(Arc::new(llm), true).ask(&s, AskEvent::Start)).last(),
        Some(TurnEvent::Done(Outcome::Failed(_)))
    ));
    assert_eq!(s.turn(), Turn::New);
}

const TWO: &str = "Đó là trung bình. Tức là giá trị hay xảy ra nhất!";
const TWO_B: &str = r#"{"h1":{"source":"s1","why":"Khớp","status":"khop","wrong_phrase":""},"h2":{"source":"s2","why":"Câu gốc nói không nhất thiết","status":"trai","wrong_phrase":"giá trị hay xảy ra nhất"}}"#;

fn line(events: &[TurnEvent]) -> String {
    events
        .iter()
        .find_map(|e| {
            if let TurnEvent::Headline(h) = e {
                Some(h.to_string())
            } else {
                None
            }
        })
        .unwrap_or_default()
}

#[test]
fn recheck_sends_only_the_changed_sentence() {
    let fixed = r#"{"h2":{"source":"s2","why":"Khớp","status":"khop","wrong_phrase":""}}"#;
    let both = r#"{"h1":{"source":"s1","why":"","status":"khop","wrong_phrase":""},"h2":{"source":"s2","why":"","status":"khop","wrong_phrase":""}}"#;
    let llm = Arc::new(Scripted::new(vec![
        (Op::KeyPoints, POINTS),
        (Op::CheckClaims, TWO_B),
        (Op::CheckCoverage, COVERED),
        (Op::CheckClaims, fixed),
        (Op::CheckClaims, both),
        (Op::CheckCoverage, COVERED),
        (
            Op::LinkQuestion,
            r#"{"question":"Vì sao hai thứ đó có thể khác nhau?"}"#,
        ),
    ]));
    let (tutor, s) = (Tutor::new(llm.clone(), true), CheckSession::new(passages()));
    assert_eq!(
        line(&run(tutor.check(&s, TWO.into(), false))),
        "Có 1 chỗ chưa khớp với tài liệu."
    );
    let again = run(tutor.check(
        &s,
        "Đó là trung bình. Không cần là giá trị hay gặp.".into(),
        false,
    ));
    assert_eq!(line(&again), "Đúng với đoạn này.");
    assert!(
        again
            .iter()
            .any(|e| matches!(e, TurnEvent::LinkQuestion(_)))
    );
    let sent = llm.requests();
    let recheck = sent
        .iter()
        .filter(|r| r.op() == Op::CheckClaims)
        .nth(1)
        .unwrap();
    assert_eq!(recheck.schema()["required"], serde_json::json!(["h2"]));
    assert_eq!(sent.iter().filter(|r| r.op() == Op::KeyPoints).count(), 1);
}

#[test]
fn a_confident_objection_does_not_move_the_label() {
    for (reply, outcome) in [
        // Cùng câu gốc, chỉ đổi giọng: giữ nhãn.
        (
            r#"{"h1":{"source":"s2","why":"","status":"khop","wrong_phrase":""}}"#,
            Outcome::Kept,
        ),
        (
            r#"{"h1":{"source":"s1","why":"Nói về trung bình","status":"khop","wrong_phrase":""}}"#,
            Outcome::Answered,
        ),
    ] {
        let llm = Arc::new(Scripted::new(vec![
            (Op::KeyPoints, POINTS),
            (Op::CheckClaims, TWO_B),
            (Op::CheckCoverage, COVERED),
            (Op::Dispute, reply),
        ]));
        let (tutor, s) = (Tutor::new(llm.clone(), true), CheckSession::new(passages()));
        run(tutor.check(&s, TWO.into(), false));
        let events = run(tutor.dispute(&s, TWO.len() - 3, "Mình chắc chắn đúng".into()));
        assert_eq!(events.last(), Some(&TurnEvent::Done(outcome)));
        assert!(!line(&events).contains("Đúng"));
        let asked = llm.requests().pop().unwrap();
        assert!(
            !asked.user().contains("không nhất thiết"),
            "không được gửi nhận xét cũ"
        );
    }
}

#[test]
fn a_dropped_reply_is_retried_for_missing_sentences_only() {
    let cut = r#"{"h1":{"source":"s1","why":"Khớp","status":"khop","wrong_phrase":""},"h2":{"why":"lặp lặp"#;
    let (_, line, claims) = check(
        vec![
            (Op::KeyPoints, POINTS),
            (Op::CheckClaims, cut),
            (Op::CheckClaims, TWO_B),
            (Op::CheckCoverage, COVERED),
        ],
        TWO,
    );
    assert_eq!(
        (line.as_str(), claims.len()),
        ("Có 1 chỗ chưa khớp với tài liệu.", 2)
    );
}

#[test]
fn without_a_judge_sentences_are_only_placed_side_by_side() {
    let tutor = Tutor::new(Arc::new(Scripted::default()), false);
    let events = run(tutor.check(
        &CheckSession::new(passages()),
        "Giá trị hay gặp nhất là kỳ vọng".into(),
        false,
    ));
    assert!(
        matches!(&events[..], [TurnEvent::Beside { source, .. }, TurnEvent::Done(Outcome::SideBySide)] if source.number() == 2)
    );
}

#[test]
fn definition_marks_what_the_source_does_not_say() {
    let reply = r#"{"sentences":[{"source":"s1","text":"Trung bình theo xác suất."},{"source":"none","text":"Còn gọi là giá trị kì vọng."},{"source":"s7","text":"Bịa."}]}"#;
    let events = run(
        Tutor::new(Arc::new(Scripted::new(vec![(Op::Define, reply)])), true)
            .define(passages(), "Kỳ vọng".into()),
    );
    let kinds: Vec<_> = events
        .iter()
        .filter(|e| !matches!(e, TurnEvent::Status(_)))
        .collect();
    assert!(matches!(
        kinds[..],
        [
            TurnEvent::Sentence { .. },
            TurnEvent::General(_),
            TurnEvent::Done(Outcome::Answered)
        ]
    ));
}

#[test]
fn summary_starts_with_an_outline_and_respects_the_gate() {
    let page = |n, is_read| Passage {
        source: SourceRef {
            doc: DocId(1),
            page: PageIx(n),
            is_read,
        },
        text: format!("Mục {n}. {SOURCE}"),
    };
    let target = SummaryTarget {
        outline: vec![],
        pages: vec![page(0, true), page(1, false)],
    };
    let llm = Arc::new(Scripted::new(vec![(
        Op::Summary,
        r#"{"sentences":[{"source":"s2","text":"Kỳ vọng là trung bình."}]}"#,
    )]));
    let tutor = Tutor::new(llm.clone(), true);
    let first = run(tutor.summarize(target.clone(), ReadScope::ReadOnly, false));
    assert!(
        matches!(&first[..], [TurnEvent::Outline(o), TurnEvent::Done(Outcome::Answered)] if o.len() == 2)
    );
    let second = run(tutor.summarize(target, ReadScope::ReadOnly, true));
    assert!(
        second
            .iter()
            .any(|e| matches!(e, TurnEvent::AlsoUnread(p) if p.len() == 1))
    );
    assert!(
        !llm.requests()[0].system().contains("Mục 1"),
        "trang chưa đọc không được gửi"
    );
    assert!(
        asks_for_summary("Tóm tắt giúp tôi chương này") && !asks_for_summary("Vì sao tóm lại sai?")
    );
}
