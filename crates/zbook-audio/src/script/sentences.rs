//! Từ các khối của từng trang thành danh sách câu để đọc: tách đoạn, nối qua cột và trang, nhận tiêu đề, tách câu.

use super::page::{Page, Rect, Token, median};
use super::regions::{Block, Kind, Label};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::LazyLock;

/// Một khoảng ký tự trong `text` của một trang.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub page: u32,
    pub chars: Range<u32>,
}

/// Một từ trong câu, và mọi chỗ của nó trên trang: từ bị gạch nối cuối dòng có hai chỗ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    pub spans: Vec<Span>,
}

/// Nghỉ sau câu. Thứ tự từ ngắn tới dài.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pause {
    Sentence,
    Paragraph,
    Section,
    Chapter,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sentence {
    pub words: Vec<Word>,
    pub pause: Pause,
    /// 0: thân bài. 1: tên chương. Từ 2: tên mục.
    pub head: u8,
}

impl Sentence {
    pub fn text(&self) -> String {
        let words: Vec<&str> = self.words.iter().map(|w| w.text.as_str()).collect();
        words.join(" ")
    }

    /// Chỗ bắt đầu trên trang. Câu nào cũng có ít nhất một từ.
    pub fn start(&self) -> (u32, u32) {
        let first = self.words.iter().find_map(|w| w.spans.first());
        first.map_or((0, 0), |s| (s.page, s.chars.start))
    }

    pub fn last_page(&self) -> u32 {
        let pages = self.words.iter().flat_map(|w| &w.spans).map(|s| s.page);
        pages.max().unwrap_or(0)
    }
}

/// Điều phải biết về cả cuốn sách trước khi tách câu.
#[derive(Clone, Debug, Default)]
pub struct Book {
    /// Cỡ chữ của thân bài.
    pub body: f32,
    /// Số lần gặp mỗi từ, chữ thường và bỏ dấu câu ở hai đầu.
    vocab: HashMap<String, u32>,
    /// Số lần gặp mỗi từ ở dạng viết thường.
    lower: HashMap<String, u32>,
}

impl Book {
    pub fn learn<'a>(pages: impl IntoIterator<Item = &'a Page>) -> Self {
        let mut book = Self::default();
        let mut sizes: HashMap<i32, usize> = HashMap::new();
        for w in pages.into_iter().flat_map(|p| &p.tokens) {
            *sizes.entry((w.size * 2.0).round() as i32).or_default() += w.text.chars().count();
            let core = bare(&w.text);
            if core.is_empty() {
                continue;
            }
            *book.vocab.entry(core.to_lowercase()).or_default() += 1;
            if w.text.starts_with(char::is_lowercase) {
                *book.lower.entry(core.to_owned()).or_default() += 1;
            }
        }
        // Bằng nhau thì lấy cỡ nhỏ, để kết quả không đổi giữa hai lần chạy
        let most = sizes.into_iter().max_by_key(|&(size, n)| (n, -size));
        book.body = most.map_or(10.0, |(size, _)| size as f32 / 2.0).max(1.0);
        book
    }

    fn seen(&self, word: &str) -> u32 {
        self.vocab.get(word).copied().unwrap_or(0)
    }
}

fn bare(word: &str) -> &str {
    word.trim_matches(|c: char| !c.is_alphanumeric() && c != '_')
}

fn pattern(p: &str) -> Regex {
    Regex::new(p).expect("mẫu cố định")
}

fn any_case(p: &str) -> Regex {
    RegexBuilder::new(p)
        .case_insensitive(true)
        .build()
        .expect("mẫu cố định")
}

