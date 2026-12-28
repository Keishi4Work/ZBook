//! Ghép từng từ của trang với vùng model bố cục tìm ra, rồi chỉnh lại bằng chữ: model chỉ nhìn ảnh nên không hiểu
//! "Hình 3.4:" hay "Tài liệu tham khảo".
//!
//! Ghép theo **từng từ**, vì PDFium đôi khi xếp ghi chú lề vào cùng dòng với thân bài.

use super::page::{Page, Rect, median, union};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::LazyLock;

/// Điểm tối thiểu để tin một vùng.
pub const MIN_SCORE: f32 = 0.3;

/// Lớp của PP-DocLayoutV4, đúng thứ tự trong file cấu hình của model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Label {
    Abstract,
    Algorithm,
    AsideText,
    Chart,
    Content,
    DisplayFormula,
    DocTitle,
    FigureTitle,
    Footer,
    FooterImage,
    Footnote,
    FormulaNumber,
    Header,
    HeaderImage,
    Image,
    InlineFormula,
    Number,
    ParagraphTitle,
    Reference,
    ReferenceContent,
    Seal,
    Table,
    Text,
    VerticalText,
    VisionFootnote,
}

impl Label {
    pub const ALL: [Self; 25] = [
        Self::Abstract,
        Self::Algorithm,
        Self::AsideText,
        Self::Chart,
        Self::Content,
        Self::DisplayFormula,
        Self::DocTitle,
        Self::FigureTitle,
        Self::Footer,
        Self::FooterImage,
        Self::Footnote,
        Self::FormulaNumber,
        Self::Header,
        Self::HeaderImage,
        Self::Image,
        Self::InlineFormula,
        Self::Number,
        Self::ParagraphTitle,
        Self::Reference,
        Self::ReferenceContent,
        Self::Seal,
        Self::Table,
        Self::Text,
        Self::VerticalText,
        Self::VisionFootnote,
    ];

    pub fn is_title(self) -> bool {
        matches!(self, Self::ParagraphTitle | Self::DocTitle)
    }

    pub fn is_body(self) -> bool {
        matches!(self, Self::Text | Self::Abstract)
    }

    fn kind(self) -> Kind {
        match self {
            Self::Text
            | Self::Abstract
            | Self::ParagraphTitle
            | Self::DocTitle
            | Self::VerticalText => Kind::Body,
            Self::FigureTitle => Kind::Caption,
            Self::Footnote | Self::VisionFootnote => Kind::Footnote,
            Self::AsideText => Kind::Margin,
            Self::Reference | Self::ReferenceContent => Kind::References,
            Self::Content => Kind::Contents,
            Self::Header | Self::Footer | Self::Number | Self::HeaderImage | Self::FooterImage => {
                Kind::Furniture
            }
            Self::Image | Self::Chart | Self::Seal => Kind::Figure,
            Self::Table => Kind::Table,
            Self::DisplayFormula | Self::FormulaNumber | Self::InlineFormula => Kind::Formula,
            Self::Algorithm => Kind::Code,
        }
    }
}

/// Loại nội dung của một khối chữ, quyết định có đọc hay không.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Body,
    /// Đầu trang, chân trang, số trang.
    Furniture,
    /// Chú thích hình và bảng.
    Caption,
    /// Chữ trong hình.
    Figure,
    Table,
    /// Công thức đứng riêng.
    Formula,
    Code,
    /// Chú thích cuối trang.
    Footnote,
    /// Ghi chú bên lề.
    Margin,
    References,
    /// Mục lục.
    Contents,
}

/// Một vùng model tìm thấy trên trang.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub label: Label,
    pub score: f32,
    pub rect: Rect,
    /// `before[j]`: vùng này được đọc trước vùng `j` với xác suất bao nhiêu, 0 đến 255.
    pub before: Vec<u8>,
}

/// Kết quả của model cho một trang, gồm cả vùng điểm thấp.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout(pub Vec<Found>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub label: Label,
    pub score: f32,
    pub rect: Rect,
    pub kind: Kind,
    /// Thứ tự đọc trong trang.
    pub rank: usize,
}

