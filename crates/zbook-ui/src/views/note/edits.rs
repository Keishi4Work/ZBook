//! Các phép tính trên chữ của ghi chú, không dính giao diện.

use std::borrow::Cow;
use std::ops::Range;
use zbook_core::anchor::{LinkTarget, NoteLink, is_ai_block, scan_note};

/// Đoạn khác nhau giữa hai bản: thay `range` của `old` bằng phần trả về thì được `new`.
pub fn patch<'a>(old: &str, new: &'a str) -> (Range<usize>, &'a str) {
    let same = |a: &mut dyn Iterator<Item = char>, b: &mut dyn Iterator<Item = char>| {
        a.zip(b)
            .take_while(|(x, y)| x == y)
            .map(|(x, _)| x.len_utf8())
            .sum::<usize>()
    };
    let head = same(&mut old.chars(), &mut new.chars());
    let tail = same(
        &mut old[head..].chars().rev(),
        &mut new[head..].chars().rev(),
    );
    (head..old.len() - tail, &new[head..new.len() - tail])
}

/// Chỗ đặt con trỏ khi vừa mở: sau dấu `#` của tiêu đề, vì đứng trong dấu thì dấu hiện ra và đẩy chữ đi.
pub fn first_caret(text: &str) -> usize {
    let marks = text.bytes().take_while(|b| *b == b'#').count();
    let heading = (1..=6).contains(&marks) && text[marks..].starts_with(' ');
    if heading { marks + 1 } else { 0 }
}

/// Con trỏ ở `at` nằm đâu sau khi thay `range` bằng `len` byte.
pub fn follow(at: usize, range: &Range<usize>, len: usize) -> usize {
    if at <= range.start {
        at
    } else if at >= range.end {
        at - range.end + range.start + len
    } else {
        range.start
    }
}

/// Bọc vùng chọn: `(chữ thay vào, chỗ con trỏ tính từ đầu vùng chọn)`.
pub fn wrap_link(chosen: &str, copied: Option<&str>) -> (String, usize) {
    let url = copied.map(str::trim).filter(|c| {
        (c.starts_with("http://") || c.starts_with("https://"))
            && !c.contains(|ch: char| ch.is_whitespace() || ch == ')')
    });
    let text = format!("[{chosen}]({})", url.unwrap_or_default());
    // Con trỏ ở chỗ còn trống đầu tiên
    let at = match (chosen.is_empty(), url) {
        (true, _) => 1,
        (false, None) => text.len() - 1,
        (false, Some(_)) => text.len(),
    };
    (text, at)
}

/// Dấu markdown đầu dòng: tiêu đề, trích dẫn, danh sách, việc cần làm.
pub(super) fn body(line: &str) -> &str {
    let mut rest = line.trim_start();
    loop {
        let next = rest
            .strip_prefix('>')
            .or_else(|| after_bullet(rest))
            .or_else(|| {
                ["[ ] ", "[x] ", "[X] "]
                    .iter()
                    .find_map(|m| rest.strip_prefix(m))
            })
            .or_else(|| after_number(rest))
            .or_else(|| after_hashes(rest));
        match next {
            Some(next) => rest = next.trim_start(),
            None => return rest,
        }
    }
}

/// Phần sau số thứ tự `1. ` hoặc `1) `.
fn after_number(line: &str) -> Option<&str> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let rest = line.get(digits..).filter(|_| digits > 0)?;
    rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "))
}

/// Phần sau dấu tiêu đề.
fn after_hashes(line: &str) -> Option<&str> {
    let marks = line.bytes().take_while(|b| *b == b'#').count();
    let rest = line.get(marks..).filter(|_| (1..=6).contains(&marks))?;
    rest.strip_prefix(' ')
}

fn after_bullet(line: &str) -> Option<&str> {
    ["- ", "* ", "+ "].iter().find_map(|m| line.strip_prefix(m))
}

/// Số từ người dùng viết: không tính ký hiệu markdown và địa chỉ liên kết.
pub fn count_words(text: &str) -> usize {
    text.lines()
        .map(|line| {
            let mut line = Cow::Borrowed(body(line));
            // `[chữ](địa chỉ)` chỉ còn phần chữ; dòng nguồn của trích dẫn cũng là một liên kết
            while let Some(open) = line.find("](") {
                let end = line[open..].find(')').map_or(line.len(), |i| open + i + 1);
                let zbook = line[open + 2..].starts_with("zbook:");
                let start = if zbook {
                    line[..open].rfind('[').unwrap_or(open)
                } else {
                    open
                };
                line.to_mut().replace_range(start..end, " ");
            }
            line.split_whitespace()
                .filter(|w| w.contains(char::is_alphanumeric))
                .count()
        })
        .sum()
}

/// Tên ghi chú lấy từ dòng tiêu đề đầu tiên. `None` khi dòng đó chưa có chữ.
pub fn title_of(text: &str) -> Option<String> {
    let line = body(text.lines().next()?);
    let title: String = line.chars().filter(|c| !"*`~[]".contains(*c)).collect();
    let title = title.trim();
    title
        .contains(char::is_alphanumeric)
        .then(|| title.chars().take(TITLE_MAX).collect::<String>())
        .map(|t| t.trim_end().to_owned())
}

