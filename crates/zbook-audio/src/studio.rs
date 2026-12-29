//! Từ chữ trong kho tới tiếng từng câu: nhìn bố cục trang nào thì mới tách câu trang đó, câu nào có rồi thì không
//! làm lại. Không có luồng nào ở đây; bên gọi quyết định làm gì trước.

use crate::script::{Chapter, Choice, Layout, Page, Passage, Pause, Script, Sentence, Span};
use crate::shelf::{Key, Shelf};
use crate::voice::aac::{FRAME, RATE};
use crate::voice::{Cast, Speech, Voice, sounds_english};
use crate::worker::{Eyes, Fault, Look, Mouth, text_hash};
use anyhow::{Result, ensure};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use zbook_core::text::quality::{Lang, guess_lang};
use zbook_pdf::{CharBox, OutlineItem};

/// Đổi cách đọc hay cách nén thì tăng số này: câu cũ sẽ được làm lại.
const RECIPE: &str = "vieneu-v3-turbo-q8 2";
const ENGLISH_RECIPE: &str = "phonon-31m-en-q8 1";
/// Xem chừng này trang, rải đều, là biết sách viết bằng tiếng gì.
const TASTE: usize = 40;
/// Mỗi lần hỏi kiểu chữ của chừng này trang.
const LOOK_BATCH: u32 = 64;
/// Point, cho trang không mở được để đo.
const A4_HEIGHT: f32 = 842.0;
/// Chừng này trang liền nhau không nhìn được bố cục thì dừng.
const MAX_BLIND: u32 = 3;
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
    /// Cả cuốn là tiếng Anh.
    english_book: bool,
    /// Số trang liền nhau không nhìn được bố cục.
    blind: u32,
}

/// Tiến trình con trả lời được, chỉ là việc này không làm được. Khác với khi nó sập hay không mở được.
fn refused(e: &anyhow::Error) -> bool {
    matches!(e.downcast_ref(), Some(Fault::Refused(_)))
}

/// Ai đọc: miệng nào, những giọng nào.
pub struct Reader {
    pub mouth: Box<dyn Mouth>,
    pub cast: Cast,
    /// Có gói tiếng Anh thì câu tiếng Anh giao cho giọng riêng.
    pub english: bool,
    /// Có model căn chữ thì câu cũ thiếu mốc từ sẽ được căn thêm.
    pub aligns: bool,
}

