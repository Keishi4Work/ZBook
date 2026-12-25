//! Neo vào một đoạn PDF, link `zbook://`, và thuật toán tìm lại đoạn (07 mục 3.5).

use crate::ids::{DocHash, PageIx};
use crate::text::fuzzy::{Pattern, find_near};
use crate::text::normalize::{Form, Normalized, is_invisible, line_join, normalize, normalize_str};
use crate::tuning::{
    ANCHOR_CONTEXT, ANCHOR_FUZZY_MIN, ANCHOR_MAX_PAGES, ANCHOR_QUOTE_MAX, ANCHOR_SHORT_QUOTE,
};
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// Vị trí một ký tự: trang và số thứ tự ký tự Unicode trong `text` của trang.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TextPos {
    pub page: PageIx,
    pub ch: u32,
}

/// Một đoạn đã chọn. `end` là vị trí ngay sau ký tự cuối.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    pub doc: DocHash,
    pub start: TextPos,
    pub end: TextPos,
    pub text_rev: u32,
    /// Nguyên văn, tối đa `tuning::ANCHOR_QUOTE_MAX` ký tự.
    pub quote: String,
    /// `tuning::ANCHOR_CONTEXT` ký tự mỗi bên.
    pub before: String,
    pub after: String,
}

impl Anchor {
    /// Dựng neo từ vùng chọn: cắt `quote` ở mức tối đa, lấy ngữ cảnh hai bên trong cùng trang.
    /// `None` khi vùng chọn rỗng hoặc nằm ngoài chữ của trang.
    pub fn capture(
        texts: &dyn PageTexts,
        doc: DocHash,
        start: TextPos,
        end: TextPos,
    ) -> Option<Self> {
        Self::with_quote(texts, doc, start, end, ANCHOR_QUOTE_MAX)
    }

    fn with_quote(
        texts: &dyn PageTexts,
        doc: DocHash,
        start: TextPos,
        end: TextPos,
        max: usize,
    ) -> Option<Self> {
        let span = Span::load(texts, start.page.0..=end.page.0);
        let range = span.range(start, end)?;
        let page = span.pages.first()?;
        let last = span.pages.last()?;
        let before = range.start.saturating_sub(ANCHOR_CONTEXT).max(page.at);
        let after = (range.end + ANCHOR_CONTEXT).min(last.at + last.len);
        let quoted = range.start..range.end.min(range.start.saturating_add(max));
        Some(Self {
            doc,
            start,
            end,
            text_rev: page.rev?,
            quote: span.chars[quoted].iter().collect(),
            before: span.chars[before..range.start].iter().collect(),
            after: span.chars[range.end..after].iter().collect(),
        })
    }
}

/// Phần nằm trong link của note. Hash bị cắt còn 8 byte và không có `quote`: chữ trong khối `>` đóng vai trò đó.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkTarget {
    pub doc_prefix: [u8; 8],
    pub start: TextPos,
    pub end: TextPos,
    pub text_rev: u32,
}

impl LinkTarget {
    /// Liên kết tới cả trang, không tới đoạn nào.
    pub fn is_page(&self) -> bool {
        self.start == self.end
    }
}

/// `zbook://doc/3f9a1c0be27d4418?p=42&s=1203&e=1388&r=1`, thêm `p2` khi vắt trang.
pub fn format_link(anchor: &Anchor) -> String {
    let (start, end) = (anchor.start, anchor.end);
    let doc: String = (anchor.doc.prefix().iter())
        .map(|b| format!("{b:02x}"))
        .collect();
    let mut link = format!("{SCHEME}doc/{doc}?p={}", start.page.display());
    if end.page != start.page {
        link += &format!("&p2={}", end.page.display());
    }
    link + &format!("&s={}&e={}&r={}", start.ch, end.ch, anchor.text_rev)
}

/// Tham số lạ được bỏ qua. Thiếu `s`, `e`, `r` thì là link tới trang: khoảng rỗng ở đầu trang.
pub fn parse_link(url: &str) -> Option<LinkTarget> {
    let url = url.trim();
    let head = url.get(..SCHEME.len())?;
    if !head.eq_ignore_ascii_case(SCHEME) {
        return None;
    }
    let rest = url[SCHEME.len()..].strip_prefix("doc/")?;
    let rest = rest.split('#').next()?;
    let (doc, query) = rest.split_once('?')?;
    let doc = doc.strip_suffix('/').unwrap_or(doc);
    if doc.len() != 16 || !doc.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut doc_prefix = [0u8; 8];
    for (i, b) in doc_prefix.iter_mut().enumerate() {
        *b = u8::from_str_radix(&doc[i * 2..i * 2 + 2], 16).ok()?;
    }

    let (mut p, mut p2, mut s, mut e, mut r) = (None, None, None, None, None);
    for part in query.split('&') {
        let (key, value) = part.split_once('=').unwrap_or((part, ""));
        let slot = match key {
            "p" => &mut p,
            "p2" => &mut p2,
            "s" => &mut s,
            "e" => &mut e,
            "r" => &mut r,
            _ => continue,
        };
        *slot = Some(value.parse::<u32>().ok()?);
    }
    let page = PageIx::from_display(p?)?;
    let start = TextPos {
        page,
        ch: s.unwrap_or(0),
    };
    let end = TextPos {
        page: match p2 {
            Some(p2) => PageIx::from_display(p2)?,
            None => page,
        },
        ch: e.unwrap_or(start.ch),
    };
    (start <= end).then_some(LinkTarget {
        doc_prefix,
        start,
        end,
        text_rev: r.unwrap_or(0),
    })
}

