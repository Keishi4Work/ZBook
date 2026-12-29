//! Luồng làm việc nặng: tách câu, tạo giọng trước chỗ đang nghe, và xuất file khi rảnh tay.

use super::pace::Speed;
use crate::export::{Job, Report, Step, export};
use crate::script::{Chapter, Sentence, Span};
use crate::shelf::Key;
use crate::studio::{Studio, gap};
use crate::voice::Voice;
use crate::voice::aac::{FRAME, RATE};
use anyhow::{Result, bail};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Bấy nhiêu câu hỏng liền nhau thì dừng, không thử tiếp cả cuốn sách.
const MAX_BROKEN_RUN: usize = 3;

/// Một câu trong dãy đang nghe.
#[derive(Clone, Debug)]
pub struct Line {
    pub sentence: Arc<Sentence>,
    pub key: Key,
    /// Số khung tiếng. `None`: chưa tạo.
    pub frames: Option<usize>,
}

impl Line {
    /// Số giây khi nghe ở 1×, gồm quãng nghỉ sau câu. Câu chưa tạo thì ước theo số chữ.
    pub fn seconds(&self) -> f64 {
        /// Đo trên tiếng của VieNeu, tiếng Việt và tiếng Anh gần bằng nhau.
        const CHARS_PER_SECOND: f64 = 15.0;
        let quiet = frames_to_seconds(gap(self.sentence.pause));
        let voice = self.frames.map_or_else(
            || self.sentence.text().chars().count() as f64 / CHARS_PER_SECOND,
            frames_to_seconds,
        );
        voice + quiet
    }
}

pub fn frames_to_seconds(frames: usize) -> f64 {
    (frames * FRAME) as f64 / f64::from(RATE)
}

/// Điều người nghe cần lúc này. Luồng làm việc đọc lại trước mỗi việc.
#[derive(Clone, Debug, Default)]
pub struct Goal {
    /// Dãy câu đang nghe. Đổi số là bắt đầu dãy mới từ `start`.
    pub reel: u64,
    /// Trang và ký tự.
    pub start: (u32, u32),
    /// Bắt đầu ở đúng câu chứa `start`. `false`: từ đầu trang, dù chữ nào nằm trước trong file.
    pub exact: bool,
    /// Câu đang nghe trong dãy.
    pub current: usize,
    /// Số giây tiếng cần có sẵn từ `current`. 0: không cần gì.
    pub ahead: f64,
    /// Số giây cần tách câu trước từ `current`, để biết mục dài tới đâu.
    pub known: f64,
    pub voice: Option<Voice>,
    /// AI đang trả lời: việc xuất đứng chờ.
    pub yielding: bool,
    pub export: Option<Arc<Job>>,
    pub close: bool,
}

#[derive(Default)]
pub struct Desk {
    goal: Mutex<Goal>,
    wake: Condvar,
}

impl Desk {
    pub fn set(&self, change: impl FnOnce(&mut Goal)) {
        change(&mut self.goal.lock().unwrap_or_else(PoisonError::into_inner));
        self.wake.notify_all();
    }

