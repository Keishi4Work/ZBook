//! Kiểm tra ý hiểu: "mình hiểu thế này, đúng không?".

use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, Mutex};

use async_stream::stream;
use futures::StreamExt;
use serde_json::{Value, json};
use zbook_core::gate::PassageSet;
use zbook_core::verdict::{Coverage, Label, MAX_CLAIMS, agree, ground, headline};
use zbook_core::verify::{self, Cited, Kind, cite, guided};

use super::{ClaimResult, Outcome, Status, TurnEvent, TurnStream, Tutor};
use crate::backend::{GenRequest, Op};
use crate::prompt::{self, field, fill, ids, numbered, object, one_of, per_item, text};

/// Mọi lần kiểm của cùng một đoạn gốc. Nhớ kết quả từng câu để lần sau chỉ kiểm câu đã đổi.
#[derive(Clone)]
pub struct CheckSession(Arc<Mutex<Check>>);

#[derive(Clone)]
struct Check {
    passages: PassageSet,
    points: Vec<Point>,
    /// Lời của lần kiểm gần nhất.
    learner: String,
    /// Kết quả theo câu đã chuẩn hóa. Chỉ có câu mà model thật sự trả lời.
    judged: HashMap<String, Judged>,
    /// Ý chính đã có trong lời, kèm câu làm căn cứ (đã chuẩn hóa).
    covered: HashMap<usize, String>,
}

#[derive(Clone)]
struct Point {
    source: Cited,
    idea: String,
}

/// Kết quả một câu, khoảng chữ tính từ đầu câu để dùng lại khi câu bị dời chỗ.
#[derive(Clone)]
struct Judged(ClaimResult);

impl Judged {
    fn at(&self, span: &Range<usize>, said: &str) -> ClaimResult {
        let mut c = self.0.clone();
        // Câu giống nhau sau chuẩn hóa vẫn có thể khác khoảng trắng hay hoa thường: tìm lại cụm.
        c.wrong = c.wrong.map(|w| {
            let w = if said.is_char_boundary(w.start)
                && said.is_char_boundary(w.end)
                && w.end <= said.len()
            {
                w
            } else {
                0..said.len()
            };
            span.start + w.start..span.start + w.end
        });
        c.span = span.clone();
        c
    }
}

impl CheckSession {
    pub fn new(passages: PassageSet) -> Self {
        Self(Arc::new(Mutex::new(Check {
            passages,
            points: Vec::new(),
            learner: String::new(),
            judged: HashMap::new(),
            covered: HashMap::new(),
        })))
    }
}

fn key(sentence: &str) -> String {
    // Giữ dấu: "tăng" và "tang" là hai câu khác nhau.
    verify::fold_case(sentence)
}

