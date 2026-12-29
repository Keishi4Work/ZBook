//! Ghép ký tự PDFium trả về thành `text` và `geom` (07 mục 3.4).

use crate::geometry::{CharBox, to_unit};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::{canonical_combining_class, compose};
use zbook_core::text::quality::PageFacts;

/// Chữ của một trang, kèm số liệu để chấm lớp chữ.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageExtract {
    /// NFC. Mỗi dòng, kể cả dòng cuối, kết thúc bằng `\n`. Trang không có chữ là chuỗi rỗng.
    pub text: String,
    /// Một hộp cho mỗi ký tự Unicode của `text`. `\n` có hộp rộng 0 ở cuối dòng.
    pub geom: Vec<CharBox>,
    /// Tên font, đã bỏ tiền tố tập con (`ABCDEF+`), không lặp.
    pub font_names: Vec<String>,
    /// Phần diện tích trang bị ảnh che, 0 đến 1.
    pub image_coverage: f32,
    /// Phần lớn chữ là chữ tàng hình, hoặc nằm dưới một ảnh phủ gần kín trang.
    pub invisible_text: bool,
}

impl PageExtract {
    pub fn facts(&self) -> PageFacts<'_> {
        PageFacts {
            text: &self.text,
            font_names: &self.font_names,
            image_coverage: self.image_coverage,
            invisible_text: self.invisible_text,
        }
    }
}

/// Cỡ chữ và độ đậm của một chuỗi ký tự liền nhau trong `text`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StyleRun {
    pub chars: u32,
    /// Point. 0 khi không biết.
    pub size: f32,
    pub bold: bool,
}

type Rect = [f32; 4];
type Style = (f32, bool);

/// Một ký tự như PDFium đưa ra.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RawChar {
    pub ch: char,
    /// Tỉ lệ trên trang hiển thị. `None` khi PDFium tự thêm ký tự này.
    pub rect: Option<Rect>,
    /// Cỡ chữ, chữ đậm.
    pub style: Style,
}

/// PDFium thay dấu gạch nối cuối dòng bằng ký tự này rồi nối luôn dòng sau, không trả về xuống dòng.
pub(crate) const LINE_HYPHEN: char = '\u{2}';

#[derive(Clone, Copy)]
struct Placed {
    ch: char,
    rect: Option<Rect>,
    style: Style,
}

/// `text`, `geom` và kiểu chữ.
pub(crate) type Assembled = (String, Vec<CharBox>, Vec<StyleRun>);

pub(crate) fn assemble(raw: impl IntoIterator<Item = RawChar>) -> Assembled {
    let composed = compose_marks(clean(raw));
    let geom = (0..composed.len())
        .map(|i| place(&composed, i).map(to_unit))
        .collect();
    let styles = composed
        .chunk_by(|a, b| a.style == b.style)
        .map(|run| StyleRun {
            chars: run.len() as u32,
            size: run[0].style.0,
            bold: run[0].style.1,
        })
        .collect();
    (composed.iter().map(|p| p.ch).collect(), geom, styles)
}

/// Bỏ ký tự điều khiển, gộp dấu cách, bỏ dòng trống, bỏ chữ nằm ngoài trang, trả lại dòng bị gạch nối.
fn clean(raw: impl IntoIterator<Item = RawChar>) -> Vec<Placed> {
    let mut out: Vec<Placed> = Vec::new();
    for RawChar { ch, rect, style } in raw {
        if rect.is_some_and(|r| r[2] <= 0.0 || r[3] <= 0.0 || r[0] >= 1.0 || r[1] >= 1.0) {
            continue;
        }
        match ch {
            '\n' => end_line(&mut out),
            LINE_HYPHEN => {
                out.push(Placed {
                    ch: '-',
                    rect,
                    style,
                });
                end_line(&mut out);
            }
            ' ' | '\t' | '\u{a0}' => {
                if out.last().is_some_and(|p| p.ch != ' ' && p.ch != '\n') {
                    out.push(Placed {
                        ch: ' ',
                        rect,
                        style,
                    });
                }
            }
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => {
                // Dấu rời rộng 0 làm PDFium tưởng có khoảng trống trước nó và tự thêm dấu cách.
                if canonical_combining_class(c) != 0
                    && out.last().is_some_and(|p| p.ch == ' ' && p.rect.is_none())
                {
                    out.pop();
                }
                out.push(Placed { ch: c, rect, style });
            }
        }
    }
    end_line(&mut out);
    out
}

fn end_line(out: &mut Vec<Placed>) {
    while out.last().is_some_and(|p| p.ch == ' ') {
        out.pop();
    }
    if let Some(last) = out.last().filter(|p| p.ch != '\n') {
        let style = last.style;
        out.push(Placed {
            ch: '\n',
            rect: None,
            style,
        });
    }
}

/// Chuyển sang NFC; ký tự bị gộp lấy hợp các hộp.
fn compose_marks(chars: Vec<Placed>) -> Vec<Placed> {
    let mut out = Vec::with_capacity(chars.len());
    let mut from = 0;
    while from < chars.len() {
        let group = group_at(&chars, from);
        let rect = chars[group.clone()]
            .iter()
            .filter_map(|p| p.rect)
            .reduce(union);
        let style = chars[from].style;
        out.extend(
            chars[group.clone()]
                .iter()
                .map(|p| p.ch)
                .nfc()
                .map(|ch| Placed { ch, rect, style }),
        );
        from = group.end;
    }
    out
}

