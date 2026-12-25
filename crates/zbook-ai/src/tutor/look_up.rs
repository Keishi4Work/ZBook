//! Giải nghĩa và Tóm tắt: trả lời thẳng, mỗi câu trỏ tới một câu gốc.

use async_stream::stream;
use futures::StreamExt;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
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

/// Lời nhờ đứng trước "tóm tắt". Có từ khác ở đó thì câu nói về việc tóm tắt, không nhờ tóm tắt.
const PLEASE: &[&str] = &[
    "hay", "ban", "ai", "giup", "toi", "minh", "em", "nho", "lam", "on", "xin", "cho", "co", "the",
    "muon", "can", "duoc", "viet", "mot", "doan", "phan", "loi", "please", "could", "would", "you",
    "i", "want", "need", "to", "give", "me", "a", "short", "brief", "write", "help",
];

/// "Tóm tắt giúp tôi" nhận ra bằng mẫu chữ, không gọi model.
pub fn asks_for_summary(question: &str) -> bool {
    let q = words(question);
    let verb = |i: usize| match q[i].as_str() {
        "summarize" | "summarise" | "summary" => Some(1),
        "tom" => (q.get(i + 1)).and_then(|w| ["tat", "luoc"].contains(&w.as_str()).then_some(2)),
        _ => None,
    };
    let Some((at, len)) = (0..q.len()).find_map(|i| Some((i, verb(i)?))) else {
        return false;
    };
    // "Tóm tắt là gì?" là một câu hỏi như mọi câu hỏi khác
    let asks_what = q.get(at + len).is_some_and(|w| w == "la");
    !asks_what && q[..at].iter().all(|w| PLEASE.contains(&w.as_str()))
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
            let req = GenRequest::new(Op::Define, &passages, user, sentences_schema(&passages, 1, 3, true), 250);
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
                let end = match for_summary(target.pages, scope) {
                    _ if outline.is_empty() => Outcome::Unsure,
                    // Nói ngay, đừng để người học viết ý chính rồi mới biết
                    None => Outcome::TooLong,
                    Some(_) => Outcome::Answered,
                };
                yield TurnEvent::Outline(outline);
                yield TurnEvent::Done(end);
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
            let schema = sentences_schema(&passages, passages.len().min(3), 6, false);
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

/// Số dòng đầu mỗi trang có thể là tên sách hay tên chương in lặp lại.
const HEADS: usize = 3;

/// Dòng có chữ đầu tiên của mỗi trang, bỏ qua dòng lặp lại ở đầu trang khác.
fn first_lines(pages: &[Passage]) -> Vec<OutlineItem> {
    let is_words = |l: &&str| l.chars().filter(|c| c.is_alphabetic()).count() >= 3;
    let lines = |p: &'_ Passage| -> Vec<String> {
        let lines = p.text.lines().map(str::trim).filter(is_words);
        lines.take(HEADS).map(str::to_owned).collect()
    };
    let letters = |l: &str| -> String { l.chars().filter(|c| c.is_alphabetic()).collect() };
    let mut seen: HashMap<String, u32> = HashMap::new();
    for page in pages {
        let heads: HashSet<_> = lines(page).iter().map(|l| letters(l)).collect();
        for head in heads {
            *seen.entry(head).or_default() += 1;
        }
    }
    let titles = pages.iter().filter_map(|p| {
        let lines = lines(p);
        let own = lines.iter().find(|l| seen[&letters(l)] < 2);
        Some(OutlineItem {
            title: own.or(lines.first())?.chars().take(80).collect(),
            source: p.source,
        })
    });
    titles.collect()
}

pub(super) fn sentences_schema(p: &PassageSet, least: usize, most: usize, general: bool) -> Value {
    object(vec![sentences_field(p, least, most, general)])
}

pub(super) fn sentences_field(
    p: &PassageSet,
    least: usize,
    most: usize,
    general: bool,
) -> (String, Value) {
    let sentence = object(vec![
        field("source", one_of(ids('s', p.len(), general))),
        field("text", text(240)),
    ]);
    field(
        "sentences",
        json!({ "type": "array", "minItems": least, "maxItems": most, "items": sentence }),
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