impl Tutor {
    /// Kiểm lời người học. Gọi lại với cùng phiên là "Sửa và kiểm lại": câu không đổi giữ kết quả.
    /// `even_if_copied`: người học bấm "Vẫn kiểm tra".
    pub fn check(
        &self,
        session: &CheckSession,
        learner: String,
        even_if_copied: bool,
    ) -> TurnStream {
        let (tutor, session) = (self.clone(), session.clone());
        stream! {
            let mut check = session.0.lock().unwrap().clone();
            let passages = check.passages.clone();
            let source: Vec<&str> = passages.passages().iter().map(|p| p.text.as_str()).collect();
            if !even_if_copied && verify::overlap(&learner, &source.join("\n")) > verify::COPIED {
                yield TurnEvent::Done(Outcome::Copied);
                return;
            }
            let spans = verify::split_sentences(&learner);
            if spans.is_empty() || passages.is_empty() {
                yield TurnEvent::Done(Outcome::NotAllowed);
                return;
            }
            check.learner.clone_from(&learner);
            if !tutor.judges {
                for span in spans {
                    if let Some(source) = verify::closest(&learner[span.clone()], &passages) {
                        yield TurnEvent::Beside { span, source };
                    }
                }
                *session.0.lock().unwrap() = check;
                yield TurnEvent::Done(Outcome::SideBySide);
                return;
            }

            let (kept, extra) = spans.split_at(spans.len().min(MAX_CLAIMS));
            let keys: Vec<String> = kept.iter().map(|r| key(&learner[r.clone()])).collect();
            check.judged.retain(|k, _| keys.contains(k));
            check.covered.retain(|_, k| keys.contains(k));
            let said = numbered('h', kept.iter().map(|r| &learner[r.clone()]));
            yield TurnEvent::Status(Status::Starting);
            if let Err(e) = tutor.llm.ensure_ready().await {
                yield TurnEvent::Done(Outcome::Failed(e));
                return;
            }

            if check.points.is_empty() {
                yield TurnEvent::Status(Status::KeyPoints);
                // Không có ý chính thì vẫn kiểm được từng câu, chỉ không biết còn thiếu gì.
                let v = tutor.call(points_request(&passages)).await;
                check.points = v.ok().flatten().map(|v| read_points(&v, &passages)).unwrap_or_default();
                session.0.lock().unwrap().points.clone_from(&check.points);
            }

            let changed: Vec<usize> = (0..kept.len()).filter(|&i| !check.judged.contains_key(&keys[i])).collect();
            if !changed.is_empty() {
                yield TurnEvent::Status(Status::Comparing { done: 0, total: changed.len() });
                let mut members = Box::pin(tutor.members(claims_request(&passages, &said, kept.len(), &changed, 1)));
                let mut done = 0;
                while let Some(member) = members.next().await {
                    let (id, v) = match member {
                        Ok(m) => m,
                        Err(e) => {
                            yield TurnEvent::Done(Outcome::Failed(e));
                            return;
                        }
                    };
                    let Some(i) = index(&id, 'h', kept.len()) else { continue };
                    let said = &learner[kept[i].clone()];
                    let judged = Judged(read_claim(&v, &passages, said));
                    let claim = judged.at(&kept[i], said);
                    check.judged.insert(keys[i].clone(), judged);
                    done += 1;
                    match claim.label {
                        Label::Conflict => yield TurnEvent::Claim(claim),
                        Label::Match => yield TurnEvent::Rechecking(claim.span),
                        _ => {}
                    }
                    if done < changed.len() {
                        yield TurnEvent::Status(Status::Comparing { done, total: changed.len() });
                    }
                }
            }
            let mut claims: Vec<ClaimResult> = (0..kept.len())
                .map(|i| match check.judged.get(&keys[i]) {
                    Some(j) => j.at(&kept[i], &learner[kept[i].clone()]),
                    // JSON hỏng cả hai lần: câu vẫn hiện, không bao giờ biến mất.
                    None => unsure(kept[i].clone()),
                })
                .collect();
            for i in (0..kept.len()).filter(|i| !changed.contains(i) && claims[*i].label == Label::Conflict) {
                yield TurnEvent::Claim(claims[i].clone());
            }

            yield TurnEvent::Status(Status::Coverage);
            let open: Vec<usize> = (0..check.points.len()).filter(|i| !check.covered.contains_key(i)).collect();
            let mut missing = tutor.missing(&check, &said, kept.len(), &open, 1).await;
            for (point, claim) in missing.iter().flat_map(|m| &m.covered) {
                check.covered.insert(*point, keys[*claim].clone());
            }

            let mut agreed = false;
            let all_match = claims.iter().all(|c| c.label == Label::Match) && extra.is_empty();
            if all_match && missing.as_ref().is_some_and(|m| m.absent.is_empty()) {
                yield TurnEvent::Status(Status::SecondCheck);
                let all: Vec<usize> = (0..kept.len()).collect();
                let again = tutor.call(claims_request(&passages, &said, kept.len(), &all, 2)).await.ok().flatten();
                agreed = true;
                for (i, c) in claims.iter_mut().enumerate() {
                    let second = again.as_ref().map_or(Label::Unsure, |v| {
                        read_claim(&v[format!("h{}", i + 1)], &passages, &learner[kept[i].clone()]).label
                    });
                    c.label = agree(c.label, second);
                    agreed &= c.label == Label::Match;
                    if c.label != Label::Match {
                        // Lần sau phải hỏi lại câu này, không dùng nhãn khớp cũ.
                        check.judged.remove(&keys[i]);
                    }
                }
                let every: Vec<usize> = (0..check.points.len()).collect();
                let second = tutor.missing(&check, &said, kept.len(), &every, 2).await;
                if second.is_none_or(|m| !m.absent.is_empty()) {
                    missing = None;
                    check.covered.clear();
                }
            }
            claims.extend(extra.iter().map(|r| unsure(r.clone())));
            for c in claims.iter().filter(|c| c.label != Label::Conflict) {
                yield TurnEvent::Claim(c.clone());
            }
            let coverage = missing.as_ref().map_or(Coverage::Unknown, |m| Coverage::Known(m.absent.len()));
            let absent = missing.map(|m| m.absent).unwrap_or_default();
            if !absent.is_empty() {
                yield TurnEvent::Missing(absent.iter().map(|&i| check.points[i].source.clone()).collect());
            }
            *session.0.lock().unwrap() = check;
            let labels: Vec<Label> = claims.iter().map(|c| c.label).collect();
            let line = headline(&labels, coverage, agreed);
            yield TurnEvent::Headline(line);
            if line.is_correct() {
                let schema = object(vec![field("question", text(300))]);
                let user = fill(prompt::LINK, &[("loi", &said)]);
                // Câu nối ý là phần thêm: hỏng thì thôi, kết quả ở trên vẫn đúng.
                if let Ok(Some(v)) = tutor.call(GenRequest::new(Op::LinkQuestion, &passages, user, schema, 100)).await
                    && let Some(q) = v["question"].as_str().and_then(|q| guided(q, Kind::Question, &passages))
                {
                    yield TurnEvent::LinkQuestion(q);
                }
            }
            yield TurnEvent::Done(Outcome::Answered);
        }
        .boxed()
    }

