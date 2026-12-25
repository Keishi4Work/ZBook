//! Chạy trên PDFium thật với các PDF mẫu trong `tests/fixtures`.

use std::path::{Path, PathBuf};
use std::time::Instant;
use zbook_core::{DocId, PageIx};
use zbook_pdf::*;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

/// Thiếu PDFium thì bỏ qua test, trừ khi CI đòi phải có.
fn runtime_ready() -> bool {
    match check_library() {
        Ok(()) => true,
        Err(e) if std::env::var_os("ZBOOK_REQUIRE_RUNTIME").is_some_and(|v| v == "1") => {
            panic!("{e}")
        }
        Err(e) => {
            eprintln!("bỏ qua: {e}");
            false
        }
    }
}

macro_rules! need_runtime {
    () => {
        if !runtime_ready() {
            return;
        }
    };
}

fn open(name: &str) -> PdfFile {
    PdfFile::open(&fixture(name), None).unwrap()
}

fn hash(path: &Path) -> blake3::Hash {
    blake3::hash(&std::fs::read(path).unwrap())
}

/// Hộp `u16` sang pixel, nới ra một pixel mỗi phía.
fn pixels(b: CharBox, w: u32, h: u32) -> [u32; 4] {
    let at = |v: u16, n: u32| f64::from(v) / 65535.0 * f64::from(n);
    [
        (at(b[0], w) - 1.0).max(0.0) as u32,
        (at(b[1], h) - 1.0).max(0.0) as u32,
        (at(b[2], w).ceil() as u32 + 1).min(w),
        (at(b[3], h).ceil() as u32 + 1).min(h),
    ]
}

fn is_ink(b: &Bitmap, x: u32, y: u32) -> bool {
    let i = ((y * b.width + x) * 4) as usize;
    b.data[i + 1] < 128
}

/// Hộp bao quanh một từ, theo vị trí ký tự của nó trong `text`.
fn word_box(e: &PageExtract, word: &str) -> CharBox {
    let byte = e
        .text
        .find(word)
        .unwrap_or_else(|| panic!("không thấy {word:?} trong {:?}", e.text));
    let from = e.text[..byte].chars().count();
    e.geom[from..from + word.chars().count()]
        .iter()
        .copied()
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
        .unwrap()
}

/// Mọi điểm mực nằm trong hộp của ký tự nào đó, và mọi ký tự nhìn thấy được đều có mực trong hộp của nó.
fn assert_boxes_cover_ink(name: &str, page: PageIx, file: &PdfFile) {
    let e = file.extract(page).unwrap();
    assert_eq!(e.geom.len(), e.text.chars().count(), "{name} {page:?}");
    let bmp = file.render(page, 1200).unwrap();
    let mut covered = vec![false; (bmp.width * bmp.height) as usize];
    for (ch, b) in e.text.chars().zip(&e.geom) {
        if ch.is_whitespace() {
            continue;
        }
        let [x0, y0, x1, y1] = pixels(*b, bmp.width, bmp.height);
        let mut ink = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                covered[(y * bmp.width + x) as usize] = true;
                ink += u32::from(is_ink(&bmp, x, y));
            }
        }
        assert!(ink > 0, "{name} {page:?}: hộp của {ch:?} trống");
    }
    for y in 0..bmp.height {
        for x in 0..bmp.width {
            assert!(
                !is_ink(&bmp, x, y) || covered[(y * bmp.width + x) as usize],
                "{name} {page:?}: mực ở ({x}, {y}) nằm ngoài mọi hộp"
            );
        }
    }
}

#[test]
fn vietnamese_text_is_nfc_with_line_ends() {
    need_runtime!();
    let file = open("chu-viet.pdf");
    assert_eq!(file.page_count(), 3);
    let e = file.extract(PageIx(0)).unwrap();
    assert_eq!(
        e.text,
        "Kỳ vọng có điều kiện là phép chiếu trực giao.\n\
         Mỗi biến ngẫu nhiên đều có một phân phối riêng,\n\
         và đường hồi quy đi qua điểm trung bình của mẫu.\n\
         Người học nên tự diễn đạt lại bằng lời của mình.\n"
    );
    assert_eq!(e.font_names, ["DejaVuSerif"]);
    assert!(!e.invisible_text && e.image_coverage == 0.0);
    // Trang trắng thật.
    assert_eq!(file.extract(PageIx(2)).unwrap(), PageExtract::default());
    assert!(matches!(file.extract(PageIx(3)), Err(Error::NoSuchPage(3))));
}

