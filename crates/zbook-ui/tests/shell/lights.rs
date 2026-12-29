//! Chân sidebar: nút Cài đặt và các nút trạng thái.

use crate::ai::{Ai, first_turn, reading};
use crate::harness::Zbook;
use crate::pdf::press_button;
use gpui::{Bounds, Pixels, TestAppContext};
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use zbook_ui::ai::{AiState, Download, Loading, Speed};
use zbook_ui::fake::{MemoryLibrary, ocr_setup};
use zbook_ui::service::{AppEvent, JobState, Jobs, OcrState};
use zbook_ui::strings as s;
use zbook_ui::theme::tokens::size;
use zbook_ui::views::settings::Section;
use zbook_ui::views::shell::PopupKind;

fn says(app: &Zbook, what: &str, state: &str, cx: &mut TestAppContext) -> bool {
    let label = s::light(what, state);
    app.on(cx, |window, _| window.try_find_by_label(&label).is_some())
}

fn bounds(app: &Zbook, id: &'static str, cx: &mut TestAppContext) -> Bounds<Pixels> {
    app.on(cx, |window, _| window.find(id).bounds())
}

fn has(app: &Zbook, id: &'static str, cx: &mut TestAppContext) -> bool {
    app.on(cx, |window, _| window.try_find(id).is_some())
}

/// Mục đang mở trong Cài đặt, rồi đóng lại.
fn section(app: &Zbook, cx: &mut TestAppContext) -> Section {
    let (open, section) = app.on(cx, |_, cx| {
        let shell = app.shell.read(cx);
        (shell.popup_kind(), shell.models.prefs.read(cx).section)
    });
    assert_eq!(open, Some(PopupKind::Settings));
    app.press("escape", cx);
    section
}

#[gpui::test]
fn each_light_opens_its_own_settings(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    for (id, wanted) in [
        ("light-ai", Section::Ai),
        ("light-ocr", Section::Ocr),
        ("light-voice", Section::Voice),
    ] {
        press_button(r.app(), id, cx);
        assert_eq!(section(r.app(), cx), wanted);
    }
    press_button(r.app(), "side-settings", cx);
    assert_eq!(section(r.app(), cx), Section::Voice);
}

#[gpui::test]
fn the_ai_light_follows_the_model(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    let app = r.app();
    for (state, words) in [
        (AiState::Idle, s::LIGHT_AI_IDLE),
        (AiState::Starting, s::LIGHT_AI_STARTING),
        (AiState::Ready, s::LIGHT_READY),
        (AiState::Failed, s::LIGHT_AI_FAILED),
        (AiState::NoModel, s::LIGHT_AI_NONE),
    ] {
        r.ai.set(state);
        app.settle(cx);
        assert!(says(app, s::AI, words, cx), "{state:?}");
    }
    let mut load = |state: Loading| {
        r.ai.change(|info| {
            info.downloads = vec![Download {
                id: "bolt".into(),
                got: 42,
                total: 100,
                state,
            }]
        });
        r.app().settle(cx);
        let running = says(r.app(), s::AI, &s::light_loading(42), cx);
        (running, says(r.app(), s::AI, s::LIGHT_AI_PARTLY, cx))
    };
    assert_eq!(load(Loading::Running { rate: None }), (true, false));
    assert_eq!(load(Loading::Paused), (false, true));

    r.ai.change(|info| (info.state, info.speed) = (AiState::Ready, Speed::Cpu));
    app.settle(cx);
    assert!(says(app, s::AI, s::LIGHT_AI_SLOW, cx));
    // Tắt AI thì mọi nút AI biến mất, kể cả nút này
    r.ai.set(AiState::Off);
    app.settle(cx);
    assert!(!has(app, "light-ai", cx) && has(app, "light-ocr", cx));
}

/// Vừa cài Tesseract xong thì nút đổi theo, không cần mở lại app.
#[gpui::test]
fn the_ocr_light_turns_on_after_installing(cx: &mut TestAppContext) {
    let library = MemoryLibrary::sample();
    *library.ocr.borrow_mut() = ocr_setup(OcrState::Missing);
    let app = Zbook::with(library, (1440.0, 900.0), cx);
    assert!(says(&app, s::OCR, s::LIGHT_OCR_MISSING, cx));
    // Không có AI trong bản này thì không có nút AI
    assert!(!has(&app, "light-ai", cx));
    *app.service.ocr.borrow_mut() = ocr_setup(OcrState::Ready);
    press_button(&app, "light-ocr", cx);
    press_button(&app, "check-ocr", cx);
    assert_eq!(section(&app, cx), Section::Ocr);
    assert!(says(&app, s::OCR, s::LIGHT_READY, cx));
}

/// Việc nền có dòng riêng ở trên, hàng Cài đặt đứng yên.
#[gpui::test]
fn work_shows_above_and_never_moves_the_settings_row(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    let before = bounds(&app, "side-settings", cx);
    let send = |state: JobState, cx: &mut TestAppContext| {
        app.service.send(AppEvent::Jobs(Jobs {
            state,
            ..Jobs::default()
        }));
        app.settle(cx);
    };
    send(JobState::DiskFull, cx);
    let line = bounds(&app, "jobs", cx);
    assert_eq!(bounds(&app, "side-settings", cx), before);
    assert!(line.bottom() <= before.top());
    // Bảng không che dòng đã mở nó
    press_button(&app, "jobs", cx);
    assert!(bounds(&app, "jobs-panel", cx).bottom() <= line.top());
    app.press("escape", cx);
    send(JobState::default(), cx);
    assert!(!has(&app, "jobs", cx));
    assert_eq!(bounds(&app, "side-settings", cx), before);
}

/// Mọi bề rộng: Cài đặt bên trái, nút trạng thái bên phải, không đè nhau và không tràn.
#[gpui::test]
fn the_row_fits_every_sidebar_width(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    let app = r.app();
    for width in [size::SIDEBAR_MIN, 239.0, 240.0, size::SIDEBAR, 400.0] {
        let handle = bounds(app, "side-handle", cx).center();
        let to = gpui::point(gpui::px(width), handle.y);
        app.drag(handle, to, cx);
        let row =
            ["side-settings", "light-ai", "light-ocr", "light-voice"].map(|id| bounds(app, id, cx));
        for pair in row.windows(2) {
            assert!(pair[0].right() <= pair[1].left(), "{width}: {row:?}");
        }
        assert!(f32::from(row[0].left()) <= 12.0);
        let gap = width - f32::from(row[3].right());
        assert!((0.0..=6.0).contains(&gap), "{width}: {gap}");
    }
}
