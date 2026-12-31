//! `zbook --voice-bench`: đo tốc độ làm giọng của máy này, trên CPU và trên card đồ họa. In ra và ghi vào
//! `logs/voice-bench.txt`. Đóng app trước khi đo thì số mới đúng.

use super::kits::kit_dir;
use super::{VOICE_LIB, library, threads};
use anyhow::{Context as _, Result, bail};
use std::path::Path;
use std::sync::Barrier;
use std::time::Instant;
use zbook_audio::kit;
use zbook_audio::voice::aac::{FRAME, Frames, RATE};
use zbook_audio::voice::{Files, Gpu, Voice};
use zbook_audio::worker::{Ask, Launch, Told, Worker};
use zbook_pdf::runtime::Found;
use zbook_platform::proc::Priority;

const TEXT: [&str; 12] = [
    "Buổi sáng, chợ quê họp rất sớm, tiếng người gọi nhau vang cả một khúc sông.",
    "Một hệ thống đáng tin cậy vẫn chạy đúng khi phần cứng hỏng, khi phần mềm có lỗi và khi con người thao tác nhầm.",
    "Khi lượng dữ liệu tăng gấp mười lần, cách làm cũ thường không còn đủ nhanh.",
    "Người đọc có thể dừng lại ở bất kỳ câu nào, rồi quay lại sau mà không mất chỗ đang đọc dở.",
    "Chỉ mục giúp tìm nhanh hơn, nhưng mỗi lần ghi lại phải làm thêm việc.",
    "Trong thực tế, phần lớn thời gian của một yêu cầu là thời gian chờ mạng và chờ đĩa.",
    "Nếu hai người cùng sửa một dòng, hệ thống phải quyết định giữ lại thay đổi của ai.",
    "Cây trong vườn thay lá vào cuối thu, đến đầu xuân thì trổ hoa trắng.",
    "Bản sao dữ liệu nằm ở nhiều nơi để một máy chủ hỏng cũng không làm gián đoạn công việc.",
    "Muốn hiểu một khái niệm khó, hãy thử giải thích nó cho người khác bằng lời của mình.",
    "Mỗi thiết kế đều là sự đánh đổi, và điều quan trọng là biết mình đang đánh đổi điều gì.",
    "Con đường nhỏ dẫn ra bến đò, hai bên là ruộng lúa đang vào mùa gặt.",
];

const ENGLISH: [&str; 6] = [
    "The market opened early, and voices carried across the whole length of the river.",
    "A reliable system keeps working when the hardware fails, when the software has bugs, and when people make mistakes.",
    "Once the amount of data grows tenfold, the old way is often no longer fast enough.",
    "You can stop at any sentence, and come back later without losing your place.",
    "An index makes reading faster, but every write has to do a little more work.",
    "To understand a difficult idea, try to explain it to someone else in your own words.",
];

struct Setup {
    name: String,
    gpu: Option<Gpu>,
    workers: usize,
    threads: usize,
}

struct Score {
    device: String,
    /// Số giây tiếng làm được trong một giây.
    speed: f64,
    /// MB VRAM của máy tăng thêm. `None`: không hỏi được.
    vram: Option<i64>,
}

pub fn bench(data: &Path) -> Result<()> {
    let Found::At(library) = library(VOICE_LIB) else {
        bail!("bản cài này thiếu thư viện giọng đọc");
    };
    let dir = kit_dir(data);
    let part = |env: &str, part: &kit::Part| super::env(env).unwrap_or_else(|| dir.join(part.file));
    let files = Files {
        library,
        model: part(super::VOICE_ENV[0], &kit::SPEAKER),
        dictionary: part(super::VOICE_ENV[1], &kit::DICTIONARY),
        aligner: None,
        gpu: None,
    };
    if !files.model.is_file() || !files.dictionary.is_file() {
        bail!(
            "chưa có gói giọng đọc trong {}. Tải ở Cài đặt, mục Giọng đọc, rồi chạy lại",
            dir.display()
        );
    }
    let all = threads();
    let cpu = |workers: usize| Setup {
        name: format!(
            "CPU, {workers} tiến trình × {} luồng",
            (all / workers).max(1)
        ),
        gpu: None,
        workers,
        threads: (all / workers).max(1),
    };
    let mut setups: Vec<Setup> = [1, 2, 3].into_iter().map(cpu).collect();
    for index in 0..2 {
        for split in [false, true] {
            let gpu = Gpu { index, split };
            setups.push(Setup {
                name: format!("Card đồ họa ({gpu})"),
                gpu: Some(gpu),
                workers: 1,
                threads: all,
            });
        }
    }
    let logs = data.join("logs");
    std::fs::create_dir_all(&logs)?;
    let launch = Launch {
        log: Some(logs.join("voice-bench-worker.log")),
        ..Launch::this_exe()?
    };
    let mut report = String::new();
    let mut say = |line: String| {
        println!("{line}");
        report.push_str(&line);
        report.push('\n');
    };
    say("Đo tốc độ làm giọng, mất vài phút. Số càng lớn càng nhanh.".into());
    let mut best: Option<(f64, String)> = None;
    for setup in &setups {
        match run(&launch, &files, setup) {
            Ok(score) => {
                let vram = score
                    .vram
                    .map_or(String::new(), |mb| format!(", VRAM thêm {mb} MB"));
                say(format!(
                    "{}: nhanh {:.2} lần thời gian thực{vram} [{}]",
                    setup.name, score.speed, score.device
                ));
                if best.as_ref().is_none_or(|(speed, _)| score.speed > *speed) {
                    best = Some((score.speed, setup.name.clone()));
                }
            }
            Err(e) if format!("{e:#}").contains("has no device") => {
                say(format!("{}: máy không có card này", setup.name));
            }
            Err(e) => say(format!("{}: không chạy được, {e:#}", setup.name)),
        }
    }
    let english = kit::ENGLISH;
    if dir.join(english.file).is_file() {
        say(match english_speed(&launch, &dir, all) {
            Ok(speed) => {
                format!("Giọng chuyên tiếng Anh, CPU: nhanh {speed:.2} lần thời gian thực")
            }
            Err(e) => format!("Giọng chuyên tiếng Anh: không chạy được, {e:#}"),
        });
    }
    if let Some((speed, name)) = best {
        say(format!(
            "Nhanh nhất cho giọng chính: {name}. 10 giờ sách nói cần khoảng {:.1} giờ.",
            10.0 / speed
        ));
    }
    let path = logs.join("voice-bench.txt");
    std::fs::write(&path, report)?;
    println!("Đã ghi vào {}", path.display());
    Ok(())
}

