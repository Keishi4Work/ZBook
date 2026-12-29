//! Thẻ Hỏi, Kiểm tra ý hiểu và Giải nghĩa trên trang PDF, với `Tutor` thật và model soạn sẵn câu trả lời.

use crate::closed::status;
use crate::harness::Zbook;
use crate::listen::{self, Voice};
use crate::note::{self, Writing};
use crate::pdf::{self, LINE, sweep};
use anyhow::Result;
use gpui::{App, Bounds, EntityInputHandler, Pixels, Task, TestAppContext, WeakEntity, Window};
use gpui_kit::test::{ClickOptions, TestQueryExt, TestWindowExt};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use zbook_ai::backend::{AiError, Op, Reason};
use zbook_ai::retrieve::{PageText, Pages, PassageSource};
use zbook_ai::scripted::Scripted;
use zbook_ai::tutor::{Outcome, OutlineItem, SummaryTarget, TurnEvent, Tutor};
use zbook_core::anchor::TextPos;
use zbook_core::gate::{Passage, PassageSet, SourceRef};
use zbook_core::guide::Stop;
use zbook_core::workspace::Tab;
use zbook_core::{DocId, PageIx, ProjectId};
use zbook_ui::actions;
use zbook_ui::ai::{AiInfo, AiService, AiState, ModelFile, Section, Selected, TurnLog};
use zbook_ui::model::Models;
use zbook_ui::service::DocStatus;
use zbook_ui::strings as s;
use zbook_ui::views::ai::Card;
use zbook_ui::views::pdf::{PdfContent, PdfView};
use zbook_ui::views::placeholder::{ContentProvider, TabContent};

const POINT: &str =
    r#"{"answer_key":"Trung bình","sources":["s1"],"question":"Biết Y rồi thì lấy gì của X?"}"#;
const SMALLER: &str = r#"{"answer_key":"Trung bình","sources":["s2"],"hint":"Thử với một giá trị trước.","question":"Khi Y bằng 1 thì sao?"}"#;
const SOLVE: &str = r#"{"steps":"Đọc câu 1","answer":"Trung bình của X theo Y"}"#;
const SAFE: &str = r#"{"quote":"","status":"khong"}"#;
const SAME: &str = r#"{"quote":"trung bình","status":"khop"}"#;
const OFF: &str = r#"{"h1":{"source":"s2","why":"Câu gốc nói tới điều kiện","status":"lech"},"question":"Điều kiện ở đây là gì?"}"#;
const OFF_TWICE: &str = r#"{"h1":{"source":"s2","why":"Câu gốc nói tới điều kiện","status":"lech"},"h2":{"source":"s2","why":"Câu gốc nói tới điều kiện","status":"lech"},"question":"Điều kiện ở đây là gì?"}"#;
const GOOD: &str = r#"{"h1":{"source":"s1","why":"Đã nói tới điều kiện","status":"dung_huong"}}"#;
const EXPLAIN: &str = r#"{"step":"vì sao có điều kiện","sentences":[{"source":"s1","text":"Biết Y thì phân phối của X đổi."}]}"#;
pub const POINTS: &str = r#"{"points":[{"source":"s1","idea":"Kỳ vọng tính theo điều kiện"}]}"#;
pub const TWO: &str = r#"{"h1":{"source":"s1","why":"Khớp","status":"khop","wrong_phrase":""},"h2":{"source":"s2","why":"Câu gốc nói nó đổi theo điều kiện","status":"trai","wrong_phrase":"con số cố định"}}"#;
pub const FIXED: &str =
    r#"{"h2":{"source":"s2","why":"Cùng nghĩa","status":"khop","wrong_phrase":""}}"#;
pub const BOTH: &str = r#"{"h1":{"source":"s1","why":"","status":"khop","wrong_phrase":""},"h2":{"source":"s2","why":"","status":"khop","wrong_phrase":""}}"#;
pub const COVERED: &str = r#"{"k1":{"covered_by":"h1","status":"co"}}"#;
pub const LINK: &str = r#"{"question":"Vì sao nó đổi theo điều kiện?"}"#;

pub struct Ai {
    info: RefCell<AiInfo>,
    say: flume::Sender<()>,
    hear: flume::Receiver<()>,
    llm: Arc<Scripted>,
    /// Lượt đọc đoạn chờ tới khi được thả.
    pub held: RefCell<Option<flume::Receiver<()>>>,
    retried: Cell<bool>,
    /// Cửa sổ đang được dùng.
    active: Cell<bool>,
    chosen: RefCell<Vec<PathBuf>>,
    /// Các việc về file model mà giao diện đã nhờ.
    pub asked: RefCell<Vec<String>>,
    shelf: Arc<Shelf>,
    /// Đoạn bôi đen dài quá mức đọc một lần.
    cut: Cell<bool>,
    /// Tên các mục con của phần cần tóm tắt, mỗi mục một trang.
    headings: RefCell<Vec<String>>,
    /// Chỗ đang đọc ở lần nhờ tóm tắt gần nhất.
    at: Cell<Option<PageIx>>,
    log: RefCell<Vec<TurnLog>>,
}

/// Các trang tìm được cho mọi câu hỏi.
#[derive(Default)]
struct Shelf(Mutex<Vec<PageText>>);

impl Shelf {
    /// `page` đếm từ 0.
    fn put(&self, page: u32, is_read: bool, text: &str) {
        let source = SourceRef {
            doc: DocId(1),
            page: PageIx(page),
            is_read,
        };
        let text = text.to_owned();
        let mut pages = self.0.lock().unwrap();
        pages.retain(|p| p.source.page != source.page);
        pages.push(PageText { source, text });
    }
}

#[async_trait::async_trait]
impl PassageSource for Shelf {
    async fn search(&self, _: &[String], pages: Pages, _: usize) -> Result<Vec<PageText>, AiError> {
        let mut found = self.0.lock().unwrap().clone();
        found.retain(|p| pages == Pages::All || p.source.is_read);
        Ok(found)
    }

    async fn frequency(&self, terms: &[String]) -> Result<(Vec<u32>, u32), AiError> {
        Ok((vec![1; terms.len()], 420))
    }

    async fn has_other_language(&self, _: &str) -> Result<bool, AiError> {
        Ok(false)
    }
}

impl Ai {
    pub fn new(replies: Vec<(Op, &'static str)>) -> Rc<Self> {
        Self::with(Scripted::new(replies))
    }

    pub fn with(llm: Scripted) -> Rc<Self> {
        let (say, hear) = flume::unbounded();
        Rc::new(Self {
            info: RefCell::new(AiInfo {
                state: AiState::Ready,
                preload: true,
                ..AiInfo::default()
            }),
            say,
            hear,
            llm: Arc::new(llm),
            held: RefCell::default(),
            retried: Cell::default(),
            active: Cell::default(),
            chosen: RefCell::default(),
            asked: RefCell::default(),
            shelf: Arc::default(),
            cut: Cell::default(),
            headings: RefCell::default(),
            at: Cell::default(),
            log: RefCell::default(),
        })
    }

    pub fn set(&self, state: AiState) {
        self.change(|info| info.state = state);
    }

    pub fn change(&self, how: impl FnOnce(&mut AiInfo)) {
        how(&mut self.info.borrow_mut());
        self.say.send(()).unwrap();
    }

    /// Trang tìm được cho câu tự gõ; `page` đếm từ 0.
    pub fn put(&self, page: u32, is_read: bool, text: &str) {
        self.shelf.put(page, is_read, text);
    }

    pub fn calls(&self) -> usize {
        self.llm.requests().len()
    }
}

struct Shared(Rc<Ai>);

impl AiService for Shared {
    fn info(&self) -> AiInfo {
        self.0.info.borrow().clone()
    }

    fn changes(&self) -> Option<flume::Receiver<()>> {
        Some(self.0.hear.clone())
    }

    fn tutor(&self) -> Tutor {
        Tutor::new(self.0.llm.clone(), true)
    }

    fn library(&self, _: ProjectId) -> Arc<dyn PassageSource> {
        self.0.shelf.clone()
    }

