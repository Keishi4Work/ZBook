//! Theo dõi trang đang nhìn thấy: tính tiến độ đọc (07 mục 7.4) và nhớ chỗ để quay lại (07 mục 7.3).

use crate::model::search::SearchEvent;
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
    /// `None`: vừa bề rộng.
    pub zoom: Option<f32>,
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
    /// Chỗ đang đọc chưa ghi của từng PDF, và đã đứng yên qua một nhịp chưa.
    moved: HashMap<DocId, (ReadPlace, bool)>,
    saved: HashMap<DocId, ReadPlace>,
    /// Trang đang hiện của các file vừa bị xóa tiến độ, xem [`Self::forget_file`].
    forgotten: HashMap<DocId, Vec<PageIx>>,
    /// Mức zoom ở từng tab, xem [`ReadPlace::zoom`]. Cùng một PDF có thể mở ở cả hai bên.
    zooms: HashMap<TabId, Option<f32>>,
    layout: Entity<Layout>,
    library: Entity<Library>,
    search: Entity<Search>,
    service: Rc<dyn LibraryService>,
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
            this.zooms.retain(|tab, _| layout.tab(*tab).is_some());
            let live: Vec<u64> = [0, 1].iter().filter_map(|i| layout.pane_id(*i)).collect();
            this.back.retain(|pane, _| live.contains(pane));
            this.landed.retain(|pane, _| live.contains(pane));
        })
        .detach();
        cx.subscribe(&search, |this, _, event, cx| {
            // Ở lại chỗ đang xem trước: từ đây là đọc
            if let SearchEvent::Commit(tab) = event
                && let Some(tab) = this.layout.read(cx).tab(*tab)
            {
                this.note_place(tab, cx);
            }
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
            moved: HashMap::new(),
            saved: HashMap::new(),
            forgotten: HashMap::new(),
            zooms: HashMap::new(),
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
        self.note_place(tab, cx);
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
        // Chỉ tab đang hiện: tab khuất vẫn giữ báo cáo cũ
        let shown = (0..layout.panes().len())
            .filter(|_| !layout.shows_home())
            .filter_map(|i| layout.active_in(i));
        let mut visible = Vec::new();
        for tab in shown {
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

    /// Nội dung PDF gọi lúc mở, và mỗi khi người dùng đổi mức zoom.
    pub fn zoomed(&mut self, tab: Tab, zoom: Option<f32>, cx: &App) {
        self.zooms.insert(tab.id, zoom);
        self.note_place(tab, cx);
    }

    /// Nhớ chỗ đang đọc ở một tab. Trang xem trước từ kết quả tìm không phải là đọc.
    fn note_place(&mut self, tab: Tab, cx: &App) {
        let TabKind::Pdf(doc) = tab.kind else { return };
        let Some(main) = self.main(tab.id) else {
            return;
        };
        let place = ReadPlace {
            doc,
            page: main.page,
            top: main.top,
            zoom: self.zooms.get(&tab.id).copied().flatten(),
        };
        if self.search.read(cx).previewing(tab.id) {
            return;
        }
        if (self.forgotten.get(&doc)).is_some_and(|shown| shown.contains(&place.page)) {
            return;
        }
        self.forgotten.remove(&doc);
        if self.saved.get(&doc) == Some(&place) {
            self.moved.remove(&doc);
        } else if self.moved.get(&doc).is_none_or(|(old, _)| *old != place) {
            self.moved.insert(doc, (place, false));
        }
    }

    /// Chỗ đang đọc cần ghi: đã đứng yên từ nhịp trước, hoặc mọi chỗ vừa đổi nếu `now`. Gồm cả tab vừa bị
    /// che hoặc vừa đóng.
    pub fn places(&mut self, now: bool) -> Vec<ReadPlace> {
        let still = self
            .moved
            .extract_if(|_, (_, still)| now || std::mem::replace(still, true));
        let out: Vec<_> = still.map(|(_, (place, _))| place).collect();
        self.saved
            .extend(out.iter().map(|place| (place.doc, *place)));
        out
    }

    /// Chỗ đọc gần nhất trong phiên này, có thể mới hơn chỗ trong danh sách PDF.
    pub fn place(&self, doc: DocId) -> Option<ReadPlace> {
        let moved = self.moved.get(&doc).map(|(place, _)| *place);
        moved.or_else(|| self.saved.get(&doc).copied())
    }

    /// Ghi hỏng: đưa đi ghi lại ở nhịp sau, trừ khi đã đọc sang chỗ khác.
    pub fn place_not_saved(&mut self, place: ReadPlace) {
        self.saved.remove(&place.doc);
        self.moved.entry(place.doc).or_insert((place, true));
    }

    /// Người dùng đánh dấu "chưa đọc": chỉ một lần xem mới đủ lâu mới tính lại.
    pub fn forget(&mut self, doc: DocId, pages: std::ops::Range<u32>) {
        for page in pages {
            self.tracker.reset(doc, PageIx(page));
        }
    }

    /// Tiến độ của file bị xóa: phần chưa ghi không được dựng nó lại, và file đang mở phải sang trang khác thì mới
    /// nhớ chỗ đọc tiếp, để tab chỉ đổi cỡ không tính là đọc.
    pub fn forget_file(&mut self, doc: DocId, cx: &App) {
        self.tracker.reset_file(doc);
        self.moved.remove(&doc);
        self.saved.remove(&doc);
        let layout = self.layout.read(cx);
        let here = |tab: &TabId| {
            layout
                .tab(*tab)
                .is_some_and(|t| t.kind == TabKind::Pdf(doc))
        };
        let shown = self.seen.keys().filter(|tab| here(tab));
        let shown = shown.filter_map(|tab| self.page(*tab)).collect();
        self.forgotten.insert(doc, shown);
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
        self.zooms.clear();
    }
}
