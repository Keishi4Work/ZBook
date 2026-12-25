//! Nguồn trang thật: PDFium và kho thật, file thật.

use super::*;
use gpui::TestAppContext;
use std::path::Path;
use zbook_core::DocHash;
use zbook_core::anchor::{excerpt, scan_note};
use zbook_core::tuning::PAGE_MAX_TRIES;
use zbook_pdf::PdfFile;
use zbook_store::doc::NewDoc;
use zbook_store::page::{PageContent, TextSource};
use zbook_store::project;

/// Không có việc nền.
struct NoReading;

impl Reading for NoReading {
    fn set_views(&self, _: Vec<View>) {}
    fn reopen(self: Arc<Self>, _: DocId, _: Option<String>) {}
}

struct Fixture {
    dir: tempfile::TempDir,
    store: Store,
    source: Pdfium,
    doc: DocId,
    path: PathBuf,
}

#[gpui::test]
async fn quoted_passages_are_marked(cx: &mut TestAppContext) {
    let Some(f) = fixture(cx) else { return };
    let (doc, hash) = (f.doc, DocHash([7; 32]));
    let marks = async |cx: &mut TestAppContext| {
        cx.update(|cx| f.source.quotes(doc, cx))
            .await
            .expect("đọc được")
    };
    assert_eq!(marks(cx).await, []);
    let (block, project) = f
        .store
        .read(move |conn| {
            let texts = DocTexts::new(conn, doc)?;
            let block = excerpt(&texts, hash, "Chữ Việt", START, END).expect("trích được");
            Ok((block, project::list(conn)?[0].id))
        })
        .recv()
        .expect("trích");
    let link = |text: &str| scan_note(text)[0].target;
    let moved = block.replace("&r=1)", "&r=9)").replace("&s=0&", "&s=3&");
    let lost = "> không có câu này ở đâu cả\n> ".to_owned() + block.lines().last().unwrap();
    let lost = lost.replace("> > ", "> ").replace("&r=1)", "&r=9)");
    let text = format!(
        "# Ghi chú\n\n{block}\n\n{moved}\n\n{lost}\n\n[chỉ là liên kết](zbook://doc/0707070707070707?p=1&s=0&e=5&r=1)\n"
    );
    let indexed = text.clone();
    let id = f
        .store
        .user(move |conn| note::create(conn, project, "a.md", "a"))
        .recv()
        .expect("tạo ghi chú");
    f.store
        .text(move |conn| note::index(conn, id, project, [1; 32], &indexed))
        .recv()
        .expect("lập chỉ mục");
    let found = marks(cx).await;
    let at: Vec<_> = found.iter().map(|m| (m.note, m.start, m.end)).collect();
    // Đoạn đã dời thì tìm lại, đoạn không còn thấy thì giữ chỗ cũ
    assert_eq!(at, [(id, START, END); 3], "{text}");
    assert_eq!(found[0].quote.link, link(&block));
    assert_eq!(found[1].quote.link, link(&moved));
    let line = |at: usize| text.lines().nth(found[at].quote.line as usize).unwrap();
    assert!(line(1).contains("&r=9)"), "{}", line(1));
    // File thay bằng bản mới: ghi chú vẫn mang hash cũ mà dấu ở lề còn đó
    let path = f.path.clone();
    f.store
        .user(move |conn| doc::replace(conn, doc, &DocHash([8; 32]), &path, 1, 0, 1))
        .recv()
        .expect("thay file");
    assert_eq!(marks(cx).await, found);
    f.store.close();
}

/// Bản PDFium không có trên máy thì bỏ qua, trừ khi CI đòi phải chạy.
fn fixture(cx: &mut TestAppContext) -> Option<Fixture> {
    if let Err(error) = zbook_pdf::check_library() {
        assert!(
            std::env::var_os("ZBOOK_REQUIRE_RUNTIME").is_none(),
            "thiếu PDFium: {error}"
        );
        eprintln!("bỏ qua: {error}");
        return None;
    }
    // PDFium và SQLite chạy trên luồng riêng của chúng.
    cx.executor().allow_parking();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/chu-viet.pdf");
    let dir = tempfile::tempdir().expect("thư mục tạm");
    let (store, _) = Store::open(&dir.path().join("data"), |_| {}).expect("mở kho");
    let hash = DocHash([7; 32]);
    let (folder, file) = (dir.path().join("notes"), path.clone());
    let doc = store
        .user(move |conn| {
            let (project, _) = project::create(conn, "Thử", &folder)?;
            let new = NewDoc {
                hash,
                title: "Chữ Việt".into(),
                path: file,
                size: 1,
                mtime: 0,
            };
            Ok(doc::add(conn, project, &new, 0)?.0)
        })
        .recv()
        .expect("thêm PDF");
    let pdf = PdfFile::open(&path, None).expect("mở PDF");
    let sizes: Vec<_> = pdf
        .page_sizes()
        .iter()
        .map(|s| (s.width, s.height))
        .collect();
    let first = pdf.extract(PageIx(0)).expect("trích chữ");
    store
        .text(move |conn| {
            page::begin_doc(conn, doc, &hash, &sizes)?;
            page::write_ready(
                conn,
                &PageContent {
                    doc,
                    page: PageIx(0),
                    source: TextSource::Native,
                    text: first.text,
                    geom: first.geom,
                    quality: None,
                },
            )
        })
        .recv()
        .expect("ghi chữ");
    let source = start(dir.path(), &store);
    Some(Fixture {
        dir,
        store,
        source,
        doc,
        path,
    })
}

const START: TextPos = TextPos {
    page: PageIx(0),
    ch: 0,
};
const END: TextPos = TextPos {
    page: PageIx(0),
    ch: 5,
};