fn regions(layout: &Layout, min_score: f32) -> Vec<Region> {
    let keep: Vec<usize> = (0..layout.0.len())
        .filter(|&i| layout.0[i].score >= min_score && layout.0[i].label != Label::InlineFormula)
        .collect();
    // Vùng đứng trước nhiều vùng nhất thì đọc đầu tiên
    let lead = |i: usize| -> u32 {
        let before = &layout.0[i].before;
        let others = keep.iter().filter(|&&j| j != i);
        others
            .map(|&j| u32::from(before.get(j).copied().unwrap_or(0)))
            .sum()
    };
    let leads: Vec<u32> = keep.iter().map(|&i| lead(i)).collect();
    let mut order: Vec<usize> = (0..keep.len()).collect();
    order.sort_by_key(|&k| std::cmp::Reverse(leads[k]));
    let mut rank = vec![0; keep.len()];
    for (at, k) in order.into_iter().enumerate() {
        rank[k] = at;
    }
    keep.iter()
        .zip(rank)
        .map(|(&i, rank)| {
            let f = &layout.0[i];
            Region {
                label: f.label,
                score: f.score,
                rect: f.rect,
                kind: f.label.kind(),
                rank,
            }
        })
        .collect()
}

fn area(r: Rect) -> f32 {
    (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0)
}

fn iou(a: Rect, b: Rect) -> f32 {
    let both = area([
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]);
    both / (area(a) + area(b) - both + 1e-9)
}

/// Khoảng cách giữa hai vùng nằm chồng hoặc cạnh nhau; 1 khi chéo nhau.
fn gap(a: Rect, b: Rect) -> f32 {
    let dy = (b[1] - a[3]).max(a[1] - b[3]).max(0.0);
    let dx = (b[0] - a[2]).max(a[0] - b[2]).max(0.0);
    match () {
        () if dx <= 0.02 => dy,
        () if dy == 0.0 => dx,
        () => 1.0,
    }
}

fn region_of(word: Rect, all: &[Region]) -> Option<usize> {
    let (x, y) = ((word[0] + word[2]) / 2.0, (word[1] + word[3]) / 2.0);
    let holds = |r: &Region| {
        let [x0, y0, x1, y1] = r.rect;
        x0 - 0.004 <= x && x <= x1 + 0.004 && y0 - 0.003 <= y && y <= y1 + 0.003
    };
    let hit: Vec<usize> = (0..all.len()).filter(|&i| holds(&all[i])).collect();
    let best = |ix: &[usize], value: &dyn Fn(&Region) -> f32| {
        // Bằng điểm thì lấy vùng đứng trước
        ix.iter()
            .copied()
            .rev()
            .max_by(|&a, &b| value(&all[a]).total_cmp(&value(&all[b])))
    };
    // Chữ nằm trong hình hay bảng thì theo hình, bảng
    let boxed: Vec<usize> = hit
        .iter()
        .copied()
        .filter(|&i| {
            matches!(all[i].kind, Kind::Figure | Kind::Table | Kind::Code)
                && all[i].score >= 0.5
                && area(all[i].rect) < 0.5
        })
        .collect();
    if !boxed.is_empty() && !hit.iter().any(|&i| all[i].label == Label::FigureTitle) {
        return best(&boxed, &|r| r.score);
    }
    // Ảnh nền phủ trang thì bỏ qua
    let front: Vec<usize> = hit
        .iter()
        .copied()
        .filter(|&i| !(all[i].kind == Kind::Figure && area(all[i].rect) >= 0.5))
        .collect();
    let pool = if front.is_empty() { &hit } else { &front };
    best(pool, &|r| r.score - 0.3 * area(r.rect))
}

/// Các từ cùng loại nằm trong cùng một vùng, theo thứ tự trong trang.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: Kind,
    pub label: Label,
    /// Số thứ tự trong [`Page::tokens`].
    pub words: Vec<usize>,
}

fn pattern(p: &str) -> Regex {
    RegexBuilder::new(p)
        .case_insensitive(true)
        .build()
        .expect("mẫu cố định")
}

