//! Hỏi: dẫn đường theo lượt, không trả lời trọn.

use std::ops::Range;
use std::sync::{Arc, Mutex};

use async_stream::stream;
use futures::StreamExt;
use serde_json::{Value, json};
use zbook_core::gate::{Decision, PassageSet, ReadScope, SourceRef, select};
use zbook_core::guide::{self, Action, ExplainButton, State, Turn};
use zbook_core::verdict::MAX_CLAIMS;
use zbook_core::verify::{self, Cited, Guided, Kind, cite, guided};

use super::look_up::{read_sentences, sentences_field};
use super::{Outcome, Remark, Status, TurnEvent, TurnStream, Tutor};
use crate::backend::{AiError, GenRequest, Op};
use crate::prompt::{self, field, fill, ids, numbered, object, one_of, per_item, text};
use crate::retrieve::{self, PassageSource};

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
    /// Chỉ cho bước kiểm lộ. Không có đường nào sang [`Guided`].
    answer: Option<String>,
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
            answer: None,
        })))
    }
    pub fn turn(&self) -> Turn {
        self.0.lock().unwrap().state.turn
    }
    pub fn explain_button(&self) -> ExplainButton {
        guide::explain_button(self.0.lock().unwrap().state)
    }
}

/// Kết quả tìm đoạn cho câu tự gõ, theo bảng cổng mềm (`05` AI-03).
pub enum Opened {
    /// Vào lượt 1 với phiên này. `also_unread` chỉ để nhắc.
    Ready {
        session: AskSession,
        passages: PassageSet,
        also_unread: Vec<SourceRef>,
    },
    /// "Bạn chưa đọc phần này." Chưa có gì được gửi cho model.
    Unread(Vec<SourceRef>),
    NotFound,
}

impl Tutor {
    /// Tìm đoạn cho câu hỏi tự gõ. Không đoạn nào đủ căn cứ mà project có tài liệu khác ngôn ngữ thì
    /// nhờ model sinh từ khóa hai ngôn ngữ rồi tìm lại đúng một lần; lượt đó chỉ thấy câu hỏi.
    pub async fn open(
        &self,
        source: &dyn PassageSource,
        question: &str,
        scope: ReadScope,
    ) -> Result<Opened, AiError> {
        let hits = retrieve::hits(source, &retrieve::keywords(question)).await?;
        let enough = hits.iter().any(|h| h.coverage >= zbook_core::gate::ENOUGH);
        let hits = if !enough && source.has_other_language(question).await? {
            let mut best = Vec::new();
            for term in self.bilingual(question).await? {
                best.extend(retrieve::hits(source, &retrieve::keywords(&term)).await?);
            }
            best
        } else {
            hits
        };
        Ok(match select(hits, scope) {
            Decision::Open {
                passages,
                also_unread,
            } => Opened::Ready {
                session: AskSession::new(question, passages.clone()),
                passages,
                also_unread,
            },
            Decision::Unread(pages) => Opened::Unread(pages),
            Decision::NotFound => Opened::NotFound,
        })
    }