    fn selected(
        &self,
        doc: DocId,
        (start, _): (TextPos, TextPos),
        cx: &App,
    ) -> Task<Result<Selected>> {
        let text = format!("{LINE}\n{LINE} theo y.");
        let source = SourceRef {
            doc,
            page: start.page,
            is_read: true,
        };
        let passages = PassageSet::from_selection(Passage { source, text });
        let selected = Selected {
            exact: passages.clone(),
            passages,
            term: "ky vong".into(),
            cut: self.0.cut.get(),
        };
        let held = self.0.held.take();
        cx.background_executor().spawn(async move {
            if let Some(held) = held {
                held.recv_async().await.ok();
            }
            Ok(selected)
        })
    }

    /// Các trang trên kệ là phần cần tóm tắt.
    fn section(
        &self,
        doc: DocId,
        (here, _): (PageIx, f32),
        _: String,
        _: &App,
    ) -> Task<Result<Section>> {
        self.0.at.set(Some(here));
        let pages = self.0.shelf.0.lock().unwrap().clone();
        let start = pages.iter().map(|p| p.source.page.0).min().unwrap_or(0);
        let headings = self.0.headings.borrow();
        let outline = (start..)
            .zip(headings.iter())
            .map(|(page, title)| OutlineItem {
                title: title.clone(),
                source: SourceRef {
                    doc,
                    page: PageIx(page),
                    is_read: false,
                },
            });
        let outline = outline.collect();
        let passage = |p: PageText| Passage {
            source: p.source,
            text: p.text,
        };
        Task::ready(Ok(Section {
            title: Some("4.3 Kỳ vọng có điều kiện".into()),
            pages: start..start + pages.len() as u32,
            target: SummaryTarget {
                outline,
                pages: pages.into_iter().map(passage).collect(),
            },
        }))
    }

    fn log(&self, turn: TurnLog) {
        self.0.log.borrow_mut().push(turn);
    }

    fn choose_model(&self, path: PathBuf, _: &App) -> Task<Result<()>> {
        self.0.chosen.borrow_mut().push(path);
        self.0.set(AiState::Idle);
        Task::ready(Ok(()))
    }

    fn download(&self, id: &str, to: Option<PathBuf>) {
        self.0.asked.borrow_mut().push(match to {
            Some(to) => format!("download {id} {}", to.display()),
            None => format!("download {id}"),
        });
    }

    fn pause_download(&self) {
        self.0.asked.borrow_mut().push("pause".into());
    }

    fn drop_download(&self, id: &str) {
        self.0.asked.borrow_mut().push(format!("drop {id}"));
    }

    fn use_model(&self, id: &str, _: &App) -> Task<Result<()>> {
        self.0.asked.borrow_mut().push(format!("use {id}"));
        Task::ready(Ok(()))
    }

    fn remove_model(&self, id: &str, _: &App) -> Task<Result<()>> {
        self.0.asked.borrow_mut().push(format!("remove {id}"));
        Task::ready(Ok(()))
    }

    fn restart(&self) {
        self.0.asked.borrow_mut().push("restart".into());
    }

    fn set_enabled(&self, on: bool) {
        self.0.set(if on { AiState::Idle } else { AiState::Off });
    }

    fn set_preload(&self, on: bool) {
        self.0.change(|info| info.preload = on);
    }

    fn set_active(&self, active: bool) {
        self.0.active.set(active);
    }

    fn retry(&self) {
        self.0.retried.set(true);
        self.0.set(AiState::Idle);
    }
}

/// Nhớ `PdfView` được mở gần nhất.
struct Watched {
    content: PdfContent,
    seen: Rc<RefCell<Option<WeakEntity<PdfView>>>>,
}

impl ContentProvider for Watched {
    fn open(&self, tab: Tab, models: &Models, window: &mut Window, cx: &mut App) -> TabContent {
        let content = self.content.open(tab, models, window, cx);
        if let Ok(view) = content.body.clone().downcast::<PdfView>() {
            self.seen.borrow_mut().get_or_insert(view.downgrade());
        }
        content
    }
}

pub struct Reading {
    pub w: Writing,
    seen: Rc<RefCell<Option<WeakEntity<PdfView>>>>,
    pub ai: Rc<Ai>,
    pub voice: Rc<Voice>,
    pages: Rc<pdf::Pages>,
}

/// Giáo trình ở pane trái, ghi chú ở pane phải, bàn phím ở PDF.
pub fn reading(ai: Rc<Ai>, cx: &mut TestAppContext) -> Reading {
    reading_beside("# Kỳ vọng\n\nmột", ai, cx)
}

/// Như [`reading`], ghi chú có sẵn `text`.
pub fn reading_beside(text: &str, ai: Rc<Ai>, cx: &mut TestAppContext) -> Reading {
    let fake = note::Fake::default();
    fake.disk().file = text.into();
    let seen = Rc::default();
    let source = pdf::Fake::default();
    let pages = Rc::clone(&source.0);
    let content = Watched {
        content: PdfContent::new(Rc::new(source)),
        seen: Rc::clone(&seen),
    };
    let service = Rc::new(Shared(ai.clone()));
    let voice = Voice::new();
    let listen = Rc::new(listen::Shared(voice.clone()));
    let w = Writing::with_ai(Rc::new(content), fake, (Some(service), Some(listen)), cx);
    w.app.act(actions::ContinueReading, cx);
    w.app.act(actions::FocusLeftPane, cx);
    w.app.press("home", cx);
    Reading {
        w,
        seen,
        ai,
        voice,
        pages,
    }
}

impl Reading {
    pub fn app(&self) -> &Zbook {
        &self.w.app
    }

    /// Bôi đen dòng `line` rồi bấm một nút AI.
    fn open(&self, line: usize, button: &'static str, cx: &mut TestAppContext) {
        sweep(self.app(), line, 7, cx);
        self.w.press_button(button, cx);
    }

    pub fn card<T>(&self, cx: &mut TestAppContext, f: impl FnOnce(&Card) -> T) -> Option<T> {
        let view = self.seen.borrow().as_ref()?.upgrade()?;
        self.app().on(cx, |_, cx| {
            let card = view.read(cx).card()?.clone();
            Some(f(card.read(cx)))
        })
    }

    /// Lời người học ở lượt đang hiện, và lượt đó xong ra sao.
    fn turn(&self, cx: &mut TestAppContext) -> (Option<String>, Option<Outcome>) {
        let turn = |c: &Card| (c.turn().said.clone(), c.turn().outcome.clone());
        self.card(cx, turn).expect("thẻ đang mở")
    }

    fn asks(&self, cx: &mut TestAppContext) -> Option<String> {
        self.card(cx, |c| {
            c.turn().lines.iter().find_map(|l| match l {
                TurnEvent::Question(q) => Some(q.text().to_owned()),
                _ => None,
            })
        })?
    }

    /// Các lượt đã ghi nhật ký: thao tác, nút đã bấm, kết quả.
    fn logged(&self) -> Vec<(&'static str, &'static str, &'static str)> {
        let log = self.ai.log.borrow();
        log.iter().map(|t| (t.op, t.trigger, t.outcome)).collect()
    }

    /// Bộ gõ trên Linux: chữ đang ghép, rồi chữ đã chốt.
    fn compose(&self, text: &str, done: bool, cx: &mut TestAppContext) {
        let input = self.card(cx, |c| c.input().clone()).expect("thẻ đang mở");
        self.app().on(cx, |window, cx| {
            input.update(cx, |input, cx| {
                let end = text.encode_utf16().count();
                if done {
                    input.replace_text_in_range(None, text, window, cx);
                } else {
                    input.replace_and_mark_text_in_range(None, text, Some(end..end), window, cx);
                }
            })
        });
        self.app().settle(cx);
    }

    pub fn has(&self, id: impl Into<gpui::ElementId>, cx: &mut TestAppContext) -> bool {
        let id = id.into();
        (self.app()).on(cx, |window, _| window.try_find(id).is_some())
    }

    pub fn says(&self, label: &str, cx: &mut TestAppContext) -> bool {
        (self.app()).on(cx, |window, _| window.try_find_by_label(label).is_some())
    }

