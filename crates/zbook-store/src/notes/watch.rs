//! Theo dõi thư mục project. Chỉ báo "có gì đó đổi": việc đổi thế nào do `io-notes` tự đọc đĩa mà
//! kết luận, nên bỏ sót hay gộp sự kiện không làm sai, chỉ làm chậm.

use std::path::{Path, PathBuf};

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use super::names::AUX_PREFIX;

/// Còn giữ thì còn theo dõi.
pub struct ProjectWatch {
    _watcher: RecommendedWatcher,
}

/// Bỏ sự kiện "có người đọc": chính lần đọc của app cũng sinh ra nó, và sẽ lặp mãi. Bỏ luôn sự kiện
/// chỉ gồm file phụ của app.
fn matters(e: &Event) -> bool {
    let aux = |p: &PathBuf| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(AUX_PREFIX))
    };
    e.need_rescan()
        || (!matches!(e.kind, EventKind::Access(_))
            && !(e.paths.iter().all(aux) && !e.paths.is_empty()))
}

pub(super) fn start(
    dir: &Path,
    changed: impl Fn() + Send + 'static,
) -> notify::Result<ProjectWatch> {
    let mut watcher = notify::recommended_watcher(move |r: notify::Result<Event>| {
        // Lỗi của watcher cũng là lý do để kiểm lại một lượt.
        if r.as_ref().map_or(true, matters) {
            changed();
        }
    })?;
    watcher.watch(dir, RecursiveMode::Recursive)?;
    Ok(ProjectWatch { _watcher: watcher })
}
