//! Bật tắt đậm, nghiêng, gạch ngang, code và công thức cho chữ đang chọn (NOTE-02).
//!
//! Chỉ thêm bớt dấu markdown, không bao giờ đổi chữ nằm giữa các dấu. Đâu là dấu thì theo đúng cách trình soạn đọc
//! ([`line_marks`]): dấu nào nó đang ẩn thì mới là dấu, còn `2 ** 3 ** 4` là chữ.

use super::edits::{after_line, body, front_matter};
use crate::actions::TextMark as Mark;
use std::ops::Range;
use zorite_editor::line_marks;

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

    /// Bên trong là chữ thường, markdown không được đọc.
    fn is_raw(self) -> bool {
        matches!(self, Self::Code | Self::Math)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Mark(Mark),
    Link,
    /// `==tô==`, `<u>`: không bật tắt ở đây, nhưng cũng không được cắt đôi.
    Other,
}

/// Một cặp dấu trên dòng.
struct Pair {
    kind: Kind,
    open: Range<usize>,
    close: Range<usize>,
}

impl Pair {
    fn outer(&self) -> Range<usize> {
        self.open.start..self.close.end
    }

    fn inner(&self) -> Range<usize> {
        self.open.end..self.close.start
    }

    fn is_raw(&self) -> bool {
        matches!(self.kind, Kind::Mark(mark) if mark.is_raw())
    }
}

/// Chữ đang chọn trên một dòng.
struct Piece {
    line: Range<usize>,
    range: Range<usize>,
    pairs: Vec<Pair>,
}

#[derive(Debug, PartialEq)]
pub struct Toggled {
    pub range: Range<usize>,
    pub text: String,
    /// Vùng chọn sau khi thay, để bấm lần nữa thì về như cũ.
    pub selection: Range<usize>,
}

