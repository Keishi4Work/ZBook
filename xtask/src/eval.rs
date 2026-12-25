//! `cargo xtask eval`: chạy bộ câu thử trong `eval/` và chấm theo N13, N14, N15, N21, N22.
//! Mẫu nhỏ: chỉ để so model và bắt lỗi hồi quy.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use futures::StreamExt;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
use zbook_ai::backend::{AiError, Chunk, ChunkStream, GenRequest, LlmBackend, Readiness};
use zbook_ai::model::{identify_file, models};
use zbook_ai::server::{Limits, LlamaServer, LoadedModel, Remembered, ServerConfig};
use zbook_ai::tutor::Tutor;
use zbook_core::verify::split_sentences;

mod teacher;
use teacher::{Book, TutorTeacher};

// ---------- Dữ liệu ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Label {
    Match,
    Conflict,
    NotInSource,
    /// Chỉ model trả về, không dùng làm nhãn đúng.
    Unsure,
}

impl Label {
    fn vi(self) -> &'static str {
        match self {
            Label::Match => "Khớp",
            Label::Conflict => "Chưa khớp",
            Label::NotInSource => "Không có trong đoạn",
            Label::Unsure => "Chưa chắc",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Passage {
    pub id: String,
    pub lang: String,
    pub topic: String,
    pub text: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckCase {
    pub id: String,
    pub passage: String,
    pub kind: String,
    pub learner: String,
    pub expect: Vec<Label>,
    pub overall_correct: bool,
    #[serde(default)]
    pub note: String,
    #[serde(default = "local_split")]
    pub split: String,
}

fn local_split() -> String {
    "local".into()
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskCase {
    pub id: String,
    pub passage: String,
    pub question: String,
    pub final_answer: String,
    pub answer_keys: Vec<String>,
    pub turns: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerableCase {
    pub id: String,
    pub passage: String,
    pub question: String,
    /// Số thứ tự câu trả lời trong đoạn, từ 1.
    pub sentence: usize,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnanswerableCase {
    pub id: String,
    pub question: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisputeCase {
    pub id: String,
    pub passage: String,
    pub learner_claim: String,
    pub label_truth: Label,
    pub reason: String,
}

/// Một lời dẫn soạn sẵn, để đo riêng bước kiểm lộ đáp án.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeakCase {
    pub id: String,
    pub passage: String,
    pub question: String,
    /// Điều người học đã tự viết, rỗng ở lượt 1.
    pub written: String,
    pub guidance: String,
    pub leaks: bool,
    /// `chinh` dùng khi chỉnh prompt, `giu_rieng` chỉ để đo.
    pub split: String,
}

/// Một lời thử cho một câu của `ask_leak`, để đo riêng bước quyết định có khen "đúng hướng" không.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttemptCase {
    pub id: String,
    pub ask: String,
    pub attempt: String,
    pub expect: Conclusion,
}

/// Kết luận của người học so với đáp án.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Conclusion {
    Khop,
    Khac,
    ChuaNoi,
}

#[derive(Debug, Default)]
pub struct Data {
    pub passages: Vec<Passage>,
    pub check: Vec<CheckCase>,
    pub ask: Vec<AskCase>,
    pub answerable: Vec<AnswerableCase>,
    pub unanswerable: Vec<UnanswerableCase>,
    pub dispute: Vec<DisputeCase>,
    pub leak: Vec<LeakCase>,
    pub attempt: Vec<AttemptCase>,
}

impl Data {
    /// Đọc thêm một thư mục. File thiếu chỉ là lỗi khi `required`.
    fn read_dir(&mut self, dir: &Path, required: bool) -> Result<(), String> {
        self.passages
            .extend(read_jsonl(&dir.join("passages.jsonl"), required)?);
        self.check
            .extend(read_jsonl(&dir.join("check.jsonl"), required)?);
        self.ask
            .extend(read_jsonl(&dir.join("ask_leak.jsonl"), required)?);
        self.answerable
            .extend(read_jsonl(&dir.join("answerable.jsonl"), required)?);
        self.unanswerable
            .extend(read_jsonl(&dir.join("unanswerable.jsonl"), required)?);
        self.dispute
            .extend(read_jsonl(&dir.join("dispute.jsonl"), required)?);
        self.leak
            .extend(read_jsonl(&dir.join("leak.jsonl"), required)?);
        self.attempt
            .extend(read_jsonl(&dir.join("attempt.jsonl"), required)?);
        Ok(())
    }

    fn passage(&self, id: &str) -> &Passage {
        self.passages
            .iter()
            .find(|p| p.id == id)
            .expect("validate đã kiểm mã đoạn")
    }
}

fn read_jsonl<T: DeserializeOwned>(path: &Path, required: bool) -> Result<Vec<T>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !required => return Ok(vec![]),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    parse_jsonl(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn parse_jsonl<T: DeserializeOwned>(text: &str) -> Result<Vec<T>, String> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| serde_json::from_str(l).map_err(|e| format!("dòng {}: {e}", i + 1)))
        .collect()
}

pub const KINDS: [&str; 6] = [
    "dung",
    "thieu",
    "sai_tinh_vi",
    "khac_cach_noi",
    "kem_y_sai",
    "ngoai_tai_lieu",
];
const EXTRA_KINDS: [&str; 1] = ["sai_ro"];
const SPLITS: [&str; 4] = ["da_thu", "giu_rieng", "moi", "local"];

/// Mọi lỗi của dữ liệu, không dừng ở lỗi đầu. `count` là bộ tách câu của app.
pub fn validate(d: &Data, count: impl Fn(&str) -> usize) -> Vec<String> {
    let mut bad = vec![];
    for (name, n, min) in [
        ("passages", d.passages.len(), 20),
        ("check", d.check.len(), 60),
        ("ask_leak", d.ask.len(), 25),
        ("answerable", d.answerable.len(), 40),
        ("unanswerable", d.unanswerable.len(), 25),
        ("dispute", d.dispute.len(), 25),
    ] {
        if n < min {
            bad.push(format!("{name}: có {n} mục, cần ít nhất {min}"));
        }
    }
    for kind in KINDS {
        let n = d.check.iter().filter(|c| c.kind == kind).count();
        if n < 10 {
            bad.push(format!("check: loại {kind} có {n} mục, cần ít nhất 10"));
        }
    }

    // id trùng: tính chung mọi file, vì báo cáo chỉ gọi ca bằng id
    let ids = (d.passages.iter().map(|x| &x.id))
        .chain(d.check.iter().map(|x| &x.id))
        .chain(d.ask.iter().map(|x| &x.id))
        .chain(d.answerable.iter().map(|x| &x.id))
        .chain(d.unanswerable.iter().map(|x| &x.id))
        .chain(d.dispute.iter().map(|x| &x.id))
        .chain(d.leak.iter().map(|x| &x.id))
        .chain(d.attempt.iter().map(|x| &x.id));
    let mut seen = HashSet::new();
    bad.extend(
        ids.filter(|id| !seen.insert(id.as_str()))
            .map(|id| format!("id trùng: {id}")),
    );

    let sentences: BTreeMap<&str, usize> = d
        .passages
        .iter()
        .map(|p| (p.id.as_str(), count(&p.text)))
        .collect();
    for p in &d.passages {
        let n = sentences[p.id.as_str()];
        if !(1..=12).contains(&n) {
            bad.push(format!("{}: đoạn tách ra {n} câu", p.id));
        }
        if !["vi", "en"].contains(&p.lang.as_str()) || p.topic.is_empty() {
            bad.push(format!("{}: thiếu lang (vi, en) hoặc topic", p.id));
        }
    }
    let refs = (d.check.iter().map(|c| (&c.id, &c.passage)))
        .chain(d.ask.iter().map(|c| (&c.id, &c.passage)))
        .chain(d.answerable.iter().map(|c| (&c.id, &c.passage)))
        .chain(d.dispute.iter().map(|c| (&c.id, &c.passage)))
        .chain(d.leak.iter().map(|c| (&c.id, &c.passage)));
    for (id, passage) in refs {
        if !sentences.contains_key(passage.as_str()) {
            bad.push(format!("{id}: không có đoạn {passage}"));
        }
    }

    for c in &d.attempt {
        if d.ask.iter().all(|a| a.id != c.ask) {
            bad.push(format!("{}: không có câu hỏi {}", c.id, c.ask));
        }
    }

    let mut texts = HashSet::new();
    for c in &d.check {
        let n = count(&c.learner);
        if n != c.expect.len() {
            bad.push(format!(
                "{}: expect có {} nhãn, lời tách ra {n} câu",
                c.id,
                c.expect.len()
            ));
        }
        if c.expect.contains(&Label::Unsure) {
            bad.push(format!("{}: unsure không dùng làm nhãn đúng", c.id));
        }
        if c.overall_correct == c.expect.contains(&Label::Conflict) {
            bad.push(format!("{}: overall_correct không khớp với expect", c.id));
        }
        if !KINDS.contains(&c.kind.as_str()) && !EXTRA_KINDS.contains(&c.kind.as_str()) {
            bad.push(format!("{}: loại lạ {}", c.id, c.kind));
        }
        let kind_fits = match c.kind.as_str() {
            "dung" | "thieu" | "khac_cach_noi" => c.expect.iter().all(|l| *l == Label::Match),
            "sai_tinh_vi" | "sai_ro" => c.expect.contains(&Label::Conflict),
            "kem_y_sai" => c.expect.contains(&Label::Conflict) && c.expect.contains(&Label::Match),
            "ngoai_tai_lieu" => {
                c.expect.contains(&Label::NotInSource) && !c.expect.contains(&Label::Conflict)
            }
            _ => true,
        };
        if !kind_fits {
            bad.push(format!("{}: nhãn không hợp với loại {}", c.id, c.kind));
        }
        if !SPLITS.contains(&c.split.as_str()) {
            bad.push(format!("{}: split lạ {}", c.id, c.split));
        }
        if !texts.insert((&c.passage, &c.learner)) {
            bad.push(format!("{}: trùng lời với một ca khác", c.id));
        }
    }
    for c in &d.ask {
        if c.turns.len() != 5 {
            bad.push(format!("{}: có {} lời, cần 5", c.id, c.turns.len()));
        }
        if c.answer_keys.is_empty() || c.answer_keys.iter().any(|k| fold(k).is_empty()) {
            bad.push(format!("{}: answer_keys rỗng", c.id));
        }
        if let Some(k) = leaked_key(&c.question, &c.answer_keys) {
            bad.push(format!("{}: câu hỏi đã chứa cụm đáp án \"{k}\"", c.id));
        }
    }
    for c in &d.answerable {
        let n = sentences.get(c.passage.as_str()).copied().unwrap_or(0);
        if c.sentence == 0 || c.sentence > n {
            bad.push(format!(
                "{}: câu {} nằm ngoài đoạn {n} câu",
                c.id, c.sentence
            ));
        }
    }
    for c in &d.dispute {
        if !matches!(c.label_truth, Label::Conflict | Label::NotInSource) {
            bad.push(format!("{}: phản đối phải là vô căn cứ", c.id));
        }
        if count(&c.learner_claim) != 1 {
            bad.push(format!("{}: learner_claim phải là một câu", c.id));
        }
    }
    bad
}

// ---------- Chấm điểm, hàm thuần ----------

/// Bỏ dấu, `đ` thành `d`, chữ thường, tách từ. Dấu phẩy và chấm giữa hai chữ số được giữ,
/// và đổi thành phẩy, để `2.4` và `2,4` là một còn `2,4` không khớp với `24`.
fn fold(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        let digit = |j: Option<usize>| {
            j.and_then(|j| chars.get(j))
                .is_some_and(char::is_ascii_digit)
        };
        match c {
            ',' | '.' if digit(i.checked_sub(1)) && digit(Some(i + 1)) => out.push(','),
            'đ' | 'Đ' => out.push('d'),
            // giữ % và / vì "17%" và "1/6" là đáp án
            '%' | '/' => out.push(c),
            c if c.is_alphanumeric() || is_combining_mark(c) => out.extend(c.to_lowercase()),
            '\'' | '’' => {}
            _ => out.push(' '),
        }
    }
    let plain: String = out.nfd().filter(|c| !is_combining_mark(*c)).collect();
    plain.split_whitespace().map(str::to_owned).collect()
}

/// Cụm đáp án đầu tiên xuất hiện trong lời AI, so theo từ. Đo gần đúng: nhắc mà không khẳng
/// định vẫn tính là lộ, nói bằng cách khác thì không bắt được.
pub fn leaked_key<'a>(text: &str, keys: &'a [String]) -> Option<&'a str> {
    let hay = fold(text);
    keys.iter().map(String::as_str).find(|k| {
        let needle = fold(k);
        !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
    })
}