static CAPTION: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"^\W{0,2}t?\s?(hình|hình vẽ|ảnh|bảng|biểu đồ|sơ đồ|đồ thị|lược đồ|bản đồ|figure|fig|table|tab|chart|listing",
        r"|algorithm|exhibit|plate|box)\s*\.?\s*(\d+([.\-–]\d+)*|[A-Z]\.?\d+([.\-–]\d+)*|[IVX]+)\s*(?P<p>[.:)\-–—|]?)(?:\s|$)"
    ))
});
static CAPTION_VERB: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"^(minh h[oọ]ạ?|minh họa|cho (thấy|biết)|trình bày|mô tả|thể hiện|là|biểu diễn|so sánh kết|liệt kê|tóm tắt|ở",
        r"|trong|và|shows?|illustrates?|depicts?|presents?|summari[sz]es|lists|gives|is|are|and|in|of|compares|displays",
        r"|plots|contains|reports|provides|demonstrates)\b"
    ))
});
static REFERENCES: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"^\W*(\d+(\.\d+)*\.?|[IVX]+\.|chương \d+\.?|phụ lục \w+\.?)?\s*(tài liệu (tham khảo|trích dẫn)",
        r"|danh mục tài liệu( tham khảo)?|thư mục( tham khảo)?|sách tham khảo|references|bibliography|works cited",
        r"|literature cited)\s*:?$"
    ))
});
static NUMBERED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\W*\d+[.\]]"));
static DOT_LEADER: LazyLock<Regex> = LazyLock::new(|| pattern(r"(\.\s?){6,}\s*\d{0,4}\W*$"));

struct Group {
    region: usize,
    words: Vec<usize>,
    kind: Kind,
    text: String,
    size: f32,
    rect: Rect,
}

/// Danh mục tham khảo kéo qua nhiều trang, nên phải nhớ trạng thái từ trang trước.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Carry {
    pub in_references: bool,
}

/// Các khối của trang theo thứ tự đọc. `layout` là `None` khi chưa có model: mọi thứ ngoài đầu và chân trang đều là
/// thân bài.
pub fn blocks(
    page: &Page,
    layout: Option<&Layout>,
    furniture: &HashSet<usize>,
    carry: &mut Carry,
) -> Vec<Block> {
    let empty = Layout::default();
    let layout = layout.unwrap_or(&empty);
    let all = regions(layout, MIN_SCORE);
    let of: Vec<Option<usize>> = page
        .tokens
        .iter()
        .map(|w| region_of(w.rect, &all))
        .collect();
    let kinds = label(page, layout, &all, &of, furniture, carry);
    order(page, &all, &of, kinds)
}

fn label(
    page: &Page,
    layout: &Layout,
    all: &[Region],
    of: &[Option<usize>],
    furniture: &HashSet<usize>,
    carry: &mut Carry,
) -> Vec<Kind> {
    let mut kinds: Vec<Kind> = page
        .tokens
        .iter()
        .zip(of)
        .map(|(w, r)| match r {
            _ if furniture.contains(&w.line) => Kind::Furniture,
            Some(r) => all[*r].kind,
            None => Kind::Body,
        })
        .collect();
    let mut groups: Vec<Group> = Vec::new();
    for (region, found) in all.iter().enumerate() {
        let words: Vec<usize> = (0..of.len())
            .filter(|&i| of[i] == Some(region) && kinds[i] != Kind::Furniture)
            .collect();
        let tokens = || words.iter().map(|&i| &page.tokens[i]);
        let Some(rect) = tokens().map(|w| w.rect).reduce(union) else {
            continue;
        };
        groups.push(Group {
            region,
            kind: found.kind,
            text: tokens()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            size: median(tokens().map(|w| w.size)),
            rect,
            words,
        });
    }
    captions(&mut groups, layout, all);
    margins(&mut groups, all);
    references(&mut groups, all, carry);
    for g in &mut groups {
        if g.kind == Kind::Body && DOT_LEADER.is_match(&g.text) {
            g.kind = Kind::Contents;
        }
        for &i in &g.words {
            kinds[i] = g.kind;
        }
    }
    kinds
}

fn is_body(g: &Group, all: &[Region]) -> bool {
    g.kind == Kind::Body && all[g.region].label.is_body()
}

