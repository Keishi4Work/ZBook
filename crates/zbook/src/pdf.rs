//! Nối [`PdfView`](zbook_ui::views::pdf::PdfView) với luồng `pdf-render`.

use gpui::{App, AppContext, RenderImage, Task};
use image::{Frame, RgbaImage};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use zbook_core::anchor::{Anchor, Resolved, TextPos, resolve};
use zbook_core::{DocId, PageIx};
use zbook_pdf::{Bitmap, PaperTone, Priority, RenderSpec, RenderThread, Strip};
use zbook_store::mark::{Mark, MarkKind};
use zbook_store::page::{DocTexts, PageState};
use zbook_store::{Error, Reply, Store, doc, mark, now_ms, page};
use zbook_ui::service::PaperTheme;
use zbook_ui::theme::tokens::paper;
use zbook_ui::views::pdf::{
    Highlight, MAX_REQUEST_PIXELS, OpenError, PageRequest, PageSize, PageStrip, PageText,
    PdfSource, STRIP, Urgency,
};

const _: () = assert!(MAX_REQUEST_PIXELS as u64 <= zbook_pdf::MAX_FULL_PIXELS);

/// Trang vẽ bằng PDFium, chữ và highlight lấy từ kho.
pub struct Pdfium {
    thread: RenderThread,
    store: Store,
    /// Highlight đã xóa trong phiên này, để hoàn tác đúng nguyên trạng.
    removed: Arc<Mutex<HashMap<String, Mark>>>,
}

impl Pdfium {
    /// `marker`: xem [`RenderThread::start`].
    pub fn start(marker: &Path, store: Store) -> std::io::Result<Self> {
        Ok(Self {
            thread: RenderThread::start(marker)?,
            store,
            removed: Arc::default(),
        })
    }
}

/// Chờ kho trả lời ngoài luồng giao diện. Lệnh đã vào hàng đợi từ trước đó, nên các lệnh ghi giữ đúng thứ tự bấm.
fn reply<T: Send + 'static>(reply: Reply<T>, cx: &App) -> Task<anyhow::Result<T>> {
    cx.background_spawn(async move { Ok(reply.await?) })
}

impl PdfSource for Pdfium {
    fn open(
        &self,
        doc: DocId,
        path: PathBuf,
        password: Option<String>,
        cx: &App,
    ) -> Task<Result<Vec<PageSize>, OpenError>> {
        let ticket = self.thread.open(doc, path, password);
        cx.background_spawn(async move {
            let layout = ticket.recv().await.map_err(|e| match e {
                zbook_pdf::Error::NotFound => OpenError::Missing,
                zbook_pdf::Error::WrongPassword => OpenError::WrongPassword,
                zbook_pdf::Error::PasswordRequired => OpenError::NeedsPassword,
                other => OpenError::Broken(other.to_string().into()),
            })?;
            Ok(layout
                .pages
                .iter()
                .map(|p| PageSize {
                    width: p.width,
                    height: p.height,
                })
                .collect())
        })
    }

    fn render(
        &self,
        doc: DocId,
        request: PageRequest,
        cx: &App,
    ) -> Task<anyhow::Result<Vec<PageStrip>>> {
        let PageRequest {
            page,
            width,
            height,
            strips,
            ..
        } = request;
        let part = self
            .thread
            .prefers_strips(doc, page, width, height)
            .then(|| Strip {
                y: strips.start * STRIP,
                height: (strips.end * STRIP).min(height) - strips.start * STRIP,
            });
        let spec = RenderSpec {
            page,
            width,
            strip: part,
        };
        let priority = match request.urgency {
            Urgency::Focused => Priority::Focused,
            Urgency::Visible => Priority::Visible,
            Urgency::Ahead => Priority::Ahead,
        };
        let (tone, paper) = tone(request.paper);
        let ticket = self.thread.render(doc, spec, priority);
        cx.background_spawn(async move {
            let mut drawn = ticket.recv().await?;
            drawn.bitmap.recolor(tone);
            drawn.bitmap.lift_paper(paper);
            let first = drawn.y / STRIP;
            (first..)
                .zip(drawn.bitmap.split(STRIP))
                .map(|(index, part)| {
                    Ok(PageStrip {
                        index,
                        image: texture(part)?,
                    })
                })
                .collect()
        })
    }

    fn text(&self, doc: DocId, at: PageIx, cx: &App) -> Task<anyhow::Result<Option<PageText>>> {
        let found = self.store.read(move |conn| {
            if let Some((text, boxes)) = page::text_and_geom(conn, doc, at)? {
                return Ok(Some(PageText {
                    chars: text.text.chars().collect(),
                    boxes,
                }));
            }
            // Đã thử hết cách mà không đọc được: coi như trang chỉ có hình, đừng bắt người dùng chờ.
            let failed = page::info(conn, doc, at)?.is_some_and(|p| p.state == PageState::Failed);
            Ok(failed.then(PageText::default))
        });
        reply(found, cx)
    }

