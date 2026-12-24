//! Ảnh trang đã vẽ, dùng chung cho mọi tab PDF: LRU theo byte (07 mục 7.1).

use super::source::PageStrip;
use crate::service::PaperTheme;
use gpui::RenderImage;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use zbook_core::{DocId, PageIx};

pub const LIMIT: usize = 256 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub doc: DocId,
    pub page: PageIx,
    /// Bề rộng cả trang, theo pixel thiết bị.
    pub width: u32,
    pub paper: PaperTheme,
}

#[derive(Default)]
struct Entry {
    strips: BTreeMap<u32, Arc<RenderImage>>,
    bytes: usize,
    used: u64,
}

pub struct PageCache {
    entries: HashMap<Key, Entry>,
    bytes: usize,
    clock: u64,
    limit: usize,
}

impl PageCache {
    pub fn new(limit: usize) -> Self {
        Self {
            entries: HashMap::new(),
            bytes: 0,
            clock: 0,
            limit,
        }
    }

    /// Thêm dải vừa vẽ, trả về ảnh bị loại để bên gọi trả texture.
    #[must_use]
    pub fn insert(&mut self, key: Key, strips: Vec<PageStrip>) -> Vec<Arc<RenderImage>> {
        self.clock += 1;
        let entry = self.entries.entry(key).or_default();
        entry.used = self.clock;
        let mut dropped = Vec::new();
        for strip in strips {
            let size = bytes(&strip.image);
            entry.bytes += size;
            self.bytes += size;
            if let Some(old) = entry.strips.insert(strip.index, strip.image) {
                let size = bytes(&old);
                entry.bytes -= size;
                self.bytes -= size;
                dropped.push(old);
            }
        }
        while self.bytes > self.limit {
            // Trang vừa vẽ luôn ở lại, kể cả khi một mình nó vượt trần.
            let oldest = self
                .entries
                .iter()
                .filter(|(k, _)| **k != key)
                .min_by_key(|(_, e)| e.used)
                .map(|(k, _)| *k);
            let Some(entry) = oldest.and_then(|k| self.entries.remove(&k)) else {
                break;
            };
            self.bytes -= entry.bytes;
            dropped.extend(entry.strips.into_values());
        }
        dropped
    }

    pub fn has(&self, key: Key, strip: u32) -> bool {
        self.entries
            .get(&key)
            .is_some_and(|e| e.strips.contains_key(&strip))
    }

    pub fn strips(&mut self, key: Key) -> Vec<PageStrip> {
        self.clock += 1;
        let Some(entry) = self.entries.get_mut(&key) else {
            return Vec::new();
        };
        entry.used = self.clock;
        entry
            .strips
            .iter()
            .map(|(index, image)| PageStrip {
                index: *index,
                image: image.clone(),
            })
            .collect()
    }

    /// Bản khác của cùng trang, để phóng tạm trong lúc chờ: ưu tiên đúng màu trang, rồi cỡ gần nhất.
    pub fn stand_in(&self, key: Key) -> Option<Key> {
        self.entries
            .keys()
            .filter(|k| k.doc == key.doc && k.page == key.page && **k != key)
            .min_by_key(|k| (k.paper != key.paper, k.width.abs_diff(key.width)))
            .copied()
    }
}

fn bytes(image: &RenderImage) -> usize {
    image.as_bytes(0).map_or(0, <[u8]>::len)
}
