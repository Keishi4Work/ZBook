//! Thư mục trong sidebar: tạo, dời bằng chuột và bằng phím, chọn nhiều, gỡ, hoàn tác.

use crate::harness::*;
use gpui::{Modifiers, MouseButton, TestAppContext, point, px};
use gpui_kit::test::{ClickOptions, TestEventExt, TestWindowExt};
use std::time::Duration;
use zbook_ui::actions::*;
use zbook_ui::model::library::Group;
use zbook_ui::service::{Entry, ItemId, LibraryService};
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
    // Đang chọn thư mục nào thì thư mục mới vào đó; bấm chỗ trống là thôi chọn
    button(&app, "add-folder", cx);
    app.press("escape", cx);
    assert_eq!(app.tree(cx), ["Chương 1", "  Thư mục mới"]);
    app.act(UndoLast, cx);
    button(&app, "side-blank", cx);
    // Tên trùng thì báo, tên cũ ở lại
    button(&app, "add-folder", cx);
    app.typed("Chương 1", cx);
    app.press("enter", cx);
    assert_eq!(app.tree(cx), ["Chương 1", "  Thư mục mới", "Thư mục mới"]);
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

    // Kéo ra ngoài cùng, đúng chỗ của vạch
    let from = app.row(SLIDES, cx);
    let to = app.row(ENGLISH, cx) + point(px(0.0), px(10.0));
    app.drag(from, to, cx);
    assert_eq!(app.tree(cx), ["Đọc", "  Giáo trình Xác suất"]);
    assert_eq!(
        app.rows(Group::Pdf, cx)[..3],
        [
            "Probability notes",
            "Bài giảng tuần 5",
            "Bài tập có lời giải"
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
            "  Giáo trình Xác suất",
            "  Probability notes",
            "  Bài tập có lời giải",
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
    assert_eq!(app.tree(cx)[3..], ["  Bài tập"]);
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

/// Project vừa tạo: hai thư mục có sẵn, đang mở, PDF đã nằm trong "PDF".
fn fresh(cx: &mut TestAppContext) -> Zbook {
    let app = Zbook::home(cx);
    let new = zbook_ui::service::NewProject {
        name: "Mới".into(),
        folder: "Documents/Zbook/Mới".into(),
        pdfs: vec!["D:/Sách/Đại số.pdf".into()],
    };
    let made = app.on(cx, |_, cx| app.service.create_project(new, cx));
    let data = cx.foreground_executor().block_test(made).unwrap();
    app.act(OpenProject(data.summary.id), cx);
    app.settle(cx);
    app
}

#[gpui::test]
fn a_new_project_is_one_tree_with_two_plain_folders(cx: &mut TestAppContext) {
    let app = fresh(cx);
    assert_eq!(app.sidebar(cx), ["PDF/", "  Đại số", "Ghi chú/"]);
    // Không chọn gì: ghi chú vào "Ghi chú", PDF vào "PDF"
    button(&app, "add-note", cx);
    app.typed("Mở đầu", cx);
    app.press("enter", cx);
    let to = app.on(cx, |window, _| window.find("side-blank").bounds().center());
    app.drop_files(&["D:/Sách/Giải tích.pdf"], to, cx);
    let now = ["PDF/", "  Đại số", "  Giải tích", "Ghi chú/", "  Mở đầu"];
    assert_eq!(app.sidebar(cx), now);
    // Đang ở một PDF trong "PDF" thì ghi chú mới vẫn không vào đó
    let pdf = app.on(cx, |_, cx| {
        let library = app.shell.read(cx).models.library.read(cx);
        library.items(Group::Pdf)[0]
    });
    let at = app.row(pdf, cx);
    app.click(at, ClickOptions::new(), cx);
    app.press("ctrl-n", cx);
    assert_eq!(app.sidebar(cx).last().unwrap(), "  Ghi chú mới");
    // Hai thư mục đó là thư mục thường: gỡ được, và file mới sau đó nằm ngoài cùng
    let notes = app.folder("Ghi chú", cx);
    app.act(DissolveFolder(notes.folder().unwrap()), cx);
    let now = ["PDF/", "  Đại số", "  Giải tích", "Mở đầu", "Ghi chú mới"];
    assert_eq!(app.sidebar(cx), now);
    button(&app, "side-blank", cx);
    button(&app, "add-note", cx);
    app.press("escape", cx);
    assert_eq!(app.sidebar(cx).len(), 6);
    assert!(!app.sidebar(cx)[5].starts_with(' '));
    // Hoàn tác trả lại đúng thư mục nhận ghi chú
    app.act(UndoLast, cx);
    button(&app, "side-blank", cx);
    button(&app, "add-note", cx);
    app.press("escape", cx);
    assert!(app.tree(cx).len() >= 7, "{:?}", app.sidebar(cx));
}

#[gpui::test]
fn a_chapter_keeps_getting_the_notes_made_in_it(cx: &mut TestAppContext) {
    let app = fresh(cx);
    make(&app, "Chương 1", Some(app.folder("Ghi chú", cx)), &[], cx);
    let at = app.row(app.folder("Chương 1", cx), cx);
    app.click(at, ClickOptions::new(), cx);
    app.click(at, ClickOptions::new(), cx);
    for name in ["Một", "Hai"] {
        button(&app, "add-note", cx);
        app.typed(name, cx);
        app.press("enter", cx);
    }
    assert_eq!(
        app.tree(cx)[2..],
        ["Ghi chú", "  Chương 1", "    Một", "    Hai"]
    );
}

#[gpui::test]
fn the_filter_hides_one_kind_and_keeps_the_folders(cx: &mut TestAppContext) {
    let app = sorted(cx);
    make(&app, "Trống", None, &[], cx);
    make(&app, "Bài học", None, &[EXPECTATION], cx);
    let all = app.sidebar(cx);
    let choose = |i: usize, cx: &mut TestAppContext| {
        let at = app.on(cx, |window, _| {
            window.find(("side-filter", i)).bounds().center()
        });
        app.click(at, ClickOptions::new(), cx);
    };
    choose(1, cx);
    assert_eq!(app.tree(cx), ["Trống", "Bài học", "  Kỳ vọng có điều kiện"]);
    assert_eq!(app.sidebar(cx).len(), 3 + 3);
    choose(2, cx);
    assert_eq!(app.tree(cx)[0], "Đọc");
    assert!(!app.tree(cx).contains(&"Bài học".to_owned()));
    // Tạo ghi chú khi đang chỉ xem PDF: bỏ lọc, không thì nó biến mất
    button(&app, "side-blank", cx);
    button(&app, "add-note", cx);
    app.press("escape", cx);
    assert_eq!(app.sidebar(cx).len(), all.len() + 1);
    // Bộ lọc được nhớ cùng bố cục
    choose(1, cx);
    app.on(cx, |_, cx| {
        let layout = app.shell.read(cx).models.layout.read(cx);
        assert_eq!(layout.save().filter, Some(Group::Note));
    });
}

#[gpui::test]
fn any_two_kinds_can_stand_side_by_side(cx: &mut TestAppContext) {
    let app = sorted(cx);
    // Ghi chú lên trên cùng, thư mục xuống sau nó
    let from = app.row(EXPECTATION, cx);
    let to = app.row(ENGLISH, cx) + point(px(0.0), px(-10.0));
    app.drag(from, to, cx);
    let folder = app.folder("Đọc", cx);
    let (from, to) = (app.row(folder, cx), app.row(EXPECTATION, cx));
    app.drag(from, to + point(px(0.0), px(10.0)), cx);
    assert_eq!(
        app.sidebar(cx)[..5],
        [
            "Kỳ vọng có điều kiện",
            "Đọc/",
            "  Giáo trình Xác suất",
            "  Bài giảng tuần 5",
            "Probability notes",
        ]
    );
    // Và ghi chú vào giữa hai PDF trong thư mục, bằng phím
    let at = app.row(SLIDES, cx);
    let from = app.row(EXPECTATION, cx);
    app.drag(from, at + point(px(0.0), px(10.0)), cx);
    app.act(FocusSidebar, cx);
    app.on(cx, |_, cx| {
        let side = app.shell.read(cx).sidebar.clone();
        side.update(cx, |side, cx| side.select(EXPECTATION, cx));
    });
    app.press("alt-up", cx);
    assert_eq!(
        app.tree(cx),
        [
            "Đọc",
            "  Giáo trình Xác suất",
            "  Kỳ vọng có điều kiện",
            "  Bài giảng tuần 5"
        ]
    );
    // Gỡ thư mục thì mọi thứ đứng vào đúng chỗ của nó
    app.act(DissolveFolder(folder.folder().unwrap()), cx);
    assert_eq!(
        app.sidebar(cx)[..4],
        [
            "Giáo trình Xác suất",
            "Kỳ vọng có điều kiện",
            "Bài giảng tuần 5",
            "Probability notes",
        ]
    );
}

#[gpui::test]
fn gathering_makes_the_folder_right_there(cx: &mut TestAppContext) {
    let app = sorted(cx);
    let gather = MakeFolder {
        name: None,
        parent: None,
        entries: vec![SLIDES.into()],
    };
    app.act(gather, cx);
    app.typed("Tuần 5", cx);
    app.press("enter", cx);
    assert_eq!(
        app.tree(cx),
        [
            "Đọc",
            "  Giáo trình Xác suất",
            "  Tuần 5",
            "    Bài giảng tuần 5"
        ]
    );
}
