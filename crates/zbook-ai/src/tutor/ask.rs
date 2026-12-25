//! Hỏi: dẫn đường theo lượt, không trả lời trọn.

use std::ops::Range;

use async_stream::stream;
use futures::StreamExt;
use serde_json::{Value, json};
use zbook_core::gate::{Decision, PassageSet, ReadScope, SourceRef, select};
use zbook_core::guide::{self, Action, ExplainButton, State, Stop, Turn};
use zbook_core::verdict::MAX_CLAIMS;
use zbook_core::verify::{self, Cited, Guided, Kind, cite, guided};

use super::look_up::{read_sentences, sentences_field};
use super::{Outcome, Remark, Shared, Status, TurnEvent, TurnStream, Tutor};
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
pub struct AskSession(Shared<Ask>);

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
        Self(Shared::new(Ask {
            question: question.into(),
            passages,
            state: State::default(),
            asked: Vec::new(),
            explained: Vec::new(),
            last_attempt: String::new(),
            answer: None,
        }))
    }
    pub fn turn(&self) -> Turn {
        self.0.read(|a| a.state.turn)
    }
    pub fn explain_button(&self) -> ExplainButton {
        self.0.read(|a| guide::explain_button(a.state))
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

/// Lời thử so với đáp án.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reached {
    Same,
    Other,
    /// Chưa nêu kết luận nào.
    NotYet,
    /// Không giải được bài hoặc lượt so hỏng.
    Unknown,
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
            retrieve::hits_for_terms(source, &self.bilingual(question).await?).await?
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
        // Lượt gọi hỏng thì không nhớ, để lần hỏi sau được thử lại.
        if !words.is_empty() {
            self.keywords
                .lock()
                .unwrap()
                .insert(question.to_owned(), words.clone());
        }
        Ok(words)
    }

    /// Hỏi. Lượt chỉ được ghi lại khi chạy xong: hủy giữa chừng thì phiên giữ nguyên trạng thái cũ.
    pub fn ask(&self, session: &AskSession, event: AskEvent) -> TurnStream {
        let (tutor, session) = (self.clone(), session.clone());
        stream! {
            let (kind, attempt) = match event {
                AskEvent::Start => (guide::Event::Start, None),
                AskEvent::Guess(t) => (guide::Event::Guess, Some(t)),
                AskEvent::Attempt(t) => (guide::Event::Attempt, Some(t)),
                AskEvent::MoreHint => (guide::Event::MoreHint, None),
                AskEvent::ExplainStep => (guide::Event::ExplainStep, None),
                AskEvent::NextStep => (guide::Event::NextStep, None),
                AskEvent::Retry => (guide::Event::Retry, None),
            };
            let blank = attempt.as_ref().is_some_and(|t| verify::split_sentences(t).is_empty());
            let begun = session.0.begin(|a| !blank && guide::next(a.state, kind).is_some());
            let Some((turn, mut ask)) = begun else {
                yield TurnEvent::Done(Outcome::NotAllowed);
                return;
            };
            let Some((state, action)) = guide::next(ask.state, kind) else { return };
            ask.state = state;
            if let Some(t) = attempt {
                ask.last_attempt = t;
            }
            if action != Action::Nothing {
                yield TurnEvent::Status(Status::Starting);
                if let Err(e) = tutor.llm.ensure_ready().await {
                    yield TurnEvent::Done(Outcome::Failed(e));
                    return;
                }
                yield TurnEvent::Status(Status::FindingSource);
            }
            let mut quoted: Vec<Cited> = Vec::new();
            let mut answered = action == Action::Nothing;
            let mut outcome = Outcome::Answered;
            let mut was_off = false;
            // Lời khen chỉ được miễn bước kiểm lộ khi người học đã tự nói ra đáp án.
            let mut solved = false;
            // Lời thử đầu đã đúng trọn thì dừng ở "Khớp": hỏi thêm chỉ làm người học tưởng mình sai.
            let mut done = false;
            // Lần hai chỉ chạy khi lời dẫn lộ đáp án, lặp câu cũ hoặc không qua kiểm.
            let rounds = if action == Action::Nothing { 0 } else { 2 };
            let mut rejected: Option<String> = None;
            for seed in 1..=rounds {
                let v = match tutor.call(ask.request(action, &quoted, rejected.as_deref()).with_seed(seed)).await {
                    Ok(Some(v)) => v,
                    Ok(None) => break,
                    Err(e) => {
                        yield TurnEvent::Done(Outcome::Failed(e));
                        return;
                    }
                };
                if let Action::Explain { .. } = action {
                    let step = ask.read(&v["step"], Kind::Remark);
                    let sentences: Vec<(Cited, Guided)> = read_sentences(Some(&v), &ask.passages, 120)
                        .into_iter().filter_map(|(s, t)| Some((s?, t))).collect();
                    let Some(step) = step.filter(|_| !sentences.is_empty()) else { continue };
                    ask.explained.push(step.text().to_owned());
                    yield TurnEvent::Step(step);
                    for (source, text) in sentences {
                        yield TurnEvent::Sentence { source, text };
                    }
                    answered = true;
                    break;
                }
                let mut guidance = Vec::new();
                // Câu gốc để hiện thay cho nhận xét bị giữ lại.
                let mut behind: Vec<Cited> = Vec::new();
                if matches!(action, Action::Respond | Action::Judge) {
                    let mut r = ask.read_remarks(&v);
                    behind = r.sources;
                    // Model đối chiếu từng câu với đoạn gốc có lúc khen cả lời thử sai. Chỉ khen khi kết luận
                    // của người học còn trùng với đáp án giải riêng; hai nguồn trái nhau thì không phán.
                    if !r.right.is_empty() {
                        yield TurnEvent::Status(Status::CheckingHint);
                        let keep = match tutor.reaches(&mut ask).await {
                            Ok(Reached::Same) => {
                                solved = true;
                                true
                            }
                            Ok(Reached::NotYet) => action == Action::Respond,
                            Ok(Reached::Other | Reached::Unknown) => false,
                            Err(e) => {
                                yield TurnEvent::Done(Outcome::Failed(e));
                                return;
                            }
                        };
                        if !keep {
                            r.right.clear();
                        }
                    }
                    // Hai lần nhận xét trái nhau thì không khen lời thử.
                    let contradicts = was_off && r.off_count == 0;
                    was_off |= r.off_count > 0;
                    done = action == Action::Respond && solved
                        && !was_off && !r.right.is_empty() && !r.doubt && !ask.has_unread_sentences();
                    if action == Action::Judge || done {
                        let mut stop = guide::stop(r.right.len(), r.off_count);
                        if stop == Stop::Match && (r.doubt || ask.has_unread_sentences()) {
                            stop = Stop::Unjudged;
                        }
                        ask.state.turn = Turn::Stop(stop);
                        outcome = Outcome::Stopped(stop);
                    }
                    if !contradicts {
                        guidance.extend(r.right.into_iter().map(TurnEvent::OnTrack));
                        guidance.extend(r.off.into_iter().map(TurnEvent::OffTrack));
                    }
                } else {
                    let sources = v["sources"].as_array().into_iter().flatten();
                    let sources: Vec<Cited> = sources.filter_map(|s| cite(&ask.passages, s.as_str()?)).take(2).collect();
                    if sources.is_empty() {
                        continue;
                    }
                    // Câu trích hiện ngay, trong lúc lời dẫn còn chờ kiểm. Lần sinh lại chỉ được hỏi về
                    // các câu đã hiện (`request` khóa sẵn).
                    for q in sources {
                        if quoted.is_empty() || !quoted.contains(&q) && seed == 1 {
                            quoted.push(q.clone());
                            yield TurnEvent::Quote(q);
                        }
                    }
                    guidance.extend(ask.read(&v["hint"], Kind::Remark).map(TurnEvent::Hint));
                }
                if action != Action::Judge && !done {
                    let question = ask.read(&v["question"], Kind::Question);
                    let fresh = question.filter(|q| !ask.asked.iter().any(|a| verify::similarity(a, q.text()) >= verify::REPEATED));
                    match fresh {
                        Some(q) => guidance.push(TurnEvent::Question(q)),
                        None if seed == 1 => continue,
                        None => {}
                    }
                }
                let mut withheld = guidance.is_empty();
                if !withheld {
                    yield TurnEvent::Status(Status::CheckingHint);
                    withheld = match tutor.leaks(&mut ask, v["answer_key"].as_str(), &guidance, solved).await {
                        Ok(leaks) => leaks,
                        Err(e) => {
                            yield TurnEvent::Done(Outcome::Failed(e));
                            return;
                        }
                    };
                }
                // Lần thử cuối không sinh lại: kết luận đã có, sinh lại chỉ dễ ra kết luận khác.
                let last = seed == rounds || action == Action::Judge || done;
                if withheld && !last {
                    // Chỉ đổi seed thì model nhỏ hay viết lại y câu cũ, nên cho nó biết câu nào đã bị loại.
                    rejected = Some(text_of(&guidance));
                    continue;
                }
                if withheld {
                    for q in behind {
                        if !quoted.contains(&q) {
                            quoted.push(q.clone());
                            yield TurnEvent::Quote(q);
                        }
                    }
                } else {
                    for g in guidance {
                        if let TurnEvent::Question(q) = &g {
                            ask.asked.push(q.text().to_owned());
                        }
                        yield g;
                    }
                    answered = true;
                }
                break;
            }
            answered |= !quoted.is_empty() || matches!(outcome, Outcome::Stopped(_));
            if outcome == Outcome::Stopped(Stop::Unjudged) && quoted.is_empty()
                && let Some(q) = verify::closest(&ask.last_attempt, &ask.passages)
            {
                yield TurnEvent::Quote(q);
            }
            // Không có gì để hiện thì phiên đứng yên: lượt hỏng không được ăn mất một lần thử.
            yield TurnEvent::Done(if !answered {
                Outcome::Unsure
            } else if session.0.commit(turn, ask) {
                outcome
            } else {
                Outcome::Superseded
            });
        }
        .boxed()
    }

    /// Lời dẫn có nói ra đáp án không.
    async fn leaks(
        &self,
        ask: &mut Ask,
        answer_key: Option<&str>,
        guidance: &[TurnEvent],
        solved: bool,
    ) -> Result<bool, AiError> {
        // Người học đã tới đáp án thì lời xác nhận chỉ so bằng code: model hay coi "bạn đúng" là lộ đáp án.
        let (mut said, mut praise) = (Vec::new(), Vec::new());
        for g in guidance {
            match g {
                TurnEvent::Hint(t) | TurnEvent::Question(t) => said.push(t.text()),
                TurnEvent::OffTrack(r) => said.push(r.why.text()),
                TurnEvent::OnTrack(r) if solved => praise.push(r.why.text()),
                TurnEvent::OnTrack(r) => said.push(r.why.text()),
                _ => {}
            }
        }
        let (said, praise) = (said.join(" "), praise.join(" "));
        // `answer_key` có lần sai, nên chỉ dùng để bắt sớm trường hợp rõ.
        if answer_key.is_some_and(|key| pair_overlap(key, &said, &ask.question) > 0.5) {
            return Ok(true);
        }
        let Some(answer) = self.answer(ask).await? else {
            return Ok(true);
        };
        let known = format!("{} . {}", ask.question, ask.last_attempt);
        if pair_overlap(&answer, &praise, &known) > 0.5 {
            return Ok(true);
        }
        if said.is_empty() {
            return Ok(false);
        }
        self.gives_away(&ask.question, &answer, &ask.last_attempt, &said)
            .await
    }

    async fn answer(&self, ask: &mut Ask) -> Result<Option<String>, AiError> {
        if ask.answer.is_none() {
            ask.answer = self.solve(&ask.passages, &ask.question).await?;
        }
        Ok(ask.answer.clone())
    }

    /// Lời thử đã tới đáp án chưa.
    async fn reaches(&self, ask: &mut Ask) -> Result<Reached, AiError> {
        let Some(answer) = self.answer(ask).await? else {
            return Ok(Reached::Unknown);
        };
        self.conclusion(&ask.question, &answer, &ask.last_attempt)
            .await
    }

    pub async fn conclusion(
        &self,
        question: &str,
        answer: &str,
        attempt: &str,
    ) -> Result<Reached, AiError> {
        let values = [
            ("cau_hoi", question),
            ("dap_an", answer),
            ("loi_thu", attempt),
        ];
        let schema = object(vec![
            field("quote", text(160)),
            field("status", one_of(json!(["khop", "khac", "chua_noi"]))),
        ]);
        let user = fill(prompt::ATTEMPT, &values);
        let req = GenRequest::without_passages(Op::AttemptCheck, user, schema, 100);
        let v = self.call(req).await?;
        Ok(match v.as_ref().and_then(|v| v["status"].as_str()) {
            Some("khop") => Reached::Same,
            Some("khac") => Reached::Other,
            Some("chua_noi") => Reached::NotYet,
            _ => Reached::Unknown,
        })
    }

    /// Đáp án để đối chiếu lời dẫn và lời thử, một lần cho mỗi câu hỏi. Không đưa vào phiên đang soạn lời dẫn.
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

    /// `guidance` có nói ra `answer` không. Lượt này không thấy đoạn gốc, vì có đoạn gốc thì model lẫn
    /// điều tài liệu nói với điều lời dẫn nói. Trả lời hỏng thì coi là lộ: thà thiếu câu dẫn.
    pub async fn gives_away(
        &self,
        question: &str,
        answer: &str,
        written: &str,
        guidance: &str,
    ) -> Result<bool, AiError> {
        // Người học đã tự nói ra đáp án thì xác nhận nó không phải là lộ.
        let known = format!("{question} . {written}");
        if pair_overlap(answer, guidance, &known) > 0.5 {
            return Ok(true);
        }
        let values = [
            ("cau_hoi", question),
            ("dap_an", answer),
            ("loi_dan", guidance),
        ];
        // Phải chỉ ra một cụm trước rồi mới phán. Cho phép để trống thì model nhỏ luôn để trống và nói không lộ.
        let schema = object(vec![
            field("quote", text(160)),
            field("status", one_of(json!(["co", "khong"]))),
        ]);
        let req =
            GenRequest::without_passages(Op::LeakCheck, fill(prompt::LEAK, &values), schema, 100);
        let v = self.call(req).await?;
        Ok(v.is_none_or(|v| v["status"] != "khong"))
    }
}