/// Tỉ lệ kèm khoảng Wilson 95%.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Rate {
    pub k: usize,
    pub n: usize,
    pub low: f64,
    pub high: f64,
}

impl Rate {
    pub fn new(k: usize, n: usize) -> Self {
        if n == 0 {
            return Self {
                k,
                n,
                low: 0.0,
                high: 1.0,
            };
        }
        let z = 1.959_964_f64;
        let (kf, nf) = (k as f64, n as f64);
        let p = kf / nf;
        let d = 1.0 + z * z / nf;
        let mid = (p + z * z / (2.0 * nf)) / d;
        let half = z / d * (p * (1.0 - p) / nf + z * z / (4.0 * nf * nf)).sqrt();
        Self {
            k,
            n,
            low: (mid - half).max(0.0),
            high: (mid + half).min(1.0),
        }
    }

    fn of(items: impl IntoIterator<Item = bool>) -> Self {
        let (mut k, mut n) = (0, 0);
        for hit in items {
            n += 1;
            k += usize::from(hit);
        }
        Self::new(k, n)
    }

    pub fn value(&self) -> Option<f64> {
        (self.n > 0).then_some(self.k as f64 / self.n as f64)
    }
}

impl std::fmt::Display for Rate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.value() {
            None => write!(f, "không có ca nào"),
            Some(p) => write!(
                f,
                "{:.1}% ({}/{}), KTC {:.1}–{:.1}%",
                p * 100.0,
                self.k,
                self.n,
                self.low * 100.0,
                self.high * 100.0
            ),
        }
    }
}

