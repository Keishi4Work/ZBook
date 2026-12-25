//! Công thức trong ghi chú: vẽ ở pool nền, giữ lại theo mã LaTeX và cỡ chữ (07 mục 8.1).
//!
//! Trình soạn hỏi hình lúc xếp chữ. Chưa có thì nó hiện mã, và hình tới sau.

mod draw;

use draw::{Look, draw};
use gpui::{Pixels, RenderImage, Rgba, SharedString};
use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::Arc;
use zorite_editor::MathImage;

/// Công thức không còn trong ghi chú được giữ thêm chừng này lượt vẽ, để hoàn tác là thấy lại ngay.
const KEEP_ROUNDS: u32 = 8;

/// Dòng riêng hay giữa câu, và cỡ chữ (dạng bit).
type Kind = (bool, u32);

pub struct Job {
    latex: SharedString,
    kind: Kind,
    look: Look,
    epoch: u32,
}

pub struct Drawn {
    job: Job,
    art: Option<MathImage>,
}

#[derive(Default)]
struct Slot {
    /// `None` khi chưa vẽ xong, hoặc mã sai: trình soạn hiện mã.
    art: Option<MathImage>,
    /// [`Store::epoch`] của hình này; `None` là chưa vẽ lần nào.
    epoch: Option<u32>,
    queued: bool,
    /// [`Store::round`] lúc trình soạn hỏi gần nhất.
    seen: u32,
}

struct Store {
    slots: HashMap<Kind, HashMap<SharedString, Slot>>,
    color: Rgba,
    scale: f32,
    /// Tăng khi màu hay độ nét đổi: hình cũ vẫn dùng tới khi có hình mới.
    epoch: u32,
    round: u32,
    wanted: Vec<Job>,
    wake: flume::Sender<()>,
}

#[derive(Clone)]
pub struct Formulas(Rc<RefCell<Store>>);

impl Formulas {
    /// Nơi nhận báo khi có việc ở [`Self::jobs`].
    pub fn new() -> (Self, flume::Receiver<()>) {
        let (wake, woken) = flume::unbounded();
        let store = Store {
            slots: HashMap::new(),
            color: Rgba::default(),
            scale: 1.0,
            epoch: 0,
            round: 0,
            wanted: Vec::new(),
            wake,
        };
        (Self(Rc::new(RefCell::new(store))), woken)
    }

    pub fn set_ink(&self, color: Rgba, scale: f32) {
        let mut store = self.0.borrow_mut();
        if store.color != color || store.scale != scale {
            (store.color, store.scale) = (color, scale);
            store.epoch += 1;
        }
    }

    pub fn get(&self, latex: &str, display: bool, size: Pixels) -> Option<MathImage> {
        self.0.borrow_mut().get(latex, display, size.into())
    }

    pub fn jobs(&self) -> Vec<Job> {
        std::mem::take(&mut self.0.borrow_mut().wanted)
    }

    /// Trả về các hình không dùng nữa, để bỏ khỏi bộ nhớ đồ họa.
    pub fn finish(&self, drawn: Vec<Drawn>) -> Vec<Arc<RenderImage>> {
        self.0.borrow_mut().finish(drawn)
    }

    pub fn clear(&self) -> Vec<Arc<RenderImage>> {
        let slots = std::mem::take(&mut self.0.borrow_mut().slots);
        (slots.into_values().flat_map(HashMap::into_values))
            .filter_map(|slot| Some(slot.art?.image))
            .collect()
    }
}

/// Chạy ở pool nền.
pub fn draw_all(jobs: Vec<Job>) -> Vec<Drawn> {
    (jobs.into_iter())
        .map(|job| {
            // Mã người dùng gõ đi thẳng vào thư viện ngoài: nó hỏng thì hiện mã, không kéo app theo
            let art = catch_unwind(AssertUnwindSafe(|| draw(&job.latex, job.kind.0, job.look)));
            Drawn {
                art: art.ok().flatten(),
                job,
            }
        })
        .collect()
}

impl Store {
    fn get(&mut self, latex: &str, display: bool, size: f32) -> Option<MathImage> {
        let kind = (display, size.to_bits());
        let same = self.slots.entry(kind).or_default();
        if !same.contains_key(latex) {
            same.insert(SharedString::from(latex.to_owned()), Slot::default());
        }
        let slot = same.get_mut(latex)?;
        slot.seen = self.round;
        if slot.epoch != Some(self.epoch) && !slot.queued {
            slot.queued = true;
            self.wanted.push(Job {
                latex: latex.to_owned().into(),
                kind,
                look: Look {
                    size,
                    scale: self.scale,
                    color: self.color,
                },
                epoch: self.epoch,
            });
            self.wake.send(()).ok();
        }
        if slot.epoch.is_some() {
            return slot.art.clone();
        }
        // Vừa đổi cỡ chữ: phóng hình cũ tới khi có hình mới, để chữ không nhảy
        let (from, art) = (self.slots.iter())
            .filter(|(other, _)| other.0 == display)
            .find_map(|(other, slots)| {
                Some((f32::from_bits(other.1), slots.get(latex)?.art.as_ref()?))
            })?;
        let k = size / from;
        Some(MathImage {
            image: art.image.clone(),
            width: art.width * k,
            height: art.height * k,
            depth: art.depth * k,
        })
    }

    fn finish(&mut self, drawn: Vec<Drawn>) -> Vec<Arc<RenderImage>> {
        self.round += 1;
        let mut old = Vec::new();
        for Drawn { job, art } in drawn {
            let slots = self.slots.entry(job.kind).or_default();
            if let Some(slot) = slots.get_mut(&job.latex) {
                old.extend(std::mem::replace(&mut slot.art, art).map(|art| art.image));
                slot.epoch = Some(job.epoch);
                slot.queued = false;
            }
        }
        let round = self.round;
        self.slots.retain(|_, slots| {
            slots.retain(|_, slot| {
                let keep = slot.queued || round - slot.seen <= KEEP_ROUNDS;
                if !keep {
                    old.extend(slot.art.take().map(|art| art.image));
                }
                keep
            });
            !slots.is_empty()
        });
        old
    }
}
