//! Màn hình đọc PDF (07 mục 7). Bố cục có trước, ảnh tới sau: trang chưa vẽ là khung trống đúng cỡ nên không nhảy.

mod bar;
mod cache;
mod geometry;
mod marks;
mod select;
mod source;
mod status;

pub use cache::{Key, LIMIT, PageCache};
pub use geometry::{Pages, ViewAnchor, fit_zoom, step_zoom};
pub use select::{Selection, hit, line_rects, selected_text};
use select::{contains, line_at, word_at};
pub use source::{
    CharBox, Highlight, OpenError, PageRequest, PageSize, PageStrip, PageText, PdfSource, STRIP,
    Urgency,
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
    App, AppContext, Bounds, Context, Corners, DispatchPhase, FocusHandle, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement,
    Pixels, Point, Render, RenderImage, ScrollDelta, ScrollEvent, SharedString,
    StatefulInteractiveElement, Styled, Task, Window, accesskit::Role, canvas, div, fill, point,
    prelude::FluentBuilder, px, relative, size,
};
use std::cell::{Cell, RefCell};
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
    /// Màu tô gần nhất, chung cho mọi tab (PDF-08).
    color: Rc<Cell<u8>>,
}

impl PdfContent {
    pub fn new(source: Rc<dyn PdfSource>) -> Self {
        Self {
            source,
            cache: Rc::new(RefCell::new(PageCache::new(LIMIT))),
            color: Rc::default(),
        }
    }
}

impl ContentProvider for PdfContent {
    fn open(&self, tab: Tab, models: &Models, window: &mut Window, cx: &mut App) -> TabContent {
        let TabKind::Pdf(doc) = tab.kind else {
            return Placeholders.open(tab, models, window, cx);
        };
        let body = cx.new(|cx| PdfView::new(tab, doc, models.clone(), self, cx));
        let status = cx.new(|cx| status::Status::new(body.clone(), cx));
        TabContent {
            focus: body.read(cx).focus.clone(),
            status: status.into(),
            body: body.into(),
        }
    }
}

enum PageChars {
    Ready(PageText),
    /// Chưa trích hoặc chưa nhận dạng xong: hỏi lại khi thư viện báo có thay đổi.
    Waiting,
    Failed,
}

impl PageChars {
    fn ready(&self) -> Option<&PageText> {
        match self {
            Self::Ready(text) => Some(text),
            _ => None,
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
    /// Chỗ vừa mở hoặc vừa nhảy tới, để biết khi nào người dùng đã đọc tiếp. `None`: đã giữ tab.
    landed: Option<ViewAnchor>,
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
    texts: HashMap<PageIx, PageChars>,
    text_tasks: HashMap<PageIx, Task<()>>,
    selection: Option<Selection>,
    selecting: bool,
    /// Con trỏ trong lúc kéo chọn, để cuộn theo khi ra khỏi mép.
    pointer: Point<Pixels>,
    dragged_at: Option<Instant>,
    /// Thanh thao tác của đoạn chọn đang hiện.
    bar: bool,
    highlights: Vec<Highlight>,
    /// Highlight đang mở thanh sửa.
    editing: Option<SharedString>,
    /// Đã xóa trong phiên này, để `Ctrl+Z`.
    removed: Vec<Highlight>,
    color: Rc<Cell<u8>>,
    /// Đang hiện câu "Trang này đang được nhận dạng chữ".
    notice: Option<Task<()>>,
    /// Số pixel thiết bị trên một pixel logic, ở khung hình gần nhất.
    scale: f64,
    _open: Task<()>,
}

/// Thứ sẽ vẽ trong một khung hình.
struct Frame {
    pages: Vec<PageFrame>,
    selecting: bool,
}

struct PageFrame {
    bounds: Bounds<Pixels>,
    /// Nằm dưới ảnh trang.
    marks: Vec<(Bounds<Pixels>, Hsla)>,
    strips: Vec<Piece>,
}

/// Một dải ảnh, chỉ hiện phần nằm trong `clip`.
struct Piece {
    clip: Bounds<Pixels>,
    bounds: Bounds<Pixels>,
    image: Arc<RenderImage>,
}

impl PdfView {
    fn new(
        tab: Tab,
        doc: DocId,
        models: Models,
        shared: &PdfContent,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&models.library, |this, _, cx| {
            this.texts.retain(|_, t| !matches!(t, PageChars::Waiting));
            cx.notify();
        })
        .detach();
        cx.observe(&models.layout, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.prefs, |_, _, cx| cx.notify()).detach();
        let item = models.library.read(cx).pdf(doc);
        let first = item.and_then(|p| p.last_page).unwrap_or(PageIx(0));
        let path = item.map(|p| p.path.clone()).unwrap_or_default();
        let source = shared.source.clone();
        let opened = source.open(doc, path, None, cx);
        let marks = source.highlights(doc, cx);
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
            let marks = marks.await;
            this.update(cx, |this, cx| {
                match marks {
                    // Đoạn vừa tô trong lúc chờ thì giữ lại.
                    Ok(marks) => {
                        for mark in std::mem::replace(&mut this.highlights, marks) {
                            this.put_highlight(mark);
                        }
                    }
                    Err(error) => eprintln!("zbook: không đọc được highlight: {error:#}"),
                }
                cx.notify();
            })
            .ok();
        });
        Self {
            tab,
            doc,
            models,
            source,
            cache: shared.cache.clone(),
            focus: cx.focus_handle(),
            load: Load::Loading,
            sizes: Vec::new(),
            zoom: None,
            center: ViewAnchor::START,
            jump: Some(first),
            landed: Some(ViewAnchor {
                page: first,
                ..ViewAnchor::START
            }),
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
            pointer: Point::default(),
            dragged_at: None,
            bar: false,
            highlights: Vec::new(),
            editing: None,
            removed: Vec::new(),
            color: shared.color.clone(),
            notice: None,
            scale: 1.0,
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
        if self.landed.is_some() {
            self.landed = Some(ViewAnchor {
                page,
                ..ViewAnchor::START
            });
        }
        cx.notify();
    }

