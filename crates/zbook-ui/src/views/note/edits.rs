//! Các phép tính trên chữ của ghi chú, không dính giao diện.

use std::borrow::Cow;
use std::ops::Range;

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

pub fn wrap_math(chosen: &str) -> (String, usize) {
    let text = format!("${chosen}$");
    let at = if chosen.is_empty() { 1 } else { text.len() };
    (text, at)
}

/// Dấu markdown đầu dòng: tiêu đề, trích dẫn, danh sách, việc cần làm.
fn body(line: &str) -> &str {
    let mut rest = line.trim_start();
    loop {
        let next = rest
            .strip_prefix('>')
            .or_else(|| ["- ", "* ", "+ "].iter().find_map(|m| rest.strip_prefix(m)))
            .or_else(|| {
                ["[ ] ", "[x] ", "[X] "]
                    .iter()
                    .find_map(|m| rest.strip_prefix(m))
            })
            .or_else(|| {
                let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
                let rest = rest.get(digits..).filter(|_| digits > 0)?;
                rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "))
            })
            .or_else(|| {
                let marks = rest.bytes().take_while(|b| *b == b'#').count();
                (1..=6)
                    .contains(&marks)
                    .then(|| rest[marks..].strip_prefix(' '))
                    .flatten()
            });
        match next {
            Some(next) => rest = next.trim_start(),
            None => return rest,
        }
    }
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
    let at = caret.map_or(text.trim_end_matches('\n').len(), |at| block_end(text, at));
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

/// Cuối khối có `at`: dòng cuối trước dòng trống kế tiếp, khối code thì cả khối. Đang ở dòng trống thì là chính nó.
fn block_end(text: &str, at: usize) -> usize {
    let mut fence: Option<&str> = None;
    let mut start = 0;
    for line in text.split('\n') {
        let end = start + line.len();
        let blank = line.trim().is_empty();
        fence = after_line(fence, line);
        if end >= at && fence.is_none() {
            let next = text[end..].split('\n').nth(1);
            if blank || next.is_none_or(|next| next.trim().is_empty()) {
                return end;
            }
        }
        start = end + 1;
    }
    text.len()
}

/// Khối code hoặc công thức còn mở sau dòng này, theo dấu mở của nó.
fn after_line<'a>(open: Option<&'a str>, line: &'a str) -> Option<&'a str> {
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

/// Đổi dòng có `typed` (dấu `/` và chữ lọc, sẽ bỏ) thành khối kiểu `block`:
/// `(khoảng của dòng, dòng mới, chỗ con trỏ trong ghi chú)`.
pub fn set_block(text: &str, typed: Range<usize>, block: Block) -> (Range<usize>, String, usize) {
    let start = text[..typed.start].rfind('\n').map_or(0, |i| i + 1);
    let end = (text[typed.end..].find('\n')).map_or(text.len(), |i| typed.end + i);
    let (before, after) = (&text[start..typed.start], &text[typed.end..end]);
    let line = format!("{before}{after}");
    let rest = body(&line);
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
        Block::Todo => marked(format!("{indent}- [ ] ")),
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

/// Con trỏ ở dòng trống ngay dưới một trích dẫn PDF: mời viết lại bằng lời của mình.
pub fn wants_own_words(text: &str, caret: usize) -> bool {
    let line = text[..caret].rfind('\n').map_or(0, |i| i + 1);
    let end = text[caret..].find('\n').map_or(text.len(), |i| caret + i);
    if !text[line..end].trim().is_empty() {
        return false;
    }
    let above = text[..line].trim_end().lines().next_back();
    above.is_some_and(|l| l.trim_start().starts_with('>') && l.contains("](zbook://doc/"))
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
        assert_eq!(wrap_math(""), ("$$".into(), 1));
        assert_eq!(wrap_math("x^2"), ("$x^2$".into(), 5));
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
        ] {
            assert_eq!(quoted(before), after, "{before:?}");
        }
        let end = insert_block("một\n\nhai\n", None, "> t");
        assert_eq!((end.at, end.text.as_str()), (10, "\n\n> t\n\n"));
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
}
