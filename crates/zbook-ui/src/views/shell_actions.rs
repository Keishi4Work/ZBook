//! Việc của từng action. Phím, menu, bảng lệnh, kéo thả và test đều tới đây.

use super::clear_book::ClearDialog;
use super::commands::State;
use super::dialogs::{Ask, AskDialog, Confirmed, NameDialog, RangeDialog};
use super::export::ExportDialog;
use super::jobs::JobsView;
use super::move_to::MoveToView;
use super::pdf::PdfView;
use super::placeholder::QuoteAt;
use super::popup::Place as Popped;
use super::project_menu::ProjectMenu;
use super::quick_open::QuickOpen as QuickOpenView;
use super::settings::{Section, SettingsView};
use super::shell::{PopupKind, Removed, Shell, Undo};
use super::toast::Toast;
use crate::actions::*;
use crate::listen::Exporting;
use crate::model::drag::{Drop, Dropped, Source};
use crate::model::library::{Cleared, Group};
use crate::model::listen::Exported;
use crate::model::tree::Spot;
use crate::service::{
    AddReport, Arrangement, BookClear, BookData, Entry, ItemId, Mark, Move, NewFolder, NoteItem,
    PageMark,
};
use crate::strings as s;
use crate::theme::tokens::{size, space};
use crate::theme::{IconName, metrics};
use crate::ui::menu::{MenuEntry, MenuItem};
use gpui::{
    App, AppContext, Context, Div, Entity, Focusable, InteractiveElement, PathPromptOptions,
    Pixels, Point, SharedString, Stateful, Window,
};
use std::path::PathBuf;
use zbook_core::anchor::TextPos;
use zbook_core::reading::ReadEvent;
use zbook_core::tuning::ANCHOR_MAX_PAGES;
use zbook_core::workspace::{Side, TabId, TabKind, Target};
use zbook_core::{DocId, FolderId, NoteId, ProjectId};

/// Gắn mọi action vào gốc cửa sổ.
pub(super) fn listeners(root: Stateful<Div>, cx: &mut Context<Shell>) -> Stateful<Div> {
    macro_rules! on {
        ($root:expr; $($action:ty => $method:ident),* $(,)?) => {
            $root$(.on_action(cx.listener(|this: &mut Shell, action: &$action, window, cx| {
                this.$method(action, window, cx)
            })))*
        };
    }
    let root = on!(root;
        QuickOpen => quick_open,
        CommandPalette => command_palette,
        SearchProject => search_project,
        SearchContent => search_content,
        FindInFile => find_in_file,
        GoBack => go_back,
        ToggleSplit => toggle_split,
        FocusLeftPane => focus_left,
        FocusRightPane => focus_right,
        FocusSidebar => focus_sidebar,
        NextRecentTab => next_recent,
        CloseTab => close_tab,
        CloseTabById => close_tab_by_id,
        CloseOtherTabs => close_others,
        ActivateTab => activate_tab,
        KeepTab => keep_tab,
        OpenTabLeft => tab_left,
        OpenTabRight => tab_right,
        TabBack => tab_back,
        TabForward => tab_forward,
        ToggleSidebar => toggle_sidebar,
        SplitEven => split_even,
        SplitLeft => split_left,
        SplitRight => split_right,
        GoHome => go_home,
        OpenLibrary => open_library,
        ContinueReading => continue_reading,
        OpenProgress => open_progress,
        ToggleTheme => toggle_theme,
        OpenSettings => open_settings,
        OpenJobs => open_jobs,
        PauseOcr => pause_ocr,
        RetryPages => retry_pages,
        RetryJobs => retry_jobs,
        AskTyped => ask_typed,
        ListenBook => listen_book,
        OpenVoiceSettings => open_voice_settings,
        ExportShownBook => export_shown,
        ToggleOutline => toggle_outline,
        GoToPage => go_to_page,
        UndoLast => undo_last,
        Cancel => cancel,
    );
    on!(root;
        SwitchProject => switch_project,
        CreateProject => create_project,
        OpenProjectFolder => open_folder,
        OpenProject => open_project,
        RenameProject => rename_project,
        RemoveProject => remove_project,
        RevealProject => reveal_project,
        MakeFolder => make_folder,
        PlaceEntries => place_entries,
        MoveTo => move_to,
        RenameFolder => rename_folder,
        DissolveFolder => dissolve_folder,
        RevealFolder => reveal_folder,
        AddPdfsTo => pick_pdfs_to,
        NewNoteIn => new_note_in,
        RowMoveTo => row_move_to,
        UndoStep => undo_step,
        AddPdfs => pick_pdfs,
        NewNote => new_note,
        NewNoteInline => new_note_inline,
        CreateNoteNamed => create_note_named,
        OpenItem => open_item,
        RenameItem => rename_item,
        RemoveItem => remove_item,
        RevealItem => reveal_item,
        OpenCompanion => open_companion,
        MarkRead => mark_read,
        MarkFinished => mark_finished,
        MarkUnfinished => mark_unfinished,
        MarkPages => mark_pages,
        ClearBook => ask_clear,
        ClearShownBook => ask_clear_shown,
        ListenRate => listen_rate,
        ListenPaint => listen_paint,
        ExportBook => export_book,
        StopExport => stop_export,
        RevealFile => reveal_file,
        MarkRange => mark_range,
        MarkStuck => mark_stuck,
        SetStuck => set_stuck,
        OpenPage => open_page,
        QuotePassage => quote_passage,
        OpenQuoteSource => open_quote_source,
        OpenNoteQuote => open_note_quote,
        SetSearchScope => set_search_scope,
        LocatePdf => locate_pdf,
        UseNewFile => use_new_file,
        ShowSkipped => show_skipped,
        ShowError => show_error,
        Quit => quit,
        RowOpenBeside => row_beside,
        RowRename => row_rename,
        RowRemove => row_remove,
        RowMoveUp => row_up,
        RowMoveDown => row_down,
        RowMenu => row_menu,
    )
}

/// Menu của một hàng: nút "…" hoặc chuột phải.
pub(super) fn item_menu(item: ItemId) -> Vec<MenuEntry> {
    let beside = MenuItem::new(
        IconName::Columns2,
        s::OPEN_BESIDE,
        OpenItem {
            item,
            place: Place::Beside,
            keep: true,
        },
    )
    .meta(s::ALT_CLICK);
    let rename =
        |label| MenuItem::new(IconName::PenLine, label, RenameItem(item)).key(keys::RENAME);
    let reveal = MenuItem::new(IconName::Folder, s::REVEAL, RevealItem(item));
    match item {
        ItemId::Pdf(id) => vec![
            beside.into(),
            MenuItem::new(IconName::NotebookPen, s::OPEN_COMPANION, OpenCompanion(id)).into(),
            MenuEntry::Line,
            MenuItem::new(IconName::BookOpenCheck, s::MARK_READ, MarkRead(id)).into(),
            rename(s::RENAME_DISPLAY).into(),
            move_to(vec![item.into()]),
            reveal.into(),
            MenuEntry::Line,
            MenuItem::new(IconName::X, s::REMOVE_PDF, RemoveItem(item))
                .key(keys::REMOVE)
                .into(),
            clear_entry(id),
        ],
        ItemId::Note(_) => vec![
            beside.into(),
            rename(s::RENAME).into(),
            move_to(vec![item.into()]),
            reveal.into(),
            MenuEntry::Line,
            MenuItem::new(IconName::Trash2, s::TRASH_NOTE, RemoveItem(item))
                .key(keys::REMOVE)
                .danger()
                .into(),
        ],
    }
}

fn move_to(entries: Vec<Entry>) -> MenuEntry {
    MenuItem::new(IconName::MoveHorizontal, s::MOVE_TO, MoveTo(entries))
        .key(keys::MOVE_TO)
        .into()
}

fn folder_menu(id: FolderId) -> Vec<MenuEntry> {
    let sub = MakeFolder {
        name: None,
        parent: Some(id),
        entries: Vec::new(),
    };
    vec![
        MenuItem::new(IconName::FilePlus, s::ADD_PDF_HERE, AddPdfsTo(id)).into(),
        MenuItem::new(IconName::NotebookPen, s::NEW_NOTE_HERE, NewNoteIn(id)).into(),
        MenuItem::new(IconName::FolderPlus, s::NEW_SUBFOLDER, sub).into(),
        MenuEntry::Line,
        MenuItem::new(IconName::PenLine, s::RENAME, RenameFolder(id))
            .key(keys::RENAME)
            .into(),
        move_to(vec![Entry::Folder(id)]),
        MenuItem::new(IconName::FolderOpen, s::OPEN_IN_FILES, RevealFolder(id)).into(),
        MenuEntry::Line,
        MenuItem::new(IconName::X, s::DISSOLVE, DissolveFolder(id))
            .key(keys::REMOVE)
            .into(),
    ]
}

/// Menu khi đang chọn nhiều hàng.
fn picked_menu(entries: Vec<Entry>) -> Vec<MenuEntry> {
    let group = MakeFolder {
        name: None,
        parent: None,
        entries: entries.clone(),
    };
    vec![
        MenuItem::new(IconName::FolderPlus, s::GROUP_NEW, group).into(),
        move_to(entries),
    ]
}

/// Mở hộp chọn phần dữ liệu để xóa.
pub(super) fn clear_entry(id: DocId) -> MenuEntry {
    MenuItem::new(IconName::Eraser, s::CLEAR_BOOK, ClearBook(id))
        .danger()
        .into()
}

impl Shell {
    fn project(&self, cx: &Context<Self>) -> Option<ProjectId> {
        self.models.library.read(cx).project_id()
    }

    fn cursor(&self, cx: &Context<Self>) -> Option<Entry> {
        self.sidebar.read(cx).cursor
    }

    // Mở nhanh và bảng lệnh

    fn open_quick(&mut self, query: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let layout = self.models.layout.read(cx);
        let state = State {
            project: self.project(cx).is_some(),
            split: layout.is_split(),
            reading: !layout.shows_home(),
            sidebar: self.models.prefs.read(cx).settings.sidebar_open,
            row: self.cursor(cx).is_some(),
            pdf: self.pdf_shown(cx).is_some(),
            ai: self.models.ai.read(cx).shown(),
            listen: self.models.listen.read(cx).shown(),
            voice: self.models.listen.read(cx).ready(),
        };
        let models = self.models.clone();
        let view = cx.new(|cx| QuickOpenView::new(models, query, state, window, cx));
        self.show(view, PopupKind::QuickOpen, Popped::Top, window, cx);
    }

    fn quick_open(&mut self, _: &QuickOpen, window: &mut Window, cx: &mut Context<Self>) {
        if self.popup_kind() == Some(PopupKind::QuickOpen) {
            self.close_popup(window, cx);
        } else if self.project(cx).is_some() {
            self.open_quick("", window, cx);
        } else {
            self.open_quick("> ", window, cx);
        }
    }