type Edits = Vec<(Range<usize>, &'static str)>;

/// `None`: vùng chọn không có chữ nào mang được dấu, như trong khối code.
pub fn toggle(text: &str, selection: Range<usize>, mark: Mark) -> Option<Toggled> {
    let pieces = pieces(text, &selection);
    let on = all_on(&pieces, text, mark);
    let mut edits: Edits = Vec::new();
    for piece in &pieces {
        match piece.within(mark) {
            Some(pair) if on => edits.extend(piece.take_off(text, pair, mark)),
            None if !on => edits.extend(piece.put_on(text, mark)),
            _ => {}
        }
    }
    let range = edits.first()?.0.start..edits.last()?.0.end;
    let chosen = pieces.first()?.range.start..pieces.last()?.range.end;
    Some(Toggled {
        text: apply(text, range.clone(), &edits),
        range,
        selection: moved(&edits, chosen),
    })
}

fn all_on(pieces: &[Piece], text: &str, mark: Mark) -> bool {
    let mut any = false;
    for piece in pieces {
        if piece.within(mark).is_some() {
            any = true;
        } else if !piece.put_on(text, mark).is_empty() {
            return false;
        }
    }
    any
}

/// `text[range]` sau khi sửa. `edits` xếp theo thứ tự và không chồng nhau.
fn apply(text: &str, range: Range<usize>, edits: &Edits) -> String {
    let (mut out, mut at) = (String::new(), range.start);
    for (range, with) in edits {
        out.push_str(&text[at..range.start]);
        out.push_str(with);
        at = range.end;
    }
    out + &text[at..range.end]
}

/// Đoạn chọn sau khi sửa: dấu vừa thêm ở sát ngoài thì vẫn ở ngoài.
fn moved(edits: &Edits, chosen: Range<usize>) -> Range<usize> {
    let after = |at: usize, first: bool| {
        let before = edits.iter().filter(|(range, _)| {
            range.end < at || range.end == at && (first || range.start < range.end)
        });
        before.fold(at, |at, (range, with)| at + with.len() - range.len())
    };
    after(chosen.start, true)..after(chosen.end, false)
}

/// Các kiểu mà cả vùng chọn đang có. `None`: không có chữ nào để định dạng.
pub fn active(text: &str, selection: &Range<usize>) -> Option<Vec<Mark>> {
    let pieces = pieces(text, selection);
    let mut marks = vec![
        Mark::Bold,
        Mark::Italic,
        Mark::Strike,
        Mark::Code,
        Mark::Math,
    ];
    marks.retain(|mark| all_on(&pieces, text, *mark));
    (!pieces.is_empty()).then_some(marks)
}

/// Chỗ đặt liên kết cho vùng chọn.
#[derive(Debug, PartialEq)]
pub enum LinkSpot {
    /// Bọc đoạn này.
    Words(Range<usize>),
    /// Đã là liên kết: con trỏ tới cuối địa chỉ để sửa.
    Address(usize),
}

pub fn for_link(text: &str, selection: &Range<usize>) -> Option<LinkSpot> {
    let mut pieces = pieces(text, selection);
    let piece = pieces.pop().filter(|_| pieces.is_empty())?;
    let mut links =
        (piece.pairs.iter()).filter(|p| p.kind == Kind::Link && covers(&piece.range, &p.outer()));
    match (links.next(), links.next()) {
        (Some(link), None) if link.outer() == piece.range => {
            Some(LinkSpot::Address(link.close.end - 1))
        }
        (None, _) => Some(LinkSpot::Words(piece.outside_raw())),
        _ => None,
    }
}

impl Piece {
    /// Các cặp ôm lấy đoạn chọn, trong cùng đứng trước.
    fn around(&self) -> impl Iterator<Item = &Pair> {
        let mut all: Vec<_> = (self.pairs.iter())
            .filter(|p| covers(&p.inner(), &self.range))
            .collect();
        all.sort_by_key(|p| p.outer().len());
        all.into_iter()
    }

    fn within(&self, mark: Mark) -> Option<&Pair> {
        self.around().find(|p| p.kind == Kind::Mark(mark))
    }

    /// Trong code và công thức thì dấu markdown là chữ thường, nên phải đặt dấu ở ngoài.
    fn outside_raw(&self) -> Range<usize> {
        let raw = self.around().filter(|p| p.is_raw());
        raw.fold(self.range.clone(), |r, p| union(&r, &p.outer()))
    }

    fn take_off(&self, text: &str, pair: &Pair, mark: Mark) -> Edits {
        let (mut inner, with) = (pair.inner(), mark.text());
        // `~~**…**~~`: cặp ôm sát ngay bên trong thì coi như nằm ngoài, kiểu này chui vào trong nó để cắt
        let tight = |inner: &Range<usize>| self.around().find(|p| p.outer() == *inner);
        while let Some(next) = tight(&inner).filter(|p| !p.is_raw()) {
            inner = next.inner();
        }
        // Cặp nằm giữa thì đi cùng đoạn chọn, để dấu mới không cắt ngang nó
        let between = (self.around()).filter(|p| covers(&inner, &p.outer()));
        let off = between.fold(self.range.clone(), |r, p| union(&r, &p.outer()));
        let left = text[inner.start..off.start].trim_end();
        let right = text[off.end..inner.end].trim_start();
        // Nửa đoạn code hay nửa công thức thì vô nghĩa: bỏ cả cặp
        if mark.is_raw() || left.is_empty() && right.is_empty() {
            let edits = vec![(pair.open.clone(), ""), (pair.close.clone(), "")];
            return self.checked(text, edits, mark, false);
        }
        // Phần còn lại hai bên vẫn giữ kiểu cũ. Dấu `_` không cắt được giữa một từ nên đổi luôn thành `*`
        let mut edits: Edits = vec![(pair.open.clone(), "")];
        if !left.is_empty() {
            let end = inner.start + left.len();
            edits.extend([(inner.start..inner.start, with), (end..end, with)]);
        }
        if !right.is_empty() {
            let start = inner.end - right.len();
            edits.extend([(start..start, with), (inner.end..inner.end, with)]);
        }
        edits.push((pair.close.clone(), ""));
        self.checked(text, edits, mark, false)
    }

    /// Rỗng: kiểu này không đặt được ở đây.
    fn put_on(&self, text: &str, mark: Mark) -> Edits {
        let place = self.outside_raw();
        let with = mark.text();
        // Sát một cặp cùng loại thì nối vào nó: `*một**hai*` không phải hai cụm nghiêng
        let same = |p: &&Pair| p.kind == Kind::Mark(mark);
        let before = (self.pairs.iter()).find(|p| same(p) && p.outer().end == place.start);
        let after = (self.pairs.iter()).find(|p| same(p) && p.outer().start == place.end);
        let mut edits: Edits = match before {
            Some(p) => vec![(p.open.clone(), with), (p.close.clone(), "")],
            None => vec![(place.start..place.start, with)],
        };
        // Dấu cùng loại nằm bên trong: gỡ đi để cả đoạn chỉ còn một cặp
        for pair in &self.pairs {
            if pair.kind == Kind::Mark(mark) && covers(&place, &pair.outer()) {
                edits.extend([(pair.open.clone(), ""), (pair.close.clone(), "")]);
            }
        }
        match after {
            Some(p) => edits.extend([(p.open.clone(), ""), (p.close.clone(), with)]),
            None => edits.push((place.end..place.end, with)),
        }
        // Công thức trong code, địa chỉ của liên kết thành chữ, hay `$` trong công thức, thì không ai muốn
        let link = |p: &Pair| p.kind == Kind::Link && covers(&place, &p.outer());
        let signs = |text: &str| text.matches('$').count();
        let known: usize = edits.iter().map(|(r, _)| signs(&text[r.clone()])).sum();
        if mark.is_raw() && (place != self.range || self.pairs.iter().any(link))
            || mark == Mark::Math && signs(&text[place.clone()]) > known
        {
            return Vec::new();
        }
        edits.sort_by_key(|(range, _)| (range.start, range.end));
        self.checked(text, edits, mark, true)
    }

    /// Dòng có sẵn dấu lẻ thì dấu mới có thể ghép nhầm với nó: thử trước, không đúng ý thì bỏ.
    fn checked(&self, text: &str, edits: Edits, mark: Mark, on: bool) -> Edits {
        let line = apply(text, self.line.clone(), &edits);
        let chosen = moved(&edits, self.range.clone());
        let chosen = chosen.start - self.line.start..chosen.end - self.line.start;
        let after = pairs(&line, 0);
        let chosen = if on {
            Some(chosen)
        } else {
            fit(&line, &after, chosen)
        };
        let Some(chosen) = chosen else {
            return Vec::new();
        };
        let is_on = |p: &Pair| p.kind == Kind::Mark(mark) && covers(&p.inner(), &chosen);
        // Chữ nhìn thấy phải như cũ. Trong code và công thức thì dấu là chữ, nên ở đó khác đi là đúng
        let same = mark.is_raw() || {
            let old = &text[self.line.clone()];
            shown(&line, &after) == shown(old, &pairs(old, 0))
        };
        if after.iter().any(is_on) == on && same {
            edits
        } else {
            Vec::new()
        }
    }
}

fn covers(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

fn union(a: &Range<usize>, b: &Range<usize>) -> Range<usize> {
    a.start.min(b.start)..a.end.max(b.end)
}

fn pieces(text: &str, selection: &Range<usize>) -> Vec<Piece> {
    let mut out = Vec::new();
    let declared = front_matter(text);
    // Khối code đang mở, và nó nằm trong mấy lớp `>`
    let (mut fence, mut level, mut next): (Option<&str>, _, _) = (None, 0, 0);
    for line in text.split('\n') {
        let start = next;
        let end = start + line.len();
        next = end + 1;
        if start >= selection.end {
            break;
        }
        if start < declared {
            continue;
        }
        let (depth, inside) = unquoted(line);
        if fence.is_some() && depth < level {
            fence = None;
        }
        let open = fence.is_some();
        fence = after_line(fence, if open && level == 0 { line } else { inside });
        if !open {
            level = depth;
        }
        if open || fence.is_some() || end <= selection.start || is_comment(line) {
            continue;
        }
        let words = after_footnote(body(line));
        let from = selection.start.max(end - words.len());
        let to = selection.end.min(end);
        if from >= to || words.starts_with("[!") {
            continue;
        }
        let pairs = pairs(line, start);
        let Some(range) = fit(text, &pairs, from..to) else {
            continue;
        };
        // Chọn cả hàng của bảng: dấu ôm qua `|` thì hỏng bảng
        if line.trim_start().starts_with('|') && text[range.clone()].contains('|') {
            continue;
        }
        // Dòng chỉ có một ảnh
        let image = |p: &Pair| p.outer() == range && text[p.open.clone()].starts_with('!');
        if !pairs.iter().any(image) {
            out.push(Piece {
                line: start..end,
                range,
                pairs,
            });
        }
    }
    out
}

/// Chữ còn thấy khi dấu đã ẩn.
fn shown(line: &str, pairs: &[Pair]) -> String {
    let mut marks: Vec<_> = (pairs.iter())
        .flat_map(|p| [p.open.clone(), p.close.clone()])
        .map(|mark| (mark, ""))
        .collect();
    marks.sort_by_key(|(mark, _)| mark.start);
    apply(line, 0..line.len(), &marks)
}

/// Các cặp dấu của một dòng bắt đầu ở `start`.
fn pairs(line: &str, start: usize) -> Vec<Pair> {
    let at = |r: Range<usize>| start + r.start..start + r.end;
    let mut pairs: Vec<Pair> = (line_marks(line).into_iter())
        .map(|(open, close)| Pair {
            kind: kind(&line[open.clone()]),
            open: at(open),
            close: at(close),
        })
        .collect();
    pairs.sort_by_key(|p| p.open.start);
    pairs
}

fn kind(open: &str) -> Kind {
    match open {
        "**" | "__" => Kind::Mark(Mark::Bold),
        "*" | "_" => Kind::Mark(Mark::Italic),
        "~~" => Kind::Mark(Mark::Strike),
        _ if open.starts_with('`') => Kind::Mark(Mark::Code),
        _ if open.starts_with('$') => Kind::Mark(Mark::Math),
        _ if open.ends_with('[') => Kind::Link,
        _ => Kind::Other,
    }
}

/// Dấu bị ẩn nên vùng chọn hay lấy lẻ một nửa cặp dấu, hay một phần liên kết: bớt hoặc nới cho trọn.
fn fit(text: &str, pairs: &[Pair], mut at: Range<usize>) -> Option<Range<usize>> {
    for _ in 0..=pairs.len() * 2 {
        let chosen = &text[at.clone()];
        at.start += chosen.len() - chosen.trim_start().len();
        at.end = at.start + chosen.trim().len();
        // Chỉ toàn dấu thì không có chữ nào để định dạng, như ở đường kẻ `---` và hàng `|---|` của bảng
        let word = |c: char| !c.is_whitespace() && !"*_~=`$-|:".contains(c);
        if !text[at.clone()].contains(word) {
            return None;
        }
        let Some(cut) = pairs.iter().find_map(|pair| whole(&at, pair)) else {
            break;
        };
        at = cut;
    }
    // Chọn cả cặp dấu cũng là chọn chữ bên trong
    while let Some(pair) = (pairs.iter()).find(|p| p.outer() == at && p.kind != Kind::Link) {
        at = pair.inner();
    }
    Some(at)
}

/// `at` sau khi sửa cho khỏi cắt ngang `pair`. `None`: không cắt.
fn whole(at: &Range<usize>, pair: &Pair) -> Option<Range<usize>> {
    let (outer, inner) = (pair.outer(), pair.inner());
    let apart = at.end <= outer.start || at.start >= outer.end;
    if apart || covers(at, &outer) || pair.kind != Kind::Link && covers(&inner, at) {
        return None;
    }
    Some(if pair.kind == Kind::Link {
        // Trong nhãn thì dấu hiện ra thành chữ, nên cả liên kết cùng mang dấu
        union(at, &outer)
    } else if covers(&outer, at) {
        let start = at.start.max(inner.start);
        start..at.end.min(inner.end).max(start)
    } else if at.start < outer.start {
        let only_mark = at.end <= inner.start;
        at.start..if only_mark { outer.start } else { outer.end }
    } else {
        let only_mark = at.start >= inner.end;
        (if only_mark { outer.end } else { outer.start })..at.end
    })
}

/// Số dấu `>` ở đầu dòng, và phần sau chúng.
fn unquoted(line: &str) -> (usize, &str) {
    let (mut depth, mut rest) = (0, line);
    while let Some(inside) = rest.trim_start().strip_prefix('>') {
        (depth, rest) = (depth + 1, inside);
    }
    (depth, rest)
}

/// Dòng chỉ có `<!-- … -->`, như dòng ẩn ghi kiểu của bảng.
fn is_comment(line: &str) -> bool {
    let line = line.trim();
    line.starts_with("<!--") && line.ends_with("-->")
}

/// Phần chữ của dòng `[^1]: chú thích`.
fn after_footnote(line: &str) -> &str {
    let words = line.strip_prefix("[^").and_then(|l| l.split_once("]:"));
    words.map_or(line, |(_, words)| words)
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
                "xem **‹[bảng A](http://a.b)›**",
            ),
            ("một ‹*hai› ba* bốn", Mark::Bold, "một ***‹hai›** ba* bốn"),
            ("‹một *hai› ba* bốn", Mark::Bold, "**‹một *hai ba*›** bốn"),
            ("‹một $a›+b$ hai", Mark::Bold, "**‹một $a+b$›** hai"),
            (
                "‹một ==hai› ba== bốn",
                Mark::Bold,
                "**‹một ==hai ba==›** bốn",
            ),
            ("một _hai ‹ba_ bốn›", Mark::Bold, "một **‹_hai ba_ bốn›**"),
            ("‹một *hai* ba›", Mark::Italic, "*‹một hai ba›*"),
            ("‹gọi `f` nhé›", Mark::Code, "`‹gọi f nhé›`"),
            // Không phải dấu mà là chữ
            ("‹2 ** 3 ** 4›", Mark::Bold, "**‹2 ** 3 ** 4›**"),
            ("‹a_b_c›", Mark::Italic, "*‹a_b_c›*"),
            (r"2 \*‹a›\* 3", Mark::Italic, r"2 \**‹a›*\* 3"),
        ] {
            assert_eq!(press(before, mark), after, "{before:?}");
        }
    }

    #[test]
    fn a_word_leaves_the_mark_around_it() {
        for (before, mark, after) in [
            ("**một ‹hai› ba**", Mark::Bold, "**một** ‹hai› **ba**"),
            ("**‹một› hai**", Mark::Bold, "‹một› **hai**"),
            ("**một ‹hai›**", Mark::Bold, "**một** ‹hai›"),
            ("**a‹b›c**", Mark::Bold, "**a**‹b›**c**"),
            ("_a‹b›c_", Mark::Italic, "*a*‹b›*c*"),
            ("***một ‹hai› ba***", Mark::Italic, "***một* ‹hai› *ba***"),
            ("***một ‹hai› ba***", Mark::Bold, "***một** ‹hai› **ba***"),
            ("~~**‹một› hai**~~", Mark::Strike, "**‹một› ~~hai~~**"),
            // Cặp ở giữa không bị cắt ngang
            (
                "**một *hai ‹ba›* bốn**",
                Mark::Bold,
                "**một** *hai ‹ba›* **bốn**",
            ),
            ("**một `‹f›` ba**", Mark::Bold, "**một** `‹f›` **ba**"),
            // Code và công thức thì cả đoạn
            ("gọi `f(‹x›)` nhé", Mark::Code, "gọi f(‹x›) nhé"),
            ("$a+‹b›$", Mark::Math, "a+‹b›"),
        ] {
            assert_eq!(press(before, mark), after, "{before:?}");
        }
    }

    #[test]
    fn words_side_by_side_share_one_mark() {
        for (before, mark, after) in [
            ("*một*‹hai›", Mark::Italic, "*một‹hai›*"),
            ("‹một›**hai**", Mark::Bold, "**‹một›hai**"),
            ("**a**‹b›**c**", Mark::Bold, "**a‹b›c**"),
            ("`a`‹b›", Mark::Code, "`a‹b›`"),
            ("**một** ‹hai›", Mark::Bold, "**một** **‹hai›**"),
        ] {
            assert_eq!(press(before, mark), after, "{before:?}");
        }
        // Trong ngoặc, trong nháy, và địa chỉ web
        for (before, mark, after) in [
            (
                "**Kỳ vọng (‹expectation›)**",
                Mark::Italic,
                "**Kỳ vọng (*‹expectation›*)**",
            ),
            ("*một “‹hai›”*", Mark::Bold, "*một “**‹hai›**”*"),
            ("‹xem https://a.b/c›", Mark::Bold, "**‹xem https://a.b/c›**"),
        ] {
            assert_eq!(press(before, mark), after, "{before:?}");
            assert_eq!(press(after, mark), before, "{after:?}");
        }
    }

    #[test]
    fn structure_is_not_words() {
        for line in [
            "---",
            "***",
            "---|---",
            "| a | b |",
            "|:--|--:|",
            "<!-- table:striped -->",
            "![](a.png)",
            "> ```",
        ] {
            let text = format!("‹một\n\n{line}\n\n> hai›");
            let want = format!("**‹một**\n\n{line}\n\n> **hai›**");
            assert_eq!(press(&text, Mark::Bold), want);
        }
        for (before, after) in [
            (
                "‹---\ntitle: x\n---\n\nhai›",
                "---\ntitle: x\n---\n\n**‹hai›**",
            ),
            (
                "‹một\n\n[^1]: chú thích›",
                "**‹một**\n\n[^1]: **chú thích›**",
            ),
            (
                "‹> ```\n> mã\n> ```\n> hai›",
                "> ```\n> mã\n> ```\n> **‹hai›**",
            ),
            ("‹> ```\n> mã\nhai›", "> ```\n> mã\n**‹hai›**"),
            ("‹```\n> mã\n```\nhai›", "```\n> mã\n```\n**‹hai›**"),
        ] {
            assert_eq!(press(before, Mark::Bold), after, "{before:?}");
        }
    }

    #[test]
    fn code_and_formulas_refuse_what_would_break_them() {
        for (text, mark) in [
            ("xem ‹[bảng](http://a.b)›", Mark::Code),
            ("xem [‹bảng›](http://a.b)", Mark::Math),
            ("‹a ` b›", Mark::Code),
            ("‹giá $5›", Mark::Math),
            ("`‹x›`", Mark::Math),
            ("$‹x›$", Mark::Code),
        ] {
            assert_eq!(press(text, mark), "không", "{text:?}");
        }
        // Sao trong code là chữ, kể cả khi đang bị đọc nhầm thành dấu đậm
        assert_eq!(press("‹x**2 + y**2›", Mark::Code), "`‹x**2 + y**2›`");
    }

    #[test]
    fn a_link_wraps_whole_words() {
        let spot = |marked: &str| {
            let start = marked.find('‹').unwrap();
            let text = marked.replacen('‹', "", 1);
            let end = text.find('›').unwrap();
            let text = text.replacen('›', "", 1);
            for_link(&text, &(start..end)).map(|spot| match spot {
                LinkSpot::Words(range) => text[range].to_owned(),
                LinkSpot::Address(at) => format!("{}|{}", &text[..at], &text[at..]),
            })
        };
        for (text, want) in [
            ("một ‹hai ›ba", Some("hai")),
            ("một **‹hai**› ba", Some("hai")),
            ("‹một **ha›i** ba", Some("một **hai**")),
            ("gọi `‹f›`", Some("`f`")),
            (
                "xem [bả‹ng›](http://a.b) nhé",
                Some("xem [bảng](http://a.b|) nhé"),
            ),
            ("‹xem [bảng](http://a.b)›", None),
            ("‹một\nhai›", None),
        ] {
            assert_eq!(spot(text).as_deref(), want, "{text:?}");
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
            "|", "\\", "#", "==", "$$",
        ];
        let mut seed = 7u64;
        let mut random = |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let bare = |text: &str| text.replace(['*', '~', '`', '$', '_'], "");
        let (mut tried, mut stuck) = (0, Vec::new());
        for _ in 0..60_000 {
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
            let was = active(&text, &(a.min(b)..a.max(b)));
            let Some(new) = toggle(&text, a.min(b)..a.max(b), mark) else {
                continue;
            };
            let mut now = text.clone();
            now.replace_range(new.range, &new.text);
            tried += 1;
            let has = |on: Option<Vec<Mark>>| on.is_some_and(|on| on.contains(&mark));
            if has(was) == has(active(&now, &new.selection)) {
                stuck.push(format!("{text:?} {a} {b} {mark:?} {now:?}"));
            }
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
        // Mỗi lần bấm phải thật sự đổi kiểu. Vài chuỗi ngẫu nhiên bị bỏ dấu thì đầu dòng thành khối trích
        assert!(
            tried > 15_000 && stuck.len() < 5,
            "{}/{tried} {:#?}",
            stuck.len(),
            &stuck[..stuck.len().min(25)]
        );
    }
}