#[gpui::test]
async fn draws_strips_with_clear_paper(cx: &mut TestAppContext) {
    let Some(f) = fixture(cx) else { return };
    let sizes = cx
        .update(|cx| f.source.open(f.doc, f.path.clone(), None, cx))
        .await
        .expect("mở được");
    let width = 1000;
    let height = (1000.0 * sizes[0].height / sizes[0].width).round() as u32;
    let request = PageRequest {
        page: PageIx(0),
        width,
        height,
        strips: 0..1,
        paper: PaperTheme::Original,
        urgency: Urgency::Focused,
    };
    let strips = cx
        .update(|cx| f.source.render(f.doc, request, cx))
        .await
        .expect("vẽ được");
    assert_eq!(strips.len() as u32, height.div_ceil(STRIP));
    let pixels = strips[0].image.as_bytes(0).expect("có ảnh");
    let alpha = |a: u8| {
        pixels
            .iter()
            .skip(3)
            .step_by(4)
            .filter(|v| **v == a)
            .count()
    };
    assert!(alpha(0) > pixels.len() / 8, "giấy phải trong suốt");
    assert!(alpha(255) > 100, "chữ phải đặc");
}

fn start(dir: &Path, store: &Store) -> Pdfium {
    Pdfium::start(
        &dir.join("mark"),
        store.clone(),
        BlockedPages::default(),
        &Log::open(dir),
        Arc::new(NoReading),
    )
}

/// Dấu "đang vẽ trang đầu" mà lần chạy trước để lại khi sập.
fn leave_mark(dir: &Path, doc: DocId) {
    let mut mark = [0; 16];
    mark[..4].copy_from_slice(&0x5A42_4D31_u32.to_le_bytes());
    mark[8..].copy_from_slice(&doc.0.to_le_bytes());
    std::fs::write(dir.join("mark"), mark).expect("ghi dấu");
}

#[gpui::test]
async fn page_that_crashed_twice_waits_for_the_user(cx: &mut TestAppContext) {
    let Some(f) = fixture(cx) else { return };
    f.source.close();
    let open = async |source: &Pdfium, cx: &mut TestAppContext| {
        cx.update(|cx| source.open(f.doc, f.path.clone(), None, cx))
            .await
            .expect("mở được");
    };
    let draws = async |source: &Pdfium, cx: &mut TestAppContext| {
        let request = PageRequest {
            page: PageIx(0),
            width: 100,
            height: 141,
            strips: 0..1,
            paper: PaperTheme::Original,
            urgency: Urgency::Focused,
        };
        cx.update(|cx| source.render(f.doc, request, cx))
            .await
            .is_ok()
    };
    // Mất điện một lần không tính là trang hỏng.
    for (crashes, drawn) in [(1, true), (2, false)] {
        leave_mark(f.dir.path(), f.doc);
        let source = start(f.dir.path(), &f.store);
        open(&source, cx).await;
        assert_eq!(draws(&source, cx).await, drawn, "sập {crashes} lần");
        source.close();
    }
    let source = start(f.dir.path(), &f.store);
    open(&source, cx).await;
    assert!(!draws(&source, cx).await);
    source.retry_page(f.doc, PageIx(0));
    assert!(draws(&source, cx).await, "bấm Thử lại thì vẽ");
    // Worker sập ở trang này trong lúc file đang mở.
    source.blocked.add(f.doc, [PageIx(0)]);
    assert!(!draws(&source, cx).await);
}

#[gpui::test]
async fn missing_file_and_unread_page(cx: &mut TestAppContext) {
    let Some(f) = fixture(cx) else { return };
    let gone = PathBuf::from("/khong/co.pdf");
    let opened = cx
        .update(|cx| f.source.open(DocId(99), gone, None, cx))
        .await;
    assert_eq!(opened, Err(OpenError::Missing));
    let text = cx.update(|cx| f.source.text(f.doc, PageIx(0), cx)).await;
    let text = text.expect("đọc kho").expect("trang đã có chữ");
    assert_eq!(text.chars.len(), text.boxes.len());
    let waiting = cx.update(|cx| f.source.text(f.doc, PageIx(1), cx)).await;
    assert_eq!(waiting.expect("đọc kho"), None);
    // Thử hết lượt mà không đọc được: trang không có chữ, không phải đang chờ.
    let doc = f.doc;
    f.store
        .text(move |conn| {
            for _ in 0..PAGE_MAX_TRIES {
                page::record_failure(conn, doc, PageIx(1), "hỏng")?;
            }
            Ok(())
        })
        .recv()
        .expect("ghi lỗi");
    let failed = cx.update(|cx| f.source.text(f.doc, PageIx(1), cx)).await;
    assert_eq!(failed.expect("đọc kho"), Some(PageText::default()));
}

#[gpui::test]
async fn highlight_is_saved_recolored_removed_and_restored(cx: &mut TestAppContext) {
    let Some(f) = fixture(cx) else { return };
    let added = cx
        .update(|cx| f.source.add_highlight(f.doc, START, END, 0, cx))
        .await
        .expect("tô được");
    let list = async |cx: &mut TestAppContext| {
        cx.update(|cx| f.source.highlights(f.doc, cx))
            .await
            .expect("đọc được")
    };
    assert_eq!(list(cx).await, std::slice::from_ref(&added));

    let id = added.id.to_string();
    cx.update(|cx| f.source.recolor_highlight(&id, 2, cx))
        .await
        .expect("đổi màu");
    cx.update(|cx| f.source.remove_highlight(&id, cx))
        .await
        .expect("xóa");
    assert_eq!(list(cx).await, []);
    cx.update(|cx| f.source.restore_highlight(&id, cx))
        .await
        .expect("hoàn tác");
    let back = Highlight { color: 2, ..added };
    assert_eq!(list(cx).await, [back]);
    f.store.close();
}