const TITLE_MAX: usize = 120;

/// Một chỗ chèn: chèn `text` ở `at`, rồi đặt con trỏ vào `caret`.
#[derive(Debug, PartialEq)]
pub struct Insert {
    pub at: usize,
    pub text: String,
    pub caret: usize,
}

/// Chèn một khối sau khối có con trỏ (`None`: cuối ghi chú), con trỏ sang dòng trống bên dưới để viết tiếp.
pub fn insert_block(text: &str, caret: Option<usize>, block: &str) -> Insert {
    let at = caret.map_or(text.len(), |at| block_end(text, at));
    insert_at(text, at, block)
}

/// Như [`insert_block`], ở đúng `at`: đầu ghi chú, hoặc cuối một khối.
pub fn insert_at(text: &str, at: usize, block: &str) -> Insert {
    let (before, after) = text.split_at(at);
    // Giữa hai khối phải có đúng một dòng trống, nếu không markdown nối chúng làm một
    let lead = match before.len() - before.trim_end_matches('\n').len() {
        _ if before.is_empty() => "",
        0 => "\n\n",
        1 => "\n",
        _ => "",
    };
    let tail = match after.len() - after.trim_start_matches('\n').len() {
        _ if after.is_empty() => "",
        0 => "\n\n",
        1 if after.len() > 1 => "\n",
        _ => "",
    };
    let block = block.trim_matches('\n');
    let head = format!("{lead}{block}\n\n");
    Insert {
        at,
        caret: at + head.len(),
        text: head + tail,
    }
}

/// Chỗ chèn được một khối mới.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    /// Cuối khối đứng trên, hoặc 0.
    pub at: usize,
    /// Đầu dòng có chữ kế tiếp. `None`: hết ghi chú.
    pub next: Option<usize>,
}

/// Các khe giữa hai khối, từ trên xuống. Trên tiêu đề đầu tiên và phần `---` đầu file thì không chèn được.
pub fn gaps(text: &str) -> Vec<Gap> {
    let mut ends: Vec<usize> = block_stops(text)
        .filter(|(_, blank)| !blank)
        .map(|(line, _)| line.end)
        .collect();
    let last = text.trim_end().len();
    if ends.last().is_none_or(|end| *end < last) && last > 0 {
        ends.push(text.len());
    }
    let first = text.lines().find(|l| !l.trim().is_empty());
    if front_matter(text) == 0 && first.is_none_or(|l| after_hashes(l).is_none()) {
        ends.insert(0, 0);
    }
    let next = |at: usize| {
        let mut start = at;
        for line in text[at..].split_inclusive('\n') {
            if !line.trim().is_empty() {
                return Some(start);
            }
            start += line.len();
        }
        None
    };
    (ends.into_iter())
        .map(|at| Gap { at, next: next(at) })
        .collect()
}

/// Cuối khối có `at`: dòng cuối trước dòng trống hay tiêu đề kế tiếp; khối code, hoặc một mục danh sách nhiều đoạn,
/// thì cả khối. Đang ở dòng trống thì là chính nó.
fn block_end(text: &str, at: usize) -> usize {
    block_stops(text)
        .find(|(line, blank)| line.end >= at && (!blank || line.start <= at))
        .map_or(text.len(), |(line, _)| line.end)
}

/// Dòng cuối của từng khối, và các dòng trống giữa hai khối (`true`).
fn block_stops(text: &str) -> impl Iterator<Item = (Range<usize>, bool)> {
    let empty = |line: &str| line.trim().is_empty();
    let indented = |line: &str| line.starts_with("  ") || line.starts_with('\t');
    let mut fence: Option<&str> = None;
    // Dòng này thuộc một danh sách; dòng trước là dòng trống
    let (mut list, mut gap) = (false, false);
    let mut next_start = 0;
    let head = front_matter(text);
    text.split('\n').filter_map(move |line| {
        let start = next_start;
        let end = start + line.len();
        next_start = end + 1;
        if end < head {
            return None;
        }
        let blank = empty(line);
        if fence.is_none() && !blank {
            let trimmed = line.trim_start();
            let item = after_bullet(trimmed).or_else(|| after_number(trimmed));
            list = item.is_some() || list && (!gap || indented(line));
        }
        gap = blank;
        fence = after_line(fence, line);
        if fence.is_some() {
            return None;
        }
        let mut below = text[end..].split('\n').skip(1);
        let next = below.next().unwrap_or_default();
        let mut goes_on = || list && below.find(|l| !empty(l)).is_some_and(indented);
        let last = [line, next].iter().any(|l| after_hashes(l).is_some());
        (blank || last || empty(next) && !goes_on()).then_some((start..end, blank))
    })
}

/// Hết phần khai báo giữa hai dòng `---` ở đầu file; 0 khi không có. App khác chỉ nhận ra nó ở byte đầu tiên.
/// `---` rồi tới dòng trống là một đường kẻ, như Pandoc.
pub(super) fn front_matter(text: &str) -> usize {
    let mut lines = text.split_inclusive('\n').peekable();
    let Some(first) = lines.next().filter(|l| l.trim_end() == "---") else {
        return 0;
    };
    if lines.peek().is_none_or(|l| l.trim().is_empty()) {
        return 0;
    }
    let mut start = first.len();
    for line in lines {
        let mark = line.trim_end();
        if matches!(mark, "---" | "...") {
            return start + mark.len();
        }
        start += line.len();
    }
    0
}

