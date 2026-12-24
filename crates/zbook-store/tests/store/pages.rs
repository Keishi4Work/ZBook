//! Ghi trang, hàng đợi, đếm trạng thái (07 mục 3.3, 5.4).

use crate::support::{Db, NOW, content, count, hash, new_doc};
use zbook_core::PageIx;
use zbook_core::anchor::PageTexts;
use zbook_core::text::quality::Lang;
use zbook_store::doc::{self, DocState};
use zbook_store::page::{self, OcrReason, PageState, TextSource, TextStatus};
use zbook_store::{Error, project};

#[test]
fn life_of_a_page() {
    let db = Db::new();
    let p = db.project("p");
    let (d, _) = doc::add(&db.user, p, &new_doc("a"), NOW).unwrap();
    let t = &db.text;
    let counts = |d| page::counts(t, d).unwrap();
    assert_eq!(counts(d).status(), TextStatus::Checking);

    doc::set_opened(&db.user, d, 4).unwrap();
    page::begin_doc(t, d, &hash("a"), &[(595.0, 842.0); 4]).unwrap();
    assert_eq!(counts(d).status(), TextStatus::Checking);
    let r = db.reader();
    assert_eq!(page::queue(&r, PageState::Pending).unwrap().len(), 4);

    page::write_ready(t, &content(d, 0, "chữ có sẵn")).unwrap();
    for i in 1..4 {
        page::need_ocr(t, d, PageIx(i), OcrReason::NoText).unwrap();
    }
    assert_eq!(counts(d).status(), TextStatus::Ocr { done: 0, total: 3 });
    assert!(page::queue(&r, PageState::Pending).unwrap().is_empty());

    let mut c = content(d, 1, "chữ từ\nảnh");
    c.source = TextSource::Ocr;
    c.quality = Some(0.5);
    page::write_ready(t, &c).unwrap();
    assert_eq!(counts(d).status(), TextStatus::Ocr { done: 1, total: 3 });
    let info = page::info(t, d, PageIx(1)).unwrap().unwrap();
    assert_eq!(info.source, Some(TextSource::Ocr));
    assert_eq!(info.ocr_reason, Some(OcrReason::NoText));
    assert_eq!((info.quality, info.word_count), (Some(0.5), Some(3)));

    assert_eq!(
        page::record_failure(t, d, PageIx(2), "quá giờ").unwrap(),
        PageState::NeedOcr
    );
    assert_eq!(
        page::record_failure(t, d, PageIx(2), "quá giờ").unwrap(),
        PageState::Failed
    );
    assert_eq!(
        page::queue(&r, PageState::NeedOcr).unwrap(),
        [(d, PageIx(3))]
    );
    // Trang trắng thật: xong với chữ rỗng.
    page::write_ready(t, &content(d, 3, "")).unwrap();
    let blank = page::text_and_geom(t, d, PageIx(3)).unwrap().unwrap();
    assert!(blank.0.text.is_empty() && blank.1.is_empty());
    assert_eq!(counts(d).status(), TextStatus::ReadyWithErrors(1));

    assert_eq!(page::retry_failed(t, d, None).unwrap(), 1);
    assert_eq!(
        page::queue(&r, PageState::NeedOcr).unwrap(),
        [(d, PageIx(2))]
    );
    page::write_ready(t, &content(d, 2, "lần hai được")).unwrap();
    assert_eq!(counts(d).status(), TextStatus::Ready);
    assert_eq!(page::info(t, d, PageIx(2)).unwrap().unwrap().error, None);
    assert_eq!(page::counts_in_project(&r, p).unwrap(), [(d, counts(d))]);
}

