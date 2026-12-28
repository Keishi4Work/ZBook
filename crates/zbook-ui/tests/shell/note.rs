//! `NoteView` với đường lưu giả: gõ, tự lưu, nạp lại, xung đột, lỗi ghi, thoát app.

use crate::harness::{DISTRIBUTIONS, EXPECTATION, Zbook};
use gpui::{
    App, ClipboardItem, EntityInputHandler, SharedString, Task, TestAppContext, WeakEntity, Window,
};
use gpui_kit::test::{ClickOptions, TestQueryExt, TestWindowExt};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use zbook_core::NoteId;
use zbook_core::query::Query;
use zbook_core::workspace::{Tab, TabKind};
use zbook_ui::actions;
use zbook_ui::ai::AiService;
use zbook_ui::fake::MemoryLibrary;
use zbook_ui::listen::ListenService;
use zbook_ui::model::Models;
use zbook_ui::model::library::Group;
use zbook_ui::model::search::HitPos;
use zbook_ui::strings as s;
use zbook_ui::views::note::{
    Choice, Draft, DraftChoice, NoteBuffer, NoteChange, NoteContent, NoteSource, NoteView,
    OpenError, OpenNote, Reload, SaveState,
};
use zbook_ui::views::placeholder::{ContentProvider, Placeholders, QuoteAt, TabContent};
use zbook_ui::views::shell::Options;
use zorite_editor::EditorState;

/// AI và trình nghe: bản chạy với dữ liệu mẫu có thể không có.
type Helpers = (Option<Rc<dyn AiService>>, Option<Rc<dyn ListenService>>);

/// Một file duy nhất cho mọi ghi chú, ghi lại mọi việc giao diện nhờ làm.
#[derive(Default)]
pub struct Disk {
    pub file: String,
    drafts: Vec<Draft>,
    /// Lần mở tới hỏng.
    error: Option<OpenError>,
    edits: Vec<String>,
    /// Chữ mới chưa vào file.
    slow: bool,
    /// Vì sao cả nháp cũng không ghi được.
    lost: Option<SharedString>,
    state: SaveState,
    /// Người dùng đã gõ thêm sau khi file được đọc.
    refuse: bool,
    pub other: String,
    /// Mở file mất chừng này.
    pub open_ms: u64,
    /// Đọc bản kia mất chừng này, như trên ổ mạng.
    other_ms: u64,
    chosen: Vec<Choice>,
    settled: Vec<DraftChoice>,
    saved_as: Vec<PathBuf>,
    /// Lý do mọi lệnh hỏng.
    broken: Option<&'static str>,
    retries: usize,
    opened: usize,
    /// Ghi chú chưa nằm ở đâu lúc thoát.
    nowhere: Vec<NoteId>,
    tell: Option<flume::Sender<NoteChange>>,
}

#[derive(Clone, Default)]
pub struct Fake(Arc<Mutex<Disk>>);

impl Fake {
    pub fn disk(&self) -> MutexGuard<'_, Disk> {
        self.0.lock().unwrap()
    }

    fn done(&self) -> Task<anyhow::Result<()>> {
        Task::ready(match self.disk().broken {
            Some(why) => Err(anyhow::anyhow!(why)),
            None => Ok(()),
        })
    }

    fn tell(&self, change: NoteChange) {
        let disk = self.disk();
        disk.tell.as_ref().unwrap().send(change).unwrap();
    }

    pub fn turn(&self, state: SaveState) {
        self.disk().state = state;
        self.tell(NoteChange::State);
    }

    pub fn reload(&self, text: &str) {
        self.tell(NoteChange::Reload(Reload {
            text: text.into(),
            key: Arc::new(()),
        }));
    }
}

impl NoteSource for Fake {
    fn open(&self, _: NoteId, cx: &App) -> Task<Result<OpenNote, OpenError>> {
        let mut disk = self.disk();
        disk.opened += 1;
        if let Some(error) = disk.error.take() {
            return Task::ready(Err(error));
        }
        let (tell, changes) = flume::unbounded();
        disk.tell = Some(tell);
        let open = OpenNote {
            text: disk.file.as_str().into(),
            drafts: disk.drafts.clone(),
            buffer: Box::new(self.clone()),
            changes,
        };
        if disk.open_ms == 0 {
            return Task::ready(Ok(open));
        }
        let read = (cx.background_executor()).timer(Duration::from_millis(disk.open_ms));
        cx.foreground_executor().spawn(async move {
            read.await;
            Ok(open)
        })
    }

    fn retry(&self) {
        self.disk().retries += 1;
    }

    fn settle(&self, _: &App) -> Task<Vec<NoteId>> {
        Task::ready(self.disk().nowhere.clone())
    }
}

impl NoteBuffer for Fake {
    fn edit(&mut self, text: Arc<str>) {
        self.disk().edits.push(text.to_string());
    }

    fn accept(&mut self, _: &Reload) -> bool {
        !self.disk().refuse
    }

    fn state(&self) -> SaveState {
        self.disk().state
    }

    fn lost(&self) -> Option<SharedString> {
        self.disk().lost.clone()
    }

    fn in_file(&self) -> bool {
        !self.disk().slow
    }

    fn other(&self, cx: &App) -> Task<anyhow::Result<Arc<str>>> {
        let ms = self.disk().other_ms;
        let other: Arc<str> = self.disk().other.as_str().into();
        if ms == 0 {
            return Task::ready(Ok(other));
        }
        let timer = cx.background_executor().timer(Duration::from_millis(ms));
        cx.background_executor().spawn(async move {
            timer.await;
            Ok(other)
        })
    }

    fn choose(&self, choice: Choice, _: &App) -> Task<anyhow::Result<()>> {
        self.disk().chosen.push(choice);
        self.done()
    }

    fn settle_draft(&self, _: &Draft, choice: DraftChoice, _: &App) -> Task<anyhow::Result<()>> {
        self.disk().settled.push(choice);
        self.done()
    }

