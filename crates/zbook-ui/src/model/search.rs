//! Tìm trong nội dung (07 mục 6, docs/ui/search.md): hợp đồng dữ liệu, và mối nối giữa bảng tìm với nội dung pane.

use crate::service::ItemId;
use gpui::{Context, EventEmitter, SharedString};
use std::collections::HashMap;
use std::ops::Range;
use zbook_core::anchor::{LinkTarget, TextPos};
use zbook_core::query::{Hit, Query, snippet};
use zbook_core::tuning::SNIPPET_CHARS;
use zbook_core::workspace::TabId;
use zbook_core::{DocId, PageIx, ProjectId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KindFilter {
    #[default]
    All,
    Pdf,
    Note,
}

impl KindFilter {
    pub fn takes(self, item: ItemId) -> bool {
        match self {
            Self::All => true,
            Self::Pdf => item.is_pdf(),
            Self::Note => !item.is_pdf(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchScope {
    File(ItemId),
    #[default]
    Project,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchStep {
    /// Sau mỗi phím: chưa xếp hạng (S1).
    First,
    /// Khi ngừng gõ: xếp hạng, đếm đủ, thêm nhóm "Có đủ các từ" (S2 và S3).
    Ranked,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SearchRequest {
    pub project: ProjectId,
    pub query: Query,
    pub kind: KindFilter,
    pub scope: SearchScope,
    pub step: SearchStep,
}

/// Một chỗ khớp.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchHit {
    /// Ghi chú thì không có trang.
    pub page: Option<PageIx>,
    /// Vị trí ký tự của chỗ khớp trong chữ của trang hoặc ghi chú.
    pub at: u32,
    /// Mục chứa chỗ khớp, chỉ có ở ghi chú.
    pub heading: Option<SharedString>,
    pub text: SharedString,
    /// Khoảng byte trong `text` cần tô.
    pub marks: Vec<Range<usize>>,
    /// Trang OCR mờ.
    pub blurry: bool,
}

impl SearchHit {
    pub fn place(&self) -> HitPos {
        HitPos {
            page: self.page,
            at: self.at,
        }
    }
}

/// Chỗ khớp không kèm đoạn trích: một file dài có thể có hàng trăm nghìn chỗ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitPos {
    pub page: Option<PageIx>,
    pub at: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HitGroup {
    pub project: ProjectId,
    pub project_name: SharedString,
    pub item: ItemId,
    pub title: SharedString,
    /// Trang có đủ các từ nhưng không thành cụm. Các nhóm này đứng sau mọi nhóm khớp cụm.
    pub all_terms: bool,
    /// Tổng số kết quả. PDF: mỗi trang khớp một kết quả; ghi chú: mỗi chỗ khớp một kết quả. Có thể nhiều hơn `hits`.
    pub total: u32,
    pub hits: Vec<SearchHit>,
}

impl HitGroup {
    pub fn key(&self) -> GroupKey {
        (self.item, self.all_terms)
    }

    pub fn has(&self, hit: &SearchHit) -> bool {
        (self.hits.iter()).any(|h| (h.page, h.at) == (hit.page, hit.at))
    }
}

pub type GroupKey = (ItemId, bool);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchResults {
    pub groups: Vec<HitGroup>,
    /// Số chỗ khớp ở loại file đang bị lọc bỏ.
    pub filtered_out: u32,
    /// Trang trong phạm vi còn chờ nhận dạng.
    pub pending_pages: u32,
    /// Trang trong phạm vi không nhận dạng được chữ.
    pub failed: Vec<(DocId, PageIx)>,
    /// Chỉ mục đang được dựng lại.
    pub rebuilding: bool,
}

impl SearchResults {
    /// Có kết quả nhưng không có đúng cụm.
    pub fn loose(&self) -> bool {
        !self.groups.is_empty() && self.groups.iter().all(|g| g.all_terms)
    }

    /// Số chỗ (hoặc trang khi [`Self::loose`]) và số tài liệu.
    pub fn totals(&self) -> (u32, usize) {
        let loose = self.loose();
        let shown = || self.groups.iter().filter(|g| g.all_terms == loose);
        (shown().map(|g| g.total).sum(), shown().count())
    }

    /// Nhận kết quả mới khi người dùng đã chọn một mục: chỗ cũ giữ nguyên thứ tự, chỗ mới vào cuối (07 mục 6.4).
    /// Trả về các chỗ mới.
    pub fn extend(&mut self, next: Self) -> Vec<HitAt> {
        let mut added = Vec::new();
        let mut found = next.groups;
        for old in &mut self.groups {
            let Some(at) = found.iter().position(|g| g.key() == old.key()) else {
                continue;
            };
            let new = found.remove(at);
            for hit in new.hits {
                if !old.has(&hit) {
                    added.push(HitAt::new(old.key(), &hit));
                    old.hits.push(hit);
                }
            }
            old.total = new.total.max(old.hits.len() as u32);
        }
        for group in &found {
            added.extend(group.hits.iter().map(|h| HitAt::new(group.key(), h)));
        }
        self.groups.extend(found);
        // Nhóm khớp cụm vẫn đứng trước; sắp xếp ổn định nên thứ tự trong mỗi phần không đổi
        self.groups.sort_by_key(|g| g.all_terms);
        self.filtered_out = next.filtered_out;
        self.pending_pages = next.pending_pages;
        self.failed = next.failed;
        self.rebuilding = next.rebuilding;
        added
    }
}

/// Một chỗ khớp, không phụ thuộc thứ tự trong danh sách (07 mục 6.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HitAt {
    pub group: GroupKey,
    pub page: Option<PageIx>,
    pub at: u32,
}

impl HitAt {
    pub fn new(group: GroupKey, hit: &SearchHit) -> Self {
        Self {
            group,
            page: hit.page,
            at: hit.at,
        }
    }
}

/// Dựng một hàng kết quả từ chỗ khớp `focus` trong `hits`.
pub fn search_hit(text: &str, hits: &[Hit], focus: usize, page: Option<PageIx>) -> SearchHit {
    let cut = snippet(text, hits, focus, SNIPPET_CHARS);
    let mut bytes: Vec<usize> = cut.text.char_indices().map(|(at, _)| at).collect();
    bytes.push(cut.text.len());
    let byte = |at: u32| bytes[(at as usize).min(bytes.len() - 1)];
    SearchHit {
        page,
        at: hits.get(focus).map_or(0, |h| h.range.start),
        heading: None,
        marks: cut
            .marks
            .iter()
            .map(|m| byte(m.start)..byte(m.end))
            .collect(),
        text: cut.text.into(),
        blurry: false,
    }
}

/// Một trích dẫn trong ghi chú.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuotePlace {
    pub link: LinkTarget,
    /// Dòng của liên kết lúc lưu lần cuối, đếm từ 0. Chữ có thể đã đổi từ đó nên chỉ để chọn chỗ gần nhất.
    pub line: u32,
}

/// Chỗ nội dung của một tab phải nhảy tới và tô.
#[derive(Clone, Debug, PartialEq)]
pub struct Reveal {
    pub tab: TabId,
    pub page: Option<PageIx>,
    pub at: u32,
    /// Rỗng: chỉ nhảy, không tô.
    pub query: Query,
    /// Phần của trang nằm trên mép vùng nhìn, khi quay về chỗ đang đọc.
    pub y: Option<f32>,
    /// Đoạn đã trích vào ghi chú: tới đó và sáng viền một lúc.
    pub passage: Option<(TextPos, TextPos)>,
    /// Trích dẫn trong ghi chú: tới đó và sáng viền một lúc.
    pub quote: Option<QuotePlace>,
    /// Tăng mỗi lần, để bấm lại đúng chỗ cũ vẫn nhảy tới.
    pub seq: u64,
}

/// Kết quả ở project khác, chờ project đó mở xong.
#[derive(Clone, Debug, PartialEq)]
pub struct Waiting {
    pub project: ProjectId,
    pub item: ItemId,
    pub hit: SearchHit,
    pub query: Query,
}

/// Mối nối giữa bảng tìm và nội dung pane. Nội dung đọc [`Search::reveal_in`] khi dựng và mỗi khi entity này báo đổi.
#[derive(Default)]
pub struct Search {
    reveals: Vec<Reveal>,
    /// Tab đang xem trước: chưa tính vào tiến độ đọc.
    preview: Option<TabId>,
    seq: u64,
    pub waiting: Option<Waiting>,
    /// Chữ đang chọn trong nội dung của một tab, để `Ctrl+Shift+F` điền sẵn. Nội dung tự cập nhật.
    selections: HashMap<TabId, SharedString>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchEvent {
    /// Về chỗ đang đọc trước lần xem trước đầu tiên.
    Restore(TabId),
    /// Người dùng ở lại chỗ mới: quên chỗ cũ. Nội dung cũng gọi [`Search::commit`] khi người dùng cuộn
    /// hoặc lật trang trong lúc xem trước.
    Commit(TabId),
}

impl EventEmitter<SearchEvent> for Search {}

impl Search {
    pub fn reveal_in(&self, tab: TabId) -> Option<&Reveal> {
        self.reveals.iter().find(|r| r.tab == tab)
    }

    pub fn previewing(&self, tab: TabId) -> bool {
        self.preview == Some(tab)
    }

    /// Nội dung báo chữ đang chọn; `None` khi bỏ chọn.
    pub fn select(&mut self, tab: TabId, text: Option<SharedString>) {
        match text {
            Some(text) => self.selections.insert(tab, text),
            None => self.selections.remove(&tab),
        };
    }

    pub fn selected_in(&self, tab: TabId) -> Option<&SharedString> {
        let text = self.selections.get(&tab)?;
        (!text.trim().is_empty()).then_some(text)
    }

    /// Nhảy tới một chỗ khớp và tô.
    pub fn reveal(
        &mut self,
        tab: TabId,
        query: Query,
        place: HitPos,
        preview: bool,
        cx: &mut Context<Self>,
    ) {
        self.push(tab, place.page, place.at, query, None);
        self.preview = preview.then_some(tab);
        cx.notify();
    }

    /// Nhảy tới một trang, không tô gì.
    pub fn jump(
        &mut self,
        tab: TabId,
        page: Option<PageIx>,
        y: Option<f32>,
        cx: &mut Context<Self>,
    ) {
        self.push(tab, page, 0, Query::parse(""), y);
        self.commit(tab, cx);
    }

    /// Tới một đoạn đã trích. Đang thấy đoạn đó rồi thì chỉ sáng viền.
    pub fn show_passage(
        &mut self,
        tab: TabId,
        passage: (TextPos, TextPos),
        cx: &mut Context<Self>,
    ) {
        self.push(
            tab,
            Some(passage.0.page),
            passage.0.ch,
            Query::parse(""),
            None,
        );
        if let Some(reveal) = self.reveals.last_mut() {
            reveal.passage = Some(passage);
        }
        self.commit(tab, cx);
    }

    /// Tới một trích dẫn trong ghi chú, tương tự.
    pub fn show_quote(&mut self, tab: TabId, quote: QuotePlace, cx: &mut Context<Self>) {
        self.push(tab, None, 0, Query::parse(""), None);
        if let Some(reveal) = self.reveals.last_mut() {
            reveal.quote = Some(quote);
        }
        self.commit(tab, cx);
    }

    fn push(&mut self, tab: TabId, page: Option<PageIx>, at: u32, query: Query, y: Option<f32>) {
        self.seq += 1;
        self.reveals.retain(|r| r.tab != tab);
        self.reveals.push(Reveal {
            tab,
            page,
            at,
            query,
            y,
            passage: None,
            quote: None,
            seq: self.seq,
        });
    }

    /// Bỏ dấu tô của một tab, ở lại chỗ đang xem.
    pub fn hide(&mut self, tab: TabId, cx: &mut Context<Self>) {
        self.reveals.retain(|r| r.tab != tab);
        cx.notify();
    }

    pub fn restore(&mut self, tab: TabId, cx: &mut Context<Self>) {
        self.reveals.retain(|r| r.tab != tab);
        self.preview = None;
        cx.emit(SearchEvent::Restore(tab));
        cx.notify();
    }

    pub fn commit(&mut self, tab: TabId, cx: &mut Context<Self>) {
        self.preview = None;
        cx.emit(SearchEvent::Commit(tab));
        cx.notify();
    }

    /// Sang project khác: `TabId` đánh số lại từ đầu. `waiting` ở lại để tới đúng chỗ.
    pub fn leave_project(&mut self, cx: &mut Context<Self>) {
        self.selections.clear();
        self.clear(cx);
    }

    /// Đóng bảng tìm: mọi dấu tô biến mất.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.reveals.clear();
        self.preview = None;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbook_core::DocId;

    fn hit(page: u32) -> SearchHit {
        SearchHit {
            page: Some(PageIx(page)),
            at: 0,
            heading: None,
            text: "".into(),
            marks: Vec::new(),
            blurry: false,
        }
    }

    fn group(doc: i64, all_terms: bool, pages: &[u32]) -> HitGroup {
        HitGroup {
            project: ProjectId(1),
            project_name: "".into(),
            item: ItemId::Pdf(DocId(doc)),
            title: "".into(),
            all_terms,
            total: pages.len() as u32,
            hits: pages.iter().map(|p| hit(*p)).collect(),
        }
    }

    fn results(groups: Vec<HitGroup>) -> SearchResults {
        SearchResults {
            groups,
            ..Default::default()
        }
    }

    #[test]
    fn late_results_never_reorder_what_is_on_screen() {
        let mut shown = results(vec![group(1, false, &[5, 3]), group(2, true, &[1])]);
        shown.extend(results(vec![
            group(3, false, &[9]),
            group(1, false, &[3, 4, 5]),
        ]));
        let order: Vec<_> = (shown.groups.iter())
            .map(|g| (g.item, g.hits.iter().map(|h| h.page.unwrap().0).collect()))
            .collect::<Vec<(ItemId, Vec<u32>)>>();
        assert_eq!(
            order,
            [
                (ItemId::Pdf(DocId(1)), vec![5, 3, 4]),
                (ItemId::Pdf(DocId(3)), vec![9]),
                (ItemId::Pdf(DocId(2)), vec![1]),
            ]
        );
    }

    #[test]
    fn totals_count_pages_only_when_no_phrase_matched() {
        let mixed = results(vec![group(1, false, &[5, 3]), group(2, true, &[1])]);
        assert_eq!((mixed.loose(), mixed.totals()), (false, (2, 1)));
        let loose = results(vec![group(2, true, &[1])]);
        assert_eq!((loose.loose(), loose.totals()), (true, (1, 1)));
    }

    #[test]
    fn marks_are_byte_ranges_of_the_accented_text() {
        let text = "Tính kỳ vọng có điều kiện của X";
        let hits = Query::parse("ky vong").find_in(text);
        let hit = search_hit(text, &hits, 0, None);
        assert_eq!(&hit.text[hit.marks[0].clone()], "kỳ vọng");
    }
}