#[test]
fn hyphen_at_line_end_is_kept() {
    need_runtime!();
    let e = open("chu-viet.pdf").extract(PageIx(1)).unwrap();
    assert!(
        e.text.contains("shows what is miss-\ning, and"),
        "{:?}",
        e.text
    );
}

#[test]
fn decomposed_marks_give_the_same_page() {
    need_runtime!();
    let nfd = open("nfd.pdf").extract(PageIx(0)).unwrap();
    let nfc = open("chu-viet.pdf").extract(PageIx(0)).unwrap();
    assert_eq!(nfd.text, nfc.text);
    assert_boxes_cover_ink("nfd.pdf", PageIx(0), &open("nfd.pdf"));
}

#[test]
fn boxes_match_ink_at_every_rotation() {
    need_runtime!();
    for name in ["chu-viet.pdf", "xoay.pdf", "muc-luc.pdf", "vntime.pdf"] {
        let file = open(name);
        for page in 0..file.page_count() {
            assert_boxes_cover_ink(name, PageIx(page), &file);
        }
    }
    let file = open("xoay.pdf");
    let sizes = file.page_sizes();
    assert_eq!((sizes[0].width, sizes[0].height), (515.0, 740.0));
    assert_eq!((sizes[1].width, sizes[1].height), (740.0, 515.0));
    // Cùng một từ, đọc từ trái sang phải ở bốn trang đầu và từ dưới lên ở trang cuối.
    for page in 0..4 {
        let e = file.extract(PageIx(page)).unwrap();
        let (first, last) = (word_box(&e, "Trang"), word_box(&e, "độ"));
        assert!(
            first[2] < last[0] && first[1] < last[3],
            "trang {page}: {first:?} {last:?}"
        );
        assert!(
            word_box(&e, "vẫn")[1] > first[1],
            "dòng hai nằm dưới dòng một"
        );
    }
    let e = file.extract(PageIx(4)).unwrap();
    assert!(word_box(&e, "Bảng")[1] > word_box(&e, "ngang")[3]);
}

#[test]
fn legacy_font_and_scans_are_reported() {
    need_runtime!();
    let e = open("vntime.pdf").extract(PageIx(0)).unwrap();
    assert_eq!(e.font_names, [".VnTime"]);
    assert!(e.text.contains("n¨ng l\u{ad}îng"), "{:?}", e.text);

    let e = open("scan.pdf").extract(PageIx(0)).unwrap();
    assert_eq!((e.text.as_str(), e.invisible_text), ("", false));
    assert!(e.image_coverage > 0.95);

    let e = open("scan-chu-an.pdf").extract(PageIx(0)).unwrap();
    assert!(e.text.starts_with("Chvong hoi") && e.invisible_text && e.image_coverage > 0.95);
}

#[test]
fn password_and_damage_are_distinct() {
    need_runtime!();
    let locked = fixture("mat-khau.pdf");
    assert!(matches!(
        PdfFile::open(&locked, None),
        Err(Error::PasswordRequired)
    ));
    assert!(matches!(
        PdfFile::open(&locked, Some("sai")),
        Err(Error::WrongPassword)
    ));
    let file = PdfFile::open(&locked, Some("zbook")).unwrap();
    assert!(
        file.extract(PageIx(0))
            .unwrap()
            .text
            .starts_with("Quang hợp")
    );
    assert!(matches!(
        PdfFile::open(&fixture("hong.pdf"), None),
        Err(Error::Broken(_))
    ));
    assert!(matches!(
        PdfFile::open(&fixture("khong-co.pdf"), None),
        Err(Error::NotFound)
    ));

    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("rong.pdf");
    std::fs::write(&empty, b"").unwrap();
    assert!(matches!(PdfFile::open(&empty, None), Err(Error::Broken(_))));
}