/// [`to_markdown`] của một vùng chọn, giữ trọn chữ dù dài hơn mức một neo lưu trong kho.
/// `None` như [`Anchor::capture`].
pub fn excerpt(
    texts: &dyn PageTexts,
    doc: DocHash,
    doc_title: &str,
    start: TextPos,
    end: TextPos,
) -> Option<String> {
    let anchor = Anchor::with_quote(texts, doc, start, end, usize::MAX)?;
    Some(to_markdown(&anchor, doc_title))
}

/// Khối trích dẫn markdown để chèn vào note: các dòng `>`, dòng cuối là link nguồn. Không có xuống dòng ở cuối.
///
/// Chữ được nối lại thành đoạn văn (PDF xuống dòng ở mọi dòng in) và escape những ký hiệu làm đổi cách hiện.
pub fn to_markdown(anchor: &Anchor, doc_title: &str) -> String {
    let mut out = String::new();
    for (i, paragraph) in reflow(&anchor.quote).iter().enumerate() {
        out += if i > 0 { ">\n> " } else { "> " };
        escape_into(&mut out, paragraph, false);
        out.push('\n');
    }
    out += "> [";
    escape_into(&mut out, &one_line(doc_title), true);
    let (first, last) = (anchor.start.page.display(), anchor.end.page.display());
    out += &format!(", tr. {first}");
    if last != first {
        out += &format!("-{last}");
    }
    out + &format!("]({})", format_link(anchor))
}

fn one_line(text: &str) -> Vec<char> {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").chars().collect()
}

/// Trang mà lời của AI dựa vào.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageLink {
    pub doc_prefix: [u8; 8],
    pub title: String,
    pub page: PageIx,
}

/// Khối `> [!ai]` cho lời của AI mà người dùng chép sang ghi chú: nhãn, mỗi ý một dòng, rồi các trang nguồn.
pub fn ai_block(label: &str, lines: &[String], sources: &[PageLink]) -> String {
    let mut out = String::from("> [!ai] ");
    escape_into(&mut out, &one_line(label), false);
    for line in lines {
        out += "\n> ";
        escape_into(&mut out, &one_line(line), false);
    }
    for (i, source) in sources.iter().enumerate() {
        out += if i == 0 { "\n> [" } else { " [" };
        escape_into(&mut out, &one_line(&source.title), true);
        let doc: String = (source.doc_prefix.iter())
            .map(|b| format!("{b:02x}"))
            .collect();
        let page = source.page.display();
        out += &format!(", tr. {page}]({SCHEME}doc/{doc}?p={page})");
    }
    out
}

/// Dán `text` là dán lời của AI: nó mở đầu bằng một khối `> [!ai]`, sau đó có thể còn chữ khác.
pub fn starts_ai_block(text: &str) -> bool {
    let (depth, body) = strip_quote_marks(text.trim_start().lines().next().unwrap_or(""));
    depth == 1 && marks_ai(body)
}

/// `text` là đúng một khối `> [!ai]`, không kèm chữ nào khác.
pub fn is_ai_block(text: &str) -> bool {
    let callout = |line| strip_quote_marks(line).1.trim_start().starts_with("[!");
    starts_ai_block(text)
        && (text.trim().lines().skip(1)).all(|line| line.starts_with('>') && !callout(line))
}

/// Dòng đầu của một khối `[!ai]`, đã bỏ dấu `>`.
fn marks_ai(body: &str) -> bool {
    let kind = body.trim_start().get(..5);
    kind.is_some_and(|kind| kind.eq_ignore_ascii_case("[!ai]"))
}

const SCHEME: &str = "zbook://";

/// Nối các dòng in thành đoạn văn; dòng trống tách đoạn.
fn reflow(quote: &str) -> Vec<Vec<char>> {
    let chars: Vec<char> = quote.trim().chars().collect();
    let mut paragraphs = vec![Vec::new()];
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let paragraph = paragraphs.last_mut().expect("luôn có ít nhất một đoạn");
        if let Some(j) = line_join(&chars, i) {
            i = j;
        } else if c.is_whitespace() {
            let run = chars[i..].iter().take_while(|c| c.is_whitespace());
            let (len, lines) = run.fold((0, 0), |(n, l), c| (n + 1, l + usize::from(*c == '\n')));
            if lines > 1 {
                paragraphs.push(Vec::new());
            } else {
                paragraph.push(' ');
            }
            i += len;
        } else {
            if !is_invisible(c) {
                paragraph.push(c);
            }
            i += 1;
        }
    }
    paragraphs.retain(|p| !p.is_empty());
    paragraphs
}

/// Chép một dòng chữ thường vào markdown sao cho nó hiện ra đúng như cũ. [`unescape`] làm ngược lại.
fn escape_into(out: &mut String, line: &[char], in_label: bool) {
    let rule = line
        .iter()
        .all(|c| matches!(c, '-' | '=' | '_' | '*' | ' '));
    for (i, &c) in line.iter().enumerate() {
        let next = line.get(i + 1).copied().unwrap_or(' ');
        let prev = if i > 0 { line[i - 1] } else { ' ' };
        let special = match c {
            '\\' => next.is_ascii_punctuation(),
            '*' | '`' | '$' => true,
            '[' | ']' if in_label => true,
            // `[!…](…)` ở đầu dòng trích là callout, `[^…]` là chú thích
            '!' | '^' if in_label => i == 0,
            // `E[X](t)` không phải liên kết, `[[X]]` không phải wikilink, `[!…]` không phải callout
            '(' => prev == ']',
            '[' => next == '[' || (i == 0 && next == '!'),
            '_' => !(prev.is_alphanumeric() && next.is_alphanumeric()),
            '=' | '~' => prev == c || next == c,
            '<' => next.is_ascii_alphabetic() || matches!(next, '/' | '!' | '?'),
            '#' | '>' => i == 0,
            '-' => i == 0 && rule,
            _ => false,
        };
        if special {
            out.push('\\');
        }
        out.push(c);
    }
}

