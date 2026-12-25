//! Vẽ một công thức LaTeX thành ảnh: `ratex` phân tích và xếp chỗ, phần tô nét ở đây.
//!
//! Tự tô thay cho `ratex-render` vì bộ font KaTeX thiếu chữ Việt: ở đây chữ thiếu lấy từ Source Serif 4 đi
//! kèm app, còn `ratex-render` lấy một font không chân bất kỳ trên máy.

use crate::assets;
use gpui::{RenderImage, Rgba};
use image::{Frame, RgbaImage};
use ratex_font::{FontId, katex_ttf_glyph_char};
use ratex_layout::{
    FallbackGlyphMetrics, LayoutOptions, layout_with_fallback_metrics, to_display_list,
    validate_layout,
};
use ratex_types::color::Color;
use ratex_types::display_item::{DisplayItem, DisplayList};
use ratex_types::math_style::MathStyle;
use ratex_types::path_command::PathCommand;
use std::collections::HashMap;
use std::sync::Arc;
use tiny_skia::{FillRule, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform};
use ttf_parser::{Face, OutlineBuilder};
use unicode_normalization::UnicodeNormalization;
use zorite_editor::MathImage;

/// Chừa quanh hình cho phần nét mờ ở rìa, theo pixel thiết bị.
const EDGE: f32 = 1.0;
/// Hình lớn hơn mức này thì để nguyên mã: không ai đọc được, mà tốn bộ nhớ.
const MAX_PIXELS: f32 = 16_000_000.0;
/// Card đồ họa không nhận ảnh có cạnh dài hơn mức này.
const MAX_SIDE: f32 = 8192.0;
/// Bề dày của nét vẽ không tô (gạch bỏ, khung cong), theo cỡ chữ.
const STROKE: f32 = 0.08;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Cỡ chữ của dòng, theo pixel logic.
    pub size: f32,
    /// Pixel thiết bị trên một pixel logic.
    pub scale: f32,
    pub color: Rgba,
}

/// `None`: sai cú pháp, có ký tự không font nào có, hoặc quá lớn.
pub fn draw(latex: &str, display: bool, look: Look) -> Option<MathImage> {
    let latex = shield(latex);
    let nodes = ratex_parser::parse(&latex).ok()?;
    let style = if display {
        MathStyle::Display
    } else {
        MathStyle::Text
    };
    let Rgba { r, g, b, a } = look.color;
    let options = LayoutOptions::default()
        .with_style(style)
        .with_color(Color::new(r, g, b, a));
    let root = layout_with_fallback_metrics(&nodes, &options, Arc::new(missing(&latex)));
    validate_layout(&root).ok()?;
    paint(&to_display_list(&root), look)
}

/// Vùng riêng của Unicode, chỗ tạm của chữ lấy từ Source Serif 4: mỗi kiểu chữ [`STYLE`] mã, đủ mọi chữ Latin.
const SHIELD: u32 = 0xF_0000;
const STYLE: u32 = 0x2000;
const FACES: [&[u8]; 4] = [
    assets::SERIF,
    assets::SERIF_BOLD,
    assets::SERIF_ITALIC,
    assets::SERIF_BOLD_ITALIC,
];
const BOLD: usize = 1;
const ITALIC: usize = 2;

