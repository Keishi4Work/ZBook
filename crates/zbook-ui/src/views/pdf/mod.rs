//! Màn hình đọc PDF (07 mục 7). Bố cục có trước, ảnh tới sau: trang chưa vẽ là khung trống đúng cỡ nên không nhảy.

mod about;
mod bar;
mod cache;
mod cards;
mod closed;
mod flash;
mod found;
mod geometry;
mod go_to;
mod hand;
mod highlights;
mod listen;
mod marks;
mod outline;
mod quotes;
mod select;
mod source;
mod status;
mod stuck;

pub use cache::{Key, LIMIT, PageCache};
pub use geometry::{Pages, ViewAnchor, fit_zoom, step_zoom};
pub use go_to::PageInput;
pub use highlights::Highlights;
pub use outline::{Heading, Outline};
pub use select::{Selection, hit, line_rects, selected_text};
use select::{contains, line_at, word_at};
pub use source::{
    CharBox, Highlight, MAX_PAGE_WIDTH, MAX_REQUEST_PIXELS, OpenError, PageRequest, PageSize,
    PageStrip, PageText, PdfSource, QuoteMark, STRIP, Urgency,
};

use super::placeholder::{ContentProvider, Placeholders, TabContent};
use crate::actions::{
    AskTyped, GoToPage, ListenBook, PDF, PdfCopy, PdfEnd, PdfFit, PdfLineDown, PdfLineUp, PdfQuote,
    PdfScreenDown, PdfScreenUp, PdfStart, PdfZoomIn, PdfZoomOut, ToggleOutline,
};
use crate::model::Models;
use crate::model::library::{Cleared, Unlocked};
use crate::service::{DocStatus, PaperTheme, PdfItem};
use crate::strings as s;
use crate::theme::tokens::space;
use crate::theme::{StyledExt, Tween, metrics, theme, tokens};
use crate::ui::{Button, Wood, wood};
use cards::Cards;
use flash::Flash;
use found::{Found, ticks, words};
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Corners, CursorStyle, DispatchPhase, Entity,
    FocusHandle, Hsla, InteractiveElement, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Point, Render, RenderImage, ScrollDelta, ScrollEvent, SharedString,
    StatefulInteractiveElement, Styled, Task, WeakEntity, Window, accesskit::Role, canvas, div,
    fill, point, prelude::FluentBuilder, px, relative, size,
};
use gpui_kit::TestSupportExt;
use hand::Hold;
use quotes::Quotes;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use stuck::Stuck;
use zbook_core::anchor::TextPos;
use zbook_core::workspace::{Tab, TabId, TabKind};
use zbook_core::{DocId, PageIx};

/// Đổi zoom hay bề rộng xong bấy lâu mới vẽ nét lại; trong lúc đó phóng ảnh cũ.
const SHARPEN_AFTER: Duration = Duration::from_millis(120);
/// Số dải đưa lên GPU trong một khung hình, để việc nạp texture không làm khựng.
const NEW_STRIPS_PER_FRAME: usize = 2;
/// Hằng số thời gian của cuộn bằng con lăn, tính bằng giây.
const GLIDE: f64 = 0.06;

/// Giữ chữ của bấy nhiêu trang quanh chỗ đọc.
const TEXT_PAGES: usize = 64;

/// Mở tab PDF bằng [`PdfView`], loại tab khác vẫn là khung chờ.
pub struct PdfContent {
    source: Rc<dyn PdfSource>,
    cache: Rc<RefCell<PageCache>>,
    /// Hai tab cùng mở một PDF thì thấy cùng một danh sách.
    highlights: RefCell<HashMap<DocId, WeakEntity<Highlights>>>,
    /// Trang đang xem ở từng tab.
    views: Rc<RefCell<Views>>,
    /// Màu tô gần nhất, chung cho mọi tab (PDF-08).
    color: Rc<Cell<u8>>,
}

#[derive(Default)]
struct Views {
    pages: HashMap<TabId, (DocId, PageIx)>,
    /// Bản đã báo cho nguồn trang.
    sent: Vec<(DocId, PageIx)>,
}

impl PdfContent {
    pub fn new(source: Rc<dyn PdfSource>) -> Self {
        Self {
            source,
            cache: Rc::new(RefCell::new(PageCache::new(LIMIT))),
            highlights: RefCell::default(),
            views: Rc::default(),
            color: Rc::default(),
        }
    }

