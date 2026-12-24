//! Lớp luồng (07 mục 4.2, 4.3).

use crate::support::{Db, NOW, content, hash, new_doc};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zbook_core::query::Query;
use zbook_core::{PageIx, ProjectId};
use zbook_store::{
    Error, Fts5, Paths, Scope, Store, TextDb, doc, meta, page, progress, project, project_file,
    schema, search,
};

fn open(dir: &Path) -> Store {
    Store::open(dir, |m| eprintln!("{m}")).unwrap().0
}

fn make_project(store: &Store, folder: &Path) -> ProjectId {
    std::fs::create_dir_all(folder).unwrap();
    let folder = folder.to_owned();
    store
        .user(move |c| project::create(c, "p", &folder))
        .recv()
        .unwrap()
        .0
}

#[test]
fn panic_and_error_only_affect_their_own_command() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path());
    // Giữ luồng ghi để các lệnh sau dồn vào cùng một giao dịch.
    let hold = store.user(|_| {
        std::thread::sleep(Duration::from_millis(30));
        Ok(())
    });
    let ok1 = store.user(|c| meta::set(c, "a", Some("1")));
    let boom = store.user(|c| -> zbook_store::Result<()> {
        meta::set(c, "b", Some("dở dang"))?;
        panic!("cố ý")
    });
    let bad = store.user(|c| {
        meta::set(c, "c", Some("dở dang"))?;
        project::rename(c, ProjectId(99), "x")
    });
    let ok2 = store.user(|c| meta::set(c, "d", Some("2")));
    hold.recv().unwrap();
    ok1.recv().unwrap();
    assert!(matches!(boom.recv(), Err(Error::Panicked(m)) if m == "cố ý"));
    assert!(matches!(bad.recv(), Err(Error::NotFound(_))));
    ok2.recv().unwrap();
    let got = store
        .read(|c| {
            ["a", "b", "c", "d"]
                .map(|k| meta::get(c, k))
                .into_iter()
                .collect::<Result<Vec<_>, _>>()
        })
        .recv()
        .unwrap();
    assert_eq!(got, [Some("1".into()), None, None, Some("2".into())]);

    // Mọi luồng còn sống sau panic.
    for _ in 0..3 {
        assert!(
            store
                .read(|_| -> zbook_store::Result<()> { panic!() })
                .recv()
                .is_err()
        );
        assert!(
            store
                .text(|_| -> zbook_store::Result<()> { panic!() })
                .recv()
                .is_err()
        );
        let g = store.new_search();
        assert!(
            store
                .search(g, |_| -> zbook_store::Result<()> { panic!() })
                .recv()
                .is_err()
        );
    }
    assert_eq!(store.read(|_| Ok(1)).recv().unwrap(), 1);
    assert_eq!(store.text(|_| Ok(2)).recv().unwrap(), 2);
    let g = store.new_search();
    assert_eq!(store.search(g, |_| Ok(3)).recv().unwrap(), 3);
}

/// Kết quả chỉ về khi kết nối khác đã thấy dữ liệu, tức là đã commit.
#[test]
fn reply_means_committed() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path());
    let paths = Paths::new(dir.path());
    let other = schema::connect_read(&paths.text_db, &paths.user_db, 1024).unwrap();
    for i in 0..20 {
        let v = i.to_string();
        let w = v.clone();
        let reply = if i % 2 == 0 {
            store.user(move |c| meta::set(c, "k", Some(&w)))
        } else {
            store.user_lazy(move |c| meta::set(c, "k", Some(&w)))
        };
        reply.recv().unwrap();
        assert_eq!(meta::get(&other, "k").unwrap(), Some(v));
    }
}

#[test]
fn lazy_writes_share_one_transaction() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path());
    let start = Instant::now();
    let one = store.user_lazy(|c| meta::set(c, "x", Some("1")));
    one.recv().unwrap();
    assert!(start.elapsed() >= Duration::from_millis(45), "chờ gộp");
    let replies: Vec<_> = (0..500)
        .map(|i| store.user_lazy(move |c| meta::set(c, "x", Some(&i.to_string()))))
        .collect();
    for r in replies {
        r.recv().unwrap();
    }
}

#[test]
fn replies_can_be_awaited() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path());
    // Bộ chạy async tối giản: `Reply` không phụ thuộc runtime nào.
    struct Unpark(std::thread::Thread);
    impl std::task::Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut cx = std::task::Context::from_waker(&waker);
    let mut fut = std::pin::pin!(async {
        store.user(|c| meta::set_ocr_paused(c, true)).await?;
        store.read(meta::ocr_paused).await
    });
    let paused = loop {
        match fut.as_mut().poll(&mut cx) {
            std::task::Poll::Ready(r) => break r.unwrap(),
            std::task::Poll::Pending => std::thread::park(),
        }
    };
    assert!(paused);
}