pub fn on_blank_line(text: &str, at: usize) -> bool {
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
    text[start..end].trim().is_empty()
}

/// Khối code hoặc công thức còn mở sau dòng này, theo dấu mở của nó.
pub(super) fn after_line<'a>(open: Option<&'a str>, line: &'a str) -> Option<&'a str> {
    match (open, fence_mark(line)) {
        (Some(open), Some(mark)) if mark.starts_with(open) && line.trim() == mark => None,
        (Some(open), _) => Some(open),
        (None, mark) => mark,
    }
}

/// Dấu mở hoặc đóng khối code và khối công thức.
fn fence_mark(line: &str) -> Option<&str> {
    let line = line.trim();
    if line == "$$" {
        return Some(line);
    }
    let c = line.chars().next().filter(|c| "`~".contains(*c))?;
    let rest = line.trim_start_matches(c);
    let mark = &line[..line.len() - rest.len()];
    (mark.len() >= 3 && !(c == '`' && rest.contains('`'))).then_some(mark)
}

/// Kiểu của một khối.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Heading(usize),
    List,
    Todo,
    Quote,
    Code,
    Math,
}

/// Dấu `/` ngay trước con trỏ có mở menu không: ở đầu dòng hoặc sau dấu cách, và không nằm trong code hay công thức.
pub fn opens_menu(text: &str, caret: usize) -> bool {
    let Some(before) = text[..caret].strip_suffix('/') else {
        return false;
    };
    let line = before.rfind('\n').map_or(0, |i| i + 1);
    let mut fence: Option<&str> = None;
    for line in before[..line].lines() {
        fence = after_line(fence, line);
    }
    let line = &before[line..];
    let inline = |mark| line.matches(mark).count() % 2 == 1;
    fence.is_none()
        && !inline('`')
        && !inline('$')
        && line.chars().next_back().is_none_or(char::is_whitespace)
}

/// Chữ đã gõ sau dấu `/` ở `start`. `None`: con trỏ đã ra khỏi đó.
pub fn menu_filter(text: &str, start: usize, caret: usize) -> Option<&str> {
    let typed = text.get(start..caret)?.strip_prefix('/')?;
    (!typed.contains('\n')).then_some(typed)
}

/// Chữ của một dòng khi đổi kiểu khối, và dòng đó có phải một việc đã xong không. Khác [`body`]: chỉ bỏ dấu trích
/// dẫn và **một** dấu khối, những gì sau đó là chữ của người dùng (`## 1. Kỳ vọng` có số là chữ của tiêu đề).
/// `numbers`: bỏ cả số thứ tự đầu dòng.
fn unmarked(line: &str, numbers: bool) -> (&str, bool) {
    let mut rest = line.trim_start();
    while let Some(next) = rest.strip_prefix('>') {
        rest = next.trim_start();
    }
    if let Some(next) = after_hashes(rest) {
        return (next.trim_start(), false);
    }
    let number = || after_number(rest).filter(|_| numbers);
    let Some(item) = after_bullet(rest).or_else(number).map(str::trim_start) else {
        return (rest, false);
    };
    let done = ["[x] ", "[X] "].iter().find_map(|m| item.strip_prefix(m));
    let task = done.or_else(|| item.strip_prefix("[ ] "));
    (task.map_or(item, str::trim_start), done.is_some())
}

/// Đổi dòng có `typed` (dấu `/` và chữ lọc, sẽ bỏ) thành khối kiểu `block`:
/// `(khoảng của dòng, dòng mới, chỗ con trỏ trong ghi chú)`.
pub fn set_block(text: &str, typed: Range<usize>, block: Block) -> (Range<usize>, String, usize) {
    let start = text[..typed.start].rfind('\n').map_or(0, |i| i + 1);
    let end = (text[typed.end..].find('\n')).map_or(text.len(), |i| typed.end + i);
    let (before, after) = (&text[start..typed.start], &text[typed.end..end]);
    let line = format!("{before}{after}");
    let (rest, done) = unmarked(&line, matches!(block, Block::List | Block::Todo));
    let empty = rest.trim().is_empty();
    let indent = &line[..line.len() - line.trim_start().len()];
    // Con trỏ ở lại đúng chữ đang đứng, tính từ đầu phần chữ
    let within = before.len().saturating_sub(line.len() - rest.len());
    let marked = |mark: String| {
        let caret = mark.len() + within;
        (mark + rest, caret)
    };
    let (new, caret) = match block {
        Block::Heading(level) => marked(format!("{} ", "#".repeat(level))),
        Block::List => marked(format!("{indent}- ")),
        Block::Todo => marked(format!("{indent}- [{}] ", if done { 'x' } else { ' ' })),
        Block::Quote => marked("> ".into()),
        Block::Code if empty => ("```\n\n```".into(), 4),
        Block::Code => {
            let line = line.trim_end();
            (format!("{line}\n\n```\n\n```"), line.len() + 6)
        }
        Block::Math if empty => ("$$\n\n$$".into(), 3),
        Block::Math => (format!("{before}$${after}"), before.len() + 1),
    };
    (start..end, new, start + caret)
}

