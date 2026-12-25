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
    /// [`PdfItem::link`](crate::service::PdfItem::link): file thay bằng bản mới thì ảnh cũ không còn đúng.
    pub link: [u8; 8],
    pub page: PageIx,
    /// Bề rộng cả trang, theo pixel thiết bị.
    pub width: u32,
    pub paper: PaperTheme,
}

struct Cached {
    image: Arc<RenderImage>,
    used: u64,
}

pub struct PageCache {
    /// Không giữ trang rỗng.
    pages: HashMap<Key, BTreeMap<u32, Cached>>,
    bytes: usize,
    clock: u64,
    limit: usize,
}

impl PageCache {
    pub fn new(limit: usize) -> Self {
        Self {
            pages: HashMap::new(),
            bytes: 0,
            clock: 0,
            limit,
        }
    }

    /// Thêm dải vừa vẽ, trả về ảnh bị loại để bên gọi trả texture. Dải đã có thì giữ bản cũ: nó đang nằm trên GPU.
    #[must_use]
    pub fn insert(&mut self, key: Key, strips: Vec<PageStrip>) -> Vec<Arc<RenderImage>> {
        if strips.is_empty() {
            return Vec::new();
        }
        self.clock += 1;
        let page = self.pages.entry(key).or_default();
        for strip in strips {
            page.entry(strip.index).or_insert_with(|| {
                self.bytes += bytes(&strip.image);
                Cached {
                    image: strip.image,
                    used: self.clock,
                }
            });
        }
        let mut dropped = Vec::new();
        while self.bytes > self.limit {
            // Dải vừa thêm luôn ở lại, kể cả khi một mình chúng vượt trần.
            let oldest = self
                .pages
                .iter()
                .flat_map(|(key, page)| page.iter().map(|(index, c)| (c.used, *key, *index)))
                .filter(|(used, ..)| *used < self.clock)
                .min_by_key(|(used, ..)| *used);
            let Some((_, key, index)) = oldest else {
                break;
            };
            dropped.extend(self.remove(key, index));
        }
        dropped
    }

    fn remove(&mut self, key: Key, index: u32) -> Option<Arc<RenderImage>> {
        let page = self.pages.get_mut(&key)?;
        let gone = page.remove(&index)?;
        if page.is_empty() {
            self.pages.remove(&key);
        }
        self.bytes -= bytes(&gone.image);
        Some(gone.image)
    }

    pub fn has(&self, key: Key, strip: u32) -> bool {
        self.pages.get(&key).is_some_and(|p| p.contains_key(&strip))
    }

    pub fn strips(&self, key: Key) -> Vec<PageStrip> {
        let page = self.pages.get(&key).into_iter().flatten();
        page.map(|(index, c)| PageStrip {
            index: *index,
            image: c.image.clone(),
        })
        .collect()
    }

    /// Dải vừa được vẽ lên màn hình.
    pub fn touch(&mut self, key: Key, strip: u32) {
        self.clock += 1;
        if let Some(cached) = self.pages.get_mut(&key).and_then(|p| p.get_mut(&strip)) {
            cached.used = self.clock;
        }
    }

    /// Bản khác của cùng trang, để phóng tạm trong lúc chờ: ưu tiên đúng màu trang, rồi cỡ gần nhất.
    pub fn stand_in(&self, key: Key) -> Option<Key> {
        self.pages
            .keys()
            .filter(|k| (k.doc, k.link, k.page) == (key.doc, key.link, key.page) && **k != key)
            .min_by_key(|k| (k.paper != key.paper, k.width.abs_diff(key.width)))
            .copied()
    }
}

fn bytes(image: &RenderImage) -> usize {
    image.as_bytes(0).map_or(0, <[u8]>::len)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(page: u32) -> Key {
        Key {
            doc: DocId(1),
            link: [1; 8],
            page: PageIx(page),
            width: 1,
            paper: PaperTheme::Original,
        }
    }

    /// Mỗi dải 4 byte.
    fn strip(index: u32) -> PageStrip {
        let frame = image::Frame::new(image::RgbaImage::new(1, 1));
        PageStrip {
            index,
            image: Arc::new(RenderImage::new(vec![frame])),
        }
    }

    #[test]
    fn evicts_strips_not_seen_lately_one_by_one() {
        let mut cache = PageCache::new(16);
        let first = (0..3).map(strip).collect();
        assert!(cache.insert(key(0), first).is_empty());
        assert!(cache.insert(key(1), vec![strip(0)]).is_empty());
        cache.touch(key(0), 0);
        assert_eq!(cache.insert(key(1), vec![strip(1), strip(2)]).len(), 2);
        // Dải đang nhìn ở lại, hai dải cùng trang đã khuất thì đi.
        let left = |page| (0..3).filter(|i| cache.has(key(page), *i)).count();
        assert!(cache.has(key(0), 0));
        assert_eq!((left(0), left(1)), (1, 3));
    }

    #[test]
    fn keeps_the_copy_already_on_screen() {
        let mut cache = PageCache::new(16);
        let old = strip(0);
        assert!(cache.insert(key(0), vec![old.clone()]).is_empty());
        assert!(cache.insert(key(0), vec![strip(0), strip(1)]).is_empty());
        assert!(Arc::ptr_eq(&cache.strips(key(0))[0].image, &old.image));
        assert_eq!(cache.bytes, 8);
    }

    #[test]
    fn new_strips_stay_even_over_the_limit() {
        let mut cache = PageCache::new(4);
        assert!(cache.insert(key(0), vec![strip(0), strip(1)]).is_empty());
        assert_eq!(cache.insert(key(1), vec![strip(0)]).len(), 2);
        assert_eq!(cache.stand_in(key(0)), None);
    }
}