    pub fn goal(&self) -> Goal {
        self.goal
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn wait(&self) {
        let goal = self.goal.lock().unwrap_or_else(PoisonError::into_inner);
        // Có hạn, để một lần đổi rơi đúng giữa hai bước không bị bỏ quên
        drop(self.wake.wait_timeout(goal, Duration::from_millis(200)));
    }
}

#[derive(Debug)]
pub enum News {
    Opening(u32, u32),
    Opened {
        chapters: Arc<Vec<Chapter>>,
        pages: u32,
        /// Tệp giữ tiếng của sách. Luồng phát đọc nó qua một kết nối riêng.
        shelf: PathBuf,
    },
    /// Các câu nối vào cuối dãy `reel`. `end`: hết sách.
    Lines {
        reel: u64,
        lines: Vec<Line>,
        end: bool,
    },
    /// Mỗi trang có chừng nào ký tự được đọc, để biết lúc nào thì coi là đã nghe hết trang.
    Sizes(Vec<(u32, u32)>),
    /// Những chỗ của trang sẽ không được đọc.
    Skipped(u32, Arc<Vec<Span>>),
    Made {
        reel: u64,
        index: usize,
        frames: usize,
        speed: Speed,
    },
    /// Câu này không tạo được tiếng, sẽ bị bỏ qua.
    Broken {
        reel: u64,
        index: usize,
    },
    /// Việc xuất nào thì kèm theo tin, vì tin của việc vừa dừng có thể tới sau khi đã nhờ việc khác.
    Export(Arc<Job>, Step),
    Exported(Arc<Job>, Result<Report, String>),
    /// Không làm tiếp được nữa.
    Fault(String),
}

pub struct Maker {
    studio: Studio,
    live: Live,
}

/// Dãy câu đang nghe. Tách khỏi `Studio` để việc xuất file cho mượn `Studio` giữa hai câu.
struct Live {
    desk: Arc<Desk>,
    news: flume::Sender<News>,
    reel: u64,
    lines: Vec<Line>,
    /// Trang kế tiếp cần tách câu.
    page: u32,
    end: bool,
    speed: Speed,
    /// Đã làm câu đầu tiên. Câu đó gánh cả lúc nạp model nên không dùng để đo tốc độ.
    warm: bool,
    broken_run: usize,
}

impl Maker {
    pub fn new(studio: Studio, desk: Arc<Desk>, news: flume::Sender<News>) -> Self {
        let live = Live {
            desk,
            news,
            reel: 0,
            lines: Vec::new(),
            page: 0,
            end: true,
            speed: Speed::default(),
            warm: false,
            broken_run: 0,
        };
        Self { studio, live }
    }

    pub fn run(mut self) {
        let chapters = Arc::new(self.studio.chapters().to_vec());
        let pages = self.studio.page_count();
        let shelf = self.studio.shelf().path();
        self.live.tell(News::Opened {
            chapters,
            pages,
            shelf,
        });
        loop {
            let goal = self.live.desk.goal();
            if goal.close {
                return;
            }
            if self.live.serve(&mut self.studio, &goal) {
                continue;
            }
            match goal.export {
                Some(job) => self.export(&job),
                None => self.live.desk.wait(),
            }
        }
    }

    fn export(&mut self, job: &Arc<Job>) {
        let live = &mut self.live;
        let wanted = |goal: &Goal| goal.export.as_ref().is_some_and(|j| Arc::ptr_eq(j, job));
        let result = export(&mut self.studio, job, |studio, step| {
            live.tell(News::Export(job.clone(), step));
            // Người đang nghe luôn được làm trước, giữa hai câu của file xuất
            loop {
                let goal = live.desk.goal();
                if goal.close || !wanted(&goal) {
                    bail!(STOPPED);
                }
                if live.serve(studio, &goal) {
                    continue;
                }
                if !goal.yielding {
                    return Ok(());
                }
                live.desk.wait();
            }
        });
        live.desk.set(|g| {
            if wanted(g) {
                g.export = None;
            }
        });
        let result = result.map_err(|e| format!("{e:#}"));
        live.tell(News::Exported(job.clone(), result));
    }
}

impl Live {
    fn tell(&self, news: News) {
        // Không ai nghe nữa thì vòng lặp sẽ thấy `close`
        let _ = self.news.send(news);
    }

    /// Làm một việc nhỏ cho người đang nghe. `false`: không còn gì cần làm ngay.
    fn serve(&mut self, studio: &mut Studio, goal: &Goal) -> bool {
        self.step(studio, goal).unwrap_or_else(|e| {
            // Thôi việc này trước khi báo, kẻo xóa mất điều người dùng nhờ ngay sau khi thấy lỗi
            self.desk.set(|g| g.ahead = 0.0);
            self.tell(News::Fault(format!("{e:#}")));
            self.broken_run = 0;
            false
        })
    }

