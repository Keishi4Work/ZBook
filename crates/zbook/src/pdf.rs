//! Nối [`PdfView`](zbook_ui::views::pdf::PdfView) với luồng `pdf-render`.

use crate::library::quotes::capture;
use crate::log::Log;
use gpui::{App, AppContext, RenderImage, SharedString, Task};
use image::{Frame, RgbaImage};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use zbook_core::anchor::{LinkTarget, TextPos, first_ink, resolve};
use zbook_core::{DocId, PageIx};
use zbook_ingest::View;
use zbook_pdf::{
    Bitmap, DrawMark, OutlineItem, PaperTone, Priority, RenderSpec, RenderThread, Strip,
};
use zbook_store::Connection;
use zbook_store::mark::{Mark, MarkKind};
use zbook_store::page::{DocTexts, PageState};
use zbook_store::{Error, Reply, Store, doc, mark, note, now_ms, page};
use zbook_ui::model::search::QuotePlace;
use zbook_ui::service::PaperTheme;
use zbook_ui::theme::tokens::paper;
use zbook_ui::views::pdf::{
    Heading, Highlight, MAX_REQUEST_PIXELS, OpenError, PageRequest, PageSize, PageStrip, PageText,
    PdfSource, QuoteMark, STRIP, Urgency,
};

const _: () = assert!(MAX_REQUEST_PIXELS as u64 <= zbook_pdf::MAX_FULL_PIXELS);

/// Trang đã làm PDFium sập nhiều lần, trong app hay trong worker: không vẽ tới khi người dùng bấm "Thử lại"
/// (07 mục 5.1).
#[derive(Clone, Default)]
pub struct BlockedPages(Arc<Mutex<HashSet<(DocId, PageIx)>>>);

impl BlockedPages {
    pub fn add(&self, doc: DocId, pages: impl IntoIterator<Item = PageIx>) {
        lock(&self.0).extend(pages.into_iter().map(|page| (doc, page)));
    }

    fn has(&self, doc: DocId, page: PageIx) -> bool {
        lock(&self.0).contains(&(doc, page))
    }

    fn remove(&self, doc: DocId, page: PageIx) -> bool {
        lock(&self.0).remove(&(doc, page))
    }

    /// File đã thay bằng bản khác.
    pub fn clear(&self, doc: DocId) {
        lock(&self.0).retain(|(d, _)| *d != doc);
    }
}

/// Trang vẽ bằng PDFium, chữ và highlight lấy từ kho.
pub struct Pdfium {
    /// `Err`: lý do không chạy được luồng vẽ, hoặc đã đóng.
    thread: RefCell<Result<RenderThread, SharedString>>,
    store: Store,
    ingest: Arc<dyn Reading>,
    /// Mật khẩu đã mở được file, chỉ giữ tới khi tắt app.
    passwords: Arc<Mutex<HashMap<DocId, String>>>,
    blocked: BlockedPages,
    /// Highlight đã xóa trong phiên này, để hoàn tác đúng nguyên trạng.
    removed: Arc<Mutex<HashMap<String, Mark>>>,
}

/// Việc đọc chữ ở nền, chạy song song với việc vẽ trang.
pub trait Reading: Send + Sync {
    /// Trang đang xem ở mỗi pane.
    fn set_views(&self, views: Vec<View>);
    /// Đọc lại một file đang khóa hoặc bị coi là hỏng. Không chờ gì.
    fn reopen(self: Arc<Self>, doc: DocId, password: Option<String>);
}

