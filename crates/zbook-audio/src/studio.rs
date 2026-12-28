//! Từ chữ trong kho tới tiếng từng câu: nhìn bố cục trang nào thì mới tách câu trang đó, câu nào có rồi thì không
//! làm lại. Không có luồng nào ở đây; bên gọi quyết định làm gì trước.

use crate::script::{Chapter, Choice, Page, Passage, Pause, Script, Sentence, Span};
use crate::shelf::{Key, Shelf};
use crate::voice::aac::{FRAME, RATE};
use crate::voice::{Speech, Voice};
use crate::worker::{Eyes, Look, Mouth, text_hash};
use anyhow::{Result, ensure};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use zbook_pdf::{CharBox, OutlineItem};

/// Đổi cách đọc hay cách nén thì tăng số này: câu cũ sẽ được làm lại.
const RECIPE: &str = "vieneu-v3-turbo-q8 1";
/// Mỗi lần hỏi kiểu chữ của chừng này trang.
const LOOK_BATCH: u32 = 64;
/// Im lặng sẵn có giữa hai câu: phần chừa ở hai đầu và phần đệm của bộ nén.
const SLACK_MS: u32 = 190;

/// Chữ của một trang như đang lưu trong kho.
#[derive(Clone, Debug, Default)]
pub struct PageText {
    pub text: String,
    pub geom: Vec<CharBox>,
}

/// Quãng nghỉ sau câu, tính bằng khung im lặng chèn thêm.
pub fn gap(pause: Pause) -> usize {
    let ms = match pause {
        Pause::Sentence => 350,
        Pause::Paragraph => 700,
        Pause::Section => 1000,
        Pause::Chapter => 1500,
    };
    ((ms - SLACK_MS) * RATE / 1000) as usize / FRAME
}

pub struct Studio {
    script: Script,
    shelf: Shelf,
    eyes: Box<dyn Eyes>,
    reader: Reader,
}

/// Ai đọc: miệng nào, giọng nào.
pub struct Reader {
    pub mouth: Box<dyn Mouth>,
    pub voice: Voice,
    /// Có model căn chữ thì câu cũ thiếu mốc từ sẽ được căn thêm.
    pub aligns: bool,
}

impl Studio {
    /// `progress`: số trang đã xem trên tổng số. Lần đầu mở một cuốn sách mất vài giây, từ lần sau thì có ngay.
    pub fn open(
        pages: &[PageText],
        outline: &[OutlineItem],
        mut shelf: Shelf,
        mut eyes: Box<dyn Eyes>,
        reader: Reader,
        mut progress: impl FnMut(u32, u32),
    ) -> Result<Self> {
        let total = pages.len() as u32;
        let mut looks: HashMap<u32, Look> = shelf.looks()?.into_iter().collect();
        let mut at = 0;
        while at < total {
            let end = (at + LOOK_BATCH).min(total);
            if !(at..end).all(|p| looks.contains_key(&p)) {
                let got = eyes.look(at..end)?;
                ensure!(got.len() == (end - at) as usize, "thiếu kiểu chữ của trang");
                shelf.put_looks(at, &got)?;
                looks.extend((at..).zip(got));
            }
            at = end;
            progress(at, total);
        }
        let pages = (0..)
            .zip(pages)
            .map(|(i, p)| {
                let look = &looks[&i];
                // Trang quét có chữ từ OCR, không phải từ file: khi đó cỡ chữ suy ra từ chiều cao dòng
                let styles = if look.text == text_hash(&p.text) {
                    look.styles.as_slice()
                } else {
                    &[]
                };
                Page::new(i, &p.text, &p.geom, styles, look.height)
            })
            .collect();
        let mut script = Script::new(pages, outline, Choice::default());
        for (page, layout) in shelf.layouts()? {
            script.set_layout(page, layout);
        }
        Ok(Self {
            script,
            shelf,
            eyes,
            reader,
        })
    }

    pub fn page_count(&self) -> u32 {
        self.script.page_count()
    }

    pub fn chapters(&self) -> &[Chapter] {
        self.script.chapters()
    }

    pub fn skipped(&self, page: u32) -> Vec<Span> {
        self.script.skipped(page)
    }

    pub fn has_layout(&self, page: u32) -> bool {
        self.script.has_layout(page)
    }

    pub fn ensure_layout(&mut self, page: u32) -> Result<()> {
        if !self.script.has_layout(page) {
            let layout = self.eyes.layout(page)?;
            self.shelf.put_layout(page, &layout)?;
            self.script.set_layout(page, layout);
        }
        Ok(())
    }

