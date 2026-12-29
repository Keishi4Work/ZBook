//! In ra các câu mà app sẽ đọc từ một PDF, để soát bước lọc.
//!
//! `cargo run --release -p zbook-audio --example script -- sach.pdf 11-30`, với `ZBOOK_PDFIUM`, `ZBOOK_ONNXRUNTIME` và
//! `ZBOOK_LAYOUT_MODEL` trỏ tới file.

use anyhow::{Context as _, Result};
use std::path::{Path, PathBuf};
use std::time::Instant;
use zbook_audio::layout::{LayoutModel, PAGE_WIDTH};
use zbook_audio::script::{Choice, Page, Script};
use zbook_core::PageIx;
use zbook_pdf::PdfFile;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let path = args.next().context("thiếu đường dẫn PDF")?;
    let file = PdfFile::open(Path::new(&path), None)?;
    let start = Instant::now();
    let sizes = file.page_sizes();
    let mut pages = Vec::new();
    for (i, size) in (0..).zip(&sizes) {
        let (e, style) = file.extract_styled(PageIx(i))?;
        pages.push(Page::new(i, &e.text, &e.geom, &style, size.height));
    }
    let read = start.elapsed();
    let lines: Vec<_> = pages.iter().map(|p| p.lines.clone()).collect();
    let mut script = Script::new(pages, &file.outline(), Choice::default());
    eprintln!(
        "{} trang: đọc chữ {read:?}, so trang {:?}",
        sizes.len(),
        start.elapsed() - read
    );
    for c in script.chapters() {
        println!("= tr. {}: {}", c.page + 1, c.title);
    }
    let Some(range) = args.next() else {
        return Ok(());
    };
    let (a, b) = range.split_once('-').context("dải trang như 11-30")?;
    let (from, to): (u32, u32) = (a.parse::<u32>()? - 1, b.parse()?);
    let var = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .with_context(|| format!("thiếu {name}"))
    };
    let mut model = LayoutModel::load(&var("ZBOOK_ONNXRUNTIME")?, &var("ZBOOK_LAYOUT_MODEL")?, 4)?;
    let start = Instant::now();
    for p in from..to.min(script.page_count()) {
        let layout = model.find(&file.render(PageIx(p), PAGE_WIDTH)?)?;
        if std::env::var_os("ZBOOK_SHOW_REGIONS").is_some() {
            for r in &layout.0 {
                println!("? {} {:?} {:.2} {:.2?}", p + 1, r.label, r.score, r.rect);
            }
        }
        script.set_layout(p, layout);
    }
    eprintln!("bố cục: {:?} mỗi trang", start.elapsed() / (to - from));
    if std::env::var_os("ZBOOK_SHOW_REGIONS").is_some() {
        for l in &lines[from as usize] {
            println!("~ {:.3?} {}", l.rect, l.text);
        }
    }
    let start = Instant::now();
    let passage = script.read(from);
    eprintln!(
        "{} câu, tách trong {:?}",
        passage.sentences.len(),
        start.elapsed()
    );
    for s in passage.sentences {
        let (page, _) = s.start();
        println!("{:4} {:2} {:?} | {}", page + 1, s.head, s.pause, s.text());
    }
    Ok(())
}