#[test]
fn text_geom_and_revision() {
    let db = Db::new();
    let p = db.project("p");
    let d = db.doc(p, "a", &["đường 🙂\nhai"]);
    let (text, geom) = page::text_and_geom(&db.text, d, PageIx(0))
        .unwrap()
        .unwrap();
    assert_eq!(text.text, "đường 🙂\nhai");
    assert_eq!(geom, content(d, 0, "đường 🙂\nhai").geom);
    assert_eq!(text.text_rev, 1);

    // Ghi lại cùng chữ thì neo cũ còn dùng được; chữ khác thì số bản tăng.
    page::write_ready(&db.text, &content(d, 0, "đường 🙂\nhai")).unwrap();
    assert_eq!(
        page::text(&db.text, d, PageIx(0))
            .unwrap()
            .unwrap()
            .text_rev,
        1
    );
    page::need_ocr(&db.text, d, PageIx(0), OcrReason::BrokenText).unwrap();
    assert!(
        page::text(&db.text, d, PageIx(0)).unwrap().is_some(),
        "chữ cũ còn tới khi có chữ mới"
    );
    page::write_ready(&db.text, &content(d, 0, "đường mới")).unwrap();
    assert_eq!(
        page::text(&db.text, d, PageIx(0))
            .unwrap()
            .unwrap()
            .text_rev,
        2
    );

    let mut bad = content(d, 0, "abc");
    bad.geom.pop();
    assert!(matches!(
        page::write_ready(&db.text, &bad),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        page::write_ready(&db.text, &content(d, 9, "x")),
        Err(Error::NotFound(_))
    ));
    assert_eq!(count(&db.text, "SELECT count(*) FROM page_fts"), 1);

    let texts = page::DocTexts::new(&db.text, d).unwrap();
    assert_eq!(texts.page_count(), 1);
    assert_eq!(texts.page_text(PageIx(0)).unwrap().text, "đường mới");
    assert_eq!(texts.page_text(PageIx(1)), None);
}

#[test]
fn queue_follows_library_order_and_skips_unusable_docs() {
    let db = Db::new();
    let p = db.project("p");
    let ids: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|n| {
            let (d, _) = doc::add(&db.user, p, &new_doc(n), NOW).unwrap();
            doc::set_opened(&db.user, d, 2).unwrap();
            page::begin_doc(&db.text, d, &hash(n), &[(1.0, 1.0); 2]).unwrap();
            d
        })
        .collect();
    let r = db.reader();
    let order = || {
        let mut v: Vec<_> = page::queue(&r, PageState::Pending)
            .unwrap()
            .into_iter()
            .map(|(d, _)| d)
            .collect();
        v.dedup();
        v
    };
    assert_eq!(order(), ids);
    doc::place(&db.user, p, ids[3], None).unwrap();
    assert_eq!(order(), [ids[3], ids[0], ids[1], ids[2]]);
    doc::set_state(&db.user, ids[0], DocState::Broken, Some("x")).unwrap();
    doc::remove(&db.user, p, ids[1], NOW).unwrap();
    assert_eq!(order(), [ids[3], ids[2]]);
    // Nằm ở hai project thì vẫn chỉ xếp hàng một lần.
    let p2 = db.project("p2");
    doc::add(&db.user, p2, &new_doc("d"), NOW).unwrap();
    assert_eq!(page::queue(&r, PageState::Pending).unwrap().len(), 4);
    project::remove(&db.user, p, NOW).unwrap();
    assert_eq!(order(), [ids[3]]);
}

#[test]
fn doc_ref_extras() {
    let db = Db::new();
    let p = db.project("p");
    let d = db.doc(p, "a", &["x"]);
    assert_eq!(page::lang(&db.text, d).unwrap(), None);
    page::set_lang(&db.text, d, Some(Lang::Mixed)).unwrap();
    assert_eq!(page::lang(&db.text, d).unwrap(), Some(Lang::Mixed));
    page::set_outline(&db.text, d, Some("[]")).unwrap();
    assert_eq!(page::outline(&db.text, d).unwrap().as_deref(), Some("[]"));
    page::drop_doc(&db.text, d).unwrap();
    assert!(page::set_outline(&db.text, d, None).is_err());
    assert_eq!(count(&db.text, "SELECT count(*) FROM page_fts"), 0);
}
