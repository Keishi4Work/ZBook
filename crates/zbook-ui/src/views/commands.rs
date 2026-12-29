//! Bảng lệnh sau dấu `>`. Mọi thao tác kéo thả đều có lệnh tương ứng ở đây.

use crate::actions::*;
use crate::strings as s;
use crate::theme::IconName;
use gpui::Action;

pub struct Command {
    pub icon: IconName,
    pub label: &'static str,
    pub key: Option<&'static str>,
    pub action: Box<dyn Action>,
}

/// Tình trạng khung lúc mở bảng lệnh, để tên lệnh nói đúng việc sẽ xảy ra.
#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    pub project: bool,
    pub split: bool,
    /// Có tab đang mở và không ở trang tổng quan.
    pub reading: bool,
    pub sidebar: bool,
    /// Có hàng đang chọn trong sidebar.
    pub row: bool,
    /// Có một PDF đang hiện.
    pub pdf: bool,
    /// AI đang bật.
    pub ai: bool,
    /// Bản cài có phần nghe sách.
    pub listen: bool,
    /// Đã tải giọng.
    pub voice: bool,
}

pub fn commands(state: State) -> Vec<Command> {
    let mut list = Vec::new();
    let mut add = |when: bool, icon, label, key, action: Box<dyn Action>| {
        if when {
            list.push(Command {
                icon,
                label,
                key,
                action,
            });
        }
    };
    let (split, sidebar) = (
        if state.split {
            s::CMD_UNSPLIT
        } else {
            s::CMD_SPLIT
        },
        if state.sidebar {
            s::CMD_HIDE_SIDEBAR
        } else {
            s::CMD_SHOW_SIDEBAR
        },
    );
    let State {
        project,
        reading,
        row,
        ..
    } = state;
    let split_open = reading && state.split;
    use IconName as I;
    add(
        reading,
        I::Columns2,
        split,
        Some(keys::SPLIT),
        Box::new(ToggleSplit),
    );
    add(
        project,
        I::NotebookPen,
        s::NEW_NOTE,
        Some(keys::NEW_NOTE),
        Box::new(NewNote),
    );
    add(
        project,
        I::FilePlus,
        s::CMD_ADD_PDF,
        None,
        Box::new(AddPdfs),
    );
    add(
        project,
        I::PanelLeft,
        sidebar,
        Some(keys::SIDEBAR),
        Box::new(ToggleSidebar),
    );
    add(project, I::BookOpen, s::CMD_HOME, None, Box::new(GoHome));
    add(
        true,
        I::Library,
        s::CHANGE_PROJECT,
        None,
        Box::new(SwitchProject),
    );
    add(true, I::Moon, s::CMD_THEME, None, Box::new(ToggleTheme));
    add(
        true,
        I::Settings,
        s::CMD_SETTINGS,
        None,
        Box::new(OpenSettings),
    );
    // Từ đây là lệnh thêm, hình chỉ vẽ tám lệnh trên
    add(
        project,
        I::House,
        s::CMD_LIBRARY,
        Some(keys::LIBRARY),
        Box::new(OpenLibrary),
    );
    add(true, I::ScanText, s::JOBS, None, Box::<OpenJobs>::default());
    add(
        reading,
        I::FileSearch,
        s::FIND_IN_FILE,
        Some(keys::FIND),
        Box::new(FindInFile),
    );
    add(
        state.pdf,
        I::List,
        s::CMD_OUTLINE,
        Some(keys::OUTLINE),
        Box::new(ToggleOutline),
    );
    add(
        state.pdf,
        I::FileText,
        s::CMD_GO_TO_PAGE,
        Some(keys::GO_TO_PAGE),
        Box::new(GoToPage),
    );
    add(
        state.pdf,
        I::Eraser,
        s::CLEAR_BOOK,
        None,
        Box::new(ClearShownBook),
    );
    add(
        state.pdf && state.ai,
        I::MessagesSquare,
        s::CMD_ASK,
        Some(keys::ASK),
        Box::new(AskTyped),
    );
    add(
        state.pdf && state.listen,
        I::Headphones,
        s::CMD_LISTEN,
        Some(keys::LISTEN),
        Box::new(ListenBook),
    );
    add(
        state.pdf && state.voice,
        I::Download,
        s::EXPORT_BOOK,
        None,
        Box::new(ExportShownBook),
    );
    add(
        reading,
        I::History,
        s::CMD_BACK,
        Some(keys::BACK),
        Box::new(GoBack),
    );
    add(
        reading,
        I::ArrowLeft,
        s::CMD_TAB_LEFT,
        None,
        Box::new(OpenTabLeft),
    );
    add(
        reading,
        I::ArrowRight,
        s::CMD_TAB_RIGHT,
        None,
        Box::new(OpenTabRight),
    );
    add(
        reading,
        I::ChevronLeft,
        s::CMD_TAB_BACK,
        None,
        Box::new(TabBack),
    );
    add(
        reading,
        I::ChevronRight,
        s::CMD_TAB_FORWARD,
        None,
        Box::new(TabForward),
    );
    add(reading, I::Check, s::CMD_KEEP_TAB, None, Box::new(KeepTab));
    add(
        reading,
        I::History,
        s::CMD_NEXT_TAB,
        Some(keys::NEXT_TAB),
        Box::new(NextRecentTab),
    );
    add(
        reading,
        I::X,
        s::CMD_CLOSE_TAB,
        Some(keys::CLOSE_TAB),
        Box::new(CloseTab),
    );
    add(
        reading,
        I::CircleMinus,
        s::CLOSE_OTHER_TABS,
        None,
        Box::new(CloseOtherTabs),
    );
    add(
        split_open,
        I::Columns2,
        s::CMD_SPLIT_EVEN,
        None,
        Box::new(SplitEven),
    );
    add(
        split_open,
        I::MoveHorizontal,
        s::CMD_SPLIT_LEFT,
        None,
        Box::new(SplitLeft),
    );
    add(
        split_open,
        I::MoveHorizontal,
        s::CMD_SPLIT_RIGHT,
        None,
        Box::new(SplitRight),
    );
    add(
        reading,
        I::ArrowLeft,
        s::CMD_FOCUS_LEFT,
        Some(keys::LEFT_PANE),
        Box::new(FocusLeftPane),
    );
    add(
        split_open,
        I::ArrowRight,
        s::CMD_FOCUS_RIGHT,
        Some(keys::RIGHT_PANE),
        Box::new(FocusRightPane),
    );
    add(
        project,
        I::List,
        s::CMD_FOCUS_SIDEBAR,
        None,
        Box::new(FocusSidebar),
    );
    add(
        row,
        I::Columns2,
        s::CMD_OPEN_BESIDE,
        Some(keys::OPEN_BESIDE),
        Box::new(RowOpenBeside),
    );
    add(
        row,
        I::ArrowUp,
        s::CMD_MOVE_UP,
        Some(keys::MOVE_UP),
        Box::new(RowMoveUp),
    );
    add(
        row,
        I::ArrowDown,
        s::CMD_MOVE_DOWN,
        Some(keys::MOVE_DOWN),
        Box::new(RowMoveDown),
    );
    add(
        row || reading,
        I::Folder,
        s::MOVE_TO,
        Some(keys::MOVE_TO),
        Box::new(RowMoveTo),
    );
    add(
        project,
        I::FolderPlus,
        s::NEW_FOLDER,
        None,
        Box::new(MakeFolder {
            name: None,
            parent: None,
            entries: Vec::new(),
        }),
    );
    add(
        row,
        I::PenLine,
        s::CMD_RENAME,
        Some(keys::RENAME),
        Box::new(RowRename),
    );
    add(
        row,
        I::X,
        s::CMD_REMOVE,
        Some(keys::REMOVE),
        Box::new(RowRemove),
    );
    add(
        project,
        I::Gauge,
        s::SEE_PROGRESS,
        None,
        Box::new(OpenProgress),
    );
    add(
        true,
        I::Plus,
        s::CMD_CREATE_PROJECT,
        None,
        Box::new(CreateProject),
    );
    add(
        true,
        I::FolderOpen,
        s::CMD_OPEN_FOLDER,
        None,
        Box::new(OpenProjectFolder),
    );
    list
}