    /// Nhìn bố cục của mọi trang trong dãy rồi tách câu. Câu vắt qua mép dãy vẫn trọn vẹn.
    pub fn sentences(
        &mut self,
        pages: Range<u32>,
        mut progress: impl FnMut(&mut Self, u32) -> Result<()>,
    ) -> Result<Vec<Sentence>> {
        let first = pages.start.saturating_sub(1);
        let mut last = pages.end.min(self.page_count());
        for page in first..last {
            self.ensure_layout(page)?;
            progress(self, page)?;
        }
        loop {
            let got = self.script.read(pages.start);
            // Đoạn cuối dãy còn chờ trang sau
            let whole = got
                .sentences
                .last()
                .is_some_and(|s| s.last_page() >= pages.end);
            if whole || last >= self.page_count() {
                let mut all = got.sentences;
                all.retain(|s| pages.contains(&s.start().0));
                return Ok(all);
            }
            self.ensure_layout(last)?;
            last += 1;
        }
    }

    pub fn read(&self, from: u32) -> Passage {
        self.script.read(from)
    }

    pub fn key(&self, sentence: &Sentence) -> Key {
        let mut hash = blake3::Hasher::new();
        for part in [RECIPE, &self.reader.voice.codes, &self.reader.voice.speaker] {
            hash.update(part.as_bytes()).update(b"\0");
        }
        for w in &sentence.words {
            hash.update(w.text.as_bytes()).update(b"\n");
        }
        *hash.finalize().as_bytes()
    }

    /// Câu đã có đủ thứ cần cho việc nghe chưa, và dài mấy khung.
    pub fn ready(&self, key: &Key) -> Result<Option<usize>> {
        let has = self.shelf.has(key)?;
        Ok(has.and_then(|(frames, marks)| (marks || !self.reader.aligns).then_some(frames)))
    }

    pub fn speech(&mut self, sentence: &Sentence) -> Result<Arc<Speech>> {
        let key = self.key(sentence);
        let words: Vec<&str> = sentence.words.iter().map(|w| w.text.as_str()).collect();
        if let Some(mut speech) = self.shelf.speech(&key)? {
            if speech.marks.is_none() && self.reader.aligns {
                let marks = self.reader.mouth.align(&words, &speech.frames)?;
                self.shelf.put_marks(&key, &marks)?;
                speech.marks = Some(marks);
            }
            return Ok(Arc::new(speech));
        }
        let (frames, marks) = self.reader.mouth.speak(&words, &self.reader.voice)?;
        let speech = Speech { frames, marks };
        self.shelf.put_speech(&key, &speech)?;
        Ok(Arc::new(speech))
    }

    pub fn set_voice(&mut self, voice: Voice) {
        self.reader.voice = voice;
    }

