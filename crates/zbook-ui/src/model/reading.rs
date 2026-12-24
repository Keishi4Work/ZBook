//! Theo dõi trang đang nhìn thấy: tính tiến độ đọc (07 mục 7.4) và nhớ chỗ để quay lại (07 mục 7.3).

use crate::model::{Layout, Library, Search};
use crate::service::LibraryService;
use gpui::{App, Context, Entity};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;
use zbook_core::reading::{ReadEvent, ReadTracker, Tick, VisiblePage};
use zbook_core::workspace::{Tab, TabId, TabKind};
use zbook_core::{DocId, PageIx};

/// Một trang nội dung PDF báo là đang nhìn thấy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeenPage {
    pub page: PageIx,
    /// Phần của trang đang hiện, 0 đến 1.
    pub page_frac: f32,
    /// Phần khung nhìn mà trang chiếm, 0 đến 1.
    pub viewport_frac: f32,
    /// Phần của trang đã trôi qua mép trên vùng nhìn; âm khi trang bắt đầu bên dưới mép đó.
    pub top: f32,
    /// `None` khi trang còn chờ OCR.
    pub word_count: Option<u32>,
}

/// Một chỗ để quay lại.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub kind: TabKind,
    pub page: Option<PageIx>,
    pub y: Option<f32>,
}

/// Chỗ đang đọc trong một PDF, để lần sau mở lại đúng đó.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReadPlace {
    pub doc: DocId,
    pub page: PageIx,
    /// Phần của trang đã trôi qua mép trên vùng nhìn; âm khi trang bắt đầu bên dưới mép đó.
    pub top: f32,
}

/// Chip "Quay lại" sau một cú nhảy.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Landed {
    tab: TabId,
    /// Trang vừa nhảy tới; cuộn xa hơn [`BACK_PAGES`] trang thì ẩn chip.
    page: Option<PageIx>,
}

/// Cuộn chừng này trang thì chip "Quay lại" ẩn; `Alt+←` vẫn dùng được.
const BACK_PAGES: u32 = 2;
/// Hai trang chiếm phần khung nhìn lệch nhau dưới mức này thì coi như bằng nhau.
const SAME_SIZE: f32 = 0.002;
/// Số chỗ nhớ ở mỗi pane.
const HISTORY: usize = 50;

pub struct Reading {
    tracker: ReadTracker,
    seen: HashMap<TabId, Vec<SeenPage>>,
    /// Đã nạp thời gian xem từ kho.
    seeded: HashSet<DocId>,
    started: Instant,
    last_input: Instant,
    /// Theo `Layout::pane_id`: vị trí trái phải đổi khi gộp hoặc mở pane.
    back: HashMap<u64, Vec<Spot>>,
    landed: HashMap<u64, Landed>,
    /// Chỗ đang đọc của từng PDF ở nhịp trước, và đã đưa đi ghi chưa.
    places: HashMap<DocId, (ReadPlace, bool)>,
    layout: Entity<Layout>,
    library: Entity<Library>,
    search: Entity<Search>,
    service: Rc<dyn LibraryService>,
}

/// Tab đang hiện: tab khuất vẫn giữ báo cáo cũ.
fn shown(layout: &Layout) -> impl Iterator<Item = Tab> + '_ {
    (0..layout.panes().len())
        .filter(|_| !layout.shows_home())
        .filter_map(|i| layout.active_in(i))
}