/// Bỏ escape, và bỏ dấu đậm, nghiêng, tô, gạch người dùng thêm vào chữ trích.
fn unescape(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let next = chars.get(i + 1);
        match c {
            '\\' if next.is_some_and(char::is_ascii_punctuation) => {
                out.push(chars[i + 1]);
                i += 1;
            }
            '*' | '`' => {}
            '=' | '~' if next == Some(&c) => i += 1,
            _ => out.push(c),
        }
        i += 1;
    }
    out
}

/// Một trích dẫn tìm thấy trong file `.md`; nguồn của bảng `note_link`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteLink {
    /// Dòng chứa link, đếm từ 0.
    pub line: u32,
    /// Thứ tự link trong dòng.
    pub link_no: u32,
    pub target: LinkTarget,
    /// Chữ trích trong khối `>` phía trên link; rỗng khi link không nằm trong khối trích.
    pub quote: String,
}

/// Link trong khối code không tính. Chữ trong khối `> [!ai]` là của AI, không phải của PDF, nên `quote` rỗng.
pub fn scan_note(markdown: &str) -> Vec<NoteLink> {
    let mut links = Vec::new();
    let mut fence: Option<(char, usize, usize)> = None;
    let mut level = 0;
    let mut from_ai = false;
    // Chữ trích gom được từ đầu khối, hoặc từ sau link trước.
    let mut quote = String::new();
    for (line_no, line) in markdown.lines().enumerate() {
        let (depth, body) = strip_quote_marks(line);
        if depth != level {
            level = depth;
            from_ai = false;
            quote.clear();
        }
        let mark = fence_mark(body);
        if let Some((c, len, at)) = fence {
            if depth >= at {
                if mark.is_some_and(|(m, n, bare)| m == c && n >= len && bare) {
                    fence = None;
                }
                continue;
            }
            fence = None;
        }
        if let Some((c, len, _)) = mark {
            fence = Some((c, len, depth));
            continue;
        }
        if depth > 0 && body.trim_start().starts_with("[!") {
            from_ai = marks_ai(body);
            continue;
        }

        let mut done = 0;
        for (link_no, link) in links_in(body).into_iter().enumerate() {
            quote += &unescape(&body[done..link.whole.start]);
            done = link.whole.end;
            links.push(NoteLink {
                line: line_no as u32,
                link_no: link_no as u32,
                target: link.target,
                quote: if depth > 0 && !from_ai {
                    quote.trim().to_owned()
                } else {
                    String::new()
                },
            });
            quote.clear();
        }
        if depth > 0 {
            quote += &unescape(&body[done..]);
            quote.push('\n');
        }
    }
    links
}

/// (số dấu `>` ở đầu dòng, phần còn lại).
fn strip_quote_marks(line: &str) -> (usize, &str) {
    let mut depth = 0;
    let mut rest = line;
    loop {
        let trimmed = rest.trim_start_matches(' ');
        match trimmed.strip_prefix('>') {
            Some(after) if rest.len() - trimmed.len() <= 3 => {
                depth += 1;
                rest = after.strip_prefix(' ').unwrap_or(after);
            }
            _ => return (depth, rest),
        }
    }
}

/// Dòng mở hoặc đóng khối code: (ký tự, số lần lặp, không có gì đi sau).
fn fence_mark(body: &str) -> Option<(char, usize, bool)> {
    let body = body.trim_start_matches(' ');
    let c = body.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let after = body.trim_start_matches(c);
    let len = body.len() - after.len();
    let inline = c == '`' && after.contains('`');
    (len >= 3 && !inline).then_some((c, len, after.trim().is_empty()))
}

struct FoundLink {
    /// Khoảng byte của cả `[nhãn](địa chỉ)`.
    whole: Range<usize>,
    target: LinkTarget,
}

fn links_in(body: &str) -> Vec<FoundLink> {
    let mut found: Vec<FoundLink> = Vec::new();
    let mut from = 0;
    while let Some(at) = body[from..].find(SCHEME).map(|i| i + from) {
        let len = body[at..]
            .find(|c: char| c.is_whitespace() || matches!(c, ')' | '>' | ']' | '"' | '`' | '|'))
            .unwrap_or(body.len() - at);
        let end = at + len;
        from = end;
        let Some(target) = parse_link(&body[at..end]) else {
            continue;
        };
        if in_code_span(body, at) {
            continue;
        }
        let floor = found.last().map_or(0, |f| f.whole.end);
        let head = &body[floor..at];
        let whole = if let Some(label) = head.strip_suffix("](") {
            let close = body[end..].find(')').map_or(end, |i| end + i + 1);
            floor + label_start(label)..close
        } else if head.ends_with('<') {
            at - 1..end + usize::from(body[end..].starts_with('>'))
        } else {
            at..end
        };
        from = whole.end;
        found.push(FoundLink { whole, target });
    }
    found
}

/// Vị trí `[` mở nhãn; `head` kết thúc ngay trước `](`.
fn label_start(head: &str) -> usize {
    let bytes = head.as_bytes();
    let escaped = |i: usize| bytes[..i].iter().rev().take_while(|b| **b == b'\\').count() % 2 == 1;
    let mut open = 0;
    for i in (0..bytes.len())
        .rev()
        .filter(|i| matches!(bytes[*i], b'[' | b']'))
    {
        match bytes[i] {
            _ if escaped(i) => {}
            b']' => open += 1,
            _ if open == 0 => return i,
            _ => open -= 1,
        }
    }
    bytes.len()
}

