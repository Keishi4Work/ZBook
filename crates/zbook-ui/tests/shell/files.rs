//! Hàng trong sidebar: mở, đổi tên, gỡ, hoàn tác.

use crate::harness::*;
use gpui::{Modifiers, MouseButton, TestAppContext};
use gpui_kit::test::ClickOptions;
use zbook_ui::actions::*;
use zbook_ui::model::library::Group;
use zbook_ui::views::shell::PopupKind;

#[gpui::test]
fn one_click_previews_two_clicks_keep(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let slides = app.row(SLIDES, cx);
    app.click(slides, ClickOptions::new(), cx);
    assert!(app.panes(cx)[1].contains("*~Bài giảng tuần 5"));
    // Xem trước thay chỗ xem trước
    let english = app.row(ENGLISH, cx);
    app.click(english, ClickOptions::new(), cx);
    assert_eq!(
        app.panes(cx)[1],
        "Kỳ vọng có điều kiện | *~Probability notes"
    );
    app.click(english, ClickOptions::new().with_count(2), cx);
    assert_eq!(
        app.panes(cx)[1],
        "Kỳ vọng có điều kiện | *Probability notes"
    );
}

#[gpui::test]
fn alt_click_opens_beside(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let slides = app.row(SLIDES, cx);
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    app.click(slides, ClickOptions::new().with_modifiers(alt), cx);
    assert!(app.panes(cx)[0].contains("*Bài giảng tuần 5"));
}

#[gpui::test]
fn removing_a_pdf_can_be_undone(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let (rows, panes) = (app.rows(Group::Pdf, cx), app.panes(cx));
    app.act(RemoveItem(TEXTBOOK), cx);
    assert_eq!(app.rows(Group::Pdf, cx).len(), 5);
    assert!(!app.panes(cx)[0].contains("Giáo trình"));
    let (text, action) = app.toast(cx).expect("báo đã gỡ");
    assert_eq!(
        text,
        "Đã gỡ Giáo trình Xác suất. File gốc vẫn còn trên máy."
    );
    assert_eq!(action.as_deref(), Some("Hoàn tác"));

    app.act(UndoLast, cx);
    assert_eq!(app.rows(Group::Pdf, cx), rows);
    assert_eq!(app.panes(cx), panes);
    assert_eq!(app.toast(cx), None);
    let calls = app.service.calls();
    assert!(
        calls.ends_with(&["remove_pdf".to_owned(), "restore_pdf".to_owned()]) || {
            // Bố cục có thể được ghi xen giữa
            let kept: Vec<_> = calls.iter().filter(|c| c.ends_with("_pdf")).collect();
            kept == ["remove_pdf", "restore_pdf"]
        }
    );
}

#[gpui::test]
fn undo_after_moving_on_keeps_the_new_work(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.act(RemoveItem(EXERCISES), cx);
    app.act(
        OpenItem {
            item: SLIDES,
            place: Place::Left,
            keep: true,
        },
        cx,
    );
    app.act(UndoLast, cx);
    let panes = app.panes(cx);
    assert!(panes[0].contains("Bài giảng tuần 5"), "{panes:?}");
    assert!(panes[0].contains("Bài tập có lời giải"), "{panes:?}");
}

#[gpui::test]
fn undo_expires_after_eight_seconds(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.act(RemoveItem(SLIDES), cx);
    assert!(app.toast(cx).is_some());
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(8));
    app.settle(cx);
    assert_eq!(app.toast(cx), None);
}

#[gpui::test]
fn delete_key_keeps_the_place_in_the_list(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let slides = app.row(SLIDES, cx);
    app.click(slides, ClickOptions::new(), cx);
    app.press("delete", cx);
    let cursor = app.on(cx, |_, cx| app.shell.read(cx).sidebar.read(cx).cursor);
    assert_eq!(cursor, Some(ENGLISH.into()));
}