    pub fn turn(&mut self, by: i32, cx: &mut Context<Self>) {
        let landed = self.landed;
        self.go_to(PageIx(self.page().0.saturating_add_signed(by)), cx);
        // Lật trang là đọc tiếp, không phải một cú nhảy.
        self.landed = landed;
    }

    /// Đọc quá một trang hoặc đã tô thì tab xem trước thành tab giữ lại (ui/pdf.md mục 3).
    fn keep_tab(&mut self, cx: &mut Context<Self>) {
        self.landed = None;
        let (layout, tab) = (self.models.layout.clone(), self.tab.id);
        // Có thể đang giữa lúc dựng khung hình.
        cx.defer(move |cx| layout.update(cx, |layout, cx| layout.keep(tab, cx)));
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
        self.close_bars();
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
        self.scale = f64::from(window.scale_factor());
        self.lay_out(bounds, cx);
        self.advance_glide(window, cx);
        self.follow_pointer(window, cx);
        if let Some(landed) = self.landed {
            let far = |a: ViewAnchor| f64::from(a.page.0) + a.y_frac;
            let top = self.pages.offset(self.center) - self.height() / 2.0;
            if (far(self.pages.anchor(top)) - far(landed)).abs() > 1.0 {
                self.keep_tab(cx);
            }
        }
        if self.page() != before {
            // Thanh dưới đã dựng xong với số trang cũ.
            Self::again(window, cx);
        }
        let paper = self.models.prefs.read(cx).paper(theme(cx).dark);
        let scale = self.scale;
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
            selecting: self.selecting,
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
            let whole = at.band(at.top, f64::from(at.height), scale);
            let strips = self.strips(key, &at, scale, &mut budget, &mut painted);
            self.load_text(page, cx);
            frame.pages.push(PageFrame {
                bounds: whole,
                marks: self.marks(page, whole, paper, theme(cx)),
                strips,
            });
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

    /// Dải ảnh của một trang. Chỗ chưa có bản đúng nét thì lấy bản khác phóng tạm.
    ///
    /// Ảnh trong suốt ở phần giấy nên hai bản không được chồng lên nhau: chữ sẽ đậm gấp đôi.
    fn strips(
        &self,
        key: Key,
        at: &PageBox,
        scale: f64,
        budget: &mut usize,
        painted: &mut HashSet<gpui::ImageId>,
    ) -> Vec<Piece> {
        let mut cache = self.cache.borrow_mut();
        let view_top = f64::from(f32::from(self.view.origin.y)) * scale;
        let view_end = view_top + self.height() * scale;
        let seen = |top: f64, tall: f64| top + tall > view_top && top < view_end;
        let mut admit = |image: &RenderImage| {
            if !self.painted.contains(&image.id) {
                if *budget == 0 {
                    return false;
                }
                *budget -= 1;
            }
            painted.insert(image.id);
            true
        };
        let mut out = Vec::new();
        let mut done = HashSet::new();
        for strip in cache.strips(key) {
            let tall = strip_height(&strip.image);
            let top = at.top + f64::from(strip.index * STRIP);
            if seen(top, tall) && admit(&strip.image) {
                let bounds = at.band(top, tall, scale);
                done.insert(strip.index);
                out.push(Piece {
                    clip: bounds,
                    bounds,
                    image: strip.image,
                });
            }
        }
        let gaps: Vec<_> = (0..at.height.div_ceil(STRIP))
            .filter(|i| !done.contains(i))
            .map(|i| {
                let y = i * STRIP;
                let tall = STRIP.min(at.height - y);
                (at.top + f64::from(y), f64::from(tall))
            })
            .filter(|(top, tall)| seen(*top, *tall))
            .collect();
        let Some(other) = cache.stand_in(key).filter(|_| !gaps.is_empty()) else {
            return out;
        };
        let ratio = f64::from(at.width) / f64::from(other.width);
        for strip in cache.strips(other) {
            let tall = strip_height(&strip.image) * ratio;
            let top = at.top + f64::from(strip.index * STRIP) * ratio;
            let touched: Vec<_> = gaps
                .iter()
                .filter(|(y, h)| *y < top + tall && *y + *h > top)
                .collect();
            if touched.is_empty() || !seen(top, tall) || !admit(&strip.image) {
                continue;
            }
            for (y, h) in touched {
                out.push(Piece {
                    clip: at.band(*y, *h, scale),
                    bounds: at.band(top, tall, scale),
                    image: strip.image.clone(),
                });
            }
        }
        out
    }

    fn load_text(&mut self, page: PageIx, cx: &mut Context<Self>) {
        if self.texts.contains_key(&page) || self.text_tasks.contains_key(&page) {
            return;
        }
        let text = self.source.text(self.doc, page, cx);
        let task = cx.spawn(async move |this, cx| {
            let text = match text.await {
                Ok(Some(text)) => PageChars::Ready(text),
                Ok(None) => PageChars::Waiting,
                Err(error) => {
                    eprintln!("zbook: không đọc được chữ của trang: {error:#}");
                    PageChars::Failed
                }
            };
            this.update(cx, |this, cx| {
                this.text_tasks.remove(&page);
                this.texts.insert(page, text);
                cx.notify();
            })
            .ok();
        });
        self.text_tasks.insert(page, task);
    }

    fn page_bounds(&mut self, page: PageIx) -> Option<Bounds<Pixels>> {
        let at = self.page_box(page, self.scale)?;
        Some(at.band(at.top, f64::from(at.height), self.scale))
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
    /// Một dải ngang của trang.
    fn band(&self, top: f64, height: f64, scale: f64) -> Bounds<Pixels> {
        Bounds::new(
            point(device(self.left, scale), device(top, scale)),
            size(device(f64::from(self.width), scale), device(height, scale)),
        )
    }
}

fn strip_height(image: &RenderImage) -> f64 {
    f64::from(i32::from(image.size(0).height))
}

fn device(v: f64, scale: f64) -> Pixels {
    px((v / scale) as f32)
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
        let overlay = self.bars(cx);
        let t = theme(cx);
        let (sunken, edge, read) = (t.bg_sunken, t.border_subtle, t.read);
        let bg = paper_bg(self.models.prefs.read(cx).paper(t.dark));
        let ranges = self.item(cx).map(|p| p.read.clone()).unwrap_or_default();
        let total = self.page_count().max(1) as f32;
        let view = cx.entity();
        let follow = view.clone();
        let paint = move |_: Bounds<Pixels>, frame: Frame, window: &mut Window, _: &mut App| {
            for page in frame.pages {
                window.paint_quad(fill(page.bounds.dilate(px(1.0)), edge));
                window.paint_quad(fill(page.bounds, bg));
                for (mark, color) in page.marks {
                    window.paint_quad(fill(mark, color).corner_radii(px(metrics::MARK_PAD)));
                }
                for piece in page.strips {
                    let (clip, square) = (piece.clip, Corners::default());
                    if let Err(error) =
                        window.paint_image(clip, piece.bounds, square, piece.image, 0, false)
                    {
                        eprintln!("zbook: không đưa được ảnh trang lên màn hình: {error}");
                    }
                }
            }
            if frame.selecting {
                let view = follow.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        view.update(cx, |v, cx| v.drag_to(event, cx));
                    }
                });
                let view = follow.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        view.update(cx, |v, cx| v.release(event.position, cx));
                    }
                });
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
            .on_action(cx.listener(|v, _: &PdfCopy, _, cx| v.copy(cx)))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::cancel))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .cursor_text()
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
                    )
                    .children(overlay),
            })
    }
}