    pub fn card_bounds(&self, cx: &mut TestAppContext) -> Bounds<Pixels> {
        (self.app()).on(cx, |window, _| window.find("ai-card").bounds())
    }
}

pub fn first_turn() -> Vec<(Op, &'static str)> {
    vec![
        (Op::AskPoint, POINT),
        (Op::Solve, SOLVE),
        (Op::LeakCheck, SAFE),
    ]
}

#[gpui::test]
fn asking_leads_step_by_step(cx: &mut TestAppContext) {
    let mut replies = first_turn();
    replies.extend([
        (Op::AskRespond, OFF),
        (Op::LeakCheck, SAFE),
        (Op::AskRespond, GOOD),
        (Op::AttemptCheck, SAME),
    ]);
    let r = reading(Ai::new(replies), cx);
    r.open(0, "ask", cx);
    assert_eq!(r.asks(cx).as_deref(), Some("Biết Y rồi thì lấy gì của X?"));
    // Lượt 1: phần giải thích chỉ nằm trong menu
    assert!(r.has("more-hint", cx) && !r.has("explain", cx));
    // Bàn phím đã ở ô viết; Enter khi chưa có chữ thì không gửi gì
    let before = r.ai.calls();
    r.app().press("enter", cx);
    assert_eq!(r.ai.calls(), before);
    r.app().typed("Lấy X", cx);
    r.app().press("enter", cx);
    let (said, outcome) = r.turn(cx);
    assert_eq!(
        (said.as_deref(), outcome),
        (Some("Lấy X"), Some(Outcome::Answered))
    );
    assert_eq!(r.asks(cx).as_deref(), Some("Điều kiện ở đây là gì?"));
    assert!(r.has("explain", cx) && !r.has("more-hint", cx));
    // Ô viết đã trống cho lần thử sau
    r.app().typed("Trung bình của X khi biết Y", cx);
    r.app().press("enter", cx);
    let (said, outcome) = r.turn(cx);
    assert_eq!(said.as_deref(), Some("Trung bình của X khi biết Y"));
    assert_eq!(outcome, Some(Outcome::Stopped(Stop::Match)));
    let turns = [
        ("ask", "start", "answered"),
        ("ask", "attempt", "answered"),
        ("ask", "attempt", "answered"),
    ];
    assert_eq!(r.logged(), turns);
    {
        let log = r.ai.log.borrow();
        assert!(log.iter().all(|t| t.session == log[0].session));
        assert_eq!(log.iter().map(|t| t.turn).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(log[1].input.as_deref(), Some("Lấy X"));
        assert!(log[0].output.contains("Biết Y rồi thì lấy gì của X?"));
        assert_eq!(log[0].pages.len(), 1);
        // Đáp án của model chỉ dùng để đối chiếu, không được giữ lại
        let key = "Trung bình của X theo Y";
        assert!(log.iter().all(|t| !t.output.contains(key)), "{log:?}");
    }
    // Điểm dừng: viết lại một câu trong ghi chú, model không viết hộ
    r.w.press_button("rewrite", cx);
    assert!(r.card(cx, |_| ()).is_none());
    let text = r.w.text(cx);
    assert!(
        text.contains("> [Giáo trình Xác suất, tr. 1](zbook://"),
        "{text}"
    );
    assert!(
        !text.contains("điều kiện"),
        "chữ của model lọt vào ghi chú: {text}"
    );
}

#[gpui::test]
fn a_smaller_hint_then_the_explanation(cx: &mut TestAppContext) {
    let mut replies = first_turn();
    replies.extend([
        (Op::AskSmaller, SMALLER),
        (Op::LeakCheck, SAFE),
        (Op::AskExplain, EXPLAIN),
    ]);
    let r = reading(Ai::new(replies), cx);
    r.open(0, "ask", cx);
    r.app().typed("đang nghĩ dở", cx);
    r.w.press_button("more-hint", cx);
    assert_eq!(r.asks(cx).as_deref(), Some("Khi Y bằng 1 thì sao?"));
    // Chữ đang viết dở còn nguyên: gửi được luôn
    assert_eq!(r.turn(cx).0, None);
    r.w.press_button("explain", cx);
    let lines = r.card(cx, |c| c.turn().lines.clone()).unwrap();
    assert!(
        lines
            .iter()
            .any(|l| matches!(l, TurnEvent::Sentence { .. })),
        "{lines:?}"
    );
    assert!(r.has("next-step", cx));
}

#[gpui::test]
fn enter_while_composing_belongs_to_the_input_method(cx: &mut TestAppContext) {
    let mut replies = first_turn();
    replies.extend([(Op::AskRespond, OFF_TWICE), (Op::LeakCheck, SAFE)]);
    let r = reading(Ai::new(replies), cx);
    r.open(0, "ask", cx);
    let before = r.ai.calls();
    r.compose("nghĩ", false, cx);
    r.app().press("enter", cx);
    assert_eq!(r.ai.calls(), before, "gửi khi từ còn đang ghép dấu");
    r.compose("nghĩa là", true, cx);
    // Shift+Enter xuống dòng
    r.app().press("shift-enter", cx);
    r.app().typed("lấy X", cx);
    r.app().press("enter", cx);
    assert_eq!(r.turn(cx).0.as_deref(), Some("nghĩa là\nlấy X"));
}

#[gpui::test]
fn ai_buttons_follow_the_setting(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    sweep(r.app(), 0, 7, cx);
    assert!(["define", "ask", "check"].iter().all(|id| r.has(*id, cx)));
    r.w.press_button("ask", cx);
    assert!(r.has("ai-card", cx));
    // Tắt AI: thẻ và các nút biến mất, phần đọc và trích vẫn đủ
    r.ai.set(AiState::Off);
    r.app().settle(cx);
    assert!(!r.has("ai-card", cx) && !r.has("card-dot", cx));
    sweep(r.app(), 2, 7, cx);
    assert!(!["define", "ask", "check"].iter().any(|id| r.has(*id, cx)));
    assert!(
        ["highlight", "quote", "copy"]
            .iter()
            .all(|id| r.has(*id, cx))
    );
    r.app().press("escape", cx);
    r.ai.set(AiState::Ready);
    r.app().settle(cx);
    assert!(r.has("ai-card", cx));
}

#[gpui::test]
fn the_question_waits_for_a_model(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    r.ai.set(AiState::NoModel);
    r.app().settle(cx);
    r.open(0, "ask", cx);
    assert!(r.has("pick-model", cx));
    assert_eq!(r.ai.calls(), 0);
    r.app().on(cx, |_, cx| {
        let ai = r.app().shell.read(cx).models.ai.clone();
        ai.update(cx, |ai, cx| ai.use_model("/m/bolt.gguf".into(), cx));
    });
    r.app().settle(cx);
    // Có model rồi thì câu hỏi tự chạy tiếp
    assert_eq!(r.ai.chosen.borrow().len(), 1);
    assert!(r.asks(cx).is_some());
}

#[gpui::test]
fn stopping_and_failing_keep_what_was_written(cx: &mut TestAppContext) {
    let mut replies = first_turn();
    replies.extend([(Op::AskRespond, OFF), (Op::LeakCheck, SAFE)]);
    let ai = Ai::new(replies);
    let (_hold, held) = flume::unbounded();
    ai.held.replace(Some(held));
    let r = reading(ai, cx);
    r.open(0, "ask", cx);
    assert!(r.has("stop", cx));
    r.w.press_button("stop", cx);
    assert_eq!(r.ai.calls(), 0, "dừng rồi thì không gọi model nữa");
    // Dừng ngay lượt đầu: hỏi lại được
    r.w.press_button("ask-again", cx);
    assert!(r.asks(cx).is_some());
}

#[gpui::test]
fn a_dead_model_gives_the_words_back(cx: &mut TestAppContext) {
    let down = || AiError::Unavailable(Reason::Failed);
    let mut replies = first_turn();
    replies.extend([(Op::LeakCheck, SAFE)]);
    let llm = Scripted::new(replies).then_fail(Op::AskRespond, down());
    let r = reading(Ai::with(llm), cx);
    r.open(0, "ask", cx);
    r.app().typed("Lấy X", cx);
    r.app().press("enter", cx);
    r.ai.set(AiState::Failed);
    r.app().settle(cx);
    assert!(r.has("restart-ai", cx));
    // Khởi động lại thì chính câu vừa gửi được gửi lại. Model soạn sẵn đã hết câu trả lời nên lượt này hỏng,
    // và chữ về lại ô viết dưới câu dẫn cũ.
    r.w.press_button("restart-ai", cx);
    assert!(r.ai.retried.get());
    assert_eq!(r.asks(cx).as_deref(), Some("Biết Y rồi thì lấy gì của X?"));
    assert!(r.has("send", cx));
    let sent = r.ai.calls();
    r.app().press("enter", cx);
    assert!(r.ai.calls() > sent, "chữ đã viết bị mất khỏi ô");
}

pub const SAID: &str = "Lấy trung bình của X khi biết Y. Nó là một con số cố định.";

#[gpui::test]
fn checking_compares_every_idea_and_rechecks_only_the_fix(cx: &mut TestAppContext) {
    let r = reading(
        Ai::new(vec![
            (Op::KeyPoints, POINTS),
            (Op::CheckClaims, TWO),
            (Op::CheckCoverage, COVERED),
            (Op::CheckClaims, FIXED),
            (Op::CheckClaims, BOTH),
            (Op::CheckCoverage, COVERED),
            (Op::LinkQuestion, LINK),
        ]),
        cx,
    );
    r.open(0, "check", cx);
    assert_eq!(r.ai.calls(), 0, "chưa viết gì thì chưa gọi model");
    r.app().typed(SAID, cx);
    r.app().press("ctrl-enter", cx);
    let line = |r: &Reading, cx: &mut TestAppContext| {
        r.card(cx, |c| c.turn().headline().map(|h| h.to_string()))
            .flatten()
            .unwrap_or_default()
    };
    assert_eq!(line(&r, cx), "Có 1 chỗ chưa khớp với tài liệu.");
    assert!(r.has("fix", cx) && !r.has("save-words", cx));
    // Cụm lệch được chọn sẵn: gõ là thay đúng cụm đó
    r.w.press_button("fix", cx);
    r.app().typed("đại lượng đổi theo Y", cx);
    r.app().press("ctrl-enter", cx);
    let fixed = SAID.replace("con số cố định", "đại lượng đổi theo Y");
    assert_eq!(r.turn(cx).0.as_deref(), Some(&*fixed));
    assert_eq!(line(&r, cx), "Đúng với đoạn này.");
    // Lời của người học vào ghi chú, dưới trích dẫn, không kèm chữ nào của model
    r.w.press_button("save-words", cx);
    let text = r.w.text(cx);
    assert!(text.contains(&format!("\n\n{fixed}")), "{text}");
    assert!(
        !text.contains("Vì sao") && !text.contains("Đúng với"),
        "{text}"
    );
}

#[gpui::test]
fn disagreeing_rereads_the_source(cx: &mut TestAppContext) {
    let r = reading(
        Ai::new(vec![
            (Op::KeyPoints, POINTS),
            (Op::CheckClaims, TWO),
            (Op::CheckCoverage, COVERED),
            (
                Op::Dispute,
                r#"{"h1":{"source":"s2","why":"Vẫn khác","status":"trai","wrong_phrase":""}}"#,
            ),
        ]),
        cx,
    );
    r.open(0, "check", cx);
    r.app().typed(SAID, cx);
    r.app().press("ctrl-enter", cx);
    let second = SAID.find("Nó là").unwrap();
    let id = ("disagree", second);
    let at = (r.app()).on(cx, |window, _| window.find(id).bounds().center());
    r.app().click(at, ClickOptions::default(), cx);
    // Bàn phím đã ở ô lý do
    r.app().typed("Vì tính ra được một số", cx);
    r.app().press("enter", cx);
    assert_eq!(r.turn(cx), (Some(SAID.into()), Some(Outcome::Kept)));
    let claims = r.card(cx, |c| c.turn().claims().count());
    assert_eq!(claims, Some(2), "các ý khác vẫn còn trên thẻ");
}

#[gpui::test]
fn copying_the_source_is_caught_before_the_model(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![(Op::KeyPoints, POINTS)]), cx);
    r.open(0, "check", cx);
    r.app().typed(LINE, cx);
    r.app().press("ctrl-enter", cx);
    assert_eq!(r.ai.calls(), 0);
    assert!(r.has("anyway", cx));
    r.w.press_button("anyway", cx);
    assert!(r.ai.calls() > 0);
}