    pub(crate) fn shelf(&self) -> &Shelf {
        &self.shelf
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::script::Layout;
    use crate::voice::Mark;
    use crate::voice::aac::{Frames, silence};
    use anyhow::bail;
    use std::sync::Mutex;

    /// Ghi lại mọi việc đã nhờ làm.
    #[derive(Clone, Default)]
    pub struct Fake {
        pub log: Arc<Mutex<Vec<String>>>,
        /// Câu chứa chữ này thì hỏng.
        pub breaks: Option<&'static str>,
        pub marks: bool,
    }

    impl Fake {
        fn note(&self, what: String) {
            self.log.lock().unwrap().push(what);
        }

        pub fn take(&self) -> Vec<String> {
            std::mem::take(&mut self.log.lock().unwrap())
        }
    }

    impl Eyes for Fake {
        fn look(&mut self, pages: Range<u32>) -> Result<Vec<Look>> {
            self.note(format!("look {pages:?}"));
            Ok(pages
                .map(|_| Look {
                    text: String::new(),
                    styles: Vec::new(),
                    height: 1000.0,
                })
                .collect())
        }

        fn layout(&mut self, page: u32) -> Result<Layout> {
            self.note(format!("layout {page}"));
            Ok(Layout(vec![crate::script::Found {
                label: crate::script::Label::Text,
                score: 0.9,
                rect: [0.0, 0.0, 1.0, 1.0],
                before: Vec::new(),
            }]))
        }
    }

    impl Mouth for Fake {
        fn speak(&mut self, words: &[&str], _: &Voice) -> Result<(Frames, Option<Vec<Mark>>)> {
            let text = words.join(" ");
            self.note(format!("speak {text}"));
            if self.breaks.is_some_and(|b| text.contains(b)) {
                bail!("câu hỏng");
            }
            Ok((silence(words.len() * 5)?, self.marks.then(Vec::new)))
        }

        fn align(&mut self, words: &[&str], _: &Frames) -> Result<Vec<Mark>> {
            self.note(format!("align {}", words.join(" ")));
            Ok(Vec::new())
        }
    }

    /// Mỗi phần tử là các dòng của một trang; dòng rỗng để cách đoạn.
    pub fn pages(lines: &[&[&str]]) -> Vec<PageText> {
        lines
            .iter()
            .map(|lines| {
                let mut p = PageText::default();
                for (row, line) in lines.iter().enumerate() {
                    if line.is_empty() {
                        continue;
                    }
                    let y = 4000 + row as u16 * 1500;
                    for (i, c) in line.chars().chain(['\n']).enumerate() {
                        let x = 6000 + i as u16 * 600;
                        p.text.push(c);
                        p.geom.push([x, y, x + 600, y + 900]);
                    }
                }
                p
            })
            .collect()
    }

    pub fn reader(mouth: impl Mouth + 'static, aligns: bool) -> Reader {
        let voice = Voice {
            codes: "1".into(),
            speaker: "2".into(),
        };
        Reader {
            mouth: Box::new(mouth),
            voice,
            aligns,
        }
    }

    pub fn studio(dir: &std::path::Path, book: &[PageText], fake: &Fake) -> Studio {
        Studio::open(
            book,
            &[],
            Shelf::open(&dir.join("a.db")).unwrap(),
            Box::new(fake.clone()),
            reader(fake.clone(), fake.marks),
            |_, _| {},
        )
        .unwrap()
    }

    fn texts(all: &[Sentence]) -> Vec<String> {
        all.iter().map(Sentence::text).collect()
    }

    #[test]
    fn nothing_is_done_twice_even_after_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let book = pages(&[
            &["Câu thứ nhất ở đây.", "", "", "Đoạn này còn chạy"],
            &["sang trang hai.", "", "", "Câu cuối cùng."],
        ]);
        let fake = Fake::default();
        let mut s = studio(dir.path(), &book, &fake);
        let all = s.sentences(0..2, |_, _| Ok(())).unwrap();
        assert_eq!(
            texts(&all),
            [
                "Câu thứ nhất ở đây.",
                "Đoạn này còn chạy sang trang hai.",
                "Câu cuối cùng."
            ]
        );
        assert_eq!(s.ready(&s.key(&all[0])).unwrap(), None);
        let made = s.speech(&all[0]).unwrap();
        assert_eq!(s.ready(&s.key(&all[0])).unwrap(), Some(25));
        assert_eq!(
            fake.take(),
            [
                "look 0..2",
                "layout 0",
                "layout 1",
                "speak Câu thứ nhất ở đây."
            ]
        );
        drop(s);

        // Lần sau có thêm model căn chữ: tiếng giữ nguyên, chỉ căn thêm
        let fake = Fake {
            marks: true,
            ..Fake::default()
        };
        let mut s = studio(dir.path(), &book, &fake);
        assert_eq!(s.sentences(0..2, |_, _| Ok(())).unwrap(), all);
        assert_eq!(s.ready(&s.key(&all[0])).unwrap(), None);
        assert_eq!(s.speech(&all[0]).unwrap().frames, made.frames);
        assert_eq!(s.speech(&all[0]).unwrap().marks, Some(Vec::new()));
        assert_eq!(fake.take(), ["align Câu thứ nhất ở đây."]);

        s.set_voice(Voice {
            codes: "khác".into(),
            speaker: "2".into(),
        });
        assert_eq!(s.ready(&s.key(&all[0])).unwrap(), None);
    }

    #[test]
    fn a_range_ends_with_whole_sentences_and_does_not_repeat_the_page_before() {
        let dir = tempfile::tempdir().unwrap();
        let book = pages(&[
            &["Câu mở đầu.", "", "", "Câu này bắt đầu"],
            &["từ trang trước.", "", "", "Câu này kết thúc"],
            &["ở trang sau.", "", "", "Câu của trang ba."],
        ]);
        let mut s = studio(dir.path(), &book, &Fake::default());
        let all = s.sentences(1..2, |_, _| Ok(())).unwrap();
        assert_eq!(texts(&all), ["Câu này kết thúc ở trang sau."]);
    }
}