#[test]
fn outline_has_levels_and_positions() {
    need_runtime!();
    let items = open("muc-luc.pdf").outline();
    let got: Vec<_> = items
        .iter()
        .map(|i| (i.title.as_str(), i.level, i.page.unwrap().0))
        .collect();
    assert_eq!(
        got,
        [
            ("Chương 1. Mở đầu", 0, 0),
            ("1.1 Biến cố", 1, 0),
            ("1.2 Xác suất", 1, 1),
            ("Chương 2. Kỳ vọng", 0, 2)
        ]
    );
    assert!((items[3].y.unwrap() - 0.5).abs() < 1e-3);
    assert!(open("chu-viet.pdf").outline().is_empty());
}

#[test]
fn strips_equal_the_full_page() {
    need_runtime!();
    for (name, page) in [("chu-viet.pdf", 0), ("xoay.pdf", 1), ("scan.pdf", 0)] {
        let file = open(name);
        let full = file.render(PageIx(page), 900).unwrap();
        assert!(
            full.data.iter().skip(3).step_by(4).all(|&a| a == 255),
            "nền phải đục"
        );
        let mut stitched = Vec::new();
        let mut y = 0;
        while y < full.height {
            let strip = file
                .render_strip(PageIx(page), 900, Strip { y, height: 512 })
                .unwrap();
            y += strip.height;
            stitched.extend(strip.data);
        }
        assert_eq!(stitched.len(), full.data.len());
        // Ảnh co giãn có thể lệch một chút ở mép dải; chữ thì phải trùng.
        let worst = stitched
            .iter()
            .zip(&full.data)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(
            worst <= if name == "scan.pdf" { 16 } else { 0 },
            "{name}: lệch {worst}"
        );
    }
}

#[test]
fn huge_pages_only_render_in_strips() {
    need_runtime!();
    let file = open("chu-viet.pdf");
    assert!(matches!(file.render(PageIx(0), 6000), Err(Error::TooLarge)));
    let strip = file
        .render_strip(
            PageIx(0),
            6000,
            Strip {
                y: 600,
                height: 512,
            },
        )
        .unwrap();
    assert_eq!((strip.width, strip.height), (6000, 512));
    assert!((0..512).any(|y| (0..6000).any(|x| is_ink(&strip, x, y))));
    // Dải cuối bị cắt theo chiều cao trang.
    let (_, h) = pixel_size(file.page_sizes()[0], 6000);
    assert_eq!(
        file.render_strip(
            PageIx(0),
            6000,
            Strip {
                y: h - 100,
                height: 512
            }
        )
        .unwrap()
        .height,
        100
    );
}

#[test]
fn gray_page_for_ocr() {
    need_runtime!();
    let gray = open("scan.pdf").render_gray(PageIx(0), 200).unwrap();
    assert_eq!((gray.width, gray.height), (1653, 2339));
    assert!(
        gray.data.iter().any(|&v| v < 60)
            && gray.data.iter().filter(|&&v| v > 220).count() > gray.data.len() / 2
    );
}

/// N11: đọc, vẽ xong thì file gốc y nguyên; app khác đổi tên được trong lúc đang mở.
#[test]
fn source_files_are_never_changed_or_locked() {
    need_runtime!();
    let dir = tempfile::tempdir().unwrap();
    for name in ["chu-viet.pdf", "scan.pdf", "xoay.pdf", "muc-luc.pdf"] {
        let before = hash(&fixture(name));
        let path = dir.path().join(name);
        std::fs::copy(fixture(name), &path).unwrap();
        let file = PdfFile::open(&path, None).unwrap();
        file.outline();
        file.extract(PageIx(0)).unwrap();
        let renamed = dir.path().join(format!("moi-{name}"));
        std::fs::rename(&path, &renamed).unwrap();
        for page in 0..file.page_count() {
            file.render(PageIx(page), 300).unwrap();
            file.extract(PageIx(page)).unwrap();
        }
        drop(file);
        assert_eq!(hash(&renamed), before, "{name}");
        assert_eq!(hash(&fixture(name)), before, "{name}");
    }
}

