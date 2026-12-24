//! Trạng thái dùng chung giữa các view (07 mục 10.1).

pub mod drag;
pub mod layout;
pub mod library;
pub mod prefs;

pub use drag::Drag;
pub use layout::Layout;
pub use library::Library;
pub use prefs::Prefs;

use crate::service::LibraryService;
use gpui::Entity;
use std::rc::Rc;

/// Các entity mà view nào cũng cần. Chép rẻ.
#[derive(Clone)]
pub struct Models {
    pub library: Entity<Library>,
    pub layout: Entity<Layout>,
    pub prefs: Entity<Prefs>,
    pub service: Rc<dyn LibraryService>,
}
