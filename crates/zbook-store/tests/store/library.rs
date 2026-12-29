//! Project, PDF, note, tiến độ, highlight, `project.json`.

use crate::support::{Db, NOW, hash, new_doc};
use std::path::Path;
use zbook_core::anchor::{Anchor, TextPos};
use zbook_core::{DocId, PageIx};
use zbook_store::doc::{self, Added, DocState, PageTheme};
use zbook_store::mark::{self, MarkKind};
use zbook_store::note;
use zbook_store::progress::{self, DocView, Progress, ReadSource};
use zbook_store::project;
use zbook_store::project_file::{self, FolderOpened};

fn doc_ids(db: &Db, p: zbook_core::ProjectId) -> Vec<DocId> {
    doc::list(&db.user, p)
        .unwrap()
        .iter()
        .map(|d| d.doc.id)
        .collect()
}

fn pages(r: impl IntoIterator<Item = u32>) -> Vec<PageIx> {
    r.into_iter().map(PageIx).collect()
}

#[test]
fn project_lifecycle() {
    let db = Db::new();
    let c = &db.user;
    let (a, b) = (db.project("a"), db.project("b"));
    let names = || -> Vec<_> {
        project::list(c)
            .unwrap()
            .into_iter()
            .map(|p| p.name)
            .collect()
    };
    assert_eq!(names(), ["a", "b"]);
    project::place(c, b, None).unwrap();
    assert_eq!(names(), ["b", "a"]);

    project::rename(c, a, "  Xác suất ").unwrap();
    assert_eq!(names(), ["b", "Xác suất"]);
    assert!(project::rename(c, a, "  ").is_err());

    assert!(project::recent(c, 5).unwrap().is_empty());
    project::mark_opened(c, a, 10).unwrap();
    project::mark_opened(c, b, 20).unwrap();
    let recent: Vec<_> = project::recent(c, 1)
        .unwrap()
        .iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(recent, [b]);

    project::set_layout(c, a, Some("{\"panes\":[]}")).unwrap();
    let folder = project::get(c, a).unwrap().unwrap().folder;
    let uuid = project::get(c, a).unwrap().unwrap().uuid;
    project::remove(c, a, NOW).unwrap();
    assert_eq!(names(), ["b"]);

    // Thêm lại cùng thư mục, thừa dấu phân cách: hồi sinh dòng cũ với đủ bố cục.
    let again = Path::new(&format!("{}/", folder.display())).to_owned();
    assert_eq!(project::create(c, "Xác suất 2", &again).unwrap(), (a, true));
    let p = project::get(c, a).unwrap().unwrap();
    assert_eq!(
        (p.uuid, p.name.as_str(), p.removed_at),
        (uuid, "Xác suất 2", None)
    );
    assert!(project::layout(c, a).unwrap().is_some());
}

/// Thêm trùng thì báo; gỡ rồi thêm lại giữ tiến độ, highlight và chỗ đứng.
#[test]
fn duplicates_and_revival_keep_progress() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let a = db.doc(p, "a", &["1", "2", "3"]);
    let b = db.doc(p, "b", &["1"]);
    let mut copy = new_doc("a");
    copy.path = "/cho khac/a (1).pdf".into();
    assert_eq!(
        doc::add(c, p, &copy, NOW + 1).unwrap(),
        (a, Added::AlreadyInProject)
    );
    assert_eq!(doc::paths(c, a).unwrap().len(), 2);
    assert_eq!(doc_ids(&db, p), [a, b]);

    progress::mark_read(c, a, pages(0..2), ReadSource::Auto, NOW).unwrap();
    doc::remove(c, p, a, NOW).unwrap();
    assert_eq!(doc_ids(&db, p), [b]);
    assert_eq!(
        doc::add(c, p, &new_doc("a"), NOW + 2).unwrap(),
        (a, Added::Restored)
    );
    assert_eq!(doc_ids(&db, p), [a, b], "về đúng chỗ cũ");
    assert_eq!(
        progress::of_doc(c, a).unwrap(),
        Progress { read: 2, total: 3 }
    );

    doc::remove(c, p, b, NOW).unwrap();
    doc::restore(c, p, b).unwrap();
    assert_eq!(doc_ids(&db, p), [a, b]);

    let p2 = db.project("p2");
    assert_eq!(
        doc::add(c, p2, &new_doc("a"), NOW).unwrap(),
        (a, Added::Known)
    );
    assert_eq!(doc::add(c, p2, &new_doc("c"), NOW).unwrap().1, Added::New);
}

