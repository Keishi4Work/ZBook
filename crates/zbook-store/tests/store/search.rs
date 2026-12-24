//! 07 mục 6, tiêu chí N6.

use crate::support::{Db, NOW, hash};
use proptest::prelude::*;
use zbook_core::query::Query;
use zbook_core::{DocId, PageIx};
use zbook_store::index::Match;
use zbook_store::search::{self, all_terms, first_hits, more, ranked, wants_all_terms};
use zbook_store::{Fts5, PageHit, Scope, doc, note, project};

fn first(db: &Db, q: &str, scope: Scope) -> Vec<PageHit> {
    first_hits(&Fts5(&db.reader()), &Query::parse(q), scope).unwrap()
}

fn pages(hits: &[PageHit]) -> Vec<(DocId, u32)> {
    hits.iter().map(|h| (h.doc, h.page.0)).collect()
}

fn marked(text: &str, marks: &[std::ops::Range<u32>]) -> Vec<String> {
    marks
        .iter()
        .map(|r| {
            text.chars()
                .skip(r.start as usize)
                .take(r.len())
                .collect::<String>()
        })
        .collect()
}

/// N6, phần kho: không dấu tìm được có dấu, và tô đúng chữ.
#[test]
fn n6_unaccented_finds_accented() {
    let db = Db::new();
    let p = db.project("xac suat");
    let d = db.doc(
        p,
        "giao trinh",
        &[
            "Trang bìa",
            "Định nghĩa kỳ vọng có điều kiện là phép chiếu trực giao.",
            "Đi qua con đường cũ, ĐƯỜNG mới.",
        ],
    );
    let r = db.reader();
    for (typed, page, mark) in [
        ("ky vong", 1, vec!["kỳ vọng"]),
        ("duong", 2, vec!["đường", "ĐƯỜNG"]),
        ("đường", 2, vec!["đường", "ĐƯỜNG"]),
        ("KỲ VỌNG", 1, vec!["kỳ vọng"]),
    ] {
        let q = Query::parse(typed);
        let scope = Scope::Project(p);
        assert_eq!(pages(&first(&db, typed, scope)), [(d, page)], "{typed}");
        let ranked = ranked(&Fts5(&r), &q, scope).unwrap();
        assert_eq!(ranked.total_pages, 1);
        assert_eq!(pages(&ranked.groups[0].hits), [(d, page)]);

        let text = zbook_store::page::text(&r, d, PageIx(page))
            .unwrap()
            .unwrap();
        let hits = search::hits_on_page(&r, &q, d, PageIx(page)).unwrap();
        let ranges: Vec<_> = hits.iter().map(|h| h.range.clone()).collect();
        assert_eq!(marked(&text.text, &ranges), mark, "{typed}");

        let s = &search::snippets(&r, &q, &[(d, PageIx(page))]).unwrap()[0].snippet;
        assert_eq!(marked(&s.text, &s.marks), mark, "{typed}");
    }
}

/// Gõ dở từ vẫn ra, vì từ cuối là tiền tố; trong ngoặc kép thì không.
#[test]
fn last_word_is_a_prefix_unless_quoted() {
    let db = Db::new();
    let p = db.project("p");
    let d = db.doc(p, "a", &["kỳ vọng có điều kiện"]);
    for typed in ["k", "ky v", "ky vong co di", "vọ"] {
        assert_eq!(pages(&first(&db, typed, Scope::All)), [(d, 0)], "{typed}");
    }
    assert!(first(&db, "\"ky vo\"", Scope::All).is_empty());
    assert_eq!(pages(&first(&db, "\"ky vong\"", Scope::All)), [(d, 0)]);
}