    fn command_palette(&mut self, _: &CommandPalette, window: &mut Window, cx: &mut Context<Self>) {
        self.open_quick("> ", window, cx);
    }

    fn search_project(&mut self, _: &SearchProject, window: &mut Window, cx: &mut Context<Self>) {
        self.open_search(None, window, cx);
    }

    fn search_content(
        &mut self,
        action: &SearchContent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_search(Some(action.0.clone()), window, cx);
    }

    fn open_search(&mut self, query: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.project(cx).is_none() {
            return;
        }
        self.close_popup(window, cx);
        // Đang chọn chữ trong tài liệu thì tìm luôn chữ đó
        let layout = self.models.layout.read(cx);
        let tab = (layout.workspace.active_tab()).filter(|_| !layout.shows_home());
        let query = query.or_else(|| self.models.selected_text(tab?.id, cx));
        self.focus_sidebar(&FocusSidebar, window, cx);
        self.sidebar
            .update(cx, |side, cx| side.open_search(query, window, cx));
    }

    fn find_in_file(&mut self, _: &FindInFile, window: &mut Window, cx: &mut Context<Self>) {
        if self.popup.is_none() {
            self.panes.update(cx, |panes, cx| panes.find(window, cx));
        }
    }

    fn set_search_scope(
        &mut self,
        action: &SetSearchScope,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(panel) = self.sidebar.read(cx).search_panel().cloned() {
            panel.update(cx, |panel, cx| panel.set_scope(action.0, cx));
        }
    }

    fn open_page(&mut self, action: &OpenPage, window: &mut Window, cx: &mut Context<Self>) {
        if !self.models.library.read(cx).has(action.item) {
            return;
        }
        self.peek = false;
        let target = match action.place {
            Place::Focused => Target::Focused,
            Place::Beside => Target::Other,
            Place::Left => Target::Side(Side::Left),
            Place::Right => Target::Side(Side::Right),
        };
        let models = self.models.clone();
        models.open_page(action.item.into(), action.page, target, cx);
        self.focus_main(window, cx);
    }

    /// Trang lỗi ở project khác: project đó vừa mở xong thì tới đúng trang.
    pub(super) fn land_page(&mut self, cx: &mut Context<Self>) {
        let library = &self.models.library;
        let Some((project, doc, page)) = library.update(cx, |library, _| library.landing.take())
        else {
            return;
        };
        let library = library.read(cx);
        if library.project_id() == Some(project) && library.has(ItemId::Pdf(doc)) {
            let models = self.models.clone();
            models.open_page(TabKind::Pdf(doc), Some(page), Target::Focused, cx);
        }
    }

    /// Kết quả tìm ở project khác: project đó vừa mở xong thì tới đúng chỗ.
    pub(super) fn land_waiting(&mut self, cx: &mut Context<Self>) {
        let Some(waiting) = (self.models.search).update(cx, |search, _| search.waiting.take())
        else {
            return;
        };
        let library = self.models.library.read(cx);
        if library.project_id() != Some(waiting.project) || !library.has(waiting.item) {
            return;
        }
        let opened = self.models.layout.update(cx, |layout, cx| {
            layout.open(waiting.item.into(), Target::Focused, false, cx)
        });
        self.models.search.update(cx, |search, cx| {
            search.reveal(opened.tab, waiting.query, waiting.hit.place(), false, cx);
            search.commit(opened.tab, cx);
        });
    }

    /// Về chỗ đang đọc trước cú nhảy gần nhất ở pane đang focus.
    fn go_back(&mut self, _: &GoBack, window: &mut Window, cx: &mut Context<Self>) {
        // Đang xem trước kết quả tìm: trả pane về chỗ cũ, như Esc
        if let Some(panel) = self.sidebar.read(cx).search_panel().cloned()
            && panel.update(cx, |panel, cx| panel.go_back(cx))
        {
            if !panel.focus_handle(cx).is_focused(window) {
                self.focus_main(window, cx);
            }
            return;
        }
        let layout = self.models.layout.read(cx);
        if layout.shows_home() {
            return;
        }
        let pane = layout.workspace.focused();
        while let Some(spot) = (self.models.reading).update(cx, |r, cx| r.take_back(pane, cx)) {
            let gone = ItemId::from_tab(spot.kind)
                .is_some_and(|item| !self.models.library.read(cx).has(item));
            if gone {
                continue;
            }
            let opened = self.models.layout.update(cx, |layout, cx| {
                layout.open(spot.kind, Target::Focused, false, cx)
            });
            self.models.search.update(cx, |search, cx| {
                search.jump(opened.tab, spot.page, spot.y, cx)
            });
            self.focus_main(window, cx);
            return;
        }
    }

    // Pane và tab

    fn toggle_split(&mut self, _: &ToggleSplit, window: &mut Window, cx: &mut Context<Self>) {
        self.models
            .layout
            .update(cx, |layout, cx| layout.toggle_split(cx));
        self.focus_main(window, cx);
    }

    fn focus_pane(&mut self, pane: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.models.layout.update(cx, |layout, cx| {
            if layout.home && !layout.panes().is_empty() {
                layout.leave_home(cx);
            }
            layout.focus(pane, cx)
        });
        self.focus_main(window, cx);
    }

    fn focus_left(&mut self, _: &FocusLeftPane, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_pane(0, window, cx);
    }

    fn focus_right(&mut self, _: &FocusRightPane, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_pane(1, window, cx);
    }

    fn focus_sidebar(&mut self, _: &FocusSidebar, window: &mut Window, cx: &mut Context<Self>) {
        if self.squeezed(window, cx) {
            self.peek = true;
        }
        self.models
            .prefs
            .update(cx, |p, cx| p.update_settings(cx, |s| s.sidebar_open = true));
        window.focus(&self.sidebar.focus_handle(cx), cx);
        cx.notify();
    }

    fn next_recent(&mut self, _: &NextRecentTab, window: &mut Window, cx: &mut Context<Self>) {
        self.models
            .layout
            .update(cx, |layout, cx| layout.cycle_recent(cx));
        self.focus_main(window, cx);
    }