#[test]
fn reorder_touches_one_row_and_survives_duplicate_keys() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let ids: Vec<_> = (0..5)
        .map(|i| doc::add(c, p, &new_doc(&format!("d{i}")), NOW).unwrap().0)
        .collect();
    let keys = || -> Vec<String> {
        let mut s = c
            .prepare("SELECT sort_key FROM project_doc ORDER BY doc_id")
            .unwrap();
        s.query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let before = keys();
    doc::place(c, p, ids[4], Some(ids[0])).unwrap();
    assert_eq!(doc_ids(&db, p), [ids[0], ids[4], ids[1], ids[2], ids[3]]);
    let after = keys();
    assert_eq!(before.iter().zip(&after).filter(|(a, b)| a != b).count(), 1);
    doc::place(c, p, ids[0], Some(ids[3])).unwrap();
    assert_eq!(doc_ids(&db, p), [ids[4], ids[1], ids[2], ids[3], ids[0]]);
    doc::place(c, p, ids[2], Some(ids[2])).unwrap();
    assert!(doc::place(c, p, ids[2], Some(DocId(999))).is_err());

    c.execute("UPDATE project_doc SET sort_key = 'a'", [])
        .unwrap();
    doc::place(c, p, ids[4], Some(ids[1])).unwrap();
    assert_eq!(doc_ids(&db, p), [ids[0], ids[1], ids[4], ids[2], ids[3]]);
}

#[test]
fn doc_fields_and_lookups() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let a = db.doc(p, "a", &["x"]);
    assert_eq!(doc::find_by_hash(c, &hash("a")).unwrap(), Some(a));
    assert_eq!(doc::find_by_prefix(c, hash("a").prefix()).unwrap(), Some(a));
    assert_eq!(doc::find_by_prefix(c, [0; 8]).unwrap(), None);
    assert_eq!(
        doc::find_by_path(c, Path::new("/pdf/a.pdf")).unwrap(),
        Some(a)
    );
    assert_eq!(doc::find_by_path(c, Path::new("/pdf/z.pdf")).unwrap(), None);

    doc::set_state(c, a, DocState::Broken, Some("không mở được")).unwrap();
    doc::set_page_theme(c, a, PageTheme::Soft).unwrap();
    doc::set_finished(c, a, Some(NOW)).unwrap();
    doc::set_title(c, a, "Tên mới").unwrap();
    let d = doc::get(c, a).unwrap().unwrap();
    assert_eq!(d.state, DocState::Broken);
    assert_eq!(d.broken_reason.as_deref(), Some("không mở được"));
    assert_eq!((d.page_theme, d.finished_at), (PageTheme::Soft, Some(NOW)));
    assert!(doc::set_title(c, DocId(99), "x").is_err());

    assert_eq!(doc::add_crash(c, a, PageIx(3)).unwrap(), 1);
    assert!(doc::blocked_pages(c, a).unwrap().is_empty());
    assert_eq!(doc::add_crash(c, a, PageIx(3)).unwrap(), 2);
    doc::add_crash(c, a, PageIx(5)).unwrap();
    assert_eq!(doc::blocked_pages(c, a).unwrap(), [PageIx(3)]);
    doc::clear_crash(c, a, PageIx(3)).unwrap();
    assert_eq!(doc::crash_pages(c, a).unwrap(), [(PageIx(5), 1)]);
}

