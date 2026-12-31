use super::*;
use crate::export::Target;
use crate::script::Layout;
use crate::studio::PageText;
use crate::studio::tests::{Fake, cast, pages, reader, studio};
use crate::voice::Voice;
use crate::voice::aac::{FRAME, Frames, RATE};
use crate::worker::{Eyes, Look, Mouth};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};

/// Loa giả: mỗi mili giây thật là `fast` mili giây tiếng.
#[derive(Default)]
struct Tape {
    queue: VecDeque<(usize, f64)>,
    at: f64,
    last: Option<Instant>,
    playing: bool,
    ended: bool,
    fast: f64,
    place: Option<Place>,
    heard: Arc<Mutex<Vec<usize>>>,
}

impl Output for Tape {
    fn push(&mut self, index: usize, speech: Arc<Speech>, gap: usize) {
        let ms = ((speech.frames.len() + gap) * FRAME) as f64 * 1000.0 / f64::from(RATE);
        self.queue.push_back((index, ms));
        self.ended = false;
    }
    fn finish(&mut self) {
        self.ended = true;
    }
    fn clear(&mut self) {
        self.queue.clear();
        (self.at, self.place, self.ended) = (0.0, None, false);
    }
    fn set_rate(&mut self, _: f64) {}
    fn play(&mut self, on: bool) {
        self.playing = on;
    }
    fn state(&mut self) -> State {
        let now = Instant::now();
        let gone = self
            .last
            .replace(now)
            .map_or(0.0, |l| (now - l).as_secs_f64());
        if self.playing {
            self.at += gone * 1000.0 * self.fast;
        }
        while let Some(&(index, ms)) = self.queue.front() {
            let mut heard = self.heard.lock().unwrap();
            if self.playing && heard.last() != Some(&index) {
                heard.push(index);
            }
            if self.at < ms {
                self.place = Some(Place {
                    index,
                    ms: self.at as u32,
                });
                break;
            }
            self.at -= ms;
            self.queue.pop_front();
        }
        let empty = self.queue.is_empty();
        if empty {
            self.at = 0.0;
        }
        State {
            place: self.place,
            left: self.queue.iter().map(|q| q.1 / 1000.0).sum(),
            playing: self.playing,
            starved: self.playing && empty && !self.ended,
            done: empty && self.ended,
        }
    }
    fn take_fault(&mut self) -> Option<String> {
        None
    }
}

struct Rig {
    _dir: tempfile::TempDir,
    narrator: Narrator,
    heard: Arc<Mutex<Vec<usize>>>,
    fake: Fake,
}

fn rig(book: Vec<PageText>, fake: Fake, fast: f64) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let tape = Tape {
        fast,
        heard: heard.clone(),
        ..Tape::default()
    };
    let (root, eyes) = (dir.path().to_owned(), fake.clone());
    let narrator = Narrator::start(
        move |_| Ok(studio(&root, &book, &eyes)),
        Box::new(tape),
        1.0,
    )
    .unwrap();
    Rig {
        _dir: dir,
        narrator,
        heard,
        fake,
    }
}