    fn highlights(&self, doc: DocId, cx: &App) -> Task<anyhow::Result<Vec<Highlight>>> {
        let marks = self.store.read(move |conn| {
            let texts = DocTexts::new(conn, doc)?;
            let marks = mark::list(conn, doc)?;
            Ok(marks
                .iter()
                .filter(|m| m.kind == MarkKind::Highlight)
                .map(|m| located(m, &texts))
                .collect())
        });
        reply(marks, cx)
    }

    fn add_highlight(
        &self,
        doc: DocId,
        start: TextPos,
        end: TextPos,
        color: u8,
        cx: &App,
    ) -> Task<anyhow::Result<Highlight>> {
        let store = self.store.clone();
        cx.background_spawn(async move {
            let anchor = store
                .read(move |conn| {
                    let hash = doc::get(conn, doc)?.ok_or(Error::NotFound("PDF"))?.hash;
                    Anchor::capture(&DocTexts::new(conn, doc)?, hash, start, end)
                        .ok_or(Error::NotFound("đoạn chữ vừa chọn"))
                })
                .await?;
            let mark = store
                .user(move |conn| {
                    mark::add(conn, MarkKind::Highlight, &anchor, Some(color), now_ms())
                })
                .await?;
            Ok(Highlight {
                id: mark.uuid.into(),
                start,
                end,
                color,
            })
        })
    }

    fn recolor_highlight(&self, id: &str, color: u8, cx: &App) -> Task<anyhow::Result<()>> {
        let id = id.to_owned();
        let done = self
            .store
            .user(move |conn| mark::set_color(conn, &id, Some(color)));
        reply(done, cx)
    }

    fn remove_highlight(&self, id: &str, cx: &App) -> Task<anyhow::Result<()>> {
        let (id, removed) = (id.to_owned(), self.removed.clone());
        let done = self.store.user(move |conn| {
            let mark = mark::remove(conn, &id)?;
            lock(&removed).insert(id, mark);
            Ok(())
        });
        reply(done, cx)
    }

    fn restore_highlight(&self, id: &str, cx: &App) -> Task<anyhow::Result<()>> {
        let (id, removed) = (id.to_owned(), self.removed.clone());
        let done = self.store.user(move |conn| {
            // Màu có thể đã đổi trước khi xóa: lấy bản trong kho, không lấy bản trên màn hình. Không bỏ khỏi
            // danh sách, vì cả lô vẫn có thể commit hỏng và người dùng sẽ bấm lại.
            let mark = lock(&removed)
                .get(&id)
                .cloned()
                .ok_or(Error::NotFound("highlight vừa xóa"))?;
            mark::restore(conn, &mark)
        });
        reply(done, cx)
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Vị trí hiện tại của highlight. Chữ của trang đã đổi (OCR lại) thì tìm lại đoạn; không thấy thì giữ chỗ cũ,
/// không bao giờ giấu dấu của người dùng.
fn located(mark: &Mark, texts: &DocTexts<'_>) -> Highlight {
    let a = &mark.anchor;
    let found = resolve(
        texts, a.start, a.end, a.text_rev, &a.quote, &a.before, &a.after,
    );
    let (start, end) = match found {
        Resolved::Exact { start, end } | Resolved::Moved { start, end, .. } => (start, end),
        Resolved::PageOnly(_) => (a.start, a.end),
    };
    Highlight {
        id: mark.uuid.clone().into(),
        start,
        end,
        color: mark.color.unwrap_or(0),
    }
}

/// GPUI nhận BGRA, đúng thứ tự PDFium vẽ ra.
fn texture(part: Bitmap) -> anyhow::Result<Arc<RenderImage>> {
    let buffer = RgbaImage::from_raw(part.width, part.height, part.data)
        .ok_or_else(|| anyhow::anyhow!("dải ảnh sai cỡ"))?;
    Ok(Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
}

/// Phép đổi màu, và màu giấy sau khi đổi.
fn tone(theme: PaperTheme) -> (PaperTone, [u8; 3]) {
    let rgb = |c: gpui::Hsla| {
        let c = c.to_rgb();
        [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8)
    };
    match theme {
        PaperTheme::Original => (PaperTone::Original, rgb(paper::original_bg())),
        PaperTheme::Soft => {
            let paper = rgb(paper::soft_bg());
            (PaperTone::Soft { paper }, paper)
        }
        PaperTheme::Dark => {
            let paper = rgb(paper::dark_bg());
            let ink = rgb(paper::dark_text());
            (PaperTone::Dark { paper, ink }, paper)
        }
    }
}

#[cfg(test)]
mod tests;
