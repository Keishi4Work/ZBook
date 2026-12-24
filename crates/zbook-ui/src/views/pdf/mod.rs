//! Màn hình đọc PDF (07 mục 7). Bố cục có trước, ảnh tới sau: trang chưa vẽ là khung trống đúng cỡ nên không nhảy.

mod cache;
mod geometry;
mod select;
mod source;
mod status;

pub use cache::{Key, LIMIT, PageCache};
pub use geometry::{Pages, ViewAnchor, fit_zoom, step_zoom};
pub use select::{Selection, hit, line_rects, selected_text};
pub use source::{
    CharBox, OpenError, PageRequest, PageSize, PageStrip, PageText, PdfSource, STRIP, Urgency,
};

use super::placeholder::{ContentProvider, Placeholders, TabContent};
use crate::actions::{
    PDF, PdfCopy, PdfEnd, PdfFit, PdfLineDown, PdfLineUp, PdfScreenDown, PdfScreenUp, PdfStart,
    PdfZoomIn, PdfZoomOut,
};
use crate::model::Models;
use crate::service::{PaperTheme, PdfItem};
use crate::strings as s;
use crate::theme::tokens::text;
use crate::theme::{StyledExt, metrics, theme, tokens};
use gpui::{
    App, AppContext, Bounds, ClipboardItem, Context, Corners, FocusHandle, Hsla,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Point, Render,
    RenderImage, ScrollDelta, ScrollEvent, Size, StatefulInteractiveElement, Styled, Task, Window,
    accesskit::Role, canvas, div, fill, point, prelude::FluentBuilder, px, relative, size,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use zbook_core::workspace::{Tab, TabKind};
use zbook_core::{DocId, PageIx};

/// Đổi zoom hay bề rộng xong bấy lâu mới vẽ nét lại; trong lúc đó phóng ảnh cũ.
const SHARPEN_AFTER: Duration = Duration::from_millis(120);
/// Số dải đưa lên GPU trong một khung hình, để việc nạp texture không làm khựng.
const NEW_STRIPS_PER_FRAME: usize = 2;
/// Hằng số thời gian của cuộn bằng con lăn, tính bằng giây.
const GLIDE: f64 = 0.06;

/// Mở tab PDF bằng [`PdfView`], loại tab khác vẫn là khung chờ.
pub struct PdfContent {
    source: Rc<dyn PdfSource>,
    cache: Rc<RefCell<PageCache>>,
}

impl PdfContent {
    pub fn new(source: Rc<dyn PdfSource>) -> Self {
        Self {
            source,
            cache: Rc::new(RefCell::new(PageCache::new(LIMIT))),
        }
    }
}

impl ContentProvider for PdfContent {
    fn open(&self, tab: Tab, models: &Models, window: &mut Window, cx: &mut App) -> TabContent {
        let TabKind::Pdf(doc) = tab.kind else {
            return Placeholders.open(tab, models, window, cx);
        };
        let (source, cache) = (self.source.clone(), self.cache.clone());
        let body = cx.new(|cx| PdfView::new(tab, doc, models.clone(), source, cache, cx));
        let status = cx.new(|cx| status::Status::new(body.clone(), cx));
        TabContent {
            focus: body.read(cx).focus.clone(),
            status: status.into(),
            body: body.into(),
        }
    }
}

enum Load {
    Loading,
    Ready,
    Failed(OpenError),
}

struct Pending {
    urgency: Urgency,
    _task: Task<()>,
}

pub struct PdfView {
    tab: Tab,
    doc: DocId,
    models: Models,
    source: Rc<dyn PdfSource>,
    cache: Rc<RefCell<PageCache>>,
    focus: FocusHandle,
    load: Load,
    sizes: Vec<PageSize>,
    /// `None`: vừa bề rộng.
    zoom: Option<f32>,
    /// Điểm nằm giữa vùng nhìn.
    center: ViewAnchor,
    /// Trang cần đưa lên mép trên; chờ tới khi biết chiều cao vùng nhìn.
    jump: Option<PageIx>,
    /// Dời ngang so với chính giữa, khi trang rộng hơn pane.
    pan: f64,
    /// Quãng con lăn còn phải trôi.
    glide: f64,
    glided_at: Option<Instant>,
    /// Hướng cuộn gần nhất, để vẽ trước đúng phía.
    down: bool,
    view: Bounds<Pixels>,
    pages: Pages,
    laid_zoom: f32,
    sharpen: Option<Task<()>>,
    pending: HashMap<Key, Pending>,
    failed: HashSet<Key>,
    /// Ảnh có mặt ở khung hình trước, tức đã nằm trên GPU.
    painted: HashSet<gpui::ImageId>,
    /// `None` bên trong: trang chưa có chữ.
    texts: HashMap<PageIx, Option<PageText>>,
    text_tasks: HashMap<PageIx, Task<()>>,
    selection: Option<Selection>,
    selecting: bool,
    _open: Task<()>,
}

/// Thứ sẽ vẽ trong một khung hình.
struct Frame {
    pages: Vec<PageFrame>,
    marks: Vec<Bounds<Pixels>>,
}

struct PageFrame {
    bounds: Bounds<Pixels>,
    strips: Vec<(Bounds<Pixels>, Arc<RenderImage>)>,
}

impl PdfView {
    fn new(
        tab: Tab,
        doc: DocId,
        models: Models,
        source: Rc<dyn PdfSource>,
        cache: Rc<RefCell<PageCache>>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&models.library, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.layout, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.prefs, |_, _, cx| cx.notify()).detach();
        let item = models.library.read(cx).pdf(doc);
        let jump = item.and_then(|p| p.last_page);
        let path = item.map(|p| p.path.clone()).unwrap_or_default();
        let opened = source.open(doc, path, None, cx);
        let open = cx.spawn(async move |this, cx| {
            let result = opened.await;
            this.update(cx, |this, cx| {
                this.load = match result {
                    Ok(sizes) => {
                        this.sizes = sizes;
                        Load::Ready
                    }
                    Err(error) => Load::Failed(error),
                };
                cx.notify();
            })
            .ok();
        });
        Self {
            tab,
            doc,
            models,
            source,
            cache,
            focus: cx.focus_handle(),
            load: Load::Loading,
            sizes: Vec::new(),
            zoom: None,
            center: ViewAnchor::START,
            jump: Some(jump.unwrap_or(PageIx(0))),
            pan: 0.0,
            glide: 0.0,
            glided_at: None,
            down: true,
            view: Bounds::default(),
            pages: Pages::new(&[], 1.0, 0.0),
            laid_zoom: 0.0,
            sharpen: None,
            pending: HashMap::new(),
            failed: HashSet::new(),
            painted: HashSet::new(),
            texts: HashMap::new(),
            text_tasks: HashMap::new(),
            selection: None,
            selecting: false,
            _open: open,
        }
    }

    fn item<'a>(&self, cx: &'a App) -> Option<&'a PdfItem> {
        self.models.library.read(cx).pdf(self.doc)
    }

    fn width(&self, cx: &App) -> f32 {
        self.models.layout.read(cx).content_width(self.tab.id)
    }

    /// Trang đang xem.
    pub fn page(&self) -> PageIx {
        let half = self.height() / 2.0;
        let at = self.pages.offset(self.center);
        self.jump
            .or_else(|| self.pages.main_page(at - half, at + half))
            .unwrap_or(self.center.page)
    }

    pub fn page_count(&self) -> u32 {
        self.sizes.len() as u32
    }

    pub fn zoom(&self, cx: &App) -> f32 {
        self.zoom.unwrap_or_else(|| {
            let range = metrics::PAPER_ZOOM;
            fit_zoom(&self.sizes, self.width(cx), metrics::PAPER_MARGIN, range)
        })
    }

    /// `None`: vừa bề rộng. Dòng ở giữa vùng đọc đứng yên.
    pub fn set_zoom(&mut self, zoom: Option<f32>, cx: &mut Context<Self>) {
        let steps = &metrics::PDF_ZOOMS;
        self.zoom = zoom.map(|z| z.clamp(steps[0], steps[steps.len() - 1]));
        cx.notify();
    }

    pub fn step_zoom(&mut self, up: bool, cx: &mut Context<Self>) {
        let next = step_zoom(self.zoom(cx), up, &metrics::PDF_ZOOMS);
        self.set_zoom(Some(next), cx);
    }

    /// Đưa đầu trang lên mép trên.
    pub fn go_to(&mut self, page: PageIx, cx: &mut Context<Self>) {
        self.jump = Some(PageIx(page.0.min(self.page_count().saturating_sub(1))));
        self.glide = 0.0;
        cx.notify();
    }

    pub fn turn(&mut self, by: i32, cx: &mut Context<Self>) {
        self.go_to(PageIx(self.page().0.saturating_add_signed(by)), cx);
    }

    /// Cuộn trôi: con lăn và phím. Tắt chuyển động thì tới ngay.
    fn glide_by(&mut self, dy: f64, cx: &mut Context<Self>) {
        if cx.reduce_motion() {
            return self.scroll_by(dy, cx);
        }
        // Đảo chiều thì bỏ phần còn dở, để trang nghe theo tay ngay.
        if self.glide * dy < 0.0 {
            self.glide = 0.0;
        }
        self.glide += dy;
        cx.notify();
    }

    fn scroll_by(&mut self, dy: f64, cx: &mut Context<Self>) {
        self.move_by(dy);
        cx.notify();
    }

    fn move_by(&mut self, dy: f64) {
        if self.sizes.is_empty() || dy == 0.0 {
            return;
        }
        self.settle_jump();
        self.down = dy > 0.0;
        let at = self.pages.offset(self.center) + dy;
        self.center = self
            .pages
            .anchor(self.pages.clamp_center(at, self.height()));
    }

    fn height(&self) -> f64 {
        f64::from(f32::from(self.view.size.height))
    }

    fn settle_jump(&mut self) {
        if let Some((top, _)) = self.jump.take().and_then(|p| self.pages.row(p)) {
            let gap = f64::from(metrics::PAPER_GAP);
            self.center = self.pages.anchor(top - gap + self.height() / 2.0);
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(metrics::PDF_LINE));
        let (dx, dy) = (
            -f64::from(f32::from(delta.x)),
            -f64::from(f32::from(delta.y)),
        );
        if event.modifiers.control {
            let zoom = self.zoom(cx) * (-dy / 400.0).exp() as f32;
            return self.set_zoom(Some(zoom), cx);
        }
        self.pan -= dx;
        match event.delta {
            // Bàn di chuột đã có quán tính riêng.
            ScrollDelta::Pixels(_) => {
                self.glide = 0.0;
                self.scroll_by(dy, cx);
            }
            ScrollDelta::Lines(_) => self.glide_by(dy, cx),
        }
    }

    fn screen(&self) -> f64 {
        (self.height() - f64::from(metrics::PDF_OVERLAP)).max(f64::from(metrics::PDF_LINE))
    }

    /// Vẽ lại ở khung hình sau. Không gọi `notify` ngay vì đang giữa lúc dựng khung.
    fn again(window: &Window, cx: &Context<Self>) {
        let this = cx.weak_entity();
        window.on_next_frame(move |_, cx| {
            this.update(cx, |_, cx| cx.notify()).ok();
        });
    }

    /// Đặt lại bố cục theo cỡ pane và zoom, giữ điểm đọc.
    fn lay_out(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        let zoom = self.zoom(cx);
        self.view = bounds;
        if zoom != self.laid_zoom {
            let first = self.laid_zoom == 0.0;
            self.laid_zoom = zoom;
            self.pages = Pages::new(&self.sizes, f64::from(zoom), f64::from(metrics::PAPER_GAP));
            if !first {
                self.sharpen = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SHARPEN_AFTER).await;
                    this.update(cx, |this, cx| {
                        this.sharpen = None;
                        cx.notify();
                    })
                    .ok();
                }));
            }
        }
        self.settle_jump();
        let at = self.pages.offset(self.center);
        self.center = self
            .pages
            .anchor(self.pages.clamp_center(at, self.height()));
    }

    fn advance_glide(&mut self, window: &Window, cx: &Context<Self>) {
        if self.glide == 0.0 {
            self.glided_at = None;
            return;
        }
        let now = cx.background_executor().now();
        // Khung đầu chưa có mốc: tính như một khung 60 Hz.
        let dt = self
            .glided_at
            .map_or(1.0 / 60.0, |t| (now - t).as_secs_f64());
        self.glided_at = Some(now);
        let step = if self.glide.abs() < 0.5 {
            self.glide
        } else {
            self.glide * (1.0 - (-dt / GLIDE).exp())
        };
        self.glide -= step;
        self.move_by(step);
        Self::again(window, cx);
    }

    fn prepare(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Frame {
        let before = self.page();
        self.lay_out(bounds, cx);
        self.advance_glide(window, cx);
        if self.page() != before {
            // Thanh dưới đã dựng xong với số trang cũ.
            Self::again(window, cx);
        }
        let paper = self.models.prefs.read(cx).paper(theme(cx).dark);
        let scale = f64::from(window.scale_factor());
        let height = self.height();
        let top = self.pages.offset(self.center) - height / 2.0;
        let visible = self.pages.visible(top, top + height);

        let mut wanted = HashSet::new();
        let focused = self.focus.contains_focused(window, cx);
        let urgency = if focused {
            Urgency::Focused
        } else {
            Urgency::Visible
        };
        let mut frame = Frame {
            pages: Vec::new(),
            marks: Vec::new(),
        };
        let mut painted = HashSet::new();
        let mut budget = NEW_STRIPS_PER_FRAME;
        for page in visible.clone().map(PageIx) {
            let Some(at) = self.page_box(page, scale) else {
                continue;
            };
            let key = self.key(page, at.width, paper);
            self.request(
                key,
                at.height,
                (top, height),
                scale,
                urgency,
                &mut wanted,
                cx,
            );
            let whole = at.bounds(at.top, at.height, scale);
            let strips = self.strips(key, &at, scale, &mut budget, &mut painted);
            frame.pages.push(PageFrame {
                bounds: whole,
                strips,
            });
            self.load_text(page, cx);
            frame.marks.extend(self.marks(page, whole));
        }
        // Một màn hình kế tiếp theo hướng cuộn.
        let next = if self.down {
            top + height
        } else {
            top - height
        };
        for page in self.pages.visible(next, next + height).map(PageIx) {
            if visible.contains(&page.0) {
                continue;
            }
            if let Some(at) = self.page_box(page, scale) {
                let key = self.key(page, at.width, paper);
                let ahead = Urgency::Ahead;
                self.request(
                    key,
                    at.height,
                    (next, height),
                    scale,
                    ahead,
                    &mut wanted,
                    cx,
                );
            }
        }
        // Trang lướt qua: rút yêu cầu còn trong hàng đợi.
        self.pending.retain(|key, _| wanted.contains(key));
        if budget == 0 {
            Self::again(window, cx);
        }
        self.painted = painted;
        frame
    }

    fn key(&self, page: PageIx, width: u32, paper: PaperTheme) -> Key {
        Key {
            doc: self.doc,
            page,
            width,
            paper,
        }
    }

    /// Vị trí trang, làm tròn về pixel thiết bị để chữ không bị nhòe.
    fn page_box(&mut self, page: PageIx, scale: f64) -> Option<PageBox> {
        let size = *self.sizes.get(page.0 as usize)?;
        let (row, _) = self.pages.row(page)?;
        let zoom = f64::from(self.laid_zoom);
        let width = (f64::from(size.width) * zoom * scale).round().max(1.0);
        let tall = (width * f64::from(size.height) / f64::from(size.width)).round();
        let view_w = f64::from(f32::from(self.view.size.width)) * scale;
        let spare = ((width - view_w) / 2.0).max(0.0) / scale;
        self.pan = self.pan.clamp(-spare, spare);
        let scroll = self.pages.offset(self.center) - self.height() / 2.0;
        let origin = self.view.origin;
        Some(PageBox {
            left: (f64::from(f32::from(origin.x)) * scale
                + (view_w - width) / 2.0
                + self.pan * scale)
                .round(),
            top: ((f64::from(f32::from(origin.y)) + row - scroll) * scale).round(),
            width: width as u32,
            height: tall.max(1.0) as u32,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn request(
        &mut self,
        key: Key,
        tall: u32,
        (from, height): (f64, f64),
        scale: f64,
        urgency: Urgency,
        wanted: &mut HashSet<Key>,
        cx: &mut Context<Self>,
    ) {
        if self.sharpen.is_some() || self.failed.contains(&key) {
            return;
        }
        wanted.insert(key);
        let Some((top, _)) = self.pages.row(key.page) else {
            return;
        };
        let count = tall.div_ceil(STRIP);
        let strip = |y: f64| ((y - top) * scale / f64::from(STRIP)).max(0.0);
        let first = (strip(from).floor() as u32).min(count.saturating_sub(1));
        let last = (strip(from + height).ceil() as u32).clamp(first + 1, count);
        let cache = self.cache.borrow();
        if (first..last).all(|i| cache.has(key, i)) {
            return;
        }
        drop(cache);
        // Đang chờ ở mức thấp hơn thì gửi lại cho kịp.
        if (self.pending.get(&key)).is_some_and(|p| p.urgency as u8 <= urgency as u8) {
            return;
        }
        let request = PageRequest {
            page: key.page,
            width: key.width,
            height: tall,
            strips: first..last,
            paper: key.paper,
            urgency,
        };
        let drawn = self.source.render(self.doc, request, cx);
        let task = cx.spawn(async move |this, cx| {
            let result = drawn.await;
            this.update(cx, |this, cx| {
                this.pending.remove(&key);
                match result {
                    Ok(strips) if !strips.is_empty() => {
                        let dropped = this.cache.borrow_mut().insert(key, strips);
                        for image in dropped {
                            cx.drop_image(image, None);
                        }
                    }
                    // Không xin lại mãi một trang vẽ hỏng.
                    _ => {
                        this.failed.insert(key);
                    }
                }
                cx.notify();
            })
            .ok();
        });
        self.pending.insert(
            key,
            Pending {
                urgency,
                _task: task,
            },
        );
    }

    /// Dải ảnh của một trang: bản thay thế nằm dưới, bản đúng nét đè lên.
    fn strips(
        &self,
        key: Key,
        at: &PageBox,
        scale: f64,
        budget: &mut usize,
        painted: &mut HashSet<gpui::ImageId>,
    ) -> Vec<(Bounds<Pixels>, Arc<RenderImage>)> {
        let mut cache = self.cache.borrow_mut();
        let view_top = f64::from(f32::from(self.view.origin.y)) * scale;
        let view_end = view_top + self.height() * scale;
        let mut place = |from: Key, cache: &mut PageCache| {
            let ratio = f64::from(at.width) / f64::from(from.width);
            let mut missing = false;
            let mut out = Vec::new();
            for strip in cache.strips(from) {
                let tall = f64::from(i32::from(strip.image.size(0).height)) * ratio;
                let top = at.top + f64::from(strip.index * STRIP) * ratio;
                if top + tall <= view_top || top >= view_end {
                    continue;
                }
                let id = strip.image.id;
                if !self.painted.contains(&id) {
                    if *budget == 0 {
                        missing = true;
                        continue;
                    }
                    *budget -= 1;
                }
                painted.insert(id);
                out.push((
                    Bounds::new(
                        point(device(at.left, scale), device(top, scale)),
                        size(device(f64::from(at.width), scale), device(tall, scale)),
                    ),
                    strip.image,
                ));
            }
            (out, missing || !covers(cache, from, at, view_top, view_end))
        };
        let (sharp, incomplete) = place(key, &mut cache);
        let mut out = Vec::new();
        if incomplete && let Some(other) = cache.stand_in(key) {
            out = place(other, &mut cache).0;
        }
        out.extend(sharp);
        out
    }

    fn load_text(&mut self, page: PageIx, cx: &mut Context<Self>) {
        if self.texts.contains_key(&page) || self.text_tasks.contains_key(&page) {
            return;
        }
        let text = self.source.text(self.doc, page, cx);
        let task = cx.spawn(async move |this, cx| {
            let text = text.await.ok().flatten();
            this.update(cx, |this, cx| {
                this.text_tasks.remove(&page);
                this.texts.insert(page, text);
                cx.notify();
            })
            .ok();
        });
        self.text_tasks.insert(page, task);
    }

    fn marks(&self, page: PageIx, whole: Bounds<Pixels>) -> Vec<Bounds<Pixels>> {
        let (Some(selection), Some(Some(text))) = (self.selection, self.texts.get(&page)) else {
            return Vec::new();
        };
        let Some(range) = selection.on_page(page, text.chars.len() as u32) else {
            return Vec::new();
        };
        line_rects(text, range)
            .into_iter()
            .map(|r| on_page(r, whole))
            .collect()
    }

    /// Ký tự gần con trỏ nhất.
    fn position_at(
        &mut self,
        at: Point<Pixels>,
        scale: f64,
    ) -> Option<zbook_core::anchor::TextPos> {
        let scroll = self.pages.offset(self.center) - self.height() / 2.0;
        let y = scroll + f64::from(f32::from(at.y - self.view.origin.y));
        let page = self.pages.anchor(y).page;
        let whole = {
            let b = self.page_box(page, scale)?;
            b.bounds(b.top, b.height, scale)
        };
        let unit = |v: Pixels, from: Pixels, len: Pixels| {
            (f32::from(v - from) / f32::from(len).max(1.0)).clamp(0.0, 1.0)
        };
        let text = self.texts.get(&page)?.as_ref()?;
        let ch = hit(
            text,
            [
                unit(at.x, whole.origin.x, whole.size.width),
                unit(at.y, whole.origin.y, whole.size.height),
            ],
            f32::from(whole.size.width) / f32::from(whole.size.height).max(1.0),
        )?;
        Some(zbook_core::anchor::TextPos { page, ch })
    }

    pub fn selected_text(&self) -> Option<String> {
        let text = selected_text(self.selection?, |page| {
            self.texts.get(&page).and_then(Option::as_ref)
        });
        (!text.is_empty()).then_some(text)
    }

    fn message(&self, error: &OpenError, cx: &App) -> impl IntoElement + use<> {
        let t = theme(cx);
        let (title, detail) = match error {
            OpenError::Missing => (
                s::FILE_MISSING,
                self.item(cx).map(|p| p.path.display().to_string().into()),
            ),
            OpenError::NeedsPassword => (s::PDF_LOCKED, None),
            OpenError::WrongPassword => (s::PDF_WRONG_PASSWORD, None),
            OpenError::Broken(why) => (s::PDF_BROKEN, Some(why.clone())),
        };
        div()
            .size_full()
            .v_stack()
            .items_center()
            .justify_center()
            .child(
                div()
                    .max_w(px(metrics::MESSAGE_W))
                    .v_stack()
                    .items_center()
                    .child(div().text(text::NOTE_H2).child(title))
                    .children(
                        detail.map(|d: gpui::SharedString| {
                            div().text_color(t.text_secondary).child(d)
                        }),
                    ),
            )
    }
}

/// Trang trên màn hình, theo pixel thiết bị.
struct PageBox {
    left: f64,
    top: f64,
    width: u32,
    height: u32,
}

impl PageBox {
    fn bounds(&self, top: f64, height: u32, scale: f64) -> Bounds<Pixels> {
        Bounds::new(
            point(device(self.left, scale), device(top, scale)),
            Size {
                width: device(f64::from(self.width), scale),
                height: device(f64::from(height), scale),
            },
        )
    }
}

fn device(v: f64, scale: f64) -> Pixels {
    px((v / scale) as f32)
}

/// Cache có đủ dải cho phần trang đang nhìn thấy.
fn covers(cache: &PageCache, key: Key, at: &PageBox, from: f64, to: f64) -> bool {
    let strip = f64::from(STRIP);
    let count = at.height.div_ceil(STRIP);
    let first = ((from - at.top) / strip).floor().max(0.0) as u32;
    let last = (((to - at.top) / strip).ceil().max(0.0) as u32).min(count);
    (first..last).all(|i| cache.has(key, i))
}

fn on_page(r: [f32; 4], whole: Bounds<Pixels>) -> Bounds<Pixels> {
    let x = |v: f32| whole.origin.x + whole.size.width * v;
    let y = |v: f32| whole.origin.y + whole.size.height * v;
    Bounds::from_corners(point(x(r[0]), y(r[1])), point(x(r[2]), y(r[3])))
}

fn paper_bg(paper: PaperTheme) -> Hsla {
    match paper {
        PaperTheme::Original => tokens::paper::original_bg(),
        PaperTheme::Soft => tokens::paper::soft_bg(),
        PaperTheme::Dark => tokens::paper::dark_bg(),
    }
}

impl Render for PdfView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let (sunken, edge, read, selection) =
            (t.bg_sunken, t.border_subtle, t.read, t.accent.opacity(0.25));
        let bg = paper_bg(self.models.prefs.read(cx).paper(t.dark));
        let ranges = self.item(cx).map(|p| p.read.clone()).unwrap_or_default();
        let total = self.page_count().max(1) as f32;
        let view = cx.entity();
        let paint = move |_: Bounds<Pixels>, frame: Frame, window: &mut Window, _: &mut App| {
            for page in frame.pages {
                window.paint_quad(fill(page.bounds.dilate(px(1.0)), edge));
                window.paint_quad(fill(page.bounds, bg));
                for (bounds, image) in page.strips {
                    let square = Corners::default();
                    if let Err(error) = window.paint_image(bounds, bounds, square, image, 0, false)
                    {
                        eprintln!("zbook: không đưa được ảnh trang lên màn hình: {error}");
                    }
                }
            }
            for mark in frame.marks {
                window.paint_quad(fill(mark, selection));
            }
        };
        div()
            .id("pdf")
            .role(Role::Document)
            .aria_label(self.models.library.read(cx).tab_title(self.tab.kind))
            .key_context(PDF)
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(sunken)
            .on_action(cx.listener(|v, _: &PdfZoomIn, _, cx| v.step_zoom(true, cx)))
            .on_action(cx.listener(|v, _: &PdfZoomOut, _, cx| v.step_zoom(false, cx)))
            .on_action(cx.listener(|v, _: &PdfFit, _, cx| v.set_zoom(None, cx)))
            .on_action(
                cx.listener(|v, _: &PdfLineUp, _, cx| {
                    v.glide_by(-f64::from(metrics::PDF_LINE), cx)
                }),
            )
            .on_action(
                cx.listener(|v, _: &PdfLineDown, _, cx| {
                    v.glide_by(f64::from(metrics::PDF_LINE), cx)
                }),
            )
            .on_action(cx.listener(|v, _: &PdfScreenUp, _, cx| v.glide_by(-v.screen(), cx)))
            .on_action(cx.listener(|v, _: &PdfScreenDown, _, cx| v.glide_by(v.screen(), cx)))
            .on_action(cx.listener(|v, _: &PdfStart, _, cx| v.go_to(PageIx(0), cx)))
            .on_action(cx.listener(|v, _: &PdfEnd, _, cx| {
                v.glide = 0.0;
                v.scroll_by(v.pages.total, cx);
            }))
            .on_action(cx.listener(|v, _: &PdfCopy, _, cx| {
                if let Some(text) = v.selected_text() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }))
            .on_scroll_wheel(cx.listener(Self::on_scroll))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, event: &gpui::MouseDownEvent, window, cx| {
                    let at = v.position_at(event.position, f64::from(window.scale_factor()));
                    v.selection = match (v.selection, at) {
                        (Some(old), Some(head)) if event.modifiers.shift => {
                            Some(Selection { head, ..old })
                        }
                        (_, at) => at.map(Selection::at),
                    };
                    v.selecting = at.is_some();
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|v, event: &gpui::MouseMoveEvent, window, cx| {
                if !v.selecting {
                    return;
                }
                if event.pressed_button != Some(MouseButton::Left) {
                    v.selecting = false;
                    return;
                }
                let head = v.position_at(event.position, f64::from(window.scale_factor()));
                if let (Some(selection), Some(head)) = (&mut v.selection, head) {
                    selection.head = head;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|v, _: &gpui::MouseUpEvent, _, _| v.selecting = false),
            )
            .map(|d| match &self.load {
                Load::Loading => d,
                Load::Failed(error) => d.child(self.message(error, cx)),
                Load::Ready => d
                    .child(
                        canvas(
                            move |bounds, window, cx| {
                                view.update(cx, |v, cx| v.prepare(bounds, window, cx))
                            },
                            paint,
                        )
                        .size_full(),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .right_0()
                            .w(px(metrics::READ_MAP_W))
                            .children(ranges.into_iter().map(move |r| {
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .top(relative(r.start as f32 / total))
                                    .h(relative((r.end - r.start) as f32 / total))
                                    .bg(read)
                            })),
                    ),
            })
    }
}
