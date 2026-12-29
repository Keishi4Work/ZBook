use crate::harness::*;
use gpui::TestAppContext;
use zbook_core::ProjectId;
use zbook_ui::actions::*;
use zbook_ui::fake::MemoryLibrary;
use zbook_ui::model::library::Group;
use zbook_ui::views::dialogs::NameDialog;
use zbook_ui::views::shell::PopupKind;

fn name(app: &Zbook, cx: &mut TestAppContext) -> Option<String> {
    app.on(cx, |_, cx| {
        let project = app
            .shell
            .read(cx)
            .models
            .library
            .read(cx)
            .current
            .as_ref()?;
        Some(project.summary.name.to_string())
    })
}

#[gpui::test]
fn the_first_project_comes_from_dropped_files(cx: &mut TestAppContext) {
    let app = Zbook::with(MemoryLibrary::empty(), (1440.0, 900.0), cx);
    assert_eq!(name(&app, cx), None);
    let middle = gpui::point(gpui::px(720.0), gpui::px(450.0));
    app.drop_files(
        &["D:/Đại số/Chương 1.pdf", "D:/Đại số/Chương 2.pdf"],
        middle,
        cx,
    );
    let typed = app.on(cx, |_, cx| {
        let dialog = app.shell.read(cx).popup_view::<NameDialog>()?;
        Some(dialog.read(cx).input.read(cx).value().to_string())
    });
    assert_eq!(typed.as_deref(), Some("Đại số"));
    app.press("enter", cx);
    assert_eq!(name(&app, cx).as_deref(), Some("Đại số"));
    assert_eq!(app.rows(Group::Pdf, cx).len(), 2);
    assert!(app.shows_home(cx));
}

#[gpui::test]
fn a_failed_create_keeps_the_typed_name(cx: &mut TestAppContext) {
    let app = Zbook::with(MemoryLibrary::empty(), (1440.0, 900.0), cx);
    app.act(CreateProject, cx);
    app.typed("Tô pô", cx);
    app.service.fail_next("Không ghi được thư mục");
    app.press("enter", cx);
    let (value, error) = app.on(cx, |_, cx| {
        let dialog = app.shell.read(cx).popup_view::<NameDialog>();
        let dialog = dialog.expect("hộp vẫn mở").read(cx);
        (
            dialog.input.read(cx).value().to_string(),
            dialog.error.clone(),
        )
    });
    assert_eq!(value, "Tô pô");
    assert!(error.is_some_and(|e| e.contains("Không ghi được thư mục")));
    app.press("enter", cx);
    assert_eq!(name(&app, cx).as_deref(), Some("Tô pô"));
}

#[gpui::test]
fn switching_projects_keeps_each_layout(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    let panes = app.panes(cx);
    app.act(OpenProject(ProjectId(2)), cx);
    assert_eq!(name(&app, cx).as_deref(), Some("Giải tích 1"));
    app.act(OpenProject(ProjectId(1)), cx);
    assert_eq!(app.panes(cx), panes);
    assert!(!app.shows_home(cx));
}

#[gpui::test]
fn a_late_project_does_not_take_over(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    // Bấm nhầm project khác rồi bấm lại project đang mở
    let go = app.service.slow_open();
    app.act(OpenProject(ProjectId(2)), cx);
    app.act(OpenProject(ProjectId(1)), cx);
    go.send(()).unwrap();
    app.settle(cx);
    assert_eq!(name(&app, cx).as_deref(), Some("Xác suất"));
    // Dịch vụ cũng được báo là quay về
    let opened = |app: &Zbook| {
        app.service
            .calls()
            .iter()
            .filter(|c| *c == "open_project")
            .count()
    };
    assert_eq!(opened(&app), 2);
    app.act(OpenProject(ProjectId(1)), cx);
    assert_eq!(opened(&app), 2);

    // Sang project thứ ba trong lúc chờ
    let go = app.service.slow_open();
    app.act(OpenProject(ProjectId(2)), cx);
    app.act(OpenProject(ProjectId(3)), cx);
    go.send(()).unwrap();
    app.settle(cx);
    assert_eq!(name(&app, cx).as_deref(), Some("Học máy"));
}

#[gpui::test]
fn removing_a_project_asks_first(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    app.act(RemoveProject(ProjectId(1)), cx);
    assert_eq!(name(&app, cx).as_deref(), Some("Xác suất"));
    app.press("escape", cx);
    assert_eq!(name(&app, cx).as_deref(), Some("Xác suất"));

    // Enter vội rơi vào nút Giữ lại
    app.act(RemoveProject(ProjectId(1)), cx);
    app.press("enter", cx);
    assert_eq!(name(&app, cx).as_deref(), Some("Xác suất"));

    app.act(RemoveProject(ProjectId(1)), cx);
    app.press("tab enter", cx);
    // Project đang mở vừa bị gỡ: về trang chủ, không tự mở project khác
    assert_eq!(name(&app, cx), None);
    let left = app.on(cx, |_, cx| {
        app.shell.read(cx).models.library.read(cx).projects.len()
    });
    assert_eq!(left, 3);
}

#[gpui::test]
fn renaming_a_project_updates_the_title(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    app.act(RenameProject(ProjectId(1)), cx);
    app.press("ctrl-a", cx);
    app.typed("Xác suất thống kê", cx);
    app.press("enter", cx);
    assert_eq!(name(&app, cx).as_deref(), Some("Xác suất thống kê"));
}

#[gpui::test]
fn the_project_menu_opens_by_keyboard(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    app.act(SwitchProject, cx);
    let kind = app.on(cx, |_, cx| app.shell.read(cx).popup_kind());
    assert_eq!(kind, Some(PopupKind::Projects));
    app.press("down enter", cx);
    assert_eq!(name(&app, cx).as_deref(), Some("Giải tích 1"));
}