#[test]
fn exact_accents_come_first() {
    let db = Db::new();
    let p = db.project("p");
    // Trang sai dấu đứng trước theo số trang và lặp nhiều lần hơn, nên chỉ quy tắc đúng dấu mới đưa trang 2 lên.
    let d = db.doc(
        p,
        "a",
        &["đương đương đương đương", "duong", "một con đường"],
    );
    let r = db.reader();
    let q = Query::parse("đường");

    let hits = first(&db, "đường", Scope::Project(p));
    assert_eq!((hits[0].page, hits[0].accent_exact), (PageIx(2), true));
    assert_eq!(hits.len(), 3);
    assert!(hits[1..].iter().all(|h| !h.accent_exact));

    let s2 = ranked(&Fts5(&r), &q, Scope::Project(p)).unwrap();
    assert_eq!(s2.groups[0].hits[0], hits[0]);
    assert_eq!((s2.total_pages, s2.groups[0].total), (3, 3));

    // Giữa các file cũng vậy.
    let wrong = db.doc(p, "b", &["đương đương đương"]);
    let s2 = ranked(&Fts5(&db.reader()), &q, Scope::Project(p)).unwrap();
    let order: Vec<_> = s2.groups.iter().map(|g| g.doc).collect();
    assert_eq!(order, [d, wrong]);
}

#[test]
fn scopes() {
    let db = Db::new();
    let (p1, p2, gone) = (db.project("p1"), db.project("p2"), db.project("bi go"));
    let a = db.doc(p1, "a", &["tich phan"]);
    let b = db.doc(p1, "b", &["khac", "tich phan"]);
    let c = db.doc(p2, "c", &["tich phan"]);
    let shared = db.doc(p1, "chung", &["tich phan"]);
    doc::add(&db.user, p2, &crate::support::new_doc("chung"), NOW).unwrap();
    db.doc(gone, "d", &["tich phan"]);
    project::remove(&db.user, gone, NOW).unwrap();

    let docs = |s| {
        let mut v: Vec<_> = first(&db, "tich phan", s).iter().map(|h| h.doc).collect();
        v.sort();
        v
    };
    assert_eq!(docs(Scope::Doc(b)), [b]);
    assert_eq!(docs(Scope::Project(p1)), [a, b, shared]);
    assert_eq!(docs(Scope::Project(p2)), [c, shared]);
    assert_eq!(docs(Scope::All), [a, b, c, shared]);

    doc::remove(&db.user, p1, shared, NOW).unwrap();
    assert_eq!(docs(Scope::Project(p1)), [a, b]);
    assert_eq!(docs(Scope::All), [a, b, c, shared], "vẫn còn ở p2");
}

/// Mỗi file 5 trang đầu, phần còn lại qua `more`, ghép lại thành đủ và không trùng.
#[test]
fn groups_and_more() {
    let db = Db::new();
    let p = db.project("p");
    let texts: Vec<String> = (0..13)
        .map(|i| format!("ma tran {}", "x ".repeat(i)))
        .collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let big = db.doc(p, "lon", &refs);
    let small = db.doc(p, "nho", &["ma tran", "khong co"]);
    let r = db.reader();
    let q = Query::parse("ma tran");
    let s2 = ranked(&Fts5(&r), &q, Scope::Project(p)).unwrap();
    assert_eq!(s2.total_pages, 14);
    let g = s2.groups.iter().find(|g| g.doc == big).unwrap();
    assert_eq!((g.total, g.hits.len()), (13, 5));
    let g2 = s2.groups.iter().find(|g| g.doc == small).unwrap();
    assert_eq!((g2.total, g2.hits.len()), (1, 1));

    let mut all = g.hits.clone();
    all.extend(more(&Fts5(&r), &q, Match::Phrase, big, 5, 5).unwrap());
    all.extend(more(&Fts5(&r), &q, Match::Phrase, big, 10, 5).unwrap());
    assert_eq!(
        all,
        more(&Fts5(&r), &q, Match::Phrase, big, 0, 100).unwrap()
    );
    let mut nums: Vec<_> = all.iter().map(|h| h.page.0).collect();
    nums.sort();
    assert_eq!(nums, (0..13).collect::<Vec<_>>());

    let in_order = search::pages_in_doc(&Fts5(&r), &q, big).unwrap();
    assert_eq!(
        pages(&in_order),
        (0..13).map(|i| (big, i)).collect::<Vec<_>>()
    );
}

