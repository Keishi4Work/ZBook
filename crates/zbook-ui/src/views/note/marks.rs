//! Bật tắt đậm, nghiêng, gạch ngang, code và công thức cho chữ đang chọn (NOTE-02).
//!
//! Chỉ thêm bớt dấu markdown, không bao giờ đổi chữ nằm giữa các dấu.

use super::edits::{after_line, body};
use crate::actions::TextMark as Mark;
use std::ops::Range;

impl Mark {
    fn text(self) -> &'static str {
        match self {
            Self::Bold => "**",
            Self::Italic => "*",
            Self::Strike => "~~",
            Self::Code => "`",
            Self::Math => "$",
        }
    }

    /// Các cách viết của cùng một kiểu: app khác có thể dùng `_`.
    fn has(self, mark: &str) -> bool {
        match self {
            Self::Bold => matches!(mark, "**" | "__"),
            Self::Italic => matches!(mark, "*" | "_"),
            _ => mark == self.text(),
        }
    }
}

/// Dài đứng trước: `**` cũng bắt đầu bằng `*`.
const PAIRS: [&str; 8] = ["**", "__", "~~", "==", "*", "_", "`", "$"];

/// Chữ đang chọn trên một dòng.
struct Piece {
    range: Range<usize>,
    /// Các cặp dấu ôm sát nó, và chỗ của từng dấu.
    around: Vec<(&'static str, usize, usize)>,
}

#[derive(Debug, PartialEq)]
pub struct Toggled {
    pub range: Range<usize>,
    pub text: String,
    /// Vùng chọn sau khi thay, để bấm lần nữa thì về như cũ.
    pub selection: Range<usize>,
}

/// `None`: vùng chọn không có chữ nào mang được dấu, như trong khối code.
pub fn toggle(text: &str, selection: Range<usize>, mark: Mark) -> Option<Toggled> {
    let pieces = pieces(text, &selection);
    let (first, last) = (pieces.first()?, pieces.last()?);
    let (start, end) = (first.range.start, last.range.end);
    let mut edits: Vec<(Range<usize>, &str)> = Vec::new();
    let on = pieces.iter().all(|p| p.layer(mark).is_some());
    for piece in &pieces {
        match piece.layer(mark) {
            Some((mark, open, close)) if on => {
                edits.push((open..open + mark.len(), ""));
                edits.push((close..close + mark.len(), ""));
            }
            None if !on => {
                let with = mark.text();
                let around = piece.outside_code();
                edits.push((around.start..around.start, with));
                edits.extend(piece.inner(text, with));
                edits.push((around.end..around.end, with));
            }
            _ => {}
        }
    }
    let from = edits.first()?.0.start;
    let to = edits.last()?.0.end;
    let (mut out, mut at) = (String::new(), from);
    for (range, with) in &edits {
        out.push_str(&text[at..range.start]);
        out.push_str(with);
        at = range.end;
    }
    let moved = |at: usize, first: bool| {
        let before = edits.iter().filter(|(range, _)| {
            range.end < at || range.end == at && (first || range.start < range.end)
        });
        before.fold(at, |at, (range, with)| at + with.len() - range.len())
    };
    let selection = moved(start, true)..moved(end, false);
    Some(Toggled {
        range: from..to,
        text: out,
        selection,
    })
}

/// Cả vùng chọn đang có dấu này.
pub fn is_on(text: &str, selection: &Range<usize>, mark: Mark) -> bool {
    let pieces = pieces(text, selection);
    !pieces.is_empty() && pieces.iter().all(|p| p.layer(mark).is_some())
}

/// Có chữ để định dạng.
pub fn any(text: &str, selection: &Range<usize>) -> bool {
    !pieces(text, selection).is_empty()
}

impl Piece {
    fn layer(&self, mark: Mark) -> Option<(&'static str, usize, usize)> {
        self.around.iter().find(|(m, ..)| mark.has(m)).copied()
    }

