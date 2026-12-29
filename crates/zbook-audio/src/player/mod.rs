//! Phát tiếng ra loa. Một luồng riêng giữ [`Deck`] và thiết bị; hàm gọi lại của thiết bị chỉ chép từ vòng đệm.

mod deck;
mod stretch;

pub use deck::{Deck, Place};

use crate::voice::Speech;
use crate::voice::aac::RATE;
use anyhow::{Context as _, Result, anyhow, bail};
use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use stretch::HOP;

/// Tiếng đã giải nén chờ sẵn cho thiết bị. Dài quá thì đổi tốc độ và nhảy câu bị trễ.
const AHEAD_MS: usize = 160;
const TICK: Duration = Duration::from_millis(15);
/// Tắt hẳn thiết bị khi im chừng này, để máy được nghỉ.
const REST: Duration = Duration::from_secs(5);
/// Loa báo lỗi chừng này lần mà chưa lần nào chạy êm bằng ấy nhịp thì mở lại.
const FAULTS: u32 = 20;
/// Mở lại liền chừng này lần vẫn không êm thì dừng và báo lỗi.
const REOPENS: u32 = 3;

enum Command {
    Push {
        index: usize,
        speech: Arc<Speech>,
        gap: usize,
    },
    /// Không còn câu nào sau những câu đã đưa.
    Finish,
    Clear,
    Rate(f64),
    Play(bool),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub place: Option<Place>,
    /// Số giây tiếng gốc đã đưa vào mà chưa phát.
    pub left: f64,
    pub playing: bool,
    /// Đang bật phát nhưng hết câu để phát.
    pub starved: bool,
    /// Đã phát xong câu cuối cùng sau [`Player::finish`].
    pub done: bool,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    fault: Mutex<Option<String>>,
}

pub struct Player {
    commands: flume::Sender<Command>,
    shared: Arc<Shared>,
}

impl Player {
    /// Chưa mở thiết bị nào cho tới khi có tiếng để phát.
    pub fn start(rate: f64) -> Result<Self> {
        let (commands, inbox) = flume::unbounded();
        let shared = Arc::new(Shared::default());
        let deck = Deck::new(rate)?;
        let mine = shared.clone();
        std::thread::Builder::new()
            .name("audio-play".into())
            .spawn(move || Loop::new(deck, inbox, mine).run())?;
        Ok(Self { commands, shared })
    }

    fn send(&self, command: Command) {
        // Luồng phát chỉ dừng khi `Player` bị bỏ
        let _ = self.commands.send(command);
    }

    /// `gap`: số khung im lặng sau câu.
    pub fn push(&self, index: usize, speech: Arc<Speech>, gap: usize) {
        self.send(Command::Push { index, speech, gap });
    }

    pub fn finish(&self) {
        self.send(Command::Finish);
    }

    pub fn clear(&self) {
        self.send(Command::Clear);
    }

    pub fn set_rate(&self, rate: f64) {
        self.send(Command::Rate(rate));
    }

    pub fn play(&self, on: bool) {
        self.send(Command::Play(on));
    }

    pub fn state(&self) -> State {
        *lock(&self.shared.state)
    }