    fn save_as(&self, path: PathBuf, _: &App) -> Task<anyhow::Result<()>> {
        self.disk().saved_as.push(path);
        self.done()
    }
}

/// Giữ lại view vừa mở để test đọc trình soạn.
struct Watched {
    content: NoteContent,
    seen: Rc<RefCell<Vec<WeakEntity<NoteView>>>>,
}

impl ContentProvider for Watched {
    fn open(&self, tab: Tab, models: &Models, window: &mut Window, cx: &mut App) -> TabContent {
        let content = self.content.open(tab, models, window, cx);
        if let Ok(view) = content.body.clone().downcast::<NoteView>() {
            self.seen.borrow_mut().push(view.downgrade());
        }
        content
    }

    fn quote(
        &self,
        note: NoteId,
        block: &str,
        at: QuoteAt,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.content.quote(note, block, at, window, cx)
    }

    fn settle(&self, cx: &mut App) -> Task<Vec<NoteId>> {
        self.content.settle(cx)
    }
}

pub struct Writing {
    pub app: Zbook,
    pub fake: Fake,
    seen: Rc<RefCell<Vec<WeakEntity<NoteView>>>>,
}

impl Writing {
    /// Mở "Kỳ vọng có điều kiện" với nội dung cho trước, con trỏ trong ghi chú.
    pub fn on(text: &str, cx: &mut TestAppContext) -> Self {
        let fake = Fake::default();
        fake.disk().file = text.to_owned();
        Self::with(fake, cx)
    }

    fn with(fake: Fake, cx: &mut TestAppContext) -> Self {
        let this = Self::empty(fake, cx);
        this.app.act(actions::ContinueReading, cx);
        this.app.act(actions::FocusRightPane, cx);
        this
    }

    fn empty(fake: Fake, cx: &mut TestAppContext) -> Self {
        Self::beside(Rc::new(Placeholders), fake, cx)
    }

    /// `next` dựng các tab không phải ghi chú.
    pub fn beside(next: Rc<dyn ContentProvider>, fake: Fake, cx: &mut TestAppContext) -> Self {
        Self::with_ai(next, fake, (None, None), cx)
    }

    pub fn with_ai(
        next: Rc<dyn ContentProvider>,
        fake: Fake,
        (ai, listen): Helpers,
        cx: &mut TestAppContext,
    ) -> Self {
        let seen = Rc::default();
        let content = NoteContent::new(Rc::new(fake.clone()), next);
        let options = Options {
            content: Rc::new(Watched {
                content,
                seen: Rc::clone(&seen),
            }),
            ai,
            listen,
            ..Options::default()
        };
        let app = Zbook::with_options(MemoryLibrary::sample(), options, (1440.0, 900.0), cx);
        Self { app, fake, seen }
    }

    pub fn editor<T>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&mut EditorState, &mut Window, &mut gpui::Context<EditorState>) -> T,
    ) -> T {
        let view = self.seen.borrow().last().and_then(WeakEntity::upgrade);
        let view = view.expect("đã mở ghi chú");
        self.app.on(cx, |window, cx| {
            let editor = view.read(cx).editor.clone();
            editor.update(cx, |editor, cx| f(editor, window, cx))
        })
    }

    pub fn text(&self, cx: &mut TestAppContext) -> String {
        self.editor(cx, |e, _, _| e.text().to_owned())
    }

    pub fn caret(&self, cx: &mut TestAppContext) -> usize {
        self.editor(cx, |e, _, _| e.cursor())
    }

    /// Gõ 200 chữ ở chỗ con trỏ: 95% số lần phải dựng xong khung hình trong 16 ms.
    pub fn time_typing(&self, cx: &mut TestAppContext) {
        let mut took: Vec<_> = (0..200)
            .map(|_| {
                let start = Instant::now();
                self.editor(cx, |e, window, cx| {
                    e.replace_text_in_range(None, "a", window, cx)
                });
                start.elapsed()
            })
            .collect();
        took.sort();
        let (half, most) = (took[100], took[190]);
        eprintln!("p50 {half:?}, p95 {most:?}");
        assert!(most < Duration::from_millis(16), "p95 {most:?}");
    }

    pub fn put_caret(&self, at: usize, cx: &mut TestAppContext) {
        self.editor(cx, |e, _, cx| e.set_cursor(at, cx));
        self.app.settle(cx);
    }

    pub fn last_edit(&self) -> Option<String> {
        self.fake.disk().edits.last().cloned()
    }

    /// Bộ gõ đang ghép: chữ có gạch chân, thay cho lần ghép trước.
    pub fn compose(&self, text: &str, cx: &mut TestAppContext) {
        self.editor(cx, |e, window, cx| {
            let end = text.encode_utf16().count();
            e.replace_and_mark_text_in_range(None, text, Some(end..end), window, cx);
        });
        self.app.settle(cx);
    }

    pub fn commit(&self, text: &str, cx: &mut TestAppContext) {
        self.editor(cx, |e, window, cx| {
            e.replace_text_in_range(None, text, window, cx);
        });
        self.app.settle(cx);
    }

    fn status(&self, cx: &mut TestAppContext) -> String {
        self.app.on(cx, |window, _| {
            let label = |l: &&str| window.try_find_by_label(l).is_some();
            let known = [
                s::SAVED,
                s::SAVING,
                s::SAVE_FAILED,
                s::SAVE_PAUSED,
                s::NOTE_EMPTY,
            ];
            known
                .iter()
                .find(|l| label(l))
                .unwrap_or(&"khác")
                .to_string()
        })
    }

    pub fn shows(&self, id: impl Into<gpui::ElementId>, cx: &mut TestAppContext) -> bool {
        self.app.on(cx, |window, _| window.try_find(id).is_some())
    }

    pub fn press_button(&self, id: impl Into<gpui::ElementId>, cx: &mut TestAppContext) {
        let at = self
            .app
            .on(cx, |window, _| window.find(id).bounds().center());
        self.app.click(at, ClickOptions::default(), cx);
    }

    pub fn wait(&self, ms: u64, cx: &mut TestAppContext) {
        for _ in 0..ms.div_ceil(100) {
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
        }
        self.app.settle(cx);
    }
}

