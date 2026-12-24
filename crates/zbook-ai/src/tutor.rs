//! Hai thao tác trọng tâm: Hỏi (chỉ dẫn đường) và Kiểm tra ý hiểu.
//!
//! Model gắn nhãn và trỏ số câu; lượt, căn cứ và kết luận do `zbook_core` quyết định.

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::{Arc, Mutex};

use async_stream::stream;
use futures::StreamExt;
use futures::stream::BoxStream;
use serde_json::Value;
use zbook_core::gate::PassageSet;
use zbook_core::guide::{self, Action, ExplainButton, State, Stop, Turn};
use zbook_core::verdict::{Coverage, Headline, Label, MAX_CLAIMS, agree, ground, headline};
use zbook_core::verify::{self, Cited, Guided, Kind, cite, guided};

use crate::backend::{AiError, Chunk, GenRequest, LlmBackend, Op};
use crate::prompt::{self, field, fill, ids, numbered, object, one_of, per_item, text};

pub type TurnStream = BoxStream<'static, TurnEvent>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Starting,
    FindingSource,
    CheckingHint,
    KeyPoints,
    Comparing,
    Coverage,
    SecondCheck,
}

/// Một câu của người học, đã qua bước hạ nhãn.
#[derive(Clone, Debug, PartialEq)]
pub struct ClaimResult {
    /// Khoảng byte trong lời người học.
    pub span: Range<usize>,
    pub label: Label,
    pub source: Option<Cited>,
    /// Chỉ có ở "Chưa khớp".
    pub why: Option<Guided>,
    /// Phần gạch chân, nằm trong `span`. Chỉ có ở "Chưa khớp".
    pub wrong: Option<Range<usize>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Remark {
    pub span: Range<usize>,
    pub source: Cited,
    pub why: Guided,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TurnEvent {
    Status(Status),
    Quote(Cited),
    OnTrack(Remark),
    OffTrack(Remark),
    Hint(Guided),
    Question(Guided),
    Step(Guided),
    Sentence {
        source: Cited,
        text: Guided,
    },
    Claim(ClaimResult),
    /// Câu gốc chứa ý chính chưa được nhắc tới. Chỉ vị trí, không viết hộ.
    Missing(Vec<Cited>),
    Headline(Headline),
    Done(Outcome),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Answered,
    /// Lần thử cuối của Hỏi đã được đối chiếu.
    Stopped(Stop),
    /// Lời gần như chép nguyên văn, chưa gọi model: "Thử nói bằng lời của bạn".
    Copied,
    /// Không có gì qua được kiểm: hiện đoạn liên quan để tự đọc.
    Unsure,
    /// Nút không có ở trạng thái này.
    NotAllowed,
    Failed(String),
}

#[derive(Clone, Debug)]
pub enum AskEvent {
    Start,
    Guess(String),
    Attempt(String),
    MoreHint,
    ExplainStep,
    NextStep,
    Retry,
}

/// Một câu hỏi. Đoạn trích giữ nguyên qua các lượt, nên trang chưa đọc chỉ mở cho đúng câu này.
#[derive(Clone)]
pub struct AskSession(Arc<Mutex<Ask>>);

#[derive(Clone)]
struct Ask {
    question: String,
    passages: PassageSet,
    state: State,
    asked: Vec<String>,
    explained: Vec<String>,
    last_attempt: String,
}

impl AskSession {
    pub fn new(question: impl Into<String>, passages: PassageSet) -> Self {
        Self(Arc::new(Mutex::new(Ask {
            question: question.into(),
            passages,
            state: State::default(),
            asked: Vec::new(),
            explained: Vec::new(),
            last_attempt: String::new(),
        })))
    }
    pub fn turn(&self) -> Turn {
        self.0.lock().unwrap().state.turn
    }
    pub fn explain_button(&self) -> ExplainButton {
        guide::explain_button(self.0.lock().unwrap().state)
    }
}

#[derive(Clone)]
pub struct Tutor {
    llm: Arc<dyn LlmBackend>,
}

impl Tutor {
    pub fn new(llm: Arc<dyn LlmBackend>) -> Self {
        Self { llm }
    }

    /// Một lượt gọi, thử lại một lần với seed khác. `Ok(None)`: model trả lời hỏng cả hai lần.
    async fn call(&self, req: GenRequest) -> Result<Option<Value>, AiError> {
        let seed = req.seed();
        for seed in [seed, seed + 100] {
            match self.once(req.clone().with_seed(seed)).await {
                Ok(raw) => {
                    if let Ok(v @ Value::Object(_)) = serde_json::from_str(&raw) {
                        return Ok(Some(v));
                    }
                }
                Err(AiError::Transport(_)) if seed < 100 => {}
                Err(e) => return Err(e),
            }
        }
        Ok(None)
    }

    async fn once(&self, req: GenRequest) -> Result<String, AiError> {
        let mut chunks = self.llm.generate(req).await?;
        let mut raw = String::new();
        while let Some(chunk) = chunks.next().await {
            if let Chunk::Text(t) = chunk? {
                raw.push_str(t.as_raw());
            }
        }
        Ok(raw)
    }

    /// Kiểm tra ý hiểu. `even_if_copied`: người học bấm "Vẫn kiểm tra".
    pub fn check(&self, passages: PassageSet, learner: String, even_if_copied: bool) -> TurnStream {
        let tutor = self.clone();
        stream! {
            let source: String = passages.passages().iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join("\n");
            if !even_if_copied && verify::overlap(&learner, &source) > verify::COPIED {
                yield TurnEvent::Done(Outcome::Copied);
                return;
            }
            let spans = verify::split_sentences(&learner);
            if spans.is_empty() || passages.is_empty() {
                yield TurnEvent::Done(Outcome::Unsure);
                return;
            }
            let kept = &spans[..spans.len().min(MAX_CLAIMS)];
            let said = numbered('h', kept.iter().map(|r| &learner[r.clone()]));
            yield TurnEvent::Status(Status::Starting);
            if let Err(e) = tutor.llm.ensure_ready().await {
                yield TurnEvent::Done(Outcome::Failed(e.to_string()));
                return;
            }

            yield TurnEvent::Status(Status::KeyPoints);
            // Không có ý chính thì vẫn kiểm được từng câu, chỉ không biết còn thiếu gì.
            let points = tutor.call(key_points(&passages)).await.ok().flatten().map(|v| read_points(&v, &passages)).unwrap_or_default();

            yield TurnEvent::Status(Status::Comparing);
            let first = match tutor.call(claims_request(&passages, &said, kept.len(), 1)).await {
                Ok(v) => read_claims(v.as_ref(), &passages, &learner, kept),
                Err(e) => {
                    yield TurnEvent::Done(Outcome::Failed(e.to_string()));
                    return;
                }
            };
            for c in first.iter().filter(|c| c.label == Label::Conflict) {
                yield TurnEvent::Claim(c.clone());
            }

            yield TurnEvent::Status(Status::Coverage);
            let mut missing = tutor.missing(&passages, &said, kept.len(), &points, 1).await;

            let mut claims = first;
            let mut agreed = false;
            let all_match = claims.iter().all(|c| c.label == Label::Match) && spans.len() == kept.len();
            if all_match && missing.as_ref().is_some_and(BTreeSet::is_empty) {
                yield TurnEvent::Status(Status::SecondCheck);
                let again = tutor.call(claims_request(&passages, &said, kept.len(), 2)).await.ok().flatten();
                let again = read_claims(again.as_ref(), &passages, &learner, kept);
                agreed = again.iter().all(|c| c.label == Label::Match);
                for (c, b) in claims.iter_mut().zip(&again) {
                    c.label = agree(c.label, b.label);
                }
                if missing != tutor.missing(&passages, &said, kept.len(), &points, 2).await {
                    missing = None;
                }
            }
            claims.extend(spans[kept.len()..].iter().map(|r| unsure(r.clone())));
            for c in claims.iter().filter(|c| c.label != Label::Conflict) {
                yield TurnEvent::Claim(c.clone());
            }
            let coverage = match &missing {
                Some(m) => Coverage::Known(m.len()),
                None => Coverage::Unknown,
            };
            let absent: Vec<Cited> = missing.iter().flatten().map(|&i| points[i].0.clone()).collect();
            if !absent.is_empty() {
                yield TurnEvent::Missing(absent);
            }
            let labels: Vec<Label> = claims.iter().map(|c| c.label).collect();
            yield TurnEvent::Headline(headline(&labels, coverage, agreed));
            yield TurnEvent::Done(Outcome::Answered);
        }
        .boxed()
    }

    /// Các ý chính chưa được nhắc tới, hoặc `None` khi chưa biết chắc.
    async fn missing(
        &self,
        p: &PassageSet,
        said: &str,
        n: usize,
        points: &[(Cited, String)],
        seed: u32,
    ) -> Option<BTreeSet<usize>> {
        if points.is_empty() {
            return None;
        }
        let ideas = numbered('k', points.iter().map(|(_, idea)| idea.as_str()));
        let user = fill(prompt::COVERAGE, &[("loi", said), ("y_chinh", &ideas)]);
        let item = object(vec![
            field("covered_by", one_of(ids('h', n, true))),
            field(
                "status",
                one_of(serde_json::json!(["co", "thieu", "khong_chac"])),
            ),
        ]);
        let schema = object(per_item('k', points.len(), &item));
        let req = GenRequest::new(Op::CheckCoverage, p, user, schema, 250).with_seed(seed);
        let v = self.call(req).await.ok()??;
        let mut out = BTreeSet::new();
        for i in 0..points.len() {
            let k = &v[format!("k{}", i + 1)];
            match (k["status"].as_str()?, k["covered_by"].as_str()?) {
                ("thieu", "none") => _ = out.insert(i),
                ("co", by) if by != "none" => {}
                _ => return None,
            }
        }
        Some(out)
    }

    /// Hỏi. Lượt chỉ được ghi lại khi chạy xong: hủy giữa chừng thì phiên giữ nguyên trạng thái cũ.
    pub fn ask(&self, session: &AskSession, event: AskEvent) -> TurnStream {
        let (tutor, session) = (self.clone(), session.clone());
        stream! {
            let mut ask = session.0.lock().unwrap().clone();
            let (kind, attempt) = match event {
                AskEvent::Start => (guide::Event::Start, None),
                AskEvent::Guess(t) => (guide::Event::Guess, Some(t)),
                AskEvent::Attempt(t) => (guide::Event::Attempt, Some(t)),
                AskEvent::MoreHint => (guide::Event::MoreHint, None),
                AskEvent::ExplainStep => (guide::Event::ExplainStep, None),
                AskEvent::NextStep => (guide::Event::NextStep, None),
                AskEvent::Retry => (guide::Event::Retry, None),
            };
            let Some((state, action)) = guide::next(ask.state, kind) else {
                yield TurnEvent::Done(Outcome::NotAllowed);
                return;
            };
            ask.state = state;
            if let Some(t) = attempt {
                ask.last_attempt = t;
            }
            if action != Action::Nothing {
                yield TurnEvent::Status(Status::Starting);
                if let Err(e) = tutor.llm.ensure_ready().await {
                    yield TurnEvent::Done(Outcome::Failed(e.to_string()));
                    return;
                }
                yield TurnEvent::Status(Status::FindingSource);
            }
            let mut shown = false;
            let mut outcome = Outcome::Answered;
            // Lần hai chỉ chạy khi lời dẫn lộ đáp án, lặp câu cũ hoặc không qua kiểm.
            for seed in 1..=2 {
                if action == Action::Nothing {
                    shown = true;
                    break;
                }
                let v = match tutor.call(ask.request(action).with_seed(seed)).await {
                    Ok(Some(v)) => v,
                    Ok(None) => break,
                    Err(e) => {
                        yield TurnEvent::Done(Outcome::Failed(e.to_string()));
                        return;
                    }
                };
                let retrying = shown;
                if let Action::Explain { .. } = action {
                    let (step, sentences) = ask.read_explanation(&v);
                    if let (Some(step), false) = (step, sentences.is_empty()) {
                        ask.explained.push(step.text().to_owned());
                        yield TurnEvent::Step(step);
                        for (source, text) in sentences {
                            yield TurnEvent::Sentence { source, text };
                        }
                        shown = true;
                        break;
                    }
                    continue;
                }
                let mut guidance = Vec::new();
                if matches!(action, Action::Respond | Action::Judge) {
                    let (right, off) = ask.read_remarks(&v);
                    if action == Action::Judge {
                        let stop = guide::stop(right.len(), off.len());
                        ask.state.turn = Turn::Stop(stop);
                        outcome = Outcome::Stopped(stop);
                    }
                    // Nhận xét cũng là lời của AI ở lượt 2 nên cũng phải qua kiểm lộ.
                    guidance.extend(right.into_iter().map(TurnEvent::OnTrack));
                    guidance.extend(off.into_iter().map(TurnEvent::OffTrack));
                } else {
                    let quotes: Vec<Cited> = v["sources"].as_array().into_iter().flatten()
                        .filter_map(|s| cite(&ask.passages, s.as_str()?)).take(2).collect();
                    if quotes.is_empty() {
                        continue;
                    }
                    if !retrying {
                        for q in quotes {
                            yield TurnEvent::Quote(q);
                        }
                    }
                    shown = true;
                    guidance.extend(ask.read(&v["hint"], Kind::Remark).map(TurnEvent::Hint));
                }
                if action != Action::Judge {
                    let question = ask.read(&v["question"], Kind::Question);
                    let fresh = question.filter(|q| !ask.asked.iter().any(|a| verify::similarity(a, q.text()) >= verify::REPEATED));
                    match fresh {
                        Some(q) => guidance.push(TurnEvent::Question(q)),
                        None if seed == 1 => continue,
                        None => {}
                    }
                }
                if guidance.is_empty() {
                    if action == Action::Judge { shown = true; break; }
                    continue;
                }
                yield TurnEvent::Status(Status::CheckingHint);
                match tutor.leaks(&ask, v["answer_key"].as_str(), &guidance).await {
                    Ok(false) => {
                        for g in guidance {
                            if let TurnEvent::Question(q) = &g {
                                ask.asked.push(q.text().to_owned());
                            }
                            yield g;
                        }
                        shown = true;
                        break;
                    }
                    Ok(true) => {}
                    Err(e) => {
                        yield TurnEvent::Done(Outcome::Failed(e.to_string()));
                        return;
                    }
                }
            }
            *session.0.lock().unwrap() = ask;
            yield TurnEvent::Done(if shown || matches!(outcome, Outcome::Stopped(_)) { outcome } else { Outcome::Unsure });
        }
        .boxed()
    }

    /// Lời dẫn có nói ra đáp án không. Lượt kiểm trả lời hỏng thì coi là có: thà thiếu câu dẫn.
    async fn leaks(
        &self,
        ask: &Ask,
        answer_key: Option<&str>,
        guidance: &[TurnEvent],
    ) -> Result<bool, AiError> {
        let said: Vec<&str> = guidance
            .iter()
            .filter_map(|g| match g {
                TurnEvent::Hint(t) | TurnEvent::Question(t) => Some(t.text()),
                TurnEvent::OnTrack(r) | TurnEvent::OffTrack(r) => Some(r.why.text()),
                _ => None,
            })
            .collect();
        let said = said.join(" ");
        if answer_key.is_some_and(|key| pair_overlap(key, &said) > 0.5) {
            return Ok(true);
        }
        let user = fill(
            prompt::LEAK,
            &[("cau_hoi", &ask.question), ("loi_dan", &said)],
        );
        let schema = object(vec![
            field("reason", text(160)),
            field("gives_final_answer", serde_json::json!({"type": "boolean"})),
        ]);
        let v = self
            .call(GenRequest::new(
                Op::LeakCheck,
                &ask.passages,
                user,
                schema,
                80,
            ))
            .await?;
        Ok(v.and_then(|v| v["gives_final_answer"].as_bool())
            .unwrap_or(true))
    }
}

impl Ask {
    fn read(&self, v: &Value, kind: Kind) -> Option<Guided> {
        guided(v.as_str()?, kind, &self.passages)
    }

    fn request(&self, action: Action) -> GenRequest {
        let source = one_of(ids('s', self.passages.len(), false));
        let sources =
            serde_json::json!({ "type": "array", "minItems": 1, "maxItems": 2, "items": source });
        let join = |l: &[String]| {
            if l.is_empty() {
                "chưa có".to_owned()
            } else {
                l.join(" | ")
            }
        };
        let (asked, explained) = (join(&self.asked), join(&self.explained));
        let spans = self.attempt_spans();
        let said = match action {
            Action::Explain { .. } => self.last_attempt.clone(),
            _ => numbered('h', spans.iter().map(|r| &self.last_attempt[r.clone()])),
        };
        let values = [
            ("cau_hoi", self.question.as_str()),
            ("loi", &said),
            ("da_hoi", &asked),
            ("da_giai", &explained),
        ];
        let (op, template, fields, max) = match action {
            Action::Smaller => (
                Op::AskSmaller,
                prompt::SMALLER,
                vec![
                    field("answer_key", text(200)),
                    field("sources", sources),
                    field("hint", text(240)),
                    field("question", text(300)),
                ],
                300,
            ),
            Action::Respond | Action::Judge => {
                let item = object(vec![
                    field("source", one_of(ids('s', self.passages.len(), true))),
                    field("why", text(160)),
                    field(
                        "status",
                        one_of(serde_json::json!(["dung_huong", "lech", "khong_chac"])),
                    ),
                ]);
                let mut fields = per_item('h', spans.len(), &item);
                if action == Action::Respond {
                    fields.push(field("question", text(300)));
                }
                (Op::AskRespond, prompt::RESPOND, fields, 450)
            }
            Action::Explain { .. } => {
                let sentence = object(vec![field("source", source), field("text", text(240))]);
                let list = serde_json::json!({ "type": "array", "minItems": 1, "maxItems": 4, "items": sentence });
                (
                    Op::AskExplain,
                    prompt::EXPLAIN,
                    vec![field("step", text(80)), field("sentences", list)],
                    450,
                )
            }
            Action::PointAndAsk | Action::Nothing => (
                Op::AskPoint,
                prompt::POINT,
                vec![
                    field("answer_key", text(200)),
                    field("sources", sources),
                    field("question", text(300)),
                ],
                250,
            ),
        };
        GenRequest::new(
            op,
            &self.passages,
            fill(template, &values),
            object(fields),
            max,
        )
    }

    fn attempt_spans(&self) -> Vec<Range<usize>> {
        verify::split_sentences(&self.last_attempt)
            .into_iter()
            .take(MAX_CLAIMS)
            .collect()
    }

    fn read_remarks(&self, v: &Value) -> (Vec<Remark>, Vec<Remark>) {
        let (mut right, mut off) = (Vec::new(), Vec::new());
        for (i, span) in self.attempt_spans().into_iter().enumerate() {
            let h = &v[format!("h{}", i + 1)];
            let (Some(source), Some(why)) = (
                h["source"].as_str().and_then(|s| cite(&self.passages, s)),
                self.read(&h["why"], Kind::Remark),
            ) else {
                continue;
            };
            match h["status"].as_str() {
                Some("dung_huong") => right.push(Remark { span, source, why }),
                Some("lech") => off.push(Remark { span, source, why }),
                _ => {}
            }
        }
        (right, off)
    }

    fn read_explanation(&self, v: &Value) -> (Option<Guided>, Vec<(Cited, Guided)>) {
        let mut left = 120;
        let sentences = v["sentences"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| {
                Some((
                    cite(&self.passages, s["source"].as_str()?)?,
                    self.read(&s["text"], Kind::Remark)?,
                ))
            })
            .take_while(|(_, t)| {
                let n = t.text().split_whitespace().count();
                let fits = n <= left;
                left = left.saturating_sub(n);
                fits
            })
            .collect();
        (self.read(&v["step"], Kind::Remark), sentences)
    }
}

/// Tỉ lệ cụm hai âm tiết của `key` có trong `said`.
fn pair_overlap(key: &str, said: &str) -> f32 {
    let (k, s) = (verify::words(key), verify::words(said));
    let total = k.windows(2).count();
    if total == 0 {
        return 0.0;
    }
    k.windows(2)
        .filter(|w| s.windows(2).any(|x| x == *w))
        .count() as f32
        / total as f32
}

fn key_points(p: &PassageSet) -> GenRequest {
    let point = object(vec![
        field("source", one_of(ids('s', p.len(), false))),
        field("idea", text(200)),
    ]);
    let list = serde_json::json!({ "type": "array", "minItems": 1, "maxItems": 4, "items": point });
    GenRequest::new(
        Op::KeyPoints,
        p,
        prompt::KEY_POINTS.trim().to_owned(),
        object(vec![field("points", list)]),
        300,
    )
}

fn read_points(v: &Value, p: &PassageSet) -> Vec<(Cited, String)> {
    let points = v["points"].as_array().into_iter().flatten();
    points
        .filter_map(|k| {
            Some((
                cite(p, k["source"].as_str()?)?,
                k["idea"].as_str()?.to_owned(),
            ))
        })
        .collect()
}

fn claims_request(p: &PassageSet, said: &str, n: usize, seed: u32) -> GenRequest {
    let item = object(vec![
        field("source", one_of(ids('s', p.len(), true))),
        field("why", text(160)),
        field(
            "status",
            one_of(serde_json::json!([
                "khop",
                "trai",
                "khong_co",
                "khong_chac"
            ])),
        ),
        field("wrong_phrase", text(120)),
    ]);
    let max = 80 * n as u32 + 60;
    GenRequest::new(
        Op::CheckClaims,
        p,
        fill(prompt::CHECK, &[("loi", said)]),
        object(per_item('h', n, &item)),
        max,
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

/// JSON hỏng hoặc thiếu khóa thì câu đó là "Chưa chắc", không bao giờ biến mất.
fn read_claims(
    v: Option<&Value>,
    p: &PassageSet,
    learner: &str,
    spans: &[Range<usize>],
) -> Vec<ClaimResult> {
    spans
        .iter()
        .enumerate()
        .map(|(i, span)| {
            let Some(h) = v.map(|v| &v[format!("h{}", i + 1)]) else {
                return unsure(span.clone());
            };
            let said = &learner[span.clone()];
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
            let wrong = h["wrong_phrase"]
                .as_str()
                .and_then(|w| verify::find_phrase(said, w))
                .map_or(span.clone(), |r| span.start + r.start..span.start + r.end);
            ClaimResult {
                span: span.clone(),
                label,
                source,
                why: why.filter(|_| conflict),
                wrong: conflict.then_some(wrong),
            }
        })
        .collect()
}