    fn highlights(
        &self,
        doc: DocId,
        models: &Models,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Highlights> {
        let mut open = self.highlights.borrow_mut();
        open.retain(|_, marks| marks.is_upgradable());
        if let Some(marks) = open.get(&doc).and_then(WeakEntity::upgrade) {
            marks.update(cx, |marks, cx| marks.load_if_missing(window, cx));
            return marks;
        }
        let (models, source) = (models.clone(), self.source.clone());
        let marks = cx.new(|cx| Highlights::new(doc, models, source, window, cx));
        open.insert(doc, marks.downgrade());
        marks
    }
}

impl ContentProvider for PdfContent {
    fn open(&self, tab: Tab, models: &Models, window: &mut Window, cx: &mut App) -> TabContent {
        let TabKind::Pdf(doc) = tab.kind else {
            return Placeholders.open(tab, models, window, cx);
        };
        let highlights = self.highlights(doc, models, window, cx);
        let body =
            cx.new(|cx| PdfView::new(tab, doc, models.clone(), self, highlights, window, cx));
        let status = cx.new(|cx| status::Status::new(body.clone(), cx));
        TabContent {
            focus: body.read(cx).focus.clone(),
            status: status.into(),
            body: body.into(),
        }
    }
}

/// Chỗ cần đưa vào vùng nhìn; chờ tới khi biết chiều cao vùng nhìn.
#[derive(Clone, Copy)]
enum Jump {
    /// Lên mép trên vùng nhìn.
    Top(ViewAnchor),
    /// Như `Top`, chừa một khe phía trên cho dễ nhìn.
    Under(ViewAnchor),
    /// Vào giữa vùng nhìn.
    Center(ViewAnchor),
    /// Chữ này phải nhìn thấy được. Phải cuộn thì đặt nó ở chừng này chiều cao vùng nhìn.
    Char(TextPos, f64),
}

impl Jump {
    fn page(self) -> PageIx {
        match self {
            Self::Top(at) | Self::Under(at) | Self::Center(at) => at.page,
            Self::Char(at, _) => at.page,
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
    /// Đường dẫn và trạng thái file ở lần xem thư viện gần nhất.
    path: PathBuf,
    link: [u8; 8],
    status: DocStatus,
    load: Load,
    sizes: Vec<PageSize>,
    /// `None`: vừa bề rộng.
    zoom: Option<f32>,
    /// Điểm nằm giữa vùng nhìn.
    center: ViewAnchor,
    jump: Option<Jump>,
    /// Chỗ khớp cần tới khi trang của nó nạp chữ xong.
    seeking: Option<(TextPos, f64)>,
    /// Chỗ đang đọc trước khi xem trước kết quả tìm.
    before: Option<Jump>,
    found: Option<Found>,
    /// Đoạn vừa được tới từ một trích dẫn, đang sáng viền.
    flash: Option<Flash>,
    /// Lượt nhảy gần nhất của tìm kiếm đã làm.
    followed: u64,
    /// Vừa nhảy, chưa ghi lại chỗ tới vào `landed`.
    jumped: bool,
    /// Mép trên vùng nhìn lúc vừa mở hoặc vừa nhảy tới, để biết khi nào người dùng đã đọc tiếp. `None`: đã giữ tab.
    landed: Option<ViewAnchor>,
    /// Dời ngang so với chính giữa, khi trang rộng hơn pane.
    pan: f64,
    /// Kéo chuột thì trang đi theo, không chọn chữ.
    hand: bool,
    held: Option<Hold>,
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
    /// Dải vẽ hỏng: không xin lại chừng nào trang còn ở gần.
    failed: HashSet<(Key, u32)>,
    /// Ảnh có mặt ở khung hình trước, tức đã nằm trên GPU.
    painted: HashSet<gpui::ImageId>,
    texts: HashMap<PageIx, PageChars>,
    text_tasks: HashMap<PageIx, Task<()>>,
    /// Số từ của những trang đã nạp chữ.
    words: HashMap<PageIx, u32>,
    /// Trang có thể đã được nhận dạng lại: đọc lại chữ, trong lúc đó vẫn dùng bản cũ.
    stale: HashSet<PageIx>,
    selection: Option<Selection>,
    /// Đoạn chọn đã báo cho ô tìm.
    told: Option<Selection>,
    selecting: bool,
    /// Con trỏ trong lúc kéo chọn, để cuộn theo khi ra khỏi mép.
    pointer: Point<Pixels>,
    dragged_at: Option<Instant>,
    /// Thanh thao tác của đoạn chọn đang hiện.
    bar: bool,
    highlights: Entity<Highlights>,
    quotes: Quotes,
    stuck: Stuck,
    /// Vừa bấm vào đoạn đang chọn: rê đi là kéo, nhả ra là bỏ chọn.
    grabbed: bool,
    /// Đang kéo đoạn chọn của tab này.
    carried: bool,
    /// Highlight đang mở thanh sửa.
    editing: Option<SharedString>,
    /// Đoạn đang ghi xuống kho, để bấm hai lần không tô hai lần.
    saving: Option<Selection>,
    copying: Option<Task<()>>,
    cards: Cards,
    voice: listen::Voice,
    color: Rc<Cell<u8>>,
    views: Rc<RefCell<Views>>,
    /// Đang hiện câu "Trang này đang được nhận dạng chữ".
    notice: Option<Task<()>>,
    /// Số pixel thiết bị trên một pixel logic, ở khung hình gần nhất.
    scale: f64,
    opening: Option<Task<()>>,
    lock: Option<closed::Lock>,
    /// Vừa bấm "Thử mở lại".
    trying_again: Option<Task<()>>,
    page_input: Option<PageInput>,
    outline: Entity<Outline>,
    outline_task: Option<Task<()>>,
    /// Mục lục đang mở.
    outlined: bool,
    /// Mở lúc pane đang hẹp, nên nổi trên trang. Mở lúc pane rộng thì khi pane hẹp lại nó tạm ẩn, không che trang.
    outline_over: bool,
    outline_side: Tween<f32>,
    /// Phần bề rộng pane mà mục lục đang lấy của trang.
    outline_w: f32,
    /// Vừa chọn một mục trong mục lục, chưa cuộn đi đâu.
    picked: bool,
}

/// Thứ sẽ vẽ trong một khung hình.
struct Frame {
    pages: Vec<PageFrame>,
    /// Đang kéo chọn hoặc kéo trang: nghe chuột trên cả cửa sổ.
    tracking: bool,
    held: bool,
}

struct PageFrame {
    bounds: Bounds<Pixels>,
    /// Nằm dưới ảnh trang.
    marks: Vec<(Bounds<Pixels>, Hsla)>,
    strips: Vec<Piece>,
    /// Phần không được đọc thành tiếng, phủ lên trên ảnh.
    veils: Vec<Bounds<Pixels>>,
}

/// Một dải ảnh, chỉ hiện phần nằm trong `clip`.
struct Piece {
    clip: Bounds<Pixels>,
    bounds: Bounds<Pixels>,
    image: Arc<RenderImage>,
}

impl PdfView {
    pub fn doc(&self) -> DocId {
        self.doc
    }

    fn new(
        tab: Tab,
        doc: DocId,
        models: Models,
        shared: &PdfContent,
        highlights: Entity<Highlights>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&models.library, window, |this, _, window, cx| {
            this.library_changed(window, cx);
        })
        .detach();
        // Cùng file đang mở ở hai chỗ: gõ mật khẩu một lần là đủ
        cx.subscribe_in(
            &models.library,
            window,
            |this, _, event: &Unlocked, window, cx| {
                if event.0 == this.doc && this.lock.is_some() {
                    this.open_file(None, window, cx);
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &models.library,
            window,
            |this, _, event: &Cleared, window, cx| {
                if event.doc != this.doc {
                    return;
                }
                if event.marks {
                    this.editing = None;
                    this.highlights
                        .update(cx, |marks, cx| marks.cleared(window, cx));
                }
                if event.ai {
                    this.drop_cards(window, cx);
                }
            },
        )
        .detach();
        cx.observe(&highlights, |_, _, cx| cx.notify()).detach();
        let outline = outline::create(cx);
        cx.subscribe_in(&outline, window, |this, _, event, window, cx| {
            this.hear_outline(event, window, cx)
        })
        .detach();
        let focus = cx.focus_handle();
        cx.on_focus(&focus, window, Self::focus_lock).detach();
        cx.observe(&models.drag, |this, _, cx| this.follow_drag(cx))
            .detach();
        cx.subscribe(&models.drag, |this, _, event, cx| this.dropped(event, cx))
            .detach();
        cx.observe(&models.layout, |this, _, cx| {
            this.report_views(cx);
            cx.notify();
        })
        .detach();
        cx.on_release(|this, cx| {
            let mut views = this.views.borrow_mut();
            // Đổi project thì tab mới có thể đã dùng lại số này.
            views
                .pages
                .retain(|tab, (doc, _)| *tab != this.tab.id || *doc != this.doc);
            drop(views);
            this.report_views(cx);
            let (search, tab) = (this.models.search.clone(), this.tab.id);
            search.update(cx, |search, _| search.select(tab, None));
        })
        .detach();
        cx.observe(&models.prefs, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.ai, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.listen, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.search, |this, _, cx| this.follow_search(cx))
            .detach();
        cx.subscribe(&models.search, |this, _, event, cx| {
            this.search_event(*event, cx)
        })
        .detach();
        let item = models.library.read(cx).pdf(doc);
        let last = models.reading.read(cx).place(doc);
        let place = last.map(|p| (p.page, p.top));
        let place = place.or_else(|| item.and_then(|p| Some((p.last_page?, p.last_top))));
        let first = place.map_or(ViewAnchor::START, |(page, top)| ViewAnchor {
            page,
            y_frac: top.into(),
        });
        let zoom = last.map_or_else(|| item.and_then(|p| p.last_zoom), |p| p.zoom);
        let status = item.map(|p| p.status.clone()).unwrap_or_default();
        let link = item.map(|p| p.link).unwrap_or_default();
        (models.reading.clone()).update(cx, |reading, cx| reading.zoomed(tab, zoom, cx));
        let mut this = Self {
            tab,
            doc,
            models,
            source: shared.source.clone(),
            cache: shared.cache.clone(),
            focus,
            path: PathBuf::new(),
            link,
            status,
            load: Load::Loading,
            sizes: Vec::new(),
            zoom,
            center: ViewAnchor::START,
            jump: Some(Jump::Top(first)),
            seeking: None,
            before: None,
            found: None,
            flash: None,
            followed: 0,
            jumped: true,
            landed: Some(first),
            pan: 0.0,
            hand: false,
            held: None,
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
            words: HashMap::new(),
            stale: HashSet::new(),
            selection: None,
            told: None,
            selecting: false,
            pointer: Point::default(),
            dragged_at: None,
            bar: false,
            highlights,
            quotes: Quotes::default(),
            stuck: Stuck::default(),
            grabbed: false,
            carried: false,
            editing: None,
            saving: None,
            copying: None,
            cards: Cards::default(),
            voice: listen::Voice::default(),
            color: shared.color.clone(),
            views: shared.views.clone(),
            notice: None,
            scale: 1.0,
            opening: None,
            lock: None,
            trying_again: None,
            page_input: None,
            outline,
            outline_task: None,
            outlined: false,
            outline_over: false,
            outline_side: Tween::new(0.0, 0.0, tokens::motion::LAYOUT, Instant::now()),
            outline_w: 0.0,
            picked: false,
        };
        this.open_file(None, window, cx);
        this.load_quotes(cx);
        this.load_stuck(cx);
        this.follow_search(cx);
        this
    }

    fn open_file(&mut self, password: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let tried = password.is_some();
        // Trạng thái đổi giữa lúc thử mật khẩu vừa gõ: chờ lượt thử đó
        if !tried && self.lock.as_ref().is_some_and(|lock| lock.trying) {
            return;
        }
        self.path = self.item(cx).map(|p| p.path.clone()).unwrap_or_default();
        // Việc nền đã kết luận file này hỏng: không đưa cho PDFium trong tiến trình của app (07 mục 5.1).
        let closed = match &self.status {
            DocStatus::Broken(why) => Some(why.clone()),
            // Pane đang hỏi có dùng bản mới không
            DocStatus::Changed => Some(s::FILE_CHANGED.into()),
            _ => None,
        };
        if let Some(why) = closed {
            self.load = Load::Failed(OpenError::Broken(why));
            self.opening = None;
            return;
        }
        let opened = self.source.open(self.doc, self.path.clone(), password, cx);
        self.opening = Some(cx.spawn_in(window, async move |this, cx| {
            let result = opened.await;
            this.update_in(cx, |this, window, cx| {
                this.load = match result {
                    Ok(sizes) => {
                        this.sizes = sizes;
                        // Buộc dựng lại bố cục.
                        this.laid_zoom = 0.0;
                        this.pending.clear();
                        this.failed.clear();
                        Load::Ready
                    }
                    Err(error) => Load::Failed(error),
                };
                this.opened(tried, window, cx);
                cx.notify();
            })
            .ok();
        }));
    }

    fn library_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let Some(item) = self.item(cx) else {
            return;
        };
        let (moved, status) = (item.path != self.path, item.status.clone());
        let changed = status != self.status;
        // File vừa được chỉ lại chỗ, hoặc ổ đĩa vừa cắm lại: tay cầm file cũ đã hỏng dù trang vẫn đang hiện.
        let gone = |s: &DocStatus| {
            use DocStatus::{Changed, DriveOff, Missing};
            matches!(s, Missing | DriveOff(_) | Changed)
        };
        let back = gone(&self.status) && !gone(&status);
        // Bản mới của file: chữ, vùng chọn và chỗ tô của bản cũ không còn đúng
        let swapped = item.link != self.link;
        self.link = item.link;
        self.status = status.clone();
        if self.outlined || self.page_input.is_some() {
            self.load_outline(cx);
        }
        if swapped {
            self.texts.clear();
            self.words.clear();
            self.selection = None;
            self.fold_card(window, cx);
            self.lose_passages(cx);
        }
        if moved || back || swapped || changed && matches!(self.load, Load::Failed(_)) {
            self.open_file(None, window, cx);
        }
        self.texts.retain(|_, t| t.ready().is_some());
        // Lượt đang đọc có thể chưa thấy thay đổi này.
        self.text_tasks.clear();
        self.seek_passages(cx);
        if swapped || changed && status == DocStatus::Ready {
            self.stale.extend(self.texts.keys());
            self.find_pages(cx);
            self.highlights
                .update(cx, |marks, cx| marks.load(window, cx));
            self.load_quotes(cx);
            self.load_stuck(cx);
            return;
        }
        let library = self.models.library.read(cx);
        let (quotes, stuck) = (self.quotes.outdated(library), self.stuck.outdated(library));
        if quotes {
            self.load_quotes(cx);
        }
        if stuck {
            self.load_stuck(cx);
        }
    }

    /// Báo trang đang xem ở các pane, nếu khác lần trước.
    fn report_views(&self, cx: &App) {
        let layout = self.models.layout.read(cx);
        let mut views = self.views.borrow_mut();
        let focused = layout.workspace.focused();
        let shown = |pane: usize| {
            let pane = layout.panes().get(pane)?;
            views.pages.get(&pane.tabs.get(pane.active)?.id).copied()
        };
        let now: Vec<_> = [focused, 1 - focused.min(1)]
            .into_iter()
            .filter_map(shown)
            .collect();
        if now != views.sent {
            views.sent.clone_from(&now);
            drop(views);
            self.source.set_views(now);
        }
    }

    fn retry_page(&mut self, page: PageIx, cx: &mut Context<Self>) {
        self.source.retry_page(self.doc, page);
        self.failed.retain(|(key, _)| key.page != page);
        cx.notify();
    }

    /// Câu báo trên những trang vẽ không ra.
    fn undrawn(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let pages: BTreeSet<_> = self.failed.iter().map(|(key, _)| key.page).collect();
        let pane = Bounds::new(Point::default(), self.view.size);
        let t = theme(cx);
        let color = t.text_secondary;
        let view = cx.entity();
        pages
            .into_iter()
            .filter_map(|page| {
                let mut at = self.page_bounds(page)?;
                at.origin -= self.view.origin;
                let at = at.intersect(&pane);
                if at.size.height < px(metrics::PAGE_ERROR_H) {
                    return None;
                }
                let view = view.clone();
                let retry = Button::new(("retry", page.0 as usize), s::RETRY)
                    .on_click(move |_, _, cx| view.update(cx, |v, cx| v.retry_page(page, cx)));
                Some(
                    div()
                        .absolute()
                        .left(at.origin.x)
                        .top(at.origin.y)
                        .w(at.size.width)
                        .h(at.size.height)
                        .v_stack()
                        .items_center()
                        .justify_center()
                        .gap(px(space::S8))
                        .child(div().text_color(color).child(s::PAGE_NOT_SHOWN))
                        .child(retry)
                        .into_any_element(),
                )
            })
            .collect()
    }

    fn item<'a>(&self, cx: &'a App) -> Option<&'a PdfItem> {
        self.models.library.read(cx).pdf(self.doc)
    }