/// Bộ phân tích tách "ờ" thành "o" với các dấu rồi bỏ dấu nó không biết: "đường" ra "đưong". Chữ Việt vì vậy
/// đi qua nó dưới một mã khác. Cả từ đi cùng nhau, để một từ không lẫn hai font. Mã mang theo kiểu chữ, vì
/// bộ xếp chỗ chỉ ghi "font chung" cho chữ nó không có.
fn shield(latex: &str) -> String {
    let latex: String = latex.nfc().collect();
    let mut out = String::with_capacity(latex.len());
    let mut groups = vec![0];
    let mut opening = 0;
    let mut rest = latex.as_str();
    while let Some(first) = rest.chars().next() {
        let word = rest
            .find(|c: char| !c.is_alphabetic())
            .unwrap_or(rest.len());
        let (word, after) = rest.split_at(word.max(first.len_utf8()));
        rest = after;
        let style = groups.last().copied().unwrap_or(0);
        let command = out.ends_with('\\') && !out.ends_with("\\\\");
        if command {
            opening = style | own_style(word);
        } else if first == '{' {
            groups.push(opening);
            opening = 0;
        } else if first == '}' && groups.len() > 1 {
            groups.pop();
        } else if !first.is_whitespace() && first != '\\' {
            opening = style;
        }
        let latin = |c: char| (c as u32) < STYLE;
        if !command && word.chars().any(is_vietnamese) && word.chars().all(latin) {
            let base = SHIELD + style as u32 * STYLE;
            out.extend(word.chars().filter_map(|c| char::from_u32(base + c as u32)));
        } else {
            out.push_str(word);
        }
    }
    out
}

fn own_style(command: &str) -> usize {
    match command {
        "textbf" | "mathbf" | "boldsymbol" | "bm" => BOLD,
        "textit" | "mathit" | "emph" => ITALIC,
        _ => 0,
    }
}

/// Chữ Latin có dấu: chữ Việt, và chữ của các tiếng châu Âu.
fn is_vietnamese(c: char) -> bool {
    matches!(c, '\u{c0}'..='\u{24f}' | '\u{1e00}'..='\u{1eff}') && c.is_alphabetic()
}

/// Chữ thật và font của một mã do [`shield`] đặt.
fn unshield(code: u32) -> Option<(char, &'static [u8])> {
    let code = code.checked_sub(SHIELD)?;
    let face = FACES.get((code / STYLE) as usize)?;
    Some((char::from_u32(code % STYLE)?, face))
}

/// Cỡ các chữ ngoài ASCII trong Source Serif 4. Bộ xếp chỗ chỉ hỏi tới khi font KaTeX không có chữ đó.
fn missing(latex: &str) -> HashMap<char, FallbackGlyphMetrics> {
    let measure = |c: char| {
        let (letter, font) = unshield(c.into()).unwrap_or((c, assets::SERIF));
        let face = Face::parse(font, 0).ok()?;
        let glyph = face.glyph_index(letter)?;
        let ink = face.glyph_bounding_box(glyph)?;
        let em = |v: i32| f64::from(v.max(0)) / f64::from(face.units_per_em());
        Some(FallbackGlyphMetrics {
            width: em(face.glyph_hor_advance(glyph)?.into()),
            height: em(ink.y_max.into()),
            depth: em(-i32::from(ink.y_min)),
        })
    };
    (latex.chars())
        .filter(|c| !c.is_ascii())
        .filter_map(|c| Some((c, measure(c)?)))
        .collect()
}

fn paint(list: &DisplayList, look: Look) -> Option<MathImage> {
    let em = look.size * look.scale;
    // Bỏ sớm công thức quá dài, trước khi dựng nét cho từng chữ
    if list.width as f32 * em > MAX_SIDE {
        return None;
    }
    // Gốc tọa độ là đầu đường chân chữ, để nó nằm đúng trên một pixel
    let mut marks = Marks {
        list: Vec::new(),
        em,
        y: -list.height as f32 * em,
        faces: HashMap::new(),
    };
    for item in &list.items {
        marks.item(item)?;
    }
    if marks.list.is_empty() {
        return None;
    }
    // Khung xếp chữ, nới ra khi nét vẽ tràn khỏi nó (`\mathclap`, `\llap`, đuôi chữ nghiêng)
    let mut left = 0.0_f32;
    let mut right = (list.width as f32 * em).ceil();
    let mut above = (list.height as f32 * em).ceil();
    let mut below = (list.depth as f32 * em).ceil();
    for ink in marks.list.iter().map(Mark::bounds) {
        left = left.max(-ink.left().floor());
        right = right.max(ink.right().ceil());
        above = above.max(-ink.top().floor());
        below = below.max(ink.bottom().ceil());
    }
    let (left, above, below) = (left + EDGE, above + EDGE, below + EDGE);
    let (width, height) = (left + right + EDGE, above + below);
    // Viết theo chiều "hợp lệ" để số đo NaN cũng bị loại
    let sides = 1.0..=MAX_SIDE;
    let fits = sides.contains(&width) && sides.contains(&height) && width * height <= MAX_PIXELS;
    if !fits {
        return None;
    }
    let mut pixels = Pixmap::new(width as u32, height as u32)?;
    let place = Transform::from_translate(left, above);
    for mark in &marks.list {
        mark.draw(&mut pixels, place);
    }
    let mut pixels = pixels.take();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        gpui::swap_rgba_pa_to_bgra(pixel);
    }
    let image = RgbaImage::from_raw(width as u32, height as u32, pixels)?;
    Some(MathImage {
        image: Arc::new(RenderImage::new(vec![Frame::new(image)])),
        width: width / look.scale,
        height: height / look.scale,
        depth: below / look.scale,
    })
}

