//! Một trang nhìn như bước lọc cần: từng từ với vị trí, cỡ chữ và độ đậm, xếp theo dòng.

use std::ops::Range;
use zbook_pdf::{CharBox, StyleRun};

/// `[x0, y0, x1, y1]`, tỉ lệ 0 đến 1 trên trang hiển thị.
pub type Rect = [f32; 4];

/// Một từ, hoặc một nửa của từ bị gạch nối cuối dòng.
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub text: String,
    pub rect: Rect,
    /// Số thứ tự dòng trong trang.
    pub line: usize,
    pub size: f32,
    pub bold: bool,
    pub page: u32,
    /// Vị trí tính bằng ký tự trong `text` của trang.
    pub chars: Range<u32>,
}

impl Token {
    pub fn height(&self) -> f32 {
        self.rect[3] - self.rect[1]
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub text: String,
    pub rect: Rect,
    pub size: f32,
    pub bold: bool,
}

/// Chữ của một trang đã tách từ.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub lines: Vec<Line>,
    pub tokens: Vec<Token>,
}

impl Page {
    /// `height`: chiều cao trang theo point, để suy ra cỡ chữ khi file không cho biết.
    pub fn new(page: u32, text: &str, geom: &[CharBox], style: &[StyleRun], height: f32) -> Self {
        let mut styles = style
            .iter()
            .flat_map(|r| std::iter::repeat_n((r.size, r.bold), r.chars as usize));
        let mut out = Self::default();
        let mut open: Option<Token> = None;
        let mut first = 0;
        for (at, ch) in text.chars().enumerate() {
            let (size, bold) = styles.next().unwrap_or((0.0, false));
            if ch.is_whitespace() {
                out.push(open.take(), &mut first, height);
                if ch == '\n' {
                    out.end_line(first, height);
                    first = out.tokens.len();
                }
                continue;
            }
            let b = geom.get(at).copied().unwrap_or_default();
            let b = b.map(|v| f32::from(v) / 65535.0);
            let at = at as u32;
            let token = open.get_or_insert_with(|| Token {
                text: String::new(),
                rect: b,
                line: out.lines.len(),
                size,
                bold,
                page,
                chars: at..at,
            });
            token.text.push(mend(ch));
            token.rect = union(token.rect, b);
            token.size = token.size.max(size);
            token.bold &= bold;
            token.chars.end = at + 1;
        }
        out.push(open, &mut first, height);
        out.end_line(first, height);
        out
    }

    /// PDFium đôi khi nhập vài dòng liền nhau thành một: từ nằm hẳn trên hoặc hẳn dưới từ trước nó thì mở dòng mới.
    fn push(&mut self, token: Option<Token>, first: &mut usize, height: f32) {
        let Some(mut token) = token else {
            return;
        };
        if let Some(before) = self.tokens[*first..].last()
            && (token.rect[1] >= before.rect[3] || token.rect[3] <= before.rect[1])
        {
            self.end_line(*first, height);
            *first = self.tokens.len();
        }
        token.line = self.lines.len();
        self.tokens.push(token);
    }

    fn end_line(&mut self, first: usize, height: f32) {
        let words = &mut self.tokens[first..];
        if words.is_empty() {
            return;
        }
        let rect = words
            .iter()
            .map(|w| w.rect)
            .reduce(union)
            .unwrap_or_default();
        for w in words.iter_mut().filter(|w| w.size <= 0.0) {
            w.size = (rect[3] - rect[1]) * height;
        }
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        self.lines.push(Line {
            text: texts.join(" "),
            rect,
            size: median(words.iter().map(|w| w.size)),
            bold: words.iter().any(|w| w.bold),
        });
    }
}

/// Font Việt cũ hay lưu `ư` thành `ƣ` (U+01A3).
fn mend(ch: char) -> char {
    match ch {
        'ƣ' => 'ư',
        'Ƣ' => 'Ư',
        c => c,
    }
}

pub fn union(a: Rect, b: Rect) -> Rect {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// Phần tử giữa; 0 khi không có gì.
pub fn median(values: impl IntoIterator<Item = f32>) -> f32 {
    let mut v: Vec<f32> = values.into_iter().collect();
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn lines_merged_by_the_reader_are_split_again() {
        let mut geom = Vec::new();
        for (row, chars) in [(3, 5), (1, 4), (2, 3)] {
            geom.extend((0..chars).map(|x| [x * 100, row * 1000, x * 100 + 90, row * 1000 + 800]));
        }
        let p = Page::new(0, "hội. các xã.", &geom, &[], 800.0);
        let lines: Vec<&str> = p.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(lines, ["hội.", "các", "xã."]);
        assert_eq!(
            p.tokens.iter().map(|t| t.line).collect::<Vec<_>>(),
            [0, 1, 2]
        );
    }

    /// Trang thử: mỗi dòng là (chữ, x, y, cỡ chữ). Mỗi ký tự rộng 0,01.
    pub(crate) fn page(ix: u32, lines: &[(&str, f32, f32, f32)]) -> Page {
        let (mut text, mut geom, mut style) = (String::new(), Vec::new(), Vec::new());
        for &(line, x, y, size) in lines {
            for (i, ch) in line.chars().chain(['\n']).enumerate() {
                text.push(ch);
                let at = x + i as f32 * 0.01;
                geom.push([at, y, at + 0.01, y + size / 800.0].map(zbook_pdf::to_unit));
                style.push(StyleRun {
                    chars: 1,
                    size,
                    bold: false,
                });
            }
        }
        Page::new(ix, &text, &geom, &style, 800.0)
    }

    #[test]
    fn tokens_keep_their_place_in_the_page_text() {
        let p = page(3, &[("Kỳ vọng", 0.1, 0.1, 10.0), ("trƣớc", 0.1, 0.2, 10.0)]);
        let got: Vec<_> = p
            .tokens
            .iter()
            .map(|t| (t.text.as_str(), t.line, t.chars.clone()))
            .collect();
        assert_eq!(
            got,
            [("Kỳ", 0, 0..2), ("vọng", 0, 3..7), ("trước", 1, 8..13)]
        );
        assert_eq!(p.lines[0].text, "Kỳ vọng");
        assert!(p.tokens.iter().all(|t| t.page == 3));
    }

    #[test]
    fn scanned_page_takes_size_from_line_height() {
        let geom = vec![zbook_pdf_box(0.1, 0.1, 0.2, 0.12); 3];
        let p = Page::new(0, "ab\n", &geom, &[], 800.0);
        assert!((p.tokens[0].size - 16.0).abs() < 0.1);
    }

    fn zbook_pdf_box(x0: f32, y0: f32, x1: f32, y1: f32) -> CharBox {
        [x0, y0, x1, y1].map(zbook_pdf::to_unit)
    }
}
