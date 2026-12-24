//! Trạng thái dùng chung giữa các view (07 mục 10.1).

pub mod drag;
pub mod layout;
pub mod library;
pub mod prefs;
pub mod progress;
pub mod search;

pub use drag::Drag;
pub use layout::Layout;
pub use library::Library;
pub use prefs::Prefs;
pub use search::Search;

use crate::service::LibraryService;
use gpui::{Action, App, Entity, FocusHandle, Window};
use std::rc::Rc;

/// Các entity mà view nào cũng cần. Chép rẻ.
#[derive(Clone)]
pub struct Models {
    pub library: Entity<Library>,
    pub layout: Entity<Layout>,
    pub prefs: Entity<Prefs>,
    pub drag: Entity<Drag>,
    pub search: Entity<Search>,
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
}