    fn step(&mut self, studio: &mut Studio, goal: &Goal) -> Result<bool> {
        if let Some(voice) = &goal.voice {
            studio.set_voice(voice.clone());
        }
        if goal.reel != self.reel {
            self.reel = goal.reel;
            self.lines.clear();
            self.page = goal.start.0;
            self.end = false;
            self.broken_run = 0;
        }
        if goal.ahead <= 0.0 {
            return Ok(false);
        }
        // Có vài câu rồi mới dò xa, để máy đo được tốc độ sớm
        let known: f64 = self
            .lines
            .iter()
            .skip(goal.current)
            .map(Line::seconds)
            .sum();
        let some = self
            .lines
            .get(goal.current)
            .is_some_and(|l| l.frames.is_some());
        if some && known < goal.known && !self.end {
            self.extend(studio, goal)?;
            return Ok(true);
        }
        let mut ready = 0.0;
        for i in goal.current..self.lines.len() {
            if self.lines[i].frames.is_none() {
                self.make(studio, i)?;
                return Ok(true);
            }
            ready += self.lines[i].seconds();
            if ready >= goal.ahead {
                return Ok(false);
            }
        }
        if self.end {
            return Ok(false);
        }
        self.extend(studio, goal)?;
        Ok(true)
    }

    fn make(&mut self, studio: &mut Studio, index: usize) -> Result<()> {
        let line = &self.lines[index];
        // Chỉ thiếu mốc từ thì cũng là có tiếng rồi: nhanh hơn làm mới nhiều
        let had = studio.has_sound(&line.key)?;
        let sentence = line.sentence.clone();
        let began = Instant::now();
        let made = studio.speech(&sentence);
        let wall = began.elapsed().as_secs_f64();
        match made {
            Ok(speech) => {
                self.broken_run = 0;
                let frames = speech.frames.len();
                self.lines[index].frames = Some(frames);
                if !had && std::mem::replace(&mut self.warm, true) {
                    self.speed.learn(frames_to_seconds(frames), wall);
                }
                self.tell(News::Made {
                    reel: self.reel,
                    index,
                    frames,
                    speed: self.speed,
                });
            }
            Err(e) => {
                self.broken_run += 1;
                if self.broken_run >= MAX_BROKEN_RUN {
                    return Err(e.context("không tạo được giọng đọc"));
                }
                eprintln!(
                    "nghe sách: bỏ câu ở trang {}: {e:#}",
                    sentence.start().0 + 1
                );
                self.lines[index].frames = Some(0);
                self.tell(News::Broken {
                    reel: self.reel,
                    index,
                });
            }
        }
        Ok(())
    }

    /// Nhìn thêm một trang và nối các câu đã chắc chắn vào dãy.
    fn extend(&mut self, studio: &mut Studio, goal: &Goal) -> Result<()> {
        let start = goal.start;
        let count = studio.page_count();
        let first = self.lines.is_empty();
        if self.page < count {
            // Trang ngay trước cho biết đoạn đầu trang này là đoạn mới hay đoạn nối
            if first && self.page > 0 {
                self.look(studio, self.page - 1)?;
            }
            self.look(studio, self.page)?;
            self.page += 1;
        }
        let from = self.lines.last().map_or(start.0, |l| l.sentence.start().0);
        let got = studio.read(from);
        self.end = self.page >= count;
        let mut sizes: BTreeMap<u32, u32> = BTreeMap::new();
        for (page, chars) in got.sentences.iter().flat_map(chars_by_page) {
            // Trang trước `from` chỉ có đuôi của câu vắt sang, không phải cả trang
            if page >= from {
                *sizes.entry(page).or_default() += chars;
            }
        }
        self.tell(News::Sizes(sizes.into_iter().collect()));
        // Thứ tự đọc có thể khác thứ tự chữ trong file, nên nối theo dãy chứ không so vị trí
        let next = match self.lines.last() {
            Some(last) => after(&got.sentences, last.sentence.start()),
            // Câu cuối trang chỉ lộ ra khi đã nhìn trang sau, nên chưa thấy thì khoan lấy câu gần nhất
            None => {
                let settle = self.end || self.page > start.0 + 1;
                opening(&got.sentences, start, goal.exact, settle)
            }
        };
        let lines: Vec<Line> = got
            .sentences
            .into_iter()
            .skip(next)
            .map(|s| {
                let key = studio.key(&s);
                Ok(Line {
                    frames: studio.ready(&key)?,
                    key,
                    sentence: Arc::new(s),
                })
            })
            .collect::<Result<_>>()?;
        self.lines.extend(lines.iter().cloned());
        self.tell(News::Lines {
            reel: self.reel,
            lines,
            end: self.end,
        });
        Ok(())
    }