struct Mark {
    path: Path,
    brush: Brush,
    color: Color,
}

enum Brush {
    Fill(FillRule),
    Stroke(Stroke),
}

impl Mark {
    fn bounds(&self) -> Rect {
        let path = self.path.bounds();
        match &self.brush {
            Brush::Fill(_) => path,
            Brush::Stroke(stroke) => path.outset(stroke.width, stroke.width).unwrap_or(path),
        }
    }

    fn draw(&self, pixels: &mut Pixmap, place: Transform) {
        let paint = ink(&self.color);
        match &self.brush {
            Brush::Fill(rule) => pixels.fill_path(&self.path, &paint, *rule, place, None),
            Brush::Stroke(stroke) => pixels.stroke_path(&self.path, &paint, stroke, place, None),
        }
    }
}

/// Mọi nét của một công thức. Gom trước rồi mới vẽ, vì phải biết nét vươn tới đâu mới biết ảnh rộng bao nhiêu.
struct Marks {
    list: Vec<Mark>,
    /// Cỡ chữ theo pixel thiết bị; mọi số trong [`DisplayItem`] tính theo nó.
    em: f32,
    y: f32,
    faces: HashMap<FontId, Option<Face<'static>>>,
}

impl Marks {
    fn at(&self, x: f64, y: f64) -> (f32, f32) {
        (x as f32 * self.em, self.y + y as f32 * self.em)
    }

    /// `None` khi có chữ không vẽ được: hiện một công thức thiếu chữ là nói sai.
    fn item(&mut self, item: &DisplayItem) -> Option<()> {
        match item {
            DisplayItem::GlyphPath {
                x,
                y,
                scale,
                font,
                char_code,
                color,
            } => {
                let font = FontId::parse(font).unwrap_or(FontId::MainRegular);
                let at = self.at(*x, *y);
                let glyph = self.glyph(font, *char_code, at, self.em * *scale as f32)?;
                if let Some(path) = glyph {
                    self.fill(path, FillRule::Winding, color);
                }
            }
            DisplayItem::Line {
                x,
                y,
                width,
                thickness,
                color,
                dashed,
            } => {
                let (x, y) = self.at(*x, *y);
                // Vạch phân số nằm giữa hai pixel thì nhòe
                let thick = (*thickness as f32 * self.em).round().max(1.0);
                let (top, width) = ((y - thick / 2.0).round(), *width as f32 * self.em);
                if *dashed {
                    self.dashes(x, top, width, thick, color);
                } else {
                    self.rect(x, top, width, thick, color);
                }
            }
            DisplayItem::Rect {
                x,
                y,
                width,
                height,
                color,
            } => {
                let (x, y) = self.at(*x, *y);
                let (width, height) = (*width as f32 * self.em, *height as f32 * self.em);
                self.rect(x, y, width, height, color);
            }
            DisplayItem::Path {
                x,
                y,
                commands,
                fill,
                color,
            } => {
                let at = self.at(*x, *y);
                if *fill {
                    // Mũi tên dài ghép từ nhiều mảnh ngược chiều nhau: tô chung thì chỗ chồng bị thủng
                    for part in commands.chunk_by(|_, b| !matches!(b, PathCommand::MoveTo { .. })) {
                        if let Some(path) = trace(part, at, self.em) {
                            self.fill(path, FillRule::EvenOdd, color);
                        }
                    }
                } else if let Some(path) = trace(commands, at, self.em) {
                    let stroke = Stroke {
                        width: (STROKE * self.em).max(1.0),
                        ..Stroke::default()
                    };
                    self.list.push(Mark {
                        path,
                        brush: Brush::Stroke(stroke),
                        color: *color,
                    });
                }
            }
        }
        Some(())
    }

