//! Tính trang đã đọc (05 mục 4.6, 07 mục 7.4). Hàm thuần, đồng hồ do bên ngoài đưa vào.

use crate::ids::{DocId, PageIx};
use crate::tuning::{
    READ_FLUSH_MS, READ_IDLE_MS, READ_MAX_MS, READ_MIN_MS, READ_TICK_MAX_MS, READ_UNKNOWN_MS,
    READ_VISIBLE_FRAC, READ_WORDS_PER_MIN,
};
use std::collections::HashMap;

/// Một trang đang nhìn thấy trong một pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisiblePage {
    pub doc: DocId,
    pub page: PageIx,
    /// Phần của trang đang hiện, 0 đến 1.
    pub page_frac: f32,
    /// Phần khung nhìn mà trang chiếm, 0 đến 1.
    pub viewport_frac: f32,
    /// Số từ, `None` khi trang còn chờ OCR.
    pub word_count: Option<u32>,
    pub already_read: bool,
    /// Đang xem trước từ kết quả tìm: không tính.
    pub preview: bool,
}

/// Một nhịp báo cáo từ các view, khoảng mỗi giây.
#[derive(Clone, Debug, Default)]
pub struct Tick<'a> {
    /// Đồng hồ đơn điệu, mili giây.
    pub now_ms: u64,
    pub window_focused: bool,
    /// Lần thao tác cuối, cùng đồng hồ với `now_ms`.
    pub last_input_ms: u64,
    /// Mọi pane PDF đang nhìn thấy, kể cả khi focus ở note.
    pub visible: &'a [VisiblePage],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadEvent {
    /// Thời gian xem cần cộng vào `page_read.dwell_ms`.
    Dwell {
        doc: DocId,
        page: PageIx,
        add_ms: u64,
    },
    /// Phát đúng một lần cho mỗi trang.
    PageBecameRead { doc: DocId, page: PageIx },
    /// Đã nghe gần hết trang này trong app.
    PageHeard { doc: DocId, page: PageIx },
}

/// Cộng thời gian xem theo từng trang. Một khoảng giữa hai nhịp chỉ tính cho trang nhìn thấy ở **cả hai**
/// nhịp, nên lướt nhanh không được tính.
#[derive(Debug, Default)]
pub struct ReadTracker {
    pages: HashMap<Key, Page>,
    /// Trang đang nhìn thấy đủ rõ ở nhịp trước, không lặp.
    seen: Vec<Key>,
    /// Nhịp trước: đồng hồ và cửa sổ có focus không.
    last: Option<(u64, bool)>,
}

type Key = (DocId, PageIx);

#[derive(Clone, Copy, Debug, Default)]
struct Page {
    total_ms: u64,
    /// Phần của `total_ms` chưa phát ra.
    pending_ms: u64,
    read: bool,
    /// Vừa bị đánh dấu "chưa đọc" trong lúc đang xem: chờ rời trang rồi mới tính lại.
    wait_leave: bool,
}

impl ReadTracker {
    /// Nạp thời gian đã tích từ DB khi mở file. Nạp lại (mở file ở pane thứ hai) không làm mất phần chưa ghi.
    pub fn seed(&mut self, doc: DocId, page: PageIx, dwell_ms: u64) {
        let p = self.pages.entry((doc, page)).or_default();
        p.total_ms = p.total_ms.max(dwell_ms.saturating_add(p.pending_ms));
    }

    pub fn tick(&mut self, tick: &Tick<'_>) -> Vec<ReadEvent> {
        let mut events = Vec::new();
        let mut now_seen: Vec<(Key, &VisiblePage)> = Vec::new();
        for v in tick.visible {
            let key = (v.doc, v.page);
            let clear = v.page_frac >= READ_VISIBLE_FRAC || v.viewport_frac >= READ_VISIBLE_FRAC;
            if clear && !v.preview && now_seen.iter().all(|(k, _)| *k != key) {
                now_seen.push((key, v));
            }
        }

        // Rời trang: ghi nốt phần còn lại, và lần xem sau là một lần xem mới.
        for key in std::mem::take(&mut self.seen) {
            if now_seen.iter().all(|(k, _)| *k != key) {
                self.flush_page(key, &mut events);
                if let Some(p) = self.pages.get_mut(&key) {
                    p.wait_leave = false;
                }
            } else {
                self.seen.push(key);
            }
        }

        let add_ms = self.active_ms(tick);
        for (key, v) in &now_seen {
            let stayed = self.seen.contains(key);
            let p = self.pages.entry(*key).or_default();
            p.read |= v.already_read;
            if add_ms == 0 || !stayed || p.wait_leave {
                continue;
            }
            p.total_ms = p.total_ms.saturating_add(add_ms);
            p.pending_ms += add_ms;
            let became_read = !p.read && p.total_ms >= required_dwell_ms(v.word_count);
            p.read |= became_read;
            if became_read || p.pending_ms >= READ_FLUSH_MS {
                self.flush_page(*key, &mut events);
            }
            if became_read {
                let (doc, page) = *key;
                events.push(ReadEvent::PageBecameRead { doc, page });
            }
        }
        self.seen = now_seen.into_iter().map(|(key, _)| key).collect();
        self.last = Some((tick.now_ms, tick.window_focused));
        if !tick.window_focused {
            events.extend(self.flush());
        }
        events
    }

