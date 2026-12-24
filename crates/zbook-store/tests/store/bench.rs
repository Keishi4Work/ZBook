//! N4: đo S1, S2 trên 10.000 trang giả lập. Chạy tay:
//! `cargo test --release -p zbook-store --test store -- --ignored --nocapture bench`

use crate::support::{NOW, new_doc};
use std::hint::black_box;
use std::time::{Duration, Instant};
use zbook_core::query::Query;
use zbook_core::{DocId, PageIx};
use zbook_store::page::{self, PageContent, TextSource};
use zbook_store::{Fts5, Scope, Store, doc, project, search};

const DOCS: u32 = 50;
const PAGES_PER_DOC: u32 = 200;
const WORDS_PER_PAGE: usize = 350;

/// Sinh số giả ngẫu nhiên cố định, để mọi lần chạy cùng một kho.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Khoảng 1.800 âm tiết tiếng Việt và 2.800 từ giả tiếng Anh, tần suất theo Zipf như văn bản thật.
struct Vocabulary {
    words: Vec<String>,
    cumulative: Vec<f64>,
}

impl Vocabulary {
    fn new(rng: &mut Rng) -> Self {
        const ONSETS: &[&str] = &[
            "", "b", "c", "ch", "d", "đ", "g", "gi", "h", "kh", "l", "m", "n", "ng", "nh", "ph",
            "qu", "r", "s", "t", "th", "tr", "v", "x",
        ];
        const RIMES: &[&str] = &[
            "a", "à", "á", "ả", "ã", "ạ", "an", "àn", "án", "ang", "áng", "anh", "ành", "ao", "ay",
            "ắc", "ặt", "ăn", "ân", "ấp", "ập", "âu", "ầu", "e", "en", "ẻ", "ê", "ế", "ên", "ến",
            "i", "ì", "ích", "iên", "iền", "iếp", "iệt", "inh", "ình", "o", "ó", "oan", "oán",
            "ong", "ông", "ô", "ố", "ộ", "ôi", "ội", "ơ", "ờ", "ơn", "ợp", "u", "ủ", "ụ", "ung",
            "ùng", "uy", "uyết", "ư", "ử", "ừ", "ứng", "ừng", "ươi", "ường", "ương", "ước", "ượng",
            "ưu", "ọng", "ọc", "ục",
        ];
        const PREFIXES: &[&str] = &[
            "inter", "trans", "comp", "cont", "prob", "func", "dist", "integr", "cond", "theor",
            "anal", "algo", "rand", "stat", "vari", "expo", "matr", "vect", "line", "nor",
        ];
        const STEMS: &[&str] = &[
            "a", "act", "al", "ect", "en", "er", "est", "ib", "ic", "id", "if", "in", "ion", "ist",
            "it", "iv", "ol", "or", "os", "ul", "um", "un", "ur", "ut", "y", "ov", "ab", "ep",
        ];
        const SUFFIXES: &[&str] = &["", "s", "ed", "ing", "able"];
        let mut words: Vec<String> = ONSETS
            .iter()
            .flat_map(|o| RIMES.iter().map(move |r| format!("{o}{r}")))
            .collect();
        // Từ tiếng Anh dùng chung tiền tố dài: chỉ mục tiền tố chỉ tới 3 ký tự, nên gõ tới "inte" là ca khó.
        for p in PREFIXES {
            for s in STEMS {
                words.extend(SUFFIXES.iter().map(|x| format!("{p}{s}{x}")));
            }
        }
        for i in (1..words.len()).rev() {
            words.swap(i, (rng.next() % (i as u64 + 1)) as usize);
        }
        let mut sum = 0.0;
        let cumulative = (0..words.len())
            .map(|i| {
                sum += 1.0 / (i as f64 + 2.7);
                sum
            })
            .collect();
        Self { words, cumulative }
    }

    fn pick(&self, rng: &mut Rng) -> &str {
        let x = rng.unit() * self.cumulative.last().unwrap();
        let i = self.cumulative.partition_point(|c| *c < x);
        &self.words[i.min(self.words.len() - 1)]
    }
}