#[test]
fn notes_metadata() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let a = note::create(c, p, "Ghi Chú.md", "Ghi Chú").unwrap();
    assert!(
        note::create(c, p, "ghi chú.md", "x").is_err(),
        "NTFS coi là một"
    );
    let b = note::create(c, p, "b.md", "b").unwrap();
    assert!(note::rename(c, b, "GHI CHÚ.md", "x").is_err());
    note::rename(c, a, "ghi chú.md", "ghi chú").unwrap();
    assert_eq!(note::find(c, p, "GHI CHÚ.MD").unwrap().unwrap().id, a);

    let d = db.doc(p, "a", &["x"]);
    doc::set_companion(c, p, d, Some(a)).unwrap();
    assert_eq!(doc::list(c, p).unwrap()[0].companion_note, Some(a));
    note::remove(c, a, NOW).unwrap();
    assert_eq!(doc::list(c, p).unwrap()[0].companion_note, None);
    note::set_content_hash(c, a, [7; 32]).unwrap();
    assert_eq!(note::revive(c, p, "ghi chú.md", [8; 32]).unwrap(), None);
    assert_eq!(note::revive(c, p, "ghi chú.md", [7; 32]).unwrap(), Some(a));
    assert_eq!(doc::list(c, p).unwrap()[0].companion_note, Some(a));
    note::remove(c, a, NOW).unwrap();

    let again = note::create(c, p, "Ghi Chú.md", "Ghi Chú").unwrap();
    assert_ne!(again, a, "không hồi sinh note đã xóa");
    note::place(c, again, None).unwrap();
    let order: Vec<_> = note::list(c, p).unwrap().iter().map(|n| n.id).collect();
    assert_eq!(order, [again, b]);
}

#[test]
fn reading_progress() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let a = db.doc(p, "a", &["x"; 10]);
    let b = db.doc(p, "b", &["x"; 2]);
    progress::add_dwell(c, a, PageIx(0), 3000, NOW).unwrap();
    progress::add_dwell(c, a, PageIx(0), 5000, NOW).unwrap();
    progress::mark_read(c, a, pages([0]), ReadSource::Auto, NOW).unwrap();
    progress::mark_read(c, a, pages(0..4), ReadSource::Manual, NOW).unwrap();
    let r = progress::pages(c, a).unwrap();
    assert_eq!((r[0].dwell_ms, r[0].source), (8000, Some(ReadSource::Auto)));
    assert_eq!(r[1].source, Some(ReadSource::Manual));

    progress::set_skipped(c, a, pages([0, 9]), true, NOW).unwrap();
    assert_eq!(
        progress::of_doc(c, a).unwrap(),
        Progress { read: 3, total: 8 }
    );
    progress::mark_read(c, b, pages(0..2), ReadSource::Learned, NOW).unwrap();
    let all = progress::of_project(c, p).unwrap();
    assert_eq!(all.len(), 2);
    let sum: Progress = all.into_iter().map(|(_, p)| p).sum();
    assert_eq!(sum, Progress { read: 5, total: 10 });

    progress::mark_unread(c, a, pages([0]), NOW).unwrap();
    let first = progress::pages(c, a).unwrap()[0];
    assert_eq!(
        (first.read, first.dwell_ms, first.skipped),
        (false, 0, true)
    );

    assert_eq!(progress::resume(c, p).unwrap(), None);
    let view = |page| DocView {
        page: PageIx(page),
        y_frac: 0.25,
        zoom: 1.5,
        fit: "width".into(),
    };
    progress::save_view(c, a, &view(4), 1).unwrap();
    progress::save_view(c, b, &view(1), 2).unwrap();
    progress::save_view(c, a, &view(5), 3).unwrap();
    assert_eq!(progress::resume(c, p).unwrap(), Some((a, view(5))));
    assert_eq!(progress::view(c, b).unwrap(), Some(view(1)));
    doc::remove(c, p, a, NOW).unwrap();
    assert_eq!(progress::resume(c, p).unwrap().unwrap().0, b);
}

pub fn anchor(doc: &str, start: (u32, u32), end: (u32, u32)) -> Anchor {
    let pos = |(p, ch)| TextPos {
        page: PageIx(p),
        ch,
    };
    Anchor {
        doc: hash(doc),
        start: pos(start),
        end: pos(end),
        text_rev: 1,
        quote: "trích".into(),
        before: String::new(),
        after: String::new(),
    }
}

