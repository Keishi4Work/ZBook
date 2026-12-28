//! Mọi thao tác là một action có tên: phím tắt, menu, bảng lệnh và test cùng gọi (07 mục 10.1).
//! Bảng phím theo `docs/06-ui-design.md` mục 5.

use crate::listen::Paint;
use crate::model::search::{QuotePlace, SearchScope};
use crate::service::{Entry, ItemId, Mark};
use gpui::{Action, App, KeyBinding, SharedString, actions};
use std::path::PathBuf;
use zbook_core::anchor::{LinkTarget, TextPos};
use zbook_core::workspace::TabId;
use zbook_core::{DocId, FolderId, NoteId, PageIx, ProjectId};

actions!(
    zbook,
    [
        /// Mở nhanh theo tên file.
        QuickOpen,
        /// Bảng lệnh.
        CommandPalette,
        SearchProject,
        /// `Ctrl+F`: tìm trong file đang mở ở pane đang focus.
        FindInFile,
        FindNext,
        FindPrevious,
        CloseFind,
        /// Về chỗ đang đọc trước cú nhảy gần nhất.
        GoBack,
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
        /// Về trang tổng quan của project đang mở.
        GoHome,
        /// Về trang chủ, nơi có mọi project.
        OpenLibrary,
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
        /// `Ctrl+K` trong ghi chú: bọc chữ đang chọn thành liên kết.
        NoteLink,
        /// `Ctrl+Enter`: kiểm tra đoạn vừa viết dưới một trích dẫn.
        NoteCheck,
        ToggleTheme,
        /// Tab Tiến độ.
        OpenProgress,
        OpenSettings,
        /// Chạy lại việc nền đã dừng hẳn.
        RetryJobs,
        /// Mở hoặc đóng mục lục của PDF đang xem.
        ToggleOutline,
        /// Ô nhập số trang của PDF đang xem.
        GoToPage,
        /// Hộp xóa dữ liệu của PDF đang xem.
        ClearShownBook,
        AskTyped,
        /// Nghe từ chỗ đang đọc, đang nghe thì tạm dừng.
        ListenBook,
        /// Cài đặt, mục Giọng đọc.
        OpenVoiceSettings,
        /// Mở hộp xuất sách nói của PDF đang hiện.
        ExportShownBook,
        UndoLast,
        /// Thoát app, sau khi mọi chữ đã nằm trên đĩa.
        Quit,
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
        /// Chuyển các hàng đang chọn vào một thư mục.
        RowMoveTo,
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
        /// Trích đoạn chọn vào ghi chú.
        PdfQuote,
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

/// Kiểu chữ trong ghi chú.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextMark {
    Bold,
    Italic,
    Strike,
    Code,
    Math,
}

/// Bật hoặc tắt một kiểu cho chữ đang chọn trong ghi chú.
#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = zbook, no_json)]
pub struct NoteFormat(pub TextMark);

/// Mở một file.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = zbook, no_json)]
pub struct OpenItem {
    pub item: ItemId,
    pub place: Place,
    /// Giữ tab, không chỉ xem trước.
    pub keep: bool,
}

/// Mở một file ở đúng trang. Ghi chỗ cũ để quay lại được.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = zbook, no_json)]
pub struct OpenPage {
    pub item: ItemId,
    pub page: Option<PageIx>,
    pub place: Place,
}

/// Mở bảng Việc nền.
#[derive(Clone, Debug, Default, PartialEq, Action)]
#[action(namespace = zbook, no_json)]
pub struct OpenJobs {
    /// Mở thẳng danh sách trang lỗi của file này.
    pub failed: Option<DocId>,
    /// Mép trái của bảng. `None`: trên chân sidebar.
    pub left: Option<f32>,
}

/// Trích một đoạn PDF vào ghi chú đang mở ở pane kia, không có thì vào ghi chú kèm.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = zbook, no_json)]
pub struct QuotePassage {
    pub doc: DocId,
    pub span: (TextPos, TextPos),
    /// Lời của người học, đặt ngay dưới trích dẫn. Rỗng thì con trỏ chờ ở đó.
    pub said: String,
}

/// Bấm liên kết `zbook://` trong ghi chú ở tab `from`. `quote` là chữ của khối trích chứa nó.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = zbook, no_json)]
pub struct OpenQuoteSource {
    pub from: TabId,
    pub link: LinkTarget,
    pub quote: String,
}

/// Bấm dấu ở lề PDF trong tab `from`: tới chỗ đã trích trong ghi chú.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = zbook, no_json)]
pub struct OpenNoteQuote {
    pub from: TabId,
    pub note: NoteId,
    pub quote: QuotePlace,
}

/// Đánh dấu tay các trang. `said` là lời báo kèm "Hoàn tác"; rỗng thì không báo.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = zbook, no_json)]
pub struct MarkPages {
    pub marks: Vec<Mark>,
    pub said: SharedString,
}

/// Đánh dấu một đoạn PDF còn vướng. `quote` khác rỗng thì đoạn là câu đó, tìm từ `span`.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = zbook, no_json)]
pub struct MarkStuck {
    pub doc: DocId,
    pub span: (TextPos, TextPos),
    pub quote: String,
}

/// Gỡ hoặc đặt lại dấu "còn vướng" của một đoạn.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = zbook, no_json)]
pub struct SetStuck {
    pub passage: i64,
    pub stuck: bool,
}

/// Dời các dòng này vào cuối thư mục `to`.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = zbook, no_json)]
pub struct PlaceEntries {
    pub entries: Vec<Entry>,
    /// `None`: ra ngoài mọi thư mục.
    pub to: Option<FolderId>,
}

/// Tạo thư mục, gom luôn các dòng này vào đó.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = zbook, no_json)]
pub struct MakeFolder {
    /// `None`: đặt tên mặc định rồi sửa tại chỗ.
    pub name: Option<String>,
    pub parent: Option<FolderId>,
    pub entries: Vec<Entry>,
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
    MarkUnfinished(DocId);
    /// Hộp chọn phần dữ liệu của một PDF để xóa.
    ClearBook(DocId);
    /// Hộp đánh dấu theo khoảng trang.
    MarkRange(DocId);
    SetSearchScope(SearchScope);
    LocatePdf(DocId);
    /// Đọc tiếp bằng nội dung mới của một file đã đổi.
    UseNewFile(DocId);
    /// Làm lại các trang chưa nhận dạng được của một PDF.
    RetryPages(DocId);
    /// Tốc độ nghe, tính bằng phần trăm.
    ListenRate(u32);
    ListenPaint(Paint);
    /// Hộp xuất sách nói.
    ExportBook(DocId);
    StopExport(DocId);
    RevealFile(PathBuf);
    /// Tạm dừng (`true`) hoặc chạy tiếp việc nhận dạng chữ của mọi file.
    PauseOcr(bool);
    OpenProject(ProjectId);
    RenameProject(ProjectId);
    RemoveProject(ProjectId);
    RevealProject(ProjectId);
    ActivateTab(TabId);
    CloseTabById(TabId);
    CreateNoteNamed(String);
    SearchContent(String);
    /// Hộp chọn thư mục cho các dòng này.
    MoveTo(Vec<Entry>);
    RenameFolder(FolderId);
    /// Hoàn tác đúng một bước, dù sau đó đã làm việc khác.
    UndoStep(u64);
    /// Gỡ thư mục, đưa mọi thứ bên trong lên thư mục chứa nó.
    DissolveFolder(FolderId);
    RevealFolder(FolderId);
    AddPdfsTo(FolderId);
    NewNoteIn(FolderId);
    /// Danh sách file không phải PDF vừa bị bỏ qua.
    ShowSkipped(Vec<PathBuf>);
    /// Báo một việc không làm được.
    ShowError(String);
}

pub const SHELL: &str = "Zbook";
pub const SIDEBAR: &str = "Sidebar";
/// Mọi lớp nổi có danh sách: mở nhanh, menu.
pub const LIST: &str = "List";
/// Bảng tìm trong nội dung, nằm trong sidebar.
pub const SEARCH: &str = "Search";
/// Tab Tiến độ.
pub const PROGRESS: &str = "Progress";
/// Thanh tìm trong một file.
pub const FIND: &str = "Find";
pub const PDF: &str = "Pdf";
/// Mục lục nằm trong pane PDF.
pub const OUTLINE: &str = "Outline";

/// Phím dùng ở cả bảng phím lẫn nhãn trên menu.
pub mod keys {
    pub const QUICK_OPEN: &str = "ctrl-p";
    pub const SEARCH_PROJECT: &str = "ctrl-shift-f";
    pub const FIND: &str = "ctrl-f";
    pub const BACK: &str = "alt-left";
    pub const PREVIOUS: &str = "shift-enter";
    pub const SPLIT: &str = "ctrl-\\";
    pub const LEFT_PANE: &str = "ctrl-1";
    pub const RIGHT_PANE: &str = "ctrl-2";
    pub const NEXT_TAB: &str = "ctrl-tab";
    pub const CLOSE_TAB: &str = "ctrl-w";
    pub const LIBRARY: &str = "alt-home";
    pub const SIDEBAR: &str = "ctrl-shift-b";
    pub const NEW_NOTE: &str = "ctrl-n";
    pub const RENAME: &str = "f2";
    pub const REMOVE: &str = "delete";
    pub const MOVE_UP: &str = "alt-up";
    pub const MOVE_DOWN: &str = "alt-down";
    pub const MOVE_TO: &str = "ctrl-shift-m";
    pub const OPEN_BESIDE: &str = "alt-enter";
    pub const CONFIRM: &str = "enter";
    pub const CONFIRM_BESIDE: &str = "ctrl-enter";
    pub const CANCEL: &str = "escape";
    pub const QUOTE: &str = "ctrl-shift-e";
    pub const ASK: &str = "ctrl-j";
    pub const OUTLINE: &str = "ctrl-shift-o";
    pub const LISTEN: &str = "ctrl-shift-l";
    pub const GO_TO_PAGE: &str = "ctrl-g";
    pub const BOLD: &str = "ctrl-b";
    pub const ITALIC: &str = "ctrl-i";
    pub const CODE: &str = "ctrl-e";
    pub const LINK: &str = "ctrl-k";
    pub const MATH: &str = "ctrl-m";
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
            "left" => "←".to_owned(),
            "delete" => "Del".to_owned(),
            "escape" => "Esc".to_owned(),
            "enter" => "Enter".to_owned(),
            "tab" => "Tab".to_owned(),
            "home" => "Home".to_owned(),
            other => other.to_uppercase(),
        })
        .collect()
}

