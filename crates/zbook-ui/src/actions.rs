//! Mọi thao tác là một action có tên: phím tắt, menu, bảng lệnh và test cùng gọi (07 mục 10.1).
//! Bảng phím theo `docs/06-ui-design.md` mục 5.

use crate::service::ItemId;
use gpui::{Action, App, KeyBinding, actions};
use std::path::PathBuf;
use zbook_core::workspace::TabId;
use zbook_core::{DocId, ProjectId};

actions!(
    zbook,
    [
        /// Mở nhanh theo tên file.
        QuickOpen,
        /// Bảng lệnh.
        CommandPalette,
        SearchProject,
        ToggleSplit,
        FocusLeftPane,
        FocusRightPane,
        FocusSidebar,
        NextRecentTab,
        CloseTab,
        CloseOtherTabs,
        KeepTab,
        /// Đưa tab đang mở sang pane trái, tương đương thả vào mép trái.
        OpenTabLeft,
        OpenTabRight,
        /// Dời tab trong dải.
        TabBack,
        TabForward,
        ToggleSidebar,
        SplitEven,
        SplitLeft,
        SplitRight,
        GoHome,
        /// Dựng lại bố cục lần trước.
        ContinueReading,
        SwitchProject,
        CreateProject,
        OpenProjectFolder,
        AddPdfs,
        /// `Ctrl+N`: tạo ghi chú rồi vào viết ngay.
        NewNote,
        /// Nút `+`: tạo ghi chú, đặt tên tại chỗ.
        NewNoteInline,
        ToggleTheme,
        /// Tab Tiến độ.
        OpenProgress,
        OpenSettings,
        UndoLast,
        /// Đóng lớp trên cùng, hủy kéo.
        Cancel,
        // Hàng đang chọn trong sidebar
        RowUp,
        RowDown,
        RowOpen,
        RowOpenBeside,
        RowRename,
        RowRemove,
        RowMoveUp,
        RowMoveDown,
        RowMenu,
        RowFold,
        RowUnfold,
        // Danh sách trong lớp nổi
        ListUp,
        ListDown,
        ListConfirm,
        ListConfirmBeside,
        // Trang PDF
        PdfZoomIn,
        PdfZoomOut,
        /// Vừa bề rộng.
        PdfFit,
        PdfLineUp,
        PdfLineDown,
        PdfScreenUp,
        PdfScreenDown,
        PdfStart,
        PdfEnd,
        PdfCopy,
    ]
);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Focused,
    Beside,
    Left,
    Right,
}

/// Mở một file.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = zbook, no_json)]
pub struct OpenItem {
    pub item: ItemId,
    pub place: Place,
    /// Giữ tab, không chỉ xem trước.
    pub keep: bool,
}