    /// Trong code và công thức thì dấu markdown là chữ thường, nên phải đặt dấu ở ngoài.
    fn outside_code(&self) -> Range<usize> {
        let code = self
            .around
            .iter()
            .filter(|(mark, ..)| matches!(*mark, "`" | "$"));
        code.fold(self.range.clone(), |r, (mark, open, close)| {
            r.start.min(*open)..r.end.max(close + mark.len())
        })
    }

    /// Dấu cùng loại nằm bên trong: gỡ đi để cả đoạn chỉ còn một cặp.
    fn inner(&self, text: &str, mark: &'static str) -> Vec<(Range<usize>, &'static str)> {
        let inside = &text[self.range.clone()];
        let found = places(inside, mark);
        if !matches!(mark, "**" | "~~") || found.len() % 2 == 1 || inside.contains(['`', '$']) {
            return Vec::new();
        }
        let at = |i: usize| self.range.start + i..self.range.start + i + mark.len();
        found.into_iter().map(|i| (at(i), "")).collect()
    }
}

fn pieces(text: &str, selection: &Range<usize>) -> Vec<Piece> {
    let mut out = Vec::new();
    let (mut fence, mut next): (Option<&str>, _) = (None, 0);
    for line in text.split('\n') {
        let start = next;
        let end = start + line.len();
        next = end + 1;
        if start >= selection.end {
            break;
        }
        let open = fence.is_some();
        fence = after_line(fence, line);
        if open || fence.is_some() || end <= selection.start {
            continue;
        }
        let words = body(line);
        let from = selection.start.max(end - words.len());
        let to = selection.end.min(end);
        if from >= to || words.starts_with("[!") {
            continue;
        }
        let Some(range) = fit(text, start..end, from..to) else {
            continue;
        };
        // Chọn cả hàng của bảng: dấu ôm qua `|` thì hỏng bảng
        if line.trim_start().starts_with('|') && text[range.clone()].contains('|') {
            continue;
        }
        let around = around(text, &range);
        out.push(Piece { range, around });
    }
    out
}

/// Dấu bị ẩn nên vùng chọn hay lấy lẻ một nửa cặp dấu, hay một phần liên kết: bớt hoặc nới cho trọn.
fn fit(text: &str, line: Range<usize>, mut at: Range<usize>) -> Option<Range<usize>> {
    for link in links(&text[line.clone()]) {
        let link = line.start + link.start..line.start + link.end;
        let label = link.start + 1..link.start + text[link.clone()].find("](").unwrap_or(1);
        let apart = at.end <= link.start || at.start >= link.end;
        let within = at.start >= label.start && at.end <= label.end;
        if !apart && !within {
            at = at.start.min(link.start)..at.end.max(link.end);
        }
    }
    loop {
        let words = &text[at.clone()];
        let left = words.len() - words.trim_start().len();
        at = at.start + left..at.start + left + words.trim().len();
        let words = &text[at.clone()];
        let lone = PAIRS.iter().find(|m| {
            m.len() == 2
                && places(words, m).len() == 1
                && (words.starts_with(**m) || words.ends_with(**m))
        });
        match lone {
            Some(mark) if words.starts_with(mark) => at.start += mark.len(),
            Some(mark) => at.end -= mark.len(),
            None => break,
        }
    }
    for mark in ["**", "~~", "`"] {
        if places(&text[at.clone()], mark).len() % 2 == 0 {
            continue;
        }
        let before = places(&text[line.start..at.start], mark);
        if before.len() % 2 == 1 {
            at.start = line.start + before[before.len() - 1];
        } else if let Some(after) = places(&text[at.end..line.end], mark).first() {
            at.end += after + mark.len();
        }
    }
    // Chỉ toàn dấu thì không có chữ nào để định dạng
    let words = |c: char| !c.is_whitespace() && !"*_~=`$".contains(c);
    text[at.clone()].contains(words).then_some(at)
}

/// Các cặp dấu sát ngoài rồi sát trong `piece`.
fn around(text: &str, piece: &Range<usize>) -> Vec<(&'static str, usize, usize)> {
    let mut out = Vec::new();
    let mut at = piece.clone();
    // `a_b_c` là một tên, không phải chữ nghiêng
    let marks = |mark: &str, open: usize, close: usize| {
        let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let after = &text[close + mark.len()..];
        let name = word(text[..open].chars().next_back()) || word(after.chars().next());
        !escaped(text, open) && !(mark.starts_with('_') && name)
    };
    let outside = |at: &Range<usize>| {
        PAIRS.into_iter().find(|m| {
            text[..at.start].ends_with(m)
                && text[at.end..].starts_with(m)
                && marks(m, at.start - m.len(), at.end)
        })
    };
    while let Some(mark) = outside(&at) {
        out.push((mark, at.start - mark.len(), at.end));
        at = at.start - mark.len()..at.end + mark.len();
    }
    at = piece.clone();
    let inside = |at: &Range<usize>| {
        let words = &text[at.clone()];
        PAIRS.into_iter().find(|m| {
            let middle = words.strip_prefix(m).and_then(|w| w.strip_suffix(m));
            middle.is_some_and(|w| !w.is_empty() && places(w, m).is_empty())
                && marks(m, at.start, at.end - m.len())
        })
    };
    while let Some(mark) = inside(&at) {
        out.push((mark, at.start, at.end - mark.len()));
        at = at.start + mark.len()..at.end - mark.len();
    }
    out
}

/// Chỗ của từng dấu `mark`, bỏ qua dấu có `\` đứng trước.
fn places(text: &str, mark: &str) -> Vec<usize> {
    let found = text.match_indices(mark).map(|(at, _)| at);
    found.filter(|at| !escaped(text, *at)).collect()
}

fn escaped(text: &str, at: usize) -> bool {
    let before = &text[..at];
    (before.len() - before.trim_end_matches('\\').len()) % 2 == 1
}

/// Các liên kết `[nhãn](địa chỉ)` của một dòng.
fn links(line: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(middle) = line[from..].find("](").map(|i| from + i) {
        let Some(end) = line[middle..].find(')').map(|i| middle + i + 1) else {
            break;
        };
        let start = places(&line[from..middle], "[").last().map(|i| from + i);
        out.extend(start.map(|start| start..end));
        from = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `‹` và `›` là hai đầu vùng chọn.
    fn press(marked: &str, mark: Mark) -> String {
        let start = marked.find('‹').unwrap();
        let text = marked.replacen('‹', "", 1);
        let end = text.find('›').unwrap();
        let mut text = text.replacen('›', "", 1);
        let Some(new) = toggle(&text, start..end, mark) else {
            return "không".into();
        };
        text.replace_range(new.range, &new.text);
        text.insert(new.selection.end, '›');
        text.insert(new.selection.start, '‹');
        text
    }

    #[test]
    fn pressing_twice_comes_back() {
        for (before, mark, after) in [
            ("một ‹hai› ba", Mark::Bold, "một **‹hai›** ba"),
            ("một ‹hai› ba", Mark::Italic, "một *‹hai›* ba"),
            ("một ‹hai› ba", Mark::Strike, "một ~~‹hai›~~ ba"),
            ("một ‹hai› ba", Mark::Code, "một `‹hai›` ba"),
            ("một ‹x^2› ba", Mark::Math, "một $‹x^2›$ ba"),
            // Nghiêng trong đậm và ngược lại
            ("**‹hai›**", Mark::Italic, "***‹hai›***"),
            ("*‹hai›*", Mark::Bold, "***‹hai›***"),
            ("~~**‹hai›**~~", Mark::Italic, "~~***‹hai›***~~"),
            // Trong code thì dấu là chữ thường
            ("gọi `‹f(x)›` nhé", Mark::Bold, "gọi **`‹f(x)›`** nhé"),
            ("gọi $‹x›$ nhé", Mark::Bold, "gọi **$‹x›$** nhé"),
            // Nhiều dòng: mỗi dòng một cặp, dấu đầu dòng ở ngoài
            (
                "- ‹một\n- [ ] hai\n\n> ba›",
                Mark::Bold,
                "- **‹một**\n- [ ] **hai**\n\n> **ba›**",
            ),
            ("## ‹Tiêu đề›", Mark::Italic, "## *‹Tiêu đề›*"),
            ("| a | ‹b› |", Mark::Bold, "| a | **‹b›** |"),
            ("tên a_‹b›_c", Mark::Italic, "tên a_*‹b›*_c"),
        ] {
            assert_eq!(press(before, mark), after, "{before:?}");
            assert_eq!(press(after, mark), before, "{after:?}");
        }
    }

    #[test]
    fn a_loose_selection_still_gives_whole_marks() {
        for (before, mark, after) in [
            ("một‹ hai  ›ba", Mark::Bold, "một **‹hai›**  ba"),
            // Dấu bị ẩn: vùng chọn lấy lẻ một nửa cặp dấu
            ("**‹hai**› ba", Mark::Bold, "‹hai› ba"),
            ("‹**hai›** ba", Mark::Bold, "‹hai› ba"),
            ("‹**hai**› ba", Mark::Bold, "‹hai› ba"),
            ("__‹hai›__ ba", Mark::Bold, "‹hai› ba"),
            // Một phần đã đậm: cả đoạn thành đậm, chỉ còn một cặp dấu
            ("‹một **hai** ba›", Mark::Bold, "**‹một hai ba›**"),
            // Chọn nửa chừng một cụm hay một liên kết thì nới cho trọn
            ("‹một **ha›i** ba", Mark::Italic, "*‹một **hai**›* ba"),
            ("một **h‹ai** ba›", Mark::Strike, "một ~~‹**hai** ba›~~"),
            (
                "‹xem [bảng› A](http://a.b) nhé",
                Mark::Bold,
                "**‹xem [bảng A](http://a.b)›** nhé",
            ),
            (
                "xem [‹bảng› A](http://a.b)",
                Mark::Bold,
                "xem [**‹bảng›** A](http://a.b)",
            ),
            (r"2 \*‹a›\* 3", Mark::Italic, r"2 \**‹a›*\* 3"),
        ] {
            assert_eq!(press(before, mark), after, "{before:?}");
        }
    }

    #[test]
    fn some_places_take_no_marks() {
        for text in [
            "một ‹  › ba",
            "```\n‹mã›\n```",
            "$$\n‹x›\n$$",
            "‹| a | b |›",
            "> ‹[!ai] Từ AI›",
            "‹- ›một",
            "a **‹**›",
        ] {
            assert_eq!(press(text, Mark::Bold), "không", "{text:?}");
        }
    }

    /// Bỏ hết các dấu thì chữ còn nguyên, với mọi vùng chọn và mọi nút.
    #[test]
    fn words_are_never_touched() {
        let parts = [
            "một", "hai ", " ", "ế", "**", "*", "~~", "`", "$", "_", "\n", "- ", "> ", "[a](b)",
            "|", "\\", "#",
        ];
        let mut seed = 7u64;
        let mut random = |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let bare = |text: &str| text.replace(['*', '~', '`', '$', '_'], "");
        for _ in 0..200_000 {
            let text: String = (0..random(9) + 1)
                .map(|_| parts[random(parts.len())])
                .collect();
            let cuts: Vec<_> = (0..=text.len())
                .filter(|i| text.is_char_boundary(*i))
                .collect();
            let (a, b) = (cuts[random(cuts.len())], cuts[random(cuts.len())]);
            let marks = [
                Mark::Bold,
                Mark::Italic,
                Mark::Strike,
                Mark::Code,
                Mark::Math,
            ];
            let mark = marks[random(5)];
            let Some(new) = toggle(&text, a.min(b)..a.max(b), mark) else {
                continue;
            };
            let mut now = text.clone();
            now.replace_range(new.range, &new.text);
            assert_eq!(bare(&now), bare(&text), "{text:?} {a} {b} {mark:?}");
            assert!(
                now.is_char_boundary(new.selection.start)
                    && now.is_char_boundary(new.selection.end)
            );
            assert!(
                new.selection.start < new.selection.end,
                "{text:?} {a} {b} {mark:?} {now:?}"
            );
        }
    }
}