fn run(launch: &Launch, files: &Files, setup: &Setup) -> Result<Score> {
    let before = vram();
    let voice = &kit::readers()[0].voice;
    // Cùng xuất phát sau khi mọi tiến trình đã nạp xong
    let ready = Barrier::new(setup.workers);
    let one = |at: usize| -> Result<(String, f64, f64, Option<i64>)> {
        let got = open(launch, files, setup, voice);
        ready.wait();
        let (mut worker, device) = got?;
        let began = Instant::now();
        let mut seconds = 0.0;
        for text in TEXT.iter().skip(at).step_by(setup.workers) {
            seconds += speak(&mut worker, text, voice)?;
        }
        let wall = began.elapsed().as_secs_f64();
        // Hỏi lúc tiến trình còn giữ model
        Ok((device, seconds, wall, vram()))
    };
    let one = &one;
    let done = std::thread::scope(|s| {
        let all: Vec<_> = (0..setup.workers)
            .map(|at| s.spawn(move || one(at)))
            .collect();
        all.into_iter()
            .map(|t| t.join().unwrap_or_else(|_| bail!("luồng đo bị sập")))
            .collect::<Result<Vec<_>>>()
    })?;
    let seconds: f64 = done.iter().map(|d| d.1).sum();
    let wall = done.iter().map(|d| d.2).fold(0.0, f64::max);
    Ok(Score {
        device: done[0].0.clone(),
        speed: seconds / wall.max(0.001),
        vram: done[0].3.zip(before).map(|(after, before)| after - before),
    })
}

fn open(launch: &Launch, files: &Files, setup: &Setup, voice: &Voice) -> Result<(Worker, String)> {
    let mut worker = Worker::start(launch, Priority::Normal)?;
    let load = Ask::LoadVoice {
        files: Files {
            gpu: setup.gpu,
            ..files.clone()
        },
        threads: setup.threads,
        card: String::new(),
    };
    let (Told::Voice { device }, _) = worker.ask(&load, &[])? else {
        bail!("câu trả lời lạc");
    };
    // Câu đầu gánh cả lúc dựng đồ thị và dịch shader
    speak(&mut worker, "Xin chào.", voice)?;
    speak(&mut worker, TEXT[0], voice)?;
    Ok((worker, device))
}

fn english_speed(launch: &Launch, voices: &Path, threads: usize) -> Result<f64> {
    let mut worker = Worker::start(launch, Priority::Normal)?;
    let files = super::english_files(voices.to_owned(), None);
    worker.ask(&Ask::LoadEnglish { files, threads }, &[])?;
    let voice = &kit::english_reader("").voice;
    speak(&mut worker, ENGLISH[0], voice)?;
    let began = Instant::now();
    let mut seconds = 0.0;
    for text in ENGLISH {
        seconds += speak(&mut worker, text, voice)?;
    }
    Ok(seconds / began.elapsed().as_secs_f64().max(0.001))
}

fn speak(worker: &mut Worker, text: &str, voice: &Voice) -> Result<f64> {
    let ask = Ask::Speak {
        words: text.split_whitespace().map(ToOwned::to_owned).collect(),
        voice: voice.clone(),
    };
    let frames = Frames::from_bytes(&worker.ask(&ask, &[])?.1).context("tiếng hỏng")?;
    Ok((frames.len() * FRAME) as f64 / f64::from(RATE))
}

/// MB VRAM đang dùng trên card NVIDIA đầu tiên.
fn vram() -> Option<i64> {
    Some(super::card::nvidia().first()?.1 as i64)
}
