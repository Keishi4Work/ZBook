//! Pane, tab, vạch chia, nhóm gập. Luật mở và đóng nằm ở `zbook_core::workspace`; ở đây chỉ thêm phần nhìn.

use crate::model::tree::Section;
use crate::service::{ItemId, SavedLayout};
use crate::theme::tokens::{motion, size};
use crate::theme::tween::Tween;
use crate::theme::{metrics, still};
use gpui::{Context, Task};
use std::time::Duration;
use zbook_core::FolderId;
use zbook_core::workspace::{Opened, Pane, Side, Tab, TabId, TabKind, Target, Workspace};

/// Pane đang mở ra hoặc khép lại trong 200 ms.
#[derive(Clone, Debug)]
pub struct PaneMotion {
    /// Pane đang đổi nằm bên nào.
    pub side: Side,
    /// Phần hiện của pane đó so với bề rộng đích, 0 đến 1.
    pub shown: Tween<f32>,
    /// Ảnh chụp pane đang khép; `None` khi đang mở.
    pub closing: Option<Pane>,
}

#[derive(Default)]
pub struct Layout {
    pub workspace: Workspace,
    /// Trang tổng quan đang che các pane.
    pub home: bool,
    /// Phần bề rộng của pane trái.
    pub split: f32,
    pub folded: [bool; 2],
    pub tree_folded: bool,
    /// Các thư mục đang mở ra trong sidebar.
    pub open_folders: Vec<FolderId>,
    /// File dùng gần nhất trước.
    pub recent: Vec<ItemId>,
    pub motion: Option<PaneMotion>,
    /// Bề rộng vùng pane, `Shell` ghi lại trước mỗi lần vẽ.
    pub area: f32,
    motion_task: Option<Task<()>>,
    /// Số riêng của từng pane, đi theo pane khi pane kia đóng hay mở.
    pane_ids: [u64; 2],
    last_pane: u64,
}

/// Vị trí một pane trong vùng pane, tính bằng px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaneBox {
    pub x: f32,
    pub width: f32,
    /// Bề rộng để dàn nội dung; khác `width` khi đang chuyển động.
    pub content: f32,
}

impl Layout {
    pub fn load(saved: SavedLayout, home: bool, exists: impl Fn(ItemId) -> bool) -> Self {
        let mut workspace = saved.workspace;
        let gone: Vec<TabKind> = workspace
            .panes()
            .iter()
            .flat_map(|p| &p.tabs)
            .map(|t| t.kind)
            .filter(|k| ItemId::from_tab(*k).is_some_and(|i| !exists(i)))
            .collect();
        for kind in gone {
            workspace.close_kind(kind);
        }
        Self {
            workspace,
            home,
            split: saved.split.clamp(0.1, 0.9),
            folded: saved.folded,
            tree_folded: saved.tree_folded,
            open_folders: saved.open_folders,
            recent: saved.recent.into_iter().filter(|i| exists(*i)).collect(),
            pane_ids: [1, 2],
            last_pane: 2,
            ..Self::default()
        }
    }

    /// Đổi sang bố cục khác. Bề rộng vùng pane là của cửa sổ nên giữ nguyên.
    pub fn replace(&mut self, next: Self, cx: &mut Context<Self>) {
        let last = self.last_pane;
        *self = Self {
            area: self.area,
            pane_ids: if next.panes().len() == self.panes().len() {
                self.pane_ids
            } else {
                [last + 1, last + 2]
            },
            last_pane: last + 2,
            ..next
        };
        cx.notify();
    }

    /// Về đúng các tab lúc chụp `before`; bề rộng pane và nhóm gập giữ như bây giờ.
    pub fn restore(&mut self, before: SavedLayout, home: bool, cx: &mut Context<Self>) {
        self.workspace.restore(before.workspace);
        self.recent = before.recent;
        self.home = home;
        cx.notify();
    }