    /// `Some(None)` là khoảng trắng.
    fn glyph(
        &mut self,
        font: FontId,
        code: u32,
        (x, y): (f32, f32),
        size: f32,
    ) -> Option<Option<Path>> {
        let shielded = unshield(code);
        let c = shielded.map_or_else(|| katex_ttf_glyph_char(font, code), |(c, _)| c);
        if c.is_whitespace() || c == '\u{200b}' {
            return Some(None);
        }
        let faces = match shielded {
            Some((_, serif)) => vec![Face::parse(serif, 0).ok()],
            None => vec![
                self.face(font),
                // Bộ xếp chỗ đôi khi ghi font chung cho một ký hiệu nằm ở Main-Regular
                self.face(FontId::MainRegular),
                Face::parse(assets::SERIF, 0).ok(),
            ],
        };
        for face in faces.into_iter().flatten() {
            let Some(glyph) = face.glyph_index(c) else {
                continue;
            };
            let mut outline = Outline {
                path: PathBuilder::new(),
                x,
                y,
                k: size / f32::from(face.units_per_em()),
            };
            if face.outline_glyph(glyph, &mut outline).is_some() {
                return Some(outline.path.finish());
            }
        }
        None
    }

    fn face(&mut self, font: FontId) -> Option<Face<'static>> {
        self.faces
            .entry(font)
            .or_insert_with(|| katex(font))
            .clone()
    }

    fn fill(&mut self, path: Path, rule: FillRule, color: &Color) {
        self.list.push(Mark {
            path,
            brush: Brush::Fill(rule),
            color: *color,
        });
    }

    fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, color: &Color) {
        if let Some(rect) = Rect::from_xywh(x, y, width, height) {
            self.fill(PathBuilder::from_rect(rect), FillRule::Winding, color);
        }
    }

    fn dashes(&mut self, x: f32, y: f32, width: f32, thick: f32, color: &Color) {
        let dash = 4.0 * thick;
        // Gạch dài hơn cạnh ảnh thì cả hình bị bỏ
        let count = (width.min(MAX_SIDE) / (2.0 * dash)).ceil() as usize;
        for i in 0..count {
            let from = i as f32 * 2.0 * dash;
            self.rect(x + from, y, dash.min(width - from), thick, color);
        }
    }
}

fn ink(color: &Color) -> Paint<'static> {
    let part = |v: f32| v.clamp(0.0, 1.0);
    let color =
        tiny_skia::Color::from_rgba(part(color.r), part(color.g), part(color.b), part(color.a));
    Paint {
        shader: tiny_skia::Shader::SolidColor(color.unwrap_or(tiny_skia::Color::BLACK)),
        anti_alias: true,
        ..Paint::default()
    }
}

fn katex(font: FontId) -> Option<Face<'static>> {
    match ratex_katex_fonts::ttf_bytes(&format!("KaTeX_{}.ttf", font.as_str()))? {
        std::borrow::Cow::Borrowed(bytes) => Face::parse(bytes, 0).ok(),
        std::borrow::Cow::Owned(_) => None,
    }
}