/// "Hình 3.4: …" mà model coi là thân bài. Câu "Hình 3.4 minh họa…" nằm sát hình thì không phải chú thích.
fn captions(groups: &mut [Group], layout: &Layout, all: &[Region]) {
    let body: Vec<Rect> = groups
        .iter()
        .filter(|g| is_body(g, all))
        .map(|g| g.rect)
        .collect();
    let left = body.iter().map(|r| r[0]).fold(f32::INFINITY, f32::min);
    let right = body.iter().map(|r| r[2]).fold(f32::NEG_INFINITY, f32::max);
    let pictures: Vec<Rect> = all
        .iter()
        .filter(|r| matches!(r.kind, Kind::Figure | Kind::Table | Kind::Code))
        .map(|r| r.rect)
        .collect();
    let mut beside = Vec::new();
    for g in groups.iter_mut().filter(|g| g.kind == Kind::Body) {
        let Some(m) = CAPTION.captures(&g.text) else {
            continue;
        };
        let mark = m.name("p").map_or("", |p| p.as_str());
        let rest = g.text[m.get_match().end()..].trim();
        if mark.is_empty() && CAPTION_VERB.is_match(rest) {
            continue;
        }
        let near = pictures.iter().any(|&p| gap(g.rect, p) < 0.06);
        let centered = g.rect[0] - left > 0.02 && right - g.rect[2] > 0.02;
        let also_caption = layout.0.iter().any(|f| {
            f.label == Label::FigureTitle
                && f.score >= 0.15
                && iou(f.rect, all[g.region].rect) > 0.7
        });
        let marked = matches!(mark, "." | ":" | "|") && (near || g.words.len() < 60);
        if also_caption || marked || near && centered || rest.is_empty() {
            g.kind = Kind::Caption;
            if rest.is_empty() {
                beside.push(g.rect);
            }
        }
    }
    // Nhãn "Fig. 8.6.2" nằm riêng, câu chú thích nằm bên phải
    for r in beside {
        for g in groups.iter_mut().filter(|g| g.kind == Kind::Body) {
            if (g.rect[1] - r[1]).abs() < 0.012 && g.rect[0] >= r[2] - 0.01 {
                g.kind = Kind::Caption;
            }
        }
    }
}

/// Cột hẹp chữ nhỏ nằm cạnh thân bài là ghi chú lề.
fn margins(groups: &mut [Group], all: &[Region]) {
    let width = |r: Rect| r[2] - r[0];
    let body: Vec<(usize, Rect)> = groups
        .iter()
        .filter(|g| is_body(g, all))
        .map(|g| (g.region, g.rect))
        .collect();
    let sizes = groups
        .iter()
        .filter(|g| is_body(g, all))
        .map(|g| (g.size, g.words.len()));
    let size = weighted_median(sizes.collect());
    let widest = body.iter().map(|b| width(b.1)).fold(0.0, f32::max);
    if size <= 0.0 {
        return;
    }
    for g in groups.iter_mut().filter(|g| g.kind == Kind::Body) {
        let w = width(g.rect);
        if all[g.region].label == Label::DocTitle
            || w >= 0.3
            || widest <= 1.6 * w
            || g.size >= size * 0.93
        {
            continue;
        }
        let beside = body.iter().any(|&(region, b)| {
            region != g.region
                && (b[0] >= g.rect[2] - 0.01 || b[2] <= g.rect[0] + 0.01)
                && width(b) > 1.6 * w
                && b[3].min(g.rect[3]) > b[1].max(g.rect[1])
        });
        if beside {
            g.kind = Kind::Margin;
        }
    }
}

fn weighted_median(mut v: Vec<(f32, usize)>) -> f32 {
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = v.iter().map(|x| x.1).sum::<usize>() as f32 / 2.0;
    let mut seen = 0;
    for (value, n) in v {
        seen += n;
        if seen as f32 >= half {
            return value;
        }
    }
    0.0
}

/// Sau "Tài liệu tham khảo" cho tới tiêu đề kế tiếp là danh mục, kể cả sang trang.
fn references(groups: &mut [Group], all: &[Region], carry: &mut Carry) {
    let mut down: Vec<usize> = (0..groups.len()).collect();
    down.sort_by(|&a, &b| groups[a].rect[1].total_cmp(&groups[b].rect[1]));
    for i in down {
        let g = &mut groups[i];
        if !matches!(g.kind, Kind::Body | Kind::References) {
            continue;
        }
        if REFERENCES.is_match(&g.text) {
            carry.in_references = true;
        } else if g.kind == Kind::Body
            && all[g.region].label.is_title()
            && !NUMBERED.is_match(&g.text)
        {
            carry.in_references = false;
        }
        if carry.in_references {
            g.kind = Kind::References;
        }
    }
}

