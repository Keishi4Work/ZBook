//! Xuất sách nói để nghe ngoài app: một tệp `.m4b` có chương, hoặc mỗi chương một tệp `.m4a`.

use crate::mp4::{self, About, Kind, Mark};
use crate::script::{Chapter, Pause, Sentence};
use crate::studio::{Studio, gap};
use crate::voice::Speech;
use crate::voice::aac::{FRAME, Frames, RATE, encode, silence};
use anyhow::{Context as _, Result, bail, ensure};
use std::fs::File;
use std::io::{BufWriter, Write as _};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use unicode_normalization::UnicodeNormalization as _;

/// Sách không tìm ra chương thì chia khoảng này một phần, ở chỗ hết đoạn.
const PART_SECONDS: usize = 30 * 60;
/// Chừng này câu hỏng liền nhau thì lỗi không còn là của riêng câu nào.
const MAX_BROKEN_RUN: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Đường dẫn tệp `.m4b`.
    Book(PathBuf),
    /// Thư mục, mỗi chương một tệp trong đó.
    Tracks(PathBuf),
}

#[derive(Clone, Debug)]
pub struct Job {
    /// Trang cần xuất, đếm từ 0.
    pub pages: Range<u32>,
    /// Chỉ xuất chương này: thứ tự trong [`Studio::chapters`]. `pages` phải gồm cả trang đầu của chương sau.
    pub chapter: Option<usize>,
    pub title: String,
    pub author: Option<String>,
    /// PNG.
    pub cover: Option<Vec<u8>>,
    pub target: Target,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Số trang đã nhìn bố cục trên tổng số.
    Pages(u32, u32),
    /// Số câu đã có tiếng trên tổng số, và số giây tiếng đã có.
    Sentences(usize, usize, f64),
    Writing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub files: Vec<PathBuf>,
    pub seconds: f64,
    pub chapters: usize,
    /// Câu không tạo được tiếng nên bị bỏ qua: trang, đếm từ 0, và chữ.
    pub broken: Vec<(u32, String)>,
}

/// Giữa hai bước, `step` được mượn `studio` để làm việc gấp hơn. Nó trả lỗi thì dừng; tiếng đã tạo vẫn còn trong kho, lần sau làm tiếp.
pub fn export(
    studio: &mut Studio,
    job: &Job,
    mut step: impl FnMut(&mut Studio, Step) -> Result<()>,
) -> Result<Report> {
    // Người nghe đổi giọng giữa chừng thì file vẫn chỉ một giọng, và tiếng đã tạo vẫn tìm lại được
    let voice = studio.voice().clone();
    let mut step = move |studio: &mut Studio, at| {
        let done = step(studio, at);
        studio.set_voice(voice.clone());
        done
    };
    let total = job.pages.len() as u32;
    let first = job.pages.start;
    let mut sentences = studio.sentences(job.pages.clone(), |studio, page| {
        step(
            studio,
            Step::Pages((page + 1).saturating_sub(first).min(total), total),
        )
    })?;
    // Chương có thể bắt đầu giữa trang, nên cắt theo câu chứ không theo trang
    let only = job.chapter.and_then(|i| studio.chapters().get(i));
    let only = only.map(|c| c.title.clone());
    if let Some(i) = job.chapter.filter(|_| only.is_some()) {
        if let Some(next) = studio.chapters().get(i + 1) {
            sentences.truncate(start_of(&sentences, next));
        }
        sentences.drain(..start_of(&sentences, &studio.chapters()[i]));
    }
    ensure!(
        !sentences.is_empty(),
        "không có chữ nào để đọc trong các trang này"
    );

    let mut lengths = Vec::with_capacity(sentences.len());
    let mut broken = Vec::new();
    let (mut run, mut frames) = (0, 0);
    step(studio, Step::Sentences(0, sentences.len(), 0.0))?;
    for (i, s) in sentences.iter().enumerate() {
        // File xuất không cần mốc từng từ. Lúc nghe trong app thì căn thêm sau
        let len = match studio.sound(s) {
            Ok(len) => {
                run = 0;
                len
            }
            Err(e) => {
                run += 1;
                if run >= MAX_BROKEN_RUN {
                    return Err(e.context("không tạo được giọng đọc"));
                }
                eprintln!("nghe sách: bỏ câu ở trang {}: {e:#}", s.start().0 + 1);
                broken.push((s.start().0, s.text()));
                0
            }
        };
        lengths.push(len);
        frames += len + gap(s.pause);
        step(
            studio,
            Step::Sentences(i + 1, sentences.len(), seconds(frames)),
        )?;
    }
    ensure!(lengths.iter().any(|&n| n > 0), "không có tiếng nào để ghi");
    step(studio, Step::Writing)?;

    let starts = match only {
        Some(title) => vec![(0, title)],
        None => starts(&sentences, studio.chapters(), &lengths),
    };
    let quiet = silence(gap(Pause::Chapter))?;
    let delay = encode(&[0.0; FRAME])?.1;
    let mut out = Out {
        studio,
        sentences: &sentences,
        lengths: &lengths,
        quiet: &quiet,
        delay,
        job,
    };
    let files = match &job.target {
        Target::Book(path) => {
            out.write(path, Kind::Book, 0..sentences.len(), &starts)?;
            vec![path.clone()]
        }
        Target::Tracks(dir) => {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("không tạo được {}", dir.display()))?;
            let count = u16::try_from(starts.len()).context("quá nhiều chương")?;
            let mut files = Vec::new();
            for (i, (from, title)) in starts.iter().enumerate() {
                let to = starts.get(i + 1).map_or(sentences.len(), |s| s.0);
                let name = format!("{:02} - {}.m4a", i + 1, file_name(title));
                let path = dir.join(name);
                let one = [(*from, title.clone())];
                out.write(&path, Kind::Track(i as u16 + 1, count), *from..to, &one)?;
                files.push(path);
            }
            files
        }
    };
    Ok(Report {
        files,
        seconds: seconds(frames),
        chapters: starts.len(),
        broken,
    })
}