    /// Số riêng của pane đang ở vị trí `index`.
    pub fn pane_id(&self, index: usize) -> Option<u64> {
        self.pane_ids[..self.panes().len().clamp(1, 2)]
            .get(index)
            .copied()
    }

    pub fn save(&self) -> SavedLayout {
        SavedLayout {
            workspace: self.workspace.clone(),
            split: self.split,
            folded: self.folded,
            tree_folded: self.tree_folded,
            open_folders: self.open_folders.clone(),
            recent: self.recent.clone(),
        }
    }

    /// Trang tổng quan hiện khi được gọi, hoặc khi không còn tab nào.
    pub fn shows_home(&self) -> bool {
        self.home || self.workspace.panes().is_empty()
    }

    pub fn panes(&self) -> &[Pane] {
        self.workspace.panes()
    }

    pub fn is_split(&self) -> bool {
        self.panes().len() == 2
    }

    pub fn active_item(&self) -> Option<ItemId> {
        if self.shows_home() {
            return None;
        }
        self.workspace
            .active_tab()
            .and_then(|t| ItemId::from_tab(t.kind))
    }

    /// Tab đang mở ở pane `index`.
    pub fn active_in(&self, index: usize) -> Option<Tab> {
        let pane = self.panes().get(index)?;
        pane.tabs.get(pane.active).copied()
    }

    pub fn tab(&self, id: TabId) -> Option<Tab> {
        let (pane, at) = self.workspace.find(id)?;
        self.panes().get(pane)?.tabs.get(at).copied()
    }

    /// Pane và tab đang chứa file; ưu tiên pane đang focus.
    pub fn locate(&self, item: ItemId) -> Option<(usize, Tab)> {
        let kind = TabKind::from(item);
        let focused = self.workspace.focused();
        let mut found: Vec<(usize, Tab)> = self
            .panes()
            .iter()
            .enumerate()
            .flat_map(|(i, p)| p.tabs.iter().map(move |t| (i, *t)))
            .filter(|(_, t)| t.kind == kind)
            .collect();
        found.sort_by_key(|(i, _)| *i != focused);
        found.first().copied()
    }

    pub fn open(
        &mut self,
        kind: TabKind,
        target: Target,
        preview: bool,
        cx: &mut Context<Self>,
    ) -> Opened {
        // Đang ở trang tổng quan thì "pane kia" không có nghĩa: mở ngay tại chỗ.
        let target = match target {
            Target::Other if self.workspace.panes().is_empty() => Target::Focused,
            other => other,
        };
        let opened = self.workspace.open(kind, target, preview);
        self.home = false;
        // Pane đầu tiên thì không có gì để đẩy ra, hiện luôn
        if opened.new_pane && self.is_split() {
            self.start_opening(opened.pane, cx);
        }
        self.touch();
        cx.notify();
        opened
    }

    /// Thả một file từ sidebar. Ghi chú chỉ có một editor nên tab đang mở được dời tới chỗ thả.
    pub fn drop_item(&mut self, item: ItemId, target: Target, cx: &mut Context<Self>) {
        match self.locate(item) {
            Some((_, tab)) if !item.is_pdf() && !self.shows_home() => {
                self.move_tab(tab.id, target, cx)
            }
            _ => {
                self.open(item.into(), target, false, cx);
            }
        }
    }

    pub fn move_tab(&mut self, id: TabId, target: Target, cx: &mut Context<Self>) {
        let Some((from, _)) = self.workspace.find(id) else {
            return;
        };
        let before = self.panes().to_vec();
        let Some(opened) = self.workspace.move_tab(id, target) else {
            return;
        };
        self.home = false;
        if opened.new_pane {
            self.start_opening(opened.pane, cx);
        } else if before.len() == 2 && !self.is_split() {
            self.start_closing(from, before, cx);
        }
        self.touch();
        cx.notify();
    }

