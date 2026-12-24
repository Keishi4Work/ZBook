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
    /// Phần của trang đã trôi qua mép trên vùng nhìn, 0 đến 1.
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

/// Chip "Quay lại" sau một cú nhảy.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Landed {
    tab: TabId,
    /// Trang vừa nhảy tới; cuộn xa hơn [`BACK_PAGES`] trang thì ẩn chip.
    page: Option<PageIx>,
}

/// Cuộn chừng này trang thì chip "Quay lại" ẩn; `Alt+←` vẫn dùng được.
const BACK_PAGES: u32 = 2;
/// Số chỗ nhớ ở mỗi pane.
const HISTORY: usize = 50;

pub struct Reading {
    tracker: ReadTracker,
    seen: HashMap<TabId, Vec<SeenPage>>,
    /// Đã nạp thời gian xem từ kho.
    seeded: HashSet<DocId>,
    started: Instant,
    last_input: Instant,
    back: [Vec<Spot>; 2],
    landed: [Option<Landed>; 2],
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
            if !layout.is_split() {
                this.back[1].clear();
                this.landed[1] = None;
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
            back: Default::default(),
            landed: [None; 2],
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
        if self.seen.get(&tab.id) == Some(&pages) {
            return;
        }
        self.seen.insert(tab.id, pages);
        let now = self.page(tab.id);
        for landed in &mut self.landed {
            if let Some(Landed {
                tab: at,
                page: Some(page),
            }) = landed
                && *at == tab.id
                && now.is_some_and(|now| now.0.abs_diff(page.0) >= BACK_PAGES)
            {
                *landed = None;
                cx.notify();
            }
        }
    }

    fn main(&self, tab: TabId) -> Option<&SeenPage> {
        self.seen
            .get(&tab)?
            .iter()
            .max_by(|a, b| a.viewport_frac.total_cmp(&b.viewport_frac))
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
            let Some(pdf) = library.pdf(doc) else {
                continue;
            };
            let preview = search.previewing(tab.id);
            for p in self.seen.get(&tab.id).into_iter().flatten() {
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

    /// Người dùng đánh dấu "chưa đọc": chỉ một lần xem mới đủ lâu mới tính lại.
    pub fn forget(&mut self, doc: DocId, pages: std::ops::Range<u32>) {
        for page in pages {
            self.tracker.reset(doc, PageIx(page));
        }
    }

    // Quay lại

    /// Ghi chỗ đang đứng trước một cú nhảy. Cuộn thì không gọi.
    pub fn leave(&mut self, pane: usize, from: Spot, cx: &mut Context<Self>) {
        let Some(stack) = self.back.get_mut(pane) else {
            return;
        };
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
        if let Some(landed) = self.landed.get_mut(pane) {
            *landed = Some(Landed { tab, page });
            cx.notify();
        }
    }

    /// Chỗ mà chip của một tab dẫn về, `None` thì không hiện chip.
    pub fn chip(&self, pane: usize, tab: TabId) -> Option<Spot> {
        let landed = (*self.landed.get(pane)?)?;
        (landed.tab == tab)
            .then(|| self.back[pane].last().copied())
            .flatten()
    }

    pub fn take_back(&mut self, pane: usize, cx: &mut Context<Self>) -> Option<Spot> {
        let spot = self.back.get_mut(pane)?.pop()?;
        self.landed[pane] = None;
        cx.notify();
        Some(spot)
    }

    /// Sang project khác.
    pub fn clear(&mut self) {
        self.back = Default::default();
        self.landed = [None; 2];
        self.seen.clear();
    }
}