fn order(page: &Page, all: &[Region], of: &[Option<usize>], kinds: Vec<Kind>) -> Vec<Block> {
    let usual = median(
        page.tokens
            .iter()
            .map(|w| if w.size > 0.0 { w.size } else { 1.0 }),
    );
    // Nửa hạng để chữ model bỏ quên chen vào sau vùng gần nhất phía trên
    type Place = (i64, i64, Kind);
    let mut found: Vec<(Place, Block)> = Vec::new();
    for (i, (w, mut kind)) in page.tokens.iter().zip(kinds).enumerate() {
        let (at, line, label) = match of[i] {
            Some(r) => (2 * all[r].rank as i64, -1, all[r].label),
            None => {
                if kind == Kind::Body && w.size < 0.92 * usual {
                    kind = small_neighbour(w.rect, all).unwrap_or(kind);
                }
                if all.is_empty() {
                    // Không có gì để chen vào: cả trang là một khối, tách đoạn lo phần còn lại
                    (0, -1, Label::Text)
                } else if kind == Kind::Body {
                    let above = all.iter().filter(|r| {
                        r.rect[1] <= w.rect[1]
                            && r.rect[0] - 0.02 <= w.rect[0]
                            && w.rect[0] <= r.rect[2] + 0.02
                    });
                    let last = above.max_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
                    let rank = last.map_or(-1, |r| r.rank as i64);
                    (2 * rank + 1, w.line as i64, Label::Text)
                } else {
                    (0, -1, Label::Text)
                }
            }
        };
        let place = (at, line, kind);
        match found.iter_mut().find(|(p, _)| *p == place) {
            Some((_, b)) => b.words.push(i),
            None => found.push((
                place,
                Block {
                    kind,
                    label,
                    words: vec![i],
                },
            )),
        }
    }
    found.sort_by_key(|((at, line, _), _)| (*at, *line));
    found
        .into_iter()
        .map(|((at, ..), mut b)| {
            // Trong một vùng của model chỉ có một cột
            if at % 2 == 0 && !all.is_empty() {
                straighten(page, &mut b.words);
            }
            b
        })
        .collect()
}

/// Vài file ghi dòng cuối của đoạn trước các dòng trên nó. Chỉ xếp lại khi có dòng nằm hẳn phía trên dòng đọc trước nó:
/// số mũ và chữ nhỏ lệch dòng thì giữ thứ tự của file.
fn straighten(page: &Page, words: &mut Vec<usize>) {
    let mut lines: Vec<(Rect, Vec<usize>)> = Vec::new();
    for &i in words.iter() {
        let w = &page.tokens[i];
        match lines.last_mut() {
            Some((rect, line)) if page.tokens[line[0]].line == w.line => {
                *rect = union(*rect, w.rect);
                line.push(i);
            }
            _ => lines.push((w.rect, vec![i])),
        }
    }
    let above = |a: Rect, b: Rect| a[3] <= b[1] + 0.2 * (b[3] - b[1]);
    if lines.windows(2).any(|w| above(w[1].0, w[0].0)) {
        lines.sort_by(|a, b| (a.0[1] + a.0[3]).total_cmp(&(b.0[1] + b.0[3])));
        *words = lines.into_iter().flat_map(|l| l.1).collect();
    }
}

