//! Đọc thử các câu, mỗi dòng stdin một câu: `speak <thư mục giọng> <thư mục ra>`. Ghi `<n>.wav` và in mốc từng từ.

use anyhow::{Context as _, Result};
use std::io::{BufRead as _, Write as _};
use std::path::PathBuf;
use std::time::Instant;
use zbook_audio::voice::aac::{Decoder, FRAME, RATE};
use zbook_audio::voice::{Files, Speaker, Speech, Voice};

fn main() -> Result<()> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [voice, out] = args.as_slice() else {
        anyhow::bail!("speak <thư mục giọng> <thư mục ra>");
    };
    let env = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .with_context(|| format!("thiếu {name}"))
    };
    let files = Files {
        library: env("ZBOOK_AUDIOCPP")?,
        model: env("ZBOOK_VOICE_MODEL")?,
        dictionary: env("ZBOOK_SEA_G2P")?,
        aligner: env("ZBOOK_ALIGNER").ok(),
        gpu: std::env::var("ZBOOK_VOICE_DEVICE")
            .ok()
            .and_then(|d| d.parse().ok()),
    };
    let threads = std::env::var("THREADS").map_or(Ok(4), |n| n.parse())?;
    let voice = Voice::read(voice)?;
    let began = Instant::now();
    let mut speaker = Speaker::load(&files, threads)?;
    eprintln!("chạy trên {}", speaker.device());
    eprintln!("nạp model {:.2} s", began.elapsed().as_secs_f32());
    for (n, line) in std::io::stdin().lock().lines().enumerate() {
        let line = line?;
        let words: Vec<&str> = line.split_whitespace().collect();
        let began = Instant::now();
        let frames = speaker.speak(&words, &voice)?;
        let marks = speaker.align(&words, &frames)?;
        let speech = Speech { frames, marks };
        let took = began.elapsed().as_secs_f32();
        let seconds = (speech.frames.len() * FRAME) as f32 / RATE as f32;
        println!("{n}: {seconds:.2} s tiếng, làm mất {took:.2} s\t{line}");
        for m in speech.marks.iter().flatten() {
            let words = words[usize::from(m.first)..=usize::from(m.last)].join(" ");
            println!("\t{}\t{}\t{words}", m.start_ms, m.end_ms);
        }
        let mut decoder = Decoder::new()?;
        let mut pcm = Vec::new();
        let mut buf = [0; FRAME];
        for frame in speech.frames.iter() {
            decoder.decode(frame, &mut buf)?;
            pcm.extend(buf);
        }
        let lag = decoder.lag().min(pcm.len());
        write_wav(&out.join(format!("{n}.wav")), &pcm[lag..])?;
    }
    Ok(())
}

fn write_wav(path: &std::path::Path, pcm: &[i16]) -> Result<()> {
    let bytes = pcm.len() as u32 * 2;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + bytes).to_le_bytes())?;
    f.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x01\0")?;
    f.write_all(&RATE.to_le_bytes())?;
    f.write_all(&(RATE * 2).to_le_bytes())?;
    f.write_all(b"\x02\0\x10\0data")?;
    f.write_all(&bytes.to_le_bytes())?;
    for s in pcm {
        f.write_all(&s.to_le_bytes())?;
    }
    Ok(f.flush()?)
}