#[test]
fn all_terms_only_adds_pages_without_the_phrase() {
    let db = Db::new();
    let p = db.project("p");
    let d = db.doc(
        p,
        "a",
        &["hội tụ đều", "hội rồi mới tụ", "chỉ có hội", "tụ rồi hội"],
    );
    let r = db.reader();
    let q = Query::parse("hội tụ");
    let s2 = ranked(&Fts5(&r), &q, Scope::Project(p)).unwrap();
    assert_eq!(pages(&s2.groups[0].hits), [(d, 0)]);
    assert!(wants_all_terms(&q, s2.total_pages));
    assert!(!wants_all_terms(&q, 20));
    assert!(!wants_all_terms(&Query::parse("hội"), 0));
    assert!(!wants_all_terms(&Query::parse("\"hội tụ\""), 0));

    let s3 = all_terms(&Fts5(&r), &q, Scope::Project(p)).unwrap();
    let mut got = pages(&s3.groups[0].hits);
    got.sort();
    assert_eq!(got, [(d, 1), (d, 3)]);
    assert_eq!(
        more(&Fts5(&r), &q, Match::AllTerms, d, 0, 10).unwrap(),
        s3.groups[0].hits
    );
}

#[test]
fn fts_syntax_is_plain_text() {
    let db = Db::new();
    let p = db.project("p");
    let d = db.doc(
        p,
        "a",
        &["a AND b", "near me", "x-y z* (q) \"trich\" fold:abc"],
    );
    for typed in [
        "\"",
        "\"\"",
        "'",
        "*",
        "**",
        "(",
        ")",
        "()",
        "AND",
        "OR NOT",
        "NOT",
        "NEAR(a b, 2)",
        "a AND",
        "body:",
        "body:a",
        "fold:abc",
        "{body fold}:x",
        "^a",
        "a^",
        "-",
        "x-y",
        "x-y z*",
        "\"x",
        "x\"y",
        ":",
        ";",
        "--",
        "/*",
        "a + b",
        "\\",
        "\0",
        "%",
        "_",
        "\n",
        "…",
        "🙂",
        "é\u{301}",
        "a\u{0}b",
    ] {
        let q = Query::parse(typed);
        let r = db.reader();
        for scope in [Scope::All, Scope::Project(p), Scope::Doc(d)] {
            first_hits(&Fts5(&r), &q, scope).unwrap_or_else(|e| panic!("{typed:?}: {e}"));
            ranked(&Fts5(&r), &q, scope).unwrap_or_else(|e| panic!("{typed:?}: {e}"));
            all_terms(&Fts5(&r), &q, scope).unwrap_or_else(|e| panic!("{typed:?}: {e}"));
            for how in [Match::Phrase, Match::AllTerms] {
                search::notes(&r, &q, how, scope, None, 10)
                    .unwrap_or_else(|e| panic!("{typed:?}: {e}"));
            }
        }
    }
    assert_eq!(pages(&first(&db, "a AND b", Scope::All)), [(d, 0)]);
    assert_eq!(pages(&first(&db, "fold:abc", Scope::All)), [(d, 2)]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// Gõ gì cũng không lỗi, và S1, S2 thấy cùng một tập trang.
    #[test]
    fn any_input_is_safe(typed in "\\PC{0,20}|[a-c \"*():^+-]{0,12}") {
        let db = Db::new();
        let p = db.project("p");
        db.doc(p, "a", &["a b c", "cab \"b\" a-c", "đường a^b", "🙂 c"]);
        let r = db.reader();
        let q = Query::parse(&typed);
        let mut s1 = pages(&first_hits(&Fts5(&r), &q, Scope::All).unwrap());
        let s2 = ranked(&Fts5(&r), &q, Scope::All).unwrap();
        let mut s2: Vec<_> = s2.groups.iter().flat_map(|g| pages(&g.hits)).collect();
        s1.sort();
        s2.sort();
        prop_assert_eq!(s1, s2);
        all_terms(&Fts5(&r), &q, Scope::All).unwrap();
    }
}

#[test]
fn notes_are_searched_too() {
    let db = Db::new();
    let (p, other) = (db.project("p"), db.project("khac"));
    let add = |project, path: &str, text: &str| {
        let id = note::create(&db.user, project, path, path).unwrap();
        let h = *blake3::hash(text.as_bytes()).as_bytes();
        note::set_content_hash(&db.user, id, h).unwrap();
        note::index(&db.text, id, project, h, text).unwrap();
        id
    };
    let link = format!(
        "> phép chiếu trực giao\n> [GT, tr. 3](zbook://doc/{}?p=3&s=1&e=4&r=1)",
        &hash("a").to_hex()[..16]
    );
    let a = add(p, "a.md", &format!("Kỳ vọng là gì\n\n{link}"));
    let b = add(p, "b.md", "ky vong khong dau");
    let c = add(other, "c.md", "kỳ vọng ở project khác");
    let r = db.reader();
    let ids = |q: &str, s| -> Vec<_> {
        search::notes(&r, &Query::parse(q), Match::Phrase, s, None, 10)
            .unwrap()
            .into_iter()
            .map(|h| h.note)
            .collect()
    };
    assert_eq!(ids("kỳ vọng", Scope::Project(p)), [a, b], "đúng dấu trước");
    assert_eq!(ids("ky vong", Scope::All).len(), 3);
    assert_eq!(ids("project khac", Scope::All), [c]);
    assert!(ids("ky vong", Scope::Doc(DocId(1))).is_empty());
    let find = |q: &str, how, only| {
        search::notes(&r, &Query::parse(q), how, Scope::All, only, 10).unwrap()
    };
    let hit = &find("chiếu trực", Match::Phrase, None)[0];
    let marks: Vec<_> = hit.hits.iter().map(|h| h.range.clone()).collect();
    assert_eq!(marked(&hit.text, &marks), ["chiếu trực"]);
    assert_eq!(find("ky vong", Match::Phrase, Some(b)).len(), 1);
    // Đủ từ nhưng không thành cụm; note đã khớp cụm thì không lặp lại
    let loose = find("vọng kỳ", Match::AllTerms, None);
    assert_eq!(loose.len(), 3);
    assert!(find("kỳ vọng", Match::AllTerms, None).is_empty());

    // Dấu ở lề PDF: link đếm từ 1, DB đếm từ 0.
    let back = note::backlinks(&r, hash("a").prefix(), PageIx(2)).unwrap();
    assert_eq!(back.len(), 1);
    assert_eq!((back[0].note, back[0].anchor.start.ch), (a, 1));

    // Ghi lại thì thay hẳn bản cũ.
    note::index(&db.text, a, p, [9; 32], "noi dung moi").unwrap();
    assert!(
        note::backlinks(&r, hash("a").prefix(), PageIx(2))
            .unwrap()
            .is_empty()
    );
    assert_eq!(ids("kỳ vọng", Scope::Project(p)), [b]);
}

#[test]
fn recent_searches() {
    let db = Db::new();
    let c = &db.user;
    for (i, q) in ["mot", "hai", "ba", "mot", "  "].iter().enumerate() {
        search::remember(c, q, i as i64).unwrap();
    }
    assert_eq!(search::recent(c, 2).unwrap(), ["mot", "ba"]);
    search::forget(c, Some("mot")).unwrap();
    assert_eq!(search::recent(c, 10).unwrap(), ["ba", "hai"]);
    for i in 0..200 {
        search::remember(c, &format!("q{i}"), 100 + i).unwrap();
    }
    assert_eq!(search::recent(c, 1000).unwrap().len(), search::RECENT_KEEP);
    search::forget(c, None).unwrap();
    assert!(search::recent(c, 10).unwrap().is_empty());
}