/// Gắn phím. Gọi sau `gpui_kit::init` để thắng phím của ô nhập khi cùng ngữ cảnh.
pub fn bind_keys(cx: &mut App) {
    crate::views::note::init(cx);
    let shell = Some(SHELL);
    // Bảng tìm che danh sách file: phím của hàng không được đụng tới file đang khuất
    let side = Some("Sidebar && !Input && !Search");
    // `List` là lớp cha; ô tìm bên trong có ngữ cảnh `Input`.
    let list = Some("List");
    let list_input = Some("List > Input");
    cx.bind_keys([
        KeyBinding::new(keys::QUICK_OPEN, QuickOpen, shell),
        KeyBinding::new(keys::SEARCH_PROJECT, SearchProject, shell),
        KeyBinding::new(keys::FIND, FindInFile, shell),
        KeyBinding::new(keys::BACK, GoBack, shell),
        KeyBinding::new(keys::ASK, AskTyped, shell),
        KeyBinding::new(keys::OUTLINE, ToggleOutline, shell),
        KeyBinding::new(keys::LISTEN, ListenBook, shell),
        KeyBinding::new(keys::GO_TO_PAGE, GoToPage, shell),
        KeyBinding::new(keys::SPLIT, ToggleSplit, shell),
        KeyBinding::new(keys::LEFT_PANE, FocusLeftPane, shell),
        KeyBinding::new(keys::RIGHT_PANE, FocusRightPane, shell),
        KeyBinding::new(keys::NEXT_TAB, NextRecentTab, shell),
        KeyBinding::new(keys::CLOSE_TAB, CloseTab, shell),
        KeyBinding::new(keys::LIBRARY, OpenLibrary, shell),
        KeyBinding::new(keys::SIDEBAR, ToggleSidebar, shell),
        KeyBinding::new(keys::NEW_NOTE, NewNote, shell),
        KeyBinding::new(keys::MOVE_TO, RowMoveTo, shell),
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
        KeyBinding::new("ctrl-z", UndoLast, side),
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
        KeyBinding::new(keys::QUOTE, PdfQuote, pdf),
        KeyBinding::new("ctrl-z", UndoLast, pdf),
    ]);
    let (search, search_input) = (Some(SEARCH), Some("Search > Input"));
    for context in [list, list_input, search_input, search] {
        cx.bind_keys([
            KeyBinding::new("up", ListUp, context),
            KeyBinding::new("down", ListDown, context),
            KeyBinding::new(keys::CANCEL, Cancel, context),
        ]);
    }
    // Bàn phím đang ở một nút trong bảng tìm thì Enter là bấm nút đó
    for context in [list, list_input, search_input] {
        cx.bind_keys([
            KeyBinding::new(keys::CONFIRM, ListConfirm, context),
            KeyBinding::new(keys::CONFIRM_BESIDE, ListConfirmBeside, context),
        ]);
    }
    let progress = Some(PROGRESS);
    cx.bind_keys([
        KeyBinding::new("up", RowUp, progress),
        KeyBinding::new("down", RowDown, progress),
        KeyBinding::new("left", RowFold, progress),
        KeyBinding::new("right", RowUnfold, progress),
        KeyBinding::new("enter", RowOpen, progress),
        KeyBinding::new("shift-f10", RowMenu, progress),
        KeyBinding::new("menu", RowMenu, progress),
    ]);
    let outline = Some(OUTLINE);
    cx.bind_keys([
        KeyBinding::new("up", RowUp, outline),
        KeyBinding::new("down", RowDown, outline),
        KeyBinding::new("left", RowFold, outline),
        KeyBinding::new("right", RowUnfold, outline),
        KeyBinding::new("enter", RowOpen, outline),
        KeyBinding::new(keys::CANCEL, Cancel, outline),
    ]);
    // Ô nhập có thể tự dùng hai phím này
    cx.bind_keys([
        KeyBinding::new(keys::FIND, FindInFile, Some("Zbook > Input")),
        KeyBinding::new(keys::BACK, GoBack, Some("Zbook > Input")),
    ]);
    // Esc trong ô đổi tên và hộp thoại cũng phải ra tới app.
    cx.bind_keys([KeyBinding::new(keys::CANCEL, Cancel, Some("Zbook > Input"))]);
    // Sau cùng, để Esc ở đây chỉ đóng thanh tìm
    let find_input = Some("Find > Input");
    cx.bind_keys([
        KeyBinding::new(keys::CONFIRM, FindNext, find_input),
        KeyBinding::new(keys::PREVIOUS, FindPrevious, find_input),
        KeyBinding::new(keys::CANCEL, CloseFind, Some("Find")),
        KeyBinding::new(keys::CANCEL, CloseFind, find_input),
    ]);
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