#[test]
fn newer_search_cancels_older_one() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path());
    // Truy vấn dài vài phút nếu không ai hủy.
    let endless = |c: &rusqlite::Connection| {
        let n: i64 = c.query_row(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 3000000000)
             SELECT count(*) FROM n",
            [],
            |r| r.get(0),
        )?;
        Ok(n)
    };
    let old = store.new_search();
    let running = store.search(old, endless);
    let queued = store.search(old, endless);
    std::thread::sleep(Duration::from_millis(50));
    let start = Instant::now();
    let new = store.new_search();
    let fresh = store.search(new, |c| {
        Ok(c.query_row("SELECT 42", [], |r| r.get::<_, i64>(0))?)
    });
    assert_eq!(fresh.recv().unwrap(), 42);
    assert!(
        start.elapsed() < Duration::from_millis(200),
        "{:?}",
        start.elapsed()
    );
    assert!(running.recv().unwrap_err().is_cancelled());
    assert!(queued.recv().unwrap_err().is_cancelled());
    assert!(
        store
            .search(old, |_| Ok(()))
            .recv()
            .unwrap_err()
            .is_cancelled()
    );
    // Truy vấn vừa bắt đầu của lượt mới không bị hủy nhầm.
    for _ in 0..200 {
        let g = store.new_search();
        store
            .search(g, |c| {
                Ok(c.query_row("SELECT 1", [], |r| r.get::<_, i64>(0))?)
            })
            .recv()
            .unwrap();
    }
}

#[test]
fn import_extract_search_through_the_threads() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path());
    let p = make_project(&store, &dir.path().join("note"));
    let (d, _) = store
        .user(move |c| {
            let (d, how) = doc::add(c, p, &new_doc("a"), NOW)?;
            doc::set_opened(c, d, 40)?;
            Ok((d, how))
        })
        .recv()
        .unwrap();
    store
        .text(move |c| page::begin_doc(c, d, &hash("a"), &[(1.0, 1.0); 40]))
        .recv()
        .unwrap();
    let writes: Vec<_> = (0..40)
        .map(|i| store.text(move |c| page::write_ready(c, &content(d, i, "Bất đẳng thức Đê-các"))))
        .collect();
    for w in writes {
        w.recv().unwrap();
    }
    let g = store.new_search();
    let q = Query::parse("bat dang");
    let (q1, q2) = (q.clone(), q);
    let s1 = store.search(g, move |c| {
        search::first_hits(&Fts5(c), &q1, Scope::Project(p))
    });
    let s2 = store.search(g, move |c| search::ranked(&Fts5(c), &q2, Scope::Project(p)));
    assert_eq!(s1.recv().unwrap().len(), 40);
    assert_eq!(s2.recv().unwrap().total_pages, 40);
    store
        .user_lazy(move |c| progress::add_dwell(c, d, PageIx(0), 5000, NOW))
        .recv()
        .unwrap();
}

#[test]
fn project_json_follows_changes_and_close_flushes() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("note");
    let store = open(dir.path());
    let p = make_project(&store, &folder);
    let deadline = Instant::now() + Duration::from_secs(5);
    let written = loop {
        match project_file::read(&folder).unwrap() {
            Some(f) => break f,
            None if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            None => panic!("project.json không được ghi"),
        }
    };
    assert_eq!((written.name.as_str(), written.docs.len()), ("p", 0));

    store
        .user(move |c| doc::add(c, p, &new_doc("a"), NOW))
        .recv()
        .unwrap();
    store.close();
    let f = project_file::read(&folder).unwrap().unwrap();
    assert_eq!(f.docs[0].hash, hash("a"));
    assert!(matches!(store.user(|_| Ok(())).recv(), Err(Error::Closed)));
    assert!(matches!(store.read(|_| Ok(())).recv(), Err(Error::Closed)));
    store.close();
    drop(store);
    // WAL đã được dọn, không còn luồng nào giữ file.
    assert!(!dir.path().join("zbook.db-wal").exists());
    assert!(!dir.path().join("text.db-wal").exists());
}