impl Reading {
    pub fn new(
        layout: Entity<Layout>,
        library: Entity<Library>,
        search: Entity<Search>,
        service: Rc<dyn LibraryService>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&layout, |this, layout, cx| {
            let layout = layout.read(cx);
            this.seen.retain(|tab, _| layout.tab(*tab).is_some());
            let live: Vec<u64> = [0, 1].iter().filter_map(|i| layout.pane_id(*i)).collect();
            this.back.retain(|pane, _| live.contains(pane));
            this.landed.retain(|pane, _| live.contains(pane));
        })
        .detach();
        let now = cx.background_executor().now();
        Self {
            tracker: ReadTracker::default(),
            seen: HashMap::new(),
            seeded: HashSet::new(),
            started: now,
            last_input: now,
            back: HashMap::new(),
            landed: HashMap::new(),
            places: HashMap::new(),
            layout,
            library,
            search,
            service,
        }
    }

    /// Nội dung PDF gọi mỗi khi phần nhìn thấy đổi.
    pub fn report(&mut self, tab: Tab, pages: Vec<SeenPage>, cx: &mut Context<Self>) {
        if let TabKind::Pdf(doc) = tab.kind
            && self.seeded.insert(doc)
        {
            let task = self.service.dwell(doc, cx);
            cx.spawn(async move |this, cx| {
                if let Ok(times) = task.await {
                    this.update(cx, |this, _| {
                        for (page, ms) in times {
                            this.tracker.seed(doc, page, ms);
                        }
                    })
                    .ok();
                }
            })
            .detach();
        }
        if self.seen(tab.id) == pages {
            return;
        }
        self.seen.insert(tab.id, pages);
        let now = self.page(tab.id);
        let before = self.landed.len();
        self.landed.retain(|_, landed| {
            let gone = |page: PageIx| now.is_some_and(|n| n.0.abs_diff(page.0) >= BACK_PAGES);
            landed.tab != tab.id || !landed.page.is_some_and(gone)
        });
        if self.landed.len() != before {
            cx.notify();
        }
    }

    /// Phần đang nhìn thấy mà nội dung của tab báo gần nhất.
    pub fn seen(&self, tab: TabId) -> &[SeenPage] {
        self.seen.get(&tab).map_or(&[], Vec::as_slice)
    }

    fn main(&self, tab: TabId) -> Option<&SeenPage> {
        // Slide thấp thì thấy trọn nhiều trang một lúc: lấy trang trên cùng, như thanh dưới của pane.
        let wider = |a: &SeenPage, b: &SeenPage| b.viewport_frac > a.viewport_frac + SAME_SIZE;
        self.seen(tab)
            .iter()
            .reduce(|best, p| if wider(best, p) { p } else { best })
    }

    /// Trang đang xem ở một tab.
    pub fn page(&self, tab: TabId) -> Option<PageIx> {
        self.main(tab).map(|p| p.page)
    }

    pub fn spot(&self, tab: Tab) -> Spot {
        let main = self.main(tab.id);
        Spot {
            kind: tab.kind,
            page: main.map(|p| p.page),
            y: main.map(|p| p.top),
        }
    }

    /// Người dùng vừa bấm phím, rê hoặc lăn chuột.
    pub fn touch(&mut self, cx: &App) {
        self.last_input = cx.background_executor().now();
    }

    // Tiến độ đọc

    /// Một nhịp đồng hồ, khoảng mỗi giây. Trả về việc cần ghi.
    pub fn tick(&mut self, window_focused: bool, cx: &App) -> Vec<ReadEvent> {
        let layout = self.layout.read(cx);
        let library = self.library.read(cx);
        let search = self.search.read(cx);
        let ms = |at: Instant| (at - self.started).as_millis() as u64;
        let mut visible = Vec::new();
        for tab in shown(layout) {
            let TabKind::Pdf(doc) = tab.kind else {
                continue;
            };
            // Màn "không thấy file" cũng là một tab PDF
            let Some(pdf) = library.pdf(doc).filter(|p| p.status.can_open()) else {
                continue;
            };
            let preview = search.previewing(tab.id);
            for p in self.seen(tab.id) {
                visible.push(VisiblePage {
                    doc,
                    page: p.page,
                    page_frac: p.page_frac,
                    viewport_frac: p.viewport_frac,
                    word_count: p.word_count,
                    already_read: pdf.read.iter().any(|r| r.contains(&p.page.0)),
                    preview,
                });
            }
        }
        self.tracker.tick(&Tick {
            now_ms: ms(cx.background_executor().now()),
            window_focused,
            last_input_ms: ms(self.last_input),
            visible: &visible,
        })
    }

    pub fn flush(&mut self) -> Vec<ReadEvent> {
        self.tracker.flush()
    }

    /// Chỗ đang đọc cần ghi: đã đứng yên từ nhịp trước, hoặc mọi chỗ vừa đổi nếu `now`.
    pub fn places(&mut self, now: bool, cx: &App) -> Vec<ReadPlace> {
        let layout = self.layout.read(cx);
        let search = self.search.read(cx);
        // Hai pane cùng một PDF thì lấy pane đang focus
        let focused = layout.workspace.active_tab();
        let mut out: Vec<ReadPlace> = Vec::new();
        for tab in focused.into_iter().chain(shown(layout)) {
            let TabKind::Pdf(doc) = tab.kind else {
                continue;
            };
            let Some(main) = self.main(tab.id) else {
                continue;
            };
            if layout.shows_home() || search.previewing(tab.id) || out.iter().any(|p| p.doc == doc)
            {
                continue;
            }
            out.push(ReadPlace {
                doc,
                page: main.page,
                top: main.top,
            });
        }
        out.retain(|place| {
            let still = self.places.get(&place.doc).filter(|(old, _)| old == place);
            let saved = still.is_some_and(|(_, saved)| *saved);
            let save = !saved && (now || still.is_some());
            self.places.insert(place.doc, (*place, saved || save));
            save
        });
        out
    }

    /// Ghi hỏng: đưa đi ghi lại ở nhịp sau.
    pub fn place_not_saved(&mut self, doc: DocId) {
        self.places.remove(&doc);
    }

    /// Người dùng đánh dấu "chưa đọc": chỉ một lần xem mới đủ lâu mới tính lại.
    pub fn forget(&mut self, doc: DocId, pages: std::ops::Range<u32>) {
        for page in pages {
            self.tracker.reset(doc, PageIx(page));
        }
    }

    // Quay lại

    /// Ghi chỗ đang đứng trước một cú nhảy. Cuộn thì không gọi.
    pub fn leave(&mut self, pane: usize, from: Spot, cx: &mut Context<Self>) {
        let Some(pane) = self.layout.read(cx).pane_id(pane) else {
            return;
        };
        let stack = self.back.entry(pane).or_default();
        if stack.last() != Some(&from) {
            stack.push(from);
        }
        if stack.len() > HISTORY {
            stack.remove(0);
        }
        cx.notify();
    }

    /// Vừa nhảy tới `page` của `tab`: hiện chip.
    pub fn land(&mut self, pane: usize, tab: TabId, page: Option<PageIx>, cx: &mut Context<Self>) {
        if let Some(pane) = self.layout.read(cx).pane_id(pane) {
            self.landed.insert(pane, Landed { tab, page });
            cx.notify();
        }
    }

    /// Chỗ mà chip của một tab dẫn về, `None` thì không hiện chip.
    pub fn chip(&self, pane: usize, tab: TabId, cx: &App) -> Option<Spot> {
        let pane = self.layout.read(cx).pane_id(pane)?;
        let landed = self.landed.get(&pane)?;
        (landed.tab == tab)
            .then(|| self.back.get(&pane)?.last().copied())
            .flatten()
    }

    pub fn take_back(&mut self, pane: usize, cx: &mut Context<Self>) -> Option<Spot> {
        let pane = self.layout.read(cx).pane_id(pane)?;
        let spot = self.back.get_mut(&pane)?.pop()?;
        self.landed.remove(&pane);
        cx.notify();
        Some(spot)
    }

    /// Sang project khác.
    pub fn clear(&mut self) {
        self.back.clear();
        self.landed.clear();
        self.seen.clear();
    }
}