fn seconds(frames: usize) -> f64 {
    (frames * FRAME) as f64 / f64::from(RATE)
}

/// Bỏ ký tự mà hệ tệp nào đó không nhận.
fn file_name(title: &str) -> String {
    let clean: String = title
        .chars()
        .map(|c| {
            if c.is_control() || r#"/\:*?"<>|"#.contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = clean.chars().take(80).collect();
    let short = short.trim_end_matches(['.', ' ']);
    if short.is_empty() {
        "Phần".into()
    } else {
        short.into()
    }
}

fn plain(text: &str) -> String {
    let letters = text.nfc().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

/// Câu đầu của một chương: câu mang đúng tên chương trên trang của nó, không thấy thì câu đầu trang.
fn start_of(sentences: &[Sentence], c: &Chapter) -> usize {
    let from = sentences.partition_point(|s| s.start().0 < c.page);
    let title = plain(&c.title);
    let here = || {
        sentences[from..]
            .iter()
            .take_while(|s| s.start().0 == c.page)
            .enumerate()
    };
    let same = |s: &Sentence| {
        let text = plain(&s.text());
        !text.is_empty() && (text.starts_with(&title) || title.starts_with(&text))
    };
    here()
        .find(|(_, s)| s.head > 0 && same(s))
        .or_else(|| here().find(|(_, s)| s.head == 1))
        // Tên chương cùng cỡ chữ với thân bài thì không được coi là tiêu đề
        .or_else(|| here().find(|(_, s)| s.words.len() > 1 && same(s)))
        .map_or(from, |(i, _)| from + i)
}

/// Câu đầu của từng chương và tên chương. Luôn có ít nhất một, và cái đầu tiên ở câu 0.
fn starts(sentences: &[Sentence], chapters: &[Chapter], lengths: &[usize]) -> Vec<(usize, String)> {
    let (Some(first), Some(last)) = (sentences.first(), sentences.last()) else {
        return Vec::new();
    };
    let (first, last) = (first.start().0, last.start().0);
    let mut out: Vec<(usize, String)> = Vec::new();
    // Dãy trang bắt đầu giữa một chương thì phần đầu mang tên chương đó
    let running = chapters.iter().rfind(|c| c.page < first);
    for c in chapters.iter().filter(|c| (first..=last).contains(&c.page)) {
        let at = start_of(sentences, c);
        match out.last() {
            // Hai mục lục cùng trỏ một chỗ: giữ tên đầu
            Some((prev, _)) if *prev >= at => {}
            _ if at < sentences.len() => out.push((at, c.title.clone())),
            _ => {}
        }
    }
    if out.is_empty() {
        return match running {
            Some(c) => vec![(0, c.title.clone())],
            None => parts(sentences, lengths),
        };
    }
    if out[0].0 > 0 {
        let name = running.map_or("Mở đầu", |c| c.title.as_str());
        out.insert(0, (0, name.into()));
    }
    out
}

fn parts(sentences: &[Sentence], lengths: &[usize]) -> Vec<(usize, String)> {
    let mut out = vec![0];
    let mut frames = 0;
    for (i, s) in sentences.iter().enumerate() {
        frames += lengths[i] + gap(s.pause);
        let left = sentences.len() - i > 1;
        if left && s.pause > Pause::Sentence && seconds(frames) >= PART_SECONDS as f64 {
            out.push(i + 1);
            frames = 0;
        }
    }
    (1..)
        .zip(out)
        .map(|(n, at)| (at, format!("Phần {n}")))
        .collect()
}

struct Out<'a> {
    studio: &'a mut Studio,
    sentences: &'a [Sentence],
    lengths: &'a [usize],
    quiet: &'a Frames,
    delay: usize,
    job: &'a Job,
}

impl Out<'_> {
    fn write(
        &mut self,
        path: &Path,
        kind: Kind,
        range: Range<usize>,
        starts: &[(usize, String)],
    ) -> Result<()> {
        let mut sizes: Vec<u16> = Vec::new();
        let mut marks = Vec::new();
        let mut starts = starts.iter().peekable();
        for i in range.clone() {
            if let Some((_, title)) = starts.next_if(|s| s.0 == i) {
                // Chương mà mọi câu trước nó đều hỏng vẫn phải có chỗ riêng
                marks.push(Mark {
                    title: title.clone(),
                    frame: sizes.len(),
                });
            }
            if self.lengths[i] > 0 {
                let speech = self.speech(i)?;
                sizes.extend(&speech.frames.sizes);
            }
            sizes.extend(self.gap(i).sizes);
        }
        marks.dedup_by_key(|m| m.frame);
        let title = match kind {
            Kind::Book => self.job.title.as_str(),
            Kind::Track(..) => marks.first().map_or("", |m| m.title.as_str()),
        };
        let title = title.to_owned();
        let part = with_tail(path, ".part");
        let result = (|| {
            let file = File::create(&part)
                .with_context(|| format!("không ghi được {}", part.display()))?;
            let mut file = BufWriter::new(file);
            let about = About {
                kind,
                title: &title,
                album: &self.job.title,
                author: self.job.author.as_deref(),
                cover: self.job.cover.as_deref(),
                // Tệp của một chương thì không cần mốc chương bên trong
                chapters: if kind == Kind::Book { &marks } else { &[] },
                delay: self.delay,
            };
            let frames = range.map(|i| {
                let mut data = if self.lengths[i] > 0 {
                    self.speech(i)?.frames.data.clone()
                } else {
                    Vec::new()
                };
                data.extend(self.gap(i).data);
                Ok(data)
            });
            mp4::write(&mut file, &about, &sizes, frames)?;
            file.flush()?;
            file.into_inner().map_err(|e| e.into_error())?.sync_all()?;
            std::fs::rename(&part, path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        result
    }

    fn speech(&self, i: usize) -> Result<Arc<Speech>> {
        let key = self.studio.key(&self.sentences[i]);
        match self.studio.shelf().speech(&key)? {
            Some(s) if s.frames.len() == self.lengths[i] => Ok(Arc::new(s)),
            _ => bail!("tiếng của câu {i} không còn trong kho"),
        }
    }

    fn gap(&self, i: usize) -> Frames {
        let n = gap(self.sentences[i].pause);
        let sizes = self.quiet.sizes[..n].to_vec();
        let bytes = sizes.iter().map(|&s| usize::from(s)).sum();
        Frames {
            data: self.quiet.data[..bytes].to_vec(),
            sizes,
        }
    }
}

fn with_tail(path: &Path, tail: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(tail);
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::tests::{Fake, pages, studio};

    fn job(target: Target) -> Job {
        Job {
            pages: 0..3,
            chapter: None,
            title: "Sách thử".into(),
            author: None,
            cover: None,
            target,
        }
    }

    fn book() -> Vec<crate::studio::PageText> {
        pages(&[
            &["Lời nói đầu ngắn.", "", "", "Câu hai."],
            &["Chương 1. Bắt đầu", "", "", "Nội dung một."],
            &["Chương 2. Kết thúc", "", "", "Nội dung hai."],
        ])
    }

    #[test]
    fn one_file_with_chapters_and_a_second_run_makes_nothing_new() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake::default();
        let mut s = studio(dir.path(), &book(), &fake);
        let path = dir.path().join("a.m4b");
        let mut steps = Vec::new();
        let report = export(&mut s, &job(Target::Book(path.clone())), |_, s| {
            steps.push(s);
            Ok(())
        })
        .unwrap();
        assert!(
            report.broken.is_empty() && report.seconds > 1.0,
            "{report:?}"
        );
        assert_eq!(steps[2], Step::Pages(3, 3));
        assert_eq!(steps.last(), Some(&Step::Writing));
        assert!(!dir.path().join("a.m4b.part").exists());
        let first = std::fs::read(&path).unwrap();
        fake.take();
        export(&mut s, &job(Target::Book(path.clone())), |_, _| Ok(())).unwrap();
        assert!(fake.take().is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), first);
    }

    #[test]
    fn exporting_leaves_word_times_for_later() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake {
            marks: true,
            ..Fake::default()
        };
        let mut s = studio(dir.path(), &book(), &fake);
        let to = Target::Book(dir.path().join("a.m4b"));
        export(&mut s, &job(to), |_, _| Ok(())).unwrap();
        let log = fake.take();
        assert!(log.iter().any(|l| l.starts_with("speak")), "{log:?}");
        assert!(!log.iter().any(|l| l.starts_with("align")), "{log:?}");
        // Lúc nghe mới căn, và không tạo lại tiếng
        let first = s.sentences(0..1, |_, _| Ok(())).unwrap().remove(0);
        assert!(s.speech(&first).unwrap().marks.is_some());
        let log = fake.take();
        assert!(log.len() == 1 && log[0].starts_with("align"), "{log:?}");
    }

    #[test]
    fn one_chapter_is_cut_at_its_title_even_in_the_middle_of_a_page() {
        let book = pages(&[
            &["CHƯƠNG 1. MỞ ĐẦU", "", "", "Nội dung một."],
            &[
                "Đuôi chương một.",
                "",
                "",
                "CHƯƠNG 2. KẾT THÚC",
                "",
                "",
                "Nội dung hai.",
            ],
        ]);
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake::default();
        let mut s = studio(dir.path(), &book, &fake);
        assert_eq!(s.chapters().len(), 2);
        let mut said = |chapter, pages| {
            let one = Job {
                pages,
                chapter: Some(chapter),
                ..job(Target::Book(dir.path().join("a.m4b")))
            };
            let report = export(&mut s, &one, |_, _| Ok(())).unwrap();
            assert_eq!(report.chapters, 1);
            fake.take().join("\n")
        };
        let first = said(0, 0..2);
        assert!(first.contains("Đuôi chương một") && !first.to_lowercase().contains("kết"));
        let second = said(1, 1..2);
        assert!(
            second.to_lowercase().contains("kết") && second.contains("hai"),
            "{second}"
        );
    }

    #[test]
    fn stopping_keeps_what_was_made_and_leaves_no_half_file() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake::default();
        let mut s = studio(dir.path(), &book(), &fake);
        let target = Target::Tracks(dir.path().join("ra"));
        let stopped = export(&mut s, &job(target.clone()), |_, s| match s {
            Step::Sentences(2, ..) => bail!("dừng"),
            _ => Ok(()),
        });
        assert!(stopped.is_err() && !dir.path().join("ra").exists());
        let before = fake
            .take()
            .iter()
            .filter(|l| l.starts_with("speak"))
            .count();
        assert_eq!(before, 2);
        export(&mut s, &job(target), |_, _| Ok(())).unwrap();
        let after = fake.take();
        assert!(
            after
                .iter()
                .all(|l| !l.contains("Lời nói đầu") && !l.contains("Câu hai"))
        );
    }

    #[test]
    fn a_bad_sentence_is_skipped_but_a_dead_voice_stops_the_job() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake {
            breaks: Some("hai"),
            ..Fake::default()
        };
        let mut s = studio(dir.path(), &book(), &fake);
        let target = job(Target::Book(dir.path().join("a.m4b")));
        let report = export(&mut s, &target, |_, _| Ok(())).unwrap();
        let pages: Vec<u32> = report.broken.iter().map(|b| b.0).collect();
        assert_eq!(pages, [0, 2]);

        let dir = tempfile::tempdir().unwrap();
        let fake = Fake {
            breaks: Some(""),
            ..Fake::default()
        };
        let mut s = studio(dir.path(), &book(), &fake);
        assert!(export(&mut s, &target, |_, _| Ok(())).is_err());
        assert_eq!(
            fake.take()
                .iter()
                .filter(|l| l.starts_with("speak"))
                .count(),
            3
        );
    }

    fn sentence(text: &str, page: u32, head: u8, pause: Pause) -> Sentence {
        let words = text.split(' ').map(|w| crate::script::Word {
            text: w.into(),
            spans: vec![crate::script::Span { page, chars: 0..1 }],
        });
        Sentence {
            words: words.collect(),
            pause,
            head,
        }
    }

    fn chapter(title: &str, page: u32) -> Chapter {
        Chapter {
            title: title.into(),
            page,
        }
    }

    #[test]
    fn chapters_start_at_their_title_not_at_the_top_of_the_page() {
        let all = [
            sentence("Hết chương trước.", 4, 0, Pause::Paragraph),
            sentence("Chương 2. Kỳ vọng", 4, 1, Pause::Chapter),
            sentence("Nội dung.", 5, 0, Pause::Paragraph),
        ];
        let len = [10, 10, 10];
        let list = [
            chapter("Chương 1", 0),
            chapter("CHƯƠNG 2: KỲ VỌNG", 4),
            chapter("Chương 3", 9),
        ];
        assert_eq!(
            starts(&all, &list, &len),
            [
                (0, "Chương 1".to_owned()),
                (1, "CHƯƠNG 2: KỲ VỌNG".to_owned())
            ]
        );
        assert_eq!(starts(&all, &list[1..], &len)[0], (0, "Mở đầu".to_owned()));
        // Cả dãy nằm gọn trong một chương
        assert_eq!(
            starts(&all[2..], &list[1..], &len[2..]),
            [(0, "CHƯƠNG 2: KỲ VỌNG".to_owned())]
        );
    }

    #[test]
    fn a_book_without_chapters_is_cut_at_paragraph_ends() {
        let half = PART_SECONDS * RATE as usize / FRAME / 2 + 1;
        let all: Vec<Sentence> = [
            Pause::Sentence,
            Pause::Sentence,
            Pause::Paragraph,
            Pause::Paragraph,
        ]
        .iter()
        .map(|&p| sentence("a", 0, 0, p))
        .collect();
        assert_eq!(
            starts(&all, &[], &[half; 4]),
            [(0, "Phần 1".to_owned()), (3, "Phần 2".to_owned())]
        );
        assert_eq!(file_name(" 1/2: Kỳ vọng? "), "1 2 Kỳ vọng");
        assert_eq!(file_name("..."), "Phần");
    }
}
