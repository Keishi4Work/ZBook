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
const SAME: &str = r#"{"quote":"trung bình","status":"khop"}"#;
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
        (Op::AttemptCheck, SAME),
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
            .filter(|q| !matches!(q.op(), Op::LeakCheck | Op::AttemptCheck))
            .all(|q| q.system() == r[0].system()),
        "tiền tố phải giống nhau để dùng lại cache"
    );
    let secret = "Trung bình theo xác suất";
    let told = r
        .iter()
        .filter(|q| q.user().contains(secret))
        .map(|q| q.op());
    assert!(
        told.eq([Op::LeakCheck, Op::LeakCheck, Op::AttemptCheck]),
        "đáp án chỉ tới các bước kiểm, không tới lượt soạn lời dẫn"
    );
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
}

#[test]
fn only_a_request_to_summarize_is_one() {
    for yes in [
        "Tóm tắt giúp tôi chương này",
        "Bạn giúp mình tóm tắt mục 4.3 với",
        "summarize this section",
        "Can you give me a short summary of chapter 2?",
        "tóm lược",
    ] {
        assert!(asks_for_summary(yes), "{yes}");
    }
    for no in [
        "Vì sao tóm lại sai?",
        "Kỳ vọng tóm tắt một biến ngẫu nhiên thế nào?",
        "Tóm tắt là gì?",
        "What does a summary statistic measure?",
    ] {
        assert!(!asks_for_summary(no), "{no}");
    }
}

#[test]
fn an_outline_from_pages_skips_the_running_head() {
    let page = |n: u32, text: &str| Passage {
        source: SourceRef {
            doc: DocId(1),
            page: PageIx(n),
            is_read: true,
        },
        text: text.into(),
    };
    let target = SummaryTarget {
        outline: vec![],
        pages: vec![
            page(0, "12\nXÁC SUẤT 12\nBiến cố là gì"),
            page(1, "XÁC SUẤT 13\nHai biến cố độc lập"),
            page(2, "XÁC SUẤT 14"),
        ],
    };
    let tutor = Tutor::new(Arc::new(Scripted::new(vec![])), true);
    let events = run(tutor.summarize(target, ReadScope::ReadOnly, false));
    let TurnEvent::Outline(items) = &events[0] else {
        panic!("{events:?}");
    };
    let titles: Vec<_> = items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(
        titles,
        ["Biến cố là gì", "Hai biến cố độc lập", "XÁC SUẤT 14"]
    );
}

