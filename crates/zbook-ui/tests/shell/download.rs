//! Tải model: trong Cài đặt, trong thẻ AI, và một dòng ở góc sidebar.

use crate::ai::{Ai, Reading, SAID, first_turn, reading, reading_beside};
use crate::pdf::sweep;
use crate::quote::BLOCK;
use gpui::TestAppContext;
use zbook_ai::model::{ModelProfile, default_model, models};
use zbook_ui::actions::*;
use zbook_ui::ai::{AiState, Download, Loading, ModelFile};
use zbook_ui::strings as s;

fn settings(cx: &mut TestAppContext) -> Reading {
    let r = reading(Ai::new(first_turn()), cx);
    r.app().act(OpenSettings, cx);
    r.app().press("down", cx);
    r.ai.set(AiState::NoModel);
    r.app().settle(cx);
    r
}

fn loading(state: Loading) -> Download {
    let model = default_model();
    Download {
        id: model.id.clone(),
        got: model.size / 4,
        total: model.size,
        state,
    }
}

fn show(r: &Reading, state: Loading, cx: &mut TestAppContext) {
    r.ai.change(|info| info.downloads = vec![loading(state)]);
    r.app().settle(cx);
}

fn row(id: &str) -> usize {
    models().iter().position(|m| m.id == id).unwrap()
}

fn asked(r: &Reading) -> Vec<String> {
    std::mem::take(&mut *r.ai.asked.borrow_mut())
}

#[gpui::test]
fn each_state_has_its_own_buttons(cx: &mut TestAppContext) {
    let r = settings(cx);
    let id = &default_model().id;
    let at = row(id);
    r.w.press_button(("get-model", at), cx);
    assert_eq!(asked(&r), [format!("download {id}")]);

    let running = Loading::Running {
        rate: Some(9_000_000),
    };
    for state in [running, Loading::Offline] {
        show(&r, state, cx);
        assert!(!r.has(("get-model", at), cx) && !r.has(("drop-model", at), cx));
        r.w.press_button(("pause-model", at), cx);
        assert_eq!(asked(&r), ["pause"]);
    }
    show(&r, Loading::Checking, cx);
    for button in ["get-model", "pause-model", "drop-model"] {
        assert!(!r.has((button, at), cx), "{button}");
    }
    let room = Loading::NoSpace { need: 2, free: 1 };
    let away = Loading::Unwritable("/run/media/usb".into());
    for state in [
        Loading::Paused,
        Loading::Damaged,
        room,
        away,
        Loading::Failed("404".into()),
    ] {
        show(&r, state.clone(), cx);
        r.w.press_button(("get-model", at), cx);
        r.w.press_button(("drop-model", at), cx);
        assert_eq!(
            asked(&r),
            [format!("download {id}"), format!("drop {id}")],
            "{state:?}"
        );
        let moves = matches!(state, Loading::NoSpace { .. } | Loading::Unwritable(_));
        assert_eq!(r.has(("move-model", at), cx), moves);
    }
}

fn file(model: &ModelProfile) -> ModelFile {
    ModelFile {
        id: model.id.clone(),
        name: model.name.clone(),
        path: format!("/m/{}.gguf", model.id).into(),
    }
}

/// Khởi động lại bằng bàn phím, xóa thì hỏi lại trước, Esc đóng từng lớp.
#[gpui::test]
fn the_menu_of_a_model_restarts_and_removes(cx: &mut TestAppContext) {
    let r = settings(cx);
    let [one, two] = models() else {
        panic!("danh sách model đã đổi")
    };
    r.ai.change(|info| {
        info.state = AiState::Ready;
        info.model = Some(file(one));
        info.ready = vec![file(one), file(two)];
    });
    r.app().settle(cx);
    let menu = |at: usize, cx: &mut TestAppContext| {
        r.w.press_button(("more-model", row(&models()[at].id)), cx);
    };
    menu(0, cx);
    assert!(r.has(("menu", 2_usize), cx));
    // Bấm lại nút là đóng, bấm nữa là mở
    menu(0, cx);
    assert!(!r.has(("menu", 0_usize), cx));
    menu(0, cx);
    r.app().press("enter", cx);
    assert_eq!(asked(&r), ["restart"]);
    assert!(!r.has(("menu", 0_usize), cx));

    // Model không dùng thì không có gì để khởi động lại
    menu(1, cx);
    assert!(!r.has(("menu", 2_usize), cx));
    r.app().press("escape", cx);
    assert!(!r.has(("menu", 0_usize), cx) && r.has("use-ai", cx));

    // Menu đang mở thì AI đổi sang model khác: hàng này bớt một dòng, Enter không được chạy nhầm dòng
    let swap = |to: &ModelProfile, cx: &mut TestAppContext| {
        r.ai.change(|info| info.model = Some(file(to)));
        r.app().settle(cx);
    };
    menu(0, cx);
    swap(two, cx);
    r.app().press("enter", cx);
    assert!(asked(&r).is_empty() && !r.has("remove-model", cx));
    r.app().press("escape", cx);
    swap(one, cx);
    menu(0, cx);
    r.app().press("up", cx);
    swap(two, cx);
    r.app().press("enter", cx);
    assert!(r.has("remove-model", cx));
    r.app().press("escape", cx);
    swap(one, cx);

    // Dòng cuối là xóa: đi lùi từ dòng đầu là tới
    menu(0, cx);
    r.app().press("up enter", cx);
    assert!(r.has("remove-model", cx) && asked(&r).is_empty());
    r.app().press("escape", cx);
    assert!(!r.has("remove-model", cx) && r.has("use-ai", cx));
    menu(1, cx);
    r.app().press("up enter", cx);
    r.w.press_button("remove-model", cx);
    assert_eq!(asked(&r), [format!("remove {}", two.id)]);
    assert!(!r.has("remove-model", cx));
    r.app().press("escape", cx);
    assert!(!r.has("use-ai", cx));
}

