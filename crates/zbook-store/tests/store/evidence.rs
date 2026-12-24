//! 07 mục 9.6: trang làm căn cứ cho câu hỏi tự gõ.

use crate::support::{Db, NOW};
use zbook_core::text::quality::Lang;
use zbook_core::{DocId, PageIx};
use zbook_store::doc;
use zbook_store::evidence::{Evidence, frequency, has_other_language, pages};
use zbook_store::page::set_lang;
use zbook_store::progress::{ReadSource, mark_read};

fn terms(list: &[&str]) -> Vec<String> {
    list.iter().map(|t| t.to_string()).collect()
}

fn at(found: &[Evidence]) -> Vec<(DocId, u32, bool)> {
    (found.iter())
        .map(|e| (e.doc, e.page.0, e.is_read))
        .collect()
}

#[test]
fn any_keyword_is_enough_and_read_pages_have_their_own_list() {
    let db = Db::new();
    let p = db.project("p");
    let texts = [
        "Trang bìa",
        "Kỳ vọng là trung bình có trọng số.",
        "Hội tụ theo xác suất: xác suất lệch quá ε dần về không.",
        "Hội tụ hầu chắc chắn mạnh hơn.",
    ];
    let d = db.doc(p, "giao trinh", &texts);
    let other = db.project("khác");
    db.doc(other, "ngoài", &["Hội tụ theo xác suất"]);
    mark_read(&db.user, d, [PageIx(3)], ReadSource::Auto, NOW).unwrap();
    let r = db.reader();
    let asked = terms(&["hoi tu", "xac suat"]);
    let found = pages(&r, p, &asked, false, 20).unwrap();
    assert_eq!(at(&found), [(d, 2, false), (d, 3, true)]);
    assert_eq!(found[0].text, texts[2]);
    let read = pages(&r, p, &asked, true, 20).unwrap();
    assert_eq!(at(&read), [(d, 3, true)]);
    assert_eq!(pages(&r, p, &asked, false, 1).unwrap().len(), 1);
    // Cụm phải liền nhau, và số trang tính riêng trong project
    let counted = terms(&["hoi tu", "xac suat", "vong ky", "ky"]);
    assert_eq!(frequency(&r, p, &counted).unwrap(), (vec![2, 1, 0, 1], 4));
}

/// Câu hỏi là chữ người dùng gõ: từ khóa của FTS5 không được có tác dụng.
#[test]
fn words_of_the_query_language_are_only_words() {
    let db = Db::new();
    let p = db.project("p");
    let d = db.doc(p, "logic", &["A or B, not C", "near the end"]);
    let r = db.reader();
    for (asked, want) in [
        ("or", vec![(d, 0, false)]),
        ("near", vec![(d, 1, false)]),
        ("not c", vec![(d, 0, false)]),
        ("\"", vec![]),
        ("", vec![]),
    ] {
        let found = pages(&r, p, &terms(&[asked]), false, 20).unwrap();
        assert_eq!(at(&found), want, "{asked:?}");
        frequency(&r, p, &terms(&[asked])).unwrap();
    }
    assert_eq!(pages(&r, p, &[], false, 20).unwrap(), []);
}

#[test]
fn knows_when_a_book_is_in_another_language() {
    let db = Db::new();
    let p = db.project("p");
    let (vi, en) = (db.doc(p, "vi", &["a"]), db.doc(p, "en", &["b"]));
    set_lang(&db.text, vi, Some(Lang::Vi)).unwrap();
    let other = |lang| has_other_language(&db.reader(), p, lang).unwrap();
    // Chưa đoán được tiếng của file thì coi như không có
    assert!(!other(Lang::Vi));
    set_lang(&db.text, en, Some(Lang::En)).unwrap();
    assert!(other(Lang::Vi));
    doc::remove(&db.user, p, en, NOW).unwrap();
    assert!(!other(Lang::Vi));
}