fn draft(text: &str) -> Draft {
    Draft {
        text: text.into(),
        at_ms: zbook_ui::fake::NOW_MS - 60_000,
        key: Arc::new(()),
    }
}

#[gpui::test]
fn opens_the_file_as_it_is(cx: &mut TestAppContext) {
    let text = "# Kỳ vọng\n\n$$x^2$$ [[trang]] #thẻ khóa:: giá trị  \n\n\n* sao\n";
    let w = Writing::on(text, cx);
    assert_eq!(w.text(cx), text);
    assert_eq!(w.fake.disk().edits.len(), 0, "chỉ mở thì không được ghi gì");
    assert_eq!(w.status(cx), s::SAVED);
    // Con trỏ đứng sau dấu `#`, nên tiêu đề không bị đẩy đi
    assert_eq!(w.caret(cx), 2);
}

#[gpui::test]
fn text_being_composed_is_saved_too(cx: &mut TestAppContext) {
    let w = Writing::on("ghi ", cx);
    w.put_caret(4, cx);
    // Kiểu fcitx5: chữ có gạch chân đổi dần, rồi mới chốt
    for (typing, whole) in [
        ("t", "ghi t"),
        ("tie", "ghi tie"),
        ("tiê", "ghi tiê"),
        ("tiến", "ghi tiến"),
        ("tiếng", "ghi tiếng"),
    ] {
        w.compose(typing, cx);
        assert_eq!(w.last_edit().as_deref(), Some(whole));
    }
    w.commit("tiếng ", cx);
    assert_eq!(w.last_edit().as_deref(), Some("ghi tiếng "));
    assert_eq!(w.text(cx), "ghi tiếng ");
    // Đang ghép mà đóng tab: chữ vẫn đã tới chỗ lưu
    w.compose("việ", cx);
    w.app.press("ctrl-w", cx);
    assert_eq!(w.last_edit().as_deref(), Some("ghi tiếng việ"));
}

/// Về trang chủ là bỏ mọi tab, nên chữ vừa gõ và chữ đang ghép phải tới chỗ lưu trước đó.
#[gpui::test]
fn going_home_keeps_what_was_typed(cx: &mut TestAppContext) {
    let w = Writing::on("ghi ", cx);
    w.put_caret(4, cx);
    w.app.typed("chép ", cx);
    w.compose("việ", cx);
    w.app.act(actions::OpenLibrary, cx);
    assert_eq!(w.last_edit().as_deref(), Some("ghi chép việ"));
}

#[gpui::test]
fn backspace_then_insert_typing_works(cx: &mut TestAppContext) {
    let w = Writing::on("", cx);
    // Kiểu Unikey trên Windows: gửi Backspace rồi chèn lại đoạn có dấu
    for (erase, insert) in [
        (0, "t"),
        (0, "i"),
        (0, "e"),
        (1, "ê"),
        (0, "n"),
        (0, "g"),
        (3, "ếng"),
        (0, " "),
        (0, "v"),
        (0, "i"),
        (0, "e"),
        (1, "ê"),
        (0, "t"),
        (2, "ệt"),
    ] {
        for _ in 0..erase {
            w.app.on(cx, |window, cx| window.press("backspace", cx));
        }
        w.app.typed(insert, cx);
    }
    assert_eq!(w.text(cx), "tiếng việt");
    assert_eq!(w.last_edit().as_deref(), Some("tiếng việt"));
}

#[gpui::test]
fn typing_keeps_the_tab(cx: &mut TestAppContext) {
    let w = Writing::on("", cx);
    let at = w.app.row(DISTRIBUTIONS, cx);
    w.app.click(at, ClickOptions::default(), cx);
    let previewed = |cx: &mut TestAppContext| {
        let panes = w.app.panes(cx).join(" ");
        assert!(panes.contains("Các phân phối hay gặp"), "{panes}");
        panes.contains("~Các phân phối hay gặp")
    };
    assert!(previewed(cx));
    w.editor(cx, |e, window, cx| e.focus(window, cx));
    w.app.typed("a", cx);
    assert_eq!(w.last_edit().as_deref(), Some("a"));
    assert!(!previewed(cx));
}

#[gpui::test]
fn a_new_note_takes_its_name_from_the_title_once(cx: &mut TestAppContext) {
    let w = Writing::empty(Fake::default(), cx);
    w.app.act(actions::NewNote, cx);
    assert_eq!(w.text(cx), "# ");
    assert_eq!(w.status(cx), s::NOTE_EMPTY);
    assert_eq!(
        w.fake.disk().edits.len(),
        0,
        "chưa gõ gì thì file vẫn trống"
    );
    w.app.typed("Luật số lớn", cx);
    let notes = |cx: &mut TestAppContext| w.app.rows(Group::Note, cx);
    assert!(notes(cx).contains(&s::NEW_NOTE.to_owned()));
    w.app.press("enter", cx);
    assert!(
        notes(cx).contains(&"Luật số lớn".to_owned()),
        "{:?}",
        notes(cx)
    );
    assert_eq!(w.last_edit().as_deref(), Some("# Luật số lớn\n"));
    // Sửa tiêu đề về sau không đổi tên file
    w.app.press("up end", cx);
    w.app.typed(" yếu", cx);
    w.app.press("down", cx);
    assert!(notes(cx).contains(&"Luật số lớn".to_owned()));
}