#[gpui::test]
fn a_file_already_here_is_one_click_away(cx: &mut TestAppContext) {
    let r = settings(cx);
    let [one, two] = models() else {
        panic!("danh sách model đã đổi")
    };
    r.ai.change(|info| {
        info.state = AiState::Idle;
        info.model = Some(file(one));
        info.ready = vec![file(one), file(two)];
    });
    r.app().settle(cx);
    r.w.press_button(("use-model", row(&two.id)), cx);
    assert_eq!(asked(&r), [format!("use {}", two.id)]);
    assert!(!r.has(("use-model", row(&one.id)), cx));
}

/// Nút vừa bấm biến mất khi trạng thái đổi: bàn phím vẫn ở trong hộp Cài đặt và trong thẻ.
#[gpui::test]
fn keys_stay_where_the_button_was(cx: &mut TestAppContext) {
    let r = settings(cx);
    r.w.press_button(("get-model", row(&default_model().id)), cx);
    show(&r, Loading::Running { rate: None }, cx);
    assert!(r.has("use-ai", cx));
    r.app().press("escape", cx);
    assert!(!r.has("use-ai", cx));

    r.ai.change(|info| info.downloads.clear());
    r.app().settle(cx);
    sweep(r.app(), 0, 7, cx);
    r.w.press_button("ask", cx);
    r.w.press_button("get-model", cx);
    show(&r, Loading::Checking, cx);
    assert!(r.has("ai-card", cx));
    r.app().press("escape", cx);
    assert!(!r.has("ai-card", cx));
}

/// Khối trong ghi chú thì ngược lại: bấm "Tải" xong là gõ tiếp vào ghi chú.
#[gpui::test]
fn loading_from_a_note_leaves_the_keys_in_the_note(cx: &mut TestAppContext) {
    let note = format!("{BLOCK}\n\n{SAID}\n\nhai");
    let r = reading_beside(&note, Ai::new(Vec::new()), cx);
    r.app().act(FocusRightPane, cx);
    r.ai.set(AiState::NoModel);
    r.app().settle(cx);
    r.w.put_caret(note.find(SAID).unwrap() + SAID.len(), cx);
    r.app().press("ctrl-enter", cx);
    r.w.press_button("get-model", cx);
    show(&r, Loading::Running { rate: None }, cx);
    r.app().typed("x", cx);
    assert_eq!(r.w.text(cx), note.replace(SAID, &format!("{SAID}x")));
}

/// Hỏi khi chưa có model: tải ngay trong thẻ, câu hỏi chờ rồi tự chạy.
#[gpui::test]
fn the_card_loads_a_model_and_then_answers(cx: &mut TestAppContext) {
    let r = reading(Ai::new(first_turn()), cx);
    r.ai.set(AiState::NoModel);
    r.app().settle(cx);
    sweep(r.app(), 0, 7, cx);
    r.w.press_button("ask", cx);
    assert!(r.has("pick-model", cx));
    r.w.press_button("get-model", cx);
    let id = &default_model().id;
    assert_eq!(asked(&r), [format!("download {id}")]);
    show(&r, Loading::Running { rate: None }, cx);
    assert!(!r.has("get-model", cx) && !r.has("pick-model", cx));
    r.w.press_button("pause-model", cx);
    assert_eq!(asked(&r), ["pause"]);
    show(&r, Loading::Paused, cx);
    r.w.press_button("get-model", cx);
    assert_eq!(asked(&r), [format!("download {id}")]);
    show(&r, Loading::NoSpace { need: 2, free: 1 }, cx);
    assert!(r.has("move-model", cx) && !r.has("get-model", cx));
    assert_eq!(r.ai.calls(), 0);
    r.ai.change(|info| {
        info.downloads.clear();
        info.state = AiState::Idle;
    });
    r.app().settle(cx);
    assert!(r.ai.calls() > 0, "câu hỏi tự chạy khi tải xong");
}

#[test]
fn the_lines_read_well() {
    let mut download = Download {
        id: "bonsai".into(),
        got: 1_100_000_000,
        total: 2_556_640_128,
        state: Loading::Running {
            rate: Some(9_100_000),
        },
    };
    let says = |download: &Download| s::download(download);
    assert_eq!(
        says(&download),
        "1,1/2,6 GB, 9,1 MB/giây, còn khoảng 3 phút"
    );
    assert_eq!(s::loading_model(&download), "Đang tải model, 43%");
    let slow = Some(200_000);
    download.state = Loading::Running { rate: slow };
    assert_eq!(says(&download), "1,1/2,6 GB, 200 KB/giây, còn khoảng 2 giờ");
    download.state = Loading::Running { rate: Some(0) };
    assert_eq!(says(&download), "1,1/2,6 GB");
    download.state = Loading::Offline;
    assert_eq!(
        says(&download),
        "Mất mạng ở 1,1/2,6 GB. Có mạng lại sẽ tự tải tiếp."
    );
    assert_eq!(s::get_model(6_180_446_624), "Tải 6,2 GB");
}