fn in_code_span(body: &str, at: usize) -> bool {
    let mut open: Option<(usize, usize)> = None;
    let mut i = 0;
    let bytes = body.as_bytes();
    while i < bytes.len() {
        let run = bytes[i..].iter().take_while(|b| **b == b'`').count();
        if run == 0 {
            i += 1;
            continue;
        }
        match open {
            Some((start, len)) if len == run => {
                if (start..i).contains(&at) {
                    return true;
                }
                open = None;
            }
            Some(_) => {}
            None => open = Some((i, run)),
        }
        i += run;
    }
    false
}

/// Nơi `resolve` đọc chữ của trang. `zbook-store` hiện thực.
pub trait PageTexts {
    fn page_text(&self, page: PageIx) -> Option<PageText>;
    fn page_count(&self) -> u32;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageText {
    pub text: String,
    pub text_rev: u32,
}

/// Kết quả tìm lại đoạn. Ba dạng đầu cho biết đã qua bước nào.
#[derive(Clone, Debug, PartialEq)]
pub enum Resolved {
    /// Đúng vị trí cũ.
    Exact { start: TextPos, end: TextPos },
    /// Chữ còn đó nhưng đã dời chỗ, hoặc chỉ khớp gần đúng.
    Moved {
        start: TextPos,
        end: TextPos,
        score: f32,
    },
    /// Chỉ mở được trang: "Không còn thấy đúng đoạn này".
    PageOnly(PageIx),
}

impl Resolved {
    /// Chỗ của đoạn trong chữ hiện có. `None`: không còn thấy.
    pub fn passage(self) -> Option<(TextPos, TextPos)> {
        match self {
            Self::Exact { start, end } | Self::Moved { start, end, .. } => Some((start, end)),
            Self::PageOnly(_) => None,
        }
    }
}

/// Chỗ có chữ đầu tiên của đoạn. Chọn từ cuối trang này sang trang sau thì `start` có khi chỉ là chỗ xuống dòng.
pub fn first_ink(texts: &dyn PageTexts, start: TextPos, end: TextPos) -> TextPos {
    let blank = |at: &TextPos| {
        let text = texts.page_text(at.page).map(|page| page.text);
        text.is_some_and(|text| text.chars().skip(at.ch as usize).all(char::is_whitespace))
    };
    let mut at = start;
    while at.page < end.page {
        if !blank(&at) {
            return at;
        }
        at = TextPos {
            page: PageIx(at.page.0 + 1),
            ch: 0,
        };
    }
    // Cả đoạn không có chữ nào thì để yên
    if at.ch < end.ch || at == start {
        at
    } else {
        start
    }
}

/// Tìm lại đoạn theo 4 bước ở 07 mục 3.5. `before` và `after` rỗng khi tìm lại từ link trong note.
///
/// `score` tính trên chữ đã bỏ dấu: 1 là còn nguyên chữ, dù có thể đã đổi dấu.
pub fn resolve(
    texts: &dyn PageTexts,
    start: TextPos,
    end: TextPos,
    text_rev: u32,
    quote: &str,
    before: &str,
    after: &str,
) -> Resolved {
    let count = texts.page_count();
    let page_only = Resolved::PageOnly(PageIx(start.page.0.min(count.saturating_sub(1))));
    if start.page.0 >= count {
        return page_only;
    }
    let last_page = end.page.0.clamp(start.page.0, count - 1);
    let own = Span::load(texts, start.page.0..=last_page);
    let quote: Vec<char> = (normalize_str(quote, Form::Fold).trim().chars())
        .take(ANCHOR_QUOTE_MAX)
        .collect();

    // 1. Chữ của trang chưa đổi: vị trí cũ còn đúng, chỉ đối chiếu nhanh.
    let here = own
        .range(start, end)
        .filter(|_| own.pages[0].rev == Some(text_rev))
        .map(|range| {
            let here = normalize_str(&own.chars[range].iter().collect::<String>(), Form::Fold);
            here.trim().chars().collect::<Vec<char>>()
        });
    if let Some(here) = &here
        && (here.starts_with(&quote) || contains(here, &quote) || contains(&quote, here))
    {
        return Resolved::Exact { start, end };
    }
    if quote.is_empty() {
        return page_only;
    }

    let old_start = own.clamped(start);
    let old_len = own.clamped(end).saturating_sub(old_start);
    // `quote` bị cắt ở mức tối đa (chuẩn hóa có thể làm nó ngắn đi một ít): chữ sau nó không phải `after`.
    let cut = old_len > ANCHOR_QUOTE_MAX && quote.len() * 5 >= ANCHOR_QUOTE_MAX * 4;
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let wanted = Wanted {
        whole_words: (
            !(word(before.chars().last()) && word(quote.first().copied())),
            !(word(after.chars().next()) && word(quote.last().copied())),
        ),
        before: context(before, true),
        after: context(if cut { "" } else { after }, false),
        quote,
        old_start,
        cut_from: cut.then_some(old_len),
    };

    // 2. Còn nguyên chữ ở trang cũ, có thể đã dời chỗ.
    if let Some(found) = wanted.same_text(&own) {
        return found;
    }
    // Trang chưa đổi mà chữ trích hơi khác: người dùng đã sửa chữ trong note, vị trí cũ vẫn đúng.
    if here.is_some_and(|here| similar(&wanted.quote, &here)) {
        return Resolved::Exact { start, end };
    }
    // 3. Gần giống, ở trang cũ và hai trang kề.
    let around = start.page.0.saturating_sub(1)..=last_page.saturating_add(1).min(count - 1);
    wanted
        .near_text(&Span::load(texts, around), start.page.0..=last_page)
        .unwrap_or(page_only)
}

/// Chữ của vài trang liền nhau, ghép bằng `\n`.
struct Span {
    chars: Vec<char>,
    pages: Vec<SpanPage>,
}

struct SpanPage {
    page: PageIx,
    at: usize,
    len: usize,
    /// `None` khi chưa có chữ (chờ nhận dạng, lỗi).
    rev: Option<u32>,
}

impl Span {
    fn load(texts: &dyn PageTexts, pages: std::ops::RangeInclusive<u32>) -> Self {
        let mut out = Self {
            chars: Vec::new(),
            pages: Vec::new(),
        };
        for page in pages.take(ANCHOR_MAX_PAGES as usize).map(PageIx) {
            if !out.pages.is_empty() {
                out.chars.push('\n');
            }
            let at = out.chars.len();
            let text = texts.page_text(page);
            let rev = text.as_ref().map(|t| t.text_rev);
            out.chars.extend(text.iter().flat_map(|t| t.text.chars()));
            out.pages.push(SpanPage {
                page,
                at,
                len: out.chars.len() - at,
                rev,
            });
        }
        out
    }