#[test]
fn marks() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let a = db.doc(p, "a", &["x"; 5]);
    let h = mark::add(
        c,
        MarkKind::Highlight,
        &anchor("a", (1, 5), (2, 3)),
        Some(2),
        NOW,
    )
    .unwrap();
    let s = mark::add(c, MarkKind::Stuck, &anchor("a", (0, 1), (0, 3)), None, NOW).unwrap();
    assert_eq!(mark::list(c, a).unwrap(), [s.clone(), h.clone()]);
    let read: Vec<_> = progress::pages(c, a).unwrap();
    assert_eq!(
        read.len(),
        2,
        "highlight tính là đã đọc, còn vướng thì không"
    );
    assert!(read.iter().all(|r| r.source == Some(ReadSource::Mark)));

    let removed = mark::remove(c, &h.uuid).unwrap();
    assert_eq!(removed, h);
    assert!(mark::remove(c, &h.uuid).is_err());
    mark::restore(c, &removed).unwrap();
    mark::set_color(c, &h.uuid, Some(4)).unwrap();
    mark::set_anchor(c, &h.uuid, &anchor("a", (4, 0), (4, 2))).unwrap();
    let l = mark::list(c, a).unwrap();
    assert_eq!((l[1].color, l[1].anchor.start.page), (Some(4), PageIx(4)));

    assert_eq!(
        mark::stuck_in_project(c, p).unwrap(),
        std::slice::from_ref(&s)
    );
    mark::set_resolved(c, &s.uuid, Some(NOW)).unwrap();
    assert!(mark::stuck_in_project(c, p).unwrap().is_empty());
    assert!(mark::add(c, MarkKind::Stuck, &anchor("la", (0, 0), (0, 1)), None, NOW).is_err());
}

#[test]
fn project_json_rebuilds_a_project_elsewhere() {
    let db = Db::new();
    let p = db.project("Giải tích");
    db.doc(p, "b", &["x"]);
    db.doc(p, "a", &["x"]);
    let file = project_file::build(&db.user, p).unwrap();
    let folder = project::get(&db.user, p).unwrap().unwrap().folder;
    project_file::write(&folder, &file, &[]).unwrap();
    assert_eq!(project_file::read(&folder).unwrap(), Some(file.clone()));

    // Máy khác: DB trống.
    let other = Db::new();
    let c = &other.user;
    let open = |folder: &Path, file, exists: bool| {
        project_file::open_folder(c, folder, file, |_| exists, NOW).unwrap()
    };
    let (q, how) = open(&folder, Some(&file), true);
    assert_eq!(how, FolderOpened::Imported);
    let got = doc::list(c, q).unwrap();
    let titles: Vec<_> = got.iter().map(|d| d.doc.title.as_str()).collect();
    assert_eq!(titles, ["b", "a"]);
    assert_eq!(got[0].doc.state, DocState::Checking);
    assert_eq!(project_file::build(c, q).unwrap(), file, "xuất lại y hệt");

    // DB đã biết thì không đọc lại file, và gỡ rồi mở lại là hồi sinh.
    project::remove(c, q, NOW).unwrap();
    assert_eq!(open(&folder, Some(&file), true), (q, FolderOpened::Known));
    assert_eq!(project::get(c, q).unwrap().unwrap().removed_at, None);

    // Dời thư mục: cùng project. Chép thư mục: project mới, uuid mới, dùng chung PDF.
    let moved = Path::new("/noi khac/gt");
    assert_eq!(
        open(moved, Some(&file), false),
        (q, FolderOpened::Relocated)
    );
    let (copy, how) = open(Path::new("/ban chep"), Some(&file), true);
    assert_eq!(how, FolderOpened::Imported);
    assert_ne!(copy, q);
    assert_ne!(project::get(c, copy).unwrap().unwrap().uuid, file.id);
    assert_eq!(doc_ids(&other, copy), doc_ids(&other, q));

    let (n, how) = open(Path::new("/chi la thu muc"), None, true);
    assert_eq!(how, FolderOpened::New);
    assert_eq!(project::get(c, n).unwrap().unwrap().name, "chi la thu muc");
}

