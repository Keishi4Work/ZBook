//! Một file PDF đang mở.

use crate::bitmap::{Bitmap, GrayImage};
use crate::engine;
use crate::error::{Error, Result};
use crate::geometry::{Coverage, Frame};
use crate::reader::BlockReader;
use crate::text::{LINE_HYPHEN, PageExtract, RawChar, StyleRun, assemble};
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashSet;
use std::fs::File;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;
use zbook_core::PageIx;

/// Trên mức này không vẽ cả trang một lần, chỉ vẽ dải nhìn thấy (07 mục 7.1).
pub const MAX_FULL_PIXELS: u64 = 12_000_000;
/// Trang mở sẵn để vẽ các dải liền nhau không phải phân tích lại nội dung. Hai là đủ cho hai pane.
const OPEN_PAGES: usize = 2;
const MAX_OUTLINE_ITEMS: usize = 20_000;
const MAX_OUTLINE_DEPTH: u8 = 32;
const MAX_FORM_DEPTH: u8 = 4;
/// Cạnh dài của trang ở 200 dpi không vượt số này: nhiều bản quét khai khổ trang theo pixel, tức gấp vài lần A4.
const OCR_MAX_SIDE_AT_200: f32 = 3500.0;

/// Cỡ trang theo point, sau khi xoay và cắt CropBox.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}

/// Một dòng mục lục, xếp phẳng theo thứ tự đọc.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutlineItem {
    pub title: String,
    /// Cấp, từ 0.
    pub level: u8,
    pub page: Option<PageIx>,
    /// Vị trí trong trang, 0 là mép trên, 1 là mép dưới. `None`: đầu trang.
    pub y: Option<f32>,
}

/// Dải ngang cần vẽ, theo pixel của ảnh cả trang.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Strip {
    pub y: u32,
    pub height: u32,
}

/// Cỡ ảnh khi vẽ trang rộng `width` pixel.
pub fn pixel_size(page: PageSize, width: u32) -> (u32, u32) {
    let height = (f64::from(width) * f64::from(page.height) / f64::from(page.width)).round();
    (width.max(1), (height as u32).max(1))
}

pub fn needs_strips(width: u32, height: u32) -> bool {
    u64::from(width) * u64::from(height) > MAX_FULL_PIXELS
}

/// File PDF mở chỉ đọc. Trên Windows, app khác vẫn đổi tên hay xóa được file trong lúc này.
pub struct PdfFile {
    /// Bỏ trước `doc`, và cả hai chỉ được bỏ khi đang giữ khóa: xem `Drop`.
    pages: RefCell<Vec<(i32, PdfPage<'static>)>>,
    doc: Option<PdfDocument<'static>>,
}

impl PdfFile {
    pub fn open(path: &Path, password: Option<&str>) -> Result<Self> {
        Self::from_file(File::open(path)?, password)
    }

    pub fn from_file(file: File, password: Option<&str>) -> Result<Self> {
        let held = engine::lock();
        let doc = engine::pdfium(&held)?
            .load_pdf_from_reader(BlockReader::new(file), password)
            .map_err(|e| Error::from_open(e, password.is_some()))?;
        if doc.pages().is_empty() {
            drop(doc);
            return Err(Error::Broken("không có trang nào".into()));
        }
        Ok(Self {
            pages: RefCell::default(),
            doc: Some(doc),
        })
    }

    fn doc(&self) -> &PdfDocument<'static> {
        self.doc.as_ref().expect("chỉ rỗng trong Drop")
    }

    pub fn page_count(&self) -> u32 {
        let _held = engine::lock();
        self.doc().pages().len() as u32
    }

    /// Cỡ mọi trang, không phải nạp nội dung trang. Trang hỏng thì lấy cỡ A4 để bố cục không vỡ.
    pub fn page_sizes(&self) -> Vec<PageSize> {
        let _held = engine::lock();
        let pages = self.doc().pages();
        pages
            .as_range()
            .map(|i| match pages.page_size(i) {
                Ok(r) if r.width().value > 0.0 && r.height().value > 0.0 => PageSize {
                    width: r.width().value,
                    height: r.height().value,
                },
                _ => PageSize {
                    width: 595.0,
                    height: 842.0,
                },
            })
            .collect()
    }