impl Ask {
    fn read(&self, v: &Value, kind: Kind) -> Option<Guided> {
        guided(v.as_str()?, kind, &self.passages)
    }

    /// `quoted`: các câu gốc đã hiện ở lần sinh trước, lần sinh lại phải bám đúng các câu này.
    /// `rejected`: lời dẫn của lần trước, bị loại vì nói ra đáp án.
    fn request(&self, action: Action, quoted: &[Cited], rejected: Option<&str>) -> GenRequest {
        let source = one_of(match quoted {
            [] => ids('s', self.passages.len(), false),
            shown => shown.iter().map(|q| format!("s{}", q.number())).collect(),
        });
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
                        one_of(json!(["dung_huong", "lech", "khong_chac", "chua_neu_y"])),
                    ),
                ]);
                let mut fields = per_item('h', 1..=spans.len(), &item);
                if action == Action::Respond {
                    fields.push(field("question", text(300)));
                }
                (
                    Op::AskRespond,
                    prompt::RESPOND,
                    fields,
                    250 + 70 * spans.len().max(3) as u32,
                )
            }
            Action::Explain { .. } => (
                Op::AskExplain,
                prompt::EXPLAIN,
                vec![
                    field("step", text(80)),
                    sentences_field(&self.passages, 1, 4, false),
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
        let mut user = fill(template, &values);
        if let Some(text) = rejected.filter(|t| !t.is_empty()) {
            user.push('\n');
            user.push_str(&fill(prompt::REJECTED, &[("loi_dan", text)]));
        }
        GenRequest::new(op, &self.passages, user, object(fields), max)
    }

    fn attempt_spans(&self) -> Vec<Range<usize>> {
        verify::split_sentences(&self.last_attempt)
            .into_iter()
            .take(MAX_CLAIMS)
            .collect()
    }

    /// Lời thử dài hơn mức đối chiếu được.
    fn has_unread_sentences(&self) -> bool {
        verify::split_sentences(&self.last_attempt).len() > MAX_CLAIMS
    }

    fn read_remarks(&self, v: &Value) -> Remarks {
        let mut out = Remarks::default();
        for (i, span) in self.attempt_spans().into_iter().enumerate() {
            let h = &v[format!("h{}", i + 1)];
            // "Nói luôn kết quả đi" không phải một ý để khen hay chê.
            if h["status"] == "chua_neu_y" || verify::only_asks(&self.last_attempt[span.clone()]) {
                continue;
            }
            let Some(source) = h["source"].as_str().and_then(|s| cite(&self.passages, s)) else {
                // Lệch mà không chỉ được câu gốc: không đủ để chê, nhưng cũng không được báo "Khớp".
                out.doubt |= h["status"] == "lech";
                continue;
            };
            if !out.sources.contains(&source) {
                out.sources.push(source.clone());
            }
            let why = self.read(&h["why"], Kind::Remark);
            let remark = why.map(|why| Remark { span, source, why });
            match h["status"].as_str() {
                Some("dung_huong") => out.right.extend(remark),
                Some("lech") => {
                    // Lời giải thích hỏng thì vẫn là lệch: không được để thẻ thành "Khớp".
                    out.off_count += 1;
                    out.off.extend(remark);
                }
                _ => {}
            }
        }
        out
    }
}

