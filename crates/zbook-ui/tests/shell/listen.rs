//! Nghe sách: trình nghe trên trang PDF, Cài đặt giọng đọc, hộp xuất, với giọng giả.

use crate::ai::{Ai, Reading, first_turn, reading};
use crate::harness::Zbook;
use crate::pdf::{LINE, on_first_page, press_button, seen, sees, sweep};
use anyhow::Result;
use gpui::{App, Task, TestAppContext, point, px};
use gpui_kit::test::{ClickOptions, TestWindowExt};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zbook_core::DocId;
use zbook_ui::actions::*;
use zbook_ui::ai::{Download, Loading};
use zbook_ui::listen::*;
use zbook_ui::strings as s;
use zbook_ui::views::settings::Section;
use zbook_ui::views::shell::PopupKind;

const BOOK: DocId = DocId(1);

/// Một cuốn đang mở: test đặt trạng thái, và xem lại các lệnh đã nhận.
pub struct Tape {
    view: Mutex<View>,
    sent: Mutex<Vec<Command>>,
    say: flume::Sender<()>,
    hear: flume::Receiver<()>,
}

impl Talk for Tape {
    fn send(&self, command: Command) {
        self.sent.lock().unwrap().push(command);
    }

    fn view(&self) -> View {
        self.view.lock().unwrap().clone()
    }

    fn changes(&self) -> flume::Receiver<()> {
        self.hear.clone()
    }
}

impl Tape {
    pub fn set(&self, change: impl FnOnce(&mut View)) {
        let mut view = self.view.lock().unwrap();
        change(&mut view);
        view.wanted = matches!(
            view.phase,
            Phase::Playing | Phase::Preparing { .. } | Phase::Opening(..)
        );
        drop(view);
        self.say.send(()).unwrap();
    }

    fn take(&self) -> Vec<Command> {
        std::mem::take(&mut self.sent.lock().unwrap())
    }

    fn took(&self) -> String {
        let one = |c: Command| match c {
            Command::Listen { page, char } => format!("listen {page}:{char}"),
            Command::Rate(rate) => format!("rate {rate}"),
            Command::Skip(by) => format!("skip {by}"),
            Command::Voice(_) => "voice".into(),
            Command::Export(_) => "export".into(),
            Command::Yield(on) => format!("yield {on}"),
            other => format!("{other:?}").to_lowercase(),
        };
        let all: Vec<_> = self.take().into_iter().map(one).collect();
        all.join(", ")
    }
}

pub struct Voice {
    info: RefCell<VoiceInfo>,
    say: flume::Sender<()>,
    hear: flume::Receiver<()>,
    tapes: RefCell<Vec<Arc<Tape>>>,
    /// Những việc giao diện đã nhờ.
    asked: RefCell<Vec<String>>,
}

impl Voice {
    pub fn new() -> Rc<Self> {
        let (say, hear) = flume::unbounded();
        Rc::new(Self {
            info: RefCell::new(VoiceInfo {
                state: VoiceState::Ready,
                words: true,
                reader: readers()[0].id.clone(),
                english_reader: english_readers()[0].id.clone(),
                rate: 1.0,
                ..VoiceInfo::default()
            }),
            say,
            hear,
            tapes: RefCell::default(),
            asked: RefCell::default(),
        })
    }

    fn change(&self, how: impl FnOnce(&mut VoiceInfo)) {
        how(&mut self.info.borrow_mut());
        self.say.send(()).unwrap();
    }

    fn tape(&self) -> Arc<Tape> {
        self.tapes.borrow().last().expect("đã mở sách").clone()
    }

    fn note(&self, what: impl Into<String>) {
        self.asked.borrow_mut().push(what.into());
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.borrow_mut())
    }

    /// Trình nghe còn giữ cuốn này không.
    fn held(&self) -> bool {
        Arc::strong_count(self.tapes.borrow().last().expect("đã mở sách")) > 1
    }
}

pub struct Shared(pub Rc<Voice>);

impl ListenService for Shared {
    fn info(&self) -> VoiceInfo {
        self.0.info.borrow().clone()
    }

    fn changes(&self) -> Option<flume::Receiver<()>> {
        Some(self.0.hear.clone())
    }

    fn open(&self, _: DocId) -> Arc<dyn Talk + Send + Sync> {
        let (say, hear) = flume::unbounded();
        let tape = Arc::new(Tape {
            view: Mutex::default(),
            sent: Mutex::default(),
            say,
            hear,
        });
        self.0.tapes.borrow_mut().push(tape.clone());
        tape
    }