#[gpui::test]
fn folded_cards_wait_in_the_margin(cx: &mut TestAppContext) {
    let mut replies = first_turn();
    replies.push((
        Op::Define,
        r#"{"sentences":[{"source":"s1","text":"Trung bình có trọng số."}]}"#,
    ));
    let r = reading(Ai::new(replies), cx);
    r.open(0, "ask", cx);
    r.app().typed("đang viết", cx);
    r.open(3, "define", cx);
    // Mở thẻ khác thì thẻ trước thành chấm
    assert!(r.asks(cx).is_none());
    let calls = r.ai.calls();
    reopen(&r, cx);
    assert!(r.asks(cx).is_some());
    assert_eq!(r.ai.calls(), calls, "mở lại không gọi model");
    assert!(r.has("send", cx));
    // Esc trong ô viết: thu thẻ, bàn phím về trang, chữ đang viết còn đó
    r.app().press("escape", cx);
    assert!(r.card(cx, |_| ()).is_none());
    r.open(0, "ask", cx);
    assert_eq!(r.ai.calls(), calls, "cùng đoạn thì mở lại thẻ cũ");
    r.app().press("enter", cx);
    assert!(r.ai.calls() > calls, "chữ đang viết bị mất khi thu thẻ");
}

#[gpui::test]
fn the_card_stays_off_the_passage(cx: &mut TestAppContext) {
    for line in [0, 4, 8] {
        let r = reading(Ai::new(first_turn()), cx);
        r.open(line, "ask", cx);
        let (card, pane) = (r.card_bounds(cx), r.app().pane(0, cx));
        assert!(
            card.top() >= pane.top() && card.bottom() <= pane.bottom(),
            "dòng {line}: thẻ {card:?} tràn khỏi pane {pane:?}"
        );
        assert!(card.left() >= pane.left() && card.right() <= pane.right());
        // Bấm chip nguồn thì đoạn sáng lên, thẻ vẫn mở
        let chip = ("source", 1usize);
        let chip = (r.app()).on(cx, |window, _| window.find(chip).bounds());
        assert!(chip.top() > card.top() && chip.bottom() < card.bottom());
        r.app().click(chip.center(), ClickOptions::default(), cx);
        assert!(r.has("ai-card", cx));
    }
}

#[gpui::test]
fn the_menu_works_from_the_keyboard(cx: &mut TestAppContext) {
    let mut replies = first_turn();
    replies.push((Op::AskExplain, EXPLAIN));
    let r = reading(Ai::new(replies), cx);
    r.open(0, "ask", cx);
    r.w.press_button("more", cx);
    r.app().press("down", cx);
    r.app().press("enter", cx);
    let copied = cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(copied, Some(format!("“{LINE}”")));
    r.w.press_button("more", cx);
    // Esc đóng menu trước, thẻ vẫn mở
    r.app().press("escape", cx);
    assert!(!r.has("card-menu", cx) && r.has("ai-card", cx));
    r.w.press_button("more", cx);
    // Bấm lại nút cũng là đóng
    r.w.press_button("more", cx);
    assert!(!r.has("card-menu", cx) && r.has("ai-card", cx));
    r.w.press_button("more", cx);
    r.app().press("enter", cx);
    assert!(r.has("next-step", cx));
    assert!(!r.says("Gợi ý thêm", cx));
}

/// Nội dung khay nhớ sau khi chọn "Copy" lời của AI trong menu của thẻ.
fn copy_words(r: &Reading, cx: &mut TestAppContext) -> String {
    r.w.press_button("more", cx);
    r.app().press("enter", cx);
    let copied = cx.read_from_clipboard().and_then(|c| c.text());
    copied.expect("phải có chữ trong khay nhớ")
}

