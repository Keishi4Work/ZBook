//! Tab ghi chú: trình soạn markdown, tự lưu, và các trạng thái khi file bị đổi từ bên ngoài
//! (docs/ui/note.md; 07 mục 8).

mod check;
mod compare;
mod drop;
mod edits;
mod flash;
mod format;
mod found;
mod marks;
mod math;
mod quote;
mod slash;
mod source;
mod status;
mod style;
mod view;

pub use source::*;

use crate::actions::*;
use crate::model::Models;
use crate::service::ItemId;
use crate::strings as s;
use crate::theme::{Theme, metrics, theme};
use crate::views::ai::CHECK_BLOCK;
use crate::views::placeholder::{ContentProvider, QuoteAt, TabContent};
use check::Check;
use compare::{Compare, Subject};
use flash::Flash;
use format::Bar;
use found::Found;
use gpui::{
    AnyWindowHandle, App, AppContext, Context, Entity, FocusHandle, Focusable, FutureExt,
    KeyBinding, Pixels, ScrollHandle, SharedString, Task, WeakEntity, Window, point, px,
};
use math::{Drawn, Formulas, draw_all};
use slash::Slash;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use zbook_core::NoteId;
use zbook_core::anchor::starts_ai_block;
use zbook_core::workspace::{Tab, TabKind};
use zorite_editor::{EditorEvent, EditorState};

/// Ngữ cảnh phím của trình soạn. Phím ở đây đi trước phím của khung.
const EDITOR: Option<&str> = Some("Editor");
/// Đang mở menu `/`.
const SLASH_OPEN: &str = "NoteMenu";
const SLASH: Option<&str> = Some("NoteMenu > Editor");

/// Gọi một lần lúc khởi động.
pub fn init(cx: &mut App) {
    style::init();
    zorite_editor::bind_keys(cx);
    cx.bind_keys([
        KeyBinding::new(keys::LINK, NoteLink, EDITOR),
        KeyBinding::new(keys::BOLD, NoteFormat(TextMark::Bold), EDITOR),
        KeyBinding::new(keys::ITALIC, NoteFormat(TextMark::Italic), EDITOR),
        KeyBinding::new(keys::CODE, NoteFormat(TextMark::Code), EDITOR),
        KeyBinding::new(keys::MATH, NoteFormat(TextMark::Math), EDITOR),
        KeyBinding::new(keys::CONFIRM_BESIDE, NoteCheck, EDITOR),
        KeyBinding::new(keys::CONFIRM_BESIDE, NoteCheck, Some(CHECK_BLOCK)),
        KeyBinding::new("up", ListUp, SLASH),
        KeyBinding::new("down", ListDown, SLASH),
        KeyBinding::new("enter", ListConfirm, SLASH),
        KeyBinding::new("tab", ListConfirm, SLASH),
        KeyBinding::new("escape", Cancel, SLASH),
    ]);
}

/// Mở tab ghi chú bằng [`NoteView`], loại tab khác giao cho `next`.
pub struct NoteContent {
    source: Rc<dyn NoteSource>,
    next: Rc<dyn ContentProvider>,
    /// Mỗi ghi chú có tối đa một trình soạn (07 mục 8.2). Tab vừa đóng còn sống tới hết hiệu ứng, nên mở lại
    /// ngay thì phải dùng lại đúng view đó.
    open: RefCell<HashMap<NoteId, WeakEntity<NoteView>>>,
}

impl NoteContent {
    pub fn new(source: Rc<dyn NoteSource>, next: Rc<dyn ContentProvider>) -> Self {
        Self {
            source,
            next,
            open: RefCell::default(),
        }
    }
}

