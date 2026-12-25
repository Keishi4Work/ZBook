//! PDF đã đổi nội dung: bản mới đứng vào chỗ bản cũ.

use crate::library::anchor;
use crate::support::{Db, NOW, count, hash, new_doc};
use std::path::Path;
use zbook_core::PageIx;
use zbook_store::doc::{self, Added, DocState};
use zbook_store::mark::{self, MarkKind};
use zbook_store::passage::{self, Attempt};
use zbook_store::progress::{self, DocView, ReadSource};
use zbook_store::{note, project_file};

fn said(db: &Db, file: &str) -> i64 {
    let attempt = Attempt {
        anchor: anchor(file, (0, 0), (0, 3)),
        said: "lời em".to_owned(),
        parent: None,
        note: None,
        headline: None,
        result: None,
    };
    passage::say(&db.user, &attempt, NOW).unwrap()
}

#[test]
fn new_content_takes_the_place_of_the_old() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let a = db.doc(p, "a", &["1", "2", "3"]);
    db.doc(p, "b", &["1"]);
    let companion = note::create(c, p, "a.md", "a").unwrap();
    doc::set_companion(c, p, a, Some(companion)).unwrap();
    progress::mark_read(c, a, [PageIx(1)], ReadSource::Auto, NOW).unwrap();
    mark::add(c, MarkKind::Stuck, &anchor("a", (0, 0), (0, 3)), None, NOW).unwrap();
    said(&db, "a");
    doc::add_crash(c, a, PageIx(0)).unwrap();
    doc::add_crash(c, a, PageIx(0)).unwrap();
    doc::set_state(c, a, DocState::Broken, Some("cũ")).unwrap();

    let path = Path::new("/pdf/a.pdf");
    let id = doc::replace(c, a, &hash("a2"), path, 7, 9, NOW).unwrap();
    assert_eq!(id, a);
    let d = doc::list(c, p).unwrap().remove(0);
    assert_eq!((d.doc.id, d.doc.hash, d.doc.size), (a, hash("a2"), 7));
    assert_eq!((d.doc.state, d.doc.page_count), (DocState::Checking, None));
    assert_eq!(d.companion_note, Some(companion));
    let paths = doc::paths(c, a).unwrap();
    assert_eq!((paths.len(), paths[0].size, paths[0].mtime), (1, 7, 9));
    assert!(doc::blocked_pages(c, a).unwrap().is_empty());
    assert!(progress::pages(c, a).unwrap()[0].read);
    assert_eq!(mark::list(c, a).unwrap()[0].anchor.doc, hash("a2"));
    let kept = passage::in_project(c, p).unwrap();
    assert!(kept.iter().all(|k| k.anchor.doc == hash("a2")));
    assert!(kept.iter().any(|k| k.said.as_deref() == Some("lời em")));

    // Link trong ghi chú còn mang hash cũ, qua mấy lần thay cũng vẫn tìm ra
    doc::replace(c, a, &hash("a3"), path, 8, 10, NOW).unwrap();
    for old in ["a", "a2", "a3"] {
        assert_eq!(
            doc::find_by_prefix(c, hash(old).prefix()).unwrap(),
            Some(a),
            "{old}"
        );
    }
    let mut old = vec![hash("a"), hash("a2")];
    old.sort();
    assert_eq!(doc::old_hashes(c, a).unwrap(), old);

    // Về lại bản đầu
    doc::replace(c, a, &hash("a"), path, 1000, 1, NOW).unwrap();
    assert_eq!(
        doc::find_by_prefix(c, hash("a3").prefix()).unwrap(),
        Some(a)
    );
    assert_eq!(doc::old_hashes(c, a).unwrap().len(), 2);

    // Bản cũ được thêm lại thành một PDF riêng thì link của nó về đúng nó
    let (own, added) = doc::add(c, p, &new_doc("a2"), NOW).unwrap();
    assert_eq!(added, Added::New);
    assert_eq!(
        doc::find_by_prefix(c, hash("a2").prefix()).unwrap(),
        Some(own)
    );
    assert_eq!(doc::old_hashes(c, a).unwrap(), [hash("a3")]);
}

#[test]
fn the_same_content_only_moves_the_path() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let a = db.doc(p, "a", &["1"]);
    let id = doc::replace(c, a, &hash("a"), Path::new("/x/a.pdf"), 1000, 5, NOW + 1).unwrap();
    assert_eq!(id, a);
    let d = doc::list(c, p).unwrap().remove(0);
    assert_eq!((d.doc.state, d.doc.page_count), (DocState::Ok, Some(1)));
    assert_eq!(d.path.as_deref(), Some(Path::new("/x/a.pdf")));
    assert!(doc::old_hashes(c, a).unwrap().is_empty());
}

