//! Ghi `.m4b` và `.m4a`: tệp MP4 chỉ có tiếng, kèm chương, tên sách và bìa.
//!
//! Chương ghi hai lần vì trình nghe nhận hai kiểu khác nhau: `chpl` của Nero và một track chữ của QuickTime. `moov`
//! đứng trước `mdat` nên trình nghe biết hết chương ngay khi mới mở tệp.

use crate::voice::aac::{CONFIG, FRAME, RATE};
use anyhow::{Context as _, Result, ensure};
use std::io::Write;

/// Một đoạn dữ liệu trong `mdat` chứa chừng này khung, khoảng một giây.
const CHUNK: usize = 48;
/// `chpl` đếm chương bằng một byte.
const MAX_CHPL: usize = 255;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub title: String,
    /// Khung đầu tiên của chương.
    pub frame: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Cả sách trong một tệp, `.m4b`.
    Book,
    /// Một chương mỗi tệp, `.m4a`: số thứ tự và tổng số.
    Track(u16, u16),
}

#[derive(Clone, Debug)]
pub struct About<'a> {
    pub kind: Kind,
    pub title: &'a str,
    /// Tên sách, khi tệp chỉ là một chương của nó.
    pub album: &'a str,
    pub author: Option<&'a str>,
    /// Ảnh bìa PNG.
    pub cover: Option<&'a [u8]>,
    /// Theo thứ tự. Chương đầu phải ở khung 0. Rỗng thì tệp không có chương.
    pub chapters: &'a [Mark],
    /// Số mẫu im lặng bộ nén chèn ở đầu, để trình nghe bỏ qua.
    pub delay: usize,
}

fn atom(kind: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let len = 8 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut out = Vec::with_capacity(len);
    out.extend((len as u32).to_be_bytes());
    out.extend(kind);
    parts.iter().for_each(|p| out.extend(*p));
    out
}

/// Hộp có số bản và cờ ở đầu.
fn full(kind: &[u8; 4], version: u8, flags: u32, parts: &[&[u8]]) -> Vec<u8> {
    let head = (u32::from(version) << 24 | flags).to_be_bytes();
    let mut all: Vec<&[u8]> = vec![&head];
    all.extend(parts);
    atom(kind, &all)
}

fn be32(values: impl IntoIterator<Item = u32>) -> Vec<u8> {
    values.into_iter().flat_map(u32::to_be_bytes).collect()
}

const MATRIX: [u32; 9] = [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000];
/// Đồng hồ chung của tệp: mili giây.
const CLOCK: u32 = 1000;

fn ms(samples: u64) -> u64 {
    samples * u64::from(CLOCK) / u64::from(RATE)
}

/// Bản 1 của hộp có thời lượng 64 bit: sách trên 24 giờ tràn 32 bit ở 48 kHz.
fn timed(kind: &[u8; 4], flags: u32, before: &[u32], duration: u64, after: &[u8]) -> Vec<u8> {
    let before = be32(before.iter().copied());
    full(
        kind,
        1,
        flags,
        // Lúc tạo và lúc sửa để 0: cùng sách thì ra cùng tệp
        &[&[0; 16], &before, &duration.to_be_bytes(), after],
    )
}

fn stbl(entry: &[u8], times: &[(u32, u32)], sizes: &[u32], per: usize, offsets: &[u32]) -> Vec<u8> {
    let stsd = full(b"stsd", 0, 0, &[&be32([1]), entry]);
    let stts = full(
        b"stts",
        0,
        0,
        &[
            &be32([times.len() as u32]),
            &be32(times.iter().flat_map(|&(n, d)| [n, d])),
        ],
    );
    let mut runs = Vec::new();
    let (whole, rest) = (sizes.len() / per, sizes.len() % per);
    if whole > 0 {
        runs.extend([1, per as u32, 1]);
    }
    if rest > 0 {
        runs.extend([whole as u32 + 1, rest as u32, 1]);
    }
    let stsc = full(
        b"stsc",
        0,
        0,
        &[&be32([runs.len() as u32 / 3]), &be32(runs.iter().copied())],
    );
    let stsz = full(
        b"stsz",
        0,
        0,
        &[&be32([0, sizes.len() as u32]), &be32(sizes.iter().copied())],
    );
    let stco = full(
        b"stco",
        0,
        0,
        &[
            &be32([offsets.len() as u32]),
            &be32(offsets.iter().copied()),
        ],
    );
    atom(b"stbl", &[&stsd, &stts, &stsc, &stsz, &stco])
}