    fn download(&self, kit: Kit) {
        self.0.note(format!("download {}", kit.id()));
    }

    fn pause_download(&self) {
        self.0.note("pause");
    }

    fn drop_download(&self, kit: Kit) {
        self.0.note(format!("drop {}", kit.id()));
    }

    fn remove(&self, kit: Kit, _: &App) -> Task<Result<()>> {
        self.0.note(format!("remove {}", kit.id()));
        Task::ready(Ok(()))
    }

    fn set_reader(&self, id: &str) {
        self.0.change(|i| match any_reader(id).is_english() {
            true => i.english_reader = id.into(),
            false => i.reader = id.into(),
        });
    }

    fn set_rate(&self, rate: f64) {
        self.0.change(|i| i.rate = rate);
    }

    fn set_paint(&self, paint: Paint) {
        self.0.change(|i| i.paint = paint);
    }

    fn sample(&self, id: Option<&str>) {
        self.0.change(|i| i.sample = id.map(Into::into));
    }

    fn set_hungry(&self, on: bool) {
        self.0.note(format!("hungry {on}"));
    }

    fn cover(&self, _: DocId, _: &App) -> Task<Option<Vec<u8>>> {
        Task::ready(Some(vec![1]))
    }

    fn space(&self, _: Option<DocId>, _: &App) -> Task<u64> {
        Task::ready(5_000_000)
    }

    fn clear(&self, doc: Option<DocId>, _: &App) -> Task<Result<()>> {
        let left = self
            .0
            .tapes
            .borrow()
            .iter()
            .any(|t| Arc::strong_count(t) > 1);
        self.0.note(format!("clear {:?} {left}", doc.map(|d| d.0)));
        Task::ready(Ok(()))
    }
}

fn start(cx: &mut TestAppContext) -> Reading {
    reading(Ai::new(first_turn()), cx)
}

/// Dòng thứ `line` của một trang thành một câu.
fn sentence(page: u32, line: u32) -> Option<Arc<Sentence>> {
    let mut at = line * (LINE.len() as u32 + 1);
    let words = LINE.split(' ').map(|w| {
        let from = at;
        at += w.len() as u32 + 1;
        Word {
            text: w.into(),
            spans: vec![Span {
                page,
                chars: from..from + w.len() as u32,
            }],
        }
    });
    Some(Arc::new(Sentence {
        words: words.collect(),
        pause: Pause::Sentence,
        head: 0,
    }))
}

fn play(tape: &Tape, page: u32, line: u32) {
    tape.set(|v| {
        v.phase = Phase::Playing;
        v.rate = 1.0;
        v.sentence = sentence(page, line);
        v.words = Some(0..=0);
        v.section = (12.0, 40.0, 95.0);
    });
}

fn has(app: &Zbook, id: &'static str, cx: &mut TestAppContext) -> bool {
    app.on(cx, |window, _| window.try_find(id).is_some())
}

#[gpui::test]
fn without_a_voice_the_button_leads_to_the_download(cx: &mut TestAppContext) {
    let r = start(cx);
    let app = r.app();
    r.voice
        .change(|i| (i.state, i.words) = (VoiceState::NoVoice, false));
    app.settle(cx);
    press_button(app, "listen", cx);
    let at = app.on(cx, |_, cx| {
        let shell = app.shell.read(cx);
        (shell.popup_kind(), shell.models.prefs.read(cx).section)
    });
    assert_eq!(at, (Some(PopupKind::Settings), Section::Voice));
    assert!(!has(app, "readers", cx));
    press_button(app, ("get-kit", 0usize), cx);
    let load = |state| {
        r.voice.change(|i| {
            i.downloads = vec![Download {
                id: Kit::Voice.id().into(),
                got: 100_000_000,
                total: Kit::Voice.size(),
                state,
            }]
        });
        r.app().settle(cx);
    };
    let mut load = load;
    load(Loading::Running { rate: None });
    press_button(app, ("pause-model", 0usize), cx);
    r.voice.change(|i| i.downloads[0].state = Loading::Paused);
    app.settle(cx);
    press_button(app, ("get-model", 0usize), cx);
    press_button(app, ("drop-model", 0usize), cx);
    assert_eq!(
        r.voice.asked(),
        ["download voice", "pause", "download voice", "drop voice"]
    );
    // Bản cài thiếu thư viện thì không mời gọi gì
    app.press("escape", cx);
    r.voice.change(|i| i.state = VoiceState::NoRuntime);
    app.settle(cx);
    assert!(!has(app, "listen", cx));
}