/// `zbook.db` vừa khôi phục từ bản cũ, `project.json` có PDF mà DB không biết: lần đổi đầu tiên không được làm
/// mất danh sách đó, và mở project thì gộp lại.
#[test]
fn a_newer_project_json_survives_an_older_database() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("note");
    let store = open(dir.path());
    let p = make_project(&store, &folder);
    for t in ["a", "b", "go roi"] {
        store
            .user(move |c| doc::add(c, p, &new_doc(t), NOW))
            .recv()
            .unwrap();
    }
    store.close();
    let newer = project_file::read(&folder).unwrap().unwrap();
    assert_eq!(newer.docs.len(), 3);

    // DB quên hẳn "b"; còn "go roi" thì người dùng đã gỡ.
    let store = open(dir.path());
    store
        .user(move |c| {
            c.execute(
                "DELETE FROM project_doc WHERE doc_id = (SELECT id FROM doc WHERE title = 'b')",
                [],
            )?;
            let gone = doc::find_by_hash(c, &hash("go roi"))?.unwrap();
            doc::remove(c, p, gone, NOW)?;
            project::rename(c, p, "ten moi")
        })
        .recv()
        .unwrap();
    store.close();
    assert_eq!(project_file::read(&folder).unwrap().unwrap().docs.len(), 1);
    let at = project_file::location(&folder);
    let kept: Vec<_> = std::fs::read_dir(at.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|f| f.to_string_lossy().contains("project-cu-"))
        .collect();
    assert_eq!(kept.len(), 1);

    std::fs::copy(&kept[0], &at).unwrap();
    let store = open(dir.path());
    let on_disk = project_file::read(&folder).unwrap();
    store
        .user(move |c| project_file::refresh(c, p, on_disk.as_ref(), NOW))
        .recv()
        .unwrap();
    store.close();
    let f = project_file::read(&folder).unwrap().unwrap();
    let mut titles: Vec<_> = f.docs.iter().map(|d| d.title.as_str()).collect();
    titles.sort_unstable();
    assert_eq!((f.name.as_str(), titles), ("ten moi", vec!["a", "b"]));

    // Gỡ PDF bình thường thì không để lại bản chép; file bị xóa thì mở project là có lại.
    std::fs::remove_file(&at).unwrap();
    let store = open(dir.path());
    store
        .user(move |c| project_file::refresh(c, p, None, NOW))
        .recv()
        .unwrap();
    store.close();
    assert!(at.exists());
    let files = std::fs::read_dir(at.parent().unwrap()).unwrap().count();
    assert_eq!(files, 2);
}

#[test]
fn close_runs_everything_already_sent() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path());
    let done = Arc::new(AtomicU32::new(0));
    for i in 0..200 {
        let done = done.clone();
        drop(store.user_lazy(move |c| {
            done.fetch_add(1, Ordering::Relaxed);
            meta::set(c, "last", Some(&i.to_string()))
        }));
    }
    store.close();
    assert_eq!(done.load(Ordering::Relaxed), 200);
    let store = open(dir.path());
    let last = store.read(|c| meta::get(c, "last")).recv().unwrap();
    assert_eq!(last.as_deref(), Some("199"));
}

#[test]
fn daily_backup_and_index_rebuild_run_in_background() {
    let db = Db::new();
    let p = db.project("p");
    let texts = vec!["kỳ vọng"; 100];
    db.doc(p, "a", &texts);
    zbook_store::index::start_rebuild(&db.text).unwrap();
    let dir = db.close();
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    let (store, report) =
        Store::open(dir.path(), move |m| sink.lock().unwrap().push(m.to_owned())).unwrap();
    assert_eq!(report.text, TextDb::RebuildingIndex);
    let backups = Paths::new(dir.path()).backups;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let g = store.new_search();
        let hits = store
            .search(g, |c| {
                search::first_hits(&Fts5(c), &Query::parse("ky vong"), Scope::All)
            })
            .recv()
            .unwrap();
        if hits.len() == 100 && !zbook_store::backup::list(&backups).unwrap().is_empty() {
            break;
        }
        assert!(Instant::now() < deadline, "{} trang", hits.len());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(store.backup_now().recv().unwrap().exists());
    store.close();
    assert!(log.lock().unwrap().is_empty(), "{log:?}");
}

/// Chỉ mục hỏng lúc đang chạy: truy vấn báo lỗi, rồi chỉ mục tự dựng lại trong cùng phiên.
#[test]
fn corrupt_index_heals_while_running() {
    let db = Db::new();
    let p = db.project("p");
    db.doc(p, "a", &["kỳ vọng"; 50]);
    let dir = db.close();
    let store = open(dir.path());
    store
        .text(|c| {
            c.execute("UPDATE page_fts_data SET block = x'00' WHERE id > 10", [])?;
            Ok(())
        })
        .recv()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut failures = 0;
    loop {
        let g = store.new_search();
        match store
            .search(g, |c| {
                search::first_hits(&Fts5(c), &Query::parse("ky vong"), Scope::All)
            })
            .recv()
        {
            Ok(h) if h.len() == 50 => break,
            Ok(_) => {}
            Err(Error::Corrupt(_)) => failures += 1,
            Err(e) => panic!("{e}"),
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(failures > 0);
}