#[gpui::test]
fn a_new_note_never_takes_a_name_in_use(cx: &mut TestAppContext) {
    let w = Writing::empty(Fake::default(), cx);
    let taken = w.app.rows(Group::Note, cx)[0].clone();
    w.app.act(actions::NewNote, cx);
    w.app.typed(&taken, cx);
    // Đóng tab khi con trỏ còn ở tiêu đề cũng là rời tiêu đề
    w.app.press("ctrl-w", cx);
    let notes = w.app.rows(Group::Note, cx);
    assert!(notes.contains(&format!("{taken} (2)")), "{notes:?}");
}

#[gpui::test]
fn a_reload_keeps_the_caret_and_is_one_undo(cx: &mut TestAppContext) {
    let w = Writing::on("một\n\nhai\n\nba", cx);
    w.put_caret("một\n\nha".len(), cx);
    w.fake.reload("một và thêm\n\nhai\n\nba");
    w.app.settle(cx);
    assert_eq!(w.text(cx), "một và thêm\n\nhai\n\nba");
    assert_eq!(w.caret(cx), "một và thêm\n\nha".len());
    assert_eq!(w.fake.disk().edits.len(), 0, "nạp lại không phải là sửa");
    let said = s::reloaded("");
    let shown = |w: &Writing, cx: &mut TestAppContext| {
        w.app.on(cx, |window, _| {
            let at = (0..24 * 60).map(|m| format!("{said}{:02}:{:02}", m / 60, m % 60));
            at.into_iter()
                .any(|l| window.try_find_by_label(&l).is_some())
        })
    };
    assert!(shown(&w, cx));
    w.app.press("ctrl-z", cx);
    assert_eq!(w.text(cx), "một\n\nhai\n\nba");
    assert_eq!(w.last_edit().as_deref(), Some("một\n\nhai\n\nba"));
    assert!(!shown(&w, cx), "đã sửa tiếp thì thôi báo");
}

#[gpui::test]
fn a_reload_never_replaces_what_is_being_typed(cx: &mut TestAppContext) {
    let w = Writing::on("chữ ", cx);
    w.put_caret("chữ ".len(), cx);
    w.compose("đa", cx);
    w.fake.reload("bản khác");
    w.app.settle(cx);
    assert_eq!(w.text(cx), "chữ đa");
    w.fake.disk().refuse = true;
    w.commit("đang", cx);
    assert_eq!(w.text(cx), "chữ đang");
    w.fake.reload("bản khác");
    w.app.settle(cx);
    assert_eq!(w.text(cx), "chữ đang");
}

#[gpui::test]
fn a_conflict_asks_after_a_pause(cx: &mut TestAppContext) {
    let w = Writing::on("# A\n\nmột", cx);
    w.app.press("ctrl-end", cx);
    w.fake.disk().slow = true;
    w.fake.disk().other = "# A\n\nmột của họ".into();
    w.app.on(cx, |window, cx| window.input(" của tôi", cx));
    w.fake.turn(SaveState::Conflict);
    cx.run_until_parked();
    assert_eq!(w.status(cx), s::SAVE_PAUSED);
    assert!(!w.shows("note-compare", cx), "đang gõ thì chưa hỏi");
    w.wait(2000, cx);
    assert!(w.shows("note-compare", cx));
    w.press_button("keep-both", cx);
    assert_eq!(w.fake.disk().chosen, [Choice::KeepBoth]);
    assert!(!w.shows("note-compare", cx));
    assert_eq!(w.text(cx), "# A\n\nmột của tôi");
    // Gõ tiếp được ngay
    w.app.typed("!", cx);
    assert_eq!(w.last_edit().as_deref(), Some("# A\n\nmột của tôi!"));
}

#[gpui::test]
fn choosing_a_version_that_changed_asks_again(cx: &mut TestAppContext) {
    let fake = Fake::default();
    {
        let mut disk = fake.disk();
        disk.file = "của tôi".into();
        disk.other = "của họ".into();
        disk.state = SaveState::Conflict;
    }
    let w = Writing::with(fake, cx);
    w.wait(300, cx);
    assert!(
        w.shows("note-compare", cx),
        "mở lại ghi chú còn xung đột thì hỏi ngay"
    );
    w.fake.disk().other = "của họ, bản hai".into();
    w.press_button("use-theirs", cx);
    assert_eq!(w.fake.disk().chosen, []);
    assert!(w.app.toast(cx).is_some());
    w.press_button("use-theirs", cx);
    assert_eq!(w.fake.disk().chosen, [Choice::KeepOther]);

    // App kia trả lại bản cũ thì thôi hỏi
    w.fake.turn(SaveState::Conflict);
    w.wait(300, cx);
    assert!(w.shows("note-compare", cx));
    w.fake.turn(SaveState::Ok);
    w.app.settle(cx);
    assert!(!w.shows("note-compare", cx));
}

#[gpui::test]
fn a_failed_choice_keeps_asking(cx: &mut TestAppContext) {
    let fake = Fake::default();
    fake.disk().state = SaveState::Conflict;
    fake.disk().broken = Some("ổ đĩa đầy");
    let w = Writing::with(fake, cx);
    w.wait(300, cx);
    w.press_button("use-ours", cx);
    assert_eq!(w.fake.disk().chosen, [Choice::KeepMine]);
    let (said, _) = w.app.toast(cx).expect("phải báo lỗi");
    assert!(said.contains("ổ đĩa đầy"), "{said}");
    assert!(w.shows("note-compare", cx));
}

#[gpui::test]
fn a_write_error_stays_in_view_and_typing_goes_on(cx: &mut TestAppContext) {
    let w = Writing::on("chữ", cx);
    w.fake.turn(SaveState::Blocked);
    w.app.settle(cx);
    assert_eq!(w.status(cx), s::SAVE_FAILED);
    w.press_button("retry", cx);
    assert_eq!(w.fake.disk().retries, 1);
    w.app.act(actions::FocusRightPane, cx);
    w.app.typed("a", cx);
    assert_eq!(w.last_edit().as_deref(), Some("achữ"));
    w.fake.turn(SaveState::Ok);
    w.app.settle(cx);
    assert!(!w.shows("note-banner", cx));
    assert_eq!(w.status(cx), s::SAVED);
    // Cả nháp cũng không ghi được
    w.fake.disk().lost = Some("ổ đầy".into());
    w.fake.tell(NoteChange::OnDisk);
    w.app.settle(cx);
    assert!(w.shows("note-banner", cx));
    assert_eq!(w.status(cx), s::SAVE_FAILED);
}

