//! N7, phần DB: tắt ngang lúc nào cũng không mất trang đã xong, và trang dở vẫn nằm trong hàng đợi.

use crate::support::{Db, NOW, content, count, hash, new_doc};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::Duration;
use tempfile::TempDir;
use zbook_core::query::Query;
use zbook_core::{DocId, PageIx};
use zbook_store::page::{self, OcrReason, PageState};
use zbook_store::{Fts5, Scope, Store, doc, search};

const PAGES: u32 = 4000;

fn scanned(db: &Db, pages: u32) -> DocId {
    let p = db.project("p");
    let (d, _) = doc::add(&db.user, p, &new_doc("scan"), NOW).unwrap();
    doc::set_opened(&db.user, d, pages).unwrap();
    page::begin_doc(
        &db.text,
        d,
        &hash("scan"),
        &vec![(1.0, 1.0); pages as usize],
    )
    .unwrap();
    for i in 0..pages {
        page::need_ocr(&db.text, d, PageIx(i), OcrReason::NoText).unwrap();
    }
    d
}

fn page_words(i: u32) -> String {
    format!("trang so{i} nhận dạng kỳ vọng {}", "chữ ".repeat(200))
}

#[test]
fn unfinished_write_leaves_the_page_in_the_queue() {
    let db = Db::new();
    let d = scanned(&db, 3);
    page::write_ready(&db.text, &content(d, 0, &page_words(0))).unwrap();
    db.text.execute_batch("BEGIN IMMEDIATE").unwrap();
    page::write_ready(&db.text, &content(d, 1, &page_words(1))).unwrap();
    // Đóng khi chưa commit, như tiến trình bị giết.
    let db = db.reopen();
    let r = db.reader();
    assert_eq!(
        page::queue(&r, PageState::NeedOcr).unwrap(),
        [(d, PageIx(1)), (d, PageIx(2))]
    );
    assert_eq!(
        page::info(&r, d, PageIx(0)).unwrap().unwrap().state,
        PageState::Ready
    );
    assert_eq!(page::text(&r, d, PageIx(1)).unwrap(), None);
    assert_eq!(count(&db.text, "SELECT count(*) FROM page_fts"), 1);
}

/// Tiến trình con: ghi trang liên tục qua `Store` và in số trang đã được xác nhận commit.
#[test]
#[ignore = "chỉ chạy như tiến trình con của killed_process_keeps_finished_pages"]
fn child_writer() {
    let Ok(dir) = std::env::var("ZBOOK_CRASH_DIR") else {
        return;
    };
    let (store, _) = Store::open(dir.as_ref(), |_| {}).unwrap();
    let todo = store
        .read(|c| page::queue(c, PageState::NeedOcr))
        .recv()
        .unwrap();
    for chunk in todo.chunks(20) {
        let sent: Vec<_> = chunk
            .iter()
            .map(|&(d, p)| {
                let c = content(d, p.0, &page_words(p.0));
                (p, store.text(move |t| page::write_ready(t, &c)))
            })
            .collect();
        for (p, reply) in sent {
            reply.recv().unwrap();
            println!("\ndone {}", p.0);
        }
    }
}

#[test]
fn killed_process_keeps_finished_pages() {
    let db = Db::new();
    let d = scanned(&db, PAGES);
    let mut dir: TempDir = db.close();
    let mut acked: Vec<u32> = Vec::new();
    for round in 0..8u64 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "crash::child_writer", "--ignored", "--nocapture"])
            .env("ZBOOK_CRASH_DIR", dir.path())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        // Chờ trang đầu xong rồi giết ở một điểm lệch dần.
        while out.read_line(&mut line).unwrap() > 0 && !line.starts_with("done") {
            line.clear();
        }
        std::thread::sleep(Duration::from_millis(3 + round * 7));
        child.kill().unwrap();
        child.wait().unwrap();
        while line.starts_with("done") || !line.is_empty() {
            if let Some(n) = line
                .trim()
                .strip_prefix("done ")
                .and_then(|n| n.parse().ok())
            {
                acked.push(n);
            }
            line.clear();
            if out.read_line(&mut line).unwrap() == 0 {
                break;
            }
        }

        let db = Db::at(dir);
        assert_eq!(db.report.text, zbook_store::TextDb::Opened);
        assert!(db.report.reconciled.incomplete.is_empty());
        let r = db.reader();
        let todo: Vec<u32> = page::queue(&r, PageState::NeedOcr)
            .unwrap()
            .iter()
            .map(|(_, p)| p.0)
            .collect();
        assert!(
            !todo.is_empty(),
            "con làm xong trước khi bị giết: tăng PAGES"
        );
        let again: Vec<_> = acked.iter().filter(|p| todo.contains(p)).collect();
        assert!(again.is_empty(), "trang đã xong phải làm lại: {again:?}");
        // "Đã xong" luôn nghĩa là đã tìm được, và "chưa xong" là chưa có gì.
        assert_eq!(
            count(
                &r,
                "SELECT count(*) FROM page WHERE (state = 'ready') <> (text IS NOT NULL)"
            ),
            0
        );
        let ready = count(&r, "SELECT count(*) FROM page WHERE state = 'ready'");
        assert_eq!(count(&r, "SELECT count(*) FROM page_fts"), ready);
        for p in acked.iter().rev().take(5) {
            let hits =
                search::first_hits(&Fts5(&r), &Query::parse(&format!("\"so{p}\"")), Scope::All)
                    .unwrap();
            assert_eq!(hits.len(), 1);
            assert_eq!((hits[0].doc, hits[0].page), (d, PageIx(*p)));
        }
        drop(r);
        dir = db.close();
    }
    assert!(!acked.is_empty());
}