struct Track<'a> {
    id: u32,
    handler: &'a [u8; 4],
    name: &'a str,
    /// Hộp đầu của `minf`.
    head: Vec<u8>,
    table: Vec<u8>,
    samples: u64,
    /// Số mẫu bỏ qua ở đầu.
    skip: u64,
    /// Track chữ ghi tên chương.
    chapters: Option<u32>,
}

impl Track<'_> {
    fn build(&self) -> Vec<u8> {
        let audio = self.handler == b"soun";
        let shown = ms(self.samples - self.skip);
        // Track chương tắt sẵn, để trình nghe không coi nó là phụ đề
        let flags = if audio { 7 } else { 0 };
        let mut after = be32([0, 0]);
        after.extend([
            0,
            0,
            0,
            u8::from(!audio),
            if audio { 1 } else { 0 },
            0,
            0,
            0,
        ]);
        after.extend(be32(MATRIX));
        after.extend(be32([0, 0]));
        let tkhd = timed(b"tkhd", flags, &[self.id, 0], shown, &after);
        let mut edit = be32([1]);
        edit.extend(shown.to_be_bytes());
        edit.extend(self.skip.to_be_bytes());
        edit.extend(be32([0x10000]));
        let edts = atom(b"edts", &[&full(b"elst", 1, 0, &[&edit])]);
        let tref = self
            .chapters
            .map(|id| atom(b"tref", &[&atom(b"chap", &[&be32([id])])]))
            .unwrap_or_default();
        // "und"
        let mdhd = timed(b"mdhd", 0, &[RATE], self.samples, &[0x55, 0xC4, 0, 0]);
        let hdlr = full(
            b"hdlr",
            0,
            0,
            &[&[0; 4], self.handler, &[0; 12], self.name.as_bytes(), &[0]],
        );
        let dref = full(b"dref", 0, 0, &[&be32([1]), &full(b"url ", 0, 1, &[])]);
        let dinf = atom(b"dinf", &[&dref]);
        let minf = atom(b"minf", &[&self.head, &dinf, &self.table]);
        let mdia = atom(b"mdia", &[&mdhd, &hdlr, &minf]);
        atom(b"trak", &[&tkhd, &edts, &tref, &mdia])
    }
}