/// Chữ gốc và mọi dấu đi theo nó.
fn group_at(chars: &[Placed], from: usize) -> Range<usize> {
    let mut base = chars[from].ch;
    let mut to = from + 1;
    while let Some(p) = chars.get(to) {
        match compose(base, p.ch) {
            Some(c) => base = c,
            None if canonical_combining_class(p.ch) != 0 => {}
            None => break,
        }
        to += 1;
    }
    from..to
}

fn union(a: Rect, b: Rect) -> Rect {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn place(chars: &[Placed], i: usize) -> Rect {
    if let Some(r) = chars[i].rect {
        return r;
    }
    let before = chars[..i].iter().rev().find_map(|p| p.rect);
    let after = chars
        .get(i + 1)
        .filter(|p| p.ch != '\n')
        .and_then(|p| p.rect);
    match (before, after) {
        // Dấu cách do PDFium thêm: lấp khoảng trống giữa hai ký tự, theo chiều nào thực sự trống.
        (Some(a), Some(b)) if chars[i].ch == ' ' && b[0] >= a[2] => {
            [a[2], a[1].min(b[1]), b[0], a[3].max(b[3])]
        }
        (Some(a), Some(b)) if chars[i].ch == ' ' && b[1] >= a[3] => {
            [a[0].min(b[0]), a[3], a[2].max(b[2]), b[1]]
        }
        (Some(a), Some(b)) if chars[i].ch == ' ' && a[1] >= b[3] => {
            [a[0].min(b[0]), b[3], a[2].max(b[2]), a[1]]
        }
        (Some(a), _) => [a[2], a[1], a[2], a[3]],
        (None, Some(b)) => [b[0], b[1], b[0], b[3]],
        (None, None) => [0.0; 4],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mỗi ký tự rộng 0,1 và cao 0,1, đặt liên tiếp trên một dòng.
    fn raw(s: &str) -> Vec<RawChar> {
        s.chars()
            .enumerate()
            .map(|(i, ch)| RawChar {
                ch,
                rect: Some([i as f32 * 0.1, 0.0, (i + 1) as f32 * 0.1, 0.1]),
                style: (10.0, false),
            })
            .collect()
    }

    fn generated(ch: char) -> RawChar {
        RawChar {
            ch,
            rect: None,
            style: (10.0, false),
        }
    }

    #[test]
    fn composes_marks_and_unions_boxes() {
        let (text, geom, _) = assemble(raw("e\u{302}\u{301}a"));
        assert_eq!(text, "ếa\n");
        assert_eq!(geom[0], [0, 0, to_unit(0.3), to_unit(0.1)]);
        assert_eq!(geom[1][0], to_unit(0.3));
        assert_eq!(geom.len(), text.chars().count());
    }

    #[test]
    fn marks_in_any_order_become_nfc() {
        let (text, _, _) = assemble(raw("e\u{323}\u{302}"));
        assert_eq!(text, "ệ\n");
        let (text, _, _) = assemble(raw("e\u{302}\u{323}"));
        assert_eq!(text, "ệ\n");
        let (text, geom, _) = assemble(raw("\u{1112}\u{1161}\u{11ab}"));
        assert_eq!((text.as_str(), geom.len()), ("한\n", 2));
    }

    #[test]
    fn drops_space_inserted_before_mark() {
        let mut chars = raw("e\u{302}n");
        chars.insert(1, generated(' '));
        assert_eq!(assemble(chars).0, "ên\n");
    }

    #[test]
    fn lines_spaces_and_hyphens() {
        let mut chars = raw("ab");
        chars.extend([
            generated(' '),
            generated(' '),
            generated('\r'),
            generated('\n'),
            generated('\r'),
        ]);
        chars.extend([generated('\n'), generated(' ')]);
        chars.extend(raw("mis\u{2}sing"));
        let (text, geom, _) = assemble(chars);
        assert_eq!(text, "ab\nmis-\nsing\n");
        assert_eq!(geom.len(), text.chars().count());
        // Xuống dòng: hộp rộng 0 ngay sau ký tự cuối dòng.
        assert_eq!(geom[2], [to_unit(0.2), 0, to_unit(0.2), to_unit(0.1)]);
    }

    #[test]
    fn generated_space_fills_the_gap() {
        let left = RawChar {
            ch: 'a',
            rect: Some([0.1, 0.1, 0.2, 0.2]),
            style: (10.0, false),
        };
        let right = RawChar {
            ch: 'b',
            rect: Some([0.4, 0.1, 0.5, 0.2]),
            style: (10.0, false),
        };
        let below = RawChar {
            ch: 'b',
            rect: Some([0.1, 0.6, 0.2, 0.7]),
            style: (10.0, false),
        };
        let (_, geom, _) = assemble([left, generated(' '), right]);
        assert_eq!(geom[1], [0.2, 0.1, 0.4, 0.2].map(to_unit));
        // Chữ chạy dọc theo trang (bảng nằm ngang).
        let (_, geom, _) = assemble([left, generated(' '), below]);
        assert_eq!(geom[1], [0.1, 0.2, 0.2, 0.6].map(to_unit));
    }

    #[test]
    fn text_outside_the_page_is_dropped() {
        let outside = RawChar {
            ch: 'x',
            rect: Some([1.1, 0.0, 1.2, 0.1]),
            style: (10.0, false),
        };
        let (text, geom, _) = assemble([outside]);
        assert_eq!((text.as_str(), geom.len()), ("", 0));
    }
}