fn is_english(pages: &[PageText]) -> bool {
    // Trang quét còn chờ nhận dạng thì chưa có chữ
    let texts = pages.iter().map(|p| p.text.as_str());
    let texts: Vec<&str> = texts.filter(|t| !t.trim().is_empty()).collect();
    let taste = texts.iter().step_by(texts.len().div_ceil(TASTE).max(1));
    guess_lang(&taste.copied().collect::<Vec<_>>().join("\n")) == Some(Lang::En)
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
        let english_book = is_english(pages);
        let mut looks: HashMap<u32, Look> = shelf.looks()?.into_iter().collect();
        let mut at = 0;
        while at < total {
            let end = (at + LOOK_BATCH).min(total);
            if !(at..end).all(|p| looks.contains_key(&p)) {
                let got = look(&mut *eyes, at..end)?;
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
            english_book,
            blind: 0,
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
        if self.script.has_layout(page) {
            return Ok(());
        }
        match self.eyes.layout(page) {
            Ok(layout) => {
                self.shelf.put_layout(page, &layout)?;
                self.script.set_layout(page, layout);
                self.blind = 0;
            }
            // Một trang hỏng thì đọc theo chữ của nó, không lưu để lần mở sau thử lại. Hỏng liền mấy trang thì
            // lỗi là của máy chứ không của trang
            Err(e) => {
                self.blind += 1;
                if self.blind >= MAX_BLIND {
                    return Err(e.context("không nhìn được bố cục trang"));
                }
                eprintln!("nghe sách: không nhìn được trang {}: {e:#}", page + 1);
                self.script.set_layout(page, Layout::default());
            }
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

    /// Ai đọc câu này.
    fn voice_of(&self, words: &[&str]) -> &Voice {
        if self.reader.english && sounds_english(words, self.english_book) {
            &self.reader.cast.english
        } else {
            &self.reader.cast.main
        }
    }

    pub fn key(&self, sentence: &Sentence) -> Key {
        let mut hash = blake3::Hasher::new();
        let parts = match self.voice_of(&texts(sentence)) {
            Voice::Viet { codes, speaker } => [RECIPE, codes, speaker],
            Voice::English { file } => [ENGLISH_RECIPE, file, ""],
        };
        for part in parts {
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

    pub fn has_sound(&self, key: &Key) -> Result<bool> {
        Ok(self.shelf.has(key)?.is_some())
    }

    /// Tạo tiếng của câu nếu chưa có, không cần mốc từng từ. Trả về số khung.
    pub fn sound(&mut self, sentence: &Sentence) -> Result<usize> {
        let key = self.key(sentence);
        if let Some((frames, _)) = self.shelf.has(&key)? {
            return Ok(frames);
        }
        Ok(self.make(&key, &texts(sentence))?.frames.len())
    }

    fn make(&mut self, key: &Key, words: &[&str]) -> Result<Speech> {
        let voice = self.voice_of(words).clone();
        let speech = Speech {
            frames: self.reader.mouth.speak(words, &voice)?,
            marks: None,
        };
        self.shelf.put_speech(key, &speech)?;
        Ok(speech)
    }

    /// Tiếng của câu, kèm mốc từng từ khi có model căn chữ.
    pub fn speech(&mut self, sentence: &Sentence) -> Result<Arc<Speech>> {
        let key = self.key(sentence);
        let words = texts(sentence);
        let mut speech = match self.shelf.speech(&key)? {
            Some(speech) => speech,
            None => self.make(&key, &words)?,
        };
        if speech.marks.is_none() && self.reader.aligns {
            // Căn không được thì vẫn còn tiếng: câu này chỉ tô cả câu
            let voice = self.voice_of(&words).clone();
            speech.marks = match self.reader.mouth.align(&words, &voice, &speech.frames) {
                Ok(marks) => marks,
                Err(e) => {
                    eprintln!("nghe sách: không căn được chữ: {e:#}");
                    refused(&e).then(Vec::new)
                }
            };
            match &speech.marks {
                Some(marks) => self.shelf.put_marks(&key, marks)?,
                // Lỗi của bộ căn chữ chứ không của câu: thôi căn, và không ghi gì để lần mở sau căn lại
                None => self.reader.aligns = false,
            }
        }
        Ok(Arc::new(speech))
    }

    pub fn cast(&self) -> &Cast {
        &self.reader.cast
    }

    pub fn set_cast(&mut self, cast: Cast) {
        self.reader.cast = cast;
    }

    pub(crate) fn shelf(&self) -> &Shelf {
        &self.shelf
    }
}

fn texts(sentence: &Sentence) -> Vec<&str> {
    sentence.words.iter().map(|w| w.text.as_str()).collect()
}

/// Có trang làm tiến trình đọc PDF sập thì hỏi lại từng trang, và chỉ bỏ kiểu chữ của những trang đó.
fn look(eyes: &mut dyn Eyes, pages: Range<u32>) -> Result<Vec<Look>> {
    let count = pages.len();
    let got = match eyes.look(pages.clone()) {
        Err(e) if count > 1 && !refused(&e) => {
            eprintln!("nghe sách: xem lại từng trang vì {e:#}");
            let mut run = 0;
            let mut one = |page| match eyes.look(page..page + 1) {
                Err(e) => {
                    run += 1;
                    let plain = Look {
                        text: String::new(),
                        styles: Vec::new(),
                        height: A4_HEIGHT,
                    };
                    if run >= MAX_BLIND {
                        Err(e)
                    } else {
                        Ok(vec![plain])
                    }
                }
                got => {
                    run = 0;
                    got
                }
            };
            let each: Vec<_> = pages.map(&mut one).collect::<Result<_>>()?;
            each.concat()
        }
        got => got?,
    };
    ensure!(got.len() == count, "thiếu kiểu chữ của trang");
    Ok(got)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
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
        fn speak(&mut self, words: &[&str], voice: &Voice) -> Result<Frames> {
            let text = words.join(" ");
            let who = match voice {
                Voice::Viet { .. } => "speak",
                Voice::English { .. } => "english",
            };
            self.note(format!("{who} {text}"));
            if self.breaks.is_some_and(|b| text.contains(b)) {
                bail!("câu hỏng");
            }
            silence(words.len() * 5)
        }

        fn align(&mut self, words: &[&str], _: &Voice, _: &Frames) -> Result<Option<Vec<Mark>>> {
            self.note(format!("align {}", words.join(" ")));
            Ok(Some(Vec::new()))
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
        Reader {
            mouth: Box::new(mouth),
            cast: cast("1", "en"),
            english: false,
            aligns,
        }
    }

    pub fn cast(codes: &str, english: &str) -> Cast {
        Cast {
            main: Voice::Viet {
                codes: codes.into(),
                speaker: "2".into(),
            },
            english: Voice::English {
                file: english.into(),
            },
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

        s.set_cast(cast("khác", "en"));
        assert_eq!(s.ready(&s.key(&all[0])).unwrap(), None);
    }

    #[test]
    fn pages_still_waiting_for_ocr_do_not_hide_an_english_book() {
        let mut book = vec![PageText::default(); 400];
        assert!(!is_english(&book));
        book[1].text = "The effect depends on the feedback that the learner can get.".into();
        assert!(is_english(&book));
        book[2].text = "Người học nhớ lâu hơn khi được hỏi lại về những gì vừa đọc. ".repeat(3);
        assert!(!is_english(&book));
    }

    #[test]
    fn english_sentences_get_their_own_voice_once_it_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let book = pages(&[&[
            "Tác giả mở đầu chương này bằng một câu hỏi về trí nhớ của con người.",
            "",
            "",
            "The memory of what we read is not a copy of the page.",
            "",
            "",
            "Ông gọi đó là the testing effect của việc học.",
        ]]);
        let mut fake = Fake::default();
        let mut read = |english: bool| {
            let mut s = studio(dir.path(), &book, &fake);
            s.reader.english = english;
            let all = s.sentences(0..1, |_, _| Ok(())).unwrap();
            all.iter().for_each(|one| drop(s.speech(one).unwrap()));
            let said = fake.take().into_iter();
            let said: Vec<_> = said.filter(|l| !l.starts_with("l")).collect();
            fake = Fake::default();
            said
        };
        let first = read(false);
        assert_eq!(first.len(), 3);
        assert!(first.iter().all(|l| l.starts_with("speak ")), "{first:?}");
        // Tải thêm gói tiếng Anh thì chỉ câu tiếng Anh phải làm lại
        let line = "english The memory of what we read is not a copy of the page.";
        assert_eq!(read(true), [line]);
        assert_eq!(read(true), [""; 0]);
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

    /// Căn chữ, nhìn trang hay đọc trang đều có lúc hỏng.
    struct Clumsy {
        fake: Fake,
        /// Trang làm tiến trình đọc PDF sập.
        kills: Vec<u32>,
        /// Những trang không nhìn được bố cục.
        dark: Range<u32>,
        /// Căn chữ thì tiến trình con sập, không phải chỉ từ chối.
        dies: bool,
    }

    impl Eyes for Clumsy {
        fn look(&mut self, pages: Range<u32>) -> Result<Vec<Look>> {
            if self.kills.iter().any(|p| pages.contains(p)) {
                return Err(Fault::Gone("sập".into()).into());
            }
            self.fake.look(pages)
        }

        fn layout(&mut self, page: u32) -> Result<Layout> {
            ensure!(!self.dark.contains(&page), "trang to quá");
            self.fake.layout(page)
        }
    }

    impl Mouth for Clumsy {
        fn speak(&mut self, words: &[&str], v: &Voice) -> Result<Frames> {
            self.fake.speak(words, v)
        }

        fn align(&mut self, _: &[&str], _: &Voice, _: &Frames) -> Result<Option<Vec<Mark>>> {
            let fault = if self.dies {
                Fault::Gone
            } else {
                Fault::Refused
            };
            Err(fault("căn ra 3 từ, cần 4".into()).into())
        }
    }

    fn clumsy(
        dir: &std::path::Path,
        kills: &[u32],
        dark: Range<u32>,
        dies: Option<bool>,
    ) -> Studio {
        let hand = || Clumsy {
            fake: Fake::default(),
            kills: kills.to_vec(),
            dark: dark.clone(),
            dies: dies == Some(true),
        };
        Studio::open(
            &pages(&[
                &["Hoa nở đầu mùa."],
                &["Chim hót trên cây."],
                &["Sông chảy ra biển."],
                &["Mây trôi về núi."],
                &["Trăng lên muộn."],
                &["Mưa rơi cả đêm."],
            ]),
            &[],
            Shelf::open(&dir.join("a.db")).unwrap(),
            Box::new(hand()),
            reader(hand(), dies.is_some()),
            |_, _| {},
        )
        .unwrap()
    }

    #[test]
    fn old_sound_that_cannot_be_aligned_is_still_heard() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = clumsy(dir.path(), &[], 0..0, None);
        let all = s.sentences(0..1, |_, _| Ok(())).unwrap();
        s.speech(&all[0]).unwrap();
        drop(s);
        // Bộ căn chữ sập thì lần mở sau còn thử lại, từ chối thì thôi hẳn câu đó
        let mut s = clumsy(dir.path(), &[], 0..0, Some(true));
        assert_eq!(s.speech(&all[0]).unwrap().marks, None);
        assert!(s.ready(&s.key(&all[0])).unwrap().is_some());
        drop(s);
        let mut s = clumsy(dir.path(), &[], 0..0, Some(false));
        assert!(s.ready(&s.key(&all[0])).unwrap().is_none());
        assert_eq!(s.speech(&all[0]).unwrap().marks, Some(Vec::new()));
        assert!(s.ready(&s.key(&all[0])).unwrap().is_some());
    }

    #[test]
    fn a_page_that_cannot_be_seen_is_read_without_its_layout() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = clumsy(dir.path(), &[1, 4], 2..4, None);
        assert_eq!(s.sentences(0..6, |_, _| Ok(())).unwrap().len(), 6);
        drop(s);
        // Lần mở sau thử nhìn lại
        let s = clumsy(dir.path(), &[], 0..0, None);
        assert!(s.has_layout(1) && !s.has_layout(2));
        // Không nhìn được trang nào thì là lỗi, không phải sách không có bố cục
        let dir = tempfile::tempdir().unwrap();
        let mut s = clumsy(dir.path(), &[], 0..6, None);
        assert!(s.sentences(0..6, |_, _| Ok(())).is_err());
    }
}