impl Pdfium {
    /// `marker`: xem [`RenderThread::start`]. Dấu của lần chạy trước còn thì ghi vào kho, nên gọi trước khi mở cửa
    /// sổ. Luồng vẽ không chạy được thì tab PDF báo lý do, phần còn lại của app vẫn dùng được.
    pub fn start(
        marker: &Path,
        store: Store,
        blocked: BlockedPages,
        log: &Log,
        ingest: Arc<dyn Reading>,
    ) -> Self {
        if let Some(DrawMark { doc, page }) = zbook_pdf::take_mark(marker) {
            log.line(&format!("lần trước tắt khi đang vẽ PDF {doc:?}, {page:?}"));
            if let Some(page) = page
                && let Err(e) = store.user(move |c| doc::add_crash(c, doc, page)).recv()
            {
                log.line(&format!("ghi trang làm sập app: {e}"));
            }
        }
        let thread = RenderThread::start(marker).map_err(|e| {
            log.line(&format!("luồng vẽ PDF: {e}"));
            e.to_string().into()
        });
        Self {
            thread: RefCell::new(thread),
            store,
            ingest,
            passwords: Arc::default(),
            blocked,
            removed: Arc::default(),
        }
    }

    /// Vẽ nhỏ trang đầu của một file, sau mọi trang người dùng đang xem. `None`: file có mật khẩu, trang bị chặn, hoặc
    /// cao hơn `tallest` lần bề rộng.
    pub async fn first_page(
        self: Rc<Self>,
        doc: DocId,
        path: PathBuf,
        width: u32,
        tallest: f32,
    ) -> anyhow::Result<Option<Bitmap>> {
        let page = PageIx(0);
        if self.blocked.has(doc, page) {
            return Ok(None);
        }
        let opened = match &*self.thread.borrow() {
            Ok(thread) => thread.open(doc, path, None),
            Err(_) => return Ok(None),
        };
        let layout = match opened.recv().await {
            Ok(layout) => layout,
            Err(zbook_pdf::Error::PasswordRequired) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let first = layout.pages.first();
        if first.is_none_or(|p| p.height > p.width * tallest) {
            return Ok(None);
        }
        let spec = RenderSpec {
            page,
            width,
            strip: None,
        };
        let drawn = match &*self.thread.borrow() {
            Ok(thread) => thread.render(doc, spec, Priority::Thumbnail),
            Err(_) => return Ok(None),
        };
        Ok(Some(drawn.recv().await?.bitmap))
    }

    /// Mật khẩu đã mở được file này trong phiên này.
    pub fn password(&self, doc: DocId) -> Option<String> {
        lock(&self.passwords).get(&doc).cloned()
    }

    /// Dừng luồng vẽ. Gọi trước khi đóng kho.
    pub fn close(&self) {
        *self.thread.borrow_mut() = Err("đã đóng".into());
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
        let typed = password.is_some();
        let password = password.or_else(|| lock(&self.passwords).get(&doc).cloned());
        let ticket = match &*self.thread.borrow() {
            Ok(thread) => thread.open(doc, path, password.clone()),
            Err(why) => return Task::ready(Err(OpenError::Broken(why.clone()))),
        };
        let pages = self.store.read(move |conn| doc::blocked_pages(conn, doc));
        let blocked = self.blocked.clone();
        let (passwords, ingest) = (self.passwords.clone(), self.ingest.clone());
        cx.background_spawn(async move {
            // Đọc hỏng thì cứ vẽ: dấu của luồng vẽ vẫn ghi lại nếu trang làm sập lần nữa.
            if let Ok(pages) = pages.await {
                blocked.add(doc, pages);
            }
            let layout = ticket.recv().await.map_err(|e| match e {
                zbook_pdf::Error::NotFound => OpenError::Missing,
                // Không gõ gì mà sai là mật khẩu đã nhớ của lần trước
                zbook_pdf::Error::WrongPassword if !typed => OpenError::NeedsPassword,
                zbook_pdf::Error::WrongPassword => OpenError::WrongPassword,
                zbook_pdf::Error::PasswordRequired => OpenError::NeedsPassword,
                zbook_pdf::Error::Broken(why) => OpenError::Broken(why.into()),
                other => OpenError::Broken(other.to_string().into()),
            })?;
            // Cả khi dùng mật khẩu đã nhớ: file vừa gỡ rồi thêm lại thì việc nền chưa biết mật khẩu
            if let Some(password) = password {
                lock(&passwords).insert(doc, password.clone());
                ingest.reopen(doc, Some(password));
            }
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
        if self.blocked.has(doc, page) {
            return Task::ready(Err(anyhow::anyhow!("trang từng làm sập app")));
        }
        let thread = self.thread.borrow();
        let thread = match &*thread {
            Ok(thread) => thread,
            Err(why) => return Task::ready(Err(anyhow::anyhow!("{why}"))),
        };
        let part = thread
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
        let ticket = thread.render(doc, spec, priority);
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

    fn set_views(&self, views: Vec<(DocId, PageIx)>) {
        let views = views.into_iter().map(|(doc, page)| View { doc, page });
        self.ingest.set_views(views.collect());
    }

    fn retry_page(&self, doc: DocId, page: PageIx) {
        if self.blocked.remove(doc, page) {
            // Ghi hỏng thì lần mở app sau hỏi lại, không mất gì.
            drop(
                self.store
                    .user(move |conn| doc::clear_crash(conn, doc, page)),
            );
        }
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

    fn quotes(&self, doc: DocId, cx: &App) -> Task<anyhow::Result<Vec<QuoteMark>>> {
        reply(self.store.read(move |conn| quote_marks(conn, doc)), cx)
    }

    fn reopen(&self, doc: DocId) {
        let password = lock(&self.passwords).get(&doc).cloned();
        self.ingest.clone().reopen(doc, password);
    }

    fn outline(&self, doc: DocId, cx: &App) -> Task<anyhow::Result<Option<Vec<Heading>>>> {
        let json = reply(self.store.read(move |conn| page::outline(conn, doc)), cx);
        cx.background_spawn(async move {
            let Some(json) = json.await? else {
                return Ok(None);
            };
            let items: Vec<OutlineItem> = serde_json::from_str(&json)?;
            let heading = |item: OutlineItem| Heading {
                title: item.title.into(),
                level: item.level,
                page: item.page,
                y: item.y.unwrap_or(0.0),
            };
            Ok(Some(items.into_iter().map(heading).collect()))
        })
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
                .read(move |conn| capture(conn, doc, (start, end)))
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
    let (start, end) = found.passage().unwrap_or((a.start, a.end));
    Highlight {
        id: mark.uuid.clone().into(),
        start,
        end,
        color: mark.color.unwrap_or(0),
    }
}

/// Các đoạn của PDF đã trích vào ghi chú. Cũng như highlight, đoạn không còn thấy thì giữ chỗ cũ.
fn quote_marks(conn: &Connection, id: DocId) -> zbook_store::Result<Vec<QuoteMark>> {
    let Some(doc) = doc::get(conn, id)? else {
        return Ok(Vec::new());
    };
    let texts = DocTexts::new(conn, id)?;
    // Ghi chú viết trước lần thay file còn mang hash cũ
    let mut links = Vec::new();
    for hash in doc::old_hashes(conn, id)?.into_iter().chain([doc.hash]) {
        let found = note::backlinks(conn, hash.prefix())?;
        links.extend(found.into_iter().map(|l| (hash.prefix(), l)));
    }
    // Liên kết đứng một mình hay của khối "Từ AI" thì không phải trích dẫn
    links.retain(|(_, l)| !l.anchor.quote.is_empty());
    links.sort_by_key(|(_, l)| l.anchor.start.page);
    let marks = links.into_iter().map(|(doc_prefix, l)| {
        let a = l.anchor;
        let found = resolve(&texts, a.start, a.end, a.text_rev, &a.quote, "", "");
        let (start, end) = found.passage().unwrap_or((a.start, a.end));
        let start = first_ink(&texts, start, end);
        QuoteMark {
            note: l.note,
            quote: QuotePlace {
                link: LinkTarget {
                    doc_prefix,
                    start: a.start,
                    end: a.end,
                    text_rev: a.text_rev,
                },
                line: l.line,
            },
            start,
            end,
        }
    });
    Ok(marks.collect())
}

/// GPUI nhận BGRA, đúng thứ tự PDFium vẽ ra.
pub(crate) fn texture(part: Bitmap) -> anyhow::Result<Arc<RenderImage>> {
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