#[gpui::test]
fn f2_renames_in_place(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let slides = app.row(SLIDES, cx);
    app.click(slides, ClickOptions::new(), cx);
    app.press("f2 ctrl-a", cx);
    app.typed("Tuần 5", cx);
    app.press("enter", cx);
    assert_eq!(app.rows(Group::Pdf, cx)[1], "Tuần 5");
    assert!(app.panes(cx)[1].contains("Tuần 5"));

    app.press("f2 ctrl-a", cx);
    app.typed("Bỏ dở", cx);
    app.press("escape", cx);
    assert_eq!(app.rows(Group::Pdf, cx)[1], "Tuần 5");
}

#[gpui::test]
fn a_failed_write_is_told_and_rolled_back(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    app.service.fail_next("Ổ đĩa đầy");
    app.act(RemoveItem(SLIDES), cx);
    let (text, _) = app.toast(cx).expect("báo lỗi");
    assert!(text.contains("Ổ đĩa đầy"), "{text}");
    assert_eq!(app.rows(Group::Pdf, cx).len(), 6);

    // File đang mở: tab cũng phải trở lại
    let app = Zbook::reading(cx);
    let panes = app.panes(cx);
    app.service.fail_next("Ổ đĩa đầy");
    app.act(RemoveItem(TEXTBOOK), cx);
    assert_eq!(app.panes(cx), panes);
}

#[gpui::test]
fn notes_are_created_and_trashed(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.press("ctrl-n", cx);
    assert!(app.panes(cx)[1].contains("*Ghi chú mới"));
    assert_eq!(app.rows(Group::Note, cx).len(), 5);
    let made = app.on(cx, |_, cx| {
        let models = &app.shell.read(cx).models;
        models.layout.read(cx).active_item().expect("đang mở")
    });
    app.act(RemoveItem(made), cx);
    assert_eq!(app.rows(Group::Note, cx).len(), 4);
    assert!(!app.panes(cx)[1].contains("Ghi chú mới"));

    // Thùng rác không nhận: ghi chú phải còn nguyên
    app.service.fail_next("Không chuyển được vào Thùng rác");
    app.act(RemoveItem(EXPECTATION), cx);
    assert_eq!(app.rows(Group::Note, cx).len(), 4);
    assert!(app.panes(cx)[1].contains("Kỳ vọng có điều kiện"));
}

#[gpui::test]
fn the_plus_button_names_the_note_in_the_list(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.act(NewNoteInline, cx);
    app.typed("Bất đẳng thức", cx);
    app.press("enter", cx);
    assert_eq!(
        app.rows(Group::Note, cx).last().map(String::as_str),
        Some("Bất đẳng thức")
    );
    assert!(app.panes(cx)[1].contains("*Bất đẳng thức"));

    app.act(NewNoteInline, cx);
    app.typed("Bỏ", cx);
    app.press("escape", cx);
    assert_eq!(
        app.rows(Group::Note, cx).last().map(String::as_str),
        Some("Ghi chú mới")
    );
}

#[gpui::test]
fn right_click_and_companion_note(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    let slides = app.row(SLIDES, cx);
    let right = ClickOptions::new().with_button(MouseButton::Right);
    app.click(slides, right, cx);
    let kind = app.on(cx, |_, cx| app.shell.read(cx).popup_kind());
    assert_eq!(kind, Some(PopupKind::Menu));
    // Hàng đầu là Mở bên cạnh, hàng hai là Mở ghi chú kèm
    app.press("down down enter", cx);
    let panes = app.panes(cx);
    assert_eq!(panes.len(), 2, "{panes:?}");
    assert!(panes[1].contains("*Bài giảng tuần 5"), "{panes:?}");
    assert!(panes[0].contains("*Ghi chú Bài giảng tuần 5"), "{panes:?}");
    assert_eq!(app.rows(Group::Note, cx).len(), 5);
}

#[gpui::test]
fn duplicates_point_at_the_existing_row(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let side = app.row(TEXTBOOK, cx);
    app.drop_files(&["D:/Tài liệu/Probability notes.pdf"], side, cx);
    assert_eq!(app.rows(Group::Pdf, cx).len(), 6);
    let (_, action) = app.toast(cx).expect("báo file trùng");
    assert_eq!(action.as_deref(), Some("Mở"));
    let cursor = app.on(cx, |_, cx| app.shell.read(cx).sidebar.read(cx).cursor);
    assert_eq!(cursor, Some(ENGLISH.into()));
}