    /// Khoảng trong `chars`, `None` khi rỗng hoặc nằm ngoài chữ hiện có.
    fn range(&self, start: TextPos, end: TextPos) -> Option<Range<usize>> {
        let at = |pos: TextPos| {
            let page = self.pages.iter().find(|p| p.page == pos.page)?;
            (pos.ch as usize <= page.len).then_some(page.at + pos.ch as usize)
        };
        let range = at(start)?..at(end)?;
        (range.start < range.end).then_some(range)
    }

    fn clamped(&self, pos: TextPos) -> usize {
        let page = self.pages.iter().find(|p| p.page == pos.page);
        page.map_or(self.chars.len(), |p| p.at + (pos.ch as usize).min(p.len))
    }

    /// Vị trí của ký tự thứ `at`.
    fn pos(&self, at: usize) -> TextPos {
        let i = self.pages.partition_point(|p| p.at <= at).saturating_sub(1);
        let page = &self.pages[i];
        TextPos {
            page: page.page,
            ch: (at - page.at).min(page.len) as u32,
        }
    }

    /// `end` tính từ ký tự cuối, để đoạn hết trang không thành vị trí 0 của trang sau.
    fn found(&self, range: Range<usize>, score: f32) -> Resolved {
        let last = self.pos(range.end.max(range.start + 1) - 1);
        Resolved::Moved {
            start: self.pos(range.start),
            end: TextPos {
                ch: last.ch + 1,
                ..last
            },
            score,
        }
    }
}

/// Đoạn cần tìm, mọi thứ ở dạng `Form::Fold`.
struct Wanted {
    quote: Vec<char>,
    /// Đảo ngược: so từ chỗ sát đoạn trích ra ngoài.
    before: Pattern,
    after: Pattern,
    /// Đầu và cuối đoạn có nằm ở ranh giới từ không.
    whole_words: (bool, bool),
    /// Vị trí cũ trong chữ của các trang cũ.
    old_start: usize,
    /// Độ dài thật của đoạn khi `quote` đã bị cắt.
    cut_from: Option<usize>,
}

impl Wanted {
    /// Bước 2.
    fn same_text(&self, own: &Span) -> Option<Resolved> {
        let text: String = own.chars.iter().collect();
        let page = normalize(&text, Form::Fold);
        let quote: String = self.quote.iter().collect();
        let chars: Vec<char> = page.text.chars().collect();
        let (mut byte, mut ch) = (0, 0);
        let mut best: Option<((f32, bool, usize), Range<usize>)> = None;
        for (at, _) in page.text.match_indices(&quote) {
            ch += page.text[byte..at].chars().count();
            byte = at;
            let range = ch..ch + self.quote.len();
            let source = source_range(&page, range.clone());
            let rank = (
                self.context_score(&chars, &range),
                !splits_word(&chars, range.start) && !splits_word(&chars, range.end),
                usize::MAX - source.start.abs_diff(self.old_start),
            );
            if best.as_ref().is_none_or(|b| rank > b.0) {
                best = Some((rank, source));
            }
        }
        best.map(|(_, range)| own.found(self.whole(range, own), 1.0))
    }

    /// Bước 3.
    fn near_text(
        &self,
        around: &Span,
        own_pages: std::ops::RangeInclusive<u32>,
    ) -> Option<Resolved> {
        let text: String = around.chars.iter().collect();
        let page = normalize(&text, Form::Fold);
        let chars: Vec<char> = page.text.chars().collect();
        let own_start = (around.pages.iter())
            .find(|p| p.page.0 == *own_pages.start())
            .map_or(0, |p| p.at);
        let mut best: Option<((f32, usize), Range<usize>, f32)> = None;
        for near in find_near(&self.quote, &chars, allowed_edits(self.quote.len())) {
            let range = near.start..near.end;
            let score = 1.0 - near.edits as f32 / self.quote.len() as f32;
            let context = self.context_score(&chars, &range);
            let source = source_range(&page, whole_words(&chars, range, self.whole_words));
            let at_home = [source.start, source.end - 1]
                .iter()
                .all(|at| own_pages.contains(&around.pos(*at).page.0));
            if !at_home && self.quote.len() < ANCHOR_SHORT_QUOTE && context < 0.5 {
                continue;
            }
            let moved = source.start.abs_diff(own_start + self.old_start);
            // Ngữ cảnh chỉ phân xử giữa các chỗ giống nhau gần bằng nhau.
            let rank = (score + 0.1 * context, usize::MAX - moved);
            if best.as_ref().is_none_or(|b| rank > b.0) {
                best = Some((rank, source, score));
            }
        }
        best.map(|(_, range, score)| {
            around.found(self.whole(range, around), score.max(ANCHOR_FUZZY_MIN))
        })
    }

    /// Hai bên giống ngữ cảnh cũ tới đâu, 0 đến 1. Không có ngữ cảnh thì 0.
    fn context_score(&self, chars: &[char], range: &Range<usize>) -> f32 {
        let left = chars[..range.start].iter().rev().copied();
        let right = chars[range.end..].iter().copied();
        let sides = [
            side_score(&self.before, left),
            side_score(&self.after, right),
        ];
        let known = sides.iter().flatten().count().max(1);
        sides.iter().flatten().sum::<f32>() / known as f32
    }