impl ContentProvider for NoteContent {
    fn open(&self, tab: Tab, models: &Models, window: &mut Window, cx: &mut App) -> TabContent {
        let TabKind::Note(note) = tab.kind else {
            return self.next.open(tab, models, window, cx);
        };
        let mut open = self.open.borrow_mut();
        open.retain(|_, view| view.is_upgradable());
        let body = match open.get(&note).and_then(WeakEntity::upgrade) {
            Some(view) => {
                view.update(cx, |view, _| view.tab = tab);
                view
            }
            None => {
                let (models, source) = (models.clone(), self.source.clone());
                let view = cx.new(|cx| NoteView::new(tab, note, models, source, window, cx));
                open.insert(note, view.downgrade());
                view
            }
        };
        let status = cx.new(|cx| status::Status::new(body.clone(), cx));
        TabContent {
            focus: body.read(cx).editor.focus_handle(cx),
            status: status.into(),
            body: body.into(),
        }
    }

    fn quote(
        &self,
        note: NoteId,
        block: &str,
        at: QuoteAt,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let view = self.open.borrow().get(&note).and_then(WeakEntity::upgrade);
        view.is_some_and(|view| view.update(cx, |view, cx| view.quote(block, at, window, cx)))
    }

    fn settle(&self, cx: &mut App) -> Task<Vec<NoteId>> {
        let views: Vec<_> = (self.open.borrow().values())
            .filter_map(WeakEntity::upgrade)
            .collect();
        let named: Vec<_> = (views.iter())
            .filter_map(|view| view.update(cx, |view, cx| view.name_from_title(cx)))
            .collect();
        let settled = self.source.settle(cx);
        cx.spawn(async move |cx| {
            // Tên file không đáng để ổ đang treo giữ app lại
            let wait = Duration::from_millis(metrics::NAME_WAIT_MS);
            let named = async {
                for name in named {
                    name.await;
                }
            };
            let _ = named.with_timeout(wait, cx.background_executor()).await;
            settled.await
        })
    }
}

enum Load {
    Loading,
    Ready,
    Failed(OpenError),
}

pub struct NoteView {
    tab: Tab,
    note: NoteId,
    models: Models,
    source: Rc<dyn NoteSource>,
    /// Cả nội dung tab, gồm thanh báo và màn chọn bản. Bàn phím rơi vào đây thì về trình soạn.
    focus: FocusHandle,
    pub editor: Entity<EditorState>,
    formulas: Formulas,
    scroll: ScrollHandle,
    load: Load,
    buffer: Option<Box<dyn NoteBuffer>>,
    /// [`EditorState::generation`] đã gửi cho `buffer`.
    sent: u64,
    state: SaveState,
    /// Vì sao chữ chưa nằm ở đâu trên đĩa.
    lost: Option<SharedString>,
    /// Chữ đầu tiên chưa vào file, và chữ mới nhất.
    dirty: Option<(Instant, Instant)>,
    saving: Option<Task<()>>,
    /// Lần ghi này lâu hơn bình thường.
    late: bool,
    reloaded: Option<SharedString>,
    words: usize,
    /// Ghi chú vừa tạo bằng `Ctrl+N`: lấy tên theo tiêu đề một lần, khi con trỏ rời dòng đầu.
    naming: bool,
    drafts: Vec<Draft>,
    compare: Option<Compare>,
    asking: Option<Task<()>>,
    /// Đang làm một lựa chọn: không nhận lựa chọn thứ hai.
    busy: Option<Task<()>>,
    /// Bản mới tới giữa lúc ghép dấu, xét lại khi ghép xong.
    waiting: Option<Reload>,
    /// Con trỏ ở lần xem trước, để chỉ cuộn theo khi người dùng dời nó.
    caret: usize,
    /// Người dùng đã đặt con trỏ hoặc gõ từ lúc mở.
    placed: bool,
    slash: Option<Slash>,
    format: Option<Bar>,
    /// Chuột đang nhấn từ trong ghi chú, và vùng chọn lúc nhấn.
    pressed: Option<Range<usize>>,
    sources: style::Sources,
    /// Đoạn trích tới lúc file còn đang đọc, hoặc đang ghép dấu.
    quotes: Vec<quote::Waiting>,
    /// Giữ view tới khi đọc xong file, để đóng tab ngay thì đoạn trích đang chờ vẫn vào ghi chú.
    held: Option<Entity<Self>>,
    window: AnyWindowHandle,
    /// Đưa con trỏ vào vùng nhìn sau khi khung hình này vẽ xong.
    follow: bool,
    /// Đưa chỗ này (byte) vào vùng nhìn, tương tự.
    seek: Option<usize>,
    /// Đưa khối kiểm tra vào vùng nhìn, tương tự.
    show_check: bool,
    check: Option<Check>,
    /// Đang tìm đoạn gốc để kiểm tra.
    finding: Option<Task<()>>,
    found: Option<Found>,
    flash: Option<Flash>,
    /// Chỗ cuộn trước khi xem trước kết quả tìm.
    before: Option<Pixels>,
    /// Lần nhảy gần nhất đã làm theo, xem [`crate::model::search::Reveal::seq`].
    followed: u64,
    opening: Option<Task<()>>,
    _changes: Option<Task<()>>,
}