#[gpui::test]
fn a_lost_file_can_be_made_again_or_saved_elsewhere(cx: &mut TestAppContext) {
    let w = Writing::on("chữ", cx);
    w.fake.turn(SaveState::Missing);
    w.app.settle(cx);
    assert_eq!(w.status(cx), s::SAVE_PAUSED);
    w.press_button("save-as", cx);
    cx.simulate_new_path_selection(|_| Some(PathBuf::from("/khac/ban.md")));
    w.app.settle(cx);
    assert_eq!(w.fake.disk().saved_as, [PathBuf::from("/khac/ban.md")]);
    w.press_button("recreate", cx);
    assert_eq!(w.fake.disk().chosen, [Choice::KeepMine]);
}

#[gpui::test]
fn an_old_draft_is_offered(cx: &mut TestAppContext) {
    let fake = Fake::default();
    {
        let mut disk = fake.disk();
        disk.file = "trong file".into();
        disk.drafts = vec![draft("chưa lưu"), draft("cũ hơn")];
    }
    let w = Writing::with(fake, cx);
    w.press_button("draft-view", cx);
    assert!(w.shows("note-compare", cx));
    w.press_button("back", cx);
    assert!(w.shows("note-banner", cx), "chỉ xem thì chưa quyết định gì");
    w.press_button("draft-restore", cx);
    assert!(w.shows("note-banner", cx), "còn một bản nữa");
    w.press_button("draft-discard", cx);
    assert!(!w.shows("note-banner", cx));
    let settled = w.fake.disk().settled.clone();
    assert_eq!(settled, [DraftChoice::Restore, DraftChoice::Discard]);
}

#[gpui::test]
fn a_slow_save_is_shown(cx: &mut TestAppContext) {
    let w = Writing::on("", cx);
    w.fake.disk().slow = true;
    w.app.on(cx, |window, cx| window.input("a", cx));
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert_eq!(
        w.status(cx),
        s::SAVED,
        "nhịp lưu thường thì không nhấp nháy"
    );
    w.wait(1000, cx);
    assert_eq!(w.status(cx), s::SAVING);
    w.fake.disk().slow = false;
    w.fake.tell(NoteChange::Saved);
    w.app.settle(cx);
    assert_eq!(w.status(cx), s::SAVED);
}

#[gpui::test]
fn a_note_that_fails_to_open_can_be_tried_again(cx: &mut TestAppContext) {
    let fake = Fake::default();
    fake.disk().file = "chữ".into();
    fake.disk().error = Some(OpenError::NotText);
    let w = Writing::with(fake, cx);
    w.app.typed("a", cx);
    assert_eq!(w.fake.disk().edits.len(), 0);
    w.press_button("retry", cx);
    assert_eq!(w.text(cx), "chữ");
}

#[gpui::test]
fn a_note_reopened_at_once_keeps_its_editor(cx: &mut TestAppContext) {
    let w = Writing::on("chữ", cx);
    let at = w.app.row(EXPECTATION, cx);
    // Tab vừa đóng còn sống tới hết chuyển động; kho không cho hai trình soạn cùng một file
    w.app.on(cx, |window, cx| window.press("ctrl-w", cx));
    w.app.click(at, ClickOptions::default(), cx);
    let seen = w.seen.borrow();
    assert_eq!(seen.len(), 2);
    assert!(seen[0] == seen[1]);
    assert_eq!(w.fake.disk().opened, 1);
}

#[gpui::test]
fn quitting_waits_for_the_text(cx: &mut TestAppContext) {
    let w = Writing::on("chữ", cx);
    w.fake.disk().nowhere = vec![NoteId(1)];
    w.app.act(actions::Quit, cx);
    assert!(w.shows("dialog", cx), "chữ chưa nằm ở đâu thì phải hỏi");
    w.press_button("stay", cx);
    assert!(!w.shows("dialog", cx));
}

#[gpui::test]
fn links_and_formulas_wrap_the_selection(cx: &mut TestAppContext) {
    let w = Writing::on("bảng tra", cx);
    w.app.press("shift-end ctrl-k", cx);
    assert_eq!(w.text(cx), "[bảng tra]()");
    w.app.typed("https://a.vn", cx);
    assert_eq!(w.text(cx), "[bảng tra](https://a.vn)");
    w.app.press("ctrl-end enter ctrl-m", cx);
    w.app.typed("x^2", cx);
    assert_eq!(w.text(cx), "[bảng tra](https://a.vn)\n$x^2$");
}

/// Chiều cao dòng và lề trái của chỗ bắt đầu `words`.
fn line_of(w: &Writing, words: &str, cx: &mut TestAppContext) -> (f32, f32) {
    let at = w.text(cx).find(words).unwrap();
    let row = w.editor(cx, |e, _, _| e.bounds_for_offset(at)).unwrap();
    let left = w
        .editor(cx, |e, _, _| e.bounds_for_offset(0))
        .unwrap()
        .left();
    (row.size.height.into(), (row.left() - left).into())
}