fn page_text(vocab: &Vocabulary, rng: &mut Rng) -> String {
    let mut s = String::new();
    for i in 0..WORDS_PER_PAGE {
        if i > 0 {
            s.push(if i % 12 == 0 { '\n' } else { ' ' });
        }
        s.push_str(vocab.pick(rng));
    }
    s
}

fn percentile(times: &mut [Duration], p: f64) -> f64 {
    times.sort();
    let at = ((times.len() as f64 * p).ceil() as usize).clamp(1, times.len()) - 1;
    times[at].as_secs_f64() * 1000.0
}

fn report(name: &str, times: &mut [Duration]) -> f64 {
    let (p50, p95) = (percentile(times, 0.5), percentile(times, 0.95));
    let max = percentile(times, 1.0);
    println!(
        "{name:<44} n={:<5} p50 {p50:>7.2} ms   p95 {p95:>7.2} ms   max {max:>7.2} ms",
        times.len()
    );
    p95
}

fn mib(path: &std::path::Path) -> f64 {
    std::fs::metadata(path).map_or(0.0, |m| m.len() as f64 / 1048576.0)
}

#[test]
#[ignore = "đo hiệu năng, chạy ở --release"]
fn n4_search_on_10k_pages() {
    let dir = tempfile::tempdir().unwrap();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let vocab = Vocabulary::new(&mut rng);
    let (store, _) = Store::open(dir.path(), |m| println!("{m}")).unwrap();

    // Kho: một project 50 file, 10.000 trang.
    let folder = dir.path().join("p");
    std::fs::create_dir_all(&folder).unwrap();
    let start = Instant::now();
    let docs: Vec<DocId> = store
        .user(move |c| {
            let (p, _) = project::create(c, "p", &folder)?;
            (0..DOCS)
                .map(|i| {
                    let (d, _) = doc::add(c, p, &new_doc(&format!("d{i}")), NOW)?;
                    doc::set_opened(c, d, PAGES_PER_DOC)?;
                    Ok(d)
                })
                .collect()
        })
        .recv()
        .unwrap();
    let project = store.read(project::list).recv().unwrap()[0].id;
    let mut samples = Vec::new();
    for (i, &d) in docs.iter().enumerate() {
        let h = crate::support::hash(&format!("d{i}"));
        store
            .text(move |c| page::begin_doc(c, d, &h, &[(595.0, 842.0); PAGES_PER_DOC as usize]))
            .recv()
            .unwrap();
        let replies: Vec<_> = (0..PAGES_PER_DOC)
            .map(|p| {
                let text = page_text(&vocab, &mut rng);
                if p % 10 == 0 {
                    samples.push(text.clone());
                }
                let geom = text
                    .chars()
                    .enumerate()
                    .map(|(i, _)| {
                        let (x, y) = ((i % 60) as u16 * 1000, (i / 60) as u16 * 1200);
                        [x, y, x + 900, y + 1000]
                    })
                    .collect();
                let content = PageContent {
                    doc: d,
                    page: PageIx(p),
                    source: TextSource::Native,
                    text,
                    geom,
                    quality: None,
                };
                store.text(move |c| page::write_ready(c, &content))
            })
            .collect();
        for r in replies {
            r.recv().unwrap();
        }
    }
    let secs = start.elapsed().as_secs_f64();
    println!(
        "ghi {} trang trong {secs:.1} giây ({:.0} trang/giây)",
        DOCS * PAGES_PER_DOC,
        f64::from(DOCS * PAGES_PER_DOC) / secs
    );

    // 100 truy vấn lấy từ chính kho: cụm 1 đến 3 âm tiết; nửa gõ không dấu.
    let queries: Vec<String> = (0..100)
        .map(|i| {
            let text = &samples[(rng.next() % samples.len() as u64) as usize];
            let words: Vec<&str> = text.split_whitespace().collect();
            let n = 1 + i % 3;
            let at = (rng.next() % (words.len() - n) as u64) as usize;
            let q = words[at..at + n].join(" ");
            if i % 2 == 0 {
                zbook_core::text::normalize::normalize_str(
                    &q,
                    zbook_core::text::normalize::Form::Fold,
                )
            } else {
                q
            }
        })
        .collect();

    let mut worst = (0.0_f64, 0.0_f64);
    for (label, scope) in [
        ("project", Scope::Project(project)),
        ("mọi project", Scope::All),
    ] {
        // S1 sau mỗi phím, gồm cả lúc mới gõ một chữ cái.
        let (mut s1, mut one_letter) = (Vec::new(), Vec::new());
        let mut s2 = Vec::new();
        for typed in &queries {
            let chars: Vec<char> = typed.chars().collect();
            for end in 1..=chars.len() {
                let text: String = chars[..end].iter().collect();
                let g = store.new_search();
                let start = Instant::now();
                let hits = store
                    .search(g, move |c| {
                        search::first_hits(&Fts5(c), &Query::parse(&text), scope)
                    })
                    .recv()
                    .unwrap();
                let took = start.elapsed();
                black_box(hits);
                s1.push(took);
                if end == 1 {
                    one_letter.push(took);
                }
            }
            let g = store.new_search();
            let text = typed.clone();
            let start = Instant::now();
            let r = store
                .search(g, move |c| {
                    search::ranked(&Fts5(c), &Query::parse(&text), scope)
                })
                .recv()
                .unwrap();
            s2.push(start.elapsed());
            assert!(r.total_pages > 0, "{typed}");
        }
        worst.0 = worst
            .0
            .max(report(&format!("S1 mỗi phím, {label}"), &mut s1));
        report(&format!("S1 chữ cái đầu, {label}"), &mut one_letter);
        worst.1 = worst.1.max(report(&format!("S2 cả cụm, {label}"), &mut s2));

        // Trường hợp xấu nhất của S2: dừng tay khi mới gõ 1 hoặc 2 chữ cái, gần như trang nào cũng khớp.
        for n in [1, 2] {
            let mut short = Vec::new();
            for typed in &queries {
                let text: String = typed.chars().take(n).collect();
                let g = store.new_search();
                let start = Instant::now();
                store
                    .search(g, move |c| {
                        search::ranked(&Fts5(c), &Query::parse(&text), scope)
                    })
                    .recv()
                    .unwrap();
                short.push(start.elapsed());
            }
            worst.1 = worst.1.max(report(
                &format!("S2 mới gõ {n} chữ cái, {label}"),
                &mut short,
            ));
        }
        let mut s3 = Vec::new();
        for typed in queries.iter().filter(|q| q.contains(' ')) {
            let g = store.new_search();
            let text = typed.clone();
            let start = Instant::now();
            store
                .search(g, move |c| {
                    search::all_terms(&Fts5(c), &Query::parse(&text), scope)
                })
                .recv()
                .unwrap();
            s3.push(start.elapsed());
        }
        report(&format!("S3, {label}"), &mut s3);
    }
    // 200 là nhiều nhất cho một lần tìm
    for rows in [20, 200] {
        let mut snippets = Vec::new();
        for typed in &queries {
            let text = typed.clone();
            let visible: Vec<_> = (0..rows)
                .map(|i| (docs[i % docs.len()], PageIx((i / docs.len()) as u32)))
                .collect();
            let start = Instant::now();
            store
                .read(move |c| search::snippets(c, &Query::parse(&text), &visible))
                .recv()
                .unwrap();
            snippets.push(start.elapsed());
        }
        report(&format!("{rows} đoạn trích"), &mut snippets);
    }

    // Thanh bên hỏi lại số trang theo trạng thái liên tục trong lúc OCR.
    let mut counting = Vec::new();
    for _ in 0..30 {
        let start = Instant::now();
        store
            .read(move |c| page::counts_in_project(c, project))
            .recv()
            .unwrap();
        counting.push(start.elapsed());
    }
    report("đếm trạng thái theo file, cả project", &mut counting);

    store.close();
    let paths = zbook_store::Paths::new(dir.path());
    println!(
        "zbook.db {:.1} MiB, text.db {:.1} MiB",
        mib(&paths.user_db),
        mib(&paths.text_db)
    );
    let start = Instant::now();
    let (store, _) = Store::open(dir.path(), |m| println!("{m}")).unwrap();
    println!(
        "mở lại kho: {:.0} ms",
        start.elapsed().as_secs_f64() * 1000.0
    );
    store.close();

    assert!(worst.0 < 100.0, "N4: S1 p95 {:.1} ms", worst.0);
    assert!(worst.1 < 300.0, "N4: S2 p95 {:.1} ms", worst.1);
}