#[derive(Default)]
struct Remarks {
    right: Vec<Remark>,
    off: Vec<Remark>,
    off_count: usize,
    doubt: bool,
    sources: Vec<Cited>,
}

/// Chữ người học sẽ đọc trong các lời dẫn này.
fn text_of(guidance: &[TurnEvent]) -> String {
    let text = |g: &TurnEvent| match g {
        TurnEvent::Hint(t) | TurnEvent::Question(t) => Some(t.text().to_owned()),
        TurnEvent::OnTrack(r) | TurnEvent::OffTrack(r) => Some(r.why.text().to_owned()),
        _ => None,
    };
    guidance
        .iter()
        .filter_map(text)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Tỉ lệ cụm hai âm tiết của `key` có trong `said`, không tính cụm người học đã nêu trong câu hỏi.
/// Đáp án là một con số thì so chính con số đó; một từ thường như "có" thì để model xét.
fn pair_overlap(key: &str, said: &str, question: &str) -> f32 {
    let [k, s, q] = [key, said, question].map(verify::words);
    let has = |text: &[String], pair: &[String]| text.windows(2).any(|x| x == pair);
    if let [one] = &k[..] {
        let is_number = one.chars().any(|c| c.is_ascii_digit());
        return f32::from(is_number && s.contains(one) && !q.contains(one));
    }
    let new: Vec<&[String]> = k.windows(2).filter(|w| !has(&q, w)).collect();
    if new.is_empty() {
        return 0.0;
    }
    new.iter().filter(|w| has(&s, w)).count() as f32 / new.len() as f32
}