    /// Bề rộng phần đặt trang.
    fn width(&self, cx: &App) -> f32 {
        self.pane_width(cx) - self.outline_w
    }

    /// Trang đang xem.
    pub fn page(&self) -> PageIx {
        let half = self.height() / 2.0;
        let at = self.pages.offset(self.center);
        self.jump
            .map(Jump::page)
            .or_else(|| self.pages.main_page(at - half, at + half))
            .unwrap_or(self.center.page)
    }

    pub fn page_count(&self) -> u32 {
        self.sizes.len() as u32
    }

    pub fn zoom(&self, cx: &App) -> f32 {
        let zoom = self.zoom.unwrap_or_else(|| {
            let range = metrics::PAPER_ZOOM;
            fit_zoom(&self.sizes, self.width(cx), metrics::PAPER_MARGIN, range)
        });
        // Khổ giấy quá lớn thì dừng ở mức GPU còn nhận được ảnh.
        let widest = self.sizes.iter().map(|s| s.width).fold(1.0, f32::max);
        zoom.min(MAX_PAGE_WIDTH as f32 / (widest * self.scale as f32))
    }

    /// `None`: vừa bề rộng. Dòng ở giữa vùng đọc đứng yên.
    pub fn set_zoom(&mut self, zoom: Option<f32>, cx: &mut Context<Self>) {
        let steps = &metrics::PDF_ZOOMS;
        self.zoom = zoom.map(|z| z.clamp(steps[0], steps[steps.len() - 1]));
        let (reading, tab, zoom) = (self.models.reading.clone(), self.tab, self.zoom);
        cx.defer(move |cx| reading.update(cx, |reading, cx| reading.zoomed(tab, zoom, cx)));
        cx.notify();
    }