#[gpui::test]
fn chips_and_ai_words_have_their_own_size(cx: &mut TestAppContext) {
    let link = "[Giáo trình, tr. 4](zbook://doc/0000000000000001?p=4&s=0&e=9&r=1)";
    let text = format!(
        "Đầu\n\n> trích\n> {link}\n\nxem {link} nhé\n\n> [!ai] Từ AI\n> lời AI\n> {link}\n\ncuối"
    );
    let w = Writing::on(&text, cx);
    let body = line_of(&w, "cuối", cx).0;
    let share = |words: &str, cx: &mut TestAppContext| line_of(&w, words, cx).0 / body;
    assert_eq!(share("trích", cx), 1.0);
    // Dòng chỉ có chip dùng cỡ chữ nhãn, chip trong câu thì theo cỡ của câu
    assert_eq!(share("Giáo trình", cx), 0.75);
    assert_eq!(share("xem", cx), 1.0);
    assert_eq!(share("Từ AI", cx), 0.75);
    assert_eq!(share("lời AI", cx), 0.875);
    assert!(
        line_of(&w, "Từ AI", cx).1 > line_of(&w, "lời AI", cx).1,
        "chừa chỗ cho icon"
    );
}

#[gpui::test]
fn only_a_whole_ai_block_is_pasted_as_a_block(cx: &mut TestAppContext) {
    let paste = |text: &str, at: usize, cx: &mut TestAppContext| {
        let w = Writing::on("một hai\n\nba", cx);
        w.put_caret(at, cx);
        cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
        w.app.press("ctrl-v", cx);
        w.text(cx)
    };
    let block = "> [!ai] Từ AI\n> lời AI";
    let after = format!("một hai\n\n{block}\n\n\n\nba");
    assert_eq!(paste(block, 5, cx), after);
    assert_eq!(
        paste(&format!("{}\r\n", block.replace('\n', "\r\n")), 3, cx),
        after
    );
    assert_eq!(paste("> trích", 5, cx), "một> trích hai\n\nba");
    assert_eq!(paste("x\n> [!ai] y", 0, cx), "x\n> [!ai] ymột hai\n\nba");
}

#[gpui::test]
fn a_search_hit_scrolls_into_view_and_back(cx: &mut TestAppContext) {
    let mut text = "dòng\n\n".repeat(200);
    text.push_str("định lý ");
    let at = text.chars().count() as u32;
    text.push_str("giới hạn trung tâm\n\n");
    text.push_str(&"dòng\n\n".repeat(50));
    let w = Writing::on(&text, cx);
    let top = |w: &Writing, cx: &mut TestAppContext| {
        let byte = w.text(cx).find("định lý").unwrap();
        let pane = w.app.pane(1, cx);
        let top = w.editor(cx, |e, _, _| e.offset_screen_top(byte)).unwrap();
        (pane.top() <= top && top <= pane.bottom(), top)
    };
    assert!(!top(&w, cx).0);
    let tab = w.app.on(cx, |_, cx| {
        let layout = w.app.shell.read(cx).models.layout.read(cx);
        let tabs = layout.panes().iter().flat_map(|p| &p.tabs);
        let mut notes = tabs.filter(|t| matches!(t.kind, TabKind::Note(_)));
        notes.next().unwrap().id
    });
    let before = top(&w, cx).1;
    let models = w.app.on(cx, |_, cx| w.app.shell.read(cx).models.clone());
    let place = HitPos { page: None, at };
    models.search.update(cx, |search, cx| {
        search.reveal(tab, Query::parse("gioi han"), place, true, cx)
    });
    w.app.settle(cx);
    assert!(top(&w, cx).0, "chỗ khớp phải nằm trong tầm nhìn");
    models
        .search
        .update(cx, |search, cx| search.restore(tab, cx));
    w.app.settle(cx);
    assert_eq!(top(&w, cx).1, before, "bỏ xem trước thì về chỗ cũ");
}

#[gpui::test]
fn typing_at_the_end_keeps_the_caret_in_view(cx: &mut TestAppContext) {
    let w = Writing::on(&"dòng\n".repeat(300), cx);
    w.app.press("ctrl-end", cx);
    let inside = |w: &Writing, cx: &mut TestAppContext| {
        let pane = w.app.pane(1, cx);
        let caret = w.editor(cx, |e, _, _| e.caret_screen_bounds()).unwrap();
        pane.top() <= caret.top() && caret.bottom() <= pane.bottom()
    };
    assert!(inside(&w, cx));
    w.app.press("enter enter enter", cx);
    w.app.typed("cuối", cx);
    assert!(inside(&w, cx));
    w.app.press("ctrl-home", cx);
    assert!(inside(&w, cx));
}

/// Ghi chú khoảng 5.000 dòng, có đủ kiểu khối.
/// 5.000 dòng, mọi mục có công thức riêng để không cái nào dùng lại hình của cái khác.
pub fn long_note() -> String {
    let part = "## Tính chất\n\n\
        Nếu **E|X|** hữu hạn thì luật lặp đúng, và kỳ vọng có điều kiện là phép chiếu trực giao \
        lên không gian con đóng, xem [bảng tra](https://vi.wikipedia.org).\n\n\
        Cho $X_{SỐ}$ khả tích thì $\\mathbb{E}[X_{SỐ} \\mid \\mathcal{G}]$ đo được theo $\\mathcal{G}_{SỐ}$.\n\n\
        $$\n\\operatorname{Var}(X_{SỐ}) = \\frac{1}{n} \\sum_{i=1}^n (x_i - \\mu)^2\n$$\n\n\
        - Tuyến tính\n- *Lấy phần đã biết* ra ngoài\n- [ ] Làm bài 12, chú ý `Var(X|Y)`\n\n\
        > Kỳ vọng của kỳ vọng có điều kiện\n> bằng kỳ vọng.\n\n\
        | Phân phối | Kỳ vọng |\n|---|---|\n| Nhị thức | np |\n\n\
        ```python\ndef ky_vong(xs):\n    return sum(xs) / len(xs)\n```\n\n";
    let count = 5000 / part.lines().count() + 1;
    let parts = (0..count).map(|i| part.replace("SỐ", &i.to_string()));
    format!("# Dài\n\n{}", parts.collect::<String>())
}