impl NoteView {
    fn new(
        tab: Tab,
        note: NoteId,
        models: Models,
        source: Rc<dyn NoteSource>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let scroll = ScrollHandle::new();
        let held = scroll.clone();
        let (formulas, wanted) = Formulas::new();
        let drawn = formulas.clone();
        let mut sources = style::Sources::default();
        sources.update(models.library.read(cx).links());
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx).with_placeholder(s::NOTE_HINT);
            editor.set_markdown_style(style::syntax(theme(cx), &sources), cx);
            editor.set_diagnostic_style(style::wrong_words(theme(cx)), cx);
            editor.set_labels(style::labels(), cx);
            editor.set_scroll_compensator(move |by, _, _| {
                let at = held.offset();
                held.set_offset(point(at.x, at.y - by));
            });
            editor.set_math_as_text();
            editor.set_block_paste(starts_ai_block);
            editor.set_block_math_provider(move |latex, display, size| {
                drawn.get(latex, display, size * metrics::MATH_SCALE)
            });
            editor
        });
        cx.spawn(async move |this, cx| {
            while wanted.recv_async().await.is_ok() {
                let Ok(jobs) = this.read_with(cx, |this, _| this.formulas.jobs()) else {
                    return;
                };
                if jobs.is_empty() {
                    continue;
                }
                let drawn = cx.background_spawn(async move { draw_all(jobs) }).await;
                this.update(cx, |this, cx| this.formulas_drawn(drawn, cx))
                    .ok();
            }
        })
        .detach();
        // Nghe mọi lần báo đổi chứ không chỉ sự kiện: chữ đổi bằng đường nào cũng phải tới chỗ lưu
        cx.observe(&editor, |this, _, cx| this.editor_changed(cx))
            .detach();
        cx.subscribe_in(
            &editor,
            window,
            |this, _, event: &EditorEvent, window, cx| match event {
                EditorEvent::OpenLink(url) => this.open_link(url, window, cx),
                EditorEvent::PasteBlock(block) => this.paste_block(block, cx),
                _ => {}
            },
        )
        .detach();
        cx.on_blur(&editor.focus_handle(cx), window, |this, window, cx| {
            this.close_slash(cx);
            if window.is_window_active() {
                (this.editor).update(cx, |editor, cx| editor.finish_composing(cx));
            }
            // Sang cửa sổ khác giữa chừng thì tiêu đề chưa chắc đã viết xong
            if window.is_window_active()
                && let Some(renamed) = this.name_from_title(cx)
            {
                renamed.detach();
            }
        })
        .detach();
        let focus = cx.focus_handle();
        cx.on_focus(&focus, window, |this, window, cx| {
            window.focus(&this.editor.focus_handle(cx), cx)
        })
        .detach();
        cx.observe_global_in::<Theme>(window, |this, _, cx| {
            let style = style::syntax(theme(cx), &this.sources);
            this.editor.update(cx, |editor, cx| {
                editor.set_markdown_style(style, cx);
                editor.set_diagnostic_style(style::wrong_words(theme(cx)), cx);
            });
        })
        .detach();
        cx.observe(&models.prefs, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.drag, |_, drag, cx| {
            if drag.read(cx).quoting() {
                cx.notify();
            }
        })
        .detach();
        cx.observe(&models.layout, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.library, |this, library, cx| {
            if this.sources.update(library.read(cx).links()) {
                let style = style::syntax(theme(cx), &this.sources);
                (this.editor).update(cx, |editor, cx| editor.set_markdown_style(style, cx));
            }
            cx.notify();
        })
        .detach();
        cx.observe(&models.ai, |this, _, cx| this.place_check(cx))
            .detach();
        cx.observe(&models.search, |this, _, cx| this.follow_search(cx))
            .detach();
        cx.subscribe(&models.search, |this, _, event, cx| {
            this.search_event(*event, cx)
        })
        .detach();
        cx.on_release(|this, cx| {
            this.insert_last(cx);
            if let Some(renamed) = this.name_from_title(cx) {
                renamed.detach();
            }
            for image in this.formulas.clear() {
                cx.drop_image(image, None);
            }
        })
        .detach();
        let mut this = Self {
            tab,
            note,
            models,
            source,
            focus,
            editor,
            formulas,
            scroll,
            load: Load::Loading,
            buffer: None,
            sent: 0,
            state: SaveState::Ok,
            lost: None,
            dirty: None,
            saving: None,
            late: false,
            reloaded: None,
            words: 0,
            naming: false,
            drafts: Vec::new(),
            compare: None,
            asking: None,
            busy: None,
            waiting: None,
            caret: 0,
            placed: false,
            slash: None,
            format: None,
            pressed: None,
            sources,
            quotes: Vec::new(),
            held: None,
            window: window.window_handle(),
            follow: false,
            seek: None,
            show_check: false,
            check: None,
            finding: None,
            found: None,
            flash: None,
            before: None,
            followed: 0,
            opening: None,
            _changes: None,
        };
        this.open(window, cx);
        this
    }

    fn formulas_drawn(&mut self, drawn: Vec<Drawn>, cx: &mut Context<Self>) {
        for image in self.formulas.finish(drawn) {
            cx.drop_image(image, None);
        }
        self.editor.update(cx, |_, cx| cx.notify());
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load = Load::Loading;
        let opened = self.source.open(self.note, cx);
        self.opening = Some(cx.spawn_in(window, async move |this, cx| {
            let result = opened.await;
            this.update_in(cx, |this, window, cx| this.opened(result, window, cx))
                .ok();
        }));
        cx.notify();
    }

    fn opened(
        &mut self,
        result: Result<OpenNote, OpenError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.opening = None;
        self.held = None;
        cx.notify();
        let open = match result {
            Ok(open) => open,
            Err(why) => {
                self.load = Load::Failed(why);
                if !std::mem::take(&mut self.quotes).is_empty() {
                    self.say_refused(cx);
                }
                return;
            }
        };
        // Chưa gõ gì thì `# ` chỉ nằm trên màn hình: file vẫn trống
        self.naming = open.text.is_empty() && open.drafts.is_empty() && self.has_new_name(cx);
        let naming = self.naming;
        self.sent = self.editor.update(cx, |editor, cx| {
            let text = if naming { NEW_TEXT } else { &*open.text };
            editor.set_text(text, cx);
            editor.set_cursor(edits::first_caret(text), cx);
            editor.generation()
        });
        self.caret = self.editor.read(cx).cursor();
        self.words = edits::count_words(&open.text);
        self.state = open.buffer.state();
        self.lost = open.buffer.lost();
        self.drafts = open.drafts;
        self.buffer = Some(open.buffer);
        self.load = Load::Ready;
        self.take_focus_back(window, cx);
        let changes = open.changes;
        self._changes = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(change) = changes.recv_async().await {
                let alive = this.update_in(cx, |this, window, cx| this.changed(change, window, cx));
                if alive.is_err() {
                    return;
                }
            }
        }));
        if self.state == SaveState::Conflict {
            self.ask_soon(window, cx);
        }
        self.follow_search(cx);
        self.insert_waiting(false, cx);
    }

    fn title(&self, cx: &App) -> SharedString {
        self.models.library.read(cx).tab_title(self.tab.kind)
    }

    fn width(&self, cx: &App) -> f32 {
        self.models.layout.read(cx).content_width(self.tab.id)
    }

    // Chữ

    fn editor_changed(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let (generation, caret) = (editor.generation(), editor.cursor());
        let typed = generation != self.sent && caret > self.caret;
        if generation != self.sent || caret != self.caret {
            self.follow_slash(typed, cx);
        }
        self.follow_format(cx);
        if generation != self.sent {
            self.sent = generation;
            self.text_changed(cx);
        }
        if caret != self.caret {
            self.caret = caret;
            self.placed = true;
            self.follow = true;
            self.report_selection(cx);
            cx.notify();
            let editor = self.editor.read(cx);
            let left = !editor.is_composing() && editor.text()[..caret].contains('\n');
            if left && let Some(renamed) = self.name_from_title(cx) {
                renamed.detach();
            }
        }
        if !self.editor.read(cx).is_composing()
            && let Some(reload) = self.waiting.take()
        {
            self.reload(&reload, cx);
            cx.notify();
        }
        if !self.quotes.is_empty() && !self.editor.read(cx).is_composing() {
            self.insert_waiting(true, cx);
        }
    }

    fn text_changed(&mut self, cx: &mut Context<Self>) {
        let Some(buffer) = &mut self.buffer else {
            return;
        };
        let text: Arc<str> = self.editor.read(cx).text().into();
        self.words = edits::count_words(&text);
        buffer.edit(text.clone());
        self.follow_check(&text, cx);
        self.reloaded = None;
        self.follow = true;
        let now = cx.background_executor().now();
        self.dirty = Some((self.dirty.map_or(now, |d| d.0), now));
        self.watch_saving(cx);
        if self.found.is_some() {
            self.find_again(cx);
        }
        self.flash = None;
        // Đã sửa thì tab xem trước thành tab giữ lại
        let (layout, tab) = (self.models.layout.clone(), self.tab.id);
        cx.defer(move |cx| layout.update(cx, |layout, cx| layout.keep(tab, cx)));
        cx.notify();
    }

    /// Theo dõi tới khi chữ vào file, để hiện "Đang lưu…" khi lâu hơn bình thường.
    fn watch_saving(&mut self, cx: &mut Context<Self>) {
        if self.saving.is_some() {
            return;
        }
        self.saving = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(metrics::SAVE_LOOK_MS))
                    .await;
                let Ok(true) = this.update(cx, |this, cx| this.look_at_saving(cx)) else {
                    return;
                };
            }
        }));
    }

    /// `false`: không còn gì để chờ.
    fn look_at_saving(&mut self, cx: &mut Context<Self>) -> bool {
        let saved = self.buffer.as_ref().is_none_or(|b| b.in_file());
        let late = match self.dirty {
            Some((first, last)) if !saved => {
                let now = cx.background_executor().now();
                let past = |from: Instant, ms| now - from > Duration::from_millis(ms);
                past(last, metrics::SAVE_LATE_IDLE_MS) || past(first, metrics::SAVE_LATE_MAX_MS)
            }
            _ => false,
        };
        if saved {
            self.dirty = None;
            self.saving = None;
        }
        if late != self.late || saved {
            self.late = late;
            cx.notify();
        }
        !saved
    }

    fn changed(&mut self, change: NoteChange, window: &mut Window, cx: &mut Context<Self>) {
        match change {
            NoteChange::State => {
                self.state = self.buffer.as_ref().map_or(self.state, |b| b.state());
                if self.state == SaveState::Conflict {
                    self.ask_soon(window, cx);
                } else {
                    self.asking = None;
                    self.take_focus_back(window, cx);
                    // App kia trả lại đúng bản cũ thì không còn gì để hỏi
                    if self.busy.is_none()
                        && matches!(&self.compare, Some(c) if c.subject == Subject::Conflict)
                    {
                        self.close_compare(window, cx);
                    }
                }
            }
            NoteChange::Saved => {
                self.look_at_saving(cx);
            }
            NoteChange::Reload(reload) => self.reload(&reload, cx),
            NoteChange::OnDisk => self.lost = self.buffer.as_ref().and_then(|b| b.lost()),
        }
        cx.notify();
    }

    /// Thay chữ bằng bản mới trên đĩa: một bước Undo, con trỏ và chỗ cuộn ở lại đúng đoạn đang xem.
    fn reload(&mut self, reload: &Reload, cx: &mut Context<Self>) {
        // Đang ghép dấu: chữ sắp chốt sẽ thành "hai bên cùng sửa" và được hỏi, không thay chữ dưới tay người gõ
        if self.editor.read(cx).is_composing() {
            self.waiting = Some(reload.clone());
            return;
        }
        let Some(buffer) = &mut self.buffer else {
            return;
        };
        if !buffer.accept(reload) {
            return;
        }
        self.sent = self.editor.update(cx, |editor, cx| {
            let (range, with) = edits::patch(editor.text(), &reload.text);
            let caret = edits::follow(editor.cursor(), &range, with.len());
            let with = with.to_owned();
            if !range.is_empty() || !with.is_empty() {
                editor.replace_range(range, &with, cx);
                editor.set_cursor(caret, cx);
            }
            editor.generation()
        });
        self.slash = None;
        self.caret = self.editor.read(cx).cursor();
        self.words = edits::count_words(&reload.text);
        let text: Arc<str> = self.editor.read(cx).text().into();
        self.follow_check(&text, cx);
        self.naming = false;
        let now = self.models.service.now();
        let ms = now.timestamp().as_millisecond();
        self.reloaded = Some(s::reloaded(&s::clock(ms, &now)).into());
        self.flash = None;
        if self.found.is_some() {
            self.find_again(cx);
        }
    }

    // Tên lấy theo tiêu đề

    fn has_new_name(&self, cx: &App) -> bool {
        let library = self.models.library.read(cx);
        let title = library.title(ItemId::Note(self.note));
        title.is_some_and(|t| {
            t.strip_prefix(s::NEW_NOTE).is_some_and(|rest| {
                let number = rest.strip_prefix(" (").and_then(|r| r.strip_suffix(')'));
                rest.is_empty() || number.is_some_and(|n| n.parse::<u32>().is_ok())
            })
        })
    }

    /// Đổi tên file theo tiêu đề, một lần duy nhất; sửa tiêu đề về sau không đổi tên file (07 mục 8.2).
    fn name_from_title(&mut self, cx: &mut App) -> Option<Task<()>> {
        if !self.naming {
            return None;
        }
        let title = edits::title_of(self.editor.read(cx).text())?;
        self.naming = false;
        // Người dùng đã tự đặt tên trong lúc đó
        if !self.has_new_name(cx) {
            return None;
        }
        let item = ItemId::Note(self.note);
        let library = self.models.library.read(cx);
        let project = library.project_id()?;
        let taken: Vec<String> = library
            .current
            .iter()
            .flat_map(|p| &p.notes)
            .filter(|n| n.id != self.note)
            .map(|n| n.title.to_lowercase())
            .collect();
        let free = |name: &String| !taken.contains(&name.to_lowercase());
        let numbered = (2..).map(|n| format!("{title} ({n})"));
        let name = std::iter::once(title.clone()).chain(numbered).find(free)?;
        let service = self.models.service.clone();
        let library = self.models.library.clone();
        Some(cx.spawn(async move |cx| {
            // Gõ đúng lúc đang đổi thì file chưa đổi tên được. Hết lượt thì ghi chú vẫn nguyên dưới tên tạm
            for _ in 0..NAME_TRIES {
                let renamed = cx.update(|cx| service.rename_item(project, item, name.clone(), cx));
                if renamed.await.is_ok() {
                    library.update(cx, |library, cx| {
                        library.set_title(item, &name);
                        cx.notify();
                    });
                    return;
                }
                let wait = Duration::from_millis(metrics::NAME_RETRY_MS);
                cx.background_executor().timer(wait).await;
            }
        }))
    }

    // Định dạng

    fn insert_link(&mut self, _: &NoteLink, _: &mut Window, cx: &mut Context<Self>) {
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        let editor = self.editor.read(cx);
        let mut range = editor.selection();
        if !range.is_empty() {
            match marks::for_link(editor.text(), &range) {
                Some(marks::LinkSpot::Words(words)) => range = words,
                Some(marks::LinkSpot::Address(at)) if !editor.is_composing() => {
                    return (self.editor).update(cx, |editor, cx| editor.set_cursor(at, cx));
                }
                _ => return,
            }
        }
        self.wrap(
            range,
            |chosen| edits::wrap_link(chosen, copied.as_deref()),
            cx,
        );
    }

    fn wrap(
        &mut self,
        range: Range<usize>,
        wrap: impl FnOnce(&str) -> (String, usize),
        cx: &mut Context<Self>,
    ) {
        self.editor.update(cx, |editor, cx| {
            if editor.is_composing() {
                return;
            }
            let (text, at) = wrap(&editor.text()[range.clone()]);
            let start = range.start;
            editor.replace_range(range, &text, cx);
            editor.set_cursor(start + at, cx);
        });
    }

    /// Đưa con trỏ vào vùng nhìn. Gọi sau khi khung hình có chữ mới đã vẽ xong.
    fn show_caret(&mut self, cx: &mut Context<Self>) {
        let Some(caret) = self.editor.read(cx).caret_screen_bounds() else {
            return;
        };
        let view = self.scroll.bounds();
        let pad = px(metrics::NOTE_CARET_PAD).min(view.size.height / 3.0);
        let by = if caret.top() < view.top() + pad {
            view.top() + pad - caret.top()
        } else if caret.bottom() > view.bottom() - pad {
            view.bottom() - pad - caret.bottom()
        } else {
            return;
        };
        // Dòng có công thức cao lẻ pixel: cuộn từng phần nhỏ hơn một pixel thì tốn thêm khung hình mà mắt không thấy
        if by.abs() < px(1.) {
            return;
        }
        self.scroll_by(by, cx);
    }

    fn scroll_by(&mut self, by: Pixels, cx: &mut Context<Self>) {
        let at = self.scroll.offset();
        let y = (at.y + by).min(px(0.)).max(-self.scroll.max_offset().y);
        if y != at.y {
            self.scroll.set_offset(point(at.x, y));
            cx.notify();
        }
    }

    /// Nút vừa bấm sắp biến mất: trả bàn phím về trình soạn, trừ khi người dùng đang ở chỗ khác hay đang gõ lý do
    /// trong khối kiểm tra.
    fn take_focus_back(&self, window: &mut Window, cx: &mut Context<Self>) {
        let models = &self.models;
        let here = models.layout.read(cx).workspace.active_tab().map(|t| t.id) == Some(self.tab.id);
        let mine = self.focus.contains_focused(window, cx) || models.root.is_focused(window);
        if here && mine && !self.types_reason(window, cx) {
            window.focus(&self.editor.focus_handle(cx), cx);
        }
    }

    // Lỗi ghi

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.source.retry();
        cx.notify();
    }

    fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let library = self.models.library.read(cx);
        let folder = library
            .note(self.note)
            .and_then(|n| n.path.parent().map(ToOwned::to_owned))
            .unwrap_or_default();
        let name = format!("{}.md", self.title(cx));
        let picked = cx.prompt_for_new_path(&folder, Some(&name));
        self.busy = Some(cx.spawn_in(window, async move |this, cx| {
            let path = picked.await.ok().and_then(|r| r.ok()).flatten();
            let saved = match path {
                Some(path) => this
                    .update(cx, |this, cx| {
                        this.buffer.as_ref().map(|b| b.save_as(path, cx))
                    })
                    .ok()
                    .flatten(),
                None => None,
            };
            let result = match saved {
                Some(saved) => saved.await,
                None => Ok(()),
            };
            this.update_in(cx, |this, window, cx| {
                this.busy = None;
                this.said(result, window, cx);
            })
            .ok();
        }));
    }

    fn said<T>(
        &mut self,
        result: anyhow::Result<T>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<T> {
        cx.notify();
        result
            .map_err(|e| {
                let why = s::failed(&e.to_string());
                self.models.dispatch(ShowError(why), window, cx);
            })
            .ok()
    }
}

const NAME_TRIES: usize = 3;

/// Ghi chú vừa tạo: con trỏ đứng sẵn ở tiêu đề.
const NEW_TEXT: &str = "# ";