    pub fn step_zoom(&mut self, up: bool, cx: &mut Context<Self>) {
        let next = step_zoom(self.zoom(cx), up, &metrics::PDF_ZOOMS);
        self.set_zoom(Some(next), cx);
    }

    /// Đưa đầu trang lên mép trên.
    pub fn go_to(&mut self, page: PageIx, cx: &mut Context<Self>) {
        let page = PageIx(page.0.min(self.page_count().saturating_sub(1)));
        self.jump_to(Jump::Top(ViewAnchor { page, y_frac: 0.0 }), cx);
    }

    fn jump_to(&mut self, jump: Jump, cx: &mut Context<Self>) {
        self.stop_following();
        self.jump = Some(jump);
        self.seeking = None;
        self.glide = 0.0;
        self.jumped = true;
        self.picked = false;
        cx.notify();
    }

    pub fn turn(&mut self, by: i32, cx: &mut Context<Self>) {
        self.stay(cx);
        self.go_to(PageIx(self.page().0.saturating_add_signed(by)), cx);
        // Lật trang là đọc tiếp, không phải một cú nhảy.
        self.jumped = false;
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
        self.stay(cx);
        self.stop_following();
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
        self.stay(cx);
        self.stop_following();
        self.move_by(dy);
        cx.notify();
    }