    fn with_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(
            &mut crate::model::Layout,
            zbook_core::workspace::TabId,
            &mut Context<crate::model::Layout>,
        ),
    ) {
        let layout = self.models.layout.read(cx);
        if layout.shows_home() {
            return;
        }
        if let Some(tab) = layout.workspace.active_tab() {
            self.models
                .layout
                .update(cx, |layout, cx| f(layout, tab.id, cx));
            self.focus_main(window, cx);
        }
    }

    fn close_tab(&mut self, _: &CloseTab, window: &mut Window, cx: &mut Context<Self>) {
        self.with_tab(window, cx, |layout, tab, cx| layout.close(tab, cx));
    }

    fn close_tab_by_id(
        &mut self,
        action: &CloseTabById,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = action.0;
        self.models
            .layout
            .update(cx, |layout, cx| layout.close(id, cx));
        self.focus_main(window, cx);
    }

    fn close_others(&mut self, _: &CloseOtherTabs, window: &mut Window, cx: &mut Context<Self>) {
        self.with_tab(window, cx, |layout, tab, cx| layout.close_others(tab, cx));
    }

    fn activate_tab(&mut self, action: &ActivateTab, window: &mut Window, cx: &mut Context<Self>) {
        let id = action.0;
        self.models
            .layout
            .update(cx, |layout, cx| layout.activate(id, cx));
        self.focus_main(window, cx);
    }

    fn keep_tab(&mut self, _: &KeepTab, window: &mut Window, cx: &mut Context<Self>) {
        self.with_tab(window, cx, |layout, tab, cx| layout.keep(tab, cx));
    }

    fn tab_left(&mut self, _: &OpenTabLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.with_tab(window, cx, |layout, tab, cx| {
            layout.move_tab(tab, Target::Side(Side::Left), cx)
        });
    }

    fn tab_right(&mut self, _: &OpenTabRight, window: &mut Window, cx: &mut Context<Self>) {
        self.with_tab(window, cx, |layout, tab, cx| {
            layout.move_tab(tab, Target::Side(Side::Right), cx)
        });
    }

    fn shift_tab(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        self.with_tab(window, cx, |layout, tab, cx| {
            let Some((index, at)) = layout.workspace.find(tab) else {
                return;
            };
            // `at` là chỗ chèn tính khi tab còn ở chỗ cũ, nên sang phải phải vượt qua cả hàng xóm
            let to = if by < 0 {
                at.checked_sub(1)
            } else {
                Some(at + 2)
            };
            if to.is_some_and(|to| to <= layout.panes()[index].tabs.len()) {
                layout.move_tab(tab, Target::Pane { index, at: to }, cx);
            }
        });
    }

    fn tab_back(&mut self, _: &TabBack, window: &mut Window, cx: &mut Context<Self>) {
        self.shift_tab(-1, window, cx);
    }

    fn tab_forward(&mut self, _: &TabForward, window: &mut Window, cx: &mut Context<Self>) {
        self.shift_tab(1, window, cx);
    }

    fn toggle_sidebar(&mut self, _: &ToggleSidebar, window: &mut Window, cx: &mut Context<Self>) {
        if self.project(cx).is_none() {
            return;
        }
        if self.squeezed(window, cx) {
            self.peek = !self.peek;
            cx.notify();
            return;
        }
        self.peek = false;
        self.models.prefs.update(cx, |p, cx| {
            p.update_settings(cx, |s| s.sidebar_open = !s.sidebar_open)
        });
        if self.sidebar.focus_handle(cx).contains_focused(window, cx) {
            self.focus_main(window, cx);
        }
    }

    fn split_even(&mut self, _: &SplitEven, _: &mut Window, cx: &mut Context<Self>) {
        self.models
            .layout
            .update(cx, |l, cx| l.set_split(0.5, l.area, cx));
    }

    fn nudge(&mut self, by: f32, cx: &mut Context<Self>) {
        self.models
            .layout
            .update(cx, |l, cx| l.set_split(l.split + by, l.area, cx));
    }

    fn split_left(&mut self, _: &SplitLeft, _: &mut Window, cx: &mut Context<Self>) {
        self.nudge(-metrics::SPLIT_STEP, cx);
    }

    fn split_right(&mut self, _: &SplitRight, _: &mut Window, cx: &mut Context<Self>) {
        self.nudge(metrics::SPLIT_STEP, cx);
    }

    fn go_home(&mut self, _: &GoHome, window: &mut Window, cx: &mut Context<Self>) {
        self.models
            .layout
            .update(cx, |layout, cx| layout.go_home(cx));
        self.focus_main(window, cx);
    }

    /// Dựng lại bố cục lần trước; project mới thì mở PDF đầu tiên.
    fn continue_reading(
        &mut self,
        _: &ContinueReading,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.models.layout.read(cx).panes().is_empty() {
            self.models
                .layout
                .update(cx, |layout, cx| layout.leave_home(cx));
            self.focus_main(window, cx);
        } else if let Some(item) = (self.models.library.read(cx).items(Group::Pdf))
            .first()
            .copied()
        {
            self.open_at(item, Target::Focused, true, window, cx);
        }
    }

    fn open_progress(&mut self, _: &OpenProgress, window: &mut Window, cx: &mut Context<Self>) {
        if self.project(cx).is_some() {
            self.models.layout.update(cx, |layout, cx| {
                layout.open(TabKind::Progress, Target::Focused, false, cx);
            });
            self.focus_main(window, cx);
        }
    }

    fn toggle_theme(&mut self, _: &ToggleTheme, _: &mut Window, cx: &mut Context<Self>) {
        self.models.prefs.update(cx, |p, cx| p.toggle_theme(cx));
    }

    /// Tới đây khi bàn phím không ở trong PDF: ở ghi chú, sidebar, hay bảng lệnh.
    fn ask_typed(&mut self, _: &AskTyped, window: &mut Window, cx: &mut Context<Self>) {
        if !self.models.ai.read(cx).shown() {
            return;
        }
        self.in_pdf(s::ASK_NEEDS_PDF, window, cx, PdfView::ask_typed);
    }

    fn listen_book(&mut self, _: &ListenBook, window: &mut Window, cx: &mut Context<Self>) {
        self.in_pdf(s::LISTEN_NEEDS_PDF, window, cx, PdfView::listen);
    }

    fn listen_rate(&mut self, action: &ListenRate, _: &mut Window, cx: &mut Context<Self>) {
        let rate = f64::from(action.0) / 100.0;
        (self.models.listen).update(cx, |l, cx| l.set_rate(rate, cx));
    }

    fn listen_paint(&mut self, action: &ListenPaint, _: &mut Window, cx: &mut Context<Self>) {
        (self.models.listen).update(cx, |l, cx| l.set_paint(action.0, cx));
    }

    fn open_voice_settings(
        &mut self,
        _: &OpenVoiceSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.models.open_settings(Section::Voice, window, cx);
    }

    fn export_shown(&mut self, _: &ExportShownBook, window: &mut Window, cx: &mut Context<Self>) {
        let doc = self.pdf_shown(cx).map(|(_, pdf)| pdf.read(cx).doc());
        match doc {
            Some(doc) => self.export_book(&ExportBook(doc), window, cx),
            None => self.say(Toast::new(s::LISTEN_NEEDS_PDF), cx),
        }
    }

    fn export_book(&mut self, action: &ExportBook, window: &mut Window, cx: &mut Context<Self>) {
        let id = action.0;
        if !self.models.listen.read(cx).ready() {
            return self.models.open_settings(Section::Voice, window, cx);
        }
        let running = self.models.listen.read(cx).export_of(id);
        if matches!(running, Some(Exporting::Working(_))) {
            let toast = Toast::new(s::EXPORTING_ALREADY);
            return self.say(toast.action(s::STOP_EXPORT, StopExport(id)), cx);
        }
        let Some(pdf) = self.models.library.read(cx).pdf(id) else {
            return;
        };
        let (title, pages) = (pdf.title.clone(), pdf.page_count.unwrap_or(0));
        let shown = self.pdf_shown(cx).map(|(_, pdf)| pdf.read(cx));
        let at = shown.filter(|p| p.doc() == id).map_or(0, |p| p.page().0);
        let models = self.models.clone();
        let view = cx.new(|cx| ExportDialog::new(models, id, title, pages, at, cx));
        self.show(
            view,
            PopupKind::Dialog,
            Popped::Modal { top: None },
            window,
            cx,
        );
    }

    fn stop_export(&mut self, action: &StopExport, _: &mut Window, cx: &mut Context<Self>) {
        (self.models.listen).update(cx, |l, cx| l.stop_export(action.0, cx));
    }

    fn reveal_file(&mut self, action: &RevealFile, _: &mut Window, cx: &mut Context<Self>) {
        cx.reveal_path(&action.0);
    }

    /// Một lượt xuất sách nói vừa kết thúc.
    pub(super) fn exported(&mut self, event: &Exported, cx: &mut Context<Self>) {
        let title = self.models.library.read(cx).title(ItemId::Pdf(event.doc));
        let title = title.unwrap_or_default();
        let toast = match &event.result {
            Ok(report) => {
                let toast = Toast::new(s::exported(&title, report.broken.len()));
                match report.files.first() {
                    Some(file) => toast.action(s::EXPORT_SHOW, RevealFile(file.clone())),
                    None => toast,
                }
            }
            Err(why) => Toast::error(s::export_failed(why)),
        };
        self.say(toast, cx);
    }

    fn toggle_outline(&mut self, _: &ToggleOutline, window: &mut Window, cx: &mut Context<Self>) {
        self.in_pdf(s::NEEDS_PDF, window, cx, PdfView::toggle_outline);
    }

    fn go_to_page(&mut self, _: &GoToPage, window: &mut Window, cx: &mut Context<Self>) {
        self.in_pdf(s::NEEDS_PDF, window, cx, PdfView::ask_page);
    }

    fn pdf_shown(&self, cx: &App) -> Option<(usize, Entity<PdfView>)> {
        let home = self.models.layout.read(cx).shows_home();
        self.panes.read(cx).pdf_shown(cx).filter(|_| !home)
    }

    /// Đưa bàn phím vào PDF đang hiện rồi làm một việc ở đó.
    fn in_pdf(
        &mut self,
        missing: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: fn(&mut PdfView, &mut Window, &mut Context<PdfView>),
    ) {
        match self.pdf_shown(cx) {
            Some((pane, pdf)) => {
                self.focus_pane(pane, window, cx);
                pdf.update(cx, |pdf, cx| act(pdf, window, cx));
            }
            None => self.say(Toast::new(missing), cx),
        }
    }

    fn open_settings(&mut self, _: &OpenSettings, window: &mut Window, cx: &mut Context<Self>) {
        let models = self.models.clone();
        let view = cx.new(|cx| SettingsView::new(models, cx));
        self.show(
            view,
            PopupKind::Settings,
            Popped::Modal { top: None },
            window,
            cx,
        );
    }

    fn open_jobs(&mut self, action: &OpenJobs, window: &mut Window, cx: &mut Context<Self>) {
        let models = self.models.clone();
        let view = cx.new(|cx| JobsView::new(models, action.failed, cx));
        // Không để bảng tràn khỏi mép phải
        let most = f32::from(window.viewport_size().width) - metrics::JOBS_W - space::S8;
        let left = action.left.unwrap_or(space::S8).min(most).max(space::S8);
        // Mở từ sidebar thì chừa dòng việc nền, để bấm lại vào nó là đóng bảng
        let over = action.left.is_none() && self.sidebar.read(cx).shows_jobs(cx);
        let up = if over { size::STATUSBAR } else { 0.0 };
        self.show(view, PopupKind::Jobs, Popped::Foot { left, up }, window, cx);
        self.sidebar.update(cx, |sidebar, cx| {
            sidebar.jobs_open = action.left.is_none();
            cx.notify();
        });
    }

    fn pause_ocr(&mut self, action: &PauseOcr, window: &mut Window, cx: &mut Context<Self>) {
        let task = self.models.service.pause_ocr(action.0, cx);
        self.run(task, window, cx, |_, (), _, _| {});
    }

    fn retry_pages(&mut self, action: &RetryPages, window: &mut Window, cx: &mut Context<Self>) {
        let task = self.models.service.retry_pages(action.0, cx);
        self.run(task, window, cx, |_, (), _, _| {});
    }

    fn retry_jobs(&mut self, _: &RetryJobs, _: &mut Window, _: &mut Context<Self>) {
        self.models.service.retry_jobs();
    }

    /// Esc đóng lớp trên cùng: kéo, nới, bảng nổi, ô sửa tên, sidebar nổi, thông báo.
    fn cancel(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        let drag = self.models.drag.update(cx, |drag, cx| drag.cancel(cx));
        let closed = drag
            || self.stop_resizing(cx)
            || self.close_popup(window, cx)
            || self.sidebar.update(cx, |side, cx| side.cancel_edit(cx))
            || (self.sidebar).update(cx, |side, cx| side.cancel_search(window, cx))
            || self.sidebar.update(cx, |side, cx| side.unpick(cx))
            || std::mem::take(&mut self.peek);
        if closed {
            cx.notify();
        } else {
            self.toast.update(cx, |toast, cx| toast.dismiss(cx));
        }
    }

    // Project

    fn switch_project(&mut self, _: &SwitchProject, window: &mut Window, cx: &mut Context<Self>) {
        if self.popup_kind() == Some(PopupKind::Projects) {
            self.close_popup(window, cx);
            return;
        }
        let models = self.models.clone();
        let view = cx.new(|cx| ProjectMenu::new(models, cx));
        self.show(view, PopupKind::Projects, Popped::TitleLeft, window, cx);
    }

    fn create_project(&mut self, _: &CreateProject, window: &mut Window, cx: &mut Context<Self>) {
        self.name_project(Vec::new(), window, cx);
    }

    fn name_project(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let task = self.models.service.preview_import(paths, cx);
        self.run(task, window, cx, |this, preview, window, cx| {
            let models = this.models.clone();
            let view = cx.new(|cx| NameDialog::create(models, preview, window, cx));
            let top = Some(metrics::DIALOG_TOP);
            this.show_dialog(view, Popped::Modal { top }, window, cx);
        });
    }

    fn open_folder(&mut self, _: &OpenProjectFolder, window: &mut Window, cx: &mut Context<Self>) {
        self.pick(
            false,
            s::OPEN_FOLDER,
            window,
            cx,
            |this, mut paths, window, cx| {
                if let Some(folder) = paths.pop() {
                    let task = this.models.service.adopt_project(folder, cx);
                    this.run(task, window, cx, |this, project, window, cx| {
                        let summary = project.summary.clone();
                        this.leave_project(cx);
                        this.models.library.update(cx, |library, _| {
                            library.projects.retain(|p| p.id != summary.id);
                            library.projects.insert(0, summary);
                        });
                        this.show_project(Some(project), true, window, cx);
                    });
                }
            },
        );
    }

    /// Hộp chọn của hệ điều hành.
    fn pick(
        &mut self,
        files: bool,
        prompt: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Vec<PathBuf>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files,
            directories: !files,
            multiple: files,
            prompt: Some(prompt.into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let paths = match picked.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Err(error)) => {
                    this.update(cx, |this, cx| {
                        this.say(Toast::error(s::failed(&error.to_string())), cx)
                    })
                    .ok();
                    return;
                }
                _ => return,
            };
            this.update_in(cx, |this, window, cx| then(this, paths, window, cx))
                .ok();
        })
        .detach();
    }

    /// Tên các ghi chú, kể cả ghi chú của project đã rời.
    pub fn note_names(&self, notes: &[NoteId], cx: &App) -> Vec<SharedString> {
        let library = self.models.library.read(cx);
        let name = |id: &NoteId| {
            let here = library.title(ItemId::Note(*id));
            here.or_else(|| self.left_notes.get(id).cloned())
        };
        notes.iter().filter_map(name).collect()
    }

    /// Ghi nốt bố cục, chỗ đang đọc và thời gian đọc của project sắp rời đi.
    fn leave_project(&mut self, cx: &mut Context<Self>) {
        if let Some(project) = &self.models.library.read(cx).current {
            let name = |n: &NoteItem| s::note_in(&n.title, &project.summary.name).into();
            let notes = project.notes.iter().map(|n| (n.id, name(n)));
            self.left_notes.extend(notes);
        }
        let mut events = std::mem::take(&mut self.unsaved_reading);
        events.extend(self.models.reading.update(cx, |r, _| r.flush()));
        if let Some((project, events, read)) = self.record(events, cx) {
            cx.spawn(async move |this, cx| {
                let result = read.await;
                this.update(cx, |this, cx| match result {
                    Ok(items) => this.show_pdfs(project, items, cx),
                    // Ghi lại ở nhịp sau, như lúc đang đọc
                    Err(_) => drop(this.unsaved_reading.splice(0..0, events)),
                })
                .ok();
            })
            .detach();
        }
        // Đang xem trước kết quả tìm: bố cục cần lưu là bố cục trước đó
        if let Some(panel) = self.sidebar.read(cx).search_panel().cloned() {
            panel.update(cx, |panel, cx| panel.leave_project(cx));
        }
        for saving in self.save_places(true, cx) {
            self.watch_place(saving, cx);
        }
        if let Some(save) = self.save_layout_now(cx) {
            cx.spawn(async move |this, cx| {
                if let Err(error) = save.await {
                    this.update(cx, |this, cx| {
                        this.say(Toast::error(s::failed(&error.to_string())), cx)
                    })
                    .ok();
                }
            })
            .detach();
        }
    }

    fn open_project(&mut self, action: &OpenProject, window: &mut Window, cx: &mut Context<Self>) {
        // Đang dùng dở mà đổi project thì vào thẳng bố cục đã lưu, không qua trang tổng quan
        self.go_to(action.0, false, window, cx);
    }

    fn go_to(&mut self, id: ProjectId, home: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.opening += 1;
        if self.project(cx) == Some(id) {
            // Đổi ý ở lại khi project kia đang mở dở: dịch vụ cũng phải quay về
            if std::mem::take(&mut self.entering) {
                self.reload(window, cx);
            }
            return;
        }
        self.leave_project(cx);
        self.entering = true;
        let opening = self.opening;
        let task = self.models.service.open_project(id, cx);
        self.run(task, window, cx, move |this, project, window, cx| {
            // Đã sang project khác, hoặc đổi ý ở lại, trong lúc chờ
            if this.opening == opening {
                // Trong lúc chờ vẫn dùng được project cũ
                this.leave_project(cx);
                this.show_project(Some(project), home, window, cx);
            }
        });
    }

    /// Về trang chủ. Bố cục của project đang mở được ghi lại như khi đổi project.
    fn open_library(&mut self, _: &OpenLibrary, window: &mut Window, cx: &mut Context<Self>) {
        // Project đang mở dở thì thôi
        self.opening += 1;
        self.entering = false;
        self.close_popup(window, cx);
        if self.project(cx).is_none() {
            return self.focus_main(window, cx);
        }
        self.leave_project(cx);
        self.show_library(window, cx);
    }

    fn show_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.peek = false;
        self.show_project(None, true, window, cx);
        self.refresh_projects(cx);
    }

    fn rename_project(
        &mut self,
        action: &RenameProject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let library = self.models.library.read(cx);
        let Some(project) = library.projects.iter().find(|p| p.id == action.0).cloned() else {
            return;
        };
        let models = self.models.clone();
        let view = cx.new(|cx| NameDialog::rename(models, &project, window, cx));
        let top = Some(metrics::ASK_TOP);
        self.show_dialog(view, Popped::Modal { top }, window, cx);
    }

    fn remove_project(
        &mut self,
        action: &RemoveProject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let library = self.models.library.read(cx);
        let Some(project) = library.projects.iter().find(|p| p.id == action.0) else {
            return;
        };
        let ask = Ask::Remove(project.id, project.name.clone());
        self.ask(ask, window, cx);
    }

    fn ask(&mut self, ask: Ask, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| AskDialog::new(ask, cx));
        let top = Some(metrics::ASK_TOP);
        self.show_dialog(view, Popped::Modal { top }, window, cx);
    }

    fn reveal_project(&mut self, action: &RevealProject, _: &mut Window, cx: &mut Context<Self>) {
        let library = self.models.library.read(cx);
        if let Some(project) = library.projects.iter().find(|p| p.id == action.0) {
            cx.reveal_path(&project.folder);
        }
    }

    pub(super) fn confirmed(
        &mut self,
        event: &Confirmed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            Confirmed::Create(new) => {
                let task = self.models.service.create_project(new.clone(), cx);
                cx.spawn_in(window, async move |this, cx| {
                    let created = task.await;
                    this.update_in(cx, |this, window, cx| match created {
                        Ok(project) => {
                            this.close_popup(window, cx);
                            this.leave_project(cx);
                            let summary = project.summary.clone();
                            this.models.library.update(cx, |library, _| {
                                library.projects.insert(0, summary);
                            });
                            this.show_project(Some(project), true, window, cx);
                        }
                        Err(error) => this.name_failed(&error, cx),
                    })
                    .ok();
                })
                .detach();
            }
            Confirmed::Rename(id, name) => {
                let (id, name) = (*id, name.clone());
                let task = self.models.service.rename_project(id, name.clone(), cx);
                cx.spawn_in(window, async move |this, cx| {
                    let renamed = task.await;
                    this.update_in(cx, |this, window, cx| match renamed {
                        Ok(()) => {
                            this.close_popup(window, cx);
                            this.models.library.update(cx, |library, cx| {
                                library.rename_project(id, &name);
                                cx.notify();
                            });
                        }
                        Err(error) => this.name_failed(&error, cx),
                    })
                    .ok();
                })
                .detach();
            }
            Confirmed::Quit => cx.quit(),
            Confirmed::Clear(doc, what) => self.clear_book(*doc, what.clone(), window, cx),
            Confirmed::Remove(id) => {
                let id = *id;
                let task = self.models.service.remove_project(id, cx);
                self.run(task, window, cx, move |this, (), window, cx| {
                    let gone = this.models.library.update(cx, |library, cx| {
                        library.projects.retain(|p| p.id != id);
                        cx.notify();
                        library.project_id() == Some(id)
                    });
                    if gone {
                        this.show_library(window, cx);
                    }
                });
            }
        }
    }

    /// Giữ hộp thoại mở với chữ đã gõ, báo lỗi ngay trong hộp.
    fn name_failed(&mut self, error: &anyhow::Error, cx: &mut Context<Self>) {
        let message = s::failed(&error.to_string());
        match self.popup_view::<NameDialog>() {
            Some(dialog) => dialog.update(cx, |dialog, cx| {
                dialog.busy = false;
                dialog.error = Some(message.into());
                cx.notify();
            }),
            None => self.say(Toast::error(message), cx),
        }
    }

    // File

    pub(super) fn open_at(
        &mut self,
        item: ItemId,
        target: Target,
        keep: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.models.library.read(cx).has(item) {
            return;
        }
        self.peek = false;
        self.models.layout.update(cx, |layout, cx| {
            let opened = layout.open(item.into(), target, !keep, cx);
            if keep {
                layout.keep(opened.tab, cx);
            }
        });
        // Bấm một lần là xem trước: bàn phím ở lại danh sách để đi tiếp bằng mũi tên
        if keep || !self.sidebar.focus_handle(cx).contains_focused(window, cx) {
            self.focus_main(window, cx);
        }
    }

    fn open_item(&mut self, action: &OpenItem, window: &mut Window, cx: &mut Context<Self>) {
        let target = match action.place {
            Place::Focused => Target::Focused,
            Place::Beside => Target::Other,
            Place::Left => Target::Side(Side::Left),
            Place::Right => Target::Side(Side::Right),
        };
        self.models.library.update(cx, |library, cx| {
            if library.flagged.take().is_some() {
                cx.notify();
            }
        });
        self.open_at(action.item, target, action.keep, window, cx);
    }

    fn pick_pdfs(&mut self, _: &AddPdfs, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_into(self.place_for(Group::Pdf, cx), window, cx);
    }

    fn pick_pdfs_to(&mut self, action: &AddPdfsTo, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_into(Some(action.0), window, cx);
    }

    fn pick_into(&mut self, folder: Option<FolderId>, window: &mut Window, cx: &mut Context<Self>) {
        if self.project(cx).is_none() {
            return;
        }
        self.pick(
            true,
            s::ADD_PDF,
            window,
            cx,
            move |this, paths, window, cx| this.add_files(paths, folder, None, window, cx),
        );
    }

    /// File mở từ ngoài app: thêm vào project đang mở rồi hiện file đầu tiên; chưa có project thì hỏi tạo.
    pub fn open_files(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        if !self.loaded {
            self.waiting.extend(paths);
        } else if self.project(cx).is_some() {
            self.add_files(paths, None, Some(Target::Focused), window, cx);
        } else {
            self.name_project(paths, window, cx);
        }
    }

    /// Thêm PDF vào project, trong thư mục `folder`; `None` là nơi nhận PDF mới. `open` là chỗ mở file đầu tiên khi thả vào pane.
    fn add_files(
        &mut self,
        paths: Vec<PathBuf>,
        folder: Option<FolderId>,
        open: Option<Target>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.project(cx) else {
            return;
        };
        let task = self.models.service.add_pdfs(project, paths, folder, cx);
        self.run(task, window, cx, move |this, report, window, cx| {
            if this.project(cx) != Some(project) {
                return;
            }
            let first = report
                .added
                .first()
                .map(|p| p.id)
                .or(report.duplicates.first().copied());
            let new = report.added.first().map(|p| p.id);
            this.report_added(report, cx);
            if let Some(new) = new {
                this.reveal_new(ItemId::Pdf(new), cx);
            }
            if let (Some(target), Some(id)) = (open, first) {
                this.open_at(ItemId::Pdf(id), target, true, window, cx);
            }
        });
    }

    /// File vừa thêm phải thấy được trong cây. Không kéo con trỏ đi theo: người dùng đang chọn thư mục nào thì file kế
    /// tiếp vẫn vào đó.
    fn reveal_new(&mut self, item: ItemId, cx: &mut Context<Self>) {
        let library = self.models.library.read(cx);
        let above = library.chain(library.parent_of(item.into()));
        self.models.layout.update(cx, |layout, cx| {
            for folder in above {
                layout.open_folder(folder, true, cx);
            }
        });
        self.sidebar
            .update(cx, |side, cx| side.uncover(item.into(), cx));
    }

    fn report_added(&mut self, report: AddReport, cx: &mut Context<Self>) {
        let AddReport {
            added,
            duplicates,
            skipped,
        } = report;
        let count = added.len();
        let same = duplicates.first().copied();
        let toast = self.models.library.update(cx, |library, cx| {
            for item in added {
                library.add_pdf(item);
            }
            library.flagged = same.map(ItemId::Pdf);
            library.sync_summary();
            cx.notify();
            let item = same.map(ItemId::Pdf)?;
            let text = match (count, duplicates.len()) {
                (0, 1) => s::duplicate(&library.title(item)?),
                (_, n) => s::duplicates(n),
            };
            let open = OpenItem {
                item,
                place: Place::Focused,
                keep: true,
            };
            Some(Toast::new(text).action(s::HINT_OPEN, open))
        });
        if let Some(item) = same {
            self.sidebar
                .update(cx, |side, cx| side.select(ItemId::Pdf(item), cx));
        }
        if let Some(toast) = toast {
            self.say(toast, cx);
        } else if let Some(text) = s::added(count, skipped.len()) {
            let mut toast = Toast::new(text);
            if !skipped.is_empty() {
                toast = toast.action(s::VIEW, ShowSkipped(skipped));
            }
            self.say(toast, cx);
        }
    }

    fn show_skipped(&mut self, action: &ShowSkipped, window: &mut Window, cx: &mut Context<Self>) {
        self.ask(Ask::Skipped(action.0.clone()), window, cx);
    }

    fn rename_item(&mut self, action: &RenameItem, window: &mut Window, cx: &mut Context<Self>) {
        self.show_sidebar(window, cx);
        self.sidebar
            .update(cx, |side, cx| side.edit(action.0.into(), false, window, cx));
    }

    /// Đổi tên cần thấy hàng trong sidebar.
    fn show_sidebar(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.squeezed(window, cx) {
            self.peek = true;
            cx.notify();
        } else {
            self.models
                .prefs
                .update(cx, |p, cx| p.update_settings(cx, |s| s.sidebar_open = true));
        }
    }

    pub(super) fn rename(
        &mut self,
        item: ItemId,
        name: &str,
        then_open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let library = self.models.library.read(cx);
        let (Some(project), Some(old)) = (library.project_id(), library.title(item)) else {
            return;
        };
        if !name.is_empty() && name != old.as_ref() {
            self.models.library.update(cx, |library, cx| {
                library.set_title(item, name);
                cx.notify();
            });
            let task = self
                .models
                .service
                .rename_item(project, item, name.to_owned(), cx);
            self.run(task, window, cx, |_, (), _, _| {});
        }
        if then_open {
            self.open_at(item, Target::Focused, true, window, cx);
        } else if self.popup.is_none() {
            window.focus(&self.sidebar.focus_handle(cx), cx);
        }
    }

    fn remove_item(&mut self, action: &RemoveItem, window: &mut Window, cx: &mut Context<Self>) {
        match action.0 {
            ItemId::Pdf(id) => self.remove_pdf(id, window, cx),
            ItemId::Note(id) => self.trash_note(id, window, cx),
        }
    }

    /// Gỡ ngay, có Hoàn tác. File gốc không bị đụng tới.
    fn remove_pdf(&mut self, id: DocId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.project(cx) else {
            return;
        };
        let item = ItemId::Pdf(id);
        let beside = self.neighbour(item, cx);
        let removed = self.models.library.update(cx, |library, cx| {
            let removed = library.take_pdf(id)?;
            library.sync_summary();
            cx.notify();
            Some(removed)
        });
        let Some(removed) = removed else { return };
        let layout = self.models.layout.read(cx);
        let (before, home) = (layout.save(), layout.home);
        self.models
            .layout
            .update(cx, |layout, cx| layout.close_kind(item, cx));
        let after = self.models.layout.read(cx).save();
        let text = s::removed_pdf(&removed.title);
        let step = self.push_undo(Undo::Removed(Box::new(Removed {
            removed,
            before,
            after,
            home,
        })));
        self.keep_row(beside, window, cx);
        let task = self.models.service.remove_pdf(project, id, cx);
        self.run_or(
            task,
            window,
            cx,
            |_, (), _, _| {},
            move |this, window, cx| {
                // Chưa gỡ được: trả hàng và các tab về như cũ
                if let Some(Undo::Removed(undo)) = this.take_undo(step) {
                    this.put_back(*undo, window, cx);
                }
            },
        );
        self.say(Toast::new(text).action(s::UNDO, UndoStep(step)), cx);
    }

    fn show_error(&mut self, action: &ShowError, _: &mut Window, cx: &mut Context<Self>) {
        self.say(Toast::error(s::failed(&action.0)), cx);
    }

    /// Chữ mới phải nằm trên đĩa rồi mới thoát; không được thì hỏi (07 mục 8.5, D9).
    pub(super) fn quit(&mut self, _: &Quit, window: &mut Window, cx: &mut Context<Self>) {
        if self.quitting.is_some() {
            return;
        }
        let settled = self.panes.update(cx, |panes, cx| panes.settle(cx));
        self.quitting = Some(cx.spawn_in(window, async move |this, cx| {
            let unsaved = settled.await;
            this.update_in(cx, |this, window, cx| {
                this.quitting = None;
                if unsaved.is_empty() {
                    cx.quit();
                    return;
                }
                let names = this.note_names(&unsaved, cx);
                this.ask(Ask::Unsaved(names), window, cx);
            })
            .ok();
        }));
    }

    pub(super) fn push_undo(&mut self, undo: Undo) -> u64 {
        self.last_undo += 1;
        self.undo.push((self.last_undo, undo));
        let extra = self.undo.len().saturating_sub(metrics::UNDO_STEPS);
        self.undo.drain(..extra);
        self.last_undo
    }

    fn take_undo(&mut self, step: u64) -> Option<Undo> {
        let at = self.undo.iter().position(|(id, _)| *id == step)?;
        Some(self.undo.remove(at).1)
    }

    fn undo_step(&mut self, action: &UndoStep, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(undo) = self.take_undo(action.0) {
            self.undo_one(undo, window, cx);
        }
    }

    fn undo_last(&mut self, _: &UndoLast, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, undo)) = self.undo.pop() {
            self.undo_one(undo, window, cx);
        }
    }

    fn undo_one(&mut self, undo: Undo, window: &mut Window, cx: &mut Context<Self>) {
        self.toast.update(cx, |toast, cx| toast.dismiss(cx));
        match undo {
            Undo::Removed(undo) => self.restore_pdf(*undo, window, cx),
            Undo::Move { back, drop } => self.arrange(back, drop, window, cx, |_, _, _| {}),
            Undo::Folder { new, open } => {
                self.create_folder(new, window, cx, move |this, id, _, cx| {
                    this.models
                        .layout
                        .update(cx, |layout, cx| layout.open_folder(id, open, cx));
                })
            }
        }
    }

    fn restore_pdf(&mut self, undo: Removed, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.project(cx) else {
            return;
        };
        let id = undo.removed.id;
        self.put_back(undo, window, cx);
        let task = self.models.service.restore_pdf(project, id, cx);
        self.run_or(
            task,
            window,
            cx,
            |_, (), _, _| {},
            move |this, _, cx| {
                this.models
                    .layout
                    .update(cx, |layout, cx| layout.close_kind(ItemId::Pdf(id), cx));
            },
        );
    }

    fn put_back(&mut self, undo: Removed, window: &mut Window, cx: &mut Context<Self>) {
        let id = undo.removed.id;
        self.models.library.update(cx, |library, cx| {
            library.add_pdf(undo.removed);
            library.sync_summary();
            cx.notify();
        });
        self.models.layout.update(cx, |layout, cx| {
            layout.reopen(ItemId::Pdf(id), undo.before, &undo.after, undo.home, cx)
        });
        self.focus_main(window, cx);
        self.sidebar
            .update(cx, |side, cx| side.select(ItemId::Pdf(id), cx));
    }

    /// Chỉ bỏ khỏi danh sách khi hệ điều hành đã nhận file vào Thùng rác.
    fn trash_note(&mut self, id: NoteId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.project(cx) else {
            return;
        };
        let item = ItemId::Note(id);
        let task = self.models.service.trash_note(project, id, cx);
        self.run(task, window, cx, move |this, (), window, cx| {
            let beside = this.neighbour(item, cx);
            let gone = this.models.library.update(cx, |library, cx| {
                let gone = library.take_note(id);
                library.sync_summary();
                cx.notify();
                gone
            });
            this.models
                .layout
                .update(cx, |layout, cx| layout.close_kind(item, cx));
            if let Some((_, note)) = gone {
                this.keep_row(beside, window, cx);
                this.say(Toast::new(s::trashed_note(&note.title)), cx);
            }
        });
    }

    /// Hàng sẽ được chọn sau khi `item` biến mất.
    fn neighbour(&self, item: ItemId, cx: &Context<Self>) -> Option<Entry> {
        let library = self.models.library.read(cx);
        let rows = library.siblings(item.into());
        let at = rows.iter().position(|e| *e == Entry::Item(item))?;
        rows.get(at + 1)
            .or_else(|| rows.get(at.checked_sub(1)?))
            .copied()
            .or(library.parent_of(item.into()).map(Entry::Folder))
    }

    fn keep_row(&mut self, item: Option<Entry>, window: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar.focus_handle(cx).contains_focused(window, cx) {
            if let Some(item) = item {
                // Sau khi sidebar đã chạy theo tab vừa thế chỗ
                let sidebar = self.sidebar.clone();
                cx.defer(move |cx| sidebar.update(cx, |side, cx| side.select(item, cx)));
            }
        } else {
            self.focus_main(window, cx);
        }
    }

    fn reveal_item(&mut self, action: &RevealItem, _: &mut Window, cx: &mut Context<Self>) {
        let library = self.models.library.read(cx);
        let path = match action.0 {
            ItemId::Pdf(id) => library.pdf(id).map(|p| &p.path),
            ItemId::Note(id) => library.note(id).map(|n| &n.path),
        };
        if let Some(path) = path {
            cx.reveal_path(path);
        }
    }

    fn mark_read(&mut self, action: &MarkRead, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf) = self.models.library.read(cx).pdf(action.0) else {
            return;
        };
        let Some(total) = pdf.page_count else { return };
        let action = MarkPages {
            marks: vec![Mark {
                doc: pdf.id,
                pages: 0..total,
                mark: PageMark::Read,
            }],
            said: s::marked_read(total, &pdf.title).into(),
        };
        self.mark_pages(&action, window, cx);
    }

    /// Áp dụng ngay, có Hoàn tác.
    fn mark_pages(&mut self, action: &MarkPages, window: &mut Window, cx: &mut Context<Self>) {
        let library = self.models.library.read(cx);
        let Some(project) = library.project_id() else {
            return;
        };
        let undo = (action.marks.iter())
            .filter_map(|m| Some(library.pdf(m.doc)?.undo(&m.pages, m.mark)))
            .flatten()
            .collect();
        let said = action.said.clone();
        let marks = action.marks.clone();
        let task = self.models.service.mark_pages(project, marks.clone(), cx);
        self.run(task, window, cx, move |this, items, _, cx| {
            this.show_pdfs(project, items, cx);
            // Lượt ghi đang chờ thử lại không được đánh dấu "đã đọc" trở lại
            this.unsaved_reading.retain(|event| {
                let (ReadEvent::Dwell { doc, page, .. }
                | ReadEvent::PageBecameRead { doc, page }
                | ReadEvent::PageHeard { doc, page }) = event;
                let undone = |m: &Mark| {
                    m.mark == PageMark::Unread && m.doc == *doc && m.pages.contains(&page.0)
                };
                !marks.iter().any(undone)
            });
            this.models.reading.update(cx, |reading, _| {
                for m in marks.into_iter().filter(|m| m.mark == PageMark::Unread) {
                    reading.forget(m.doc, m.pages);
                }
            });
            if said.is_empty() {
                this.toast.update(cx, |toast, cx| toast.dismiss(cx));
            } else {
                let undo = MarkPages {
                    marks: undo,
                    said: Default::default(),
                };
                this.say(Toast::new(said).action(s::UNDO, undo), cx);
            }
        });
    }

    fn mark_range(&mut self, action: &MarkRange, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf) = self.models.library.read(cx).pdf(action.0).cloned() else {
            return;
        };
        let models = self.models.clone();
        let view = cx.new(|cx| RangeDialog::new(models, &pdf, window, cx));
        let top = Some(metrics::ASK_TOP);
        self.show(view, PopupKind::Dialog, Popped::Modal { top }, window, cx);
    }

    fn ask_clear_shown(&mut self, _: &ClearShownBook, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, pdf)) = self.pdf_shown(cx) {
            let doc = pdf.read(cx).doc();
            self.ask_clear(&ClearBook(doc), window, cx);
        }
    }

    fn ask_clear(&mut self, action: &ClearBook, window: &mut Window, cx: &mut Context<Self>) {
        let id = action.0;
        let Some(project) = self.project(cx) else {
            return;
        };
        let read = self.models.service.book_data(project, id, cx);
        let speech = self.models.listen.read(cx).space_of(id, cx);
        let task = cx.spawn(async move |_, _| {
            let data = read.await?;
            let speech = speech.await;
            Ok(BookData { speech, ..data })
        });
        self.run(task, window, cx, move |this, data, window, cx| {
            if this.project(cx) != Some(project) {
                return;
            }
            let Some(pdf) = this.models.library.read(cx).pdf(id) else {
                return;
            };
            let title = pdf.title.clone();
            let view = cx.new(|cx| ClearDialog::new(id, title, data, cx));
            this.show_dialog(view, Popped::Modal { top: None }, window, cx);
        });
    }

    fn clear_book(
        &mut self,
        id: DocId,
        what: BookClear,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let library = self.models.library.read(cx);
        let (Some(project), Some(pdf)) = (library.project_id(), library.pdf(id)) else {
            return;
        };
        let title = pdf.title.clone();
        // Đóng trước: chữ gõ thêm vào ghi chú đang bị xóa sẽ không còn chỗ nào để tìm lại
        self.close_popup(window, cx);
        if !what.notes.is_empty() {
            self.models.layout.update(cx, |layout, cx| {
                for note in &what.notes {
                    layout.close_kind(ItemId::Note(*note), cx);
                }
            });
            self.keep_row(None, window, cx);
        }
        // Phần đang chờ ghi mà tới kho sau lệnh xóa thì sẽ dựng lại tiến độ
        let mut unsaved = Vec::new();
        if what.progress {
            self.models
                .reading
                .update(cx, |reading, cx| reading.forget_file(id, cx));
            unsaved = (self.unsaved_reading)
                .extract_if(.., |event| {
                    let (ReadEvent::Dwell { doc, .. }
                    | ReadEvent::PageBecameRead { doc, .. }
                    | ReadEvent::PageHeard { doc, .. }) = event;
                    *doc == id
                })
                .collect();
        }
        let cleared = Cleared {
            doc: id,
            marks: what.marks,
            ai: what.ai,
        };
        let (progress, more) = (
            what.progress,
            what.marks || what.progress || what.ai || what.speech,
        );
        if what.speech {
            let clear = (self.models.listen).update(cx, |l, cx| l.clear(Some(id), cx));
            self.run(clear, window, cx, |_, (), _, _| {});
        }
        let task = self.models.service.clear_book(project, id, what, cx);
        self.run_or(
            task,
            window,
            cx,
            move |this, done, _, cx| {
                this.models.library.update(cx, |library, cx| {
                    if library.project_id() == Some(project) {
                        for note in &done.trashed {
                            library.take_note(*note);
                        }
                        if let Some(item) = done.item {
                            library.replace_pdf(item);
                        }
                        library.sync_summary();
                    }
                    library.notes_version += 1;
                    library.said(project, done.expressed);
                    cx.emit(cleared);
                    cx.notify();
                });
                if progress {
                    // Lần nữa: giữa chừng bộ đếm còn thấy các trang này là đã đọc
                    let reading = &this.models.reading;
                    reading.update(cx, |reading, cx| reading.forget_file(id, cx));
                }
                let more = more || !done.trashed.is_empty();
                let toast = if done.missed.is_empty() {
                    Toast::new(s::cleared(&title))
                } else {
                    Toast::error(s::clear_missed(&done.missed, more))
                };
                this.say(toast, cx);
            },
            move |this, _, _| this.unsaved_reading.splice(0..0, unsaved).for_each(drop),
        );
    }

    fn mark_finished(
        &mut self,
        action: &MarkFinished,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_finished(action.0, true, window, cx);
    }

    fn mark_unfinished(
        &mut self,
        action: &MarkUnfinished,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_finished(action.0, false, window, cx);
    }

    fn set_finished(
        &mut self,
        id: DocId,
        finished: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.project(cx) else {
            return;
        };
        let task = (self.models.service).mark_finished(project, id, finished, cx);
        self.run(task, window, cx, move |this, items, _, cx| {
            this.show_pdfs(project, items, cx);
        });
    }

    fn mark_stuck(&mut self, action: &MarkStuck, window: &mut Window, cx: &mut Context<Self>) {
        let MarkStuck { doc, span, quote } = action.clone();
        let task = self.models.service.mark_stuck(doc, span, quote, cx);
        self.run(task, window, cx, move |this, passage, _, cx| {
            this.passages_changed(cx);
            let undo = SetStuck {
                passage,
                stuck: false,
            };
            this.say(Toast::new(s::MARKED_STUCK).action(s::UNDO, undo), cx);
        });
    }

    fn passages_changed(&self, cx: &mut Context<Self>) {
        self.models.library.update(cx, |library, cx| {
            library.passages_version += 1;
            cx.notify();
        });
    }

    fn set_stuck(&mut self, action: &SetStuck, window: &mut Window, cx: &mut Context<Self>) {
        let SetStuck { passage, stuck } = *action;
        let task = self.models.service.set_stuck(passage, stuck, cx);
        self.run(task, window, cx, move |this, (), _, cx| {
            this.passages_changed(cx);
            if stuck {
                this.toast.update(cx, |toast, cx| toast.dismiss(cx));
            } else {
                let undo = SetStuck {
                    passage,
                    stuck: true,
                };
                this.say(Toast::new(s::CLEARED).action(s::UNDO, undo), cx);
            }
        });
    }

    fn locate_pdf(&mut self, action: &LocatePdf, window: &mut Window, cx: &mut Context<Self>) {
        let id = action.0;
        self.pick(
            true,
            s::FIND_AGAIN,
            window,
            cx,
            move |this, paths, window, cx| {
                let (Some(project), Some(path)) = (this.project(cx), paths.into_iter().next())
                else {
                    return;
                };
                let task = this.models.service.relocate_pdf(project, id, path, cx);
                this.run(task, window, cx, |this, item, _, cx| {
                    this.models.library.update(cx, |library, cx| {
                        library.replace_pdf(item);
                        cx.notify();
                    });
                });
            },
        );
    }

    fn use_new_file(&mut self, action: &UseNewFile, window: &mut Window, cx: &mut Context<Self>) {
        let old = action.0;
        let Some(project) = self.project(cx) else {
            return;
        };
        let task = self.models.service.replace_pdf(project, old, cx);
        self.run(task, window, cx, move |this, item, _, cx| {
            if this.project(cx) != Some(project) {
                return;
            }
            let new = item.id;
            this.models.library.update(cx, |library, cx| {
                library.swap_pdf(old, item);
                cx.notify();
            });
            if new != old {
                this.models.layout.update(cx, |layout, cx| {
                    layout.swap_item(ItemId::Pdf(old), ItemId::Pdf(new), cx)
                });
            }
        });
    }

    // Ghi chú

    fn add_note(&mut self, note: NoteItem, cx: &mut Context<Self>) -> ItemId {
        let item = ItemId::Note(note.id);
        self.models.library.update(cx, |library, cx| {
            if !library.has(item)
                && let Some(project) = &mut library.current
            {
                project.notes.push(note);
            }
            library.sync_summary();
            cx.notify();
        });
        item
    }

    /// Nơi file mới sẽ vào, theo dòng đang chọn trong sidebar.
    fn place_for(&self, group: Group, cx: &App) -> Option<FolderId> {
        let at = self.sidebar.read(cx).cursor;
        self.models.library.read(cx).place_for(group, at)
    }

    fn make_note(
        &mut self,
        title: &str,
        folder: Option<FolderId>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, ItemId, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(project) = self.project(cx) else {
            return;
        };
        let task = self
            .models
            .service
            .create_note(project, title.to_owned(), folder, cx);
        self.run(task, window, cx, move |this, note, window, cx| {
            if this.project(cx) != Some(project) {
                return;
            }
            let item = this.add_note(note, cx);
            this.reveal_new(item, cx);
            then(this, item, window, cx);
        });
    }

    fn new_note(&mut self, _: &NewNote, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.place_for(Group::Note, cx);
        self.make_note(s::NEW_NOTE, folder, window, cx, |this, item, window, cx| {
            this.open_at(item, Target::Focused, true, window, cx)
        });
    }

    fn new_note_in(&mut self, action: &NewNoteIn, window: &mut Window, cx: &mut Context<Self>) {
        self.name_note(Some(action.0), window, cx);
    }

    fn new_note_inline(&mut self, _: &NewNoteInline, window: &mut Window, cx: &mut Context<Self>) {
        self.name_note(self.place_for(Group::Note, cx), window, cx);
    }

    /// Tạo ghi chú rồi đặt tên tại chỗ.
    fn name_note(&mut self, folder: Option<FolderId>, window: &mut Window, cx: &mut Context<Self>) {
        self.make_note(s::NEW_NOTE, folder, window, cx, |this, item, window, cx| {
            this.sidebar
                .update(cx, |side, cx| side.edit(item.into(), true, window, cx))
        });
    }

    fn create_note_named(
        &mut self,
        action: &CreateNoteNamed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = self.place_for(Group::Note, cx);
        self.make_note(&action.0, folder, window, cx, |this, item, window, cx| {
            this.open_at(item, Target::Focused, true, window, cx)
        });
    }

    fn open_companion(
        &mut self,
        action: &OpenCompanion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.project(cx) else {
            return;
        };
        let doc = action.0;
        let task = self.models.service.companion_note(project, doc, cx);
        self.run(task, window, cx, move |this, note, window, cx| {
            if this.project(cx) != Some(project) {
                return;
            }
            let item = this.add_note(note, cx);
            this.reveal_new(item, cx);
            // PDF phải ở cạnh ghi chú của nó, không thì "ghi chú kèm" không có gì để kèm
            if this
                .models
                .layout
                .read(cx)
                .locate(ItemId::Pdf(doc))
                .is_none()
            {
                this.open_at(ItemId::Pdf(doc), Target::Focused, true, window, cx);
            }
            this.open_at(item, Target::Other, true, window, cx);
        });
    }

    // Trích đoạn

    fn quote_passage(
        &mut self,
        action: &QuotePassage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.project(cx) else {
            return;
        };
        let QuotePassage {
            doc,
            span,
            ref said,
        } = *action;
        let said = said.trim().to_owned();
        let task = self.models.service.excerpt(project, doc, span, cx);
        self.run(task, window, cx, move |this, excerpt, window, cx| {
            if this.project(cx) != Some(project) {
                return;
            }
            this.show_pdfs(project, excerpt.changed, cx);
            let mut block = excerpt.block;
            if !said.is_empty() {
                block = format!("{block}\n\n{said}");
            }
            let layout = this.models.layout.read(cx);
            // Ghi chú đang hiện, ở pane kia
            let shown = (0..layout.panes().len())
                .filter_map(|pane| layout.active_in(pane))
                .find_map(|tab| match tab.kind {
                    TabKind::Note(note) => Some((tab.id, note)),
                    _ => None,
                });
            match shown {
                Some((tab, note)) => this.quote_here(tab, note, &block, QuoteAt::Caret, window, cx),
                None => this.quote_to_companion(project, doc, block, window, cx),
            }
        });
    }

    fn quote_here(
        &mut self,
        tab: TabId,
        note: NoteId,
        block: &str,
        at: QuoteAt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let panes = self.panes.clone();
        if !panes.update(cx, |panes, cx| panes.quote(note, block, at, window, cx)) {
            return self.say(Toast::error(s::failed(s::QUOTE_REFUSED)), cx);
        }
        (self.models.layout).update(cx, |layout, cx| layout.activate(tab, cx));
        self.focus_main(window, cx);
    }

    /// Thả một đoạn PDF vào khe `at` của ghi chú đang hiện.
    fn drop_passage(
        &mut self,
        doc: DocId,
        span: (TextPos, TextPos),
        (note, at): (NoteId, usize),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.project(cx) else {
            return;
        };
        if span.1.page.0 - span.0.page.0 >= ANCHOR_MAX_PAGES {
            let why = s::failed(&s::quote_too_long(ANCHOR_MAX_PAGES));
            return self.say(Toast::error(why), cx);
        }
        let task = self.models.service.excerpt(project, doc, span, cx);
        self.run(task, window, cx, move |this, excerpt, window, cx| {
            if this.project(cx) != Some(project) {
                return;
            }
            this.show_pdfs(project, excerpt.changed, cx);
            let layout = this.models.layout.read(cx);
            match layout.locate(ItemId::Note(note)) {
                Some((_, tab)) => {
                    let at = QuoteAt::Gap(at);
                    this.quote_here(tab.id, note, &excerpt.block, at, window, cx)
                }
                None => this.say(Toast::error(s::failed(s::QUOTE_REFUSED)), cx),
            }
        });
    }

    /// Không có ghi chú nào đang hiện: trích vào ghi chú kèm, trang và bàn phím ở nguyên.
    fn quote_to_companion(
        &mut self,
        project: ProjectId,
        doc: DocId,
        block: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let task = (self.models.service).quote_to_companion(project, doc, block.clone(), cx);
        self.run(task, window, cx, move |this, quoted, window, cx| {
            if this.project(cx) != Some(project) {
                return;
            }
            let (note, title) = (quoted.note.id, quoted.note.title.clone());
            let item = this.add_note(quoted.note, cx);
            let panes = this.panes.clone();
            let done = quoted.written
                || panes.update(cx, |panes, cx| {
                    panes.quote(note, &block, QuoteAt::End, window, cx)
                });
            if !done {
                return this.say(Toast::error(s::failed(s::QUOTE_REFUSED)), cx);
            }
            let open = OpenItem {
                item,
                place: Place::Beside,
                keep: true,
            };
            let said = Toast::new(s::quoted_into(&title)).action(s::HINT_OPEN, open);
            this.say(said, cx);
        });
    }

    fn open_quote_source(
        &mut self,
        action: &OpenQuoteSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (from, project) = (action.from, self.project(cx));
        let whole_page = action.link.is_page();
        let task = (self.models.service).quote_source(action.link, action.quote.clone(), cx);
        self.run(task, window, cx, move |this, found, window, cx| {
            if this.project(cx) != project {
                return;
            }
            let library = this.models.library.read(cx);
            let Some(source) = found.filter(|f| library.has(ItemId::Pdf(f.doc))) else {
                // Thêm lại đúng file đó thì chip sáng lại, vì liên kết giữ hash của file
                let said = Toast::error(s::QUOTE_NO_SOURCE).action(s::FIND_AGAIN, AddPdfs);
                return this.say(said, cx);
            };
            this.peek = false;
            let models = this.models.clone();
            // "Pane kia" là so với ghi chú chứa liên kết
            models.layout.update(cx, |layout, cx| {
                if let Some((pane, _)) = layout.workspace.find(from) {
                    layout.focus(pane, cx);
                }
            });
            match source.passage {
                Some(passage) => {
                    models.open_passage(source.doc, passage, Target::Other, cx);
                }
                None => {
                    let (kind, page) = (TabKind::Pdf(source.doc), Some(source.page));
                    models.open_page(kind, page, Target::Other, cx);
                    if !whole_page {
                        this.say(Toast::new(s::QUOTE_MOVED), cx);
                    }
                }
            }
            this.focus_main(window, cx);
        });
    }

    fn open_note_quote(
        &mut self,
        action: &OpenNoteQuote,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let OpenNoteQuote { from, note, quote } = *action;
        if !self.models.library.read(cx).has(ItemId::Note(note)) {
            return;
        }
        self.peek = false;
        let models = self.models.clone();
        models.layout.update(cx, |layout, cx| {
            let Some((pane, _)) = layout.workspace.find(from) else {
                return;
            };
            layout.focus(pane, cx);
            // Ghi chú chỉ có một tab: đang nằm sau chính PDF này thì đưa nó sang pane kia
            if let Some((at, tab)) = layout.locate(ItemId::Note(note))
                && at == pane
            {
                layout.move_tab(tab.id, Target::Other, cx);
                layout.focus(pane, cx);
            }
        });
        models.open_quote(note, quote, Target::Other, cx);
        self.focus_main(window, cx);
    }

    // Hàng đang chọn trong sidebar

    fn row_beside(&mut self, _: &RowOpenBeside, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Entry::Item(item)) = self.cursor(cx) {
            self.open_at(item, Target::Other, true, window, cx);
        }
    }

    fn row_rename(&mut self, _: &RowRename, window: &mut Window, cx: &mut Context<Self>) {
        match self.cursor(cx) {
            Some(Entry::Item(item)) => self.rename_item(&RenameItem(item), window, cx),
            Some(Entry::Folder(id)) => self.rename_folder(&RenameFolder(id), window, cx),
            None => {}
        }
    }

    fn row_remove(&mut self, _: &RowRemove, window: &mut Window, cx: &mut Context<Self>) {
        match self.sidebar.read(cx).targets()[..] {
            [] => {}
            [Entry::Item(item)] => self.remove_item(&RemoveItem(item), window, cx),
            [Entry::Folder(id)] => self.dissolve_folder(&DissolveFolder(id), window, cx),
            _ => self.say(Toast::new(s::PICKED_REMOVE), cx),
        }
    }

    fn row_up(&mut self, _: &RowMoveUp, window: &mut Window, cx: &mut Context<Self>) {
        self.move_row(-1, window, cx);
    }

    fn row_down(&mut self, _: &RowMoveDown, window: &mut Window, cx: &mut Context<Self>) {
        self.move_row(1, window, cx);
    }

    fn move_row(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.cursor(cx) else { return };
        // Hàng bị lọc đi thì bước qua, để mỗi lần bấm đều thấy hàng đổi chỗ
        let shown = self.sidebar.read(cx).rows();
        let mut rows = self.models.library.read(cx).siblings(entry);
        rows.retain(|e| shown.iter().any(|r| r.entry == *e));
        let at = rows.iter().position(|e| *e == entry);
        let beside = at.and_then(|at| rows.get(at.checked_add_signed(by)?));
        if let Some(row) = beside.copied() {
            let after = by > 0;
            self.place(vec![entry], Spot::Beside { row, after }, window, cx);
        }
    }

    fn row_menu(&mut self, _: &RowMenu, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(entry) = self.cursor(cx) {
            let at = self.sidebar.read(cx).row_corner(entry);
            self.entry_menu(entry, at, window, cx);
        }
    }

    pub(super) fn entry_menu(
        &mut self,
        entry: Entry,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let targets = self.sidebar.read(cx).targets();
        let entries = match entry {
            _ if targets.len() > 1 && targets.contains(&entry) => picked_menu(targets),
            Entry::Item(item) => item_menu(item),
            Entry::Folder(id) => folder_menu(id),
        };
        self.menu(entries, at, window, cx);
    }

    // Thư mục

    /// Đang ở sidebar thì là các hàng đang chọn, không thì file đang mở.
    fn row_move_to(&mut self, _: &RowMoveTo, window: &mut Window, cx: &mut Context<Self>) {
        let side = self.sidebar.focus_handle(cx).is_focused(window);
        let active = self.models.layout.read(cx).active_item();
        let entries = match active {
            Some(item) if !side => vec![item.into()],
            _ => self.sidebar.read(cx).targets(),
        };
        self.move_to(&MoveTo(entries), window, cx);
    }

    fn move_to(&mut self, action: &MoveTo, window: &mut Window, cx: &mut Context<Self>) {
        if action.0.is_empty() || self.project(cx).is_none() {
            return;
        }
        let (models, entries) = (self.models.clone(), action.0.clone());
        let view = cx.new(|cx| MoveToView::new(models, entries, window, cx));
        self.show(view, PopupKind::MoveTo, Popped::Top, window, cx);
    }

    fn place_entries(
        &mut self,
        action: &PlaceEntries,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let spot = Spot::Into(action.to);
        self.place(action.entries.clone(), spot, window, cx);
    }

    /// Dời các dòng tới `spot`, có Hoàn tác. Xếp lại trong cùng thư mục thì không báo gì.
    fn place(
        &mut self,
        entries: Vec<Entry>,
        spot: Spot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let library = self.models.library.read(cx);
        let moves = library.plan(&entries, spot);
        let Some(first) = moves.first() else { return };
        let back = library.places(moves.iter().map(|m| m.entry));
        let to = first.to;
        let changed = back.iter().filter(|m| m.to != to).count();
        let title = library.entry_title(first.entry).unwrap_or_default();
        let folder = to.and_then(|id| library.folder(id)).map(|f| f.name.clone());
        let select = first.entry;
        let count = moves.len();
        self.arrange(moves, None, window, cx, move |this, missed, cx| {
            let step = this.push_undo(Undo::Move { back, drop: None });
            if changed > 0 && missed < count {
                let text = s::moved(count - missed, &title, folder.as_deref());
                this.say(Toast::new(text).action(s::UNDO, UndoStep(step)), cx);
            }
        });
        // Đích là một thư mục đang gập thì để nó gập, chỉ đưa con trỏ tới đó
        let closed = to.filter(|id| !self.models.layout.read(cx).open_folders.contains(id));
        let select = closed.map_or(select, Entry::Folder);
        self.sidebar.update(cx, |side, cx| side.select(select, cx));
    }

    /// Hiện kết quả ngay rồi mới ghi. `then` nhận số dòng không dời được.
    fn arrange(
        &mut self,
        mut moves: Vec<Move>,
        drop: Option<FolderId>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, usize, &mut Context<Self>) + 'static,
    ) {
        let library = self.models.library.read(cx);
        let Some(project) = library.project_id() else {
            return;
        };
        // Hoàn tác có thể nhắc tới dòng hay thư mục nay không còn
        moves.retain(|m| {
            library.entry_title(m.entry).is_some()
                && m.to.is_none_or(|id| library.folder(id).is_some())
                && library.fits(m.entry, m.to)
        });
        let drop = drop.filter(|id| library.folder(*id).is_some());
        if moves.is_empty() && drop.is_none() {
            return;
        }
        let before = self.sidebar.read(cx).rows();
        self.models.library.update(cx, |library, cx| {
            library.show_moves(&moves, drop);
            cx.notify();
        });
        self.sidebar.update(cx, |side, cx| side.slide(&before, cx));
        let task = self.models.service.move_entries(project, moves, drop, cx);
        self.tree_moves += 1;
        let turn = self.tree_moves;
        self.run(task, window, cx, move |this, new, _, cx| {
            if this.project(cx) != Some(project) {
                return;
            }
            let missed = new.missed.len();
            // Còn lần dời sau đang chờ thì cây này đã cũ so với màn hình: để kết quả cuối cùng nói
            if this.tree_moves == turn {
                this.arranged(project, new, cx);
            } else {
                this.say_missed(&new, cx);
            }
            then(this, missed, cx);
        });
    }

    /// Áp cây mới, báo những dòng không dời được.
    fn arranged(&mut self, project: ProjectId, new: Arrangement, cx: &mut Context<Self>) {
        self.say_missed(&new, cx);
        self.models.library.update(cx, |library, cx| {
            library.arrange(project, new);
            cx.notify();
        });
    }

    fn say_missed(&mut self, new: &Arrangement, cx: &mut Context<Self>) {
        if let Some(first) = new.missed.first() {
            self.say(Toast::error(s::not_moved(first, new.missed.len() - 1)), cx);
        }
    }

    fn create_folder(
        &mut self,
        new: NewFolder,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, FolderId, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(project) = self.project(cx) else {
            return;
        };
        let task = self.models.service.create_folder(project, new, cx);
        self.run(task, window, cx, move |this, (id, new), window, cx| {
            if this.project(cx) != Some(project) {
                return;
            }
            this.arranged(project, new, cx);
            then(this, id, window, cx);
        });
    }

    fn make_folder(&mut self, action: &MakeFolder, window: &mut Window, cx: &mut Context<Self>) {
        let library = self.models.library.read(cx);
        let inside = library.outermost(&action.entries);
        // Gom các dòng cùng một chỗ thì thư mục mới đứng ngay chỗ đó
        let home = |e: &Entry| library.parent_of(*e);
        let around = inside.first().map(|e| library.siblings(*e));
        let first = (around.into_iter().flatten())
            .find(|e| inside.contains(e))
            .filter(|first| inside.iter().all(|e| home(e) == home(first)))
            .filter(|_| action.name.is_none() && action.parent.is_none());
        // Tạo thư mục trống: trong thư mục đang chọn, hoặc cạnh file đang chọn
        let empty = inside.is_empty() && action.name.is_none();
        let near = (self.sidebar.read(cx).cursor)
            .filter(|_| empty)
            .and_then(|e| e.folder().or(home(&e)));
        let parent = (action.parent).or(first.as_ref().and_then(home)).or(near);
        let key = first.and_then(|first| library.key_before(first));
        let entries = library.places(inside);
        let back = entries.clone();
        let count = entries.len();
        let title = (entries.first())
            .and_then(|m| library.entry_title(m.entry))
            .unwrap_or_default();
        let named = action.name.is_some();
        let new = NewFolder {
            id: None,
            parent,
            name: action.name.clone().unwrap_or(s::NEW_FOLDER.to_owned()),
            key,
            entries,
        };
        self.show_sidebar(window, cx);
        self.create_folder(new, window, cx, move |this, id, window, cx| {
            if count > 0 {
                let step = this.push_undo(Undo::Move {
                    back,
                    drop: Some(id),
                });
                let library = this.models.library.read(cx);
                let name = library.folder(id).map(|f| f.name.clone());
                if named {
                    let text = s::moved(count, &title, name.as_deref());
                    this.say(Toast::new(text).action(s::UNDO, UndoStep(step)), cx);
                }
                this.models
                    .layout
                    .update(cx, |layout, cx| layout.open_folder(id, true, cx));
            }
            let folder = Entry::Folder(id);
            this.sidebar.update(cx, |side, cx| match named {
                true => side.select(folder, cx),
                false => side.edit(folder, true, window, cx),
            });
        });
    }

    fn rename_folder(
        &mut self,
        action: &RenameFolder,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_sidebar(window, cx);
        let folder = Entry::Folder(action.0);
        self.sidebar
            .update(cx, |side, cx| side.edit(folder, false, window, cx));
    }

    /// Chốt tên thư mục sau khi sửa tại chỗ.
    pub(super) fn name_folder(
        &mut self,
        id: FolderId,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let library = self.models.library.read(cx);
        let old = library.folder(id).map(|f| f.name.clone());
        let project = library.project_id();
        if let (Some(project), Some(old)) = (project, old)
            && !name.is_empty()
            && name != old.as_ref()
        {
            let task = (self.models.service).rename_folder(project, id, name.to_owned(), cx);
            self.run(task, window, cx, move |this, new, _, cx| {
                this.arranged(project, new, cx)
            });
        }
        if self.popup.is_none() {
            window.focus(&self.sidebar.focus_handle(cx), cx);
        }
    }

    /// Không xóa gì: mọi thứ bên trong lên một cấp.
    fn dissolve_folder(
        &mut self,
        action: &DissolveFolder,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = action.0;
        let library = self.models.library.read(cx);
        let Some(folder) = library.folder(id).cloned() else {
            return;
        };
        let inside = library.children(Some(id));
        // Mọi thứ bên trong đứng vào đúng chỗ của thư mục
        let spot = Spot::Beside {
            row: Entry::Folder(id),
            after: true,
        };
        let moves = library.plan(&inside, spot);
        let inside = library.places(inside);
        let next = library.siblings(Entry::Folder(id));
        let at = next.iter().position(|e| *e == Entry::Folder(id));
        let next = at.and_then(|at| next.get(at + 1).or_else(|| next.get(at.checked_sub(1)?)));
        let next = next.copied().or(folder.parent.map(Entry::Folder));
        let open = self.models.layout.read(cx).open_folders.contains(&id);
        let text = s::dissolved(&folder.name);
        let new = NewFolder {
            id: Some(id),
            parent: folder.parent,
            name: folder.name.to_string(),
            key: Some(folder.sort_key),
            entries: inside,
        };
        self.arrange(moves, Some(id), window, cx, move |this, missed, cx| {
            if missed == 0 {
                let step = this.push_undo(Undo::Folder { new, open });
                this.say(Toast::new(text).action(s::UNDO, UndoStep(step)), cx);
            }
        });
        if let Some(next) = next {
            self.sidebar.update(cx, |side, cx| side.select(next, cx));
        }
    }

    fn reveal_folder(&mut self, action: &RevealFolder, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(folder) = self.models.library.read(cx).folder(action.0) {
            cx.open_with_system(&folder.path);
        }
    }

    // Thả

    pub(super) fn dropped(&mut self, event: &Dropped, window: &mut Window, cx: &mut Context<Self>) {
        match (&event.source, event.drop) {
            (Source::Rows(rows), Drop::Place(spot)) => self.place(rows.clone(), spot, window, cx),
            (Source::Rows(rows), Drop::Group) => {
                let group = MakeFolder {
                    name: None,
                    parent: None,
                    entries: rows.clone(),
                };
                self.make_folder(&group, window, cx);
            }
            (Source::Files(paths), Drop::Create) => self.name_project(paths.clone(), window, cx),
            (Source::Files(paths), Drop::Add(folder)) => {
                self.add_files(paths.clone(), folder, None, window, cx)
            }
            (Source::Files(paths), drop) => {
                let target = self.landing(drop, cx);
                self.add_files(paths.clone(), None, target, window, cx);
            }
            (Source::Passage { doc, span }, Drop::Quote { note, at }) => {
                self.drop_passage(*doc, *span, (note, at), window, cx)
            }
            (Source::Passage { .. }, _) => {}
            (source @ Source::Rows(_), drop) => {
                if let (Some(target), Some(item)) = (self.landing(drop, cx), source.item()) {
                    self.models
                        .layout
                        .update(cx, |layout, cx| layout.drop_item(item, target, cx));
                    self.focus_main(window, cx);
                }
            }
            (Source::Tab { id, .. }, drop) => {
                if let Some(target) = self.landing(drop, cx) {
                    let id = *id;
                    self.models
                        .layout
                        .update(cx, |layout, cx| layout.move_tab(id, target, cx));
                    self.focus_main(window, cx);
                }
            }
        }
    }

    /// Thả lên trang tổng quan là mở ở pane đang focus.
    fn landing(&self, drop: Drop, cx: &Context<Self>) -> Option<Target> {
        if self.models.layout.read(cx).shows_home() {
            return Some(Target::Focused);
        }
        drop.target()
    }
}