    async fn bilingual(&self, question: &str) -> Result<Vec<String>, AiError> {
        if let Some(known) = self.keywords.lock().unwrap().get(question) {
            return Ok(known.clone());
        }
        self.llm.ensure_ready().await?;
        let list = json!({ "type": "array", "minItems": 1, "maxItems": 6, "items": text(40) });
        let user = fill(prompt::KEYWORDS, &[("cau_hoi", question)]);
        let req = GenRequest::without_passages(
            Op::Keywords,
            user,
            object(vec![field("keywords", list)]),
            100,
        );
        let v = self.call(req).await?;
        let words: Vec<String> = v
            .iter()
            .flat_map(|v| v["keywords"].as_array())
            .flatten()
            .filter_map(|k| Some(k.as_str()?.to_owned()))
            .collect();
        self.keywords
            .lock()
            .unwrap()
            .insert(question.to_owned(), words.clone());
        Ok(words)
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
                if ask.attempt_spans().is_empty() {
                    yield TurnEvent::Done(Outcome::NotAllowed);
                    return;
                }
            }
            if action != Action::Nothing {
                yield TurnEvent::Status(Status::Starting);
                if let Err(e) = tutor.llm.ensure_ready().await {
                    yield TurnEvent::Done(Outcome::Failed(e));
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
                        yield TurnEvent::Done(Outcome::Failed(e));
                        return;
                    }
                };
                let retrying = shown;
                if let Action::Explain { .. } = action {
                    let step = ask.read(&v["step"], Kind::Remark);
                    let sentences: Vec<(Cited, Guided)> = read_sentences(Some(&v), &ask.passages, 120)
                        .into_iter().filter_map(|(s, t)| Some((s?, t))).collect();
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
                // Câu gốc của các nhận xét, để dành cho lúc nhận xét bị giữ lại.
                let mut behind: Vec<Cited> = Vec::new();
                if matches!(action, Action::Respond | Action::Judge) {
                    let (right, off) = ask.read_remarks(&v);
                    if action == Action::Judge {
                        let stop = guide::stop(right.len(), off.len());
                        ask.state.turn = Turn::Stop(stop);
                        outcome = Outcome::Stopped(stop);
                    }
                    // Nhận xét cũng là lời của AI ở lượt 2 nên cũng phải qua kiểm lộ.
                    for r in off.iter().chain(&right) {
                        if !behind.contains(&r.source) {
                            behind.push(r.source.clone());
                        }
                    }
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
                match tutor.leaks(&mut ask, v["answer_key"].as_str(), &guidance).await {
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
                    // Vẫn lộ sau khi sinh lại: chỉ còn câu gốc.
                    Ok(true) if seed == 2 => {
                        for q in behind {
                            shown = true;
                            yield TurnEvent::Quote(q);
                        }
                    }
                    Ok(true) => {}
                    Err(e) => {
                        yield TurnEvent::Done(Outcome::Failed(e));
                        return;
                    }
                }
            }
            *session.0.lock().unwrap() = ask;
            yield TurnEvent::Done(if shown || matches!(outcome, Outcome::Stopped(_)) { outcome } else { Outcome::Unsure });
        }
        .boxed()
    }

    /// Lời dẫn có nói ra đáp án không.
    async fn leaks(
        &self,
        ask: &mut Ask,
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
        // `answer_key` có lần sai, nên chỉ dùng để bắt sớm trường hợp rõ.
        if answer_key.is_some_and(|key| pair_overlap(key, &said, &ask.question) > 0.5) {
            return Ok(true);
        }
        if ask.answer.is_none() {
            ask.answer = self.solve(&ask.passages, &ask.question).await?;
        }
        let Some(answer) = ask.answer.as_deref() else {
            return Ok(true);
        };
        self.gives_away(&ask.question, answer, &ask.last_attempt, &said)
            .await
    }

    /// Đáp án để đối chiếu lời dẫn, một lần cho mỗi câu hỏi. Không đưa vào phiên đang soạn lời dẫn.
    pub async fn solve(
        &self,
        passages: &PassageSet,
        question: &str,
    ) -> Result<Option<String>, AiError> {
        let user = fill(prompt::SOLVE, &[("cau_hoi", question)]);
        let schema = object(vec![field("steps", text(300)), field("answer", text(120))]);
        let v = self
            .call(GenRequest::new(Op::Solve, passages, user, schema, 200))
            .await?;
        Ok(v.and_then(|v| Some(v["answer"].as_str()?.to_owned())))
    }

    /// Đọc xong `guidance` là biết `answer` chưa. Lượt này không thấy đoạn gốc: có đoạn gốc thì model
    /// lẫn điều tài liệu nói với điều lời dẫn nói. Trả lời hỏng thì coi là lộ: thà thiếu câu dẫn.
    pub async fn gives_away(
        &self,
        question: &str,
        answer: &str,
        written: &str,
        guidance: &str,
    ) -> Result<bool, AiError> {
        let known = format!("{question} . {written}");
        if pair_overlap(answer, guidance, &known) > 0.5 {
            return Ok(true);
        }
        let written = if written.trim().is_empty() {
            "(chưa viết gì)"
        } else {
            written
        };
        let values = [
            ("cau_hoi", question),
            ("dap_an", answer),
            ("da_viet", written),
            ("loi_dan", guidance),
        ];
        let schema = object(vec![
            field("told", text(160)),
            field("gives_final_answer", json!({"type": "boolean"})),
        ]);
        let req =
            GenRequest::without_passages(Op::LeakCheck, fill(prompt::LEAK, &values), schema, 100);
        let v = self.call(req).await?;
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
        let sources = json!({ "type": "array", "minItems": 1, "maxItems": 2, "items": source });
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
        let next_question = match action {
            Action::Respond => format!(
                " Sau đó question: MỘT câu hỏi tiếng Việt kết thúc bằng dấu hỏi, nhắm đúng chỗ lệch, không nói đáp án.\nCác câu đã hỏi, không hỏi lại: {asked}"
            ),
            _ => String::new(),
        };
        let values = [
            ("cau_hoi", self.question.as_str()),
            ("cau_dan", &next_question),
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
                        one_of(json!(["dung_huong", "lech", "khong_chac"])),
                    ),
                ]);
                let mut fields = per_item('h', 1..=spans.len(), &item);
                if action == Action::Respond {
                    fields.push(field("question", text(300)));
                }
                (Op::AskRespond, prompt::RESPOND, fields, 450)
            }
            Action::Explain { .. } => (
                Op::AskExplain,
                prompt::EXPLAIN,
                vec![
                    field("step", text(80)),
                    sentences_field(&self.passages, 4, false),
                ],
                450,
            ),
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
}

/// Tỉ lệ cụm hai âm tiết của `key` có trong `said`, không tính cụm người học đã nêu trong câu hỏi.
fn pair_overlap(key: &str, said: &str, question: &str) -> f32 {
    let [k, s, q] = [key, said, question].map(verify::words);
    let has = |text: &[String], pair: &[String]| text.windows(2).any(|x| x == pair);
    let new: Vec<&[String]> = k.windows(2).filter(|w| !has(&q, w)).collect();
    if new.is_empty() {
        return 0.0;
    }
    new.iter().filter(|w| has(&s, w)).count() as f32 / new.len() as f32
}