static BULLET: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(\(\d{1,2}\)\.|[-–—•·▪■❖✓➢+*]|\(?\d{1,2}[.)]|\(?[a-zđ][.)])$"));
static ENDED: LazyLock<Regex> = LazyLock::new(|| pattern(r#"[.!?…:;][)”"’\]]*$"#));
static NOT_TITLE_END: LazyLock<Regex> = LazyLock::new(|| pattern(r#"[.,;:!?…][)”"’]*$"#));
static WORDY: LazyLock<Regex> = LazyLock::new(|| pattern(r"[^\W\d_]{2}"));
static LETTER_FIRST: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^[(“"\[]?[^\W\d_]"#));
pub(super) const CHAPTER: &str =
    r"^(chương|chapter|phần|part|bài|phụ lục|appendix)\s+([\dIVXLC]+|[A-Z])\b";
static CHAPTER_START: LazyLock<Regex> = LazyLock::new(|| any_case(CHAPTER));
static CHAPTER_ONLY: LazyLock<Regex> = LazyLock::new(|| any_case(&format!(r"{CHAPTER}\W*$")));
static NUMBER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(\d+(?:\.\d+)*)\.?\s"));
static FRONT: LazyLock<Regex> = LazyLock::new(|| {
    any_case(concat!(
        r"^(lời nói đầu|lời mở đầu|mở đầu|lời cảm ơn|kết luận|preface|introduction|foreword|conclusion|epilogue",
        r"|acknowledge?ments?|giới thiệu)$"
    ))
});
static STOP: LazyLock<Regex> = LazyLock::new(|| pattern(r#"([.!?…。]+)([)”"’\]»]*)$"#));
static DOTTED: LazyLock<Regex> = LazyLock::new(|| pattern(r"\w\.\w"));

/// Viết tắt kết thúc bằng dấu chấm mà câu chưa hết.
const SHORT: &[&str] = &[
    "mr", "mrs", "ms", "dr", "prof", "st", "vs", "etc", "e.g", "i.e", "cf", "al", "fig", "figs",
    "eq", "eqs", "sec", "ch", "no", "vol", "pp", "p", "ed", "eds", "inc", "ltd", "co", "jr", "sr",
    "approx", "resp", "dept", "univ", "thm", "def", "lem", "cor", "prop", "ref", "refs", "ts",
    "ths", "pgs", "gs", "bs", "ks", "cn", "tp", "q", "nxb", "tr", "v.v", "đ/c", "stt", "vd", "tk",
    "cv", "ncs", "pgs.ts", "gs.ts", "ths.bs", "tp.hcm",
];

/// Phần đứng riêng bị bỏ, và câu chạy xuyên qua nó.
#[derive(Clone, Debug)]
struct Hole {
    /// Đứng trước từ thứ mấy của đoạn.
    at: usize,
    words: Vec<Token>,
}

struct Paragraph {
    words: Vec<Token>,
    holes: Vec<Hole>,
    head: bool,
    /// Model coi là tên sách hoặc tên chương.
    doc_title: bool,
    body: bool,
    /// Khối cuối cùng đã nối vào.
    block: (usize, usize),
    x0: f32,
}

/// Loại nào ngoài thân bài cũng được đọc.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    /// Chú thích cuối trang và ghi chú bên lề.
    pub notes: bool,
}

impl Choice {
    pub(super) fn reads(self, kind: Kind) -> bool {
        match kind {
            Kind::Body => true,
            Kind::Footnote | Kind::Margin => self.notes,
            _ => false,
        }
    }
}

/// Câu của một dãy trang liền nhau, theo thứ tự đọc.
///
/// Đoạn cuối của trang cuối có thể còn nối sang trang sau: chỉ câu nào [`Sentence::last_page`] nhỏ hơn trang cuối mới
/// chắc chắn không đổi khi có thêm trang.
pub fn sentences(pages: &[(&Page, Vec<Block>)], book: &Book, choice: Choice) -> Vec<Sentence> {
    let paragraphs = paragraphs(pages, book, choice);
    let mut out: Vec<Sentence> = Vec::new();
    for p in paragraphs {
        let words = join(&p.words, &p.holes, book);
        if p.head {
            heading(&mut out, words, &p, book);
        } else {
            split(&mut out, words, book);
        }
    }
    out
}

fn paragraphs(pages: &[(&Page, Vec<Block>)], book: &Book, choice: Choice) -> Vec<Paragraph> {
    let mut out: Vec<Paragraph> = Vec::new();
    // Thứ chen giữa hai khối thân bài gần nhất
    let mut between: Option<Kind> = None;
    let mut formulas: Vec<Token> = Vec::new();
    for (page_at, (page, blocks)) in pages.iter().enumerate() {
        for (block_at, block) in blocks.iter().enumerate() {
            let tokens = || block.words.iter().map(|&i| page.tokens[i].clone());
            if !choice.reads(block.kind) {
                match block.kind {
                    Kind::Formula => {
                        between = Some(Kind::Formula);
                        formulas.extend(tokens());
                    }
                    Kind::Table | Kind::Code if between != Some(Kind::Formula) => {
                        between = Some(block.kind)
                    }
                    _ => {}
                }
                continue;
            }
            let title = block.label.is_title();
            let doc_title = block.label == Label::DocTitle;
            let body = block.label.is_body() && block.kind == Kind::Body;
            let here = (page_at, block_at);
            for words in big_start(split_block(tokens().collect(), title), book.body) {
                let text = plain(&words);
                if !text.contains(|c: char| c.is_alphanumeric()) {
                    continue;
                }
                let head = block.kind == Kind::Body
                    && (title || looks_like_heading(&words, &text, book.body));
                let x0 = words
                    .iter()
                    .map(|w| w.rect[0])
                    .fold(f32::INFINITY, f32::min);
                let hole = (!formulas.is_empty()).then(|| std::mem::take(&mut formulas));
                let joins = out.last().is_some_and(|prev| {
                    !head && body && continues(prev, here, &words, &text, x0, between)
                });
                between = None;
                if let Some(prev) = out.last_mut().filter(|_| joins) {
                    prev.holes.extend(hole.map(|words| Hole {
                        at: prev.words.len(),
                        words,
                    }));
                    prev.words.extend(words);
                    prev.block = here;
                    prev.x0 = x0;
                    continue;
                }
                // Công thức khép lại câu trước, không mở câu sau
                if let (Some(prev), Some(words)) = (out.last_mut().filter(|p| !p.head), hole) {
                    prev.holes.push(Hole {
                        at: prev.words.len(),
                        words,
                    });
                }
                out.push(Paragraph {
                    words,
                    holes: Vec::new(),
                    head,
                    doc_title,
                    body,
                    block: here,
                    x0,
                });
            }
        }
    }
    if let (Some(prev), false) = (out.last_mut().filter(|p| !p.head), formulas.is_empty()) {
        prev.holes.push(Hole {
            at: prev.words.len(),
            words: formulas,
        });
    }
    out
}

fn plain(words: &[Token]) -> String {
    let words: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
    words.join(" ")
}

/// Đoạn này có nối tiếp đoạn trước không: qua cột, qua trang, qua hình hay công thức.
fn continues(
    prev: &Paragraph,
    here: (usize, usize),
    words: &[Token],
    text: &str,
    x0: f32,
    between: Option<Kind>,
) -> bool {
    let (Some(last), Some(first)) = (prev.words.last(), words.first()) else {
        return false;
    };
    if prev.head || !prev.body || BULLET.is_match(&first.text) || ENDED.is_match(&last.text) {
        return false;
    }
    let small = text
        .trim_start_matches(['(', '“', '"', '['])
        .starts_with(char::is_lowercase);
    let new_page = last.page != first.page;
    if !LETTER_FIRST.is_match(text) || !(small || new_page || prev.block != here) {
        return false;
    }
    match between {
        Some(Kind::Formula) => small,
        None => new_page || text.starts_with(char::is_lowercase) || (prev.x0 - x0).abs() >= 0.05,
        Some(_) => true,
    }
}

struct Row {
    words: Vec<Token>,
    y0: f32,
    y1: f32,
    x0: f32,
    x1: f32,
}

/// Tách đoạn trong một khối: dòng mới thụt đầu, dòng trước kết câu mà còn ngắn, hoặc gạch đầu dòng.
fn split_block(words: Vec<Token>, title: bool) -> Vec<Vec<Token>> {
    let mut rows: Vec<Row> = Vec::new();
    for line in words.chunk_by(|a, b| a.line == b.line) {
        let r = line
            .iter()
            .map(|w| w.rect)
            .reduce(super::page::union)
            .unwrap_or_default();
        let mid = (r[1] + r[3]) / 2.0;
        let same = rows.last().is_some_and(|p| {
            p.y0 <= mid && mid <= p.y1 || r[1] <= (p.y0 + p.y1) / 2.0 && (p.y0 + p.y1) / 2.0 <= r[3]
        });
        match rows.last_mut().filter(|_| same) {
            Some(p) => {
                p.words.extend_from_slice(line);
                (p.y0, p.y1) = (p.y0.min(r[1]), p.y1.max(r[3]));
                (p.x0, p.x1) = (p.x0.min(r[0]), p.x1.max(r[2]));
            }
            None => rows.push(Row {
                words: line.to_vec(),
                y0: r[1],
                y1: r[3],
                x0: r[0],
                x1: r[2],
            }),
        }
    }
    let lefts = || rows.iter().map(|r| r.x0);
    let left = if rows.len() > 2 {
        median(lefts())
    } else {
        lefts().fold(f32::INFINITY, f32::min)
    };
    let right = rows.iter().map(|r| r.x1).fold(0.0, f32::max);
    let width = (right - left).max(1e-6);
    let mut out: Vec<Vec<Token>> = Vec::new();
    let mut before: Option<(Rect, bool)> = None;
    for r in rows {
        let new = before.is_none_or(|(p, ended)| {
            let short = p[2] < right - 0.12 * width;
            let bullet = BULLET.is_match(&r.words[0].text) && (ended || short);
            let indent = r.x0 > left + 0.015 && p[0] < left + 0.012;
            let far = r.y0 - p[3] > 1.2 * (p[3] - p[1]);
            !title && (bullet || ended && (indent || short || far))
        });
        let ended = r.words.last().is_some_and(|w| ENDED.is_match(&w.text));
        before = Some(([r.x0, r.y0, r.x1, r.y1], ended));
        match out.last_mut().filter(|_| !new) {
            Some(p) => p.extend(r.words),
            None => out.push(r.words),
        }
    }
    out
}

/// Tách tên chương chữ to mà model gộp vào đầu đoạn.
fn big_start(paragraphs: Vec<Vec<Token>>, body: f32) -> Vec<Vec<Token>> {
    let mut out = Vec::new();
    for mut words in paragraphs {
        let big = words.iter().take_while(|w| w.size > 1.35 * body).count();
        let letters: usize = words[..big].iter().map(|w| w.text.chars().count()).sum();
        if big > 1 && big < words.len() && big <= 25 && letters > 5 {
            let rest = words.split_off(big);
            out.extend([words, rest]);
        } else {
            out.push(words);
        }
    }
    out
}

/// Đoạn ngắn, không kết câu, và chữ to hơn hẳn, hoặc viết hoa toàn bộ, hoặc in đậm toàn bộ kèm số mục.
fn looks_like_heading(words: &[Token], text: &str, body: f32) -> bool {
    if words.len() > 35
        || NOT_TITLE_END.is_match(text)
        || !WORDY.is_match(text)
        || BULLET.is_match(&words[0].text) && !NUMBER.is_match(text)
    {
        return false;
    }
    let letters = text.chars().filter(|c| c.is_alphabetic()).count().max(1);
    let capitals = text.chars().filter(|c| c.is_uppercase()).count();
    median(words.iter().map(|w| w.size)) > 1.3 * body
        || capitals as f32 > 0.9 * letters as f32 && words.len() >= 3
        || words.iter().all(|w| w.bold) && (NUMBER.is_match(text) || CHAPTER_START.is_match(text))
}

/// 1: chương. Từ 2: mục.
fn level(text: &str, doc_title: bool, size: f32, body: f32) -> u8 {
    let text = text.trim();
    if CHAPTER_START.is_match(text) {
        return 1;
    }
    if let Some(m) = NUMBER.captures(text) {
        return (m[1].matches('.').count() + 1).min(6) as u8;
    }
    if size > body * 1.7
        || doc_title && size >= body * 1.1
        || FRONT.is_match(text) && size > body * 1.25
    {
        return 1;
    }
    if size > body * 1.35 { 2 } else { 3 }
}

/// Từ đã nối, kèm dòng gốc của phần cuối để biết có xuống dòng không.
struct Joined {
    word: Word,
    end: (u32, usize),
}

fn span(t: &Token) -> Span {
    Span {
        page: t.page,
        chars: t.chars.clone(),
    }
}

/// Bỏ gạch nối cuối dòng nếu từ ghép lại có trong sách, và thay công thức đứng riêng bằng chữ.
fn join(words: &[Token], holes: &[Hole], book: &Book) -> Vec<Word> {
    let vietnamese = words.iter().any(|w| w.text.chars().any(is_vietnamese));
    let mut holes = holes.iter().peekable();
    let mut out: Vec<Joined> = Vec::new();
    let formula = |h: &Hole| Joined {
        word: formula(&h.words, vietnamese),
        end: (u32::MAX, 0),
    };
    for (i, w) in words.iter().enumerate() {
        while let Some(h) = holes.next_if(|h| h.at <= i) {
            out.push(formula(h));
        }
        let end = (w.page, w.line);
        if let Some(last) = out
            .last_mut()
            .filter(|l| l.end != end && l.end.0 != u32::MAX)
        {
            let left = &last.word.text;
            let stem = left.strip_suffix(['-', '\u{ad}']);
            if let Some(stem) =
                stem.filter(|s| s.chars().count() >= 2 && s.ends_with(char::is_alphabetic))
                && w.text.starts_with(char::is_lowercase)
            {
                let (whole, hyphened) = (format!("{stem}{}", w.text), format!("{left}{}", w.text));
                let key = |s: &str| {
                    s.trim_end_matches(|c: char| !c.is_alphanumeric())
                        .to_lowercase()
                };
                let whole_wins = book.seen(&key(&whole)) >= book.seen(&key(&hyphened));
                last.word.text = if whole_wins { whole } else { hyphened };
                last.word.spans.push(span(w));
                last.end = end;
                continue;
            }
        }
        out.push(Joined {
            word: Word {
                text: w.text.clone(),
                spans: vec![span(w)],
            },
            end,
        });
    }
    out.extend(holes.map(formula));
    out.into_iter().map(|j| j.word).collect()
}

pub fn is_vietnamese(c: char) -> bool {
    matches!(
        c,
        'ă' | 'â' | 'đ' | 'ê' | 'ô' | 'ơ' | 'ư' | 'Ă' | 'Â' | 'Đ' | 'Ê' | 'Ô' | 'Ơ' | 'Ư'
    ) || ('\u{1ea0}'..='\u{1ef9}').contains(&c)
        || matches!(
            c,
            'à' | 'á'
                | 'ã'
                | 'è'
                | 'é'
                | 'ì'
                | 'í'
                | 'ĩ'
                | 'ò'
                | 'ó'
                | 'õ'
                | 'ù'
                | 'ú'
                | 'ũ'
                | 'ý'
        )
}

static FORMULA_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\(\s*((?:[A-Z]\.?)?\d+(?:[.\-–]\d+)*)\s*[a-z]?\)$"));

/// Đọc "công thức 3.2", tô cả khối công thức.
fn formula(words: &[Token], vietnamese: bool) -> Word {
    let text = plain(words);
    let number = FORMULA_NUMBER
        .captures(text.trim())
        .map(|m| m[1].to_owned());
    let name = if vietnamese {
        "công thức"
    } else {
        "equation"
    };
    let mut spans: Vec<Span> = Vec::new();
    for w in words {
        match spans.last_mut() {
            Some(s)
                if s.page == w.page
                    && w.chars.start >= s.chars.end
                    && w.chars.start - s.chars.end <= 2 =>
            {
                s.chars.end = w.chars.end;
            }
            _ => spans.push(span(w)),
        }
    }
    Word {
        text: number.map_or_else(|| name.to_owned(), |n| format!("{name} {n}")),
        spans,
    }
}

fn heading(out: &mut Vec<Sentence>, words: Vec<Word>, p: &Paragraph, book: &Book) {
    let page = p.words.first().map(|w| w.page);
    let new = Sentence {
        words,
        pause: Pause::Paragraph,
        head: 0,
    };
    // "Chương 3" rồi "Tên chương" ở khối kế tiếp là một tiêu đề
    if let Some(last) = out.last_mut()
        && last.head > 0
        && Some(last.start().0) == page
        && CHAPTER_ONLY.is_match(&last.text())
    {
        if let Some(w) = last
            .words
            .last_mut()
            .filter(|w| w.text.ends_with(char::is_alphanumeric))
        {
            w.text.push('.');
        }
        last.words.extend(new.words);
        return;
    }
    let size = median(p.words.iter().map(|w| w.size));
    let head = level(&new.text(), p.doc_title, size, book.body);
    if let Some(last) = out.last_mut() {
        last.pause = if head == 1 {
            Pause::Chapter
        } else {
            Pause::Section
        };
    }
    out.push(Sentence { head, ..new });
}

fn split(out: &mut Vec<Sentence>, words: Vec<Word>, book: &Book) {
    let texts: Vec<String> = words.iter().map(|w| w.text.clone()).collect();
    let mut open: Vec<Word> = Vec::new();
    for (i, w) in words.into_iter().enumerate() {
        open.push(w);
        let next = texts.get(i + 1).map(String::as_str);
        let before = if i > 0 { texts[i - 1].as_str() } else { "" };
        let bullet = open.len() == 1 && BULLET.is_match(&texts[i]);
        if next.is_none() || !bullet && ends(&texts[i], next.unwrap_or_default(), before, book) {
            let pause = if next.is_none() {
                Pause::Paragraph
            } else {
                Pause::Sentence
            };
            out.push(Sentence {
                words: std::mem::take(&mut open),
                pause,
                head: 0,
            });
        }
    }
}

/// `word` có kết thúc câu không, khi từ kế tiếp là `next`.
fn ends(word: &str, next: &str, before: &str, book: &Book) -> bool {
    let Some(m) = STOP.captures(word) else {
        return false;
    };
    let stem = &word[..m.get_match().start()];
    let first = next
        .trim_start_matches(['(', '“', '"', '‘', '[', '«'])
        .chars()
        .next();
    let capital = first.is_some_and(char::is_uppercase);
    // ". . ." trong công thức
    if stem.is_empty()
        && word.chars().all(|c| matches!(c, '.' | '…'))
        && (next.starts_with('.') || before.ends_with('.') || !next.starts_with(char::is_uppercase))
    {
        return false;
    }
    if &m[1] == "." {
        let opened = stem.trim_matches(['(', '“', '"', '‘', '[', '«']);
        let core = opened.to_lowercase();
        if SHORT.contains(&core.as_str()) {
            return matches!(core.as_str(), "etc" | "v.v") && capital;
        }
        // "J. Smith" hay "của X. Trong": xem từ sau có hay viết thường không
        if core.chars().count() == 1 && opened.starts_with(char::is_uppercase) {
            let next = bare(next).to_lowercase();
            let common = book.lower.get(&next).is_some_and(|&n| n >= 3);
            return before.starts_with(char::is_lowercase) && capital && common;
        }
        if DOTTED.is_match(&core)
            && !core.contains(|c: char| c.is_ascii_digit())
            && core.chars().count() < 8
        {
            return false;
        }
    }
    !first.is_some_and(char::is_lowercase)
}

#[cfg(test)]
mod tests {
    use super::super::page::tests::page;
    use super::super::regions::tests::layout;
    use super::super::regions::{Carry, blocks};
    use super::*;
    use std::collections::HashSet;

    type Region = (Label, Rect);

    fn read(input: &[(Page, Vec<Region>)]) -> Vec<Sentence> {
        let book = Book::learn(input.iter().map(|p| &p.0));
        let mut carry = Carry::default();
        let pages: Vec<_> = input
            .iter()
            .map(|(p, l)| (p, blocks(p, Some(&layout(l)), &HashSet::new(), &mut carry)))
            .collect();
        sentences(&pages, &book, Choice::default())
    }

    fn brief(s: &[Sentence]) -> Vec<(u8, String, Pause)> {
        s.iter().map(|s| (s.head, s.text(), s.pause)).collect()
    }

    const ALL: Rect = [0.0, 0.0, 1.0, 1.0];

    #[test]
    fn a_sentence_runs_across_pages_and_a_hyphen() {
        let one = page(
            0,
            &[
                ("The estimator is unbiased. We re-", 0.1, 0.8, 10.0),
                ("sult", 0.1, 0.82, 10.0),
            ],
        );
        let two = page(
            1,
            &[
                ("in a lower variance. The result", 0.1, 0.1, 10.0),
                ("holds.", 0.1, 0.12, 10.0),
            ],
        );
        let got = read(&[
            (one, vec![(Label::Text, ALL)]),
            (two, vec![(Label::Text, ALL)]),
        ]);
        assert_eq!(
            brief(&got),
            [
                (0, "The estimator is unbiased.".into(), Pause::Sentence),
                (0, "We result in a lower variance.".into(), Pause::Sentence),
                (0, "The result holds.".into(), Pause::Paragraph),
            ]
        );
        assert_eq!(
            got[1].words[1].spans,
            [
                Span {
                    page: 0,
                    chars: 30..33
                },
                Span {
                    page: 0,
                    chars: 34..38
                },
            ]
        );
        assert_eq!((got[0].last_page(), got[1].last_page()), (0, 1));
    }

    #[test]
    fn short_forms_do_not_end_a_sentence() {
        let book = Book::default();
        for (word, next, before) in [
            ("TS.", "Nguyễn", "của"),
            ("PGS.TS.", "Trần", "là"),
            ("e.g.", "The", "see"),
            ("J.", "Smith", "By"),
            ("tr.", "45", "xem"),
            ("vân.", "nhưng", "mơ"),
        ] {
            assert!(!ends(word, next, before, &book), "{word}");
        }
        assert!(ends("v.v.", "Sau", "sách,", &book));
        assert!(ends("rồi.", "Sau", "xong", &book));
        assert!(ends("sao?”", "Anh", "vì", &book));
    }

    #[test]
    fn a_display_formula_is_named_inside_its_sentence() {
        let p = page(
            0,
            &[
                ("Ta có", 0.1, 0.1, 10.0),
                ("E = mc (3.2)", 0.3, 0.2, 10.0),
                ("trong đó m là khối lượng.", 0.1, 0.3, 10.0),
            ],
        );
        let l = vec![
            (Label::Text, [0.05, 0.09, 0.9, 0.13]),
            (Label::DisplayFormula, [0.25, 0.19, 0.9, 0.23]),
            (Label::Text, [0.05, 0.29, 0.9, 0.33]),
        ];
        let got = read(&[(p, l)]);
        assert_eq!(got.len(), 1);
        assert_eq!(
            got[0].text(),
            "Ta có công thức 3.2 trong đó m là khối lượng."
        );
        assert_eq!(
            got[0].words[2].spans,
            [Span {
                page: 0,
                chars: 6..18
            }]
        );
    }

    #[test]
    fn chapter_number_and_name_make_one_title_with_the_right_pauses() {
        let p = page(
            0,
            &[
                ("Hết chương trước.", 0.1, 0.05, 10.0),
                ("Chương 3", 0.4, 0.2, 18.0),
                ("Kỳ vọng", 0.4, 0.25, 18.0),
                ("3.1 Định nghĩa", 0.1, 0.35, 13.0),
                (
                    "Kỳ vọng là trung bình có trọng số của mọi giá trị.",
                    0.1,
                    0.45,
                    10.0,
                ),
            ],
        );
        let l = vec![
            (Label::Text, [0.05, 0.04, 0.9, 0.08]),
            (Label::DocTitle, [0.05, 0.19, 0.9, 0.23]),
            (Label::DocTitle, [0.05, 0.24, 0.9, 0.28]),
            (Label::ParagraphTitle, [0.05, 0.34, 0.9, 0.38]),
            (Label::Text, [0.05, 0.44, 0.9, 0.48]),
        ];
        let got = brief(&read(&[(p, l)]));
        assert_eq!(
            got,
            [
                (0, "Hết chương trước.".into(), Pause::Chapter),
                (1, "Chương 3. Kỳ vọng".into(), Pause::Section),
                (2, "3.1 Định nghĩa".into(), Pause::Paragraph),
                (
                    0,
                    "Kỳ vọng là trung bình có trọng số của mọi giá trị.".into(),
                    Pause::Paragraph
                ),
            ]
        );
    }
}