    /// Lỗi thiết bị mới nhất, đọc xong thì quên.
    pub fn take_fault(&self) -> Option<String> {
        lock(&self.shared.fault).take()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Phần dùng chung với hàm gọi lại của thiết bị. Không khóa ở đây.
#[derive(Default)]
struct Meter {
    /// Số mẫu một kênh đã rút khỏi vòng đệm.
    taken: AtomicU64,
    /// Bỏ mọi mẫu trước mốc này.
    skip_to: AtomicU64,
    playing: AtomicBool,
    broken: AtomicBool,
    /// Số lỗi từ lần chạy êm gần nhất.
    faults: AtomicU32,
    /// Số nhịp lấy mẫu từ lỗi gần nhất. Lấy mẫu xong vẫn có thể lỗi lúc ghi ra loa,
    /// nên một nhịp chưa chứng tỏ là loa chạy.
    calm: AtomicU32,
    /// Đã từng chạy êm.
    well: AtomicBool,
    /// Từ lúc rút tới lúc ra loa, micro giây.
    latency: AtomicU64,
}

struct Device {
    stream: Stream,
    ring: Producer<f32>,
    meter: Arc<Meter>,
    resample: Resampler,
    rate: u32,
    /// Tổng số mẫu đã bỏ vào vòng đệm.
    sent: u64,
    /// Mẫu đầu của từng khúc và chỗ của nó.
    marks: VecDeque<(u64, Place)>,
}

struct Loop {
    deck: Deck,
    inbox: flume::Receiver<Command>,
    shared: Arc<Shared>,
    device: Option<Device>,
    /// Số lần mở lại liền nhau mà loa chưa chạy êm.
    reopens: u32,
    playing: bool,
    finished: bool,
    place: Option<Place>,
    idle: Duration,
}

impl Loop {
    fn new(deck: Deck, inbox: flume::Receiver<Command>, shared: Arc<Shared>) -> Self {
        Self {
            deck,
            inbox,
            shared,
            device: None,
            reopens: 0,
            playing: false,
            finished: false,
            place: None,
            idle: Duration::ZERO,
        }
    }

    fn run(mut self) {
        loop {
            // Không có thiết bị thì không cần nhịp đều
            let got = if self.device.is_some() || self.playing {
                self.inbox.recv_timeout(TICK)
            } else {
                self.inbox
                    .recv()
                    .map_err(|_| flume::RecvTimeoutError::Disconnected)
            };
            match got {
                Ok(first) => {
                    let mut next = Some(first);
                    while let Some(command) = next {
                        self.obey(command);
                        next = self.inbox.try_recv().ok();
                    }
                }
                Err(flume::RecvTimeoutError::Timeout) => {}
                Err(flume::RecvTimeoutError::Disconnected) => return,
            }
            if let Err(e) = self.turn() {
                *lock(&self.shared.fault) = Some(format!("{e:#}"));
                self.device = None;
                self.playing = false;
                self.report(false, false);
            }
        }
    }

    fn obey(&mut self, command: Command) {
        match command {
            Command::Push { index, speech, gap } => {
                self.finished = false;
                self.deck.push(index, speech, gap);
            }
            Command::Finish => self.finished = true,
            Command::Clear => {
                self.finished = false;
                self.place = None;
                if let Err(e) = self.deck.clear() {
                    *lock(&self.shared.fault) = Some(format!("{e:#}"));
                }
                if let Some(d) = &mut self.device {
                    d.meter.skip_to.store(d.sent, Ordering::Release);
                    d.marks.clear();
                }
            }
            Command::Rate(rate) => self.deck.set_rate(rate),
            Command::Play(on) => self.playing = on,
        }
    }

    fn turn(&mut self) -> Result<()> {
        if let Some(d) = &self.device
            && d.meter.broken.load(Ordering::Acquire)
        {
            // Rút tai nghe hay đổi loa: mở lại trên thiết bị mặc định mới
            let well = d.meter.well.load(Ordering::Acquire);
            self.device = None;
            self.reopens = if well { 1 } else { self.reopens + 1 };
            if self.reopens > REOPENS {
                self.reopens = 0;
                bail!("loa nhận kết nối nhưng không phát được tiếng");
            }
        }
        if self.playing && self.device.is_none() {
            self.device = Some(open()?);
        }
        let Some(d) = &mut self.device else {
            self.report(false, false);
            return Ok(());
        };
        d.meter.playing.store(self.playing, Ordering::Release);
        let room = d.rate as usize * AHEAD_MS / 1000;
        let mut block = [0.0; HOP];
        let mut dry = false;
        while d.waiting() < room {
            let got = match self.deck.pull(&mut block)? {
                None if self.finished => {
                    self.deck.finish();
                    self.deck.pull(&mut block)?
                }
                got => got,
            };
            let Some(place) = got else {
                dry = true;
                break;
            };
            d.send(&block, place)?;
        }
        self.place = d.place().or(self.place);
        let empty = dry && d.waiting() == 0;
        let quiet = !self.playing || empty;
        self.idle = if quiet {
            self.idle + TICK
        } else {
            Duration::ZERO
        };
        if self.idle >= REST {
            self.idle = Duration::ZERO;
            // Còn mẫu trong vòng đệm thì giữ lại, để bấm phát là chạy tiếp đúng chỗ
            if empty {
                self.device = None;
            } else if d.stream.pause().is_err() {
                // Có hệ không cho tạm dừng: thiết bị phát im lặng, không sao
            }
        } else if self.playing {
            d.stream.play().context("không bật được loa")?;
        }
        self.report(
            self.playing && empty && !self.finished,
            empty && self.finished,
        );
        Ok(())
    }

    fn report(&mut self, starved: bool, done: bool) {
        *lock(&self.shared.state) = State {
            place: self.place,
            left: self.deck.left(),
            playing: self.playing,
            starved,
            done,
        };
    }
}

impl Meter {
    /// Loa báo một lỗi không nói là đã mất. ALSA báo mãi như vậy khi PipeWire
    /// hay PulseAudio khởi động lại, nên lỗi liền nhau nhiều lần thì coi là mất.
    /// `true` khi nên ghi vào nhật ký.
    fn fault(&self) -> bool {
        self.calm.store(0, Ordering::Release);
        let before = self.faults.fetch_add(1, Ordering::AcqRel);
        if before + 1 >= FAULTS {
            self.broken.store(true, Ordering::Release);
        }
        before == 0
    }

    fn alive(&self) {
        if self.calm.fetch_add(1, Ordering::AcqRel) + 1 == FAULTS {
            self.faults.store(0, Ordering::Release);
            self.well.store(true, Ordering::Release);
        }
    }
}

impl Device {
    fn waiting(&self) -> usize {
        self.ring.buffer().capacity() - self.ring.slots()
    }

    fn send(&mut self, block: &[f32; HOP], place: Place) -> Result<()> {
        self.marks.push_back((self.sent, place));
        let mut full = false;
        self.resample.run(block, |s| {
            full |= self.ring.push(s).is_err();
            self.sent += 1;
        });
        if full {
            bail!("vòng đệm tiếng tràn");
        }
        Ok(())
    }

    /// Chỗ đang ra khỏi loa.
    fn place(&mut self) -> Option<Place> {
        let late = self.meter.latency.load(Ordering::Relaxed) * u64::from(self.rate) / 1_000_000;
        let heard = self
            .meter
            .taken
            .load(Ordering::Acquire)
            .saturating_sub(late);
        while self.marks.get(1).is_some_and(|next| next.0 <= heard) {
            self.marks.pop_front();
        }
        let &(from, place) = self.marks.front()?;
        (from <= heard).then_some(place)
    }
}

/// Mở loa mặc định, ưu tiên đúng tần số của giọng đọc.
fn open() -> Result<Device> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| anyhow!("máy không có loa hay tai nghe nào"))?;
    let usual = device
        .default_output_config()
        .context("không hỏi được loa")?;
    let fits = |f: SampleFormat| {
        matches!(
            f,
            SampleFormat::F32 | SampleFormat::I16 | SampleFormat::I32 | SampleFormat::U16
        )
    };
    let exact = device
        .supported_output_configs()
        .context("không hỏi được loa")?
        .filter(|c| {
            fits(c.sample_format()) && c.channels() == usual.channels() && c.contains_rate(RATE)
        })
        // Cùng kiểu mẫu với mặc định trước, rồi tới số thực
        .max_by_key(|c| {
            (
                c.sample_format() == usual.sample_format(),
                c.sample_format() == SampleFormat::F32,
            )
        })
        .map(|c| c.with_sample_rate(RATE));
    let chosen = exact.unwrap_or(usual);
    let config = chosen.config();
    let rate = chosen.sample_rate();
    let (ring, taker) = RingBuffer::new(rate as usize);
    let meter = Arc::new(Meter::default());
    let stream = match chosen.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, config, taker, &meter),
        SampleFormat::I16 => build::<i16>(&device, config, taker, &meter),
        SampleFormat::I32 => build::<i32>(&device, config, taker, &meter),
        SampleFormat::U16 => build::<u16>(&device, config, taker, &meter),
        other => bail!("loa dùng kiểu mẫu {other}, app chưa hỗ trợ"),
    }?;
    Ok(Device {
        stream,
        ring,
        meter,
        resample: Resampler::new(RATE, rate),
        rate,
        sent: 0,
        marks: VecDeque::new(),
    })
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    mut ring: Consumer<f32>,
    meter: &Arc<Meter>,
) -> Result<Stream> {
    let channels = usize::from(config.channels.max(1));
    let (mine, theirs) = (meter.clone(), meter.clone());
    // Tắt tiếng dần khi tạm dừng, để không nghe tiếng bụp
    let mut gain = 0.0f32;
    let step = 1.0 / (config.sample_rate as f32 * 0.01);
    let mut taken = 0;
    device
        .build_output_stream(
            config,
            move |out: &mut [T], info: &cpal::OutputCallbackInfo| {
                mine.alive();
                let at = info.timestamp();
                let late = at.playback.duration_since(at.callback);
                mine.latency
                    .store(late.as_micros().min(2_000_000) as u64, Ordering::Relaxed);
                let skip = mine.skip_to.load(Ordering::Acquire);
                while taken < skip && ring.pop().is_ok() {
                    taken += 1;
                }
                let playing = mine.playing.load(Ordering::Acquire);
                for frame in out.chunks_mut(channels) {
                    gain = if playing {
                        (gain + step).min(1.0)
                    } else {
                        (gain - step).max(0.0)
                    };
                    let sample = if gain > 0.0 {
                        ring.pop().inspect(|_| taken += 1).unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    frame.fill(T::from_sample(sample * gain));
                }
                mine.taken.store(taken, Ordering::Release);
            },
            move |e| {
                use cpal::ErrorKind::{DeviceChanged, DeviceNotAvailable, StreamInvalidated};
                if matches!(
                    e.kind(),
                    DeviceChanged | DeviceNotAvailable | StreamInvalidated
                ) {
                    theirs.broken.store(true, Ordering::Release);
                } else if theirs.fault() {
                    eprintln!("nghe sách: loa báo {e}");
                }
            },
            None,
        )
        .context("không mở được loa")
}

/// Đổi tần số bằng đường cong bậc ba. Chỉ dùng khi loa không nhận 48 kHz.
struct Resampler {
    step: f64,
    /// Vị trí của mẫu ra kế tiếp so với `last[1]`.
    at: f64,
    last: [f32; 4],
}

impl Resampler {
    fn new(from: u32, to: u32) -> Self {
        Self {
            step: f64::from(from) / f64::from(to),
            at: 0.0,
            last: [0.0; 4],
        }
    }

    fn run(&mut self, input: &[f32], mut out: impl FnMut(f32)) {
        if self.step == 1.0 {
            input.iter().for_each(|&s| out(s));
            return;
        }
        for &s in input {
            self.last = [self.last[1], self.last[2], self.last[3], s];
            while self.at < 1.0 {
                let [a, b, c, d] = self.last;
                let t = self.at as f32;
                let slope = [(c - a) / 2.0, (d - b) / 2.0];
                let bend = [
                    3.0 * (c - b) - 2.0 * slope[0] - slope[1],
                    2.0 * (b - c) + slope[0] + slope[1],
                ];
                out(b + t * (slope[0] + t * (bend[0] + t * bend[1])));
                self.at += self.step;
            }
            self.at -= 1.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_sample_rate_keeps_length_and_pitch() {
        for to in [44_100, 96_000] {
            let mut r = Resampler::new(RATE, to);
            let input: Vec<f32> = (0..RATE)
                .map(|i| (i as f32 / RATE as f32 * std::f32::consts::TAU * 300.0).sin())
                .collect();
            let mut out = Vec::new();
            for block in input.chunks(HOP) {
                r.run(block, |s| out.push(s));
            }
            assert!(out.len().abs_diff(to as usize) <= 2, "{}", out.len());
            let ups = out.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
            assert!(ups.abs_diff(300) <= 1, "{ups}");
        }
    }

    #[test]
    fn a_speaker_that_only_reports_errors_is_opened_again() {
        let meter = Meter::default();
        // Lỗi lẻ tẻ, giữa hai lỗi loa vẫn chạy
        for _ in 0..FAULTS * 2 {
            assert!(meter.fault());
            (0..FAULTS).for_each(|_| meter.alive());
        }
        assert!(!meter.broken.load(Ordering::Acquire));
        let logged = (0..FAULTS).filter(|_| meter.fault()).count();
        assert_eq!(logged, 1);
        assert!(meter.broken.load(Ordering::Acquire));

        // Lấy mẫu được mà lần ghi nào cũng lỗi
        let meter = Meter::default();
        for _ in 0..FAULTS {
            meter.alive();
            meter.fault();
        }
        assert!(meter.broken.load(Ordering::Acquire));
        assert!(!meter.well.load(Ordering::Acquire));
    }

    #[test]
    fn a_machine_without_speakers_says_so_and_stops() {
        // Có loa thật thì không có gì để thử ở đây
        if cpal::default_host()
            .default_output_device()
            .is_some_and(|d| d.default_output_config().is_ok())
        {
            return;
        }
        let p = Player::start(1.0).unwrap();
        p.play(true);
        let mut fault = None;
        for _ in 0..200 {
            fault = p.take_fault();
            if fault.is_some() {
                break;
            }
            std::thread::sleep(TICK);
        }
        assert!(fault.is_some());
        assert!(!p.state().playing);
    }
}