/// Đoạn người học tự viết ngay dưới một trích dẫn PDF.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnWords {
    /// Khoảng của đoạn trong ghi chú, không tính khoảng trắng hai đầu.
    pub at: Range<usize>,
    pub source: NoteLink,
}

/// `at` nằm trong đoạn có chữ ngay dưới một trích dẫn PDF.
pub fn own_words(text: &str, at: usize) -> Option<OwnWords> {
    // Tiêu đề, khối trích, khối code và công thức không phải lời kể lại
    let plain = |line: &&str| {
        let line = line.trim();
        let marked = line.starts_with('>') || after_hashes(line).is_some();
        !line.is_empty() && !marked && fence_mark(line).is_none()
    };
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
    Some(&text[start..end]).filter(plain)?;
    let above = text[..start].split_terminator('\n').rev().take_while(plain);
    let below = text[end..].split('\n').skip(1).take_while(plain);
    let start = start - above.map(|l| l.len() + 1).sum::<usize>();
    let end = end + below.map(|l| l.len() + 1).sum::<usize>();
    let whole = &text[start..end];
    let from = start + whole.len() - whole.trim_start().len();
    Some(OwnWords {
        at: from..from + whole.trim().len(),
        source: source_above(text, start)?,
    })
}

/// Trích dẫn PDF ngay trên dòng có `at`, chỉ cách bằng dòng trống và lời chép từ AI.
pub fn source_above(text: &str, at: usize) -> Option<NoteLink> {
    let mut block = quoted_above(text, at)?;
    while is_ai_block(&text[block.clone()]) {
        block = quoted_above(text, block.start)?;
    }
    let link = scan_note(&text[block]).pop()?;
    (!link.quote.is_empty()).then_some(link)
}

/// Các dòng `>` liền nhau ở trên dòng có `at`, chỉ cách bằng dòng trống.
fn quoted_above(text: &str, at: usize) -> Option<Range<usize>> {
    let line = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let above = text[..line].trim_end();
    let quoted = |l: &&str| l.trim_start().starts_with('>');
    let lines = above.split('\n').rev().take_while(quoted);
    let len = lines.map(|l| l.len() + 1).sum::<usize>();
    let start = (above.len() + 1).checked_sub(len).filter(|_| len > 0)?;
    Some(start..above.len())
}

/// Khối trích chứa liên kết `link`, từ dòng chữ trích đầu tiên tới dòng có liên kết. Trích hai lần cùng một đoạn thì
/// lấy chỗ gần dòng `near` nhất.
pub fn quote_block(text: &str, link: &LinkTarget, near: u32) -> Option<Range<usize>> {
    let links = scan_note(text);
    let mine = |l: &&NoteLink| l.target == *link && !l.quote.is_empty();
    let last = (links.iter().filter(mine))
        .map(|l| l.line)
        .min_by_key(|line| line.abs_diff(near))?;
    let above = links.iter().map(|l| l.line + 1).filter(|l| *l <= last);
    let floor = above.max().unwrap_or(0);
    let mut lines = Vec::new();
    let mut start = 0;
    for line in text.split('\n').take(last as usize + 1) {
        lines.push(start..start + line.len());
        start += line.len() + 1;
    }
    let end = lines.last()?.end;
    let quoted = |l: &&Range<usize>| text[(*l).clone()].trim_start().starts_with('>');
    let first = (lines[floor as usize..].iter().rev())
        .take_while(quoted)
        .last()?;
    Some(first.start..end)
}

/// Các đoạn tự viết ngay dưới những trích dẫn `link`, từ trên xuống.
pub fn paragraphs_under(text: &str, link: &LinkTarget) -> Vec<Range<usize>> {
    let ends: Vec<usize> = text.match_indices('\n').map(|(i, _)| i + 1).collect();
    let mine = |l: &NoteLink| l.target == *link && !l.quote.is_empty();
    let mut all: Vec<_> = (scan_note(text).into_iter().filter(mine))
        .filter_map(|l| {
            let mut at = *ends.get(l.line as usize)?;
            loop {
                let below = text[at..].trim_start();
                at = text.len() - below.len();
                let quoted = below
                    .split_inclusive('\n')
                    .take_while(|l| l.starts_with('>'));
                let len = quoted.map(str::len).sum::<usize>();
                if len == 0 || !is_ai_block(&below[..len]) {
                    break own_words(text, at);
                }
                at += len;
            }
        })
        .filter(|own| own.source.target == *link)
        .map(|own| own.at)
        .collect();
    all.dedup();
    all
}

/// Con trỏ ở dòng trống ngay dưới một trích dẫn PDF hoặc lời của AI: mời viết lại bằng lời của mình.
pub fn wants_own_words(text: &str, caret: usize) -> bool {
    if !on_blank_line(text, caret) {
        return false;
    }
    quoted_above(text, caret).is_some_and(|block| {
        let block = &text[block];
        let last = block.lines().next_back().unwrap_or_default();
        last.contains("](zbook://doc/") || is_ai_block(block)
    })
}

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    /// Số đoạn giống nhau liền nhau.
    Same(usize),
    Differs(String),
}