    pub fn activate(&mut self, id: TabId, cx: &mut Context<Self>) {
        if self.workspace.activate(id) {
            self.home = false;
            self.touch();
            cx.notify();
        }
    }

    pub fn keep(&mut self, id: TabId, cx: &mut Context<Self>) {
        if self.workspace.keep(id) {
            cx.notify();
        }
    }

    pub fn focus(&mut self, pane: usize, cx: &mut Context<Self>) {
        if pane < self.panes().len() && self.workspace.focused() != pane {
            self.workspace.focus(pane);
            self.touch();
            cx.notify();
        }
    }

    pub fn close(&mut self, id: TabId, cx: &mut Context<Self>) {
        let Some((from, _)) = self.workspace.find(id) else {
            return;
        };
        let before = self.panes().to_vec();
        if self.workspace.close(id).is_some() {
            if before.len() == 2 && !self.is_split() {
                self.start_closing(from, before, cx);
            }
            self.touch();
            cx.notify();
        }
    }

    pub fn close_others(&mut self, id: TabId, cx: &mut Context<Self>) {
        let Some((pane, _)) = self.workspace.find(id) else {
            return;
        };
        let others: Vec<TabId> = self.panes()[pane]
            .tabs
            .iter()
            .map(|t| t.id)
            .filter(|t| *t != id)
            .collect();
        for tab in others {
            self.workspace.close(tab);
        }
        cx.notify();
    }

    pub fn close_kind(&mut self, item: ItemId, cx: &mut Context<Self>) {
        let kind = TabKind::from(item);
        let before = self.panes().to_vec();
        let from = before
            .iter()
            .position(|p| p.tabs.iter().all(|t| t.kind == kind));
        if !self.workspace.close_kind(kind).is_empty()
            && let (Some(from), 2, false) = (from, before.len(), self.is_split())
        {
            self.start_closing(from, before, cx);
        }
        self.recent.retain(|i| *i != item);
        cx.notify();
    }

    /// File `old` đã nhập vào `new`: tab của nó mở `new`, ở đúng pane đang mở.
    pub fn swap_item(&mut self, old: ItemId, new: ItemId, cx: &mut Context<Self>) {
        while let Some((pane, tab)) = self.locate(old) {
            let shown = self.panes()[pane].tabs.get(self.panes()[pane].active) == Some(&tab);
            if shown {
                self.workspace.focus(pane);
                self.workspace.open(new.into(), Target::Focused, false);
            }
            self.workspace.close(tab.id);
        }
        self.recent.retain(|i| *i != old);
        self.touch();
        cx.notify();
    }

    /// Hoàn tác gỡ file: trả lại cả bố cục nếu từ đó chưa đổi gì, không thì mở lại các tab của nó đúng chỗ cũ.
    pub fn reopen(
        &mut self,
        item: ItemId,
        before: SavedLayout,
        after: &SavedLayout,
        home: bool,
        cx: &mut Context<Self>,
    ) {
        if self.save() == *after {
            self.replace(Self::load(before, home, |_| true), cx);
        } else {
            let (home, focused) = (self.home, self.workspace.active_tab());
            let kind = TabKind::from(item);
            for (index, pane) in before.workspace.panes().iter().enumerate() {
                let Some(at) = pane.tabs.iter().position(|t| t.kind == kind) else {
                    continue;
                };
                // Pane cũ có thể đã đóng: mở vào pane còn lại, không tự chia
                let index = index.min(self.panes().len().saturating_sub(1));
                let target = if self.panes().is_empty() {
                    Target::Focused
                } else {
                    Target::Pane {
                        index,
                        at: Some(at),
                    }
                };
                self.workspace.open(kind, target, pane.tabs[at].preview);
            }
            if let Some(tab) = focused {
                self.workspace.activate(tab.id);
            }
            self.home = home;
        }
        cx.notify();
    }

