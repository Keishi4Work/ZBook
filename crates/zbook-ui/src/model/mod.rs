//! Trạng thái dùng chung giữa các view (07 mục 10.1).

pub mod ai;
pub mod drag;
pub mod layout;
pub mod library;
pub mod listen;
pub mod menus;
pub mod prefs;
pub mod progress;
pub mod reading;
pub mod search;
pub mod setup;
pub mod tree;

pub use ai::Ai;
pub use drag::Drag;
pub use layout::Layout;
pub use library::Library;
pub use listen::Listen;
pub use menus::Menus;
pub use prefs::Prefs;
pub use reading::Reading;
pub use search::Search;
pub use setup::Setup;

use crate::actions::OpenSettings;
use crate::service::LibraryService;
use crate::theme::metrics;
use crate::views::settings::Section;
use gpui::{Action, App, Entity, FocusHandle, Window};
use search::QuotePlace;
use std::rc::Rc;
use zbook_core::anchor::TextPos;
use zbook_core::workspace::{TabId, TabKind, Target};
use zbook_core::{DocId, NoteId, PageIx};

/// Các entity mà view nào cũng cần. Chép rẻ.
#[derive(Clone)]
pub struct Models {
    pub library: Entity<Library>,
    pub layout: Entity<Layout>,
    pub prefs: Entity<Prefs>,
    pub drag: Entity<Drag>,
    pub search: Entity<Search>,
    pub reading: Entity<Reading>,
    pub menus: Entity<Menus>,
    pub ai: Entity<Ai>,
    pub listen: Entity<Listen>,
    pub setup: Entity<Setup>,
    pub geometry: drag::SharedGeometry,
    pub service: Rc<dyn LibraryService>,
    /// Gốc của cửa sổ: mọi action đi qua đây.
    pub root: FocusHandle,
}

impl Models {
    /// Gửi action tới khung, không phụ thuộc focus đang ở đâu. Chạy sau khi view đang gọi xong việc,
    /// vì khung có thể cần đọc hoặc sửa chính view đó.
    pub fn dispatch(&self, action: impl Action, window: &mut Window, cx: &mut App) {
        let root = self.root.clone();
        window.defer(cx, move |window, cx| {
            root.dispatch_action(&action, window, cx)
        });
    }

    /// Mở Cài đặt ở đúng một mục.
    pub fn open_settings(&self, section: Section, window: &mut Window, cx: &mut App) {
        self.prefs.update(cx, |prefs, _| prefs.section = section);
        self.dispatch(OpenSettings, window, cx);
    }

    /// Pane chứa tab này thành pane đang dùng.
    pub fn enter_tab(&self, tab: TabId, cx: &mut App) {
        self.layout.update(cx, |layout, cx| {
            if layout.workspace.active_tab().map(|t| t.id) != Some(tab) {
                layout.activate(tab, cx);
            }
        });
    }

    /// Chữ đang chọn trong một tab, gọn thành một dòng, để điền sẵn ô tìm.
    pub fn selected_text(&self, tab: TabId, cx: &App) -> Option<String> {
        let text = self.search.read(cx).selected_in(tab)?;
        let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        (line.chars().count() <= metrics::SEARCH_PREFILL).then_some(line)
    }

    /// Mở một file ở đúng trang và nhớ chỗ vừa rời để quay lại.
    pub fn open_page(
        &self,
        kind: TabKind,
        page: Option<PageIx>,
        target: Target,
        cx: &mut App,
    ) -> TabId {
        let tab = self.travel(kind, page, target, cx);
        (self.search).update(cx, |search, cx| search.jump(tab, page, None, cx));
        tab
    }

    /// Như [`Self::open_page`], tới đúng một đoạn và làm nó sáng lên.
    pub fn open_passage(
        &self,
        doc: DocId,
        passage: (TextPos, TextPos),
        target: Target,
        cx: &mut App,
    ) -> TabId {
        let tab = self.travel(TabKind::Pdf(doc), Some(passage.0.page), target, cx);
        (self.search).update(cx, |search, cx| search.show_passage(tab, passage, cx));
        tab
    }

    /// Mở ghi chú ở đúng một trích dẫn và làm nó sáng lên.
    pub fn open_quote(&self, note: NoteId, quote: QuotePlace, target: Target, cx: &mut App) {
        let tab = self.travel(TabKind::Note(note), None, target, cx);
        (self.search).update(cx, |search, cx| search.show_quote(tab, quote, cx));
    }

    /// Mở tab và ghi chỗ cũ của pane, để "Quay lại" về được.
    fn travel(&self, kind: TabKind, page: Option<PageIx>, target: Target, cx: &mut App) -> TabId {
        let before = self.layout.read(cx);
        let home = before.shows_home();
        let before = [0, 1].map(|i| before.active_in(i).filter(|_| !home));
        let opened = (self.layout).update(cx, |layout, cx| layout.open(kind, target, false, cx));
        self.reading.update(cx, |reading, cx| {
            // Pane mới tạo thì chưa có chỗ nào để về
            let from = before.get(opened.pane).copied().flatten();
            let Some(from) = from.filter(|_| !opened.new_pane) else {
                return;
            };
            let spot = reading.spot(from);
            if (spot.kind, spot.page) != (kind, page) {
                reading.leave(opened.pane, spot, cx);
                reading.land(opened.pane, opened.tab, page, cx);
            }
        });
        opened.tab
    }
}