    /// Người dùng đánh dấu "chưa đọc": thời gian về 0, chỉ tự thành đã đọc sau một lần xem mới đủ lâu.
    /// Đang xem trang đó thì lần xem này không tính nữa; rời đi rồi quay lại mới tính.
    pub fn reset(&mut self, doc: DocId, page: PageIx) {
        let key = (doc, page);
        let wait_leave = self.seen.contains(&key);
        self.pages.insert(
            key,
            Page {
                wait_leave,
                ..Page::default()
            },
        );
    }

    /// Như [`Self::reset`], cho mọi trang đã theo dõi của một file.
    pub fn reset_file(&mut self, doc: DocId) {
        let pages: Vec<_> = self.pages.keys().filter(|k| k.0 == doc).copied().collect();
        for (doc, page) in pages {
            self.reset(doc, page);
        }
    }

    /// Phần thời gian chưa phát ra, gọi khi rời trang hoặc thoát app.
    pub fn flush(&mut self) -> Vec<ReadEvent> {
        let mut keys: Vec<Key> = (self.pages.iter())
            .filter(|(_, p)| p.pending_ms > 0)
            .map(|(key, _)| *key)
            .collect();
        keys.sort_unstable();
        let mut events = Vec::with_capacity(keys.len());
        for key in keys {
            self.flush_page(key, &mut events);
        }
        events
    }

    /// Thời gian xem chủ động từ nhịp trước tới nhịp này.
    fn active_ms(&self, tick: &Tick<'_>) -> u64 {
        let Some((last_ms, true)) = self.last else {
            return 0;
        };
        if !tick.window_focused {
            return 0;
        }
        let until = (tick.last_input_ms.saturating_add(READ_IDLE_MS)).min(tick.now_ms);
        until.saturating_sub(last_ms).min(READ_TICK_MAX_MS)
    }

    fn flush_page(&mut self, (doc, page): Key, events: &mut Vec<ReadEvent>) {
        if let Some(p) = self.pages.get_mut(&(doc, page)) {
            let add_ms = std::mem::take(&mut p.pending_ms);
            if add_ms > 0 {
                events.push(ReadEvent::Dwell { doc, page, add_ms });
            }
        }
    }
}