#[gpui::test]
fn the_player_sends_what_the_buttons_say(cx: &mut TestAppContext) {
    let r = start(cx);
    let app = r.app();
    assert!(!has(app, "player", cx));
    press_button(app, "listen", cx);
    let tape = r.voice.tape();
    assert_eq!(tape.took(), "listen 0:0");
    assert!(has(app, "player", cx));
    play(&tape, 0, 0);
    app.settle(cx);
    assert!(r.says("0:12 / 1:35", cx));
    for id in ["listen-play", "listen-back", "listen-next"] {
        press_button(app, id, cx);
    }
    tape.set(|v| v.phase = Phase::Paused);
    app.settle(cx);
    app.press("ctrl-shift-l", cx);
    app.act(ListenRate(150), cx);
    assert_eq!(tape.took(), "pause, skip -1, skip 1, play, rate 1.5");
    assert_eq!(r.voice.info.borrow().rate, 1.5);

    // Phải chờ lâu thì nói bao lâu, và cho nghe luôn
    tape.set(|v| {
        v.phase = Phase::Preparing {
            seconds: Some(200.0),
        }
    });
    app.settle(cx);
    press_button(app, "listen-anyway", cx);
    tape.set(|v| v.phase = Phase::Preparing { seconds: Some(5.0) });
    app.settle(cx);
    assert!(!has(app, "listen-anyway", cx));
    assert_eq!(tape.took(), "playanyway");

    // Phần sẵn có sắp hết thì việc nền nhường máy, đóng trình nghe thì thôi
    tape.set(|v| v.hungry = true);
    app.settle(cx);
    drop(tape);
    press_button(app, "listen-close", cx);
    assert!(!has(app, "player", cx) && !r.voice.held());
    assert_eq!(r.voice.asked(), ["hungry true", "hungry false"]);
}

#[gpui::test]
fn a_book_that_cannot_be_opened_says_why_and_is_opened_again(cx: &mut TestAppContext) {
    let r = start(cx);
    let app = r.app();
    sweep(app, 3, 7, cx);
    app.press("ctrl-shift-l", cx);
    let tape = r.voice.tape();
    let from = tape.took();
    tape.set(|v| {
        v.phase = Phase::Fault(s::LISTEN_NO_FILE.into());
        v.dead = true;
    });
    app.settle(cx);
    assert!(r.says(&s::listen_broken(s::LISTEN_NO_FILE), cx));
    press_button(app, "listen-play", cx);
    // Sách cũ bỏ đi, sách mới nghe từ đúng chỗ đó
    assert_eq!(tape.took(), "");
    assert_eq!(r.voice.tapes.borrow().len(), 2);
    assert_eq!(r.voice.tape().took(), from);
}

#[gpui::test]
fn listening_starts_at_the_selection_or_at_the_clicked_sentence(cx: &mut TestAppContext) {
    let r = start(cx);
    let app = r.app();
    sweep(app, 3, 7, cx);
    app.press("ctrl-shift-l", cx);
    let tape = r.voice.tape();
    let row = LINE.len() + 1;
    assert_eq!(tape.took(), format!("listen 0:{}", 3 * row));
    play(&tape, 0, 3);
    app.settle(cx);
    app.press("home", cx);
    let at = on_first_page(app, 0.301, 0.12 + 0.08, cx);
    app.click(at, ClickOptions::default(), cx);
    assert_eq!(tape.took(), format!("listen 0:{}", row + 5));
    // Bấm vào lề hay bôi đen thì không nhảy
    let margin = on_first_page(app, 0.03, 0.3, cx);
    app.click(margin, ClickOptions::default(), cx);
    sweep(app, 1, 7, cx);
    assert_eq!(tape.took(), "");
    app.act(CloseTab, cx);
    drop(tape);
    assert!(!r.voice.held(), "đóng tab thì thôi đọc");
}

