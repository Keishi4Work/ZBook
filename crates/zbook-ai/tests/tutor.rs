use std::sync::Arc;

use futures::StreamExt;
use futures::executor::block_on;
use zbook_ai::backend::{AiError, Op, Reason};
use zbook_ai::scripted::Scripted;
use zbook_ai::tutor::{AskEvent, AskSession, ClaimResult, Outcome, TurnEvent, TurnStream, Tutor};
use zbook_core::gate::{Passage, PassageSet, SourceRef};
use zbook_core::guide::{ExplainButton, Stop, Turn};
use zbook_core::ids::{DocId, PageIx};
use zbook_core::verdict::Label;

const SOURCE: &str =
    "Kỳ vọng là trung bình có trọng số theo xác suất. Nó không nhất thiết là giá trị hay gặp nhất.";
const POINTS: &str = r#"{"points":[{"source":"s1","idea":"Kỳ vọng là trung bình theo xác suất"}]}"#;
const COVERED: &str = r#"{"k1":{"covered_by":"h1","status":"co"}}"#;
const MATCH: &str =
    r#"{"h1":{"source":"s1","why":"Cùng nghĩa","status":"khop","wrong_phrase":""}}"#;
const SAFE: &str = r#"{"reason":"chỉ hỏi","gives_final_answer":false}"#;
const LEAK: &str = r#"{"reason":"nói ra","gives_final_answer":true}"#;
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
    let events =
        run(Tutor::new(Arc::new(Scripted::new(replies))).check(passages(), learner.into(), false));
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
        Tutor::new(llm.clone()),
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
        r.iter().all(|q| q.system() == r[0].system()),
        "tiền tố phải giống nhau để dùng lại cache"
    );
}

#[test]
fn leaking_question_is_withheld_but_the_quote_stays() {
    let llm = Scripted::new(vec![
        (Op::AskPoint, POINT),
        (Op::LeakCheck, LEAK),
        (Op::AskPoint, POINT),
        (Op::LeakCheck, LEAK),
    ]);
    let s = AskSession::new("Kỳ vọng là gì?", passages());
    let events = run(Tutor::new(Arc::new(llm)).ask(&s, AskEvent::Start));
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
        run(Tutor::new(Arc::new(llm)).ask(&s, AskEvent::Start)).last(),
        Some(TurnEvent::Done(Outcome::Failed(_)))
    ));
    assert_eq!(s.turn(), Turn::New);
}