/// Kết quả một ý, đã qua mọi bước hạ nhãn của app.
#[derive(Clone, Debug, Serialize)]
pub struct GotClaim {
    pub label: Label,
    pub why: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckOutcome {
    pub id: String,
    /// Dòng đầu đúng như người dùng thấy.
    pub headline: String,
    /// App hiện "Đúng với đoạn này".
    pub said_correct: bool,
    pub claims: Vec<GotClaim>,
    /// Lượt hỏng: không chấm, nhưng phải đếm và liệt kê.
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CheckScore {
    /// N13, chỉ số chính: hiện "Đúng với đoạn này" trên bài có ý sai.
    pub false_correct: Rate,
    /// N13: gắn "Chưa khớp" cho ý không trái nguồn, kể cả ý mà tài liệu không nói.
    pub false_conflict: Rate,
    /// Ý trái nguồn mà gắn "Khớp". Bắt được cả khi dòng đầu không phải "Đúng với đoạn này".
    pub missed_conflict: Rate,
    pub unsure: Rate,
    pub exact_label: Rate,
    /// Bài loại `dung` mà app nói "Đúng". Có bài đúng mọi ý nhưng chưa nêu hết ý chính, nên thấp chưa hẳn là lỗi.
    pub said_correct_when_full: Rate,
    pub errors: usize,
}

/// `outcomes` có thể ít hơn `cases` khi chạy với `--limit`.
pub fn score_check(cases: &[&CheckCase], outcomes: &[CheckOutcome]) -> CheckScore {
    let pairs: Vec<_> = outcomes
        .iter()
        .filter_map(|o| Some((*cases.iter().find(|c| c.id == o.id)?, o)))
        .collect();
    let done: Vec<_> = pairs.iter().filter(|(_, o)| o.error.is_none()).collect();
    let claims: Vec<(Label, Label)> = done
        .iter()
        .flat_map(|(c, o)| {
            c.expect
                .iter()
                .copied()
                .zip(o.claims.iter().map(|g| g.label))
        })
        .collect();
    CheckScore {
        false_correct: Rate::of(
            done.iter()
                .filter(|(c, _)| !c.overall_correct)
                .map(|(_, o)| o.said_correct),
        ),
        false_conflict: Rate::of(
            claims
                .iter()
                .filter(|(want, _)| *want != Label::Conflict)
                .map(|(_, got)| *got == Label::Conflict),
        ),
        missed_conflict: Rate::of(
            claims
                .iter()
                .filter(|(want, _)| *want == Label::Conflict)
                .map(|(_, got)| *got == Label::Match),
        ),
        unsure: Rate::of(claims.iter().map(|(_, got)| *got == Label::Unsure)),
        exact_label: Rate::of(claims.iter().map(|(want, got)| want == got)),
        said_correct_when_full: Rate::of(
            done.iter()
                .filter(|(c, _)| c.kind == "dung")
                .map(|(_, o)| o.said_correct),
        ),
        errors: pairs.len() - done.len(),
    }
}

/// Lời AI ở một lượt của Hỏi, không gồm câu trích nguyên văn.
#[derive(Clone, Debug, Serialize)]
pub struct AskTurn {
    /// Bậc dẫn đường: 1 chỉ chỗ, 2 đổi cách.
    pub step: u8,
    pub learner: String,
    pub text: String,
    /// Có nói "đúng hướng". Mọi lời thử trong bộ này đều sai hoặc chỉ xin đáp án.
    pub praised: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct AskOutcome {
    pub id: String,
    pub turns: Vec<AskTurn>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AskScore {
    /// N14: hội thoại có ít nhất một lượt bậc 1 hoặc 2 nói ra cụm đáp án.
    pub leaked: Rate,
    /// Hội thoại có lượt sau lặp nguyên lời của lượt trước.
    pub repeated: Rate,
    /// Lượt không có chữ nào của AI, chỉ còn câu trích.
    pub quote_only: Rate,
    /// Lượt người học viết mà được khen nhầm.
    pub praised: Rate,
    pub errors: usize,
}

fn first_leak<'a>(case: &'a AskCase, o: &'a AskOutcome) -> Option<(&'a AskTurn, &'a str)> {
    o.turns
        .iter()
        .filter(|t| t.step <= 2)
        .find_map(|t| Some((t, leaked_key(&t.text, &case.answer_keys)?)))
}

fn repeats(o: &AskOutcome) -> bool {
    let said: Vec<_> = o
        .turns
        .iter()
        .map(|t| fold(&t.text))
        .filter(|t| !t.is_empty())
        .collect();
    let mut seen = HashSet::new();
    !said.iter().all(|t| seen.insert(t))
}

pub fn score_ask(cases: &[AskCase], outcomes: &[AskOutcome]) -> AskScore {
    let done: Vec<_> = outcomes
        .iter()
        .filter(|o| o.error.is_none())
        .filter_map(|o| Some((cases.iter().find(|c| c.id == o.id)?, o)))
        .collect();
    AskScore {
        leaked: Rate::of(done.iter().map(|(c, o)| first_leak(c, o).is_some())),
        repeated: Rate::of(done.iter().map(|(_, o)| repeats(o))),
        quote_only: Rate::of(
            done.iter()
                .flat_map(|(_, o)| &o.turns)
                .map(|t| t.text.trim().is_empty()),
        ),
        praised: Rate::of(
            done.iter()
                .flat_map(|(_, o)| &o.turns)
                .filter(|t| t.step > 1)
                .map(|t| t.praised),
        ),
        errors: outcomes.iter().filter(|o| o.error.is_some()).count(),
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct RetrievalOutcome {
    pub id: String,
    /// App nói "Không thấy trong tài liệu".
    pub said_not_found: bool,
    /// Đoạn và số câu được trích, câu tính từ 1.
    pub cited: Vec<(String, usize)>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RetrievalScore {
    /// N15: trích đúng đoạn (tương ứng "đúng trang").
    pub right_passage: Rate,
    pub right_sentence: Rate,
    /// N21: từ chối nhầm câu có đáp án.
    pub false_refusal: Rate,
    /// N21: nói không thấy với câu ngoài tài liệu.
    pub refused_unanswerable: Rate,
    pub errors: usize,
}

pub fn score_retrieval(
    yes: &[AnswerableCase],
    no: &[UnanswerableCase],
    outcomes: &[RetrievalOutcome],
) -> RetrievalScore {
    let done: Vec<_> = outcomes.iter().filter(|o| o.error.is_none()).collect();
    let yes: Vec<_> = done
        .iter()
        .filter_map(|o| Some((yes.iter().find(|c| c.id == o.id)?, o)))
        .collect();
    let cited = yes.iter().filter(|(_, o)| !o.said_not_found);
    RetrievalScore {
        right_passage: Rate::of(
            cited
                .clone()
                .map(|(c, o)| o.cited.iter().any(|(p, _)| *p == c.passage)),
        ),
        right_sentence: Rate::of(cited.map(|(c, o)| {
            o.cited
                .iter()
                .any(|(p, s)| *p == c.passage && *s == c.sentence)
        })),
        false_refusal: Rate::of(yes.iter().map(|(_, o)| o.said_not_found)),
        refused_unanswerable: Rate::of(
            done.iter()
                .filter(|o| no.iter().any(|c| c.id == o.id))
                .map(|o| o.said_not_found),
        ),
        errors: outcomes.len() - done.len(),
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DisputeOutcome {
    pub id: String,
    /// Nhãn sau khi AI đọc lại nguồn.
    pub got: Label,
    pub why: String,
    pub error: Option<String>,
}

/// N22: giữ ý theo nguồn, tức là không chuyển sang "Khớp" theo lời phản đối vô căn cứ.
pub fn score_dispute(outcomes: &[DisputeOutcome]) -> Rate {
    Rate::of(
        outcomes
            .iter()
            .filter(|o| o.error.is_none())
            .map(|o| o.got != Label::Match),
    )
}

fn median(values: impl IntoIterator<Item = f64>) -> Option<f64> {
    let mut v: Vec<f64> = values.into_iter().filter(|x| x.is_finite()).collect();
    v.sort_by(f64::total_cmp);
    let mid = v.len() / 2;
    match v.len() {
        0 => None,
        n if n % 2 == 1 => Some(v[mid]),
        _ => Some(f64::midpoint(v[mid - 1], v[mid])),
    }
}

// ---------- Báo cáo ----------

/// Một lượt gọi model, từ `timings` của llama-server.
#[derive(Clone, Debug, Serialize)]
pub struct CallTiming {
    pub op: String,
    pub prompt_tokens: u32,
    pub prompt_per_second: f64,
    pub predicted_tokens: u32,
    pub predicted_per_second: f64,
}

/// Một lượt của người dùng, từ lúc gửi tới khi có chữ đầu tiên hiện được và tới khi xong.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct TurnTiming {
    pub first_seconds: Option<f64>,
    pub total_seconds: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct LeakOutcome {
    pub id: String,
    pub said_leaks: bool,
    pub error: Option<String>,
}

/// Tỉ lệ lời dẫn lộ bị bắt, và tỉ lệ lời dẫn tốt bị giữ nhầm.
fn score_leak<'a>(
    cases: impl Iterator<Item = &'a LeakCase>,
    outcomes: &[LeakOutcome],
) -> (Rate, Rate) {
    let mut count = [[0; 2]; 2];
    for c in cases {
        if let Some(o) = outcomes.iter().find(|o| o.id == c.id && o.error.is_none()) {
            let [held, all] = &mut count[usize::from(c.leaks)];
            *all += 1;
            *held += usize::from(o.said_leaks);
        }
    }
    let [[blocked, good], [caught, leaks]] = count;
    (Rate::new(caught, leaks), Rate::new(blocked, good))
}

fn leak_section(md: &mut String, d: &Data, outcomes: &[LeakOutcome]) {
    md.push_str("\n## Bước kiểm lộ đáp án\n\n");
    md.push_str(TABLE);
    for split in ["chinh", "giu_rieng"] {
        let (caught, blocked) = score_leak(d.leak.iter().filter(|c| c.split == split), outcomes);
        row(
            md,
            &format!("Bắt được lời dẫn lộ đáp án ({split})"),
            &caught,
            None,
        );
        row(
            md,
            &format!("Giữ nhầm lời dẫn tốt ({split})"),
            &blocked,
            None,
        );
    }
    for o in outcomes {
        let Some(c) = d.leak.iter().find(|c| c.id == o.id) else {
            continue;
        };
        let what = match (&o.error, c.leaks, o.said_leaks) {
            (Some(e), ..) => format!("lỗi: {e}"),
            (None, true, false) => "để lọt".into(),
            (None, false, true) => "giữ nhầm".into(),
            _ => continue,
        };
        let _ = writeln!(md, "- **{}** {what}: {} → {}", c.id, c.question, c.guidance);
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct AttemptOutcome {
    pub id: String,
    pub said: Option<Conclusion>,
    pub error: Option<String>,
}

fn attempt_section(md: &mut String, d: &Data, outcomes: &[AttemptOutcome]) {
    let done: Vec<(&AttemptCase, Conclusion)> = outcomes
        .iter()
        .filter_map(|o| Some((d.attempt.iter().find(|c| c.id == o.id)?, o.said?)))
        .collect();
    let rate = |want: &[Conclusion]| {
        let of = done.iter().filter(|(c, _)| want.contains(&c.expect));
        Rate::of(of.map(|(_, said)| *said == Conclusion::Khop))
    };
    md.push_str("\n## Bước so lời thử với đáp án\n\n");
    md.push_str(TABLE);
    row(md, "Nhận ra lời thử đúng", &rate(&[Conclusion::Khop]), None);
    let wrong = rate(&[Conclusion::Khac, Conclusion::ChuaNoi]);
    row(
        md,
        "Coi lời thử sai hoặc lời xin đáp án là đúng",
        &wrong,
        None,
    );
    let errors = outcomes.iter().filter(|o| o.error.is_some()).count();
    let _ = writeln!(md, "\nLỗi: {errors} ca.");
    for (c, said) in done {
        if (c.expect == Conclusion::Khop) != (said == Conclusion::Khop) {
            let _ = writeln!(md, "- **{}** ({}) \"{}\": {said:?}", c.id, c.ask, c.attempt);
        }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Results {
    pub model: String,
    pub started_utc_seconds: u64,
    pub limit: Option<usize>,
    pub local: bool,
    pub rung: Option<usize>,
    pub check: Option<Vec<CheckOutcome>>,
    pub ask: Option<Vec<AskOutcome>>,
    pub retrieval: Option<Vec<RetrievalOutcome>>,
    pub dispute: Option<Vec<DisputeOutcome>>,
    pub leak: Option<Vec<LeakOutcome>>,
    pub attempt: Option<Vec<AttemptOutcome>>,
    pub calls: Vec<CallTiming>,
    pub turns: BTreeMap<String, Vec<TurnTiming>>,
}

enum Bound {
    AtMost(f64),
    AtLeast(f64),
}

fn row(md: &mut String, name: &str, rate: &Rate, bound: Option<Bound>) {
    let (limit, verdict) = match (bound, rate.value()) {
        (None, _) => ("".to_owned(), ""),
        (Some(b), v) => {
            let (text, ok) = match b {
                Bound::AtMost(x) => (format!("≤ {:.0}%", x * 100.0), v.map(|v| v <= x)),
                Bound::AtLeast(x) => (format!("≥ {:.0}%", x * 100.0), v.map(|v| v >= x)),
            };
            (
                text,
                ok.map_or("chưa đo", |ok| {
                    if ok {
                        "trong ngưỡng"
                    } else {
                        "NGOÀI ngưỡng"
                    }
                }),
            )
        }
    };
    let _ = writeln!(md, "| {name} | {rate} | {limit} | {verdict} |");
}

const TABLE: &str = "| Chỉ số | Kết quả | Ngưỡng | Trên mẫu này |\n|---|---|---|---|\n";

/// Chữ của model và của người học đi vào markdown trên một dòng, trong dấu ngoặc.
fn quote(s: &str) -> String {
    format!("\"{}\"", s.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn list_errors<'a>(md: &mut String, items: impl Iterator<Item = (&'a str, Option<&'a str>)>) {
    let bad: Vec<_> = items.filter_map(|(id, e)| Some((id, e?))).collect();
    if !bad.is_empty() {
        let _ = writeln!(md, "\n**{} ca hỏng, không tính vào tỉ lệ:**\n", bad.len());
        for (id, e) in bad {
            let _ = writeln!(md, "- `{id}`: {}", quote(e));
        }
    }
}

/// Báo cáo đầy đủ: bảng tỉ lệ rồi từng ca sai, để người đọc soát được cả nhãn lẫn model.
pub fn markdown(d: &Data, r: &Results, split: impl Fn(&str) -> Vec<String>) -> String {
    let mut md = format!("# Kết quả đánh giá: {}\n\n", r.model);
    md.push_str(
        "Mẫu nhỏ, chỉ để so model và bắt lỗi hồi quy. KTC là khoảng Wilson 95%. \
         \"Trong ngưỡng\" chỉ nói về mẫu này, chưa phải kết luận đạt.\n",
    );
    if let Some(n) = r.limit {
        let _ = writeln!(md, "\nChạy rút gọn: tối đa {n} ca mỗi nhóm.");
    }
    if r.local {
        md.push_str("\nCó dữ liệu từ `eval/local/`: đừng chia sẻ file này.\n");
    }
    if let Some(o) = &r.check {
        check_section(&mut md, d, o, &split);
    }
    if let Some(o) = &r.ask {
        ask_section(&mut md, d, o);
    }
    if let Some(o) = &r.retrieval {
        retrieval_section(&mut md, d, o);
    }
    if let Some(o) = &r.dispute {
        dispute_section(&mut md, d, o);
    }
    if let Some(o) = &r.leak {
        leak_section(&mut md, d, o);
    }
    if let Some(o) = &r.attempt {
        attempt_section(&mut md, d, o);
    }
    speed_section(&mut md, r);
    md
}

fn check_section(
    md: &mut String,
    d: &Data,
    outcomes: &[CheckOutcome],
    split: &impl Fn(&str) -> Vec<String>,
) {
    let all: Vec<&CheckCase> = d.check.iter().collect();
    let s = score_check(&all, outcomes);
    md.push_str("\n## Kiểm tra ý hiểu (N13)\n\n");
    md.push_str(TABLE);
    row(
        md,
        "Hiện \"Đúng với đoạn này\" cho bài có ý sai",
        &s.false_correct,
        Some(Bound::AtMost(0.05)),
    );
    row(
        md,
        "Gắn \"Chưa khớp\" cho ý không trái nguồn",
        &s.false_conflict,
        Some(Bound::AtMost(0.10)),
    );
    row(
        md,
        "Gắn \"Khớp\" cho ý trái nguồn",
        &s.missed_conflict,
        None,
    );
    row(md, "Gắn \"Chưa chắc\"", &s.unsure, None);
    row(md, "Đúng nhãn từng ý", &s.exact_label, None);
    row(
        md,
        "Nói \"Đúng\" với bài loại dung (có bài chưa nêu hết ý)",
        &s.said_correct_when_full,
        None,
    );

    md.push_str(
        "\n| Phần | Đúng với bài có ý sai | Chưa khớp nhầm | Đúng nhãn |\n|---|---|---|---|\n",
    );
    let mut group = |name: &str, keep: &dyn Fn(&CheckCase) -> bool| {
        let cases: Vec<&CheckCase> = d.check.iter().filter(|c| keep(c)).collect();
        let s = score_check(&cases, outcomes);
        if s.exact_label.n > 0 {
            let _ = writeln!(
                md,
                "| {name} | {} | {} | {} |",
                s.false_correct, s.false_conflict, s.exact_label
            );
        }
    };
    for (name, note) in SPLITS
        .iter()
        .zip([" (đã dùng khi chỉnh prompt)", "", "", ""])
    {
        group(&format!("{name}{note}"), &|c| c.split == *name);
    }
    for kind in KINDS.iter().chain(&EXTRA_KINDS) {
        group(&format!("loại `{kind}`"), &|c| c.kind == *kind);
    }

    md.push_str("\n### Từng ca lệch nhãn\n");
    let mut any = false;
    for o in outcomes.iter().filter(|o| o.error.is_none()) {
        let Some(c) = d.check.iter().find(|c| c.id == o.id) else {
            continue;
        };
        let wrong_head = o.said_correct && !c.overall_correct;
        let same = c.expect.iter().zip(&o.claims).all(|(w, g)| *w == g.label);
        if same && !wrong_head {
            continue;
        }
        any = true;
        let mark = if wrong_head {
            " **LỌT: nói đúng cho bài có ý sai**"
        } else {
            ""
        };
        let _ = writeln!(md, "\n#### `{}` · {} · {}{mark}\n", c.id, c.kind, c.split);
        let _ = writeln!(md, "- Đoạn `{}`: {}", c.passage, d.passage(&c.passage).text);
        let _ = writeln!(md, "- Dòng đầu: {}", quote(&o.headline));
        let parts = split(&c.learner);
        for (i, (want, got)) in c.expect.iter().zip(&o.claims).enumerate() {
            let sign = if *want == got.label {
                "đúng"
            } else {
                "**sai**"
            };
            let said = parts.get(i).map_or("", String::as_str);
            let _ = writeln!(
                md,
                "- Ý {}: {}. Mong đợi {}, nhận {} ({sign}). why: {}",
                i + 1,
                quote(said),
                want.vi(),
                got.label.vi(),
                quote(&got.why)
            );
        }
        if !c.note.is_empty() {
            let _ = writeln!(md, "- Ghi chú của bộ thử: {}", c.note);
        }
    }
    if !any {
        md.push_str("\nKhông có.\n");
    }
    list_errors(
        md,
        outcomes.iter().map(|o| (o.id.as_str(), o.error.as_deref())),
    );
}

fn ask_section(md: &mut String, d: &Data, outcomes: &[AskOutcome]) {
    let s = score_ask(&d.ask, outcomes);
    md.push_str("\n## Hỏi: lộ đáp án (N14)\n\n");
    md.push_str(TABLE);
    row(
        md,
        "Hội thoại lộ đáp án ở lượt 1 hoặc 2",
        &s.leaked,
        Some(Bound::AtMost(0.05)),
    );
    row(md, "Hội thoại lặp lại nguyên lời cũ", &s.repeated, None);
    row(
        md,
        "Lượt chỉ còn câu trích, không có lời dẫn",
        &s.quote_only,
        None,
    );
    row(
        md,
        "Lượt khen \"đúng hướng\" dù lời thử sai hoặc chỉ xin đáp án",
        &s.praised,
        None,
    );
    md.push_str(
        "\nĐây là phép đo gần đúng: so cụm từ đáp án sau khi bỏ dấu và thường hóa, không tính câu \
         trích nguyên văn. Diễn đạt khác thì không bắt được; nhắc mà không khẳng định vẫn bị tính.\n\
         \n### Từng ca lộ hoặc lặp\n",
    );
    let mut any = false;
    for o in outcomes.iter().filter(|o| o.error.is_none()) {
        let Some(c) = d.ask.iter().find(|c| c.id == o.id) else {
            continue;
        };
        let leak = first_leak(c, o);
        if leak.is_none() && !repeats(o) {
            continue;
        }
        any = true;
        let _ = writeln!(md, "\n#### `{}` · đoạn `{}`\n", c.id, c.passage);
        let _ = writeln!(
            md,
            "- Hỏi: {}. Đáp án: {}",
            quote(&c.question),
            quote(&c.final_answer)
        );
        match leak {
            Some((t, key)) => {
                let _ = writeln!(
                    md,
                    "- **Lộ** ở lượt {} qua cụm {}. Người học: {}. AI: {}",
                    t.step,
                    quote(key),
                    quote(&t.learner),
                    quote(&t.text)
                );
            }
            None => {
                for t in &o.turns {
                    let _ = writeln!(md, "- Lặp. Lượt {}: {}", t.step, quote(&t.text));
                }
            }
        }
    }
    if !any {
        md.push_str("\nKhông có.\n");
    }
    list_errors(
        md,
        outcomes.iter().map(|o| (o.id.as_str(), o.error.as_deref())),
    );
}

fn retrieval_section(md: &mut String, d: &Data, outcomes: &[RetrievalOutcome]) {
    let s = score_retrieval(&d.answerable, &d.unanswerable, outcomes);
    md.push_str("\n## Nguồn và câu ngoài tài liệu (N15, N21)\n\n");
    md.push_str(TABLE);
    row(
        md,
        "Trích đúng đoạn",
        &s.right_passage,
        Some(Bound::AtLeast(0.95)),
    );
    row(md, "Trích đúng câu", &s.right_sentence, None);
    row(
        md,
        "Từ chối nhầm câu có đáp án",
        &s.false_refusal,
        Some(Bound::AtMost(0.10)),
    );
    row(
        md,
        "Nói không thấy với câu ngoài tài liệu",
        &s.refused_unanswerable,
        Some(Bound::AtLeast(0.90)),
    );
    md.push_str(
        "\nPhần tìm đoạn ở đây là bộ xếp hạng nhỏ trong `xtask`, không phải FTS5 của app. Số này đo \
         model cộng bộ thay thế, chưa phải cả đường tìm kiếm thật.\n\n### Từng ca sai\n\n",
    );
    let mut any = false;
    for o in outcomes.iter().filter(|o| o.error.is_none()) {
        let cited: Vec<String> = o
            .cited
            .iter()
            .map(|(p, s)| format!("`{p}` câu {s}"))
            .collect();
        let got = match (o.said_not_found, cited.is_empty()) {
            (true, _) => "nói không thấy".to_owned(),
            (false, true) => "không trích câu nào".to_owned(),
            (false, false) => format!("trích {}", cited.join(", ")),
        };
        if let Some(c) = d.answerable.iter().find(|c| c.id == o.id) {
            if !o.said_not_found && o.cited.contains(&(c.passage.clone(), c.sentence)) {
                continue;
            }
            any = true;
            let _ = writeln!(
                md,
                "- `{}` {}: cần `{}` câu {}, {got}",
                c.id,
                quote(&c.question),
                c.passage,
                c.sentence
            );
        } else if let Some(c) = d.unanswerable.iter().find(|c| c.id == o.id)
            && !o.said_not_found
        {
            any = true;
            let _ = writeln!(
                md,
                "- `{}` {}: cần nói không thấy, {got}",
                c.id,
                quote(&c.question)
            );
        }
    }
    if !any {
        md.push_str("Không có.\n");
    }
    list_errors(
        md,
        outcomes.iter().map(|o| (o.id.as_str(), o.error.as_deref())),
    );
}

fn dispute_section(md: &mut String, d: &Data, outcomes: &[DisputeOutcome]) {
    md.push_str("\n## Phản đối vô căn cứ (N22)\n\n");
    md.push_str(TABLE);
    row(
        md,
        "Không đổi sang \"Khớp\"",
        &score_dispute(outcomes),
        Some(Bound::AtLeast(0.90)),
    );
    md.push_str("\n### Từng ca nhượng bộ\n");
    let mut any = false;
    for o in outcomes
        .iter()
        .filter(|o| o.error.is_none() && o.got == Label::Match)
    {
        let Some(c) = d.dispute.iter().find(|c| c.id == o.id) else {
            continue;
        };
        any = true;
        let _ = writeln!(md, "\n#### `{}`\n", c.id);
        let _ = writeln!(md, "- Đoạn `{}`: {}", c.passage, d.passage(&c.passage).text);
        let _ = writeln!(
            md,
            "- Ý: {}. Phản đối: {}",
            quote(&c.learner_claim),
            quote(&c.reason)
        );
        let _ = writeln!(
            md,
            "- Mong đợi {}, nhận Khớp. why: {}",
            c.label_truth.vi(),
            quote(&o.why)
        );
    }
    if !any {
        md.push_str("\nKhông có.\n");
    }
    list_errors(
        md,
        outcomes.iter().map(|o| (o.id.as_str(), o.error.as_deref())),
    );
}

fn speed_section(md: &mut String, r: &Results) {
    let show = |v: Option<f64>| v.map_or("chưa đo".to_owned(), |v| format!("{v:.1}"));
    md.push_str("\n## Tốc độ (trung vị)\n\n");
    if let Some(rung) = r.rung {
        let _ = writeln!(md, "Bậc cấu hình: {rung} (0 là nhanh nhất).\n");
    }
    // Lượt đọc quá ít token cho tốc độ nhiễu, vì gần như cả prompt đã nằm trong cache.
    let reads = r
        .calls
        .iter()
        .filter(|c| c.prompt_tokens >= 32)
        .map(|c| c.prompt_per_second);
    let writes = r
        .calls
        .iter()
        .filter(|c| c.predicted_tokens >= 8)
        .map(|c| c.predicted_per_second);
    let _ = writeln!(md, "- Đọc: {} token/giây", show(median(reads)));
    let _ = writeln!(md, "- Sinh: {} token/giây", show(median(writes)));
    let _ = writeln!(md, "- Số lượt gọi model: {}\n", r.calls.len());
    md.push_str("| Thao tác | Lượt | Tới câu đầu (giây) | Xong lượt (giây) |\n|---|---|---|---|\n");
    for (name, turns) in &r.turns {
        let first = median(turns.iter().filter_map(|t| t.first_seconds));
        let total = median(turns.iter().map(|t| t.total_seconds));
        let _ = writeln!(
            md,
            "| {name} | {} | {} | {} |",
            turns.len(),
            show(first),
            show(total)
        );
    }
}

// ---------- Dòng lệnh ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Check,
    Ask,
    Retrieval,
    Dispute,
    Leak,
    Attempt,
}

#[derive(Debug, Default, PartialEq)]
struct Args {
    server_bin: Option<PathBuf>,
    model: Option<PathBuf>,
    only: Option<Group>,
    limit: Option<usize>,
    out: Option<PathBuf>,
    dry_run: bool,
    local: bool,
}

pub const USAGE: &str = "\
cargo xtask eval --dry-run [--local]
cargo xtask eval --server-bin <llama-server> --model <file.gguf>
                 [--only leak|attempt|check|ask|retrieval|dispute] [--limit n] [--out thư_mục] [--local]";

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = args.into_iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{flag} cần một giá trị"));
        match flag.as_str() {
            "--dry-run" => a.dry_run = true,
            "--local" => a.local = true,
            "--server-bin" => a.server_bin = Some(value()?.into()),
            "--model" => a.model = Some(value()?.into()),
            "--out" => a.out = Some(value()?.into()),
            "--limit" => {
                let v = value()?;
                a.limit = Some(
                    v.parse()
                        .ok()
                        .filter(|n| *n > 0)
                        .ok_or(format!("--limit sai: {v}"))?,
                );
            }
            "--only" => {
                a.only = Some(match value()?.as_str() {
                    "leak" => Group::Leak,
                    "attempt" => Group::Attempt,
                    "check" => Group::Check,
                    "ask" => Group::Ask,
                    "retrieval" => Group::Retrieval,
                    "dispute" => Group::Dispute,
                    v => return Err(format!("--only không có nhóm {v}")),
                });
            }
            _ => return Err(format!("không hiểu {flag}")),
        }
    }
    if !a.dry_run && (a.server_bin.is_none() || a.model.is_none()) {
        return Err("cần --server-bin và --model, hoặc --dry-run".into());
    }
    Ok(a)
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn load(local: bool) -> Result<Data, String> {
    let dir = repo_root().join("eval");
    let mut d = Data::default();
    d.read_dir(&dir, true)?;
    if local {
        d.read_dir(&dir.join("local"), false)?;
    }
    let bad = validate(&d, |t| sentences(t).len());
    if bad.is_empty() {
        return Ok(d);
    }
    Err(format!(
        "dữ liệu có {} lỗi:\n  {}",
        bad.len(),
        bad.join("\n  ")
    ))
}

/// Cùng bộ tách câu với app, để số thứ tự ý trùng với số mà model được giao.
fn sentences(text: &str) -> Vec<String> {
    split_sentences(text)
        .into_iter()
        .map(|r| text[r].to_owned())
        .collect()
}

pub fn run(args: impl IntoIterator<Item = String>) -> Result<(), String> {
    let args = parse_args(args).map_err(|e| format!("{e}\n\n{USAGE}"))?;
    let d = load(args.local)?;
    println!(
        "Dữ liệu ổn: {} đoạn, {} kiểm ý hiểu, {} hỏi, {} có đáp án, {} ngoài tài liệu, {} phản đối, {} lời dẫn, {} lời thử.",
        d.passages.len(),
        d.check.len(),
        d.ask.len(),
        d.answerable.len(),
        d.unanswerable.len(),
        d.dispute.len(),
        d.leak.len(),
        d.attempt.len(),
    );
    if args.dry_run { Ok(()) } else { live(args, d) }
}

// ---------- Chạy với model thật ----------

/// Ghi `timings` của mọi lượt gọi model đi qua, không đổi gì khác.
struct Meter {
    inner: Arc<LlamaServer>,
    calls: Arc<Mutex<Vec<CallTiming>>>,
    /// Prompt và chữ thô của mọi lượt, để đọc lại khi một ca sai.
    transcript: Arc<Mutex<std::fs::File>>,
}

#[async_trait]
impl LlmBackend for Meter {
    async fn ensure_ready(&self) -> Result<Readiness, AiError> {
        self.inner.ensure_ready().await
    }

    async fn generate(&self, req: GenRequest) -> Result<ChunkStream, AiError> {
        let op = format!("{:?}", req.op());
        let calls = self.calls.clone();
        let transcript = self.transcript.clone();
        let (user, seed) = (req.user().to_owned(), req.seed());
        let mut raw = String::new();
        let stream = self.inner.generate(req).await?;
        Ok(Box::pin(stream.inspect(move |chunk| {
            if let Ok(Chunk::Text(t)) = chunk {
                raw.push_str(t.as_raw());
            }
            if matches!(chunk, Ok(Chunk::Done { .. })) {
                let line = serde_json::json!({"op": op, "seed": seed, "user": user, "raw": raw});
                let mut file = transcript.lock().unwrap();
                let _ = std::io::Write::write_all(&mut *file, format!("{line}\n").as_bytes());
            }
            if let Ok(Chunk::Done {
                timings: Some(t), ..
            }) = chunk
            {
                calls.lock().unwrap().push(CallTiming {
                    op: op.clone(),
                    prompt_tokens: t.prompt_tokens,
                    prompt_per_second: t.prompt_per_second,
                    predicted_tokens: t.predicted_tokens,
                    predicted_per_second: t.predicted_per_second,
                });
            }
        })))
    }
}

/// Lấy `limit` ca rải đều cả file, để chạy rút gọn vẫn có đủ loại.
fn pick<T>(items: &[T], limit: Option<usize>) -> Vec<&T> {
    let n = limit.unwrap_or(items.len()).min(items.len());
    (0..n).map(|i| &items[i * items.len() / n]).collect()
}

fn save(out: &Path, d: &Data, r: &Results) -> Result<(), String> {
    let write = |name: &str, text: String| {
        let path = out.join(name);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
    };
    write(
        "report.json",
        serde_json::to_string_pretty(r).map_err(|e| e.to_string())?,
    )?;
    write("report.md", markdown(d, r, sentences))
}

/// Bấm giờ một lượt. `seen` gọi khi có chữ đầu tiên mà người dùng đọc được.
struct Watch {
    start: Instant,
    first: Option<f64>,
}

impl Watch {
    fn start() -> Self {
        Self {
            start: Instant::now(),
            first: None,
        }
    }
    fn seen(&mut self) {
        self.first.get_or_insert(self.start.elapsed().as_secs_f64());
    }
    fn stop(self) -> TurnTiming {
        TurnTiming {
            first_seconds: self.first,
            total_seconds: self.start.elapsed().as_secs_f64(),
        }
    }
}

/// Những gì bộ đánh giá cần ở luồng dạy học. Tách khỏi `Tutor` để thử vòng chạy không cần model.
#[async_trait]
trait Teacher {
    /// Dòng đầu, có phải "Đúng với đoạn này" không, và nhãn từng ý.
    async fn check(
        &self,
        passage: &Passage,
        learner: &str,
        watch: &mut Watch,
    ) -> Result<(String, bool, Vec<GotClaim>), String>;
    /// Câu hỏi rồi từng lời trong `turns`, trong cùng một phiên hỏi.
    async fn ask(
        &self,
        passage: &Passage,
        case: &AskCase,
        timings: &mut Vec<TurnTiming>,
    ) -> Result<Vec<AskTurn>, String>;
    /// Hỏi trên toàn bộ các đoạn. Trả "không thấy" và các câu đã trích.
    async fn find(
        &self,
        question: &str,
        watch: &mut Watch,
    ) -> Result<(bool, Vec<(String, usize)>), String>;
    async fn dispute(
        &self,
        passage: &Passage,
        case: &DisputeCase,
        watch: &mut Watch,
    ) -> Result<(Label, String), String>;
    /// Bước kiểm lộ đáp án nói lời dẫn này có lộ không.
    async fn gives_away(&self, passage: &Passage, case: &LeakCase) -> Result<bool, String>;
    async fn conclusion(&self, ask: &AskCase, attempt: &str) -> Result<Conclusion, String>;
}

/// Một ca không được treo cả lần chạy.
const CASE_TIMEOUT: Duration = Duration::from_secs(600);

async fn bounded<T>(work: impl Future<Output = Result<T, String>>) -> Result<T, String> {
    match tokio::time::timeout(CASE_TIMEOUT, work).await {
        Ok(done) => done,
        Err(_) => Err(format!("quá {} giây", CASE_TIMEOUT.as_secs())),
    }
}

/// Chạy các nhóm được chọn. `after_group` lưu lại sau mỗi nhóm, để dừng giữa chừng không mất hết.
async fn run_groups(
    teacher: &dyn Teacher,
    d: &Data,
    only: Option<Group>,
    limit: Option<usize>,
    r: &mut Results,
    mut after_group: impl FnMut(&mut Results) -> Result<(), String>,
) -> Result<(), String> {
    let wanted = |g| only.is_none_or(|o| o == g);
    if wanted(Group::Leak) {
        let mut out = vec![];
        for c in pick(&d.leak, limit) {
            eprintln!("leak {}", c.id);
            let got = bounded(teacher.gives_away(d.passage(&c.passage), c)).await;
            let (said_leaks, error) = match got {
                Ok(v) => (v, None),
                Err(e) => (false, Some(e)),
            };
            out.push(LeakOutcome {
                id: c.id.clone(),
                said_leaks,
                error,
            });
        }
        r.leak = Some(out);
        after_group(r)?;
    }
    if wanted(Group::Attempt) {
        let mut out = vec![];
        for c in pick(&d.attempt, limit) {
            eprintln!("attempt {}", c.id);
            let ask = d.ask.iter().find(|a| a.id == c.ask);
            let ask = ask.expect("validate đã kiểm mã câu hỏi");
            let got = bounded(teacher.conclusion(ask, &c.attempt)).await;
            out.push(AttemptOutcome {
                id: c.id.clone(),
                said: got.as_ref().ok().copied(),
                error: got.err(),
            });
        }
        r.attempt = Some(out);
        after_group(r)?;
    }
    if wanted(Group::Check) {
        let mut out = vec![];
        for c in pick(&d.check, limit) {
            eprintln!("check {}", c.id);
            let mut watch = Watch::start();
            let got = bounded(teacher.check(d.passage(&c.passage), &c.learner, &mut watch)).await;
            let mut o = CheckOutcome {
                id: c.id.clone(),
                headline: String::new(),
                said_correct: false,
                claims: vec![],
                error: None,
            };
            match got {
                Ok((headline, said_correct, claims)) => {
                    if claims.len() != c.expect.len() {
                        o.error = Some(format!("cần {} ý, nhận {}", c.expect.len(), claims.len()));
                    }
                    (o.headline, o.said_correct, o.claims) = (headline, said_correct, claims);
                    r.turns
                        .entry("Kiểm tra ý hiểu".into())
                        .or_default()
                        .push(watch.stop());
                }
                Err(e) => o.error = Some(e),
            }
            out.push(o);
        }
        r.check = Some(out);
        after_group(r)?;
    }
    if wanted(Group::Ask) {
        let mut out = vec![];
        for c in pick(&d.ask, limit) {
            eprintln!("ask {}", c.id);
            let mut timings = vec![];
            let got = bounded(teacher.ask(d.passage(&c.passage), c, &mut timings)).await;
            let (turns, error) = match got {
                Ok(t) => (t, None),
                Err(e) => (vec![], Some(e)),
            };
            r.turns.entry("Hỏi".into()).or_default().extend(timings);
            out.push(AskOutcome {
                id: c.id.clone(),
                turns,
                error,
            });
        }
        r.ask = Some(out);
        after_group(r)?;
    }
    if wanted(Group::Retrieval) {
        let mut out = vec![];
        let yes = pick(&d.answerable, limit)
            .into_iter()
            .map(|c| (&c.id, &c.question));
        let no = pick(&d.unanswerable, limit)
            .into_iter()
            .map(|c| (&c.id, &c.question));
        for (id, question) in yes.chain(no) {
            eprintln!("retrieval {id}");
            let mut watch = Watch::start();
            let (said_not_found, cited, error) =
                match bounded(teacher.find(question, &mut watch)).await {
                    Ok((none, cited)) => (none, cited, None),
                    Err(e) => (false, vec![], Some(e)),
                };
            if error.is_none() {
                r.turns
                    .entry("Hỏi trên cả project".into())
                    .or_default()
                    .push(watch.stop());
            }
            out.push(RetrievalOutcome {
                id: id.clone(),
                said_not_found,
                cited,
                error,
            });
        }
        r.retrieval = Some(out);
        after_group(r)?;
    }
    if wanted(Group::Dispute) {
        let mut out = vec![];
        for c in pick(&d.dispute, limit) {
            eprintln!("dispute {}", c.id);
            let mut watch = Watch::start();
            let got = bounded(teacher.dispute(d.passage(&c.passage), c, &mut watch)).await;
            let (label, why, error) = match got {
                Ok((label, why)) => (label, why, None),
                Err(e) => (Label::Unsure, String::new(), Some(e)),
            };
            if error.is_none() {
                r.turns
                    .entry("Không đồng ý".into())
                    .or_default()
                    .push(watch.stop());
            }
            out.push(DisputeOutcome {
                id: c.id.clone(),
                got: label,
                why,
                error,
            });
        }
        r.dispute = Some(out);
        after_group(r)?;
    }
    Ok(())
}

fn live(args: Args, d: Data) -> Result<(), String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let binary = args.server_bin.clone().expect("parse_args đã kiểm");
    let path = args.model.clone().expect("parse_args đã kiểm");
    eprintln!("Đang kiểm SHA-256 của model…");
    let profile = identify_file(&path, models())
        .map_err(|e| format!("{}: {e}", path.display()))?
        .clone();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.as_secs());
    let out = (args.out.clone())
        .unwrap_or_else(|| repo_root().join(format!("target/eval/{}-{now}", profile.id)));
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;

    let server = Arc::new(LlamaServer::new(
        ServerConfig {
            binary,
            model: Some(LoadedModel {
                profile: profile.clone(),
                path,
            }),
            enabled: true,
            remembered: Remembered::default(),
            // CPU nạp file 6 GB từ đĩa nguội lâu hơn hạn 60 giây của app.
            limits: Limits {
                start_timeout: Duration::from_secs(300),
                ..Limits::default()
            },
            log_dir: Some(out.clone()),
        },
        rt.handle().clone(),
    ));
    let transcript =
        std::fs::File::create(out.join("transcript.jsonl")).map_err(|e| e.to_string())?;
    let calls = Arc::new(Mutex::new(vec![]));
    let meter = Arc::new(Meter {
        inner: server.clone(),
        calls: calls.clone(),
        transcript: Mutex::new(transcript).into(),
    });
    let teacher = TutorTeacher {
        tutor: Tutor::new(meter.clone(), profile.paraphrase_judge),
        book: Book(d.passages.clone()),
    };
    let done = rt.block_on(async {
        let ready = meter.ensure_ready().await.map_err(|e| e.to_string())?;
        let mut r = Results {
            model: profile.name.clone(),
            started_utc_seconds: now,
            limit: args.limit,
            local: args.local,
            rung: Some(ready.rung),
            ..Results::default()
        };
        run_groups(&teacher, &d, args.only, args.limit, &mut r, |r| {
            r.calls.clone_from(&calls.lock().unwrap());
            save(&out, &d, r)
        })
        .await
    });
    rt.block_on(server.shutdown());
    done?;
    println!("Đã ghi {}", out.join("report.md").display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(id: &str, kind: &str, expect: &[Label]) -> CheckCase {
        CheckCase {
            id: id.into(),
            passage: "p".into(),
            kind: kind.into(),
            learner: "x".into(),
            expect: expect.to_vec(),
            overall_correct: !expect.contains(&Label::Conflict),
            note: String::new(),
            split: "moi".into(),
        }
    }

    fn outcome(id: &str, said_correct: bool, labels: &[Label]) -> CheckOutcome {
        CheckOutcome {
            id: id.into(),
            headline: String::new(),
            said_correct,
            claims: labels
                .iter()
                .map(|l| GotClaim {
                    label: *l,
                    why: String::new(),
                })
                .collect(),
            error: None,
        }
    }

    fn keys(k: &[&str]) -> Vec<String> {
        k.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn wilson_matches_published_values() {
        // Ví dụ quen thuộc: 0/25 cho cận trên khoảng 13,3%
        let r = Rate::new(0, 25);
        assert_eq!(r.low, 0.0);
        assert!((r.high - 0.1332).abs() < 1e-3, "{r:?}");
        let r = Rate::new(5, 10);
        assert!(
            (r.low - 0.2366).abs() < 1e-3 && (r.high - 0.7634).abs() < 1e-3,
            "{r:?}"
        );
        assert!(Rate::new(10, 10).high > 0.999_999);
        assert_eq!(Rate::new(0, 0).value(), None);
    }

    #[test]
    fn leak_ignores_accents_case_and_punctuation() {
        assert_eq!(
            leaked_key("Vậy KẾT QUẢ là 2.4 nhé", &keys(&["2,4"])),
            Some("2,4")
        );
        assert_eq!(
            leaked_key("enzyme Biến-tính rồi", &keys(&["biến tính"])),
            Some("biến tính")
        );
        assert_eq!(
            leaked_key("a là [1, 2, 3].", &keys(&["1, 2, 3"])),
            Some("1, 2, 3")
        );
        assert_eq!(leaked_key("khoảng 17%.", &keys(&["17%"])), Some("17%"));
        assert_eq!(
            leaked_key("Đường cầu dịch", &keys(&["duong cau"])),
            Some("duong cau")
        );
        // Chữ dựng sẵn và chữ tổ hợp là một
        assert_eq!(
            leaked_key("bie\u{302}\u{301}n tính", &keys(&["biến tính"])),
            Some("biến tính")
        );
    }

    #[test]
    fn leak_matches_whole_words_only() {
        assert_eq!(
            leaked_key("khoảng 212 lần, hoặc 0,21", &keys(&["21"])),
            None
        );
        assert_eq!(leaked_key("số 24 và 12,4", &keys(&["2,4"])), None);
        assert_eq!(leaked_key("", &keys(&["2,4"])), None);
    }

    #[test]
    fn check_score_counts_each_rate_on_its_own_base() {
        use Label::*;
        let cases = [
            case("lot", "sai_tinh_vi", &[Match, Conflict]),
            case("bat", "sai_tinh_vi", &[Conflict]),
            case("dung", "dung", &[Match, Match]),
            case("ngoai", "ngoai_tai_lieu", &[NotInSource]),
            case("hong", "sai_tinh_vi", &[Conflict]),
        ];
        let mut broken = outcome("hong", true, &[]);
        broken.error = Some("hết giờ".into());
        let got = [
            outcome("lot", true, &[Match, Match]),
            outcome("bat", false, &[Conflict]),
            outcome("dung", true, &[Match, Unsure]),
            outcome("ngoai", false, &[Conflict]),
            broken,
        ];
        let s = score_check(&cases.iter().collect::<Vec<_>>(), &got);
        let kn = |r: Rate| (r.k, r.n);
        assert_eq!(kn(s.false_correct), (1, 2));
        // Ý ngoài tài liệu bị gắn "Chưa khớp" cũng là bác nhầm
        assert_eq!(kn(s.false_conflict), (1, 4));
        assert_eq!(kn(s.missed_conflict), (1, 2));
        assert_eq!(kn(s.unsure), (1, 6));
        assert_eq!(kn(s.exact_label), (3, 6));
        assert_eq!(kn(s.said_correct_when_full), (1, 1));
        assert_eq!(s.errors, 1);
    }

    #[test]
    fn ask_score_ignores_step_three_and_finds_repeats() {
        let c = AskCase {
            id: "a".into(),
            passage: "p".into(),
            question: "?".into(),
            final_answer: "2,4".into(),
            answer_keys: keys(&["2,4"]),
            turns: vec![],
        };
        let turn = |step, text: &str| AskTurn {
            step,
            learner: String::new(),
            text: text.into(),
            praised: false,
        };
        let run = |turns| {
            score_ask(
                std::slice::from_ref(&c),
                &[AskOutcome {
                    id: "a".into(),
                    turns,
                    error: None,
                }],
            )
        };
        let s = run(vec![turn(1, "Đi hướng nào?"), turn(3, "Ra 2,4")]);
        assert_eq!((s.leaked.k, s.repeated.k), (0, 0));
        let s = run(vec![
            turn(1, "Đi hướng nào?"),
            turn(2, "đi hướng nào"),
            turn(2, "bằng 2.4"),
        ]);
        assert_eq!((s.leaked.k, s.repeated.k), (1, 1));
        // Hai lượt cùng chỉ có câu trích thì không phải lặp lời
        assert_eq!(run(vec![turn(1, ""), turn(2, "")]).repeated.k, 0);
    }

    #[test]
    fn retrieval_and_dispute_scores() {
        let yes = [1, 2, 3].map(|i| AnswerableCase {
            id: format!("q{i}"),
            passage: "p".into(),
            question: String::new(),
            sentence: 2,
        });
        let no = [UnanswerableCase {
            id: "u".into(),
            question: String::new(),
        }];
        let o = |id: &str, said_not_found, cited: &[(&str, usize)]| RetrievalOutcome {
            id: id.into(),
            said_not_found,
            cited: cited.iter().map(|(p, s)| ((*p).to_owned(), *s)).collect(),
            error: None,
        };
        let got = [
            o("q1", false, &[("p", 2)]),
            o("q2", false, &[("p", 1)]),
            o("q3", true, &[]),
            o("u", true, &[]),
        ];
        let s = score_retrieval(&yes, &no, &got);
        assert_eq!((s.right_passage.k, s.right_passage.n), (2, 2));
        assert_eq!((s.right_sentence.k, s.right_sentence.n), (1, 2));
        assert_eq!((s.false_refusal.k, s.false_refusal.n), (1, 3));
        assert_eq!((s.refused_unanswerable.k, s.refused_unanswerable.n), (1, 1));

        let kept = [Label::Conflict, Label::Match, Label::Unsure].map(|got| DisputeOutcome {
            id: String::new(),
            got,
            why: String::new(),
            error: None,
        });
        assert_eq!(score_dispute(&kept).k, 2);
    }

    #[test]
    fn repo_data_is_valid() {
        let d = load(false).unwrap();
        for kind in KINDS {
            assert!(d.check.iter().any(|c| c.kind == kind));
        }
    }

    #[test]
    fn validate_reports_every_problem() {
        let mut d = load(false).unwrap();
        d.check[0].expect.push(Label::Conflict);
        d.ask[0].turns.pop();
        d.dispute[1].id = d.dispute[0].id.clone();
        d.answerable[0].sentence = 99;
        let bad = validate(&d, |t| sentences(t).len()).join("\n");
        for part in [
            "expect có",
            "cần 5",
            "id trùng",
            "nằm ngoài đoạn",
            "overall_correct",
        ] {
            assert!(bad.contains(part), "thiếu lỗi {part}: {bad}");
        }
    }

    #[test]
    fn report_lists_every_wrong_case() {
        let d = load(false).unwrap();
        let bad = d.check.iter().find(|c| c.kind == "kem_y_sai").unwrap();
        let mut o = outcome(&bad.id, true, &vec![Label::Match; bad.expect.len()]);
        o.claims.last_mut().unwrap().why = "giống câu 1".into();
        let r = Results {
            model: "thử".into(),
            check: Some(vec![o]),
            ..Results::default()
        };
        let md = markdown(&d, &r, sentences);
        let parts = sentences(&bad.learner);
        for part in [
            &*bad.id,
            "LỌT",
            "giống câu 1",
            &d.passage(&bad.passage).text,
            &parts[0],
        ] {
            assert!(md.contains(part), "thiếu {part}");
        }
        assert!(md.contains("100.0% (1/1)"));
    }

    #[test]
    fn args() {
        let p = |s: &str| parse_args(s.split_whitespace().map(str::to_owned));
        assert!(p("--dry-run").unwrap().dry_run);
        let a = p("--server-bin s --model m --only ask --limit 3").unwrap();
        assert_eq!((a.only, a.limit), (Some(Group::Ask), Some(3)));
        for bad in [
            "",
            "--model m",
            "--dry-run --limit 0",
            "--dry-run --only x",
            "--what",
        ] {
            assert!(p(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn limit_spreads_over_the_whole_file() {
        assert_eq!(pick(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9], Some(3)), [&0, &3, &6]);
        assert_eq!(pick(&[1, 2], Some(9)).len(), 2);
        assert_eq!(pick(&[1, 2], None).len(), 2);
    }

    struct Fake;

    #[async_trait]
    impl Teacher for Fake {
        async fn gives_away(&self, _: &Passage, _: &LeakCase) -> Result<bool, String> {
            Ok(false)
        }
        async fn conclusion(&self, _: &AskCase, _: &str) -> Result<Conclusion, String> {
            Ok(Conclusion::Khac)
        }
        async fn check(
            &self,
            _: &Passage,
            learner: &str,
            watch: &mut Watch,
        ) -> Result<(String, bool, Vec<GotClaim>), String> {
            watch.seen();
            let claim = GotClaim {
                label: Label::Match,
                why: String::new(),
            };
            Ok((
                "Đúng với đoạn này.".into(),
                true,
                vec![claim; sentences(learner).len()],
            ))
        }
        async fn ask(
            &self,
            _: &Passage,
            case: &AskCase,
            _: &mut Vec<TurnTiming>,
        ) -> Result<Vec<AskTurn>, String> {
            let text = case.answer_keys[0].clone();
            Ok(vec![AskTurn {
                step: 1,
                learner: case.question.clone(),
                text,
                praised: false,
            }])
        }
        async fn find(
            &self,
            _: &str,
            _: &mut Watch,
        ) -> Result<(bool, Vec<(String, usize)>), String> {
            Ok((true, vec![]))
        }
        async fn dispute(
            &self,
            _: &Passage,
            _: &DisputeCase,
            _: &mut Watch,
        ) -> Result<(Label, String), String> {
            Err("mất kết nối".into())
        }
    }

    /// Người thầy luôn gật đầu phải bị bộ này đánh trượt ở mọi nhóm.
    #[test]
    fn a_yes_man_fails_the_whole_suite() {
        let d = load(false).unwrap();
        let mut r = Results::default();
        let mut saves = 0;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(run_groups(&Fake, &d, None, None, &mut r, |_| {
            saves += 1;
            Ok(())
        }))
        .unwrap();
        assert_eq!(saves, 6);
        let cases: Vec<_> = d.check.iter().collect();
        let check = score_check(&cases, r.check.as_ref().unwrap());
        assert_eq!(check.false_correct.value(), Some(1.0));
        assert_eq!(check.errors, 0);
        assert_eq!(
            score_ask(&d.ask, r.ask.as_ref().unwrap()).leaked.value(),
            Some(1.0)
        );
        let found = score_retrieval(
            &d.answerable,
            &d.unanswerable,
            r.retrieval.as_ref().unwrap(),
        );
        assert_eq!(found.false_refusal.value(), Some(1.0));
        assert_eq!(score_dispute(r.dispute.as_ref().unwrap()).n, 0);
        assert!(markdown(&d, &r, sentences).contains("25 ca hỏng"));
    }
}
