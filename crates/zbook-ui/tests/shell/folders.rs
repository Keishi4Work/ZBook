//! Thư mục trong sidebar: tạo, dời bằng chuột và bằng phím, chọn nhiều, gỡ, hoàn tác.

use crate::harness::*;
use gpui::{Modifiers, MouseButton, TestAppContext, point, px};
use gpui_kit::test::{ClickOptions, TestEventExt, TestWindowExt};
use std::time::Duration;
use zbook_ui::actions::*;
use zbook_ui::model::library::Group;
use zbook_ui::service::{Entry, ItemId};
use zbook_ui::views::move_to::MoveToView;
use zbook_ui::views::quick_open::QuickOpen;

fn button(app: &Zbook, id: &'static str, cx: &mut TestAppContext) {
    let at = app.on(cx, |window, _| window.find(id).bounds().center());
    app.click(at, ClickOptions::new(), cx);
}

fn make(
    app: &Zbook,
    name: &str,
    parent: Option<Entry>,
    entries: &[ItemId],
    cx: &mut TestAppContext,
) {
    let make = MakeFolder {
        name: Some(name.to_owned()),
        parent: parent.and_then(Entry::folder),
        entries: entries.iter().map(|i| (*i).into()).collect(),
    };
    app.act(make, cx);
}

/// Thư mục "Đọc" đang mở, có giáo trình và bài giảng bên trong.
fn sorted(cx: &mut TestAppContext) -> Zbook {
    let app = Zbook::home(cx);
    make(&app, "Đọc", None, &[TEXTBOOK, SLIDES], cx);
    assert_eq!(
        app.tree(cx),
        ["Đọc", "  Giáo trình Xác suất", "  Bài giảng tuần 5"]
    );
    app
}

fn held(cx: &mut TestAppContext, app: &Zbook, item: ItemId, keys: Modifiers) {
    let at = app.row(item, cx);
    app.click(at, ClickOptions::new().with_modifiers(keys), cx);
}

const CTRL: Modifiers = Modifiers {
    control: true,
    alt: false,
    shift: false,
    platform: false,
    function: false,
};
const SHIFT: Modifiers = Modifiers {
    control: false,
    shift: true,
    ..CTRL
};

#[gpui::test]
fn a_new_folder_is_named_in_place(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    button(&app, "add-folder", cx);
    assert_eq!(app.tree(cx), ["Thư mục mới"]);
    app.typed("Chương 1", cx);
    app.press("enter", cx);
    assert_eq!(app.tree(cx), ["Chương 1"]);
    // Tên trùng thì báo, tên cũ ở lại
    button(&app, "add-folder", cx);
    app.typed("Chương 1", cx);
    app.press("enter", cx);
    assert_eq!(app.tree(cx), ["Chương 1", "Thư mục mới"]);
    let (text, _) = app.toast(cx).expect("báo trùng tên");
    assert!(text.contains("Chương 1"), "{text}");
}

#[gpui::test]
fn rows_go_into_a_folder_and_come_back(cx: &mut TestAppContext) {
    let app = sorted(cx);
    let (from, to) = (app.row(EXPECTATION, cx), app.row(app.folder("Đọc", cx), cx));
    app.drag(from, to, cx);
    assert_eq!(app.tree(cx).last().unwrap(), "  Kỳ vọng có điều kiện");
    let (text, action) = app.toast(cx).expect("báo đã chuyển");
    assert_eq!(text, "Đã chuyển “Kỳ vọng có điều kiện” vào “Đọc”");
    assert_eq!(action.as_deref(), Some("Hoàn tác"));
    app.act(FocusSidebar, cx);
    app.press("ctrl-z", cx);
    assert_eq!(app.tree(cx).len(), 3);
    assert_eq!(app.rows(Group::Note, cx)[0], "Kỳ vọng có điều kiện");

    // Kéo ra: thả ở danh sách chưa xếp, đúng chỗ của vạch
    let from = app.row(SLIDES, cx);
    let to = app.row(ENGLISH, cx) + point(px(0.0), px(10.0));
    app.drag(from, to, cx);
    assert_eq!(app.tree(cx), ["Đọc", "  Giáo trình Xác suất"]);
    assert_eq!(
        app.rows(Group::Pdf, cx)[..3],
        [
            "Giáo trình Xác suất",
            "Probability notes",
            "Bài giảng tuần 5"
        ]
    );
}