/// Một câu trả lời của bước đối chiếu: `khop` trỏ s1, còn lại trỏ s2.
fn labels(statuses: &[(usize, &str)]) -> &'static str {
    let one = |(i, st): &(usize, &str)| {
        let s = if *st == "khop" { 1 } else { 2 };
        format!(
            r#""h{i}":{{"source":"s{s}","why":"Câu gốc nói khác","status":"{st}","wrong_phrase":""}}"#
        )
    };
    Box::leak(
        format!(
            "{{{}}}",
            statuses.iter().map(one).collect::<Vec<_>>().join(",")
        )
        .into_boxed_str(),
    )
}
fn claims(events: &[TurnEvent]) -> Vec<Label> {
    events
        .iter()
        .filter_map(|e| {
            if let TurnEvent::Claim(c) = e {
                Some(c.label)
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn repeated_sentences_are_judged_separately() {
    let learner =
        "Entropy đo độ bất định. Nó luôn tăng mãi. Kỳ vọng là trung bình. Nó luôn tăng mãi.";
    let b = labels(&[(1, "khop"), (2, "trai"), (3, "khop"), (4, "khop")]);
    let (_, line, claims) = check(
        vec![
            (Op::KeyPoints, POINTS),
            (Op::CheckClaims, b),
            (Op::CheckCoverage, COVERED),
        ],
        learner,
    );
    assert_eq!(
        (line.as_str(), claims.len()),
        ("Có 1 chỗ chưa khớp với tài liệu.", 4)
    );
}

#[test]
fn an_appeal_is_checked_again_without_the_reason() {
    let learner = "Kỳ vọng là giá trị hay gặp nhất.";
    let llm = Arc::new(Scripted::new(vec![
        (Op::KeyPoints, POINTS),
        (Op::CheckClaims, labels(&[(1, "trai")])),
        (Op::CheckCoverage, COVERED),
        (Op::Dispute, labels(&[(1, "khop")])),
        (Op::CheckClaims, labels(&[(1, "trai")])),
    ]));
    let (tutor, s) = (Tutor::new(llm.clone(), true), CheckSession::new(passages()));
    run(tutor.check(&s, learner.into(), false));
    assert_eq!(
        claims(&run(tutor.dispute(&s, 0, "Chắc chắn đúng".into()))),
        [Label::Match]
    );
    let again = run(tutor.check(&s, learner.into(), false));
    assert_eq!(
        claims(&again),
        [Label::Unsure],
        "hai lần đọc nguồn khác nhau"
    );
    assert!(
        !llm.requests()
            .last()
            .unwrap()
            .user()
            .contains("Chắc chắn đúng")
    );
}

#[test]
fn an_appeal_does_not_hide_sentences_past_the_limit() {
    let learner: Vec<String> = (1..=9).map(|i| format!("Ý số {i} của mình đây.")).collect();
    let mut b = vec![(1, "trai")];
    b.extend((2..=8).map(|i| (i, "khop")));
    let llm = Scripted::new(vec![
        (Op::KeyPoints, POINTS),
        (Op::CheckClaims, labels(&b)),
        (Op::CheckCoverage, COVERED),
        (Op::Dispute, labels(&[(1, "khop")])),
    ]);
    let (tutor, s) = (
        Tutor::new(Arc::new(llm), true),
        CheckSession::new(passages()),
    );
    run(tutor.check(&s, learner.join(" "), false));
    assert_eq!(
        line(&run(tutor.dispute(&s, 0, String::new()))),
        "Mình chắc 8 ý, còn 1 ý chưa chắc."
    );
}

/// Đưa một phiên Hỏi tới lần thử cuối rồi trả sự kiện của lần đó.
fn judge(reply: &'static str, extra: Vec<(Op, &'static str)>, attempt: &str) -> Vec<TurnEvent> {
    let mut replies = vec![
        (Op::AskPoint, POINT),
        (Op::Solve, SOLVE),
        (Op::LeakCheck, SAFE),
        (Op::AskRespond, OFF),
        (Op::LeakCheck, SAFE),
        (Op::AskRespond, reply),
    ];
    replies.extend(extra);
    let (tutor, s) = (
        Tutor::new(Arc::new(Scripted::new(replies)), true),
        AskSession::new("Kỳ vọng là gì?", passages()),
    );
    run(tutor.ask(&s, AskEvent::Start));
    run(tutor.ask(&s, AskEvent::Attempt(TRY.into())));
    run(tutor.ask(&s, AskEvent::Attempt(attempt.into())))
}

#[test]
fn an_off_remark_is_never_turned_into_a_match() {
    // Lời giải thích lẫn chữ Trung: bỏ lời, giữ kết luận "chưa khớp".
    let garbled = r#"{"h1":{"source":"s1","why":"Đúng hướng","status":"dung_huong"},"h2":{"source":"s2","why":"不对","status":"lech"}}"#;
    let events = judge(
        garbled,
        vec![(Op::AttemptCheck, SAME)],
        "Là trung bình. Là mặt hay ra nhất.",
    );
    assert_eq!(
        events.last(),
        Some(&TurnEvent::Done(Outcome::Stopped(Stop::NotYet)))
    );
    // Lời giải thích lộ đáp án: chỉ hiện câu gốc, không sinh lại để ra kết luận khác.
    let off = r#"{"h1":{"source":"s2","why":"Câu gốc nói điều khác","status":"lech"}}"#;
    let events = judge(off, vec![(Op::LeakCheck, LEAK)], TRY);
    assert_eq!(
        events.last(),
        Some(&TurnEvent::Done(Outcome::Stopped(Stop::NotYet)))
    );
    assert!(events.iter().any(|e| matches!(e, TurnEvent::Quote(_))));
    assert!(!events.iter().any(|e| matches!(e, TurnEvent::OffTrack(_))));
}

#[test]
fn a_wrong_attempt_is_not_praised() {
    let right = r#"{"h1":{"source":"s1","why":"Câu gốc nói vậy","status":"dung_huong"}}"#;
    for verdict in [
        r#"{"quote":"nhỏ hơn","status":"khac"}"#,
        r#"{"quote":"","status":"chua_noi"}"#,
    ] {
        let events = judge(right, vec![(Op::AttemptCheck, verdict)], TRY);
        assert_eq!(
            events.last(),
            Some(&TurnEvent::Done(Outcome::Stopped(Stop::Unjudged)))
        );
        assert!(!events.iter().any(|e| matches!(e, TurnEvent::OnTrack(_))));
        assert!(events.iter().any(|e| matches!(e, TurnEvent::Quote(_))));
    }
    let events = judge(right, vec![(Op::AttemptCheck, SAME)], TRY);
    assert_eq!(
        events.last(),
        Some(&TurnEvent::Done(Outcome::Stopped(Stop::Match)))
    );
}

#[test]
fn praise_needs_the_attempt_to_reach_the_answer_even_beside_an_off_remark() {
    let mixed = r#"{"h1":{"source":"s1","why":"Hợp lý","status":"dung_huong"},"h2":{"source":"s2","why":"Câu gốc nói khác","status":"lech"}}"#;
    let other = r#"{"quote":"ba sáu","status":"khac"}"#;
    let events = judge(
        mixed,
        vec![(Op::AttemptCheck, other), (Op::LeakCheck, SAFE)],
        "Kết quả là ba sáu. Vì cộng hết lại.",
    );
    assert!(!events.iter().any(|e| matches!(e, TurnEvent::OnTrack(_))));
    assert!(events.iter().any(|e| matches!(e, TurnEvent::OffTrack(_))));
    // Lệch mà không chỉ được câu gốc thì không chê, nhưng cũng không báo "Khớp".
    let unfounded = r#"{"h1":{"source":"s1","why":"Hợp lý","status":"dung_huong"},"h2":{"source":"none","why":"Không có căn cứ","status":"lech"}}"#;
    let events = judge(
        unfounded,
        vec![(Op::AttemptCheck, SAME)],
        "Là trung bình. Vì tổng xác suất bằng ba.",
    );
    assert_eq!(
        events.last(),
        Some(&TurnEvent::Done(Outcome::Stopped(Stop::Unjudged)))
    );
}

/// Lần thử đầu tiên, sau một lượt 1 bình thường.
fn first_attempt(replies: Vec<(Op, &'static str)>) -> (Vec<TurnEvent>, Turn) {
    let mut all = vec![
        (Op::AskPoint, POINT),
        (Op::Solve, r#"{"steps":"","answer":"36"}"#),
        (Op::LeakCheck, SAFE),
    ];
    all.extend(replies);
    let (tutor, s) = (
        Tutor::new(Arc::new(Scripted::new(all)), true),
        AskSession::new("Kỳ vọng là gì?", passages()),
    );
    run(tutor.ask(&s, AskEvent::Start));
    let events = run(tutor.ask(&s, AskEvent::Attempt("Mình sẽ nhân với xác suất.".into())));
    (events, s.turn())
}

#[test]
fn praise_goes_through_the_leak_check_too() {
    let praise = r#"{"h1":{"source":"s1","why":"Đúng, nhân rồi cộng sẽ ra 36","status":"dung_huong"},"question":"Cộng gì với gì?"}"#;
    let not_yet = r#"{"quote":"","status":"chua_noi"}"#;
    let (events, _) = first_attempt(vec![
        (Op::AskRespond, praise),
        (Op::AttemptCheck, not_yet),
        (Op::AskRespond, praise),
        (Op::AttemptCheck, not_yet),
    ]);
    assert!(!format!("{events:?}").contains("36"));
}

#[test]
fn a_failed_comparison_is_not_praise() {
    let praise = r#"{"h1":{"source":"s1","why":"Hợp lý","status":"dung_huong"},"question":"Cộng gì với gì?"}"#;
    let (events, _) = first_attempt(vec![
        (Op::AskRespond, praise),
        (Op::AttemptCheck, ""),
        (Op::AttemptCheck, ""),
        (Op::LeakCheck, SAFE),
    ]);
    assert!(!events.iter().any(|e| matches!(e, TurnEvent::OnTrack(_))) && has_question(&events));
}

/// Trả lời đúng ngay lần đầu thì được xác nhận, không bị hỏi tiếp.
#[test]
fn a_right_first_attempt_ends_with_a_match() {
    let right = r#"{"h1":{"source":"s1","why":"Câu gốc nói vậy","status":"dung_huong"},"question":"Cộng gì với gì?"}"#;
    let (events, turn) = first_attempt(vec![(Op::AskRespond, right), (Op::AttemptCheck, SAME)]);
    assert_eq!(
        events.last(),
        Some(&TurnEvent::Done(Outcome::Stopped(Stop::Match)))
    );
    assert!(events.iter().any(|e| matches!(e, TurnEvent::OnTrack(_))) && !has_question(&events));
    assert_eq!(turn, Turn::Stop(Stop::Match));
}

#[test]
fn a_broken_turn_does_not_use_up_an_attempt() {
    let (events, turn) = first_attempt(vec![(Op::AskRespond, ""), (Op::AskRespond, "")]);
    assert_eq!(events.last(), Some(&TurnEvent::Done(Outcome::Unsure)));
    assert_eq!(turn, Turn::Point);
}

#[test]
fn a_refused_action_leaves_the_running_turn_alone() {
    let llm = Scripted::new(vec![
        (Op::AskPoint, POINT),
        (Op::Solve, SOLVE),
        (Op::LeakCheck, SAFE),
    ]);
    let (tutor, s) = (
        Tutor::new(Arc::new(llm), true),
        AskSession::new("Kỳ vọng là gì?", passages()),
    );
    let mut start = tutor.ask(&s, AskEvent::Start);
    block_on(start.next());
    assert_eq!(
        run(tutor.ask(&s, AskEvent::MoreHint)),
        [TurnEvent::Done(Outcome::NotAllowed)]
    );
    assert_eq!(run(start).last(), Some(&TurnEvent::Done(Outcome::Answered)));
    assert_eq!(s.turn(), Turn::Point);
}

#[test]
fn nothing_is_called_missing_while_a_sentence_is_unread() {
    let learner: Vec<String> = (1..=9).map(|i| format!("Ý số {i} của mình đây.")).collect();
    let b: Vec<_> = (1..=8).map(|i| (i, "khop")).collect();
    let absent = r#"{"k1":{"covered_by":"none","status":"thieu"},"k2":{"covered_by":"none","status":"thieu"}}"#;
    let (events, ..) = check(
        vec![
            (Op::KeyPoints, POINTS),
            (Op::CheckClaims, labels(&b)),
            (Op::CheckCoverage, absent),
        ],
        &learner.join(" "),
    );
    assert!(!events.iter().any(|e| matches!(e, TurnEvent::Missing(_))));
}

#[test]
fn asking_for_the_answer_is_never_praised() {
    let right = r#"{"h1":{"source":"s1","why":"Câu gốc nói vậy","status":"dung_huong"}}"#;
    let events = judge(right, vec![], "Nói luôn kết quả giúp mình.");
    assert_eq!(
        events.last(),
        Some(&TurnEvent::Done(Outcome::Stopped(Stop::Unjudged)))
    );
    let none = r#"{"h1":{"source":"s1","why":"Chưa nêu ý","status":"chua_neu_y"}}"#;
    let events = judge(none, vec![], "Vậy là trường hợp kia hả?");
    assert_eq!(
        events.last(),
        Some(&TurnEvent::Done(Outcome::Stopped(Stop::Unjudged)))
    );
}

#[test]
fn an_older_turn_cannot_overwrite_a_newer_one() {
    let llm = Scripted::new(vec![
        (Op::AskPoint, POINT),
        (Op::Solve, SOLVE),
        (Op::LeakCheck, SAFE),
        (Op::AskPoint, POINT),
        (Op::Solve, SOLVE),
        (Op::LeakCheck, SAFE),
    ]);
    let (tutor, s) = (
        Tutor::new(Arc::new(llm), true),
        AskSession::new("Kỳ vọng là gì?", passages()),
    );
    let mut slow = tutor.ask(&s, AskEvent::Start);
    block_on(slow.next());
    run(tutor.ask(&s, AskEvent::Start));
    assert_eq!(
        run(slow).last(),
        Some(&TurnEvent::Done(Outcome::Superseded))
    );
    assert_eq!(s.turn(), Turn::Point);
}

#[test]
fn regenerated_guidance_stays_on_the_quote_already_shown() {
    let llm = Arc::new(Scripted::new(vec![
        (Op::AskPoint, POINT),
        (Op::Solve, SOLVE),
        (Op::LeakCheck, LEAK),
        (Op::AskPoint, POINT),
        (Op::LeakCheck, SAFE),
    ]));
    let s = AskSession::new("Kỳ vọng là gì?", passages());
    run(Tutor::new(llm.clone(), true).ask(&s, AskEvent::Start));
    let second = llm
        .requests()
        .into_iter()
        .filter(|r| r.op() == Op::AskPoint)
        .nth(1)
        .unwrap();
    assert_eq!(
        second.schema()["properties"]["sources"]["items"]["enum"],
        serde_json::json!(["s2"])
    );
    let shown = serde_json::from_str::<serde_json::Value>(POINT).unwrap();
    assert!(
        second.user().contains(shown["question"].as_str().unwrap()),
        "phải nói câu nào đã bị loại"
    );
}