    /// Trả lại độ dài thật cho đoạn dài hơn `quote`.
    fn whole(&self, range: Range<usize>, span: &Span) -> Range<usize> {
        match self.cut_from {
            Some(len) => range.start..(range.start + len).min(span.chars.len()).max(range.end),
            None => range,
        }
    }
}

fn context(text: &str, reversed: bool) -> Pattern {
    let text = normalize_str(text, Form::Fold);
    if reversed {
        Pattern::new(text.trim().chars().rev())
    } else {
        Pattern::new(text.trim().chars())
    }
}

fn side_score(want: &Pattern, chars: impl Iterator<Item = char>) -> Option<f32> {
    let len = want.len();
    if len == 0 {
        return None;
    }
    let near = chars.skip_while(|c| *c == ' ').take(len + len / 4);
    let edits = want.edits(near, true).into_iter().min().unwrap_or(len);
    Some(1.0 - edits.min(len) as f32 / len as f32)
}

/// `part` nằm trọn trong `whole` và không quá ngắn so với nó. Người dùng có thể đã bớt hoặc thêm chữ trong
/// khối trích.
fn contains(whole: &[char], part: &[char]) -> bool {
    let long_enough = part.len() * 4 >= whole.len();
    long_enough && !part.is_empty() && whole.windows(part.len()).any(|w| w == part)
}

fn similar(a: &[char], b: &[char]) -> bool {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let edits = Pattern::new(short.iter().copied()).edits(long.iter().copied(), false);
    let far = long.len() > short.len() * 4;
    !far && edits.into_iter().any(|e| e <= allowed_edits(short.len()))
}

fn allowed_edits(len: usize) -> usize {
    (len as f32 * (1.0 - ANCHOR_FUZZY_MIN) + 0.001) as usize
}

fn source_range(page: &Normalized, range: Range<usize>) -> Range<usize> {
    let r = page.to_source(range.start as u32..range.end as u32);
    r.start as usize..r.end as usize
}

fn splits_word(chars: &[char], at: usize) -> bool {
    let word = |i: usize| chars.get(i).is_some_and(|c| c.is_alphanumeric());
    at > 0 && word(at - 1) && word(at)
}

/// Khớp mờ có thể dừng giữa từ: nới ra cho trọn từ, trừ khi người dùng vốn chọn từ giữa từ.
fn whole_words(chars: &[char], mut range: Range<usize>, sides: (bool, bool)) -> Range<usize> {
    for _ in 0..12 {
        range.start -= usize::from(sides.0 && splits_word(chars, range.start));
        range.end += usize::from(sides.1 && splits_word(chars, range.end));
    }
    range
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const DOC: DocHash = DocHash([
        0x3f, 0x9a, 0x1c, 0x0b, 0xe2, 0x7d, 0x44, 0x18, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13,
        14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
    ]);

    fn pos(page: u32, ch: u32) -> TextPos {
        TextPos {
            page: PageIx(page),
            ch,
        }
    }

    fn anchor(quote: &str, start: TextPos, end: TextPos) -> Anchor {
        Anchor {
            doc: DOC,
            start,
            end,
            text_rev: 1,
            quote: quote.into(),
            before: String::new(),
            after: String::new(),
        }
    }

    #[test]
    fn a_passage_starts_at_its_first_letter() {
        struct Texts(&'static [Option<&'static str>]);
        impl PageTexts for Texts {
            fn page_text(&self, page: PageIx) -> Option<PageText> {
                let text = (*self.0.get(page.0 as usize)?)?.into();
                Some(PageText { text, text_rev: 1 })
            }
            fn page_count(&self) -> u32 {
                self.0.len() as u32
            }
        }
        let texts = Texts(&[Some("hết ạ\n \n"), Some(" \n"), Some("mở đầu"), None]);
        let from = |start, end| first_ink(&texts, start, end);
        assert_eq!(from(pos(0, 5), pos(2, 2)), pos(2, 0));
        assert_eq!(from(pos(0, 4), pos(2, 2)), pos(0, 4));
        assert_eq!(from(pos(2, 6), pos(3, 9)), pos(3, 0), "trang chưa có chữ");
        // Đoạn nằm gọn trong một trang, hoặc chỉ toàn chỗ trống
        assert_eq!(from(pos(0, 5), pos(0, 8)), pos(0, 5));
        assert_eq!(from(pos(0, 5), pos(2, 0)), pos(0, 5));
    }

    #[test]
    fn writes_links_from_one() {
        let a = anchor("", pos(41, 1203), pos(41, 1388));
        let link = format_link(&a);
        assert_eq!(link, "zbook://doc/3f9a1c0be27d4418?p=42&s=1203&e=1388&r=1");
        let across = anchor("", pos(41, 1203), pos(42, 88));
        assert_eq!(
            format_link(&across),
            "zbook://doc/3f9a1c0be27d4418?p=42&p2=43&s=1203&e=88&r=1"
        );
        assert_eq!(parse_link(&link).unwrap().start, a.start);
        assert_eq!(parse_link(&format_link(&across)).unwrap().end, across.end);
    }