    /// `Ctrl+\`. Chỉ có một ghi chú thì mở file dùng gần nhất chưa mở ở bên cạnh.
    pub fn toggle_split(&mut self, cx: &mut Context<Self>) {
        if self.shows_home() {
            return;
        }
        let before = self.panes().to_vec();
        let focused = self.workspace.focused();
        let opened = self.workspace.toggle_split();
        if before.len() == 2 {
            self.start_closing(1 - focused, before, cx);
        } else if let Some(opened) = opened {
            self.start_opening(opened.pane, cx);
        } else if let Some(item) = self
            .recent
            .iter()
            .copied()
            .find(|i| self.locate(*i).is_none())
        {
            self.open(item.into(), Target::Other, false, cx);
        }
        self.touch();
        cx.notify();
    }

    pub fn cycle_recent(&mut self, cx: &mut Context<Self>) {
        if self.workspace.cycle_recent().is_some() {
            self.home = false;
            self.touch();
            cx.notify();
        }
    }

    pub fn go_home(&mut self, cx: &mut Context<Self>) {
        self.home = true;
        cx.notify();
    }

    pub fn leave_home(&mut self, cx: &mut Context<Self>) {
        self.home = false;
        cx.notify();
    }

    pub fn set_split(&mut self, split: f32, area: f32, cx: &mut Context<Self>) {
        let split = clamp_split(split, area);
        if (split - self.split).abs() > f32::EPSILON {
            self.split = split;
            cx.notify();
        }
    }

    /// Chia mặc định theo loại file: PDF rộng hơn ghi chú.
    pub fn reset_split(&mut self, cx: &mut Context<Self>) {
        self.split = self.default_split();
        cx.notify();
    }

    fn default_split(&self) -> f32 {
        let note = |i: usize| {
            self.active_in(i)
                .is_some_and(|t| matches!(t.kind, TabKind::Note(_)))
        };
        match (note(0), note(1)) {
            (false, true) => metrics::SPLIT_PDF_NOTE,
            (true, false) => 1.0 - metrics::SPLIT_PDF_NOTE,
            _ => 0.5,
        }
    }

    pub fn is_folded(&self, section: Section) -> bool {
        match section {
            Section::Tree => self.tree_folded,
            Section::Loose(group) => self.folded[group.index()],
        }
    }

    pub fn set_folded(&mut self, section: Section, folded: bool, cx: &mut Context<Self>) {
        let now = match section {
            Section::Tree => &mut self.tree_folded,
            Section::Loose(group) => &mut self.folded[group.index()],
        };
        if std::mem::replace(now, folded) != folded {
            cx.notify();
        }
    }

    pub fn open_folder(&mut self, id: FolderId, open: bool, cx: &mut Context<Self>) {
        if self.open_folders.contains(&id) == open {
            return;
        }
        match open {
            true => self.open_folders.push(id),
            false => self.open_folders.retain(|f| *f != id),
        }
        cx.notify();
    }

    /// Đưa file đang mở lên đầu danh sách dùng gần nhất.
    fn touch(&mut self) {
        if let Some(item) = self.active_item() {
            self.recent.retain(|i| *i != item);
            self.recent.insert(0, item);
        }
    }

    fn start_opening(&mut self, pane: usize, cx: &mut Context<Self>) {
        self.split = self.default_split();
        self.last_pane += 1;
        self.pane_ids = if pane == 0 {
            [self.last_pane, self.pane_ids[0]]
        } else {
            [self.pane_ids[0], self.last_pane]
        };
        self.start(side_of(pane), None, cx);
    }

    fn start_closing(&mut self, pane: usize, mut before: Vec<Pane>, cx: &mut Context<Self>) {
        let closing = before.swap_remove(pane);
        if pane == 0 {
            self.pane_ids.swap(0, 1);
        }
        self.start(side_of(pane), Some(closing), cx);
    }