impl Rig {
    #[track_caller]
    fn until(&self, what: impl Fn(&View) -> bool) -> View {
        let began = Instant::now();
        loop {
            let v = self.narrator.view();
            if what(&v) {
                return v;
            }
            assert!(
                began.elapsed() < Duration::from_secs(20),
                "kẹt ở {:?}",
                v.phase
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn book() -> Vec<PageText> {
    pages(&[
        &["Câu một rất ngắn.", "", "", "Câu hai cũng ngắn."],
        &["Câu ba ở trang hai.", "", "", "Câu bốn ở trang hai."],
        &["Câu năm ở trang ba.", "", "", "Câu sáu là câu cuối."],
    ])
}

fn text(v: &View) -> String {
    v.sentence.as_ref().map(|s| s.text()).unwrap_or_default()
}

#[test]
fn a_book_is_heard_in_order_to_its_end() {
    let r = rig(book(), Fake::default(), 40.0);
    r.until(|v| v.phase == Phase::Idle);
    r.narrator.send(Command::Listen { page: 0, char: 0 });
    let v = r.until(|v| v.phase == Phase::Finished);
    assert_eq!(*r.heard.lock().unwrap(), [0, 1, 2, 3, 4, 5]);
    assert_eq!(*v.heard, [0, 1, 2]);
    // Bấm phát lần nữa thì nghe lại, không tạo lại
    r.fake.take();
    r.narrator.send(Command::Play);
    r.until(|v| v.phase == Phase::Playing);
    r.until(|v| v.phase == Phase::Finished);
    assert!(r.fake.take().is_empty());
}

#[test]
fn listening_starts_at_the_sentence_that_was_clicked_and_jumps_at_once() {
    let r = rig(book(), Fake::default(), 0.01);
    // Ký tự 25 của trang 1 nằm giữa câu bốn
    r.narrator.send(Command::Listen { page: 1, char: 25 });
    let v = r.until(|v| v.phase == Phase::Playing);
    assert_eq!(text(&v), "Câu bốn ở trang hai.");
    r.narrator.send(Command::Skip(1));
    r.until(|v| text(v) == "Câu năm ở trang ba." && v.phase == Phase::Playing);
    r.narrator.send(Command::Pause);
    r.until(|v| v.phase == Phase::Paused);
    // Lùi ra trước chỗ đã có: dãy mới
    r.narrator.send(Command::Listen { page: 0, char: 3 });
    r.until(|v| text(v) == "Câu một rất ngắn." && v.phase == Phase::Playing);
    assert_eq!(r.narrator.view().skipped.len(), 3);
    // Mới nghe vài câu dở thì chưa trang nào là đã nghe
    assert!(r.narrator.view().heard.is_empty());
}

/// Miệng chậm: mỗi câu mất chừng này.
struct Slow(Fake, Duration);

impl Mouth for Slow {
    fn speak(&mut self, words: &[&str], voice: &Voice) -> Result<Frames> {
        std::thread::sleep(self.1);
        self.0.speak(words, voice)
    }
    fn align(&mut self, _: &[&str], _: &Voice, _: &Frames) -> Result<Option<Vec<Mark>>> {
        Ok(Some(Vec::new()))
    }
}

#[test]
fn a_slow_machine_says_how_long_and_can_be_overruled() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.db");
    let narrator = Narrator::start(
        move |progress| {
            progress(1, 3);
            // Câu dài khoảng nửa giây tiếng, làm mất 0,7 giây
            Studio::open(
                &book(),
                &[],
                Shelf::open(&path)?,
                Box::new(Fake::default()),
                reader(Slow(Fake::default(), Duration::from_millis(700)), false),
                |_, _| {},
            )
        },
        Box::new(Tape {
            fast: 0.01,
            ..Tape::default()
        }),
        1.0,
    )
    .unwrap();
    narrator.send(Command::Listen { page: 0, char: 0 });
    let r = Rig {
        _dir: dir,
        narrator,
        heard: Arc::default(),
        fake: Fake::default(),
    };
    let v = r.until(|v| matches!(v.phase, Phase::Preparing { seconds: Some(s) } if s > 0.5));
    assert!(v.speed.unwrap() < 1.0, "{:?}", v.speed);
    assert!(v.hungry);
    r.narrator.send(Command::PlayAnyway);
    r.until(|v| v.phase == Phase::Playing);
}

#[test]
fn exporting_and_listening_share_the_machine() {
    let r = rig(book(), Fake::default(), 20.0);
    let path = r._dir.path().join("ra.m4b");
    r.narrator.send(Command::Export(Arc::new(Job {
        pages: 0..3,
        chapter: None,
        title: "Sách".into(),
        author: None,
        cover: None,
        target: Target::Book(path.clone()),
    })));
    r.narrator.send(Command::Listen { page: 0, char: 0 });
    let v = r.until(|v| matches!(v.export, Some(Exporting::Done(_))));
    let Some(Exporting::Done(report)) = v.export else {
        unreachable!()
    };
    assert!(path.exists() && report.broken.is_empty());
    r.until(|v| v.phase == Phase::Finished);
    let made = r.fake.take();
    let spoken = made.iter().filter(|l| l.starts_with("speak")).count();
    assert_eq!(spoken, 6, "không câu nào bị làm hai lần: {made:?}");
}

#[test]
fn a_broken_sentence_is_passed_over_and_a_dead_voice_is_reported() {
    let one = Fake {
        breaks: Some("ba"),
        ..Fake::default()
    };
    let r = rig(book(), one, 40.0);
    r.narrator.send(Command::Listen { page: 0, char: 0 });
    r.until(|v| v.phase == Phase::Finished);
    assert!(r.heard.lock().unwrap().ends_with(&[4, 5]));

    let all = Fake {
        breaks: Some("Câu"),
        ..Fake::default()
    };
    let r = rig(book(), all, 40.0);
    r.narrator.send(Command::Listen { page: 0, char: 0 });
    r.until(|v| matches!(&v.phase, Phase::Fault(why) if why.contains("giọng đọc")));
    // Bấm phát là thử lại, không nằm im
    r.fake.take();
    r.narrator.send(Command::Play);
    r.until(|_| !r.fake.log.lock().unwrap().is_empty());
}

#[test]
fn the_word_follows_the_marks() {
    let mark = |first, last, start_ms, end_ms| Mark {
        first,
        last,
        start_ms,
        end_ms,
    };
    let marks = [
        mark(0, 0, 40, 200),
        mark(1, 3, 200, 900),
        mark(5, 5, 1500, 1700),
    ];
    assert_eq!(at(&marks, 0), None);
    assert_eq!(at(&marks, 40), Some(0..=0));
    assert_eq!(at(&marks, 500), Some(1..=3));
    assert_eq!(at(&marks, 1100), Some(1..=3));
    assert_eq!(at(&marks, 1200), None);
    assert_eq!(at(&marks, 1600), Some(5..=5));
    assert_eq!(at(&[], 5), None);
}

#[test]
fn the_tail_of_a_sentence_does_not_count_as_its_first_page() {
    let book = pages(&[
        &["Câu một rất ngắn.", "", "", "Câu hai vắt sang"],
        &["trang sau mới hết.", "", "", "Câu ba là câu cuối."],
    ]);
    let r = rig(book, Fake::default(), 40.0);
    r.narrator.send(Command::Listen { page: 1, char: 0 });
    let v = r.until(|v| v.phase == Phase::Finished);
    assert_eq!(r.heard.lock().unwrap().len(), 2);
    assert_eq!(*v.heard, [1]);
}

fn slow(voice: u64) -> Rig {
    slow_book(voice, book(), false)
}

fn slow_book(voice: u64, book: Vec<PageText>, english: bool) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.db");
    let fake = Fake::default();
    let eyes = fake.clone();
    let open = move |_: &mut dyn FnMut(u32, u32)| {
        let mouth = Slow(eyes.clone(), Duration::from_millis(voice));
        let mut reader = reader(mouth, false);
        reader.english = english;
        Studio::open(
            &book,
            &[],
            Shelf::open(&path)?,
            Box::new(eyes),
            reader,
            |_, _| {},
        )
    };
    let tape = Tape {
        fast: 1.0,
        ..Tape::default()
    };
    Rig {
        narrator: Narrator::start(open, Box::new(tape), 1.0).unwrap(),
        _dir: dir,
        heard: Arc::default(),
        fake,
    }
}

impl Rig {
    fn export(&self, name: &str) {
        self.narrator.send(Command::Export(Arc::new(Job {
            pages: 0..3,
            chapter: None,
            title: "Sách".into(),
            author: None,
            cover: None,
            target: Target::Book(self._dir.path().join(name)),
        })));
    }

    fn exported(&self) -> bool {
        let v = self.until(|v| !matches!(v.export, Some(Exporting::Working(_))));
        matches!(v.export, Some(Exporting::Done(_)))
    }
}

#[test]
fn a_new_voice_does_not_spoil_the_file_being_exported() {
    let r = slow(60);
    r.export("a.m4b");
    r.until(|v| matches!(v.export, Some(Exporting::Working(Step::Sentences(2.., ..)))));
    r.narrator.send(Command::Voice(cast("khác", "en")));
    assert!(r.exported());
    let said = r.fake.take();
    let said = said.iter().filter(|l| l.starts_with("speak")).count();
    assert_eq!(said, 6);

    let r = slow_book(
        60,
        pages(&[
            &[
                "This is the first of the lines.",
                "",
                "",
                "That was not the last of them.",
            ],
            &[
                "The second page has more of it.",
                "",
                "",
                "And there would be one more page.",
            ],
            &[
                "They can stop at any of these.",
                "",
                "",
                "This one should be the last.",
            ],
        ]),
        true,
    );
    r.export("a.m4b");
    r.until(|v| matches!(v.export, Some(Exporting::Working(Step::Sentences(1.., ..)))));
    r.narrator.send(Command::Voice(cast("1", "khác")));
    assert!(r.exported());
    let said = r.fake.take();
    let said = said.iter().filter(|l| l.starts_with("english")).count();
    assert_eq!(said, 6);
}

#[test]
fn stopping_and_exporting_again_follows_the_new_job() {
    let r = slow(60);
    r.export("a.m4b");
    r.until(|v| matches!(v.export, Some(Exporting::Working(Step::Sentences(1.., ..)))));
    r.narrator.send(Command::StopExport);
    r.export("b.m4b");
    assert!(r.exported());
    let has = |name| r._dir.path().join(name).exists();
    assert!(has("b.m4b") && !has("a.m4b"));
}

#[test]
fn an_export_waits_while_the_ai_answers() {
    let r = slow(1);
    r.narrator.send(Command::Yield(true));
    r.export("a.m4b");
    std::thread::sleep(Duration::from_millis(600));
    assert!(matches!(
        r.narrator.view().export,
        Some(Exporting::Working(_))
    ));
    r.narrator.send(Command::Yield(false));
    assert!(r.exported());
}

#[test]
fn the_same_place_can_be_tried_again_after_a_fault() {
    let fake = Fake {
        breaks: Some("Câu"),
        ..Fake::default()
    };
    let r = rig(book(), fake, 40.0);
    for _ in 0..2 {
        r.narrator.send(Command::Listen { page: 0, char: 0 });
        r.until(|_| r.fake.log.lock().unwrap().len() > 2);
        let v = r.until(|v| matches!(v.phase, Phase::Fault(_)));
        assert!(!v.hungry && !v.dead);
        r.fake.take();
    }
}

#[test]
fn a_book_that_cannot_be_opened_says_so() {
    let tape = Box::new(Tape::default());
    let n = Narrator::start(|_| anyhow::bail!("còn 5 trang"), tape, 1.0).unwrap();
    n.send(Command::Listen { page: 0, char: 0 });
    let began = Instant::now();
    while !n.view().dead {
        assert!(began.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(n.view().phase, Phase::Fault("còn 5 trang".into()));
}

/// Trang có đoạn cuối lại nằm đầu dòng chữ trong file.
fn shuffled() -> Vec<PageText> {
    let mut p = PageText::default();
    for (line, row) in [
        ("Đoạn cuối trang một.", 20),
        ("Đoạn đầu trang một.", 0),
        ("Đoạn giữa trang một.", 6),
    ] {
        for (i, c) in line.chars().chain(['\n']).enumerate() {
            let (x, y) = (6000 + i as u16 * 600, 4000 + row * 1500);
            p.text.push(c);
            p.geom.push([x, y, x + 600, y + 900]);
        }
    }
    let mut book = vec![p];
    book.extend(pages(&[&["Câu ở trang hai."]]));
    book
}

#[test]
fn text_stored_out_of_order_is_read_in_order_and_nothing_is_lost() {
    let said = |char| {
        let r = rig(shuffled(), Fake::default(), 40.0);
        r.narrator.send(Command::Listen { page: 0, char });
        r.until(|v| v.phase == Phase::Finished);
        let mut said = r.fake.take();
        said.retain(|l| l.starts_with("speak"));
        said.iter()
            .map(|l| l.split(' ').nth(2).unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(said(0), ["đầu", "giữa", "cuối", "ở"]);
    // Bấm vào đoạn cuối
    assert_eq!(said(8), ["cuối", "ở"]);
}

/// Máy hỏng rồi lành lại theo ý test.
#[derive(Clone, Default)]
struct Moody {
    fake: Fake,
    dark: Arc<AtomicBool>,
    mute: Arc<AtomicBool>,
    /// Mỗi trang nhìn mất chừng này.
    lag: Duration,
}

impl Eyes for Moody {
    fn look(&mut self, pages: std::ops::Range<u32>) -> Result<Vec<Look>> {
        self.fake.look(pages)
    }

    fn layout(&mut self, page: u32) -> Result<Layout> {
        std::thread::sleep(self.lag);
        anyhow::ensure!(!self.dark.load(Ordering::SeqCst), "không thấy gì");
        self.fake.layout(page)
    }
}

impl Mouth for Moody {
    fn speak(&mut self, words: &[&str], voice: &Voice) -> Result<Frames> {
        anyhow::ensure!(!self.mute.load(Ordering::SeqCst), "mất tiếng");
        self.fake.speak(words, voice)
    }

    fn align(
        &mut self,
        words: &[&str],
        voice: &Voice,
        frames: &Frames,
    ) -> Result<Option<Vec<Mark>>> {
        self.fake.align(words, voice, frames)
    }
}

fn moody(book: Vec<PageText>, moody: &Moody) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.db");
    let hand = moody.clone();
    let open = move |_: &mut dyn FnMut(u32, u32)| {
        let mouth = reader(hand.clone(), false);
        Studio::open(
            &book,
            &[],
            Shelf::open(&path)?,
            Box::new(hand),
            mouth,
            |_, _| {},
        )
    };
    let tape = Tape {
        fast: 5.0,
        ..Tape::default()
    };
    Rig {
        narrator: Narrator::start(open, Box::new(tape), 1.0).unwrap(),
        _dir: dir,
        heard: Arc::default(),
        fake: moody.fake.clone(),
    }
}

fn seasons() -> Vec<PageText> {
    pages(&[
        &["Hoa nở đầu mùa."],
        &["Chim hót trên cây cao."],
        &["Sông chảy ra biển lớn."],
        &["Mây trôi về núi."],
        &["Trăng lên rất muộn."],
        &["Gió thổi qua đồng."],
        &["Lá rụng ngoài sân nhà."],
    ])
}

fn other_voice() -> Command {
    Command::Voice(cast("khác", "en"))
}

#[test]
fn trying_again_goes_on_from_the_same_place() {
    // Hỏng lúc tạo tiếng rồi đổi giọng, và hỏng khi còn chưa có câu nào
    for blind in [false, true] {
        let m = Moody::default();
        let broken = if blind { &m.dark } else { &m.mute };
        broken.store(true, Ordering::SeqCst);
        let r = moody(seasons(), &m);
        r.narrator.send(Command::Listen { page: 4, char: 0 });
        r.until(|v| matches!(v.phase, Phase::Fault(_)));
        broken.store(false, Ordering::SeqCst);
        if !blind {
            r.narrator.send(other_voice());
        }
        r.narrator.send(Command::Play);
        let v = r.until(|v| v.phase == Phase::Playing);
        assert_eq!(text(&v), "Trăng lên rất muộn.");
    }
}

#[test]
fn a_new_voice_before_the_first_sentence_is_heard() {
    let m = Moody {
        lag: Duration::from_millis(200),
        ..Moody::default()
    };
    let r = moody(seasons(), &m);
    r.narrator.send(Command::Listen { page: 0, char: 0 });
    r.until(|_| !m.fake.log.lock().unwrap().is_empty());
    std::thread::sleep(Duration::from_millis(100));
    r.narrator.send(other_voice());
    let v = r.until(|v| v.phase == Phase::Finished || matches!(v.phase, Phase::Fault(_)));
    assert_eq!(v.phase, Phase::Finished);
}

#[test]
fn sound_that_disappears_is_a_fault_not_a_pause() {
    let m = Moody::default();
    let r = moody(seasons(), &m);
    r.narrator.send(Command::Listen { page: 0, char: 0 });
    r.until(|v| v.phase == Phase::Playing);
    let db = rusqlite::Connection::open(r._dir.path().join("a.db")).unwrap();
    db.busy_timeout(Duration::from_secs(5)).unwrap();
    // Nhảy lui về câu vừa bị xóa
    r.narrator.send(Command::Pause);
    r.until(|v| v.phase == Phase::Paused);
    db.execute("DELETE FROM speech", []).unwrap();
    r.narrator.send(Command::Skip(-9));
    r.narrator.send(Command::Play);
    r.until(|v| matches!(v.phase, Phase::Fault(_)));
    std::thread::sleep(Duration::from_millis(100));
    assert!(matches!(r.narrator.view().phase, Phase::Fault(_)));
    r.narrator.send(Command::Play);
    r.until(|v| v.phase == Phase::Finished);
}

#[test]
fn a_new_voice_stays_at_the_sentence_even_when_it_is_first_in_the_file() {
    let r = moody(shuffled(), &Moody::default());
    r.narrator.send(Command::Listen { page: 0, char: 8 });
    r.until(|v| v.phase == Phase::Playing);
    r.fake.take();
    r.narrator.send(other_voice());
    r.until(|v| v.phase == Phase::Finished);
    let said = r.fake.take();
    assert!(said.iter().all(|l| !l.contains("đầu")), "{said:?}");
}

#[test]
fn the_clock_runs_inside_a_sentence() {
    let one = "Một câu dài gồm rất nhiều chữ để nghe được lâu hơn hẳn một nhịp vẽ của giao diện.";
    let r = rig(pages(&[&[one]]), Fake::default(), 1.0);
    r.narrator.send(Command::Listen { page: 0, char: 0 });
    let v = r.until(|v| v.section.0 > 1.0);
    assert_eq!(v.phase, Phase::Playing);
    assert!(v.section.0 < v.section.1 && v.section.1 <= v.section.2);
    r.narrator.send(Command::Skip(0));
    r.until(|v| v.section.0 < 0.5);
}
