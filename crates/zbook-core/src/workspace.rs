//! Pane và tab. Tối đa 2 pane là do kiểu dữ liệu (N8), không phải do view kiểm.

use crate::ids::{DocId, NoteId};
use arrayvec::ArrayVec;
use serde::{Deserialize, Serialize};

/// Nội dung một tab. `Progress` là tab Tiến độ, không phải file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum TabKind {
    Pdf(DocId),
    Note(NoteId),
    Progress,
}

/// Định danh một tab trong phiên; cùng một PDF ở hai pane là hai tab khác nhau.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TabId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tab {
    pub id: TabId,
    pub kind: TabKind,
    /// Tab xem trước (chữ nghiêng). Mỗi pane có tối đa một.
    pub preview: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pane {
    pub tabs: Vec<Tab>,
    pub active: usize,
    /// Thứ tự dùng gần nhất, cho `Ctrl+Tab`. Phần tử đầu là tab đang mở.
    pub recent: Vec<TabId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}

/// Mở vào đâu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Pane đang focus. Bấm chuột luôn dùng cái này: app không tự chia pane.
    Focused,
    /// Pane kia (`Ctrl+Enter`, `Alt+click`, link trong note). Đang có một pane thì mở pane thứ hai.
    Other,
    /// Thả vào mép khi có 1 pane, hoặc vào pane bên đó khi có 2.
    Side(Side),
    /// Thả vào giữa pane có sẵn, tùy chọn vị trí trong dải tab.
    Pane { index: usize, at: Option<usize> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened {
    pub tab: TabId,
    pub pane: usize,
    /// Pane này vừa được tạo: giao diện chạy chuyển động mở pane.
    pub new_pane: bool,
    /// Tab đã có sẵn, chỉ chuyển tới (note chỉ có một editor).
    pub reused: bool,
}

/// Trạng thái pane và tab. Trường để riêng tư: mọi thay đổi đi qua hàm dưới đây.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    panes: ArrayVec<Pane, 2>,
    focused: usize,
    next_tab: u64,
}

impl Workspace {
    pub fn panes(&self) -> &[Pane] {
        &self.panes
    }

    /// 0 khi chưa có pane nào.
    pub fn focused(&self) -> usize {
        self.focused
    }

    pub fn focus(&mut self, _pane: usize) {
        unimplemented!()
    }

    pub fn active_tab(&self) -> Option<Tab> {
        unimplemented!()
    }

    pub fn find(&self, _tab: TabId) -> Option<(usize, usize)> {
        unimplemented!()
    }

    /// `preview`: mở thử, thay tab xem trước đang có của pane đó.
    pub fn open(&mut self, _kind: TabKind, _target: Target, _preview: bool) -> Opened {
        unimplemented!()
    }

    /// Kéo một tab đang mở. Kéo tab cuối khỏi một pane thì pane đó đóng.
    pub fn move_tab(&mut self, _tab: TabId, _target: Target) -> Option<Opened> {
        unimplemented!()
    }

    pub fn activate(&mut self, _tab: TabId) -> bool {
        unimplemented!()
    }

    /// Giữ tab xem trước lại (đọc lâu, sửa, bấm đúp).
    pub fn keep(&mut self, _tab: TabId) -> bool {
        unimplemented!()
    }

    pub fn close(&mut self, _tab: TabId) -> Option<Tab> {
        unimplemented!()
    }

    /// Gỡ PDF, xóa note: đóng mọi tab của nó.
    pub fn close_kind(&mut self, _kind: TabKind) -> Vec<Tab> {
        unimplemented!()
    }

    /// `Ctrl+\`: đang 2 pane thì đóng pane không focus, dồn tab của nó sang; đang 1 pane thì mở pane thứ hai
    /// với tab dùng gần nhất.
    pub fn toggle_split(&mut self) -> Option<Opened> {
        unimplemented!()
    }

    /// Tab kế theo thứ tự dùng gần nhất.
    pub fn cycle_recent(&mut self) -> Option<TabId> {
        unimplemented!()
    }

    /// Bất biến: không pane rỗng, `active` và `focused` hợp lệ, tối đa một tab xem trước mỗi pane, note không lặp,
    /// `TabId` không trùng. Dữ liệu đọc từ `layout_json` phải qua đây.
    pub fn repair(self) -> Self {
        unimplemented!()
    }
}

/// Khóa sắp xếp dạng phân số cho `sort_key`: kéo xếp chỉ sửa một dòng. `None` là đầu hoặc cuối danh sách.
pub fn sort_key_between(_before: Option<&str>, _after: Option<&str>) -> String {
    unimplemented!()
}