#[test]
fn project_json_edge_cases() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(project_file::read(dir.path()).unwrap(), None);
    let at = project_file::location(dir.path());
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(&at, "{hong").unwrap();
    assert!(project_file::read(dir.path()).is_err());
    std::fs::write(&at, r#"{"format":99,"id":"x","name":"n","docs":[]}"#).unwrap();
    assert!(project_file::read(dir.path()).is_err());
    let f = project_file::ProjectFile {
        format: 1,
        id: "x".into(),
        name: "n".into(),
        docs: vec![],
        folders: vec![],
        pdf_folder: None,
        note_folder: None,
        one_tree: false,
    };
    assert!(project_file::write(&dir.path().join("da xoa"), &f, &[]).is_err());
    assert!(!dir.path().join("da xoa").exists());

    // File lạ: tên trống, đường dẫn mạng và đường dẫn tương đối.
    let db = Db::new();
    let docs = [
        r"\\may-la\chia-se\a.pdf",
        "//may-la/b.pdf",
        r"/\may-la\c.pdf",
        r"\??\UNC\may-la\d.pdf",
        "../e.pdf",
    ];
    let f = project_file::ProjectFile {
        name: "  ".into(),
        docs: docs
            .iter()
            .map(|p| project_file::DocRef {
                hash: hash(p),
                title: "x".into(),
                path: (*p).into(),
                size: 1,
                folder: None,
            })
            .collect(),
        ..f
    };
    let folder = Path::new("/noi/thu muc la");
    let (id, _) = project_file::open_folder(&db.user, folder, Some(&f), |_| true, NOW).unwrap();
    assert_eq!(
        project::get(&db.user, id).unwrap().unwrap().name,
        "thu muc la"
    );
    let got = doc::list(&db.user, id).unwrap();
    assert_eq!(got.len(), 5);
    assert!(got.iter().all(|d| d.path.is_none()));
}

/// DB khôi phục từ bản cũ, thư mục đã dời: PDF mà chỉ `project.json` biết phải về lại project.
#[test]
fn a_moved_folder_brings_back_what_an_old_db_does_not_know() {
    let db = Db::new();
    let p = db.project("p");
    db.doc(p, "cũ", &["x"]);
    let mut file = project_file::build(&db.user, p).unwrap();
    file.docs.push(project_file::DocRef {
        hash: hash("mới"),
        title: "mới".into(),
        path: "/sach/moi.pdf".into(),
        size: 1,
        folder: None,
    });
    let to = Path::new("/noi khac/p");
    let (q, how) = project_file::open_folder(&db.user, to, Some(&file), |_| false, NOW).unwrap();
    assert_eq!((q, how), (p, FolderOpened::Relocated));
    assert_eq!(project_file::build(&db.user, p).unwrap().docs, file.docs);
}

/// Đường dẫn bị bỏ qua vì không an toàn vẫn có thể là manh mối duy nhất về chỗ của file.
#[test]
fn a_dropped_path_is_kept_in_a_copy() {
    let dir = tempfile::tempdir().unwrap();
    let doc = |path: &str| project_file::DocRef {
        hash: hash("a"),
        title: "a".into(),
        path: path.into(),
        size: 1,
        folder: None,
    };
    let file = |path| project_file::ProjectFile {
        format: 1,
        id: "x".into(),
        name: "n".into(),
        docs: vec![doc(path)],
        folders: vec![],
        pdf_folder: None,
        note_folder: None,
        one_tree: false,
    };
    let count = || {
        std::fs::read_dir(dir.path().join(".zbook"))
            .unwrap()
            .count()
    };
    project_file::write(dir.path(), &file(r"\\nas\a.pdf"), &[]).unwrap();
    project_file::write(dir.path(), &file(""), &[]).unwrap();
    assert_eq!(count(), 2);
    project_file::write(dir.path(), &file("/sach/a.pdf"), &[]).unwrap();
    project_file::write(dir.path(), &file("/sach/b.pdf"), &[]).unwrap();
    assert_eq!(count(), 2, "đổi chỗ thường thì không cần giữ");
}

/// Không đọc được `project.json` thì không biết sắp đè lên cái gì.
#[test]
fn an_unreadable_project_json_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let at = project_file::location(dir.path());
    std::fs::create_dir_all(at.join("bên trong")).unwrap();
    let f = project_file::ProjectFile {
        format: 1,
        id: "x".into(),
        name: "n".into(),
        docs: vec![],
        folders: vec![],
        pdf_folder: None,
        note_folder: None,
        one_tree: false,
    };
    assert!(project_file::write(dir.path(), &f, &[]).is_err());
    assert!(at.join("bên trong").is_dir());
}