#[gpui::test]
fn copied_ai_words_are_marked_in_the_note(cx: &mut TestAppContext) {
    let replies = vec![(
        Op::Define,
        r#"{"sentences":[{"source":"s1","text":"Trung bình có *trọng số*."},{"source":"s1","text":"Tính được từ bảng."}]}"#,
    )];
    let r = reading(Ai::new(replies), cx);
    r.open(3, "define", cx);
    let copied = copy_words(&r, cx);
    let (head, body) = copied.split_once('\n').unwrap();
    assert!(head.starts_with("> [!ai] Từ AI, Giải nghĩa “"), "{head}");
    assert_eq!(
        body,
        "> Trung bình có \\*trọng số\\*.\n\
         > Tính được từ bảng.\n\
         > [Giáo trình Xác suất, tr. 1](zbook://doc/0000000000000001?p=1)"
    );
    // Dán giữa câu: thành khối riêng bên dưới, con trỏ chờ ở dòng trống
    r.app().act(actions::FocusRightPane, cx);
    let before = r.w.text(cx);
    let at = before.find("một").unwrap() + 1;
    r.w.put_caret(at, cx);
    r.app().press("ctrl-v", cx);
    let text = r.w.text(cx);
    assert_eq!(text, format!("{before}\n\n{copied}\n\n"));
    let caret = r.w.caret(cx);
    assert!(text[..caret].ends_with(&format!("{copied}\n\n")));
    r.app().press("ctrl-z", cx);
    assert_eq!(r.w.text(cx), before, "một lần hoàn tác là gỡ cả khối");
}

#[gpui::test]
fn a_leading_question_is_not_offered_for_copying(cx: &mut TestAppContext) {
    let mut replies = first_turn();
    replies.push((Op::AskExplain, EXPLAIN));
    let r = reading(Ai::new(replies), cx);
    r.open(0, "ask", cx);
    r.w.press_button("more", cx);
    assert!(!r.says(s::COPY_EXPLANATION, cx));
    r.app().press("enter", cx);
    assert!(r.has("next-step", cx));
    let copied = copy_words(&r, cx);
    assert!(
        copied.starts_with("> [!ai] Từ AI, Giải thích\n> "),
        "{copied}"
    );
}

#[gpui::test]
fn settings_turn_ai_off_and_back_on(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![]), cx);
    let app = r.app();
    app.act(actions::OpenSettings, cx);
    // Mở ở Giao diện; mũi tên xuống sang AI học tập
    assert!(r.has("theme-dark", cx) && !r.has("use-ai", cx));
    app.press("down", cx);
    assert!(r.has("use-ai", cx) && !r.has("theme-dark", cx));
    assert!(r.has("pick-model", cx));
    app.on(cx, |window, cx| window.click("use-ai", cx));
    app.settle(cx);
    assert_eq!(r.ai.info.borrow().state, AiState::Off);
    assert!(!r.has("pick-model", cx));
    app.press("escape", cx);
    // Tắt rồi thì trang sách không còn nút AI
    sweep(app, 0, 7, cx);
    assert!(r.has("quote", cx) && !r.has("ask", cx) && !r.has("check", cx));
    // Mở lại đúng mục đã xem
    app.act(actions::OpenSettings, cx);
    assert!(r.has("use-ai", cx));
    app.on(cx, |window, cx| window.click("use-ai", cx));
    app.settle(cx);
    assert!(r.has("pick-model", cx));
    app.press("escape", cx);
    sweep(app, 0, 7, cx);
    assert!(r.has("ask", cx));
}

#[gpui::test]
fn ai_loads_ahead_unless_told_not_to(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![]), cx);
    let app = r.app();
    app.on(cx, |window, _| window.activate_window());
    app.settle(cx);
    assert!(r.ai.active.get(), "cửa sổ đang dùng thì model ở lại");
    app.act(actions::OpenSettings, cx);
    app.press("down", cx);
    app.on(cx, |window, cx| window.click("preload-ai", cx));
    app.settle(cx);
    assert!(!r.ai.info.borrow().preload);
    // Tắt AI thì không còn gì để nạp sẵn
    app.on(cx, |window, cx| window.click("use-ai", cx));
    app.settle(cx);
    assert!(!r.has("preload-ai", cx));
}

#[gpui::test]
fn settings_say_why_ai_is_down(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![]), cx);
    r.app().act(actions::OpenSettings, cx);
    r.app().press("down", cx);
    let model = &zbook_ai::model::models()[0];
    r.ai.info.borrow_mut().model = Some(ModelFile {
        id: model.id.clone(),
        name: model.name.clone(),
        path: "/tai/model.gguf".into(),
    });
    r.ai.set(AiState::Failed);
    r.app().settle(cx);
    r.app().on(cx, |window, cx| window.click("retry-ai", cx));
    r.app().settle(cx);
    assert!(r.ai.retried.get());
    assert!(!r.has("retry-ai", cx));
}

const PAGE: &str = "Kỳ vọng có điều kiện là trung bình khi biết Y. Nó đổi theo giá trị của Y.";
const QUESTION: &str = "Kỳ vọng có điều kiện là gì?";

impl Reading {
    /// `Ctrl+J`, gõ câu hỏi, Enter.
    fn ask(&self, question: &str, cx: &mut TestAppContext) {
        self.app().press("ctrl-j", cx);
        self.app().typed(question, cx);
        self.app().press("enter", cx);
    }

    fn sources(&self, cx: &mut TestAppContext) -> Vec<(u32, bool)> {
        let at = |c: &Card| {
            let sources = c.turn().sources();
            let at = |s: &&zbook_core::verify::Cited| (s.source().page.0, s.source().is_read);
            sources.iter().map(at).collect()
        };
        self.card(cx, at).expect("thẻ đang mở")
    }
}

#[gpui::test]
fn a_typed_question_is_answered_from_pages_already_read(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    r.ai.shelf.put(3, true, PAGE);
    r.app().press("ctrl-j", cx);
    let card = r.card_bounds(cx);
    let pane = r.app().pane(0, cx);
    assert!(card.left() - pane.left() < gpui::px(16.0), "góc dưới trái");
    assert!(pane.bottom() - card.bottom() < gpui::px(60.0));
    // Enter khi chưa gõ gì thì không hỏi
    r.app().press("enter", cx);
    assert_eq!(r.ai.calls(), 0);
    r.app().typed(QUESTION, cx);
    r.app().press("enter", cx);
    assert_eq!(r.asks(cx).as_deref(), Some("Biết Y rồi thì lấy gì của X?"));
    assert_eq!(r.sources(cx), [(3, true)]);
    let asked = r.ai.llm.requests()[0].user().to_owned();
    assert!(asked.contains(QUESTION), "{asked}");
    // Bàn phím đã ở ô trả lời; Ctrl+J thu thẻ, bấm nút "Hỏi" thì trở lại đúng lượt đó
    r.app().typed("đang nghĩ", cx);
    r.app().press("ctrl-j", cx);
    assert!(!r.has("ai-card", cx));
    r.w.press_button("ask-typed", cx);
    assert!(r.asks(cx).is_some());
    let words = r.card(cx, |c| c.input().clone()).unwrap();
    let words = r.app().on(cx, |_, cx| words.read(cx).value().to_string());
    assert_eq!(words, "đang nghĩ");
}

#[gpui::test]
fn an_unread_page_stays_closed_until_asked_for(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    r.ai.shelf.put(299, false, PAGE);
    r.ask(QUESTION, cx);
    // Lời nhắc do code dựng, chưa có gì tới model
    assert_eq!(r.ai.calls(), 0);
    let gate = ["open-unread", "write-guess", "ask-anyway", "learned"];
    assert!(gate.iter().all(|id| r.has(*id, cx)));
    r.w.press_button("ask-anyway", cx);
    assert!(r.asks(cx).is_some());
    assert_eq!(r.sources(cx), [(299, false)]);
    // Vẫn là lượt 1: nút giải thích còn trong menu
    assert!(r.has("more-hint", cx) && !r.has("explain", cx));
    // Câu sau phải hỏi lại từ đầu
    let calls = r.ai.calls();
    r.w.press_button("edit-question", cx);
    r.app().typed("Kỳ vọng có điều kiện đổi ra sao?", cx);
    r.app().press("enter", cx);
    assert_eq!(r.ai.calls(), calls);
    assert!(r.has("ask-anyway", cx));
    r.w.press_button("open-unread", cx);
    assert!(!r.has("ai-card", cx));
    let view = r.seen.borrow().as_ref().unwrap().upgrade().unwrap();
    let page = r.app().on(cx, |_, cx| view.read(cx).page());
    assert_eq!(page, PageIx(299));
}