/// Ngưỡng S4: ghi chú 5.000 dòng, từ lúc bấm phím tới lúc vẽ xong dưới 16 ms ở p95.
/// Chạy: `cargo test --release -p zbook-ui --test shell long_note -- --ignored --nocapture`
#[gpui::test]
#[ignore = "đo tốc độ, chỉ có nghĩa với bản release"]
fn typing_in_a_long_note_is_quick(cx: &mut TestAppContext) {
    let text = long_note();
    let writing = Writing::on(&text, cx);
    for at in [text.len() / 2, 0] {
        let line = at + text[at..].find("Nếu").unwrap() + "Nếu".len();
        writing.put_caret(line, cx);
        writing.time_typing(cx);
    }
}

/// Bản mới tới đúng lúc đang ghép dấu, rồi phần ghép kết thúc mà chữ không đổi (bấm chuột hay rời cửa sổ trên
/// Wayland chỉ gọi `unmark_text`): bản mới phải được nhận, không được im lặng bỏ.
#[gpui::test]
fn a_reload_during_a_composition_is_not_lost(cx: &mut TestAppContext) {
    let w = Writing::on("chữ ", cx);
    w.put_caret("chữ ".len(), cx);
    w.compose("đang", cx);
    w.fake.disk().file = "chữ đang\n\ntừ máy khác".into();
    w.fake.reload("chữ đang\n\ntừ máy khác");
    w.app.settle(cx);
    assert_eq!(w.text(cx), "chữ đang");
    w.editor(cx, |e, window, cx| e.unmark_text(window, cx));
    w.wait(6000, cx);
    assert_eq!(
        w.status(cx),
        "khác",
        "phải báo đã nạp bản mới, hoặc báo lệch"
    );
    assert_eq!(w.text(cx), "chữ đang\n\ntừ máy khác");
}

/// Bàn phím rời trình soạn (không qua chuột hay phím) khi còn chữ đang ghép, rồi quay lại gõ tiếp.
#[gpui::test]
fn a_composition_left_behind_is_kept(cx: &mut TestAppContext) {
    let w = Writing::on("ghi ", cx);
    w.put_caret(4, cx);
    w.app.on(cx, |window, _| window.activate_window());
    w.compose("việc", cx);
    w.app.on(cx, |window, cx| window.blur(cx));
    w.app.settle(cx);
    w.app.act(actions::FocusRightPane, cx);
    w.commit(" mới", cx);
    assert_eq!(w.text(cx), "ghi việc mới");
}

/// Một phím như ngoài đời: khung hình chỉ vẽ sau khi mọi hệ quả của phím đã chạy.
pub fn press_as_user(w: &Writing, key: &'static str, cx: &mut TestAppContext) {
    let key = gpui::Keystroke::parse(key).unwrap();
    w.app
        .on(cx, |window, cx| window.dispatch_keystroke(key, cx));
    w.app.settle(cx);
}

/// Con trỏ ra ngoài vùng nhìn vì cuộn chuột, bấm phím mũi tên thì phải cuộn về chỗ con trỏ.
#[gpui::test]
fn arrow_keys_bring_the_caret_back(cx: &mut TestAppContext) {
    let w = Writing::on(&"dòng chữ dài\n".repeat(400), cx);
    for key in "right right right left left right".split(' ') {
        press_as_user(&w, key, cx);
    }
    let at = w.app.pane(1, cx).center();
    for _ in 0..20 {
        w.app.on(cx, |window, cx| {
            let by = gpui::point(gpui::px(0.), gpui::px(-300.));
            let wheel = gpui::ScrollEvent {
                position: at,
                delta: gpui::ScrollDelta::Pixels(by),
                ..Default::default()
            };
            window.dispatch_event(gpui::PlatformInput::Scroll(wheel), cx)
        });
        w.app.settle(cx);
    }
    let first = w.editor(cx, |e, _, _| e.offset_screen_top(0)).unwrap();
    assert!(first < gpui::px(-3000.), "phải cuộn đi thật: {first:?}");
    press_as_user(&w, "left", cx);
    let first = w.editor(cx, |e, _, _| e.offset_screen_top(0)).unwrap();
    let pane = w.app.pane(1, cx);
    assert!(pane.top() <= first && first <= pane.bottom(), "{first:?}");
}

/// Ctrl+End, Ctrl+Home, rồi Ctrl+End lần nữa: lần nào cũng phải thấy con trỏ.
#[gpui::test]
fn jumping_twice_shows_the_caret(cx: &mut TestAppContext) {
    let text = format!("{}dòng cuối", "dòng chữ dài\n".repeat(400));
    let w = Writing::on(&text, cx);
    let end = |w: &Writing, cx: &mut TestAppContext| {
        press_as_user(w, "ctrl-end", cx);
        let last = w.editor(cx, |e, _, _| e.offset_screen_top(text.len()));
        let pane = w.app.pane(1, cx);
        pane.top() <= last.unwrap() && last.unwrap() <= pane.bottom()
    };
    assert!(end(&w, cx), "lần đầu");
    // Dòng ngay trên con trỏ đã được vẽ chữ chưa, hay còn là chỗ giữ
    let above = text.len() - "dòng cuối".len() - "\n".len();
    let drawn = w.editor(cx, |e, _, _| e.bounds_for_offset(above));
    assert!(drawn.is_some(), "dòng đang thấy mà chưa xếp chữ");
    press_as_user(&w, "ctrl-home", cx);
    assert!(end(&w, cx), "lần hai");
}

/// Nhảy xa bằng một phím, không có khung hình nào do test ép vẽ thêm: chữ ở chỗ mới phải có mặt.
#[gpui::test]
fn a_far_jump_is_not_blank(cx: &mut TestAppContext) {
    let text = format!("{}dòng cuối", "dòng chữ dài\n".repeat(400));
    let w = Writing::on(&text, cx);
    let above = text.len() - "dòng cuối".len() - "\n".len();
    let key = gpui::Keystroke::parse("ctrl-end").unwrap();
    w.app
        .on(cx, |window, cx| window.dispatch_keystroke(key, cx));
    cx.run_until_parked();
    let pane = w.app.pane(1, cx);
    let (top, drawn) = w.editor(cx, |e, _, _| {
        (
            e.offset_screen_top(above).unwrap(),
            e.bounds_for_offset(above),
        )
    });
    assert!(
        pane.top() <= top && top <= pane.bottom(),
        "chưa cuộn tới: {top:?}"
    );
    assert!(drawn.is_some(), "dòng đang thấy mà trống trơn");
}