    /// "Tôi không đồng ý" với câu chứa vị trí `at` của lần kiểm gần nhất. Model đọc lại nguồn mà không
    /// biết nhãn cũ; nhãn chỉ đổi khi nó trỏ được một câu gốc khác.
    pub fn dispute(&self, session: &CheckSession, at: usize, reason: String) -> TurnStream {
        let (tutor, session) = (self.clone(), session.clone());
        stream! {
            let mut check = session.0.lock().unwrap().clone();
            let spans: Vec<Range<usize>> = verify::split_sentences(&check.learner).into_iter().take(MAX_CLAIMS).collect();
            let found = spans.iter().find(|r| r.contains(&at)).and_then(|r| {
                let said = check.learner[r.clone()].to_owned();
                let old = check.judged.get(&key(&said))?.at(r, &said);
                (old.label == Label::Conflict).then_some((said, old))
            });
            let Some((said, old)) = found else {
                yield TurnEvent::Done(Outcome::NotAllowed);
                return;
            };
            yield TurnEvent::Status(Status::Starting);
            if let Err(e) = tutor.llm.ensure_ready().await {
                yield TurnEvent::Done(Outcome::Failed(e));
                return;
            }
            let reason = if reason.trim().is_empty() { "(không nêu)" } else { reason.trim() };
            let user = fill(prompt::DISPUTE, &[("loi", &numbered('h', [said.as_str()].into_iter())), ("ly_do", reason)]);
            let schema = object(vec![field("h1", claim_schema(&check.passages))]);
            let v = match tutor.call(GenRequest::new(Op::Dispute, &check.passages, user, schema, 250)).await {
                Ok(v) => v,
                Err(e) => {
                    yield TurnEvent::Done(Outcome::Failed(e));
                    return;
                }
            };
            let new = v.map(|v| Judged(read_claim(&v["h1"], &check.passages, &said)));
            let new = new.filter(|n| {
                let moved = n.0.source.is_some() && n.0.source != old.source;
                moved && !matches!(n.0.label, Label::Conflict | Label::Unsure)
            });
            match new {
                Some(new) => {
                    let claim = new.at(&old.span, &said);
                    check.judged.insert(key(&said), new);
                    let labels: Vec<Label> = spans.iter()
                        .map(|r| check.judged.get(&key(&check.learner[r.clone()])).map_or(Label::Unsure, |j| j.0.label))
                        .collect();
                    *session.0.lock().unwrap() = check;
                    yield TurnEvent::Claim(claim);
                    // Chưa kiểm lại lần hai nên chưa được nói "Đúng": người học bấm kiểm lại để biết.
                    yield TurnEvent::Headline(headline(&labels, Coverage::Unknown, false));
                    yield TurnEvent::Done(Outcome::Answered);
                }
                None => {
                    yield TurnEvent::Claim(old);
                    yield TurnEvent::Done(Outcome::Kept);
                }
            }
        }
        .boxed()
    }