    fn look(&mut self, studio: &mut Studio, page: u32) -> Result<()> {
        studio.ensure_layout(page)?;
        self.tell(News::Skipped(page, Arc::new(studio.skipped(page))));
        Ok(())
    }
}

/// Lỗi khi người dùng tự dừng việc xuất.
pub const STOPPED: &str = "đã dừng";

/// Số ký tự của câu nằm trên từng trang. Một trang có thể xuất hiện nhiều lần.
pub fn chars_by_page(s: &Sentence) -> impl Iterator<Item = (u32, u32)> {
    let spans = s.words.iter().flat_map(|w| &w.spans);
    spans.map(|s| (s.page, s.chars.len() as u32))
}

/// Câu này có chữ ở trang và ký tự này không, kể cả dấu cách ngay sau một từ.
pub fn holds(s: &Sentence, (page, char): (u32, u32)) -> bool {
    let mut spans = s.words.iter().flat_map(|w| &w.spans);
    spans.any(|s| s.page == page && (s.chars.start..=s.chars.end).contains(&char))
}

/// Câu kế tiếp sau câu bắt đầu ở `last`.
fn after(sentences: &[Sentence], last: (u32, u32)) -> usize {
    let same = sentences.iter().position(|s| s.start() == last);
    same.map_or_else(
        // Trang sau làm đổi cách tách câu
        || sentences.iter().position(|s| s.start() > last),
        |i| Some(i + 1),
    )
    .unwrap_or(sentences.len())
}

/// Câu đầu tiên khi bấm nghe từ chỗ này. `exact` như ở [`Goal`].
/// `settle`: không thấy đúng chỗ thì lấy câu gần nhất.
fn opening(sentences: &[Sentence], start: (u32, u32), exact: bool, settle: bool) -> usize {
    let (page, char) = start;
    let past = || sentences.iter().position(|s| ends(s) > start);
    if !exact {
        return past().unwrap_or(sentences.len());
    }
    // Bấm vào chỗ không được đọc thì lấy câu gần nhất phía sau trên trang đó
    let near = || {
        let later = |s: &Sentence| {
            let spans = s.words.iter().flat_map(|w| &w.spans);
            let here = spans.filter(|s| s.page == page && s.chars.start > char);
            here.map(|s| s.chars.start).min()
        };
        let all = sentences.iter().enumerate();
        let found = all.filter_map(|(i, s)| Some((later(s)?, i))).min();
        found.map(|(_, i)| i)
    };
    let here = sentences.iter().position(|s| holds(s, start));
    let here = here.or_else(|| near().or_else(past).filter(|_| settle));
    here.unwrap_or(sentences.len())
}

fn ends(s: &Sentence) -> (u32, u32) {
    let last = s.words.iter().rev().find_map(|w| w.spans.last());
    last.map_or((0, 0), |s| (s.page, s.chars.end))
}