macro_rules! item_actions {
    ($($(#[$doc:meta])* $name:ident($ty:ty);)*) => {$(
        $(#[$doc])*
        #[derive(Clone, Debug, PartialEq, Action)]
        #[action(namespace = zbook, no_json)]
        pub struct $name(pub $ty);
    )*};
}

item_actions! {
    RenameItem(ItemId);
    /// Gỡ PDF khỏi project hoặc chuyển ghi chú vào Thùng rác.
    RemoveItem(ItemId);
    RevealItem(ItemId);
    OpenCompanion(DocId);
    MarkRead(DocId);
    MarkFinished(DocId);
    LocatePdf(DocId);
    OpenProject(ProjectId);
    RenameProject(ProjectId);
    RemoveProject(ProjectId);
    RevealProject(ProjectId);
    ActivateTab(TabId);
    CloseTabById(TabId);
    CreateNoteNamed(String);
    SearchContent(String);
    /// Danh sách file không phải PDF vừa bị bỏ qua.
    ShowSkipped(Vec<PathBuf>);
    /// Báo một việc không làm được.
    ShowError(String);
}

pub const SHELL: &str = "Zbook";
pub const SIDEBAR: &str = "Sidebar";
/// Mọi lớp nổi có danh sách: mở nhanh, menu.
pub const LIST: &str = "List";
pub const PDF: &str = "Pdf";

/// Phím dùng ở cả bảng phím lẫn nhãn trên menu.
pub mod keys {
    pub const QUICK_OPEN: &str = "ctrl-p";
    pub const SEARCH_PROJECT: &str = "ctrl-shift-f";
    pub const SPLIT: &str = "ctrl-\\";
    pub const LEFT_PANE: &str = "ctrl-1";
    pub const RIGHT_PANE: &str = "ctrl-2";
    pub const NEXT_TAB: &str = "ctrl-tab";
    pub const CLOSE_TAB: &str = "ctrl-w";
    pub const SIDEBAR: &str = "ctrl-shift-b";
    pub const NEW_NOTE: &str = "ctrl-n";
    pub const RENAME: &str = "f2";
    pub const REMOVE: &str = "delete";
    pub const MOVE_UP: &str = "alt-up";
    pub const MOVE_DOWN: &str = "alt-down";
    pub const OPEN_BESIDE: &str = "alt-enter";
    pub const CONFIRM: &str = "enter";
    pub const CONFIRM_BESIDE: &str = "ctrl-enter";
    pub const CANCEL: &str = "escape";
}

/// Nhãn phím như hình: `Ctrl Shift B`, `Alt ↑`.
pub fn key_label(binding: &str) -> String {
    key_parts(binding).join(" ")
}

pub fn key_parts(binding: &str) -> Vec<String> {
    // Phím `-` không dùng trong bảng nên tách bằng `-` là đủ.
    binding
        .split('-')
        .map(|part| match part {
            "ctrl" => "Ctrl".to_owned(),
            "alt" => "Alt".to_owned(),
            "shift" => "Shift".to_owned(),
            "up" => "↑".to_owned(),
            "down" => "↓".to_owned(),
            "delete" => "Del".to_owned(),
            "escape" => "Esc".to_owned(),
            "enter" => "Enter".to_owned(),
            "tab" => "Tab".to_owned(),
            other => other.to_uppercase(),
        })
        .collect()
}

/// Gắn phím. Gọi sau `gpui_kit::init` để thắng phím của ô nhập khi cùng ngữ cảnh.
pub fn bind_keys(cx: &mut App) {
    let shell = Some(SHELL);
    let side = Some("Sidebar && !Input");
    // `List` là lớp cha; ô tìm bên trong có ngữ cảnh `Input`.
    let list = Some("List");
    let list_input = Some("List > Input");
    cx.bind_keys([
        KeyBinding::new(keys::QUICK_OPEN, QuickOpen, shell),
        KeyBinding::new(keys::SEARCH_PROJECT, SearchProject, shell),
        KeyBinding::new(keys::SPLIT, ToggleSplit, shell),
        KeyBinding::new(keys::LEFT_PANE, FocusLeftPane, shell),
        KeyBinding::new(keys::RIGHT_PANE, FocusRightPane, shell),
        KeyBinding::new(keys::NEXT_TAB, NextRecentTab, shell),
        KeyBinding::new(keys::CLOSE_TAB, CloseTab, shell),
        KeyBinding::new(keys::SIDEBAR, ToggleSidebar, shell),
        KeyBinding::new(keys::NEW_NOTE, NewNote, shell),
        KeyBinding::new(keys::CANCEL, Cancel, shell),
        KeyBinding::new("up", RowUp, side),
        KeyBinding::new("down", RowDown, side),
        KeyBinding::new("left", RowFold, side),
        KeyBinding::new("right", RowUnfold, side),
        KeyBinding::new("enter", RowOpen, side),
        KeyBinding::new(keys::OPEN_BESIDE, RowOpenBeside, side),
        KeyBinding::new(keys::RENAME, RowRename, side),
        KeyBinding::new(keys::REMOVE, RowRemove, side),
        KeyBinding::new(keys::MOVE_UP, RowMoveUp, side),
        KeyBinding::new(keys::MOVE_DOWN, RowMoveDown, side),
        KeyBinding::new("shift-f10", RowMenu, side),
        KeyBinding::new("menu", RowMenu, side),
    ]);
    let pdf = Some(PDF);
    cx.bind_keys([
        KeyBinding::new("ctrl-=", PdfZoomIn, pdf),
        KeyBinding::new("ctrl-+", PdfZoomIn, pdf),
        KeyBinding::new("ctrl--", PdfZoomOut, pdf),
        KeyBinding::new("ctrl-0", PdfFit, pdf),
        KeyBinding::new("up", PdfLineUp, pdf),
        KeyBinding::new("down", PdfLineDown, pdf),
        KeyBinding::new("pageup", PdfScreenUp, pdf),
        KeyBinding::new("pagedown", PdfScreenDown, pdf),
        KeyBinding::new("home", PdfStart, pdf),
        KeyBinding::new("end", PdfEnd, pdf),
        KeyBinding::new("ctrl-c", PdfCopy, pdf),
        KeyBinding::new("ctrl-z", UndoLast, pdf),
    ]);
    for context in [list, list_input] {
        cx.bind_keys([
            KeyBinding::new("up", ListUp, context),
            KeyBinding::new("down", ListDown, context),
            KeyBinding::new(keys::CONFIRM, ListConfirm, context),
            KeyBinding::new(keys::CONFIRM_BESIDE, ListConfirmBeside, context),
            KeyBinding::new(keys::CANCEL, Cancel, context),
        ]);
    }
    // Esc trong ô đổi tên và hộp thoại cũng phải ra tới app.
    cx.bind_keys([KeyBinding::new(keys::CANCEL, Cancel, Some("Zbook > Input"))]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_match_the_menus() {
        assert_eq!(key_label(keys::SIDEBAR), "Ctrl Shift B");
        assert_eq!(key_label(keys::SPLIT), "Ctrl \\");
        assert_eq!(key_label(keys::MOVE_UP), "Alt ↑");
        assert_eq!(key_label(keys::RENAME), "F2");
        assert_eq!(key_label(keys::REMOVE), "Del");
    }
}