fn thread() -> (tempfile::TempDir, PathBuf, RenderThread) {
    let dir = tempfile::tempdir().unwrap();
    let mark = dir.path().join("dang-ve");
    let thread = RenderThread::start(&mark).unwrap();
    (dir, mark, thread)
}

fn whole(page: u32, width: u32) -> RenderSpec {
    RenderSpec {
        page: PageIx(page),
        width,
        strip: None,
    }
}

#[test]
fn render_thread_opens_and_draws() {
    need_runtime!();
    let (_dir, mark, thread) = thread();
    let doc = DocId(1);
    let early = thread.render(doc, whole(0, 300), Priority::Focused).wait();
    assert!(matches!(early, Err(Error::NotFound)));

    let layout = thread.open(doc, fixture("tron.pdf"), None).wait().unwrap();
    assert_eq!(layout.pages.len(), 3);
    let r = thread
        .render(doc, whole(1, 300), Priority::Focused)
        .wait()
        .unwrap();
    assert_eq!((r.bitmap.width, r.y), (300, 0));
    let strip = Some(Strip {
        y: 512,
        height: 512,
    });
    let r = thread
        .render(
            doc,
            RenderSpec {
                strip,
                ..whole(0, 4000)
            },
            Priority::Visible,
        )
        .wait()
        .unwrap();
    assert_eq!((r.bitmap.height, r.y), (512, 512));
    assert!(thread.prefers_strips(doc, PageIx(0), 4000, 5661));
    assert!(matches!(
        thread.render(doc, whole(9, 300), Priority::Ahead).wait(),
        Err(Error::NoSuchPage(9))
    ));

    thread.close(doc);
    assert!(matches!(
        thread.render(doc, whole(0, 300), Priority::Focused).wait(),
        Err(Error::NotFound)
    ));
    drop(thread);
    assert_eq!(
        take_mark(&mark),
        None,
        "tắt bình thường thì không để lại dấu"
    );
}

#[test]
fn render_thread_retries_password() {
    need_runtime!();
    let (_dir, _mark, thread) = thread();
    let open = |pw: Option<&str>| {
        thread
            .open(DocId(5), fixture("mat-khau.pdf"), pw.map(Into::into))
            .wait()
    };
    assert!(matches!(open(None), Err(Error::PasswordRequired)));
    assert!(matches!(open(Some("x")), Err(Error::WrongPassword)));
    assert_eq!(open(Some("zbook")).unwrap().pages.len(), 1);
    let draws = || {
        let page = thread.render(DocId(5), whole(0, 200), Priority::Focused);
        page.wait().is_ok()
    };
    assert!(draws());
    // Pane khác gõ sai: pane đang xem vẫn vẽ được
    assert!(matches!(open(Some("x")), Err(Error::WrongPassword)));
    assert!(draws());
}

#[test]
fn render_thread_keeps_eight_files_and_reopens_the_rest() {
    need_runtime!();
    let (_dir, _mark, thread) = thread();
    let docs = 0..(OPEN_DOCS as i64 + 3);
    for i in docs.clone() {
        thread
            .open(DocId(i), fixture("chu-viet.pdf"), None)
            .wait()
            .unwrap();
    }
    for i in docs {
        assert!(
            thread
                .render(DocId(i), whole(0, 100), Priority::Focused)
                .wait()
                .is_ok()
        );
    }
}

#[test]
fn dropping_the_thread_cancels_waiting_tickets() {
    need_runtime!();
    let (_dir, _mark, thread) = thread();
    let _layout = thread.open(DocId(1), fixture("scan.pdf"), None);
    let waiting: Vec<_> = (0..40)
        .map(|_| thread.render(DocId(1), whole(0, 2500), Priority::Visible))
        .collect();
    let started = Instant::now();
    drop(thread);
    assert!(
        started.elapsed().as_secs() < 5,
        "không vẽ hết hàng đợi rồi mới dừng"
    );
    let cancelled = waiting
        .into_iter()
        .map(Ticket::wait)
        .filter(|r| matches!(r, Err(Error::Cancelled)))
        .count();
    assert!(cancelled > 30);
}