#[gpui::test]
fn the_page_follows_the_voice_until_the_reader_scrolls_away(cx: &mut TestAppContext) {
    let r = start(cx);
    let app = r.app();
    app.press("ctrl-shift-l", cx);
    let tape = r.voice.tape();
    let row = LINE.len() + 1;
    for (page, line) in [(0, 9), (1, 2), (30, 5), (31, 0)] {
        play(&tape, page, line);
        app.settle(cx);
        assert!(sees(app, page, line as usize * row, cx), "{page} {line}");
    }
    // Từ kế tiếp trong vùng nhìn thì trang đứng yên
    let before = seen(app, cx);
    play(&tape, 31, 1);
    app.settle(cx);
    assert_eq!(seen(app, cx), before);

    app.press("home", cx);
    play(&tape, 31, 2);
    app.settle(cx);
    assert!(sees(app, 0, 0, cx));
    press_button(app, "listen-here", cx);
    assert!(sees(app, 31, 2 * row, cx));
    assert!(!has(app, "listen-here", cx));
    // Người dùng cuộn tới đúng chỗ giọng đang đọc thì trang lại chạy theo
    app.press("home", cx);
    play(&tape, 0, 1);
    app.settle(cx);
    play(&tape, 4, 3);
    app.settle(cx);
    assert!(sees(app, 4, 3 * row, cx));
}

#[gpui::test]
fn an_ai_card_pauses_the_voice(cx: &mut TestAppContext) {
    let r = start(cx);
    let app = r.app();
    app.press("ctrl-shift-l", cx);
    let tape = r.voice.tape();
    play(&tape, 0, 0);
    app.settle(cx);
    tape.take();
    app.act(AskTyped, cx);
    assert!(r.card(cx, |_| ()).is_some());
    assert_eq!(tape.took(), "pause");
    tape.set(|v| v.phase = Phase::Paused);
    app.settle(cx);
    app.press("escape", cx);
    assert!(r.card(cx, |_| ()).is_none());
    assert_eq!(tape.took(), "play");
}

#[gpui::test]
fn heard_pages_reach_the_reading_progress(cx: &mut TestAppContext) {
    let r = start(cx);
    let app = r.app();
    app.press("ctrl-shift-l", cx);
    let read = |cx: &mut TestAppContext| {
        app.on(cx, |_, cx| {
            let library = app.shell.read(cx).models.library.read(cx);
            library.pdf(BOOK).unwrap().read.clone()
        })
    };
    let page = 300;
    assert!(!read(cx).iter().any(|run| run.contains(&page)));
    // Để chỗ đang đọc được ghi xong trước đã
    let wait = |cx: &mut TestAppContext| {
        cx.executor().advance_clock(Duration::from_secs(3));
        app.settle(cx);
    };
    wait(cx);
    r.voice.tape().set(|v| v.heard = Arc::new(vec![page]));
    wait(cx);
    assert!(read(cx).iter().any(|run| run.contains(&page)));
}

#[gpui::test]
fn a_book_is_exported_from_its_dialog(cx: &mut TestAppContext) {
    let r = start(cx);
    let app = r.app();
    app.act(ExportBook(BOOK), cx);
    let tape = r.voice.tape();
    tape.set(|v| v.phase = Phase::Opening(3, 420));
    app.settle(cx);
    // Chưa biết các chương thì chưa cho xuất
    press_button(app, "export", cx);
    assert!(!cx.did_prompt_for_new_path());
    let chapter = |title: &str, page| Chapter {
        title: title.into(),
        page,
    };
    tape.set(|v| {
        v.phase = Phase::Idle;
        v.chapters = Arc::new(vec![chapter("Chương 1", 0), chapter("Chương 2", 40)]);
    });
    app.settle(cx);
    press_button(app, ("export-part", 1usize), cx);
    press_button(app, "export", cx);
    cx.simulate_new_path_selection(|_| Some(PathBuf::from("/nhac/xs")));
    app.settle(cx);
    let sent = tape.take();
    let [Command::Export(job)] = &sent[..] else {
        panic!("{sent:?}");
    };
    assert_eq!((job.pages.clone(), job.chapter), (0..41, Some(0)));
    assert_eq!(job.title, "Giáo trình Xác suất, Chương 1");
    assert_eq!(job.target, Target::Book("/nhac/xs.m4b".into()));
    assert!(job.cover.is_some());

    // Hộp đóng rồi, việc xuất vẫn chạy và hiện ở nút trạng thái
    tape.set(|v| v.export = Some(Exporting::Working(Step::Sentences(1, 2, 3.0))));
    app.settle(cx);
    assert!(r.says(&s::light(s::VOICE, "đang xuất sách nói 55%"), cx));
    tape.set(|v| {
        v.export = Some(Exporting::Done(Report {
            files: vec!["/nhac/xs.m4b".into()],
            seconds: 60.0,
            chapters: 1,
            broken: Vec::new(),
        }))
    });
    app.settle(cx);
    let (text, button) = app.toast(cx).unwrap();
    assert_eq!(text, s::exported("Giáo trình Xác suất", 0));
    assert_eq!(button.as_deref(), Some(s::EXPORT_SHOW));
    drop(tape);
    assert!(!r.voice.held());

    // Mỗi chương một file, rồi dừng giữa chừng
    app.act(ExportBook(BOOK), cx);
    r.voice.tape().set(|v| v.phase = Phase::Idle);
    app.settle(cx);
    press_button(app, "export-many", cx);
    press_button(app, "export", cx);
    cx.simulate_path_prompt_response(|_| Some(vec!["/nhac".into()]));
    app.settle(cx);
    let sent = r.voice.tape().take();
    assert!(
        matches!(&sent[..], [Command::Export(job)]
            if job.target == Target::Tracks("/nhac/Giáo trình Xác suất".into())),
        "{sent:?}"
    );
    assert!(r.voice.held());
    // Nhờ xuất lần nữa thì được báo, không đè lên việc đang chạy
    app.act(ExportBook(BOOK), cx);
    let (text, button) = app.toast(cx).unwrap();
    assert_eq!(text, s::EXPORTING_ALREADY);
    assert_eq!(button.as_deref(), Some(s::STOP_EXPORT));
    assert!(r.voice.held() && !has(app, "export-many", cx));
    app.act(StopExport(BOOK), cx);
    assert!(!r.voice.held());
}