#[gpui::test]
fn a_closed_folder_opens_under_a_drag(cx: &mut TestAppContext) {
    let app = sorted(cx);
    let folder = app.folder("Đọc", cx);
    let at = app.row(folder, cx);
    app.click(at, ClickOptions::new(), cx);
    assert_eq!(app.tree(cx), ["Đọc"]);
    let from = app.row(ENGLISH, cx);
    app.on(cx, |window, cx| {
        window.pointer_move(from, None, cx);
        window.pointer_down(from, MouseButton::Left, cx);
        window.pointer_move(from + point(px(9.0), px(0.0)), Some(MouseButton::Left), cx);
        window.pointer_move(at, Some(MouseButton::Left), cx);
    });
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert_eq!(app.tree(cx), ["Đọc"]);
    app.settle(cx);
    assert_eq!(app.tree(cx).len(), 3);
    // Thả giữa hai hàng bên trong
    let to = app.row(TEXTBOOK, cx) + point(px(0.0), px(10.0));
    app.on(cx, |window, cx| {
        window.pointer_move(to, Some(MouseButton::Left), cx);
        window.pointer_up(to, MouseButton::Left, cx);
    });
    app.settle(cx);
    assert_eq!(
        app.tree(cx),
        [
            "Đọc",
            "  Giáo trình Xác suất",
            "  Probability notes",
            "  Bài giảng tuần 5"
        ]
    );
}

#[gpui::test]
fn many_rows_move_together(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    make(&app, "Đọc", None, &[], cx);
    let at = app.row(TEXTBOOK, cx);
    app.click(at, ClickOptions::new(), cx);
    held(cx, &app, EXERCISES, SHIFT);
    held(cx, &app, SLIDES, CTRL);
    held(cx, &app, EXPECTATION, CTRL);
    let (from, to) = (app.row(EXERCISES, cx), app.row(app.folder("Đọc", cx), cx));
    app.drag(from, to, cx);
    let at = app.row(app.folder("Đọc", cx), cx);
    app.click(at, ClickOptions::new(), cx);
    assert_eq!(
        app.tree(cx),
        [
            "Đọc",
            "  Bài tập có lời giải",
            "  Giáo trình Xác suất",
            "  Probability notes",
            "  Kỳ vọng có điều kiện"
        ]
    );
    let (text, _) = app.toast(cx).unwrap();
    assert_eq!(text, "Đã chuyển 4 mục vào “Đọc”");
    app.act(UndoLast, cx);
    assert_eq!(app.tree(cx), ["Đọc"]);
    assert_eq!(app.rows(Group::Pdf, cx)[0], "Giáo trình Xác suất");
    // Nhiều file một lúc thì không mở vào pane
    held(cx, &app, SLIDES, CTRL);
    app.press("escape", cx);
    let at = app.row(SLIDES, cx);
    app.click(at, ClickOptions::new(), cx);
    assert_eq!(app.panes(cx).len(), 2);
}

#[gpui::test]
fn dropping_on_the_header_gathers_into_a_new_folder(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    let from = app.row(SLIDES, cx);
    let to = app.on(cx, |window, _| window.find("add-folder").bounds().center());
    app.drag(from, to, cx);
    app.typed("Tuần 5", cx);
    app.press("enter", cx);
    assert_eq!(app.tree(cx), ["Tuần 5", "  Bài giảng tuần 5"]);
    app.act(UndoLast, cx);
    assert_eq!(app.tree(cx), [] as [&str; 0]);
    assert_eq!(app.rows(Group::Pdf, cx)[1], "Bài giảng tuần 5");
}

#[gpui::test]
fn the_picker_moves_or_creates_by_name(cx: &mut TestAppContext) {
    let app = sorted(cx);
    make(&app, "Bài tập", Some(app.folder("Đọc", cx)), &[], cx);
    let titles = |app: &Zbook, cx: &mut TestAppContext| -> Vec<String> {
        app.on(cx, |_, cx| {
            let view = app.shell.read(cx).popup_view::<MoveToView>().unwrap();
            view.read(cx)
                .titles()
                .iter()
                .map(|t| t.to_string())
                .collect()
        })
    };
    let at = app.row(EXERCISES, cx);
    app.click(at, ClickOptions::new(), cx);
    app.press("ctrl-shift-m", cx);
    // Chưa ở trong thư mục nào nên không có mục "Ngoài thư mục"
    assert_eq!(titles(&app, cx), ["Đọc", "Đọc / Bài tập"]);
    app.typed("bai", cx);
    app.press("enter", cx);
    assert_eq!(app.tree(cx)[..2], ["Đọc", "  Bài tập"]);
    app.act(FocusSidebar, cx);
    app.press("ctrl-shift-m", cx);
    app.typed("Lưu trữ", cx);
    assert_eq!(titles(&app, cx), ["Tạo thư mục “Lưu trữ”"]);
    app.press("enter", cx);
    let tree = app.tree(cx);
    assert!(tree.contains(&"Lưu trữ".to_owned()), "{tree:?}");
}