/// Số đo thô, chạy bằng `--ignored --nocapture`. Không phải tiêu chí.
#[test]
#[ignore = "chỉ để đo"]
fn measure() {
    need_runtime!();
    let time = |label: &str, n: u32, f: &mut dyn FnMut()| {
        let t = Instant::now();
        (0..n).for_each(|_| f());
        println!(
            "{label}: {:.2} ms",
            t.elapsed().as_secs_f64() * 1000.0 / f64::from(n)
        );
    };
    time("mở + cỡ trang, chu-viet.pdf", 50, &mut || {
        open("chu-viet.pdf").page_sizes();
    });
    if let Some(big) = std::env::var_os("ZBOOK_BENCH_PDF") {
        let big = PathBuf::from(big);
        time("mở + cỡ trang, file lớn", 5, &mut || {
            let f = PdfFile::open(&big, None).unwrap();
            println!("  {} trang", f.page_sizes().len());
        });
        let f = PdfFile::open(&big, None).unwrap();
        let n = f.page_count();
        let mut page = 0..;
        let mut chars = 0;
        time("trích chữ, file lớn", n.min(300), &mut || {
            chars += f.extract(PageIx(page.next().unwrap())).unwrap().geom.len();
        });
        println!("  {} ký tự mỗi trang", chars / n.min(300) as usize);
        time("mục lục, file lớn", 1, &mut || {
            println!("  {} mục", f.outline().len())
        });
        let mut page = 0..;
        time("vẽ rộng 1200, file lớn", n.min(50), &mut || {
            f.render(PageIx(page.next().unwrap()), 1200).unwrap();
        });
    }
    for name in ["chu-viet.pdf", "scan.pdf"] {
        for width in [900, 1800] {
            time(
                &format!("vẽ {name} rộng {width}, mở lại trang"),
                10,
                &mut || {
                    open(name).render(PageIx(0), width).unwrap();
                },
            );
        }
        let f = open(name);
        time(
            &format!("một dải 4000x512 của {name}"),
            10,
            &mut || {
                f.render_strip(
                    PageIx(0),
                    4000,
                    Strip {
                        y: 512,
                        height: 512,
                    },
                )
                .unwrap();
            },
        );
        time(&format!("vẽ xám 200 dpi {name}"), 5, &mut || {
            f.render_gray(PageIx(0), 200).unwrap();
        });
    }
    let bmp = open("chu-viet.pdf").render(PageIx(0), 1800).unwrap();
    let dark = PaperTone::Dark {
        paper: [27, 28, 31],
        ink: [208, 209, 212],
    };
    time("đổi màu Tối rộng 1800", 10, &mut || {
        bmp.clone().recolor(dark)
    });
}

/// Chữ đen trên giấy trắng không lộ ra kênh màu bị đảo, nên phải thử bằng trang có màu.
#[test]
fn colours_come_out_as_blue_green_red() {
    need_runtime!();
    let paint = "0.8 0.4 0.2 rg 0 0 20 20 re f";
    let parts = [
        "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_owned(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 20 20]/Contents 4 0 R>>".to_owned(),
        format!("<</Length {}>>stream\n{paint}\nendstream", paint.len()),
    ];
    let mut pdf = String::from("%PDF-1.4\n");
    let mut starts = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        starts.push(pdf.len());
        pdf += &format!("{} 0 obj{part}endobj\n", i + 1);
    }
    let table = pdf.len();
    pdf += "xref\n0 5\n0000000000 65535 f \n";
    for at in starts {
        pdf += &format!("{at:010} 00000 n \n");
    }
    pdf += &format!("trailer<</Size 5/Root 1 0 R>>\nstartxref\n{table}\n%%EOF\n");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mau.pdf");
    std::fs::write(&path, pdf).unwrap();

    let file = PdfFile::open(&path, None).unwrap();
    let bmp = file.render(PageIx(0), 20).unwrap();
    let middle = (10 * bmp.width as usize + 10) * 4;
    assert_eq!(bmp.data[middle..middle + 4], [51, 102, 204, 255]);
}