#[gpui::test]
fn events_from_the_service_reach_the_rows(cx: &mut TestAppContext) {
    use zbook_ui::service::{AppEvent, DocStatus};
    let app = Zbook::home(cx);
    let mut item = app
        .service
        .project(ProjectId(1))
        .and_then(|p| p.pdfs.get(4).cloned())
        .expect("đề thi");
    item.status = DocStatus::Ready;
    app.service.send(AppEvent::Pdf {
        project: ProjectId(1),
        item: item.clone(),
    });
    app.settle(cx);
    let seen = app.on(cx, |_, cx| {
        let library = app.shell.read(cx).models.library.read(cx);
        library.pdf(item.id).map(|p| p.status.clone())
    });
    assert_eq!(seen, Some(DocStatus::Ready));
}

/// Kết quả của `add_pdfs` và sự kiện nền tới bằng hai đường, không đường nào chờ đường nào.
#[gpui::test]
fn a_newer_state_wins_whatever_order_it_comes_in(cx: &mut TestAppContext) {
    use zbook_core::DocId;
    use zbook_ui::service::{AppEvent, DocStatus, PdfItem};
    let app = Zbook::home(cx);
    let old = app
        .service
        .project(ProjectId(1))
        .and_then(|p| p.pdfs.last().cloned())
        .expect("một PDF");
    let item = |id, rev, status| PdfItem {
        id: DocId(id),
        rev,
        status,
        ..old.clone()
    };
    let send = |event, cx: &mut TestAppContext| {
        app.service.send(event);
        app.settle(cx);
    };
    let status = |id, cx: &mut TestAppContext| {
        app.on(cx, |_, cx| {
            let library = app.shell.read(cx).models.library.read(cx);
            library.pdf(DocId(id)).map(|p| p.status.clone())
        })
    };
    let project = ProjectId(1);

    // Đọc xong trước khi hàng của nó tới
    let done = item(901, 8, DocStatus::Ready);
    send(
        AppEvent::Pdf {
            project,
            item: done,
        },
        cx,
    );
    assert_eq!(status(901, cx), None, "trạng thái không tự tạo ra hàng");
    let first = item(901, 7, DocStatus::Checking);
    send(
        AppEvent::PdfAdded {
            project,
            item: first.clone(),
        },
        cx,
    );
    assert_eq!(status(901, cx), Some(DocStatus::Ready));
    send(
        AppEvent::Pdf {
            project,
            item: first,
        },
        cx,
    );
    assert_eq!(status(901, cx), Some(DocStatus::Ready), "bản cũ tới muộn");

    // Cùng PDF ở project khác không được lấy nhầm
    let other = item(902, 9, DocStatus::Missing);
    send(
        AppEvent::Pdf {
            project: ProjectId(2),
            item: other,
        },
        cx,
    );
    let here = item(902, 5, DocStatus::Queued);
    send(
        AppEvent::PdfAdded {
            project,
            item: here,
        },
        cx,
    );
    assert_eq!(status(902, cx), Some(DocStatus::Queued));
}

#[gpui::test]
fn reloading_keeps_what_arrived_while_it_was_being_read(cx: &mut TestAppContext) {
    use zbook_ui::model::library::Library;
    use zbook_ui::service::{AppEvent, DocStatus};
    let app = Zbook::home(cx);
    let id = ProjectId(1);
    let mut old = app.service.project(id).expect("project");
    old.rev = 5;
    let mut library = Library::new(app.service.clone());

    // Danh sách ghi chú tới trước cả project
    let mut notes = old.notes.clone();
    notes.pop();
    library.apply(AppEvent::Notes {
        project: id,
        items: notes.clone(),
        folders: Vec::new(),
        rev: 6,
    });
    library.show(Some(old.clone()));
    let count = |library: &Library| library.current.as_ref().map(|p| p.notes.len());
    assert_eq!(count(&library), Some(notes.len()));

    // Bản đọc lại (7) cũ hơn hai sự kiện (8, 9) tới trong lúc đọc
    let mut done = old.pdfs[0].clone();
    done.rev = 8;
    done.status = DocStatus::Ready;
    library.apply(AppEvent::Pdf {
        project: id,
        item: done.clone(),
    });
    library.apply(AppEvent::Notes {
        project: id,
        items: Vec::new(),
        folders: Vec::new(),
        rev: 9,
    });
    let mut read = old.clone();
    read.rev = 7;
    read.pdfs[0].rev = 7;
    read.pdfs[0].status = DocStatus::Checking;
    library.refresh(read);
    assert_eq!(library.pdf(done.id), Some(&done));
    assert_eq!(count(&library), Some(0));
}

#[gpui::test]
fn closing_the_window_saves_the_layout(cx: &mut TestAppContext) {
    let app = Zbook::reading(cx);
    // Đổi bố cục rồi đóng ngay, chưa tới nhịp tự lưu
    app.on(cx, |_, cx| {
        let layout = app.shell.read(cx).models.layout.clone();
        layout.update(cx, |layout, cx| layout.go_home(cx));
        layout.update(cx, |layout, cx| {
            let tab = layout.workspace.active_tab().expect("tab").id;
            layout.close(tab, cx)
        });
    });
    let mut visual = gpui::VisualTestContext::from_window(app.window, cx);
    assert!(!visual.simulate_close(), "đóng qua đường thoát app");
    cx.update(|cx| cx.shutdown());
    let saved = app.service.project(ProjectId(1)).expect("project");
    assert_eq!(saved.layout.workspace.panes().len(), 1);
}