    /// Hỏi về các ý chính trong `open`. `None` khi chưa biết chắc.
    async fn missing(
        &self,
        check: &Check,
        said: &str,
        n: usize,
        open: &[usize],
        seed: u32,
    ) -> Option<Found> {
        if check.points.is_empty() {
            return None;
        }
        let mut found = Found::default();
        if open.is_empty() {
            return Some(found);
        }
        let ideas = numbered('k', open.iter().map(|&i| check.points[i].idea.as_str()));
        let user = fill(prompt::COVERAGE, &[("loi", said), ("y_chinh", &ideas)]);
        let item = object(vec![
            field("covered_by", one_of(ids('h', n, true))),
            field("status", one_of(json!(["co", "thieu", "khong_chac"]))),
        ]);
        let schema = object(per_item('k', 1..=open.len(), &item));
        let req =
            GenRequest::new(Op::CheckCoverage, &check.passages, user, schema, 250).with_seed(seed);
        let v = self.call(req).await.ok()??;
        for (at, &point) in open.iter().enumerate() {
            let k = &v[format!("k{}", at + 1)];
            match (
                k["status"].as_str()?,
                index(k["covered_by"].as_str()?, 'h', n),
            ) {
                ("thieu", None) => found.absent.push(point),
                ("co", Some(claim)) => found.covered.push((point, claim)),
                _ => return None,
            }
        }
        Some(found)
    }
}

#[derive(Default)]
struct Found {
    absent: Vec<usize>,
    covered: Vec<(usize, usize)>,
}

/// `"h3"` thành 2.
fn index(id: &str, prefix: char, count: usize) -> Option<usize> {
    let n: usize = id.strip_prefix(prefix)?.parse().ok()?;
    (1..=count).contains(&n).then(|| n - 1)
}

fn points_request(p: &PassageSet) -> GenRequest {
    let point = object(vec![
        field("source", one_of(ids('s', p.len(), false))),
        field("idea", text(200)),
    ]);
    let list = json!({ "type": "array", "minItems": 1, "maxItems": 4, "items": point });
    GenRequest::new(
        Op::KeyPoints,
        p,
        prompt::KEY_POINTS.trim().to_owned(),
        object(vec![field("points", list)]),
        300,
    )
}

fn read_points(v: &Value, p: &PassageSet) -> Vec<Point> {
    let points = v["points"].as_array().into_iter().flatten();
    points
        .filter_map(|k| {
            Some(Point {
                source: cite(p, k["source"].as_str()?)?,
                idea: k["idea"].as_str()?.to_owned(),
            })
        })
        .collect()
}

fn claim_schema(p: &PassageSet) -> Value {
    object(vec![
        field("source", one_of(ids('s', p.len(), true))),
        field("why", text(160)),
        field(
            "status",
            one_of(json!(["khop", "trai", "khong_co", "khong_chac"])),
        ),
        field("wrong_phrase", text(120)),
    ])
}

/// Prompt luôn có đủ lời người học, vì một câu có thể nhắc lại câu trước; schema chỉ mở các câu cần kiểm.
fn claims_request(
    p: &PassageSet,
    said: &str,
    total: usize,
    wanted: &[usize],
    seed: u32,
) -> GenRequest {
    let mut user = fill(prompt::CHECK, &[("loi", said)]);
    if wanted.len() < total {
        let list: Vec<String> = wanted.iter().map(|i| format!("h{}", i + 1)).collect();
        user += &format!("\nChỉ xét các câu: {}.", list.join(", "));
    }
    let schema = object(per_item(
        'h',
        wanted.iter().map(|i| i + 1),
        &claim_schema(p),
    ));
    GenRequest::new(
        Op::CheckClaims,
        p,
        user,
        schema,
        100 * wanted.len() as u32 + 60,
    )
    .with_seed(seed)
}

fn unsure(span: Range<usize>) -> ClaimResult {
    ClaimResult {
        span,
        label: Label::Unsure,
        source: None,
        why: None,
        wrong: None,
    }
}

/// Đọc và hạ nhãn một câu. Mọi khoảng chữ tính từ đầu câu.
fn read_claim(h: &Value, p: &PassageSet, said: &str) -> ClaimResult {
    let source = h["source"].as_str().and_then(|s| cite(p, s));
    let why = h["why"].as_str().and_then(|w| guided(w, Kind::Remark, p));
    let raw = match h["status"].as_str() {
        Some("khop") => Label::Match,
        Some("trai") => Label::Conflict,
        Some("khong_co") => Label::NotInSource,
        _ => Label::Unsure,
    };
    let label = ground(
        raw,
        source.is_some(),
        why.is_some(),
        verify::shares_topic(said, p),
    );
    let conflict = label == Label::Conflict;
    let whole = 0..said.len();
    let wrong = h["wrong_phrase"]
        .as_str()
        .and_then(|w| verify::find_phrase(said, w))
        .unwrap_or(whole.clone());
    ClaimResult {
        span: whole,
        label,
        source,
        why: why.filter(|_| conflict),
        wrong: conflict.then_some(wrong),
    }
}