/// Ổ chứa ghi chú đang treo: bấm thoát thì trong vài giây phải thoát hoặc hỏi, không được im mãi.
#[gpui::test]
fn quitting_never_hangs_on_a_rename(cx: &mut TestAppContext) {
    let w = Writing::empty(Fake::default(), cx);
    w.app.act(actions::NewNote, cx);
    w.app.typed("Luật số lớn", cx);
    w.app.service.stuck_rename.set(true);
    w.fake.disk().nowhere = vec![NoteId(1)];
    w.app.act(actions::Quit, cx);
    w.wait(30_000, cx);
    assert!(
        w.shows("dialog", cx),
        "30 giây vẫn chưa thoát, cũng không hỏi"
    );
}

/// Tin của lần mở trước tới sau khi đã mở lại, còn kho nói là ổn.
#[gpui::test]
fn late_news_changes_nothing(cx: &mut TestAppContext) {
    let w = Writing::on("chữ", cx);
    w.fake.tell(NoteChange::State);
    w.fake.tell(NoteChange::OnDisk);
    w.wait(3000, cx);
    assert!(!w.shows("note-compare", cx));
    assert!(!w.shows("note-banner", cx));
}

/// Mở hỏng, bấm "Thử lại" bằng chuột, mở được: gõ là vào ghi chú.
#[gpui::test]
fn typing_works_after_a_retry(cx: &mut TestAppContext) {
    let fake = Fake::default();
    fake.disk().file = "chữ".into();
    fake.disk().error = Some(OpenError::Missing);
    let w = Writing::with(fake, cx);
    w.press_button("retry", cx);
    assert_eq!(w.text(cx), "chữ");
    w.app.typed("a", cx);
    assert_eq!(w.text(cx), "achữ");
}

/// Bấm thoát, chọn "Ở lại": gõ là vào ghi chú.
#[gpui::test]
fn typing_works_after_staying(cx: &mut TestAppContext) {
    let w = Writing::on("chữ", cx);
    w.fake.disk().nowhere = vec![NoteId(1)];
    w.app.act(actions::Quit, cx);
    w.press_button("stay", cx);
    w.app.typed("a", cx);
    assert_eq!(w.text(cx), "achữ");
}

/// Bản nháp: bấm "Bỏ" hay "Khôi phục" trên thanh báo rồi gõ.
#[gpui::test]
fn typing_works_after_a_draft(cx: &mut TestAppContext) {
    for button in ["draft-discard", "draft-restore"] {
        let fake = Fake::default();
        fake.disk().file = "chữ".into();
        fake.disk().drafts = vec![draft("nháp")];
        let w = Writing::with(fake, cx);
        w.press_button(button, cx);
        w.app.typed("a", cx);
        assert_eq!(w.text(cx), "achữ", "{button}");
    }
}

/// Đổi project khi con trỏ còn ở tiêu đề của ghi chú mới.
#[gpui::test]
fn a_new_note_is_named_when_the_project_changes(cx: &mut TestAppContext) {
    let w = Writing::empty(Fake::default(), cx);
    w.app.act(actions::NewNote, cx);
    w.app.typed("Luật số lớn", cx);
    let other = zbook_core::ProjectId(2);
    w.app.act(actions::OpenProject(other), cx);
    let notes = w
        .app
        .service
        .project(zbook_core::ProjectId(1))
        .unwrap()
        .notes;
    let names: Vec<_> = notes.iter().map(|n| n.title.to_string()).collect();
    assert!(names.contains(&"Luật số lớn".to_owned()), "{names:?}");
}

/// Bản kia nằm trên ổ mạng, đọc mất 3 giây. Trong lúc đó người dùng gõ tiếp: không được bật màn chọn bản giữa một
/// từ, và chọn xong gõ tiếp thì không được mất từ đó.
#[gpui::test]
fn the_question_never_cuts_a_word(cx: &mut TestAppContext) {
    let w = Writing::on("ghi ", cx);
    w.put_caret(4, cx);
    w.fake.disk().other = "của họ".into();
    w.fake.disk().other_ms = 3000;
    w.fake.disk().slow = true;
    w.fake.turn(SaveState::Conflict);
    // Màn hình đã đi đọc bản kia, người dùng gõ một từ, chưa chốt
    w.wait(500, cx);
    w.compose("việc", cx);
    for _ in 0..40 {
        w.wait(100, cx);
        assert!(!w.shows("note-compare", cx));
    }
    w.commit("việc", cx);
    w.wait(2000, cx);
    assert!(w.shows("note-compare", cx));
    assert_eq!(w.text(cx), "ghi việc");
}

#[gpui::test]
fn quitting_at_home_still_names_the_unsaved_note(cx: &mut TestAppContext) {
    let w = Writing::on("chữ", cx);
    let names = |cx: &mut TestAppContext| {
        (w.app).on(cx, |_, cx| {
            w.app.shell.read(cx).note_names(&[NoteId(1)], cx)
        })
    };
    let title = names(cx).pop().expect("đang mở project của nó");
    w.fake.disk().nowhere = vec![NoteId(1)];
    w.app.press("alt-home", cx);
    w.app.settle(cx);
    w.app.act(actions::Quit, cx);
    assert!(w.shows("dialog", cx));
    let name = names(cx).pop().expect("vẫn phải gọi được tên");
    assert!(
        name.starts_with(&*title) && name.contains("project"),
        "{name}"
    );
}