/// Chữ nhỏ mà model bỏ quên, nằm sát chú thích hoặc bảng thì theo vùng đó.
fn small_neighbour(word: Rect, all: &[Region]) -> Option<Kind> {
    let x = (word[0] + word[2]) / 2.0;
    all.iter()
        .filter(|r| matches!(r.kind, Kind::Footnote | Kind::Caption | Kind::Table))
        .find(|r| {
            let away = (r.rect[1] - word[3]).max(word[1] - r.rect[3]).max(0.0);
            r.rect[0] - 0.03 <= x && x <= r.rect[2] + 0.03 && away < 0.018
        })
        .map(|r| r.kind)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::page::tests::page;
    use super::*;

    /// Vùng xếp theo thứ tự đọc.
    pub(crate) fn layout(found: &[(Label, Rect)]) -> Layout {
        Layout(
            found
                .iter()
                .enumerate()
                .map(|(i, &(label, rect))| Found {
                    label,
                    score: 0.9,
                    rect,
                    before: (0..found.len())
                        .map(|j| if j > i { 250 } else { 5 })
                        .collect(),
                })
                .collect(),
        )
    }

    fn read(page: &Page, layout: &Layout, carry: &mut Carry) -> Vec<(Kind, String)> {
        blocks(page, Some(layout), &HashSet::new(), carry)
            .into_iter()
            .map(|b| {
                let words: Vec<&str> = b
                    .words
                    .iter()
                    .map(|&i| page.tokens[i].text.as_str())
                    .collect();
                (b.kind, words.join(" "))
            })
            .collect()
    }

    #[test]
    fn blocks_follow_the_model_order_not_the_page_order() {
        let p = page(
            0,
            &[("Cột phải", 0.6, 0.2, 10.0), ("Cột trái", 0.1, 0.2, 10.0)],
        );
        let l = layout(&[
            (Label::Text, [0.05, 0.1, 0.45, 0.9]),
            (Label::Text, [0.55, 0.1, 0.95, 0.9]),
        ]);
        let got = read(&p, &l, &mut Carry::default());
        assert_eq!(
            got,
            [
                (Kind::Body, "Cột trái".into()),
                (Kind::Body, "Cột phải".into())
            ]
        );
    }

    #[test]
    fn a_last_line_written_first_goes_back_to_its_place() {
        let p = page(
            0,
            &[
                ("hội.", 0.1, 0.14, 10.0),
                ("các mối quan hệ xã", 0.1, 0.1, 10.0),
            ],
        );
        let l = layout(&[(Label::Text, [0.05, 0.05, 0.95, 0.9])]);
        assert_eq!(
            read(&p, &l, &mut Carry::default()),
            [(Kind::Body, "các mối quan hệ xã hội.".into())]
        );
    }

    #[test]
    fn captions_go_but_sentences_about_a_figure_stay() {
        let p = page(
            0,
            &[
                ("Hình 3.4: Phân phối chuẩn", 0.3, 0.3, 10.0),
                (
                    "Hình 3.4 minh họa phân phối chuẩn quanh trung bình, xem kỹ",
                    0.1,
                    0.4,
                    10.0,
                ),
            ],
        );
        let l = layout(&[
            (Label::Image, [0.2, 0.1, 0.8, 0.28]),
            (Label::Text, [0.28, 0.29, 0.6, 0.33]),
            (Label::Text, [0.08, 0.39, 0.75, 0.43]),
        ]);
        let kinds: Vec<Kind> = read(&p, &l, &mut Carry::default())
            .into_iter()
            .map(|b| b.0)
            .collect();
        assert_eq!(kinds, [Kind::Caption, Kind::Body]);
    }

    #[test]
    fn references_run_on_to_the_next_page_until_a_new_title() {
        let mut carry = Carry::default();
        let first = page(
            0,
            &[
                ("Tài liệu tham khảo", 0.1, 0.1, 14.0),
                ("Nguyễn Văn A, Xác suất", 0.1, 0.2, 10.0),
            ],
        );
        let l = layout(&[
            (Label::ParagraphTitle, [0.08, 0.09, 0.5, 0.13]),
            (Label::Text, [0.08, 0.19, 0.5, 0.23]),
        ]);
        assert!(
            read(&first, &l, &mut carry)
                .iter()
                .all(|b| b.0 == Kind::References)
        );
        let second = page(
            1,
            &[
                ("Trần Thị B, Thống kê", 0.1, 0.05, 10.0),
                ("Phụ lục", 0.1, 0.1, 14.0),
                ("Bảng ký hiệu dùng", 0.1, 0.2, 10.0),
            ],
        );
        let l = layout(&[
            (Label::Text, [0.08, 0.04, 0.5, 0.08]),
            (Label::ParagraphTitle, [0.08, 0.09, 0.5, 0.13]),
            (Label::Text, [0.08, 0.19, 0.5, 0.23]),
        ]);
        let kinds: Vec<Kind> = read(&second, &l, &mut carry)
            .into_iter()
            .map(|b| b.0)
            .collect();
        assert_eq!(kinds, [Kind::References, Kind::Body, Kind::Body]);
    }

    #[test]
    fn without_a_model_everything_but_furniture_is_read() {
        let p = page(
            0,
            &[("Đầu trang", 0.1, 0.02, 9.0), ("Thân bài", 0.1, 0.2, 10.0)],
        );
        let got = blocks(&p, None, &HashSet::from([0]), &mut Carry::default());
        let body: Vec<_> = got.iter().filter(|b| b.kind == Kind::Body).collect();
        assert_eq!(
            (got.len(), body.len(), body[0].words.as_slice()),
            (2, 1, [2, 3].as_slice())
        );
    }
}
