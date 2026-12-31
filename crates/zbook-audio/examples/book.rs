//! Biến một dãy trang PDF thành sách nói: `book sach.pdf 11-30 <thư mục giọng> <kho.db> ra.m4b`.
//!
//! Chính chương trình này làm luôn tiến trình con khi được gọi với `--audio-worker`.

use anyhow::{Context as _, Result};
use std::path::{Path, PathBuf};
use std::time::Instant;
use zbook_audio::export::{Job, Step, Target, export};
use zbook_audio::kit;
use zbook_audio::shelf::Shelf;
use zbook_audio::studio::{PageText, Reader, Studio};
use zbook_audio::voice::{Cast, EnglishFiles, Files, Voice};
use zbook_audio::worker::{Launch, LayoutFiles, RemoteEyes, RemoteMouth, run_worker};
use zbook_core::PageIx;
use zbook_pdf::PdfFile;

/// Mỗi câu một tệp `.aac` và một dòng trong `cau.jsonl`, để soát giọng và mốc từ bằng công cụ khác.
fn dump(studio: &mut Studio, job: &Job, dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut list = String::new();
    let all = studio.sentences(job.pages.clone(), |_, _| Ok(()))?;
    for (n, sentence) in all.iter().enumerate() {
        let speech = studio.speech(sentence)?;
        let mut adts = Vec::new();
        for frame in speech.frames.iter() {
            let len = frame.len() + 7;
            // LC, 48 kHz, một kênh
            adts.extend([0xFF, 0xF1, 0x4C, 0x40 | (len >> 11) as u8]);
            adts.extend([(len >> 3) as u8, (len << 5) as u8 | 0x1F, 0xFC]);
            adts.extend(frame);
        }
        std::fs::write(dir.join(format!("{n}.aac")), adts)?;
        let words: Vec<&str> = sentence.words.iter().map(|w| w.text.as_str()).collect();
        let line = serde_json::json!({
            "page": sentence.start().0 + 1, "words": words, "marks": speech.marks,
        });
        list.push_str(&format!("{line}\n"));
    }
    Ok(std::fs::write(dir.join("cau.jsonl"), list)?)
}

fn main() -> Result<std::process::ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--audio-worker") {
        return Ok(run_worker());
    }
    let [pdf, range, voice, shelf, out] = args.as_slice() else {
        anyhow::bail!("book sach.pdf 11-30 <thư mục giọng> <kho.db> ra.m4b");
    };
    let (a, b) = range.split_once('-').context("dải trang như 11-30")?;
    let var = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .with_context(|| format!("thiếu {name}"))
    };
    let began = Instant::now();
    let file = PdfFile::open(Path::new(pdf), None)?;
    let pages = (0..file.page_count())
        .map(|p| {
            let e = file.extract(PageIx(p))?;
            Ok(PageText {
                text: e.text,
                geom: e.geom,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let files = Files {
        library: var("ZBOOK_AUDIOCPP")?,
        model: var("ZBOOK_VOICE_MODEL")?,
        dictionary: var("ZBOOK_SEA_G2P")?,
        aligner: var("ZBOOK_ALIGNER").ok(),
        gpu: None,
    };
    let aligns = files.aligner.is_some();
    // `ZBOOK_ENGLISH`: thư mục đã tải gói tiếng Anh
    let english = var("ZBOOK_ENGLISH").ok().map(|dir| EnglishFiles {
        model: dir.join(kit::ENGLISH.file),
        tokenizer: dir.join(kit::ENGLISH_TOKENS.file),
        aligner: files.aligner.clone().map(|a| (files.library.clone(), a)),
        voices: dir,
    });
    let reader = std::env::var("ZBOOK_ENGLISH_READER").unwrap_or_default();
    let cast = Cast {
        main: Voice::read(Path::new(voice))?,
        english: kit::english_reader(&reader).voice.clone(),
    };
    let launch = Launch::this_exe()?;
    let layout = LayoutFiles {
        library: var("ZBOOK_ONNXRUNTIME")?,
        model: var("ZBOOK_LAYOUT_MODEL")?,
    };
    let eyes = RemoteEyes::new(launch.clone(), pdf.into(), None, layout, 4);
    let mouth = RemoteMouth::new(launch, files, english.clone(), 4, None);
    let mut studio = Studio::open(
        &pages,
        &file.outline(),
        Shelf::open(Path::new(shelf))?,
        Box::new(eyes),
        Reader {
            mouth: Box::new(mouth),
            cast,
            english: english.is_some(),
            aligns,
        },
        |_, _| {},
    )?;
    eprintln!("mở sách {:.1} s", began.elapsed().as_secs_f32());
    let stem = Path::new(pdf).file_stem().unwrap_or_default();
    let job = Job {
        pages: a.parse::<u32>()? - 1..b.parse()?,
        chapter: None,
        title: stem.to_string_lossy().into_owned(),
        author: None,
        cover: None,
        target: if out.ends_with(".m4b") {
            Target::Book(out.into())
        } else {
            Target::Tracks(out.into())
        },
    };
    let mut last = Instant::now();
    let report = export(&mut studio, &job, |_, step| {
        if last.elapsed().as_secs() >= 10 || matches!(step, Step::Writing) {
            last = Instant::now();
            eprintln!("{:.0} s: {step:?}", began.elapsed().as_secs_f32());
        }
        Ok(())
    })?;
    eprintln!("xong {:.1} s: {report:#?}", began.elapsed().as_secs_f32());
    if let Some(dir) = std::env::var_os("ZBOOK_DUMP") {
        dump(&mut studio, &job, Path::new(&dir))?;
    }
    Ok(std::process::ExitCode::SUCCESS)
}