    #[test]
    fn reads_only_valid_links() {
        let ok = |url: &str| {
            parse_link(url).map(|t| {
                (
                    t.start.page.0,
                    t.start.ch,
                    t.end.page.0,
                    t.end.ch,
                    t.text_rev,
                )
            })
        };
        for (url, want) in [
            (
                "ZBook://doc/3F9A1C0BE27D4418/?r=2&e=9&s=3&p=1&x=y#z",
                Some((0, 3, 0, 9, 2)),
            ),
            ("zbook://doc/3f9a1c0be27d4418?p=7", Some((6, 0, 6, 0, 0))),
            ("zbook://doc/3f9a1c0be27d4418?p=0&s=1&e=2&r=1", None),
            ("zbook://doc/3f9a1c0be27d4418?s=1&e=2&r=1", None),
            ("zbook://doc/3f9a1c0be27d4418?p=2&p2=1&s=1&e=2&r=1", None),
            ("zbook://doc/3f9a1c0be27d4418?p=2&s=5&e=2&r=1", None),
            ("zbook://doc/3f9a1c0be27d4418?p=-2", None),
            ("zbook://doc/3f9a1c0be27d4418?p=99999999999", None),
            ("zbook://doc/3f9a1c0be27d4418", None),
            ("zbook://doc/3f9a?p=1", None),
            ("zbook://doc/3f9a1c0be27d441é?p=1", None),
            ("zbook://note/3f9a1c0be27d4418?p=1", None),
            ("https://doc/3f9a1c0be27d4418?p=1", None),
            ("đường dẫn", None),
            ("", None),
        ] {
            assert_eq!(ok(url), want, "{url}");
        }
    }

    #[test]
    fn writes_quote_blocks() {
        let a = anchor(
            "Kỳ vọng có điều kiện là phép\nchiếu trực giao lên không gian con infor-\nmation.",
            pos(41, 1203),
            pos(41, 1388),
        );
        assert_eq!(
            to_markdown(&a, "Giáo trình Xác suất"),
            "> Kỳ vọng có điều kiện là phép chiếu trực giao lên không gian con information.\n\
             > [Giáo trình Xác suất, tr. 42](zbook://doc/3f9a1c0be27d4418?p=42&s=1203&e=1388&r=1)"
        );
        // Công thức trong ví dụ ở `docs/ui/note.md` không bị thêm dấu `\`
        let a = anchor(
            "Nếu E|X| < ∞ thì E[E[X | Y]] = E[X].\n\n# a*b* [t](u) \\[",
            pos(0, 1),
            pos(1, 2),
        );
        let md = to_markdown(&a, "Đề [2024]\n*mới*");
        assert_eq!(
            md.lines().collect::<Vec<_>>(),
            [
                "> Nếu E|X| < ∞ thì E[E[X | Y]] = E[X].",
                ">",
                r"> \# a\*b\* [t]\(u) \\[",
                r"> [Đề \[2024\] \*mới\*, tr. 1-2](zbook://doc/3f9a1c0be27d4418?p=1&p2=2&s=1&e=2&r=1)",
            ]
        );
        let empty = to_markdown(&anchor(" ", pos(0, 1), pos(0, 2)), "A");
        assert_eq!(
            empty,
            "> [A, tr. 1](zbook://doc/3f9a1c0be27d4418?p=1&s=1&e=2&r=1)"
        );
    }

    #[test]
    fn scans_notes() {
        let link =
            |p: u32| format!("[Sách [1], tr. {p}](zbook://doc/3f9a1c0be27d4418?p={p}&s=1&e=2&r=1)");
        let md = [
            "# Ghi chú".to_owned(),
            format!("xem {} và {}, bỏ [web](https://a.b).", link(1), link(2)),
            "> dòng **một**".into(),
            "> dòng hai".into(),
            format!("> {}", link(3)),
            "> đoạn khác".into(),
            format!("> liền dòng {}", link(4)),
            String::new(),
            format!("> {}", link(5)),
            "> [!ai] Từ AI".into(),
            "> lời của AI".into(),
            format!("> {}", link(6)),
            "> > trích trong thẻ AI".into(),
            format!("> > {}", link(7)),
            "```".into(),
            link(8),
            "```".into(),
            format!("`{}` rồi <zbook://doc/3f9a1c0be27d4418?p=9>", link(8)),
            "> ```".into(),
            "> code".into(),
            format!("> {}", link(8)),
            link(10),
            "[hỏng](zbook://doc/xyz?p=1)".into(),
        ]
        .join("\r\n");
        let got: Vec<_> = (scan_note(&md).into_iter())
            .map(|l| (l.line, l.link_no, l.target.start.page.display(), l.quote))
            .collect();
        let want = [
            (1, 0, 1, ""),
            (1, 1, 2, ""),
            (4, 0, 3, "dòng một\ndòng hai"),
            (6, 0, 4, "đoạn khác\nliền dòng"),
            (8, 0, 5, ""),
            (11, 0, 6, ""),
            (13, 0, 7, "trích trong thẻ AI"),
            (17, 0, 9, ""),
            (21, 0, 10, ""),
        ];
        let want: Vec<_> = want.map(|(l, n, p, q)| (l, n, p, q.to_owned())).into();
        assert_eq!(got, want);
    }