fn trace(commands: &[PathCommand], (x, y): (f32, f32), em: f32) -> Option<Path> {
    let mut path = PathBuilder::new();
    let px = |v: f64| x + v as f32 * em;
    let py = |v: f64| y + v as f32 * em;
    for command in commands {
        match *command {
            PathCommand::MoveTo { x, y } => path.move_to(px(x), py(y)),
            PathCommand::LineTo { x, y } => path.line_to(px(x), py(y)),
            PathCommand::QuadTo { x1, y1, x, y } => path.quad_to(px(x1), py(y1), px(x), py(y)),
            PathCommand::CubicTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => path.cubic_to(px(x1), py(y1), px(x2), py(y2), px(x), py(y)),
            PathCommand::Close => path.close(),
        }
    }
    path.finish()
}

/// Nét của font có trục dọc hướng lên.
struct Outline {
    path: PathBuilder,
    x: f32,
    y: f32,
    k: f32,
}

impl Outline {
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.k, self.y - y * self.k)
    }
}

impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.path.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.at(x, y);
        self.path.line_to(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let ((x1, y1), (x, y)) = (self.at(x1, y1), self.at(x, y));
        self.path.quad_to(x1, y1, x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let ((x1, y1), (x2, y2), (x, y)) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.path.cubic_to(x1, y1, x2, y2, x, y);
    }

    fn close(&mut self) {
        self.path.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: Look = Look {
        size: 16.0,
        scale: 2.0,
        color: Rgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        },
    };

    fn hidden(word: &str, style: usize) -> String {
        (word.chars())
            .map(|c| char::from_u32(SHIELD + style as u32 * STYLE + c as u32).unwrap())
            .collect()
    }

    #[test]
    fn vietnamese_words_keep_every_mark() {
        let word = hidden("đường", 0);
        assert_eq!(
            shield("\\text{đường thang} x"),
            format!("\\text{{{word} thang}} x")
        );
        // Bàn phím hay file cũ có thể cho chữ dạng tách dấu
        let word = hidden("ờ", 0);
        assert_eq!(shield("o\u{31b}\u{300}"), word);
        assert_eq!(
            shield("a \\\\ ờ \\alphaờ"),
            format!("a \\\\ {word} \\alphaờ")
        );
        let code = u32::from(hidden("ờ", BOLD).chars().next().unwrap());
        assert_eq!(unshield(code), Some(('ờ', assets::SERIF_BOLD)));
        assert_eq!(unshield('x' as u32), None);
        assert_eq!(unshield(SHIELD + 4 * STYLE), None);
    }

    #[test]
    fn vietnamese_words_keep_their_style() {
        let (plain, bold) = (hidden("ế", 0), hidden("ế", BOLD));
        let both = hidden("ế", BOLD | ITALIC);
        assert_eq!(
            shield("\\text{ế}\\textbf{ế \\textit {ế} ế} ế {ế}"),
            format!(
                "\\text{{{plain}}}\\textbf{{{bold} \\textit {{{both}}} {bold}}} {plain} {{{plain}}}"
            )
        );
        // Ngoặc lệch thì vẫn chạy tiếp
        assert_eq!(shield("} ế"), format!("}} {plain}"));
    }

    /// Chữ Việt phải có mặt đủ trong hình, ở mọi kiểu chữ và cả ngoài `\text`.
    #[test]
    fn vietnamese_is_drawn_in_every_style() {
        for latex in [
            "\\text{nếu đường thẳng}",
            "\\textbf{Định lý}",
            "\\textit{ngược lại}",
            "\\mathrm{đ}",
            "x_{đầu} + đ",
            "\\operatorname{dấu}(x)",
            "\\begin{cases} 1 & \\text{khi } x > 0 \\\\ 0 & \\text{khác} \\end{cases}",
        ] {
            assert!(draw(latex, true, LOOK).is_some(), "{latex}");
        }
    }

    #[test]
    fn a_formula_sits_on_a_whole_pixel_baseline() {
        let fraction = draw("\\frac{1}{2}", false, LOOK).unwrap();
        let (width, height) = (fraction.width, fraction.height);
        let size = fraction.image.size(0);
        assert_eq!(
            (size.width.0, size.height.0),
            ((width * 2.0) as i32, (height * 2.0) as i32)
        );
        assert_eq!((fraction.depth * 2.0).fract(), 0.0);
        assert!(fraction.depth > 4.0 && fraction.depth < height / 2.0);
        // `x` chỉ tràn xuống dưới đường chân chữ chưa tới một pixel, cộng phần chừa cho nét mờ
        assert!(draw("x", false, LOOK).unwrap().depth <= (1.0 + EDGE) / 2.0);
        // Dòng riêng thì xếp thoáng hơn giữa câu
        let height = |display| draw("\\sum_{i=0}^n i", display, LOOK).unwrap().height;
        assert!(height(true) > height(false) * 1.5);
    }

    #[test]
    fn what_cannot_be_drawn_is_left_as_source() {
        for latex in [
            "",
            " ",
            "\\frac{1}{",
            "\\khongco{x}",
            "x^2^3",
            "漢",
            "\\rule{1000000em}{1000000em}",
            "\\rule{1000em}{0.1em}",
        ] {
            assert!(draw(latex, true, LOOK).is_none(), "{latex}");
        }
        assert!(draw(&"x + ".repeat(5000), true, LOOK).is_none());
    }

    /// Nét tràn khỏi khung xếp chữ vẫn nằm trọn trong ảnh.
    #[test]
    fn no_ink_is_cut_off() {
        for latex in [
            r"\sum_{\mathclap{1 \le i \le j \le n}} x",
            r"\llap{abc}",
            r"\rlap{abc}",
            r"\bcancel{abc}",
            r"\textit{đường f}",
            r"\smash{\frac{a}{b}}",
        ] {
            let drawn = draw(latex, true, LOOK).unwrap();
            let size = drawn.image.size(0);
            let (width, height) = (size.width.0 as usize, size.height.0 as usize);
            let pixels = drawn.image.as_bytes(0).unwrap();
            let edge = |i: usize| {
                let (x, y) = (i % width, i / width);
                x == 0 || y == 0 || x + 1 == width || y + 1 == height
            };
            let alpha = pixels.as_chunks::<4>().0.iter().map(|p| p[3]);
            assert!(alpha.clone().any(|a| a > 200), "{latex}");
            let cut = alpha.enumerate().any(|(i, a)| edge(i) && a > 0);
            assert!(!cut, "{latex}");
        }
    }

    /// Công thức hay gặp trong sách toán, xác suất, học máy, hóa.
    #[test]
    fn common_formulas_are_drawn() {
        for latex in [
            r"\mathbb{E}[X \mid \mathcal{G}] = \int_\Omega X \, dP",
            r"\lim_{x \to 0} \frac{\sin x}{x} = 1",
            r"\sqrt[3]{x^2 + 1} \le \left( \frac{a}{b} \right)^n",
            r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}",
            r"\begin{bmatrix} 1 & \cdots & 0 \\ \vdots & \ddots & \vdots \end{bmatrix}",
            r"\begin{aligned} a &= b \\ &= c \end{aligned}",
            r"\hat{\theta} = \arg\max_\theta \sum_{i=1}^n \log p(x_i \mid \theta)",
            r"\overline{A \cup B} = \overline{A} \cap \overline{B}",
            r"\nabla \cdot \mathbf{E} = \frac{\rho}{\varepsilon_0}",
            r"\forall \epsilon > 0\ \exists \delta : |x - a| < \delta \Rightarrow |f(x) - L| < \epsilon",
            r"A \xrightarrow{f} B \hookrightarrow C",
            r"\underbrace{a + b}_{n} \quad \overbrace{c}^{k} \quad \vec{v} \quad \cancel{x}",
            r"\boxed{E = mc^2} \quad \color{red}{x}",
            r"\ce{2H2 + O2 -> 2H2O}",
        ] {
            assert!(draw(latex, true, LOOK).is_some(), "{latex}");
        }
    }
}