#[gpui::test]
fn readers_paint_and_made_audio_are_set_in_settings(cx: &mut TestAppContext) {
    let r = start(cx);
    let app = r.app();
    app.press("ctrl-shift-l", cx);
    let tape = r.voice.tape();
    tape.take();
    press_button(app, "light-voice", cx);
    press_button(app, ("sample", 1usize), cx);
    assert_eq!(r.voice.info.borrow().sample, Some(readers()[1].id.clone()));
    assert_eq!(r.voice.info.borrow().reader, readers()[0].id);
    press_button(app, ("reader", 1usize), cx);
    assert_eq!(r.voice.info.borrow().reader, readers()[1].id);
    assert_eq!(tape.took(), "pause, voice");

    // Danh sách tiếng Anh chỉ có khi đã tải gói của nó, và chọn ở đó không đụng tới giọng chính
    assert!(!has(app, "english-readers", cx));
    r.voice.change(|i| i.english = true);
    app.settle(cx);
    // Danh sách nằm dưới mép cửa sổ: cuộn cả trang, với chuột ở ngoài danh sách trên
    let place = |id: &'static str, i: usize, cx: &mut TestAppContext| {
        app.on(cx, |window, _| window.find((id, i)).bounds().center())
    };
    let above = place("remove-kit", 0, cx);
    let by = above.y - place("english-sample", 1, cx).y;
    let scroll = |by, cx: &mut TestAppContext| {
        app.on(cx, |window, cx| {
            let wheel = gpui::ScrollEvent {
                position: above,
                delta: gpui::ScrollDelta::Pixels(point(px(0.), by)),
                ..Default::default()
            };
            window.dispatch_event(gpui::PlatformInput::Scroll(wheel), cx)
        });
        app.settle(cx);
    };
    scroll(by, cx);
    let list = english_readers();
    press_button(app, ("english-sample", 1usize), cx);
    assert_eq!(r.voice.info.borrow().sample, Some(list[1].id.clone()));
    press_button(app, ("english-reader", 1usize), cx);
    assert_eq!(r.voice.info.borrow().english_reader, list[1].id);
    assert_eq!(r.voice.info.borrow().reader, readers()[1].id);
    let sent = tape.take();
    let cast = cast(&readers()[1].id, &list[1].id);
    assert!(matches!(&sent[..], [Command::Pause, Command::Voice(c)] if *c == cast));
    scroll(-by, cx);
    app.act(ListenPaint(Paint::Off), cx);
    assert_eq!(r.voice.info.borrow().paint, Paint::Off);

    // Xóa gói thì phải hỏi lại, và sách đang nghe phải buông file ra trước
    press_button(app, ("remove-kit", 0usize), cx);
    assert_eq!(r.voice.asked(), [""; 0]);
    press_button(app, "drop-kit", cx);
    drop(tape);
    assert!(!r.voice.held());
    assert_eq!(r.voice.asked(), ["remove voice"]);
    app.press("escape", cx);
    assert_eq!(r.voice.info.borrow().sample, None);

    app.press("ctrl-shift-l", cx);
    app.act(ClearBook(BOOK), cx);
    press_button(app, ("clear-speech", 0usize), cx);
    press_button(app, "clear", cx);
    assert_eq!(r.voice.asked(), ["clear Some(1) false"]);
}