    fn start(&mut self, side: Side, closing: Option<Pane>, cx: &mut Context<Self>) {
        if still(cx) {
            self.motion = None;
            return;
        }
        let (from, to) = if closing.is_some() {
            (1.0, 0.0)
        } else {
            (0.0, 1.0)
        };
        let now = cx.background_executor().now();
        self.motion = Some(PaneMotion {
            side,
            shown: Tween::new(from, to, motion::LAYOUT, now),
            closing,
        });
        self.motion_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(motion::LAYOUT.ms))
                .await;
            this.update(cx, |this, cx| {
                this.motion = None;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Bề rộng dàn nội dung của pane chứa tab này.
    pub fn content_width(&self, tab: TabId) -> f32 {
        let boxes = self.boxes(self.area, None);
        self.workspace
            .find(tab)
            .and_then(|(pane, _)| boxes.get(pane))
            .map_or(self.area, |b| b.content)
    }

    /// Vị trí các pane trong vùng rộng `area`. Khi đang khép, pane cũ vẫn nằm trong kết quả.
    pub fn boxes(&self, area: f32, shown: Option<(Side, f32)>) -> Vec<PaneBox> {
        let split = clamp_split(self.split, area);
        let line = size::DIVIDER;
        let left = (area * split).round();
        let widths = [left, area - left - line];
        match shown {
            None if self.is_split() => vec![
                PaneBox {
                    x: 0.0,
                    width: widths[0],
                    content: widths[0],
                },
                PaneBox {
                    x: left + line,
                    width: widths[1],
                    content: widths[1],
                },
            ],
            None => vec![PaneBox {
                x: 0.0,
                width: area,
                content: area,
            }],
            Some((side, part)) => {
                let moving = if side == Side::Left { 0 } else { 1 };
                let visible = (widths[moving] * part).round();
                let gap = if part > 0.0 { line } else { 0.0 };
                let rest = area - visible - gap;
                let shown = if moving == 0 {
                    [visible, rest]
                } else {
                    [rest, visible]
                };
                vec![
                    PaneBox {
                        x: 0.0,
                        width: shown[0],
                        content: widths[0],
                    },
                    PaneBox {
                        x: shown[0] + gap,
                        width: shown[1],
                        content: widths[1],
                    },
                ]
            }
        }
    }
}

pub fn side_of(pane: usize) -> Side {
    if pane == 0 { Side::Left } else { Side::Right }
}

/// Mỗi pane không dưới 360; vùng quá hẹp thì chia đôi.
pub fn clamp_split(split: f32, area: f32) -> f32 {
    if area <= 0.0 {
        return split;
    }
    let min = ((size::PANE_MIN + size::DIVIDER) / area).min(0.5);
    split.clamp(min, 1.0 - min)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_pane_keeps_360() {
        assert_eq!(clamp_split(0.1, 1000.0), 0.361);
        assert_eq!(clamp_split(0.95, 1000.0), 0.639);
        assert_eq!(clamp_split(0.9, 600.0), 0.5);
        let layout = Layout {
            split: 0.0,
            ..Layout::default()
        };
        let boxes = layout.boxes(1000.0, Some((Side::Right, 1.0)));
        assert!(boxes.iter().all(|b| b.width >= size::PANE_MIN), "{boxes:?}");
        assert_eq!(boxes[1].x + boxes[1].width, 1000.0);
    }

    #[test]
    fn new_pane_grows_without_rewrapping() {
        let layout = Layout {
            split: 0.5,
            ..Layout::default()
        };
        let half = layout.boxes(1001.0, Some((Side::Right, 0.5)));
        let full = layout.boxes(1001.0, Some((Side::Right, 1.0)));
        assert!(half[1].width < full[1].width);
        assert_eq!(half[1].content, full[1].width);
        assert_eq!(half[0].content, full[0].width);
        let start = layout.boxes(1001.0, Some((Side::Right, 0.0)));
        assert_eq!((start[0].width, start[1].width), (1001.0, 0.0));
    }
}