    proptest! {
        #[test]
        fn links_round_trip(
            hash in any::<[u8; 32]>(), p in 0u32..u32::MAX - 1, more in 0u32..3,
            s in any::<u32>(), e in any::<u32>(), r in any::<u32>(),
        ) {
            let end_page = p.saturating_add(more).min(u32::MAX - 1);
            let (s, e) = if end_page == p { (s.min(e), s.max(e)) } else { (s, e) };
            let a = Anchor {
                doc: DocHash(hash),
                text_rev: r,
                ..anchor("", pos(p, s), pos(end_page, e))
            };
            let want = LinkTarget { doc_prefix: a.doc.prefix(), start: a.start, end: a.end, text_rev: r };
            prop_assert_eq!(parse_link(&format_link(&a)), Some(want));
        }

        #[test]
        fn parsing_never_panics(tail in any::<String>()) {
            parse_link(&tail);
            parse_link(&format!("zbook://doc/{tail}"));
            scan_note(&tail);
            scan_note(&format!("> {tail}](zbook://doc/3f9a1c0be27d4418?p=1){tail}"));
        }

        /// Trích vào note rồi quét lại: ra đúng link và đúng chữ, dù chữ có ký hiệu markdown.
        #[test]
        fn quotes_survive_markdown(
            quote in "[a-cđế0-2 .,*_`$\\[\\]()#>~=|<!\\\\\n-]{0,60}", title in "[a-cđế *_\\[\\]()#`]{0,12}",
        ) {
            let a = anchor(&quote, pos(3, 1), pos(3, 9));
            let md = to_markdown(&a, &title);
            prop_assert!(md.lines().all(|l| l.starts_with('>')), "{}", md);
            let links = scan_note(&md);
            prop_assert_eq!(links.len(), 1, "{}", md);
            prop_assert_eq!(links[0].line as usize, md.lines().count() - 1);
            prop_assert_eq!(parse_link(&format_link(&a)), Some(links[0].target));
            prop_assert_eq!(
                normalize_str(links[0].quote.trim(), Form::Body),
                normalize_str(quote.trim(), Form::Body),
                "{}", md
            );
        }
    }

    #[test]
    fn ai_words_are_a_callout_the_note_can_tell_apart() {
        let source = |page| PageLink {
            doc_prefix: [0x3f, 0x9a, 0x1c, 0x0b, 0xe2, 0x7d, 0x44, 0x18],
            title: "Đề [2024]".into(),
            page: PageIx(page),
        };
        let lines = [
            "# Là *trung bình*\n của X.".to_owned(),
            "[!NOTE] hai".into(),
        ];
        let block = ai_block("Từ AI, Giải nghĩa", &lines, &[source(41), source(6)]);
        assert_eq!(
            block,
            "> [!ai] Từ AI, Giải nghĩa\n\
             > \\# Là \\*trung bình\\* của X.\n\
             > \\[!NOTE] hai\n\
             > [Đề \\[2024\\], tr. 42](zbook://doc/3f9a1c0be27d4418?p=42) \
             [Đề \\[2024\\], tr. 7](zbook://doc/3f9a1c0be27d4418?p=7)"
        );
        assert!(is_ai_block(&block) && is_ai_block(&format!("\n{block}\r\n\n")));
        // Lời AI không bao giờ được coi là chữ của PDF
        let links = scan_note(&block);
        assert_eq!(links.len(), 2);
        assert!(
            links
                .iter()
                .all(|l| l.quote.is_empty() && l.target.is_page())
        );
        assert!(
            !scan_note("[A](zbook://doc/3f9a1c0be27d4418?p=1&s=1&e=2&r=1)")[0]
                .target
                .is_page()
        );
        for other in [
            "",
            "chữ thường",
            "> trích",
            "> [!NOTE] x",
            "> > [!ai] x",
            "[!ai] x",
            "> [!aí] x",
            "> [!ai] x\n\n> y",
            "> [!ai] x\ny",
            "> [!ai] x\n> [!NOTE] y",
        ] {
            assert!(!is_ai_block(other), "{other:?}");
        }
        assert!(is_ai_block("> [!AI]-") && is_ai_block(">[!ai]\n>x"));
        assert!(starts_ai_block("\n> [!ai] x\n\ny") && !starts_ai_block("y\n> [!ai] x"));
        // Thêm dấu cách thì mọi chỗ vẫn đọc như nhau
        let spaced = ">  [!ai] x\n> y\n> [A](zbook://doc/3f9a1c0be27d4418?p=1&s=1&e=2&r=1)";
        assert!(is_ai_block(spaced) && scan_note(spaced)[0].quote.is_empty());
        // Tên file hay có `!` ở đầu để đứng trên cùng
        let first = PageLink {
            title: "!Đề".into(),
            ..source(0)
        };
        let block = ai_block("Từ AI", &[], &[first]);
        assert!(is_ai_block(&block) && scan_note(&block).len() == 1);
        assert_eq!(ai_block("Từ AI", &[], &[]), "> [!ai] Từ AI");
    }

    /// Lời AI và tên PDF có đủ thứ ký hiệu: vẫn là một khối, và không chữ nào của nó thành chữ của PDF.
    #[test]
    fn ai_words_cannot_break_out_of_their_block() {
        let parts = [
            "\n",
            "\r\n",
            "\u{2028}",
            ">",
            "> ",
            "[!NOTE] ",
            "[!ai]",
            "[",
            "]",
            "(",
            ")",
            "](zbook://doc/3f9a1c0be27d4418?p=2)",
            "](http://a.b)",
            "$",
            "$$",
            "`",
            "```",
            "~~~",
            "|",
            "\\",
            "<!--",
            "#",
            "- ",
            "chữ",
            " ",
            "*",
            "_",
            "---",
            "!",
            "^",
            "\t",
            "\u{a0}",
            "\0",
        ];
        let mut seed = 3u64;
        let mut random = |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let quote = "> trích\n> [A](zbook://doc/3f9a1c0be27d4418?p=1&s=1&e=2&r=1)";
        for _ in 0..30_000 {
            let mut some = || -> String {
                let n = random(7);
                (0..n).map(|_| parts[random(parts.len())]).collect()
            };
            let source = PageLink {
                doc_prefix: [1; 8],
                title: some(),
                page: PageIx(3),
            };
            let block = ai_block(&some(), &[some(), some()], &[source]);
            assert!(is_ai_block(&block), "{block:?}");
            assert_eq!(block.lines().count(), 4, "{block:?}");
            let links = scan_note(&format!("đầu\n\n{block}\n\n{quote}\n\ncuối"));
            let (last, own) = links.split_last().unwrap();
            assert_eq!(last.quote, "trích", "{block:?}");
            assert!(own.iter().all(|l| l.quote.is_empty()), "{block:?}");
        }
    }
}