/// Người dùng đã thêm bản mới thành một PDF riêng trước khi bấm "Dùng bản mới".
#[test]
fn new_content_that_is_already_a_pdf_absorbs_the_old() {
    let db = Db::new();
    let c = &db.user;
    let (p, q, r) = (db.project("p"), db.project("q"), db.project("r"));
    let a = db.doc(p, "a", &["1", "2"]);
    let b = db.doc(p, "b", &["1", "2"]);
    let new = db.doc(p, "moi", &["1", "2"]);
    // q chỉ có bản cũ; r từng gỡ bản mới
    for (project, name) in [(q, "a"), (r, "a"), (r, "b"), (r, "moi")] {
        doc::add(c, project, &new_doc(name), NOW).unwrap();
    }
    doc::remove(c, r, new, NOW).unwrap();
    let companion = note::create(c, p, "a.md", "a").unwrap();
    doc::set_companion(c, p, a, Some(companion)).unwrap();
    progress::mark_read(c, a, [PageIx(0)], ReadSource::Manual, NOW).unwrap();
    progress::mark_read(c, a, [PageIx(1)], ReadSource::Manual, NOW).unwrap();
    progress::mark_read(c, new, [PageIx(1)], ReadSource::Auto, NOW).unwrap();
    progress::add_dwell(c, new, PageIx(0), 10, NOW).unwrap();
    let view = DocView {
        page: PageIx(1),
        y_frac: 0.5,
        zoom: 1.0,
        fit: "width".into(),
    };
    progress::save_view(c, a, &view, NOW).unwrap();
    mark::add(
        c,
        MarkKind::Highlight,
        &anchor("a", (0, 0), (0, 3)),
        Some(1),
        NOW,
    )
    .unwrap();
    said(&db, "a");
    doc::replace(c, a, &hash("a1"), Path::new("/pdf/a.pdf"), 1, 1, NOW).unwrap();

    let id = doc::replace(c, a, &hash("moi"), Path::new("/pdf/a.pdf"), 1000, 1, NOW).unwrap();
    assert_eq!(id, new);
    let docs = |p| -> Vec<_> {
        let list = doc::list(c, p).unwrap();
        list.iter().map(|d| d.doc.id).collect()
    };
    assert_eq!(docs(p), [b, new], "đang ở đâu thì ở yên đó");
    assert_eq!(docs(q), [new]);
    assert_eq!(docs(r), [new, b], "về đúng chỗ của bản cũ");
    assert_eq!(doc::list(c, p).unwrap()[1].companion_note, Some(companion));
    let read = progress::pages(c, new).unwrap();
    let read: Vec<_> = read.iter().map(|p| (p.page.0, p.read, p.source)).collect();
    assert_eq!(
        read,
        [
            (0, true, Some(ReadSource::Manual)),
            (1, true, Some(ReadSource::Auto))
        ]
    );
    assert_eq!(progress::view(c, new).unwrap(), Some(view));
    assert!(
        mark::list(c, new)
            .unwrap()
            .iter()
            .any(|m| m.color == Some(1) && m.anchor.doc == hash("moi"))
    );
    assert_eq!(passage::in_project(c, p).unwrap()[0].doc, new);
    assert!(doc::get(c, a).unwrap().is_none());
    for old in ["a", "a1", "moi"] {
        assert_eq!(
            doc::find_by_prefix(c, hash(old).prefix()).unwrap(),
            Some(new)
        );
    }
    assert_eq!(count(c, "SELECT count(*) FROM pragma_foreign_key_check"), 0);
}

/// `project.json` trên đĩa còn ghi bản cũ (app tắt trước khi kịp ghi lại): mở project không làm bản cũ sống lại.
#[test]
fn an_old_project_json_does_not_bring_the_old_content_back() {
    let db = Db::new();
    let c = &db.user;
    let p = db.project("p");
    let a = db.doc(p, "a", &["1"]);
    let before = project_file::build(c, p).unwrap();
    doc::replace(c, a, &hash("a2"), Path::new("/pdf/a.pdf"), 7, 9, NOW).unwrap();
    let folder = zbook_store::project::get(c, p).unwrap().unwrap().folder;
    project_file::open_folder(c, &folder, Some(&before), |_| true, NOW).unwrap();
    assert_eq!(doc::list(c, p).unwrap().len(), 1);
    assert_eq!(project_file::build(c, p).unwrap().docs[0].hash, hash("a2"));
}