fn audio_entry() -> Vec<u8> {
    let config = [&[0x05, CONFIG.len() as u8][..], &CONFIG].concat();
    // MPEG-4 audio, luồng tiếng
    let mut decoder = vec![0x40, 0x15, 0, 0, 0];
    decoder.extend(be32([64_000, 64_000]));
    decoder.extend(config);
    let mut es = vec![0, 0, 0, 0x04, decoder.len() as u8];
    es.extend(decoder);
    es.extend([0x06, 1, 2]);
    let esds = full(b"esds", 0, 0, &[&[0x03, es.len() as u8], &es]);
    let mut body = vec![0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
    body.extend([0, 1, 0, 16, 0, 0, 0, 0]);
    body.extend(be32([RATE << 16]));
    atom(b"mp4a", &[&body, &esds])
}

/// Kiểu mẫu "text" của QuickTime, mọi thứ mặc định.
fn text_entry() -> Vec<u8> {
    let mut body = vec![0, 0, 0, 0, 0, 0, 0, 1];
    body.resize(8 + 43, 0);
    atom(b"text", &[&body])
}

/// Cắt ở ranh giới ký tự.
fn cut(text: &str, bytes: usize) -> &str {
    &text[..text.floor_char_boundary(bytes)]
}

fn text_sample(title: &str) -> Vec<u8> {
    let title = cut(title, 1000);
    let mut out = (title.len() as u16).to_be_bytes().to_vec();
    out.extend(title.as_bytes());
    // Báo rằng chữ là UTF-8
    out.extend(atom(b"encd", &[&[0, 0, 1, 0]]));
    out
}

fn chpl(chapters: &[Mark], delay: usize) -> Vec<u8> {
    let chapters = &chapters[..chapters.len().min(MAX_CHPL)];
    let mut body = vec![0, 0, 0, 0, chapters.len() as u8];
    for c in chapters {
        let at = (c.frame * FRAME).saturating_sub(delay) as u64;
        // Đơn vị 100 nano giây
        body.extend((at * 10_000_000 / u64::from(RATE)).to_be_bytes());
        let title = cut(&c.title, 255);
        body.push(title.len() as u8);
        body.extend(title.as_bytes());
    }
    full(b"chpl", 1, 0, &[&body])
}

fn tags(about: &About<'_>) -> Vec<u8> {
    let data = |kind: u32, value: &[u8]| atom(b"data", &[&be32([kind, 0]), value]);
    let text = |name: &[u8; 4], value: &str| atom(name, &[&data(1, value.as_bytes())]);
    let mut list = text(b"\xa9nam", about.title);
    list.extend(text(b"\xa9alb", about.album));
    if let Some(author) = about.author {
        list.extend(text(b"\xa9ART", author));
        list.extend(text(b"aART", author));
    }
    list.extend(text(b"\xa9gen", "Audiobook"));
    list.extend(text(b"\xa9too", "Zbook"));
    // Loại 2: sách nói
    list.extend(atom(b"stik", &[&data(21, &[2])]));
    if let Kind::Track(n, of) = about.kind {
        let mut value = vec![0, 0];
        value.extend(n.to_be_bytes());
        value.extend(of.to_be_bytes());
        value.extend([0, 0]);
        list.extend(atom(b"trkn", &[&data(0, &value)]));
    }
    if let Some(cover) = about.cover {
        list.extend(atom(b"covr", &[&data(14, cover)]));
    }
    let hdlr = full(b"hdlr", 0, 0, &[&[0; 4], b"mdir", b"appl", &[0; 8], &[0]]);
    full(b"meta", 0, 0, &[&hdlr, &atom(b"ilst", &[&list])])
}

/// `sizes`: cỡ của mọi khung, đã biết trước. `frames`: dữ liệu của chúng, theo từng mẻ bất kỳ.
pub fn write(
    out: &mut impl Write,
    about: &About<'_>,
    sizes: &[u16],
    frames: impl IntoIterator<Item = Result<Vec<u8>>>,
) -> Result<()> {
    ensure!(!sizes.is_empty(), "chưa có tiếng nào để ghi");
    let chapters = about.chapters;
    ensure!(
        chapters.first().is_none_or(|c| c.frame == 0)
            && chapters.windows(2).all(|w| w[0].frame < w[1].frame)
            && chapters.last().is_none_or(|c| c.frame < sizes.len()),
        "mốc chương lệch với tiếng"
    );
    let samples = (sizes.len() * FRAME) as u64;
    let delay = about.delay.min(FRAME * sizes.len() - 1);
    let titles: Vec<Vec<u8>> = chapters.iter().map(|c| text_sample(&c.title)).collect();
    let text_len: usize = titles.iter().map(Vec::len).sum();
    let audio_len: u64 = sizes.iter().map(|&n| u64::from(n)).sum();
    let ftyp = atom(b"ftyp", &[b"M4B \0\0\x02\0M4B M4A mp42isom"]);
    let ftyp = match about.kind {
        Kind::Book => ftyp,
        Kind::Track(..) => atom(b"ftyp", &[b"M4A \0\0\x02\0M4A mp42isom"]),
    };

    let audio_sizes: Vec<u32> = sizes.iter().map(|&n| u32::from(n)).collect();
    let moov = |base: u64| -> Vec<u8> {
        let mut at = base;
        let text_offsets: Vec<u32> = titles
            .iter()
            .map(|t| {
                let here = at as u32;
                at += t.len() as u64;
                here
            })
            .collect();
        let audio_offsets: Vec<u32> = sizes
            .chunks(CHUNK)
            .map(|c| {
                let here = at as u32;
                at += c.iter().map(|&n| u64::from(n)).sum::<u64>();
                here
            })
            .collect();
        let has_chapters = !chapters.is_empty();
        let audio = Track {
            id: 1,
            handler: b"soun",
            name: "Zbook",
            head: full(b"smhd", 0, 0, &[&[0; 4]]),
            table: stbl(
                &audio_entry(),
                &[(sizes.len() as u32, FRAME as u32)],
                &audio_sizes,
                CHUNK,
                &audio_offsets,
            ),
            samples,
            skip: delay as u64,
            chapters: has_chapters.then_some(2),
        }
        .build();
        let text = if has_chapters {
            // Chương đầu bắt đầu ở mẫu 0 của track này, còn tiếng thì đã bỏ phần trễ
            let start = |c: &Mark| (c.frame * FRAME).saturating_sub(delay) as u64;
            let end = samples - delay as u64;
            let times: Vec<(u32, u32)> = chapters
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let next = chapters.get(i + 1).map_or(end, start);
                    (1, u32::try_from(next - start(c)).unwrap_or(u32::MAX))
                })
                .collect();
            let gmin = full(
                b"gmin",
                0,
                0,
                &[&[0, 0x40, 0x80, 0, 0x80, 0, 0x80, 0, 0, 0, 0, 0]],
            );
            let sizes: Vec<u32> = titles.iter().map(|t| t.len() as u32).collect();
            Track {
                id: 2,
                handler: b"text",
                name: "Chương",
                head: atom(b"gmhd", &[&gmin, &atom(b"text", &[&be32(MATRIX)])]),
                table: stbl(&text_entry(), &times, &sizes, 1, &text_offsets),
                samples: end,
                skip: 0,
                chapters: None,
            }
            .build()
        } else {
            Vec::new()
        };
        let mut after = be32([0x10000]);
        after.extend([1, 0]);
        after.extend([0; 10]);
        after.extend(be32(MATRIX));
        after.extend([0; 24]);
        after.extend(be32([3]));
        let mvhd = timed(b"mvhd", 0, &[CLOCK], ms(samples - delay as u64), &after);
        let mut extra = tags(about);
        if has_chapters {
            extra.extend(chpl(chapters, delay));
        }
        atom(b"moov", &[&mvhd, &audio, &text, &atom(b"udta", &[&extra])])
    };
    // Cỡ của `moov` không phụ thuộc giá trị các vị trí ghi trong nó
    let base = (ftyp.len() + moov(0).len() + 8) as u64;
    let body = text_len as u64 + audio_len;
    u32::try_from(base + body).context("sách quá dài cho một tệp, hãy xuất từng chương")?;
    out.write_all(&ftyp)?;
    out.write_all(&moov(base))?;
    out.write_all(&(body as u32 + 8).to_be_bytes())?;
    out.write_all(b"mdat")?;
    for t in &titles {
        out.write_all(t)?;
    }
    let mut wrote = 0;
    for part in frames {
        let part = part?;
        wrote += part.len() as u64;
        out.write_all(&part)?;
    }
    ensure!(wrote == audio_len, "tiếng có {wrote} byte, cần {audio_len}");
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::aac::{encode, silence};

    fn about<'a>(chapters: &'a [Mark], delay: usize) -> About<'a> {
        About {
            kind: Kind::Book,
            title: "Xác suất căn bản",
            album: "Xác suất căn bản",
            author: Some("Nguyễn Văn A"),
            cover: None,
            chapters,
            delay,
        }
    }

    /// Đường dẫn các hộp, theo thứ tự trong tệp.
    fn walk(data: &[u8], path: &str, at: usize, out: &mut Vec<(String, usize, usize)>) {
        let mut i = 0;
        while i + 8 <= data.len() {
            let len = u32::from_be_bytes(data[i..i + 4].try_into().unwrap()) as usize;
            assert!(len >= 8 && i + len <= data.len(), "{path} hỏng ở {i}");
            let name = String::from_utf8_lossy(&data[i + 4..i + 8]).into_owned();
            let here = format!("{path}/{name}");
            out.push((here.clone(), at + i + 8, len - 8));
            if ["moov", "trak", "mdia", "minf", "stbl", "udta", "edts"].contains(&name.as_str()) {
                walk(&data[i + 8..i + len], &here, at + i + 8, out);
            }
            i += len;
        }
        assert_eq!(i, data.len(), "{path} thừa byte");
    }

    fn numbers(file: &[u8], at: usize, len: usize) -> Vec<u32> {
        file[at..at + len]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_be_bytes(*b))
            .collect()
    }

    #[test]
    fn offsets_point_at_the_frames_and_titles_they_name() {
        let tone: Vec<f32> = (0..90_000).map(|i| (i as f32 * 0.05).sin() * 0.4).collect();
        let (a, delay) = encode(&tone).unwrap();
        let gap = silence(30).unwrap();
        let all: Vec<&[u8]> = a.iter().chain(gap.iter()).chain(a.iter()).collect();
        let sizes: Vec<u16> = all.iter().map(|f| f.len() as u16).collect();
        let marks = [
            Mark {
                title: "Mở đầu".into(),
                frame: 0,
            },
            Mark {
                title: "Chương 1".into(),
                frame: a.len() + 30,
            },
        ];
        let mut file = Vec::new();
        write(
            &mut file,
            &about(&marks, delay),
            &sizes,
            all.iter().map(|f| Ok(f.to_vec())),
        )
        .unwrap();
        let mut boxes = Vec::new();
        walk(&file, "", 0, &mut boxes);
        let tables = |name: &str| -> Vec<Vec<u32>> {
            boxes
                .iter()
                .filter(|b| b.0.ends_with(name))
                .map(|b| numbers(&file, b.1 + 4, b.2 - 4))
                .collect()
        };
        let offsets = tables("/stco");
        assert_eq!(offsets.len(), 2);
        for (chunk, &at) in offsets[0][1..].iter().enumerate() {
            let want = all[chunk * CHUNK];
            assert_eq!(&file[at as usize..at as usize + want.len()], want);
        }
        let second = offsets[1][2] as usize;
        assert_eq!(
            &file[second + 2..second + 2 + "Chương 1".len()],
            "Chương 1".as_bytes()
        );
        // Tổng thời lượng các chương bằng thời lượng tiếng nghe được
        let times = &tables("/stts")[1];
        let total = (all.len() * FRAME - delay) as u32;
        assert_eq!(times[2] + times[4], total);
        assert_eq!(boxes[0].0, "/ftyp");
        assert!(boxes.iter().any(|b| b.0 == "/moov/udta/chpl"));
    }

    #[test]
    fn wrong_input_is_refused_before_it_becomes_a_broken_file() {
        let one = |frame| Mark {
            title: "a".into(),
            frame,
        };
        let sizes = [3u16; 4];
        let good = || vec![Ok(vec![0u8; 12])];
        let mut sink = Vec::new();
        assert!(write(&mut sink, &about(&[], 0), &[], good()).is_err());
        assert!(write(&mut sink, &about(&[one(1)], 0), &sizes, good()).is_err());
        assert!(write(&mut sink, &about(&[one(0), one(4)], 0), &sizes, good()).is_err());
        assert!(write(&mut sink, &about(&[], 0), &sizes, vec![Ok(vec![0u8; 11])]).is_err());
        assert!(write(&mut sink, &about(&[one(0)], 0), &sizes, good()).is_ok());
    }
}