    fn move_by(&mut self, dy: f64) {
        if self.sizes.is_empty() || dy == 0.0 {
            return;
        }
        self.settle_jump();
        self.picked = false;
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
        match self.jump.take() {
            Some(jump @ (Jump::Top(at) | Jump::Under(at))) if self.pages.row(at.page).is_some() => {
                let gap = if at.y_frac == 0.0 || matches!(jump, Jump::Under(_)) {
                    f64::from(metrics::PAPER_GAP)
                } else {
                    0.0
                };
                let top = self.pages.offset(at) - gap;
                self.center = self.pages.anchor(top + self.height() / 2.0);
            }
            Some(Jump::Center(at)) => self.center = at,
            Some(Jump::Char(at, share)) => self.show_char(at, share),
            _ => {}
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
        // Chỗ tới thật khác chỗ được hỏi khi chỗ đó đã nhìn thấy sẵn, hoặc ở cuối tài liệu.
        if std::mem::take(&mut self.jumped) && self.landed.is_some() {
            let top = self.pages.offset(self.center) - self.height() / 2.0;
            self.landed = Some(self.pages.anchor(top));
        }
        self.follow_voice(window, cx);
        self.advance_glide(window, cx);
        self.follow_pointer(window, cx);
        if let Some(landed) = self.landed {
            let far = |a: ViewAnchor| f64::from(a.page.0) + a.y_frac;
            let top = self.pages.offset(self.center) - self.height() / 2.0;
            if (far(self.pages.anchor(top)) - far(landed)).abs() > 1.0 {
                self.keep_tab(cx);
            }
        }
        let page = self.page();
        let seen = (self.doc, page);
        if self.views.borrow_mut().pages.insert(self.tab.id, seen) != Some(seen) {
            self.report_views(cx);
        }
        if page != before {
            // Thanh dưới đã dựng xong với số trang cũ.
            Self::again(window, cx);
        }
        let paper = self.models.prefs.read(cx).paper(theme(cx).dark);
        let scale = self.scale;
        let height = self.height();
        let top = self.pages.offset(self.center) - height / 2.0;
        let visible = self.pages.visible(top, top + height);
        let widest = visible
            .clone()
            .filter_map(|page| self.page_box(PageIx(page)))
            .map(|at| at.width)
            .max();
        if let Some(width) = widest {
            self.pan = self.clamp_pan(f64::from(width));
        }

        self.advance_flash(window, cx);
        self.report_seen(visible.clone(), top, cx);
        self.report_selection(cx);
        self.follow_outline(cx);

        let mut wanted = HashSet::new();
        let focused = self.focus.contains_focused(window, cx);
        let urgency = if focused {
            Urgency::Focused
        } else {
            Urgency::Visible
        };
        let mut frame = Frame {
            pages: Vec::new(),
            tracking: self.selecting || self.held.is_some(),
            held: self.held.is_some(),
        };
        let mut painted = HashSet::new();
        let mut budget = NEW_STRIPS_PER_FRAME;
        for page in visible.clone().map(PageIx) {
            let Some(at) = self.page_box(page) else {
                continue;
            };
            let key = self.key(page, at.width, paper);
            wanted.insert(key);
            self.request(key, at.height, (top, height), urgency, cx);
            let whole = at.band(at.top, f64::from(at.height), scale);
            let strips = self.strips(key, &at, scale, &mut budget, &mut painted);
            self.load_text(page, cx);
            self.find_on(page);
            frame.pages.push(PageFrame {
                bounds: whole,
                marks: self.marks(page, whole, paper, cx),
                strips,
                veils: self.veils(page, whole, cx),
            });
        }
        // Một màn hình kế tiếp theo hướng cuộn.
        let next = if self.down {
            top + height
        } else {
            top - height
        };
        for page in self.pages.visible(next, next + height).map(PageIx) {
            if let Some(at) = self.page_box(page) {
                let key = self.key(page, at.width, paper);
                wanted.insert(key);
                self.request(key, at.height, (next, height), Urgency::Ahead, cx);
            }
        }
        if self.sharpen.is_none() {
            // Trang lướt qua: rút yêu cầu còn trong hàng đợi.
            self.pending.retain(|key, _| wanted.contains(key));
            self.failed.retain(|(key, _)| wanted.contains(key));
        }
        if budget == 0 {
            Self::again(window, cx);
        }
        self.painted = painted;
        frame
    }

    fn key(&self, page: PageIx, width: u32, paper: PaperTheme) -> Key {
        Key {
            doc: self.doc,
            link: self.link,
            page,
            width,
            paper,
        }
    }

    /// Vị trí trang, làm tròn về pixel thiết bị để chữ không bị nhòe.
    fn page_box(&self, page: PageIx) -> Option<PageBox> {
        let scale = self.scale;
        let size = *self.sizes.get(page.0 as usize)?;
        let (row, _) = self.pages.row(page)?;
        let zoom = f64::from(self.laid_zoom);
        let width = (f64::from(size.width) * zoom * scale).round().max(1.0);
        let tall = (width * f64::from(size.height) / f64::from(size.width)).round();
        let view_w = f64::from(f32::from(self.view.size.width)) * scale;
        let scroll = self.pages.offset(self.center) - self.height() / 2.0;
        let origin = self.view.origin;
        Some(PageBox {
            left: (f64::from(f32::from(origin.x)) * scale
                + (view_w - width) / 2.0
                + self.clamp_pan(width) * scale)
                .round(),
            top: ((f64::from(f32::from(origin.y)) + row - scroll) * scale).round(),
            width: width as u32,
            height: tall.max(1.0) as u32,
        })
    }

    /// Dời ngang tới mép trang rộng `width` pixel thiết bị là hết.
    fn clamp_pan(&self, width: f64) -> f64 {
        let view = f64::from(f32::from(self.view.size.width));
        let spare = ((width / self.scale - view) / 2.0).max(0.0);
        self.pan.clamp(-spare, spare)
    }

    /// Xin những dải còn thiếu của phần trang nằm trong `from..from + height`.
    fn request(
        &mut self,
        key: Key,
        tall: u32,
        (from, height): (f64, f64),
        urgency: Urgency,
        cx: &mut Context<Self>,
    ) {
        if self.sharpen.is_some() {
            return;
        }
        let Some((top, _)) = self.pages.row(key.page) else {
            return;
        };
        let count = tall.div_ceil(STRIP);
        let strip = |y: f64| ((y - top) * self.scale / f64::from(STRIP)).max(0.0);
        let first = (strip(from).floor() as u32).min(count.saturating_sub(1));
        let last = (strip(from + height).ceil() as u32).clamp(first + 1, count);
        // Mỗi lượt xin một đoạn liền nhau, không đòi lại dải đã có. Phần còn lại xin tiếp khi lượt này về.
        let strips = {
            let cache = self.cache.borrow();
            let missing = |i: &u32| !cache.has(key, *i) && !self.failed.contains(&(key, *i));
            let Some(start) = (first..last).find(missing) else {
                return;
            };
            let most = (MAX_REQUEST_PIXELS / (key.width * STRIP)).max(1);
            let run = (start..last).take(most as usize).take_while(missing);
            start..start + run.count() as u32
        };
        // Đang chờ ở mức thấp hơn thì gửi lại cho kịp.
        if (self.pending.get(&key)).is_some_and(|p| p.urgency as u8 <= urgency as u8) {
            return;
        }
        let request = PageRequest {
            page: key.page,
            width: key.width,
            height: tall,
            strips: strips.clone(),
            paper: key.paper,
            urgency,
        };
        let drawn = self.source.render(self.doc, request, cx);
        let task = cx.spawn(async move |this, cx| {
            let result = drawn.await;
            this.update(cx, |this, cx| {
                this.pending.remove(&key);
                let mut cache = this.cache.borrow_mut();
                match result {
                    Ok(drawn) => {
                        for image in cache.insert(key, drawn) {
                            cx.drop_image(image, None);
                        }
                    }
                    Err(error) => eprintln!("zbook: không vẽ được trang: {error:#}"),
                }
                // Không xin lại mãi một dải vẽ hỏng.
                let gone = strips.filter(|i| !cache.has(key, *i));
                this.failed.extend(gone.map(|i| (key, i)));
                drop(cache);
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
                cache.touch(key, strip.index);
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
            cache.touch(other, strip.index);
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
        let known = self.texts.contains_key(&page) && !self.stale.contains(&page);
        if known || self.text_tasks.contains_key(&page) {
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
                this.put_text(page, text);
                this.follow_passages(page, cx);
                cx.notify();
            })
            .ok();
        });
        self.text_tasks.insert(page, task);
    }

    fn put_text(&mut self, page: PageIx, text: PageChars) {
        self.stale.remove(&page);
        self.forget_found(page);
        if let Some((at, share)) = self.seeking.take_if(|(at, _)| at.page == page)
            && text.ready().is_some()
        {
            self.jump = Some(Jump::Char(at, share));
            self.jumped = true;
        }
        match text.ready() {
            Some(text) => self.words.insert(page, words(text)),
            None => self.words.remove(&page),
        };
        let new = text.ready().cloned();
        let old = self.texts.insert(page, text);
        let changed = old.is_some_and(|old| old.ready() != new.as_ref());
        // Nhận dạng lại ra chữ khác: vị trí chọn cũ không còn trỏ đúng chỗ.
        let touched = |s: Selection| {
            let (start, end) = s.ordered();
            (start.page..=end.page).contains(&page)
        };
        if changed && self.selection.is_some_and(touched) {
            self.selection = None;
            self.bar = false;
        }
        while self.texts.len() > TEXT_PAGES {
            let here = self.page().0;
            let far = self.texts.keys().max_by_key(|p| p.0.abs_diff(here));
            let Some(far) = far.copied() else { break };
            self.texts.remove(&far);
            self.words.remove(&far);
            self.forget_found(far);
            self.stale.remove(&far);
        }
    }

    fn page_bounds(&self, page: PageIx) -> Option<Bounds<Pixels>> {
        let at = self.page_box(page)?;
        Some(at.band(at.top, f64::from(at.height), self.scale))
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.hold_voice(cx);
        let (docked, floating) = self.outline_panel(window, cx);
        let player = self.player(cx);
        let hint = self.page_hint(cx);
        let overlay = self.bars(cx);
        let back = self.listen_return(cx).filter(|_| overlay.is_none());
        let undrawn = self.undrawn(cx);
        let quotes = self.quote_spots(cx);
        // Đang có thanh nổi thì `Tab` phải vào thanh, không dừng ở các dấu trên lề
        let stops = overlay.is_none();
        let mut taken = quotes.iter().map(|q| (q.left, q.top)).collect();
        let stuck = self.stuck_layer(&mut taken, stops, cx);
        let cards = self.card_layer(&mut taken, stops, cx);
        let quotes = self.quote_layer(quotes, stops, cx);
        let t = theme(cx);
        let (sunken, edge, read) = (t.bg_sunken, t.border_subtle, t.read);
        let paper = self.models.prefs.read(cx).paper(t.dark);
        let (bg, veil) = (paper_bg(paper), Self::veil_color(paper));
        let ranges = self.item(cx).map(PdfItem::read_shown).unwrap_or_default();
        let (tick, tick_now) = (t.match_current, t.match_current_line);
        let near = metrics::MATCH_TICK_NEAR / (self.height() as f32).max(1.0);
        let (spread, now) = self.found.as_ref().map_or((&[][..], None), |f| f.spread());
        let on_map = move |at: f32, wide: f32, color| {
            div()
                .absolute()
                .right(px(metrics::READ_MAP_W + metrics::MATCH_TICK_GAP))
                .top(relative(at))
                .w(px(wide))
                .h(px(metrics::MATCH_TICK_H))
                .bg(color)
        };
        let ticks: Vec<_> = (ticks(spread, self.page_count(), near).into_iter())
            .map(|at| on_map(at, metrics::MATCH_TICK_W, tick))
            .chain(now.map(|page| {
                let at = page.0 as f32 / self.page_count().max(1) as f32;
                on_map(at, metrics::MATCH_TICK_NOW_W, tick_now)
            }))
            .collect();
        let total = self.page_count().max(1) as f32;
        let view = cx.entity();
        let follow = view.clone();
        let rest = crate::ui::wood::resting(cx);
        let paint = move |_: Bounds<Pixels>, frame: Frame, window: &mut Window, _: &mut App| {
            for page in frame.pages {
                window.paint_drop_shadows(page.bounds, Corners::default(), &rest);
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
                for part in page.veils {
                    window.paint_quad(fill(part, veil));
                }
            }
            if frame.held {
                window.set_window_cursor_style(CursorStyle::ClosedHand);
            }
            if frame.tracking {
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
            .v_stack()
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
            .on_action(cx.listener(|v, _: &PdfStart, _, cx| {
                v.stay(cx);
                v.go_to(PageIx(0), cx);
            }))
            .on_action(cx.listener(|v, _: &PdfEnd, _, cx| {
                v.glide = 0.0;
                v.scroll_by(v.pages.total, cx);
            }))
            .on_action(cx.listener(|v, _: &PdfCopy, window, cx| v.copy(window, cx)))
            .on_action(cx.listener(|v, _: &PdfQuote, window, cx| v.quote_selection(window, cx)))
            .on_action(cx.listener(|v, _: &AskTyped, window, cx| v.ask_typed(window, cx)))
            .on_action(cx.listener(|v, _: &ListenBook, window, cx| v.listen(window, cx)))
            .on_action(cx.listener(|v, _: &GoToPage, window, cx| v.ask_page(window, cx)))
            .on_action(cx.listener(|v, _: &ToggleOutline, window, cx| v.toggle_outline(window, cx)))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::cancel))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .overflow_hidden()
                    .children(wood(Wood::Desk, cx))
                    .children(docked)
                    .child(
                        div()
                            .id("pdf-pages")
                            .test_support()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_hidden()
                            .on_scroll(cx.listener(Self::on_scroll))
                            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
                            // Thả tay trước khi khung hình kế tiếp kịp gắn bộ nghe trên cả cửa sổ.
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|v, e: &MouseUpEvent, _, cx| v.release(e.position, cx)),
                            )
                            .map(|d| {
                                if self.hand {
                                    d.cursor_grab()
                                } else {
                                    d.cursor_text()
                                }
                            })
                            .map(|d| match &self.load {
                                Load::Loading => d,
                                Load::Failed(error) => d.child(self.message(error, window, cx)),
                                Load::Ready => d
                                    .child(
                                        canvas(
                                            move |bounds, window, cx| {
                                                view.update(cx, |v, cx| {
                                                    v.prepare(bounds, window, cx)
                                                })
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
                                    .children(ticks)
                                    .children(undrawn)
                                    .children(quotes)
                                    .children(stuck)
                                    .children(cards)
                                    .children(back)
                                    .children(overlay),
                            }),
                    )
                    .children(floating)
                    .children(hint),
            )
            .children(player)
    }
}
