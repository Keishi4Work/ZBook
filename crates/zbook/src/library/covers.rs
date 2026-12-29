//! Bìa sách cho trang chủ: vẽ trang đầu một lần rồi giữ trong `covers/`, tên file là hash của PDF.

use super::Backend;
use super::import::mtime;
use crate::pdf::{Pdfium, texture};
use anyhow::Result;
use gpui::{App, AppContext, RenderImage, Task};
use image::{ImageFormat, RgbImage};
use std::collections::HashSet;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use zbook_core::{DocId, PageIx};
use zbook_pdf::Bitmap;
use zbook_store::doc::{self, DocState};
use zbook_store::write_atomic;

/// Đủ nét khi màn hình phóng 200%.
const WIDTH: u32 = 224;
/// Trang dài quá mức này thì không ra hình cuốn sách.
const TALLEST: f32 = 3.0;

enum Found {
    Saved(Bitmap),
    /// Chưa có: vẽ từ file này rồi ghi vào `to`.
    Draw {
        from: PathBuf,
        to: PathBuf,
    },
    Nothing,
}

pub fn load(
    backend: Arc<Backend>,
    pdf: &Rc<Pdfium>,
    id: DocId,
    cx: &App,
) -> Task<Result<Option<Arc<RenderImage>>>> {
    let pdf = pdf.clone();
    let found = cx.background_spawn(async move { find(&backend, id).await });
    cx.spawn(async move |cx| {
        let (from, to) = match found.await? {
            Found::Saved(cover) => return texture(cover).map(Some),
            Found::Nothing => return Ok(None),
            Found::Draw { from, to } => (from, to),
        };
        let Some(cover) = pdf.first_page(id, from, WIDTH, TALLEST).await? else {
            return Ok(None);
        };
        let image = cx.background_spawn(async move {
            // Không ghi được thì lần sau vẽ lại
            let _ = save(&to, &cover);
            texture(cover)
        });
        image.await.map(Some)
    })
}

async fn find(backend: &Backend, id: DocId) -> Result<Found> {
    let read = move |c: &zbook_store::Connection| {
        Ok((
            doc::get(c, id)?,
            doc::paths(c, id)?,
            doc::crash_pages(c, id)?,
        ))
    };
    let (Some(doc), paths, crashed) = backend.store.read(read).await? else {
        return Ok(Found::Nothing);
    };
    let to = dir(backend).join(format!("{}.png", hex(&doc.hash.0)));
    if let Some(saved) = std::fs::read(&to).ok().and_then(|b| decode(&b)) {
        return Ok(Found::Saved(saved));
    }
    // Trang chủ hiện ngay khi mở app, nên trang từng làm sập app dù chỉ một lần cũng không được vẽ ở đây
    if doc.state != DocState::Ok || crashed.iter().any(|(page, _)| *page == PageIx(0)) {
        return Ok(Found::Nothing);
    }
    Ok(match unchanged(paths) {
        Some(from) => Found::Draw { from, to },
        None => Found::Nothing,
    })
}

/// Chỗ mà file vẫn đúng là bản đã nhập.
pub(crate) fn unchanged(paths: Vec<doc::DocPath>) -> Option<PathBuf> {
    let same = |p: &doc::DocPath| {
        let now = std::fs::metadata(&p.path).ok().filter(|m| m.is_file());
        now.is_some_and(|m| (m.len(), mtime(&m)) == (p.size, p.mtime))
    };
    Some(paths.into_iter().find(same)?.path)
}

fn dir(backend: &Backend) -> PathBuf {
    backend.dirs.data.join("covers")
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// PDFium vẽ ra BGRA, PNG giữ RGB.
pub(crate) fn png(cover: &Bitmap) -> Result<Vec<u8>> {
    let rgb = (cover.data.as_chunks::<4>().0.iter())
        .flat_map(|p| [p[2], p[1], p[0]])
        .collect();
    let image = RgbImage::from_raw(cover.width, cover.height, rgb)
        .ok_or_else(|| anyhow::anyhow!("ảnh bìa sai cỡ"))?;
    let mut png = Vec::new();
    image.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)?;
    Ok(png)
}

fn save(to: &Path, cover: &Bitmap) -> Result<()> {
    let png = png(cover)?;
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    write_atomic(to, &png)?;
    Ok(())
}

fn decode(png: &[u8]) -> Option<Bitmap> {
    let image = image::load_from_memory_with_format(png, ImageFormat::Png).ok()?;
    let mut image = image.into_rgba8();
    image.pixels_mut().for_each(|p| p.0.swap(0, 2));
    let (width, height) = image.dimensions();
    Some(Bitmap {
        width,
        height,
        data: image.into_raw(),
    })
}

/// Xóa bìa của các PDF không còn trong project nào.
pub fn prune(backend: &Backend, keep: &HashSet<Vec<u8>>) -> Result<()> {
    let names: HashSet<String> = keep.iter().map(|h| format!("{}.png", hex(h))).collect();
    let Ok(files) = std::fs::read_dir(dir(backend)) else {
        return Ok(());
    };
    for file in files {
        let file = file?;
        if !names.contains(&*file.file_name().to_string_lossy()) {
            std::fs::remove_file(file.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_cover_comes_back_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("covers/a.png");
        let cover = Bitmap {
            width: 2,
            height: 1,
            data: vec![10, 20, 30, 255, 200, 100, 0, 255],
        };
        save(&to, &cover).unwrap();
        let back = decode(&std::fs::read(&to).unwrap()).unwrap();
        assert_eq!((back.width, back.height), (2, 1));
        assert_eq!(back.data, cover.data);
        assert!(decode(b"hong").is_none());
    }
}