#[gpui::test]
fn a_guess_counts_as_a_first_try(cx: &mut TestAppContext) {
    let replies = vec![
        (Op::Solve, SOLVE),
        (Op::AskRespond, OFF),
        (Op::LeakCheck, SAFE),
    ];
    let r = reading(Ai::new(replies), cx);
    r.ai.shelf.put(299, false, PAGE);
    r.ask(QUESTION, cx);
    r.w.press_button("write-guess", cx);
    r.app().typed("Lấy trung bình trong nhóm có cùng Y", cx);
    r.app().press("enter", cx);
    let (said, outcome) = r.turn(cx);
    assert_eq!(said.as_deref(), Some("Lấy trung bình trong nhóm có cùng Y"));
    assert!(outcome.is_some());
    assert!(r.has("explain", cx));
}

#[gpui::test]
fn saying_i_learned_this_marks_the_page(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    r.ai.shelf.put(299, false, PAGE);
    r.ask(QUESTION, cx);
    r.ai.shelf.put(299, true, PAGE);
    r.w.press_button("learned", cx);
    assert!(r.asks(cx).is_some());
    let read = r.app().on(cx, |_, cx| {
        let library = r.app().shell.read(cx).models.library.read(cx);
        let read = &library.pdf(DocId(1)).unwrap().read;
        read.iter().any(|pages| pages.contains(&299))
    });
    assert!(read);
}

#[gpui::test]
fn read_pages_answer_first_and_unread_ones_are_offered(cx: &mut TestAppContext) {
    let mut replies = first_turn();
    replies.extend(first_turn());
    let r = reading(Ai::new(replies), cx);
    r.ai.shelf.put(3, true, PAGE);
    r.ai.shelf.put(299, false, PAGE);
    r.ask(QUESTION, cx);
    assert_eq!(r.sources(cx), [(3, true)]);
    assert!(r.has("more-hint", cx) && r.has("ask-anyway", cx));
    r.w.press_button("ask-anyway", cx);
    assert!(r.asks(cx).is_some() && !r.has("ask-anyway", cx));
}

const SUMMARY: &str = r#"{"sentences":[{"source":"s1","text":"Kỳ vọng có điều kiện là trung bình khi biết Y."},{"source":"s2","text":"Giá trị đó đổi theo Y."}]}"#;
const SUM_UP: &str = "Tóm tắt mục này giúp tôi";

impl Reading {
    fn lines(&self, cx: &mut TestAppContext) -> Vec<TurnEvent> {
        self.card(cx, |c| c.turn().lines.clone())
            .expect("thẻ đang mở")
    }
}

#[gpui::test]
fn a_summary_starts_with_an_outline_and_the_learners_idea(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![(Op::Summary, SUMMARY)]), cx);
    // Dàn ý không cần model
    r.ai.set(AiState::NoModel);
    r.ai.shelf.put(3, true, &format!("{LINE}\n{LINE} theo y."));
    r.ai.headings
        .replace(vec!["Định nghĩa".into(), "Ví dụ".into()]);
    r.ask(SUM_UP, cx);
    assert!(matches!(&r.lines(cx)[..], [TurnEvent::Outline(items)] if items.len() == 2));
    assert!(r.says("tr. 4", cx) && r.says("tr. 5", cx));
    assert_eq!(r.ai.at.get(), Some(PageIx(0)), "chỗ đang đọc");
    assert_eq!(r.ai.calls(), 0);
    r.ai.set(AiState::Ready);
    r.app().settle(cx);
    // Bấm một mục thì tới trang đó, thẻ còn nguyên
    r.w.press_button(("outline", 1usize), cx);
    let view = r.seen.borrow().as_ref().unwrap().upgrade().unwrap();
    let page = r.app().on(cx, |_, cx| view.read(cx).page());
    assert_eq!(page, PageIx(4));
    assert!(r.has("ai-card", cx) && r.has("sum-up", cx));
    // Viết ý chính rồi gửi: bản tóm tắt hiện dưới lời đó
    let input = r.card(cx, |c| c.input().clone()).unwrap();
    r.app().on(cx, |window, cx| {
        input.update(cx, |input, cx| input.focus(window, cx))
    });
    r.app().typed("Là trung bình khi biết Y", cx);
    r.app().press("enter", cx);
    let (said, outcome) = r.turn(cx);
    assert_eq!(said.as_deref(), Some("Là trung bình khi biết Y"));
    assert_eq!(outcome, Some(Outcome::Answered));
    assert_eq!(r.sources(cx), [(3, true), (3, true)]);
    let words = r.app().on(cx, |_, cx| input.read(cx).value().to_string());
    assert_eq!(words, "", "ý đã gửi thì ô viết trống");
    // Lưu lời của mình, không phải lời của AI
    r.w.press_button("rewrite", cx);
    let text = r.w.text(cx);
    assert!(text.contains("Là trung bình khi biết Y"), "{text}");
    assert!(
        text.contains("> [Giáo trình Xác suất, tr. 4](zbook://"),
        "{text}"
    );
    assert!(!text.contains("Giá trị đó đổi theo Y"), "{text}");
}

#[gpui::test]
fn a_summary_never_reads_unread_pages_by_itself(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![(Op::Summary, SUMMARY); 2]), cx);
    r.ai.shelf.put(3, false, PAGE);
    r.ask(SUM_UP, cx);
    r.app().typed("ý của tôi", cx);
    r.w.press_button("sum-up", cx);
    assert_eq!(r.ai.calls(), 0);
    let gate = ["open-unread", "ask-anyway", "learned"];
    assert!(gate.iter().all(|id| r.has(*id, cx)) && !r.has("write-guess", cx));
    assert_eq!(r.logged()[1..], [("summary", "again", "gated")]);
    r.w.press_button("ask-anyway", cx);
    assert_eq!(r.sources(cx), [(3, false), (3, false)]);
    {
        let log = r.ai.log.borrow();
        let (gated, told) = (&log[1], &log[2]);
        assert!(gated.pages.is_empty() && !told.pages[0].is_read);
        assert_eq!(told.input.as_deref(), Some("ý của tôi"));
    }
    assert_eq!(
        r.turn(cx).0.as_deref(),
        Some("ý của tôi"),
        "chữ đã gõ không mất"
    );

    // Một phần đã đọc: chỉ tóm tắt phần đó, và nói ra phần bỏ lại
    r.ai.shelf.put(4, true, PAGE);
    r.w.press_button("edit-question", cx);
    r.app().typed(SUM_UP, cx);
    r.app().press("enter", cx);
    r.w.press_button("sum-up", cx);
    assert_eq!(r.sources(cx), [(4, true), (4, true)]);
    assert!(r.has("ask-anyway", cx));
}

#[gpui::test]
fn a_part_too_long_for_the_model_stays_an_outline(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![]), cx);
    let long = format!("Mục dài\n{}", "Câu này lặp lại nhiều lần. ".repeat(300));
    r.ai.shelf.put(3, true, &long);
    r.ask(SUM_UP, cx);
    assert_eq!(r.ai.calls(), 0);
    // Nói ngay, không mời viết ý chính rồi mới báo
    assert_eq!(r.turn(cx).1, Some(Outcome::TooLong));
    assert!(matches!(&r.lines(cx)[..], [TurnEvent::Outline(_)]));
    assert!(!r.has("sum-up", cx) && !r.has("send", cx) && r.has("edit-question", cx));
    // Câu sau là câu hỏi thường: ô viết và các nút trở lại như cũ
    r.w.press_button("edit-question", cx);
    r.app().typed("Martingale là gì?", cx);
    r.app().press("enter", cx);
    assert!(r.lines(cx).is_empty() || !r.has("sum-up", cx));
}