    /// Mục lục có sẵn trong file. Phải nạp từng trang đích để biết vị trí, nên chỉ gọi ở worker.
    pub fn outline(&self) -> Vec<OutlineItem> {
        let _held = engine::lock();
        let mut out = Vec::new();
        let mut frames: Vec<Option<Option<Frame>>> = vec![None; self.doc().pages().len() as usize];
        // Danh sách trong file có thể trỏ vòng, nên nhớ mục đã đi qua.
        let mut seen = HashSet::new();
        let mut stack: Vec<(PdfBookmark<'_>, u8)> = self
            .doc()
            .bookmarks()
            .root()
            .map(|b| (b, 0))
            .into_iter()
            .collect();
        while let Some((mark, level)) = stack.pop() {
            if out.len() >= MAX_OUTLINE_ITEMS || !seen.insert(mark.clone()) {
                continue;
            }
            let title: String = mark
                .title()
                .unwrap_or_default()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .nfc()
                .collect();
            let dest = mark.destination();
            let page = dest
                .as_ref()
                .and_then(|d| d.page_index().ok())
                .filter(|&i| i >= 0);
            let y = dest.as_ref().zip(page).and_then(|(dest, page)| {
                let top = match dest.view_settings().ok()? {
                    PdfDestinationViewSettings::SpecificCoordinatesAndZoom(_, y, _) => y?,
                    PdfDestinationViewSettings::FitPageHorizontallyToWindow(y)
                    | PdfDestinationViewSettings::FitBoundsHorizontallyToWindow(y) => y?,
                    PdfDestinationViewSettings::FitPageToRectangle(r) => r.top(),
                    _ => return None,
                };
                let frame = (*frames.get_mut(page as usize)?.get_or_insert_with(|| {
                    self.doc()
                        .pages()
                        .get(page)
                        .ok()
                        .and_then(|p| frame_of(&p).ok())
                }))?;
                // Điểm đích là mép trên của khung nhìn; trên trang xoay thì lấy góc trái của nó.
                Some(frame.map(frame.left, top.value).1.clamp(0.0, 1.0))
            });
            if let Some(next) = mark.next_sibling() {
                stack.push((next, level));
            }
            if let Some(child) = mark.first_child().filter(|_| level < MAX_OUTLINE_DEPTH) {
                stack.push((child, level + 1));
            }
            if !title.is_empty() {
                out.push(OutlineItem {
                    title,
                    level,
                    page: page.map(|i| PageIx(i as u32)),
                    y,
                });
            }
        }
        out
    }

    /// Chữ, tọa độ và số liệu của một trang.
    pub fn extract(&self, page: PageIx) -> Result<PageExtract> {
        Ok(self.read(page, false)?.0)
    }

    /// Như [`Self::extract`], kèm cỡ chữ và chữ đậm. Chậm hơn, nên chỉ dùng khi cần nhận tiêu đề.
    pub fn extract_styled(&self, page: PageIx) -> Result<(PageExtract, Vec<StyleRun>)> {
        self.read(page, true)
    }

    fn read(&self, page: PageIx, styled: bool) -> Result<(PageExtract, Vec<StyleRun>)> {
        let _held = engine::lock();
        let page = self.load(page)?;
        let frame = frame_of(&page)?;
        let content = PageContent::of(&page, &frame);

        let text = page.text()?;
        let chars = text.chars();
        let mut raw = Vec::with_capacity(chars.len());
        let mut high = None;
        let mut font_names: Vec<String> = Vec::new();
        let (mut words, mut invisible) = (0u32, 0u32);
        let mut in_word = false;
        let mut style = (0.0, false);
        for c in chars.iter() {
            let generated = c.is_generated().unwrap_or(false);
            let Some(ch) = decode(c.unicode_value(), generated, &mut high) else {
                continue;
            };
            let rect = if generated {
                None
            } else {
                char_rect(&c, &frame)
            };
            // Font và kiểu vẽ hỏi một lần mỗi từ: gọi cho từng ký tự làm chậm gấp đôi mà không biết thêm gì.
            let starts_word = !in_word && !ch.is_whitespace() && !generated;
            in_word = !ch.is_whitespace() && ch != LINE_HYPHEN;
            if starts_word {
                words += 1;
                if matches!(
                    c.render_mode(),
                    Ok(PdfPageTextRenderMode::Invisible | PdfPageTextRenderMode::InvisibleClipping)
                ) {
                    invisible += 1;
                }
                let name = c.font_name();
                let name = strip_subset(&name);
                if styled {
                    style = (c.scaled_font_size().value.abs(), is_bold(name));
                }
                if !name.is_empty() && !font_names.iter().any(|n| n == name) {
                    font_names.push(name.to_owned());
                }
            }
            raw.push(RawChar { ch, rect, style });
        }
        let (text, geom, styles) = assemble(raw);
        let extract = PageExtract {
            text,
            geom,
            font_names,
            image_coverage: content.coverage,
            invisible_text: words > 0 && (invisible * 2 > words || content.image_over_text),
        };
        Ok((extract, styles))
    }

    /// Vẽ cả trang rộng `width` pixel. Vượt [`MAX_FULL_PIXELS`] thì báo [`Error::TooLarge`]: dùng [`Self::render_strip`].
    pub fn render(&self, page: PageIx, width: u32) -> Result<Bitmap> {
        let _held = engine::lock();
        let page = self.load(page)?;
        let (w, h) = pixel_size(size_of(&page), width);
        if needs_strips(w, h) {
            return Err(Error::TooLarge);
        }
        draw(&page, (w, h), Strip { y: 0, height: h }, true)
    }

    /// Vẽ một dải của trang rộng `width` pixel. Dải thò ra ngoài trang thì bị cắt bớt.
    pub fn render_strip(&self, page: PageIx, width: u32, strip: Strip) -> Result<Bitmap> {
        let _held = engine::lock();
        let page = self.load(page)?;
        let (w, h) = pixel_size(size_of(&page), width);
        let y = strip.y.min(h - 1);
        let height = strip.height.clamp(1, h - y);
        if needs_strips(w, height) {
            return Err(Error::TooLarge);
        }
        draw(&page, (w, h), Strip { y, height }, true)
    }

    /// Ảnh xám cho OCR, không vẽ chú thích. Trang khai khổ quá lớn được thu về cỡ tương đương A4 đến A3.
    pub fn render_gray(&self, page: PageIx, dpi: u32) -> Result<GrayImage> {
        let _held = engine::lock();
        let page = self.load(page)?;
        let PageSize { width, height } = size_of(&page);
        let scale = dpi as f32 / 72.0;
        let cap = OCR_MAX_SIDE_AT_200 * dpi as f32 / 200.0;
        let scale = scale.min(cap / width.max(height));
        let size = (
            (width * scale).round().max(1.0) as u32,
            (height * scale).round().max(1.0) as u32,
        );
        Ok(draw(
            &page,
            size,
            Strip {
                y: 0,
                height: size.1,
            },
            false,
        )?
        .to_gray())
    }

    /// Trang đang mở, lấy lại nếu vừa dùng.
    fn load(&self, page: PageIx) -> Result<std::cell::Ref<'_, PdfPage<'static>>> {
        let index = i32::try_from(page.0).map_err(|_| Error::NoSuchPage(page.0))?;
        {
            let mut pages = self.pages.borrow_mut();
            if let Some(at) = pages.iter().position(|(i, _)| *i == index) {
                pages[..=at].rotate_right(1);
            } else {
                let loaded = self.doc().pages().get(index).map_err(|e| match e {
                    PdfiumError::PageIndexOutOfBounds => Error::NoSuchPage(page.0),
                    e => e.into(),
                })?;
                pages.truncate(OPEN_PAGES - 1);
                pages.insert(0, (index, loaded));
            }
        }
        Ok(std::cell::Ref::map(self.pages.borrow(), |p| &p[0].1))
    }
}

impl Drop for PdfFile {
    fn drop(&mut self) {
        let _held = engine::lock();
        self.pages.get_mut().clear();
        self.doc = None;
    }
}

fn size_of(page: &PdfPage<'_>) -> PageSize {
    PageSize {
        width: page.width().value.max(1.0),
        height: page.height().value.max(1.0),
    }
}

fn is_bold(font: &str) -> bool {
    let font = font.to_lowercase();
    ["bold", "black", "heavy", "demi"]
        .iter()
        .any(|w| font.contains(w))
}

fn draw(
    page: &PdfPage<'_>,
    (width, full_height): (u32, u32),
    strip: Strip,
    annotations: bool,
) -> Result<Bitmap> {
    // PDFium nhận cỡ ảnh là `i32` và cần chỗ cho `rộng × 4`.
    if width > 60_000 || full_height > 1_000_000 {
        return Err(Error::TooLarge);
    }
    let mut data = vec![0; width as usize * strip.height as usize * 4];
    {
        let mut target = PdfBitmap::from_bytes(
            width as i32,
            strip.height as i32,
            PdfBitmapFormat::BGRA,
            &mut data,
        )?;
        let config = PdfRenderConfig::new()
            .set_fixed_size(width as i32, full_height as i32)
            .set_origin(0, -(strip.y as i32))
            .render_annotations(annotations)
            // Mặc định pdfium-render bắt PDFium ghi RGBA, đảo đỏ với xanh so với `BGRA` ở trên
            .set_reverse_byte_order(false)
            .set_clear_color(PdfColor::WHITE);
        page.render_into_bitmap_with_config(&mut target, &config)?;
    }
    Ok(Bitmap {
        width,
        height: strip.height,
        data,
    })
}

fn frame_of(page: &PdfPage<'_>) -> Result<Frame> {
    let b = page.boundaries().bounding()?.bounds;
    let quarter_turns = match page.rotation()? {
        PdfPageRenderRotation::None => 0,
        PdfPageRenderRotation::Degrees90 => 1,
        PdfPageRenderRotation::Degrees180 => 2,
        PdfPageRenderRotation::Degrees270 => 3,
    };
    Ok(Frame {
        left: b.left().value,
        bottom: b.bottom().value,
        right: b.right().value,
        top: b.top().value,
        quarter_turns,
    })
}

/// Hộp "lỏng" (cao bằng cả dòng) để vùng bôi đen đều nhau; font khai sai cỡ thì dùng hộp khít.
fn char_rect(c: &PdfPageTextChar<'_>, frame: &Frame) -> Option<[f32; 4]> {
    let solid = |r: &PdfRect| r.width().value > 0.0 && r.height().value > 0.0;
    let loose = c.loose_bounds().ok();
    let r = loose
        .filter(solid)
        .or_else(|| c.tight_bounds().ok())
        .or(loose)?;
    Some(frame.map_rect(
        r.left().value,
        r.bottom().value,
        r.right().value,
        r.top().value,
    ))
}

/// Mã PDFium trả về thành ký tự. Trên Windows ký tự ngoài BMP tới thành hai nửa UTF-16.
fn decode(value: u32, generated: bool, high: &mut Option<u32>) -> Option<char> {
    match value {
        // Font không có bảng Unicode cho ký hiệu này: giữ dấu vết để chấm lớp chữ hỏng.
        0 => (!generated).then_some('\u{fffd}'),
        0xD800..=0xDBFF => {
            *high = Some(value);
            None
        }
        0xDC00..=0xDFFF => {
            let high = high.take()?;
            char::from_u32(0x10000 + ((high - 0xD800) << 10) + (value - 0xDC00))
        }
        v => char::from_u32(v),
    }
}

/// `ABCDEF+.VnTime` thành `.VnTime`.
fn strip_subset(name: &str) -> &str {
    match name.split_once('+') {
        Some((tag, rest)) if tag.len() == 6 && tag.bytes().all(|b| b.is_ascii_uppercase()) => rest,
        _ => name,
    }
}

struct PageContent {
    coverage: f32,
    /// Có ảnh phủ gần kín trang được vẽ sau chữ, nên người đọc không thấy lớp chữ.
    image_over_text: bool,
}

impl PageContent {
    fn of(page: &PdfPage<'_>, frame: &Frame) -> Self {
        let mut all = Coverage::new();
        let mut seen_text = false;
        let mut image_over_text = false;
        for object in page.objects().iter() {
            seen_text |= object.object_type() == PdfPageObjectType::Text;
            let mut one = Coverage::new();
            if add_images(
                &object,
                PdfMatrix::IDENTITY,
                frame,
                0,
                &mut [&mut all, &mut one],
            ) {
                image_over_text |= seen_text && one.ratio() > 0.8;
            }
        }
        Self {
            coverage: all.ratio(),
            image_over_text,
        }
    }
}

/// Cộng mọi ảnh trong `object`, kể cả ảnh nằm trong form lồng nhau. Trả về có ảnh nào không.
fn add_images(
    object: &PdfPageObject<'_>,
    to_page: PdfMatrix,
    frame: &Frame,
    depth: u8,
    targets: &mut [&mut Coverage; 2],
) -> bool {
    if object.object_type() == PdfPageObjectType::Image {
        let Ok(b) = object.bounds() else { return false };
        let b = b.transform(to_page);
        let r = frame.map_rect(
            b.left().value,
            b.bottom().value,
            b.right().value,
            b.top().value,
        );
        targets.iter_mut().for_each(|t| t.add(r));
        return true;
    }
    let Some(form) = object
        .as_x_object_form_object()
        .filter(|_| depth < MAX_FORM_DEPTH)
    else {
        return false;
    };
    let Ok(own) = form.matrix() else { return false };
    let to_page = own.multiply(to_page);
    let mut any = false;
    for i in form.as_range() {
        if let Ok(child) = form.get(i) {
            any |= add_images(&child, to_page, frame, depth + 1, targets);
        }
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subset_prefix() {
        assert_eq!(strip_subset("ABCDEF+.VnTime"), ".VnTime");
        assert_eq!(strip_subset("A+B"), "A+B");
        assert_eq!(strip_subset("VNI-Times"), "VNI-Times");
    }

    #[test]
    fn surrogate_pairs_join() {
        let mut high = None;
        assert_eq!(decode(0xD835, false, &mut high), None);
        assert_eq!(decode(0xDC00, false, &mut high), Some('\u{1D400}'));
        assert_eq!(decode(0x1EBF, false, &mut high), Some('ế'));
        assert_eq!(decode(0, false, &mut high), Some('\u{fffd}'));
        assert_eq!(decode(0, true, &mut high), None);
    }

    #[test]
    fn strips_only_for_huge_pages() {
        let a4 = PageSize {
            width: 595.0,
            height: 842.0,
        };
        assert_eq!(pixel_size(a4, 1190), (1190, 1684));
        assert!(!needs_strips(2900, 4104));
        assert!(needs_strips(3000, 4245));
    }
}