#[gpui::test]
fn dissolving_a_folder_keeps_its_files_and_can_be_undone(cx: &mut TestAppContext) {
    let app = sorted(cx);
    let inner = app.folder("Đọc", cx);
    make(&app, "Trong", Some(inner), &[ENGLISH], cx);
    let before = app.tree(cx);
    let at = app.row(inner, cx);
    app.act(FocusSidebar, cx);
    app.on(cx, |_, cx| {
        let side = app.shell.read(cx).sidebar.clone();
        side.update(cx, |side, cx| side.select(inner, cx));
    });
    let _ = at;
    app.press("delete", cx);
    assert_eq!(app.tree(cx), ["Trong", "  Probability notes"]);
    assert_eq!(app.rows(Group::Pdf, cx).len(), 6);
    app.press("ctrl-z", cx);
    assert_eq!(app.tree(cx), before);
}

#[gpui::test]
fn a_folder_never_enters_itself(cx: &mut TestAppContext) {
    let app = sorted(cx);
    let outer = app.folder("Đọc", cx);
    make(&app, "Trong", Some(outer), &[], cx);
    let before = app.tree(cx);
    let (from, to) = (app.row(outer, cx), app.row(app.folder("Trong", cx), cx));
    app.drag(from, to, cx);
    assert_eq!(app.tree(cx), before);
}

#[gpui::test]
fn arrows_walk_the_tree(cx: &mut TestAppContext) {
    let app = sorted(cx);
    let cursor = |cx: &mut TestAppContext| {
        app.on(cx, |_, cx| {
            let shell = app.shell.read(cx);
            let entry = shell.sidebar.read(cx).cursor.unwrap();
            let library = shell.models.library.read(cx);
            library.entry_title(entry).unwrap().to_string()
        })
    };
    let at = app.row(SLIDES, cx);
    app.click(at, ClickOptions::new(), cx);
    app.press("left", cx);
    assert_eq!(cursor(cx), "Đọc");
    app.press("left", cx);
    assert_eq!(app.tree(cx), ["Đọc"]);
    app.press("enter", cx);
    assert_eq!(app.tree(cx).len(), 3);
    app.press("right", cx);
    assert_eq!(cursor(cx), "Giáo trình Xác suất");
    app.press("alt-down", cx);
    assert_eq!(
        app.tree(cx),
        ["Đọc", "  Bài giảng tuần 5", "  Giáo trình Xác suất"]
    );
}

#[gpui::test]
fn work_happens_where_the_open_file_is(cx: &mut TestAppContext) {
    let app = sorted(cx);
    app.act(
        OpenItem {
            item: TEXTBOOK,
            place: Place::Focused,
            keep: true,
        },
        cx,
    );
    app.press("ctrl-n", cx);
    assert_eq!(app.tree(cx).last().unwrap(), "  Ghi chú mới");
    // File thả lên thư mục thì vào thư mục đó
    let to = app.row(app.folder("Đọc", cx), cx);
    app.drop_files(&["D:/Sách/Đại số.pdf"], to, cx);
    let tree = app.tree(cx);
    assert!(tree.contains(&"  Đại số".to_owned()), "{tree:?}");
    // Chuyển sang file ở thư mục đang gập thì thư mục mở ra
    let at = app.row(app.folder("Đọc", cx), cx);
    app.click(at, ClickOptions::new(), cx);
    assert_eq!(app.tree(cx), ["Đọc"]);
    app.act(
        OpenItem {
            item: SLIDES,
            place: Place::Focused,
            keep: true,
        },
        cx,
    );
    assert_eq!(app.tree(cx).len(), tree.len());
    let saved = app.service.project(zbook_core::ProjectId(1)).unwrap();
    assert_eq!(saved.folders.len(), 1);
}

#[gpui::test]
fn quick_open_names_the_folder(cx: &mut TestAppContext) {
    let app = sorted(cx);
    let outer = app.folder("Đọc", cx);
    make(&app, "Tuần 5", Some(outer), &[SLIDES], cx);
    app.press("ctrl-p", cx);
    app.typed("bai giang", cx);
    let folders = app.on(cx, |_, cx| {
        let view = app.shell.read(cx).popup_view::<QuickOpen>().unwrap();
        view.read(cx).folders()
    });
    assert_eq!(folders[0].as_ref(), "Đọc / Tuần 5");
    assert_eq!(folders.last().unwrap().as_ref(), "", "hàng tìm nội dung");
}