#[gpui::test]
fn summing_up_a_selection_needs_no_gate(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![(Op::Summary, SUMMARY)]), cx);
    sweep(r.app(), 0, 7, cx);
    r.ask("Tóm tắt đoạn này", cx);
    assert!(r.has("sum-up", cx) && !r.has(("outline", 0usize), cx));
    r.w.press_button("sum-up", cx);
    assert_eq!(r.turn(cx).1, Some(Outcome::Answered));
    assert_eq!(r.ai.calls(), 1);
}

#[gpui::test]
fn a_question_the_project_cannot_answer(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![]), cx);
    r.ask("Martingale là gì?", cx);
    assert_eq!(r.ai.calls(), 0);
    assert!(r.says("Tìm “Martingale”", cx));
    // Esc khi đang sửa câu hỏi thì về lại câu cũ, Esc lần nữa mới thu thẻ
    r.w.press_button("edit-question", cx);
    assert!(!r.has("search-instead", cx));
    r.app().press("escape", cx);
    assert!(r.has("search-instead", cx));
    r.w.press_button("search-instead", cx);
    let notice = r.app().on(cx, |_, cx| {
        let side = r.app().shell.read(cx).sidebar.read(cx);
        side.search_panel()?.read(cx).notice_text()
    });
    assert!(notice.is_some(), "bảng tìm đã mở với từ khóa");
    // Bàn phím đang ở ô tìm: Ctrl+J đưa nó về thẻ, không thu thẻ
    r.app().press("ctrl-j", cx);
    assert!(r.has("ai-card", cx));
    r.app().press("escape", cx);
    assert!(!r.has("ai-card", cx));
}

#[gpui::test]
fn ctrl_j_works_from_the_note_and_about_a_selection(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    // Đang ở ghi chú: thẻ mở ở PDF bên cạnh
    r.app().act(actions::FocusRightPane, cx);
    let note = r.w.text(cx);
    r.app().press("ctrl-j", cx);
    assert!(r.has("ai-card", cx));
    r.app().typed("nháp", cx);
    assert_eq!(r.w.text(cx), note, "chữ không được rơi vào ghi chú");
    r.app().press("ctrl-a", cx);
    r.app().press("backspace", cx);
    // Đang chọn một đoạn: câu hỏi là về đoạn đó, không tìm và không qua cổng
    sweep(r.app(), 0, 7, cx);
    r.ask("Ý này nghĩa là gì?", cx);
    assert!(r.asks(cx).is_some());
    let asked = r.ai.llm.requests()[0].user().to_owned();
    assert!(asked.contains("Ý này nghĩa là gì?"), "{asked}");
    // Không có AI thì phím này không làm gì
    r.ai.set(AiState::Off);
    r.app().settle(cx);
    r.app().press("ctrl-j", cx);
    assert!(!r.has("ai-card", cx) && !r.has("ask-typed", cx));
}

fn value(r: &Reading, cx: &mut TestAppContext) -> String {
    let words = r.card(cx, |c| c.input().clone()).unwrap();
    r.app().on(cx, |_, cx| words.read(cx).value().to_string())
}

#[gpui::test]
fn blank_lines_in_front_do_not_shift_the_fix(cx: &mut TestAppContext) {
    let r = reading(
        Ai::new(vec![
            (Op::KeyPoints, POINTS),
            (Op::CheckClaims, TWO),
            (Op::CheckCoverage, COVERED),
        ]),
        cx,
    );
    r.open(0, "check", cx);
    r.app().press("enter", cx);
    r.app().press("enter", cx);
    r.app().typed(SAID, cx);
    r.app().press("ctrl-enter", cx);
    r.w.press_button("fix", cx);
    r.app().typed("đại lượng đổi theo Y", cx);
    let fixed = SAID.replace("con số cố định", "đại lượng đổi theo Y");
    assert_eq!(value(&r, cx).trim(), fixed);
}

#[gpui::test]
fn saving_while_editing_takes_the_words_in_the_box(cx: &mut TestAppContext) {
    let r = reading(
        Ai::new(vec![
            (Op::KeyPoints, POINTS),
            (Op::CheckClaims, TWO),
            (Op::CheckCoverage, COVERED),
        ]),
        cx,
    );
    r.open(0, "check", cx);
    r.app().typed(SAID, cx);
    r.app().press("ctrl-enter", cx);
    r.w.press_button("fix", cx);
    r.app().typed("đại lượng đổi theo Y", cx);
    let shown = value(&r, cx);
    r.w.press_button("more", cx);
    r.app().press("enter", cx);
    let text = r.w.text(cx);
    assert!(text.contains(&shown), "ô đang có: {shown}\nghi chú: {text}");
}

#[gpui::test]
fn asking_anyway_keeps_the_draft(cx: &mut TestAppContext) {
    let mut replies = first_turn();
    replies.extend(first_turn());
    let r = reading(Ai::new(replies), cx);
    r.ai.shelf.put(3, true, PAGE);
    r.ai.shelf.put(299, false, PAGE);
    r.ask(QUESTION, cx);
    r.app().typed("câu trả lời dài đang viết dở", cx);
    r.w.press_button("ask-anyway", cx);
    assert_eq!(value(&r, cx), "câu trả lời dài đang viết dở");
}

#[gpui::test]
fn writing_a_guess_starts_from_the_draft(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    r.ai.shelf.put(3, true, PAGE);
    r.ai.shelf.put(299, false, PAGE);
    r.ask(QUESTION, cx);
    r.app().typed("câu trả lời dài đang viết dở", cx);
    r.w.press_button("write-guess", cx);
    assert_eq!(value(&r, cx), "câu trả lời dài đang viết dở");
}

#[gpui::test]
fn ctrl_j_on_a_selection_keeps_an_unfinished_question(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    r.ai.shelf.put(3, true, PAGE);
    r.ask(QUESTION, cx);
    r.app().typed("câu trả lời dài đang viết dở", cx);
    r.app().press("escape", cx);
    sweep(r.app(), 0, 7, cx);
    r.app().press("ctrl-j", cx);
    r.app().press("escape", cx);
    r.app().press("ctrl-j", cx);
    assert_eq!(value(&r, cx), "câu trả lời dài đang viết dở");
}

#[gpui::test]
fn a_draft_follows_the_explanation_into_the_note(cx: &mut TestAppContext) {
    let mut replies = first_turn();
    replies.extend([
        (Op::AskSmaller, SMALLER),
        (Op::LeakCheck, SAFE),
        (Op::AskExplain, EXPLAIN),
    ]);
    let r = reading(Ai::new(replies), cx);
    r.open(0, "ask", cx);
    r.w.press_button("more-hint", cx);
    r.app().typed("câu trả lời dài đang viết dở", cx);
    r.w.press_button("explain", cx);
    assert_eq!(value(&r, cx), "câu trả lời dài đang viết dở");
    r.w.press_button("rewrite", cx);
    assert!(r.w.text(cx).contains("câu trả lời dài đang viết dở"));
}

#[gpui::test]
fn turning_ai_off_gives_the_keyboard_back_to_the_page(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    r.open(0, "ask", cx);
    r.app().act(actions::OpenSettings, cx);
    r.app().press("down", cx);
    r.app().on(cx, |window, cx| window.click("use-ai", cx));
    r.app().settle(cx);
    r.app().press("escape", cx);
    assert!(!r.has("ai-card", cx) && !r.has("use-ai", cx));
    let page = |cx: &mut TestAppContext| {
        let view = r.seen.borrow().as_ref().unwrap().upgrade().unwrap();
        r.app().on(cx, |_, cx| view.read(cx).page())
    };
    let before = page(cx);
    r.app().press("end", cx);
    assert_ne!(page(cx), before);
}

#[gpui::test]
fn learned_marks_only_the_pages_shown(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    for page in 290..302 {
        r.ai.shelf.put(page, false, PAGE);
    }
    r.ask(QUESTION, cx);
    let chips = (0..12usize)
        .filter(|i| r.app().on(cx, |w, _| w.try_find(("unread", *i)).is_some()))
        .count();
    r.w.press_button("learned", cx);
    let read = r.app().on(cx, |_, cx| {
        let library = r.app().shell.read(cx).models.library.read(cx);
        let read = &library.pdf(DocId(1)).unwrap().read;
        (290..302u32)
            .filter(|p| read.iter().any(|pages| pages.contains(p)))
            .count()
    });
    assert_eq!(
        read, chips,
        "số trang bị đánh dấu so với số trang đã cho xem"
    );
}

