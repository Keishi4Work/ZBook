//! Giải nghĩa và Tóm tắt: trả lời thẳng, mỗi câu trỏ tới một câu gốc.

use async_stream::stream;
use futures::StreamExt;
use serde_json::{Value, json};
use zbook_core::gate::{Decision, Passage, PassageSet, ReadScope, SourceRef, for_summary};
use zbook_core::verify::{Cited, Guided, Kind, cite, guided, words};

use super::{GeneralKnowledge, Outcome, Status, TurnEvent, TurnStream, Tutor};
use crate::backend::{GenRequest, Op};
use crate::prompt::{self, field, fill, ids, object, one_of, text};

#[derive(Clone, Debug, PartialEq)]
pub struct OutlineItem {
    pub title: String,
    pub source: SourceRef,
}

/// Phần được xin tóm tắt. `outline` rỗng thì dàn ý lấy dòng đầu mỗi trang.
#[derive(Clone, Debug)]
pub struct SummaryTarget {
    pub outline: Vec<OutlineItem>,
    pub pages: Vec<Passage>,
}

/// "Tóm tắt giúp tôi" nhận ra bằng mẫu chữ, không gọi model.
pub fn asks_for_summary(question: &str) -> bool {
    let q = words(question).join(" ");
    let q = format!(" {q} ");
    [
        " tom tat ",
        " summarize ",
        " summarise ",
        " summary ",
        " tom luoc ",
    ]
    .iter()
    .any(|m| q.contains(m))
}

impl Tutor {
    /// Giải nghĩa thuật ngữ hoặc kí hiệu đang bôi đen, 1 đến 3 câu theo ngữ cảnh.
    pub fn define(&self, passages: PassageSet, term: String) -> TurnStream {
        let tutor = self.clone();
        stream! {
            if passages.is_empty() || term.trim().is_empty() {
                yield TurnEvent::Done(Outcome::NotAllowed);
                return;
            }
            yield TurnEvent::Status(Status::Starting);
            if let Err(e) = tutor.llm.ensure_ready().await {
                yield TurnEvent::Done(Outcome::Failed(e));
                return;
            }
            let user = fill(prompt::DEFINE, &[("tu", &term)]);
            let req = GenRequest::new(Op::Define, &passages, user, sentences_schema(&passages, 3, true), 250);
            match tutor.call(req).await {
                Err(e) => yield TurnEvent::Done(Outcome::Failed(e)),
                Ok(v) => {
                    let mut any = false;
                    for (source, text) in read_sentences(v.as_ref(), &passages, 90) {
                        any = true;
                        yield match source {
                            Some(source) => TurnEvent::Sentence { source, text },
                            None => TurnEvent::General(GeneralKnowledge(text)),
                        };
                    }
                    yield TurnEvent::Done(if any { Outcome::Answered } else { Outcome::Unsure });
                }
            }
        }
        .boxed()
    }

    /// Lần đầu chỉ đưa dàn ý, dựng bằng code. `again`: người học xin lần nữa sau khi đã thấy dàn ý.
    pub fn summarize(&self, target: SummaryTarget, scope: ReadScope, again: bool) -> TurnStream {
        let tutor = self.clone();
        stream! {
            let outline = if target.outline.is_empty() { first_lines(&target.pages) } else { target.outline };
            if !again {
                let empty = outline.is_empty();
                yield TurnEvent::Outline(outline);
                yield TurnEvent::Done(if empty { Outcome::Unsure } else { Outcome::Answered });
                return;
            }
            let (passages, also_unread) = match for_summary(target.pages, scope) {
                Some(Decision::Open { passages, also_unread }) => (passages, also_unread),
                Some(Decision::Unread(pages)) => {
                    yield TurnEvent::AlsoUnread(pages);
                    yield TurnEvent::Done(Outcome::NotAllowed);
                    return;
                }
                Some(Decision::NotFound) => {
                    yield TurnEvent::Done(Outcome::Unsure);
                    return;
                }
                None => {
                    yield TurnEvent::Outline(outline);
                    yield TurnEvent::Done(Outcome::TooLong);
                    return;
                }
            };
            yield TurnEvent::Status(Status::Starting);
            if let Err(e) = tutor.llm.ensure_ready().await {
                yield TurnEvent::Done(Outcome::Failed(e));
                return;
            }
            let schema = sentences_schema(&passages, 6, false);
            let req = GenRequest::new(Op::Summary, &passages, prompt::SUMMARY.trim().to_owned(), schema, 450);
            match tutor.call(req).await {
                Err(e) => yield TurnEvent::Done(Outcome::Failed(e)),
                Ok(v) => {
                    let mut any = false;
                    for (source, text) in read_sentences(v.as_ref(), &passages, 120) {
                        if let Some(source) = source {
                            any = true;
                            yield TurnEvent::Sentence { source, text };
                        }
                    }
                    if !also_unread.is_empty() {
                        yield TurnEvent::AlsoUnread(also_unread);
                    }
                    yield TurnEvent::Done(if any { Outcome::Answered } else { Outcome::Unsure });
                }
            }
        }
        .boxed()
    }
}

fn first_lines(pages: &[Passage]) -> Vec<OutlineItem> {
    let lines = pages.iter().filter_map(|p| {
        let line = p
            .text
            .lines()
            .map(str::trim)
            .find(|l| l.chars().filter(|c| c.is_alphabetic()).count() >= 3)?;
        Some(OutlineItem {
            title: line.chars().take(80).collect(),
            source: p.source,
        })
    });
    lines.collect()
}

pub(super) fn sentences_schema(p: &PassageSet, most: usize, general: bool) -> Value {
    object(vec![sentences_field(p, most, general)])
}

pub(super) fn sentences_field(p: &PassageSet, most: usize, general: bool) -> (String, Value) {
    let sentence = object(vec![
        field("source", one_of(ids('s', p.len(), general))),
        field("text", text(240)),
    ]);
    field(
        "sentences",
        json!({ "type": "array", "minItems": 1, "maxItems": most, "items": sentence }),
    )
}

/// Các câu có nguồn thật hoặc ghi rõ `none`, dừng trước câu làm vượt `max_words`.
pub(super) fn read_sentences(
    v: Option<&Value>,
    p: &PassageSet,
    max_words: usize,
) -> Vec<(Option<Cited>, Guided)> {
    let mut left = max_words;
    let all = v
        .and_then(|v| v["sentences"].as_array())
        .into_iter()
        .flatten();
    all.filter_map(|s| {
        let id = s["source"].as_str()?;
        let source = cite(p, id);
        (source.is_some() || id == "none")
            .then_some((source, guided(s["text"].as_str()?, Kind::Remark, p)?))
    })
    .take_while(|(_, t)| {
        let n = t.text().split_whitespace().count();
        let fits = n <= left;
        left = left.saturating_sub(n);
        fits
    })
    .collect()
}