/// Thời gian cần để tính là đã đọc.
pub fn required_dwell_ms(word_count: Option<u32>) -> u64 {
    word_count.map_or(READ_UNKNOWN_MS, |words| {
        (u64::from(words) * 60_000 / READ_WORDS_PER_MIN).clamp(READ_MIN_MS, READ_MAX_MS)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: DocId = DocId(7);

    fn page(n: u32) -> VisiblePage {
        VisiblePage {
            doc: DOC,
            page: PageIx(n),
            page_frac: 1.0,
            viewport_frac: 1.0,
            word_count: Some(100),
            already_read: false,
            preview: false,
        }
    }

    /// Đồng hồ giả: mỗi nhịp 1 giây, người dùng vẫn thao tác.
    #[derive(Default)]
    struct Clock {
        tracker: ReadTracker,
        now: u64,
        last_input: u64,
        idle: bool,
        blurred: bool,
        dwell: u64,
        read: Vec<PageIx>,
    }

    impl Clock {
        fn step(&mut self, ms: u64, visible: &[VisiblePage]) -> Vec<ReadEvent> {
            self.now += ms;
            if !self.idle {
                self.last_input = self.now;
            }
            let events = self.tracker.tick(&Tick {
                now_ms: self.now,
                window_focused: !self.blurred,
                last_input_ms: self.last_input,
                visible,
            });
            self.note(&events);
            events
        }

        fn note(&mut self, events: &[ReadEvent]) {
            for e in events {
                match e {
                    ReadEvent::Dwell { add_ms, .. } => self.dwell += add_ms,
                    ReadEvent::PageBecameRead { page, .. } | ReadEvent::PageHeard { page, .. } => {
                        self.read.push(*page)
                    }
                }
            }
        }

        /// Xem `secs` giây kể từ nhịp đầu tiên thấy trang.
        fn watch(&mut self, secs: u64, visible: &[VisiblePage]) {
            self.step(1000, visible);
            for _ in 0..secs {
                self.step(1000, visible);
            }
        }

        fn total(&mut self) -> u64 {
            let rest = self.tracker.flush();
            self.note(&rest);
            self.dwell
        }
    }

    #[test]
    fn thresholds() {
        for (words, ms) in [
            (Some(0), 8_000),
            (Some(80), 8_000),
            (Some(300), 30_000),
            (Some(599), 59_900),
            (Some(5_000), 60_000),
            (Some(u32::MAX), 60_000),
            (None, 30_000),
        ] {
            assert_eq!(required_dwell_ms(words), ms, "{words:?}");
        }
    }

    #[test]
    fn read_once_after_enough_time() {
        let mut c = Clock::default();
        c.watch(9, &[page(0)]);
        assert_eq!(c.read, []);
        // Mốc 10 giây (100 chữ): thời gian ghi trước, rồi mới báo đã đọc
        let events = c.step(1000, &[page(0)]);
        assert_eq!(
            events,
            [
                ReadEvent::Dwell {
                    doc: DOC,
                    page: PageIx(0),
                    add_ms: 5_000
                },
                ReadEvent::PageBecameRead {
                    doc: DOC,
                    page: PageIx(0)
                },
            ]
        );
        // View chưa kịp nạp `already_read` cũng không báo lại
        c.watch(100, &[page(0)]);
        c.watch(3, &[page(1)]);
        c.watch(100, &[page(0)]);
        assert_eq!(c.read, [PageIx(0)]);
    }

    #[test]
    fn total_adds_up_over_visits() {
        let mut c = Clock::default();
        c.watch(6, &[page(0)]);
        c.watch(3, &[page(1)]);
        c.watch(3, &[page(0)]);
        assert_eq!(c.read, []);
        c.step(1000, &[page(0)]);
        assert_eq!(c.read, [PageIx(0)]);
        assert_eq!(c.total(), 13_000);
    }

    #[test]
    fn visible_enough() {
        for (page_frac, viewport_frac, counts) in [
            (0.5, 0.1, true),
            (0.1, 0.5, true),
            (0.49, 0.49, false),
            (f32::NAN, f32::NAN, false),
        ] {
            let mut c = Clock::default();
            c.watch(
                10,
                &[VisiblePage {
                    page_frac,
                    viewport_frac,
                    ..page(0)
                }],
            );
            assert_eq!(
                c.read.len(),
                usize::from(counts),
                "{page_frac} {viewport_frac}"
            );
        }
    }

    #[test]
    fn both_panes_count_but_one_page_counts_once() {
        let other = VisiblePage {
            doc: DocId(8),
            ..page(3)
        };
        let mut c = Clock::default();
        c.watch(10, &[page(0), other]);
        assert_eq!(c.read, [PageIx(0), PageIx(3)]);

        // Cùng một trang ở hai pane: thời gian không nhân đôi
        let mut c = Clock::default();
        c.watch(9, &[page(0), page(0)]);
        assert_eq!(c.read, []);
        assert_eq!(c.total(), 9_000);
    }

    #[test]
    fn skimming_does_not_count() {
        let mut c = Clock::default();
        for n in 0..200 {
            c.step(1000, &[page(n % 20)]);
        }
        assert_eq!(c.read, []);
        assert_eq!(c.total(), 0);
    }

    #[test]
    fn preview_does_not_count_until_entered() {
        let preview = VisiblePage {
            preview: true,
            ..page(0)
        };
        let mut c = Clock::default();
        c.watch(60, &[preview]);
        assert_eq!(c.total(), 0);
        // Vừa `Enter`: tính từ lúc này
        c.watch(9, &[page(0)]);
        assert_eq!(c.read, []);
        c.step(1000, &[page(0)]);
        assert_eq!(c.read, [PageIx(0)]);
        // Một pane xem trước, pane kia đang đọc thật
        let mut c = Clock::default();
        c.watch(10, &[preview, page(0)]);
        assert_eq!(c.read, [PageIx(0)]);
    }

    #[test]
    fn stops_without_focus() {
        let mut c = Clock::default();
        c.watch(6, &[page(0)]);
        c.blurred = true;
        c.watch(100, &[page(0)]);
        assert_eq!(c.dwell, 6_000, "mất focus thì ghi ngay phần còn lại");
        c.blurred = false;
        c.watch(3, &[page(0)]);
        assert_eq!((c.read.len(), c.total()), (0, 9_000));
        c.step(1000, &[page(0)]);
        assert_eq!(c.read, [PageIx(0)]);
    }

    #[test]
    fn stops_after_a_minute_idle() {
        let long = VisiblePage {
            word_count: Some(100_000),
            ..page(0)
        };
        let mut c = Clock::default();
        c.step(1000, &[long]);
        c.idle = true;
        c.watch(300, &[long]);
        assert_eq!(c.total(), 60_000);
        c.idle = false;
        c.watch(4, &[long]);
        assert_eq!(c.total(), 65_000);
    }

    #[test]
    fn long_gap_is_not_reading() {
        let mut c = Clock::default();
        c.watch(1, &[page(0)]);
        // Máy ngủ một giờ rồi người dùng chạm chuột
        c.step(3_600_000, &[page(0)]);
        assert_eq!(c.read, []);
        assert_eq!(c.total(), 1_000 + READ_TICK_MAX_MS);
        // Đồng hồ không được lùi, nhưng lùi thì cũng không cộng bậy
        c.now -= 1_800_000;
        c.step(0, &[page(0)]);
        assert_eq!(c.total(), 1_000 + READ_TICK_MAX_MS);
    }

    #[test]
    fn waits_for_ocr() {
        let pending = VisiblePage {
            word_count: None,
            ..page(0)
        };
        let mut c = Clock::default();
        c.watch(29, &[pending]);
        assert_eq!(c.read, []);
        c.step(1000, &[pending]);
        assert_eq!(c.read, [PageIx(0)]);
        // OCR xong giữa chừng thì áp ngưỡng theo số chữ ngay
        let mut c = Clock::default();
        c.watch(15, &[pending]);
        c.step(1000, &[page(0)]);
        assert_eq!(c.read, [PageIx(0)]);
    }

    #[test]
    fn writes_every_five_seconds_and_on_leave() {
        let long = VisiblePage {
            word_count: Some(600),
            ..page(0)
        };
        let mut c = Clock::default();
        c.watch(4, &[long]);
        assert_eq!(c.dwell, 0);
        c.step(1000, &[long]);
        assert_eq!(c.dwell, 5_000);
        c.step(1000, &[long]);
        let left = c.step(1000, &[page(1)]);
        assert_eq!(
            left,
            [ReadEvent::Dwell {
                doc: DOC,
                page: PageIx(0),
                add_ms: 1_000
            }]
        );
        assert_eq!(c.tracker.flush(), []);
    }

    #[test]
    fn seeded_time_counts() {
        let mut c = Clock::default();
        c.tracker.seed(DOC, PageIx(0), 7_000);
        c.watch(2, &[page(0)]);
        assert_eq!(c.read, []);
        // Mở file lần nữa ở pane kia: DB chưa có 2 giây vừa rồi
        c.tracker.seed(DOC, PageIx(0), 7_000);
        c.step(1000, &[page(0)]);
        assert_eq!(c.read, [PageIx(0)]);
        assert_eq!(c.total(), 3_000);
        // Đủ thời gian từ trước nhưng chỉ báo khi đang xem
        c.tracker.seed(DOC, PageIx(5), 60_000);
        c.step(1000, &[page(5)]);
        assert_eq!(c.read.len(), 1);
        c.step(1000, &[page(5)]);
        assert_eq!(c.read, [PageIx(0), PageIx(5)]);
    }

    #[test]
    fn already_read_pages_only_add_time() {
        let done = VisiblePage {
            already_read: true,
            ..page(0)
        };
        let mut c = Clock::default();
        c.watch(60, &[done]);
        assert_eq!(c.read, []);
        assert_eq!(c.total(), 60_000);
    }

    #[test]
    fn marked_unread_needs_a_new_visit() {
        let mut c = Clock::default();
        c.watch(12, &[page(0)]);
        assert_eq!(c.read.len(), 1);
        c.tracker.reset(DOC, PageIx(0));
        assert_eq!(c.tracker.flush(), [], "phần chưa ghi cũng bỏ");
        // Vẫn ngồi ở trang đó: không tự đổi lại
        c.watch(120, &[page(0)]);
        assert_eq!(c.read.len(), 1);
        c.step(1000, &[page(1)]);
        c.watch(9, &[page(0)]);
        assert_eq!(c.read.len(), 1);
        c.step(1000, &[page(0)]);
        assert_eq!(c.read.len(), 2);

        // Đánh dấu từ xa (sidebar): lần xem kế tiếp là lần mới
        c.step(1000, &[page(1)]);
        c.tracker.reset(DOC, PageIx(0));
        c.watch(10, &[page(0)]);
        assert_eq!(c.read.len(), 3);
    }
}