/// So hai bản theo đoạn (cách nhau bằng dòng trống), mỗi bên một cột.
pub fn compare(left: &str, right: &str) -> (Vec<Part>, Vec<Part>) {
    let (a, b) = (blocks(left), blocks(right));
    let pairs = common(&a, &b);
    (
        column(&a, pairs.iter().map(|p| p.0)),
        column(&b, pairs.iter().map(|p| p.1)),
    )
}

fn blocks(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        if line.trim().is_empty() {
            open = false;
        } else if open && let Some(last) = out.last_mut() {
            last.push('\n');
            last.push_str(line);
        } else {
            out.push(line.to_owned());
            open = true;
        }
    }
    out
}

/// Vượt mức này thì chỉ so đầu và cuối, để không tính hàng triệu ô.
const COMPARE_MAX: usize = 4_000_000;

/// Các cặp đoạn giống nhau, theo thứ tự ở cả hai bên.
fn common(a: &[String], b: &[String]) -> Vec<(usize, usize)> {
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (n, m) = (a.len() - head - tail, b.len() - head - tail);
    let mut pairs: Vec<_> = (0..head).map(|i| (i, i)).collect();
    if n * m <= COMPARE_MAX {
        let (x, y) = (&a[head..head + n], &b[head..head + m]);
        let mut best = vec![0u32; (n + 1) * (m + 1)];
        let at = |i: usize, j: usize| i * (m + 1) + j;
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                best[at(i, j)] = if x[i] == y[j] {
                    best[at(i + 1, j + 1)] + 1
                } else {
                    best[at(i + 1, j)].max(best[at(i, j + 1)])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n && j < m {
            if x[i] == y[j] {
                pairs.push((head + i, head + j));
                (i, j) = (i + 1, j + 1);
            } else if best[at(i + 1, j)] >= best[at(i, j + 1)] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    pairs.extend((0..tail).map(|k| (head + n + k, head + m + k)));
    pairs
}

fn column(blocks: &[String], same: impl Iterator<Item = usize>) -> Vec<Part> {
    let mut same = same.peekable();
    let mut out: Vec<Part> = Vec::new();
    for (i, block) in blocks.iter().enumerate() {
        if same.next_if_eq(&i).is_none() {
            out.push(Part::Differs(block.clone()));
        } else if let Some(Part::Same(n)) = out.last_mut() {
            *n += 1;
        } else {
            out.push(Part::Same(1));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbook_core::PageIx;
    use zbook_core::anchor::TextPos;

    #[test]
    fn own_words_are_the_paragraph_right_under_a_quote() {
        const QUOTE: &str =
            "> Kỳ vọng.\n> [Sách, tr. 4](zbook://doc/00000000000000a1?p=4&s=0&e=9&r=1)";
        let own = |text: &str, part: &str| {
            let at = text.find(part).unwrap() + part.len();
            own_words(text, at).map(|own| (text[own.at].to_owned(), own.source.quote))
        };
        let quoted = |words: &str| Some((words.to_owned(), "Kỳ vọng.".to_owned()));
        let text = format!("{QUOTE}\n\nmột  \nhai\n\nba");
        assert_eq!(own(&text, "một"), quoted("một  \nhai"));
        assert_eq!(own(&text, "hai"), quoted("một  \nhai"));
        assert_eq!(own(&text, "ba"), None, "không nằm ngay dưới trích dẫn");
        assert_eq!(own(&text, "> Kỳ"), None);
        assert_eq!(own(&text, "&r=1)\n"), None, "dòng trống");
        // Dính liền dưới trích dẫn, hay cách nhiều dòng trống, cũng là lời của mình
        assert_eq!(own(&format!("x\n\n{QUOTE}\n một"), "một"), quoted("một"));
        let list = format!("{QUOTE}\n\n\n\n- một\n- hai");
        assert_eq!(own(&list, "hai"), quoted("- một\n- hai"));
        for other in ["# một", "$$\nmột", "```\nmột"] {
            assert_eq!(own(&format!("{QUOTE}\n\n{other}"), "một"), None, "{other}");
        }
        // Trích dẫn không phải từ PDF, hoặc là lời của AI
        assert_eq!(own("> Kỳ vọng.\n\nmột", "một"), None);
        assert_eq!(own(&format!("> [!ai] AI\n{QUOTE}\n\nmột"), "một"), None);
        // Chép lời AI xen vào giữa thì đoạn mình viết vẫn là về trích dẫn đó
        let asked = format!("{QUOTE}\n\n> [!ai] Từ AI\n> lời AI\n\n> [!ai] Từ AI\n> nữa\n\nmột");
        assert_eq!(own(&asked, "một"), quoted("một"));
        let link = scan_note(&asked).remove(0).target;
        let under = paragraphs_under(&asked, &link);
        assert_eq!(under.len(), 1);
        assert_eq!(&asked[under[0].clone()], "một");
        assert_eq!(
            own(&asked.replace("Từ AI\n> nữa", "x\n\n> khác"), "một"),
            None
        );
    }

    #[test]
    fn a_quote_block_runs_from_its_words_to_its_link() {
        let link = |start: u32| LinkTarget {
            doc_prefix: [0x11; 8],
            start: TextPos {
                page: PageIx(0),
                ch: start,
            },
            end: TextPos {
                page: PageIx(0),
                ch: 99,
            },
            text_rev: 1,
        };
        let source =
            |start| format!("[GT, tr. 1](zbook://doc/1111111111111111?p=1&s={start}&e=99&r=1)");
        let text = format!(
            "mở\n\n> một\n> hai\n> {}\n> ba {}\n\n{}\n\n> bốn\n> {}",
            source(1),
            source(2),
            source(3),
            source(1),
        );
        let block = |start, near| quote_block(&text, &link(start), near).map(|r| &text[r]);
        assert_eq!(
            block(1, 4),
            Some(&*format!("> một\n> hai\n> {}", source(1)))
        );
        assert_eq!(block(2, 5), Some(&*format!("> ba {}", source(2))));
        // Trích lại cùng đoạn ở dưới, và chữ đã xê dịch từ lần lưu cuối
        assert_eq!(block(1, 30), Some(&*format!("> bốn\n> {}", source(1))));
        // Liên kết đứng một mình thì không phải khối trích
        assert_eq!((block(3, 7), block(4, 0)), (None, None));
    }

    #[test]
    fn a_patch_touches_only_what_changed() {
        for (old, new) in [
            ("một\nhai\nba", "một\nhai rưỡi\nba"),
            ("aaa", "aa"),
            ("", "chữ"),
            ("chữ", ""),
            ("giống", "giống"),
            ("tiếng", "tiêng"),
            ("ế", "ề"),
        ] {
            let (range, with) = patch(old, new);
            let mut got = old.to_owned();
            got.replace_range(range, with);
            assert_eq!(got, new);
        }
        let (range, with) = patch("một\nhai\nba", "một\nhai rưỡi\nba");
        assert_eq!((range, with), (9..9, " rưỡi"));
    }

    #[test]
    fn the_caret_stays_on_its_text() {
        // "abcXYZdef": thay XYZ bằng 5 byte
        assert_eq!(follow(2, &(3..6), 5), 2);
        assert_eq!(follow(8, &(3..6), 5), 10);
        assert_eq!(follow(4, &(3..6), 5), 3);
    }

    #[test]
    fn a_note_opens_after_the_heading_marks() {
        assert_eq!(first_caret("## Đầu"), 3);
        assert_eq!(first_caret("#nhãn"), 0);
        assert_eq!(first_caret("####### bảy"), 0);
        assert_eq!(first_caret(""), 0);
    }

    #[test]
    fn links_wrap_the_selection() {
        assert_eq!(wrap_link("bảng", None), ("[bảng]()".into(), 9));
        assert_eq!(wrap_link("", None), ("[]()".into(), 1));
        assert_eq!(
            wrap_link("b", Some(" https://a.vn ")),
            ("[b](https://a.vn)".into(), 17)
        );
        assert_eq!(wrap_link("b", Some("file:///x")).0, "[b]()");
    }

    #[test]
    fn words_leave_out_the_markup() {
        assert_eq!(count_words(""), 0);
        assert_eq!(count_words("# "), 0);
        assert_eq!(count_words("## Kỳ vọng\n\n- [ ] đọc **lại**\n---"), 4);
        assert_eq!(count_words("1. xem [bảng tra](https://a.vn/b) nhé"), 4);
        assert_eq!(
            count_words("> E là số.\n> [Giáo trình, tr. 1](zbook://doc/x?p=1)"),
            3
        );
        assert_eq!(count_words("[dở](https://a.vn"), 1);
    }

    #[test]
    fn a_title_comes_from_the_first_line() {
        assert_eq!(
            title_of("# Kỳ vọng **có** điều kiện\nx").as_deref(),
            Some("Kỳ vọng có điều kiện")
        );
        assert_eq!(
            title_of("Không dấu thăng").as_deref(),
            Some("Không dấu thăng")
        );
        assert_eq!(title_of("# \nx"), None);
        assert_eq!(title_of("# …"), None);
        assert_eq!(title_of(""), None);
        assert_eq!(title_of(&"ấ".repeat(500)).unwrap().chars().count(), 120);
    }

    #[test]
    fn two_versions_show_only_what_differs() {
        let (left, right) = compare(
            "# A\n\nmột\n\nhai của tôi\n\nba\n\nbốn",
            "# A\n\nmột\n\nhai của họ\nthêm\n\nba\n\nbốn",
        );
        assert_eq!(
            left,
            [
                Part::Same(2),
                Part::Differs("hai của tôi".into()),
                Part::Same(2)
            ]
        );
        assert_eq!(
            right,
            [
                Part::Same(2),
                Part::Differs("hai của họ\nthêm".into()),
                Part::Same(2)
            ]
        );
        assert_eq!(compare("", "x"), (vec![], vec![Part::Differs("x".into())]));
        let (left, right) = compare("a\n\nx\n\nb\n\ny", "x\n\ny\n\nz");
        assert_eq!(
            left,
            [
                Part::Differs("a".into()),
                Part::Same(1),
                Part::Differs("b".into()),
                Part::Same(1)
            ]
        );
        assert_eq!(right, [Part::Same(2), Part::Differs("z".into())]);
    }

    /// `|` là con trỏ. Trả về ghi chú sau khi chèn khối `> t`.
    fn quoted(marked: &str) -> String {
        let caret = marked.find('|').unwrap();
        let text = marked.replacen('|', "", 1);
        let Insert {
            at,
            text: new,
            caret,
        } = insert_block(&text, Some(caret), "> t");
        let mut out = text.clone();
        out.insert_str(at, &new);
        out.insert(caret, '|');
        out
    }

    #[test]
    fn a_block_goes_after_the_one_with_the_caret() {
        for (before, after) in [
            ("|", "> t\n\n|"),
            ("mộ|t", "một\n\n> t\n\n|"),
            ("một|\n", "một\n\n> t\n\n|\n"),
            ("một|\n\nhai", "một\n\n> t\n\n|\n\nhai"),
            // Cùng đoạn: không chèn vào giữa
            ("m|ột\nhai\n\nba", "một\nhai\n\n> t\n\n|\n\nba"),
            // Con trỏ ở dòng trống: chèn ngay đó, không thừa dòng trống
            ("một\n\n|", "một\n\n> t\n\n|"),
            ("một\n|", "một\n\n> t\n\n|"),
            ("một\n\n|\n\nhai", "một\n\n> t\n\n|\n\nhai"),
            ("một\n|\nhai", "một\n\n> t\n\n|\n\nhai"),
            // Khối code và công thức có dòng trống bên trong
            (
                "```\na|\n\nb\n```\n\nx",
                "```\na\n\nb\n```\n\n> t\n\n|\n\nx",
            ),
            ("$$\nx|\n\ny\n$$", "$$\nx\n\ny\n$$\n\n> t\n\n|"),
            ("```\na|\n\nb", "```\na\n\nb\n\n> t\n\n|"),
            // Tiêu đề mở mục mới dù không có dòng trống phía trên
            ("# A\nmột|\n# B\nhai", "# A\nmột\n\n> t\n\n|\n\n# B\nhai"),
            ("# A|\nmột", "# A\n\n> t\n\n|\n\nmột"),
            ("```\na|\n# b\n```", "```\na\n# b\n```\n\n> t\n\n|"),
            // Một mục danh sách có thể gồm nhiều đoạn
            (
                "- a|\n\n  vẫn là a\n- b\n\nx",
                "- a\n\n  vẫn là a\n- b\n\n> t\n\n|\n\nx",
            ),
            (
                "1. a|\n\n\n   - b\n\n   c\n\nx",
                "1. a\n\n\n   - b\n\n   c\n\n> t\n\n|\n\nx",
            ),
            ("- a\n|\n  b", "- a\n\n> t\n\n|\n\n  b"),
            ("- a|\n\nb\n\n  c", "- a\n\n> t\n\n|\n\nb\n\n  c"),
            ("a|\n\n  b", "a\n\n> t\n\n|\n\n  b"),
        ] {
            assert_eq!(quoted(before), after, "{before:?}");
        }
        let end = insert_block("một\n\nhai\n", None, "> t");
        assert_eq!((end.at, end.text.as_str()), (11, "\n> t\n\n"));
    }

    #[test]
    fn gaps_are_between_blocks_only() {
        // `|` ở mỗi chỗ chèn được
        for marked in [
            "|",
            "# A|\n\nmột\nvẫn một|\n\n\nhai|",
            "|một|\n# B|\nhai|\n",
            "# A|\n\n- a\n- b\n\n  vẫn b|\n\n> t\n> u|\n\n```\nx\n\n# y\n```|\n\nz|",
            "# A|\n\n```\nchưa đóng\n\nx|",
            "---\ntags: x\n\nb: 1\n---|\n\n# A|\n\nmột|",
            "---\na: 1\n---\nmột|",
            "|---|\n\nmột|\n\n---|",
        ] {
            let text = marked.replace('|', "");
            let mut out = text.clone();
            let all = gaps(&text);
            for gap in all.iter().rev() {
                out.insert(gap.at, '|');
                let next = gap.next.map(|at| text[at..].chars().next());
                assert!(
                    next.is_none_or(|c| c.is_some_and(|c| c != '\n')),
                    "{marked:?}"
                );
                // Thả vào khe thì đúng khe đó, không trôi xuống khối dưới
                if gap.at > 0 {
                    assert_eq!(insert_block(&text, Some(gap.at), "> t").at, gap.at);
                }
            }
            assert_eq!(out, marked);
            assert_eq!(all.last().unwrap().next, None);
        }
    }

    #[test]
    fn invites_own_words_right_under_a_quote() {
        let quote = "> t\n> [A, tr. 1](zbook://doc/00?p=1)";
        for (text, want) in [
            (format!("{quote}\n\n|"), true),
            (format!("{quote}\n|"), true),
            (format!("{quote}\n\n|\n\nhai"), true),
            (format!("{quote}\n\nđã viết|"), false),
            (format!("{quote}\n\nđã viết\n\n|"), false),
            ("> câu thường\n\n|".into(), false),
            ("> [!ai] Từ AI\n> lời AI\n\n|".into(), true),
            ("|".into(), false),
        ] {
            let caret = text.find('|').unwrap();
            assert_eq!(
                wants_own_words(&text.replacen('|', "", 1), caret),
                want,
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_slash_opens_the_menu_only_where_a_block_can_start() {
        for (text, want) in [
            ("/", true),
            ("một\n/", true),
            ("một /", true),
            ("- /", true),
            ("và/", false),
            ("https:/", false),
            ("`a /", false),
            ("$x /", false),
            ("```\n/", false),
            ("```\na\n```\n/", true),
            ("$$\n/", false),
            ("một", false),
        ] {
            assert_eq!(opens_menu(text, text.len()), want, "{text:?}");
        }
    }

    #[test]
    fn a_line_turns_into_the_chosen_block() {
        // `/…|` là chữ đã gõ; kết quả có `|` ở con trỏ
        let turned = |marked: &str, block| {
            let caret = marked.find('|').unwrap();
            let text = marked.replacen('|', "", 1);
            let slash = text[..caret].rfind('/').unwrap();
            let (range, with, caret) = set_block(&text, slash..caret, block);
            let mut out = text;
            out.replace_range(range, &with);
            out.insert(caret, '|');
            out
        };
        for (before, block, after) in [
            ("/|", Block::Heading(1), "# |"),
            ("a\n/tieu|\nb", Block::Heading(2), "a\n## |\nb"),
            ("một /h1|", Block::Heading(1), "# một |"),
            ("/h2|một", Block::Heading(2), "## |một"),
            ("### một /|", Block::Heading(1), "# một |"),
            ("- /|", Block::Todo, "- [ ] |"),
            ("  - một /|", Block::List, "  - một |"),
            ("> một /|", Block::List, "- một |"),
            ("một /|", Block::Quote, "> một |"),
            ("a\n/|\nb", Block::Code, "a\n```\n|\n```\nb"),
            ("một /|", Block::Code, "một\n\n```\n|\n```"),
            ("/|", Block::Math, "$$\n|\n$$"),
            ("vì /| nên", Block::Math, "vì $|$ nên"),
        ] {
            assert_eq!(turned(before, block), after, "{before:?}");
        }
    }

    #[test]
    fn a_new_block_keeps_the_words_of_the_line() {
        let turned = |line: &str, block| {
            let text = format!("{line} /x");
            let typed = line.len() + 1..text.len();
            set_block(&text, typed, block).1.trim_end().to_owned()
        };
        for (line, block, want) in [
            ("## 1. Kỳ vọng", Block::Heading(1), "# 1. Kỳ vọng"),
            ("## 2024) tổng kết", Block::Heading(3), "### 2024) tổng kết"),
            ("1. Kỳ vọng", Block::Heading(1), "# 1. Kỳ vọng"),
            ("1. Kỳ vọng", Block::Quote, "> 1. Kỳ vọng"),
            ("1. Kỳ vọng", Block::List, "- Kỳ vọng"),
            ("- 3. bài ba", Block::Todo, "- [ ] 3. bài ba"),
            ("# - 5 độ", Block::Quote, "> - 5 độ"),
            ("- # thẻ", Block::List, "- # thẻ"),
            ("[x] là ẩn", Block::List, "- [x] là ẩn"),
            ("> > a", Block::Heading(2), "## a"),
            // Việc đã xong vẫn là đã xong
            ("  - [x] đọc", Block::Todo, "  - [x] đọc"),
            ("- [x] đọc", Block::List, "- đọc"),
        ] {
            assert_eq!(turned(line, block), want, "{line:?}");
        }
    }

    /// Mọi chỗ con trỏ trên các mẫu khó: không hoảng, chèn không cắt đôi dòng nào.
    #[test]
    fn edits_are_safe_at_every_caret() {
        for text in [
            "",
            "\n\n\n",
            "# Kỳ vọng\n\n- a\n  - b\n\n  c\n\n```rs\nx\n\ny\n```\n",
            "---\ntitle: a\n---\n\n| a | b |\n|---|---|\n| 1 | 2 |",
            "$$\nx\n\ny\n$$\nhai\n   \n~~~\n```\n",
            "vie\u{302}\u{323}t nga\u{300}y\r\nb\r\n",
        ] {
            for at in (0..=text.len()).filter(|i| text.is_char_boundary(*i)) {
                for caret in [None, Some(at)] {
                    let new = insert_block(text, caret, "> t");
                    let mut out = text.to_owned();
                    out.insert_str(new.at, &new.text);
                    assert_eq!(new.text.trim_matches('\n'), "> t");
                    assert!(on_blank_line(&out, new.caret), "{text:?} {at}");
                }
                opens_menu(text, at);
                wants_own_words(text, at);
                let mut with = text.to_owned();
                with.insert_str(at, "/h");
                for block in [
                    Block::Heading(1),
                    Block::List,
                    Block::Todo,
                    Block::Quote,
                    Block::Code,
                    Block::Math,
                ] {
                    let (range, new, caret) = set_block(&with, at..at + 2, block);
                    let mut out = with.clone();
                    out.replace_range(range, &new);
                    assert!(out.is_char_boundary(caret), "{with:?} {block:?}");
                }
            }
        }
    }
}
