//! Nối [`PdfView`](zbook_ui::views::pdf::PdfView) với luồng `pdf-render`.

use gpui::{App, AppContext, RenderImage, Task};
use image::{Frame, RgbaImage};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use zbook_core::{DocId, PageIx};
use zbook_pdf::{Bitmap, Error, PaperTone, Priority, RenderSpec, RenderThread, Strip};
use zbook_ui::service::PaperTheme;
use zbook_ui::theme::tokens::paper;
use zbook_ui::views::pdf::{
    OpenError, PageRequest, PageSize, PageStrip, PageText, PdfSource, STRIP, Urgency,
};

pub struct Pdfium {
    thread: Rc<RenderThread>,
}

impl Pdfium {
    pub fn start(marker: &Path) -> std::io::Result<Self> {
        Ok(Self {
            thread: Rc::new(RenderThread::start(marker)?),
        })
    }
}

impl PdfSource for Pdfium {
    fn open(
        &self,
        doc: DocId,
        path: PathBuf,
        password: Option<String>,
        cx: &App,
    ) -> Task<Result<Vec<PageSize>, OpenError>> {
        let locked = password.is_some();
        let ticket = self.thread.open(doc, path, password);
        cx.background_spawn(async move {
            let layout = ticket.recv().await.map_err(|e| match e {
                Error::NotFound => OpenError::Missing,
                Error::Password if locked => OpenError::WrongPassword,
                Error::Password => OpenError::NeedsPassword,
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
        let tone = tone(request.paper);
        let ticket = self.thread.render(doc, spec, priority);
        cx.background_spawn(async move {
            let mut drawn = ticket.recv().await?;
            drawn.bitmap.recolor(tone);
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

    /// Chữ do worker trích vào `text.db` (07 mục 5.1); nối khi app dùng `zbook-store`.
    fn text(&self, _: DocId, _: PageIx, _: &App) -> Task<anyhow::Result<Option<PageText>>> {
        Task::ready(Ok(None))
    }
}

/// GPUI nhận BGRA, đúng thứ tự PDFium vẽ ra.
fn texture(part: Bitmap) -> anyhow::Result<Arc<RenderImage>> {
    let buffer = RgbaImage::from_raw(part.width, part.height, part.data)
        .ok_or_else(|| anyhow::anyhow!("dải ảnh sai cỡ"))?;
    Ok(Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
}

fn tone(theme: PaperTheme) -> PaperTone {
    let rgb = |c: gpui::Hsla| {
        let c = c.to_rgb();
        [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8)
    };
    match theme {
        PaperTheme::Original => PaperTone::Original,
        PaperTheme::Soft => PaperTone::Soft {
            paper: rgb(paper::soft_bg()),
        },
        PaperTheme::Dark => PaperTone::Dark {
            paper: rgb(paper::dark_bg()),
            ink: rgb(paper::dark_text()),
        },
    }
}