#[gpui::test]
fn a_passage_read_only_in_part_is_never_checked(cx: &mut TestAppContext) {
    let ai = Ai::new(first_turn());
    ai.cut.set(true);
    let r = reading(ai, cx);
    r.open(0, "check", cx);
    r.app().typed(SAID, cx);
    r.app().press("ctrl-enter", cx);
    assert_eq!((r.ai.calls(), value(&r, cx).as_str()), (0, SAID));
    // Hỏi thì vẫn hỏi được phần đầu
    r.app().press("escape", cx);
    r.open(0, "ask", cx);
    assert!(r.asks(cx).is_some());
}

#[gpui::test]
fn the_idea_goes_along_when_more_pages_are_read(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![(Op::Summary, SUMMARY); 2]), cx);
    r.ai.shelf.put(3, true, PAGE);
    r.ai.shelf.put(4, false, PAGE);
    r.ask(SUM_UP, cx);
    r.app().typed("ý của tôi", cx);
    r.app().press("enter", cx);
    assert_eq!(r.turn(cx).0.as_deref(), Some("ý của tôi"));
    assert!(r.has("ask-anyway", cx));
    r.w.press_button("ask-anyway", cx);
    assert_eq!(r.ai.calls(), 2);
    assert_eq!(
        r.turn(cx).0.as_deref(),
        Some("ý của tôi"),
        "widened summary lost the idea"
    );
}

/// Ý đã viết, nhưng phần cần tóm tắt dài quá nên thẻ chỉ có dàn ý.
fn idea_for_a_long_part(cx: &mut TestAppContext) -> Reading {
    let long = "Câu này lặp lại nhiều lần. ".repeat(300);
    // Chỉ quá dài khi đọc cả trang chưa đọc
    let r = reading(Ai::new(vec![(Op::Summary, SUMMARY)]), cx);
    r.ai.shelf.put(3, true, PAGE);
    r.ai.shelf.put(4, false, &long);
    *r.ai.headings.borrow_mut() = vec!["ky vong".into()];
    r.ask(SUM_UP, cx);
    r.app().typed("ý của tôi", cx);
    r.app().press("enter", cx);
    r.w.press_button("ask-anyway", cx);
    let (said, outcome) = r.turn(cx);
    assert_eq!(
        (said.as_deref(), outcome),
        (Some("ý của tôi"), Some(Outcome::TooLong))
    );
    r
}

#[gpui::test]
fn an_idea_for_a_part_that_is_too_long_can_be_kept(cx: &mut TestAppContext) {
    let r = idea_for_a_long_part(cx);
    r.w.press_button("rewrite", cx);
    r.app().settle(cx);
    let note = r.w.text(cx);
    assert!(
        note.contains("Đoạn vừa trích.") && note.contains("ý của tôi"),
        "{note}"
    );
}

/// Dùng bản mới của file, có chữ là `text`.
fn swap(r: &Reading, text: &str, cx: &mut TestAppContext) {
    status(r.app(), DocStatus::Changed, cx);
    *r.pages.text.borrow_mut() = Some(text.into());
    r.w.press_button("use-new", cx);
    r.app().settle(cx);
    assert!(r.card(cx, |_| ()).is_none(), "thẻ thu lại");
}

/// Trang trong bản mới có thể đã là mục khác: không gắn lời người học vào một dòng không liên quan.
#[gpui::test]
fn an_idea_is_not_tied_to_a_line_of_another_version(cx: &mut TestAppContext) {
    let r = idea_for_a_long_part(cx);
    swap(&r, "chuong khac han ve ma tran", cx);
    r.app().press("ctrl-j", cx);
    r.w.press_button("rewrite", cx);
    r.app().settle(cx);
    assert!(!r.w.text(cx).contains("Đoạn vừa trích."));
    assert_eq!(r.turn(cx).0.as_deref(), Some("ý của tôi"));
}

/// Bấm chấm của thẻ đầu tiên đang thu.
fn reopen(r: &Reading, cx: &mut TestAppContext) {
    let dot = (r.app()).on(cx, |window, _| {
        window.find(("card-dot", 0usize)).bounds().center()
    });
    r.app().click(dot, ClickOptions::default(), cx);
}

#[gpui::test]
fn a_card_quotes_its_passage_where_the_new_file_has_it(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![(Op::Summary, SUMMARY)]), cx);
    sweep(r.app(), 0, 7, cx);
    r.ask("Tóm tắt đoạn này", cx);
    r.app().typed("ý của tôi", cx);
    r.app().press("enter", cx);
    assert_eq!(r.turn(cx).1, Some(Outcome::Answered));

    swap(&r, "thêm\nky vong co dieu kien", cx);
    r.app().press("ctrl-j", cx);
    r.w.press_button("rewrite", cx);
    r.app().settle(cx);
    let note = r.w.text(cx);
    assert!(note.contains("s=5&e=12"), "{note}");
    assert!(note.contains("ý của tôi"));
}

#[gpui::test]
fn a_card_whose_passage_is_gone_keeps_the_words(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![(Op::Summary, SUMMARY)]), cx);
    sweep(r.app(), 0, 7, cx);
    r.ask("Tóm tắt đoạn này", cx);
    r.app().typed("ý của tôi", cx);
    r.app().press("enter", cx);

    swap(&r, "chương này đã viết lại", cx);
    let before = r.w.text(cx);
    r.app().press("ctrl-j", cx);
    r.w.press_button("rewrite", cx);
    r.app().settle(cx);
    assert_eq!(r.w.text(cx), before, "không trích nhầm đoạn khác");
    assert_eq!(r.turn(cx).0.as_deref(), Some("ý của tôi"), "thẻ vẫn mở");
}

#[gpui::test]
fn a_card_can_be_reopened_when_the_new_page_has_no_text(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    r.open(0, "ask", cx);
    r.app().typed("đang nghĩ dở", cx);
    let input = r.card(cx, |c| c.input().clone()).unwrap();
    swap(&r, "", cx);
    r.app().press("home", cx);
    reopen(&r, cx);
    let words = r.app().on(cx, |_, cx| input.read(cx).value().to_string());
    assert_eq!(words, "đang nghĩ dở");
}

#[gpui::test]
fn a_summary_never_switches_to_another_part(cx: &mut TestAppContext) {
    let r = reading(Ai::new(vec![(Op::Summary, SUMMARY); 3]), cx);
    r.ai.shelf
        .put(3, true, "CHƯƠNG KHÁC HẲN nói về ma trận nghịch đảo.");
    sweep(r.app(), 0, 7, cx);
    r.ask("Tóm tắt đoạn này", cx);
    let first = r.ai.llm.requests().len();
    swap(&r, "chương này đã viết lại", cx);
    r.app().press("ctrl-j", cx);
    r.app().typed("ý của tôi", cx);
    r.app().press("enter", cx);
    r.app().settle(cx);
    let asked = r.ai.llm.requests();
    assert!(asked.len() > first, "nút tóm tắt phải còn chạy");
    assert!(!format!("{asked:?}").contains("ma trận"));
}

/// Đoạn đã mất thì lần diễn đạt không có chỗ nào để ghi, và người học phải biết điều đó.
#[gpui::test]
fn a_check_on_a_lost_passage_says_it_is_not_recorded(cx: &mut TestAppContext) {
    for gone in [false, true] {
        let turns = vec![
            (Op::KeyPoints, POINTS),
            (Op::CheckClaims, BOTH),
            (Op::CheckCoverage, COVERED),
        ];
        let r = reading(Ai::new(turns), cx);
        r.open(0, "check", cx);
        if gone {
            swap(&r, "chương này đã viết lại", cx);
            r.app().press("home", cx);
            reopen(&r, cx);
        }
        r.app().service.forget_calls();
        r.app().typed(SAID, cx);
        r.app().press("ctrl-enter", cx);
        r.app().settle(cx);
        let saved = (r.app().service.calls()).contains(&"save_attempt".to_owned());
        assert_eq!((saved, r.has("card-gone", cx)), (!gone, gone));
    }
}
