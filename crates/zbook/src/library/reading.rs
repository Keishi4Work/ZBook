//! Tìm kiếm, tiến độ đọc và đoạn còn vướng trên kho thật. Hàm thuần nhận kết nối; [`super`] chọn luồng chạy.
//!
//! PDF: mỗi trang khớp là một kết quả, nhảy tới chỗ khớp nhất của trang. Ghi chú: mỗi chỗ khớp là một kết quả.

use gpui::SharedString;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use zbook_core::anchor::{LinkTarget, TextPos, resolve};
use zbook_core::query::{Hit, Query};
use zbook_core::reading::ReadEvent;
use zbook_core::tuning::{OCR_BLURRY_BELOW, SEARCH_FIRST_LIMIT, SEARCH_PER_DOC};
use zbook_core::{DocId, NoteId, PageIx, ProjectId};
use zbook_pdf::OutlineItem;
use zbook_store::index::{self, Match};
use zbook_store::page::{self, DocTexts, PageState, TextSource};
use zbook_store::progress::{self, ReadSource};
use zbook_store::search::{self, NoteHit};
use zbook_store::{Connection, Fts5, PageHit, Result, Scope, doc, note, passage, project};
use zbook_ui::model::progress::{Chapter, Passage, ProgressData};
use zbook_ui::model::search::{
    GroupKey, HitGroup, HitPos, SearchHit, SearchRequest, SearchResults, SearchScope, SearchStep,
    search_hit,
};
use zbook_ui::service::{ItemId, Mark, PageMark, StuckMark};

/// Số ghi chú khớp tối đa mỗi lần tìm.
const NOTES_MAX: usize = 200;

// --- Tìm ---

pub fn search(c: &Connection, request: &SearchRequest) -> Result<SearchResults> {
    let places = Places::new(c, request)?;
    let mut found = Found {
        c,
        request,
        places: &places,
        rows_left: SEARCH_FIRST_LIMIT,
        filtered_out: 0,
        groups: Vec::new(),
    };
    let phrases = found.phrases()?;
    if request.step == SearchStep::Ranked && search::wants_all_terms(&request.query, phrases) {
        found.all_terms()?;
    }
    let (groups, filtered_out) = (found.groups, found.filtered_out);
    let mut pending_pages = 0;
    let mut counted = HashSet::new();
    for project in &places.projects {
        for (doc, n) in page::counts_in_project(c, project.0)? {
            if places.items.contains_key(&ItemId::Pdf(doc)) && counted.insert(doc) {
                pending_pages += n.pending + n.need_ocr;
            }
        }
    }
    let mut failed = page::queue(c, PageState::Failed)?;
    failed.retain(|(doc, _)| places.items.contains_key(&ItemId::Pdf(*doc)));
    Ok(SearchResults {
        groups,
        filtered_out,
        pending_pages,
        failed,
        rebuilding: index::rebuild_pending(c)?,
    })
}

/// Các kết quả tiếp theo của một nhóm, nối đúng thứ tự `hits` của [`search`].
pub fn search_more(
    c: &Connection,
    request: &SearchRequest,
    (item, all_terms): GroupKey,
    offset: usize,
) -> Result<Vec<SearchHit>> {
    let query = &request.query;
    let how = if all_terms {
        Match::AllTerms
    } else {
        Match::Phrase
    };
    match item {
        ItemId::Pdf(doc) => {
            let pages = search::more(&Fts5(c), query, how, doc, offset, i32::MAX as usize)?;
            page_hits(c, query, &pages)
        }
        ItemId::Note(id) => {
            let notes = search::notes(c, query, how, Scope::All, Some(id), 1)?;
            let hits = notes.iter().flat_map(|n| note_hits(n, how));
            Ok(hits.skip(offset).collect())
        }
    }
}

/// Mọi chỗ khớp cụm trên các trang này theo thứ tự đọc, cho `Ctrl+F`.
pub fn find_on_pages(
    c: &Connection,
    doc: DocId,
    pages: &[PageIx],
    query: &Query,
) -> Result<Vec<HitPos>> {
    let mut out = Vec::new();
    for &page in pages {
        if let Some(text) = page::text(c, doc, page)? {
            let hits = query.find_in(&text.text).into_iter();
            out.extend(hits.map(|h| HitPos {
                page: Some(page),
                at: h.range.start,
            }));
        }
    }
    Ok(out)
}

/// Như [`find_on_pages`], cho ghi chú.
pub fn find_in_note(c: &Connection, id: NoteId, query: &Query) -> Result<Vec<HitPos>> {
    let notes = search::notes(c, query, Match::Phrase, Scope::All, Some(id), 1)?;
    let hits = notes.into_iter().flat_map(|n| n.hits);
    Ok(hits
        .map(|h| HitPos {
            page: None,
            at: h.range.start,
        })
        .collect())
}

/// Các file trong phạm vi tìm, mỗi file một lần kể cả khi nằm ở nhiều project.
struct Places {
    /// Project đang mở đứng trước.
    projects: Vec<(ProjectId, SharedString)>,
    items: HashMap<ItemId, Place>,
}

struct Place {
    project: usize,
    title: SharedString,
}

impl Places {
    fn new(c: &Connection, request: &SearchRequest) -> Result<Self> {
        let all = match request.scope {
            SearchScope::All => project::list(c)?,
            _ => project::get(c, request.project)?.into_iter().collect(),
        };
        let mut projects: Vec<(ProjectId, SharedString)> =
            all.into_iter().map(|p| (p.id, p.name.into())).collect();
        projects.sort_by_key(|p| p.0 != request.project);
        let mut items = HashMap::new();
        for (at, project) in projects.iter().enumerate() {
            let docs = (doc::list(c, project.0)?.into_iter())
                .map(|d| (ItemId::Pdf(d.doc.id), d.doc.title));
            let notes =
                (note::list(c, project.0)?.into_iter()).map(|n| (ItemId::Note(n.id), n.title));
            for (item, title) in docs.chain(notes) {
                if matches!(request.scope, SearchScope::File(one) if one != item) {
                    continue;
                }
                items.entry(item).or_insert(Place {
                    project: at,
                    title: title.into(),
                });
            }
        }
        Ok(Self { projects, items })
    }
}

/// Kết quả đang gom.
struct Found<'a> {
    c: &'a Connection,
    request: &'a SearchRequest,
    places: &'a Places,
    /// Số hàng còn được cắt đoạn trích; hết thì mỗi file chỉ còn một hàng.
    rows_left: usize,
    filtered_out: u32,
    groups: Vec<HitGroup>,
}

impl Found<'_> {
    /// Bước S1 hoặc S2. Trả về số kết quả sau khi lọc loại file.
    fn phrases(&mut self) -> Result<u32> {
        let query = &self.request.query;
        let docs = match self.scope() {
            None => Vec::new(),
            Some(scope) if self.request.step == SearchStep::First => {
                by_doc(search::first_hits(&Fts5(self.c), query, scope)?)
            }
            Some(scope) => ranked(search::ranked(&Fts5(self.c), query, scope)?),
        };
        self.add(docs, Match::Phrase)?;
        Ok(self.groups.iter().map(|g| g.total).sum())
    }

    /// Bước S3.
    fn all_terms(&mut self) -> Result<()> {
        let docs = match self.scope() {
            None => Vec::new(),
            Some(scope) => ranked(search::all_terms(
                &Fts5(self.c),
                &self.request.query,
                scope,
            )?),
        };
        self.add(docs, Match::AllTerms)
    }

    /// Phạm vi của phần PDF; `None` khi chỉ tìm trong một ghi chú.
    fn scope(&self) -> Option<Scope> {
        match self.request.scope {
            SearchScope::File(ItemId::Pdf(doc)) => Some(Scope::Doc(doc)),
            SearchScope::File(ItemId::Note(_)) => None,
            SearchScope::Project => Some(Scope::Project(self.request.project)),
            SearchScope::All => Some(Scope::All),
        }
    }

    fn add(&mut self, docs: Vec<(DocId, u32, Vec<PageHit>)>, how: Match) -> Result<()> {
        let start = self.groups.len();
        for (doc, total, pages) in docs {
            let Some(room) = self.room(ItemId::Pdf(doc), total) else {
                continue;
            };
            let hits = page_hits(self.c, &self.request.query, &pages[..pages.len().min(room)])?;
            self.push(ItemId::Pdf(doc), how, total, hits);
        }
        let (scope, only) = match self.request.scope {
            SearchScope::File(ItemId::Pdf(_)) => (None, None),
            SearchScope::File(ItemId::Note(id)) => (Some(Scope::All), Some(id)),
            _ => (self.scope(), None),
        };
        let query = &self.request.query;
        let notes: Vec<NoteHit> = match scope {
            Some(scope) => search::notes(self.c, query, how, scope, only, NOTES_MAX)?,
            None => Vec::new(),
        };
        for found in notes {
            let item = ItemId::Note(found.note);
            let total = match how {
                Match::Phrase => found.hits.len() as u32,
                Match::AllTerms => 1,
            };
            if let Some(room) = self.room(item, total) {
                self.push(
                    item,
                    how,
                    total,
                    note_hits(&found, how).take(room).collect(),
                );
            }
        }
        // Sắp xếp ổn định: trong mỗi project vẫn là PDF rồi ghi chú, khớp nhất trước
        let places = self.places;
        self.groups[start..].sort_by_key(|g| places.items[&g.item].project);
        Ok(())
    }

    /// Số hàng được lấy cho một file; `None` khi file ngoài phạm vi hoặc bị lọc bỏ.
    fn room(&mut self, item: ItemId, total: u32) -> Option<usize> {
        if !self.places.items.contains_key(&item) {
            return None;
        }
        if !self.request.kind.takes(item) {
            self.filtered_out += total;
            return None;
        }
        let room = self.rows_left.clamp(1, SEARCH_PER_DOC);
        self.rows_left = self.rows_left.saturating_sub(room.min(total as usize));
        Some(room)
    }

    fn push(&mut self, item: ItemId, how: Match, total: u32, hits: Vec<SearchHit>) {
        if hits.is_empty() {
            return;
        }
        let place = &self.places.items[&item];
        let (project, project_name) = self.places.projects[place.project].clone();
        self.groups.push(HitGroup {
            project,
            project_name,
            item,
            title: place.title.clone(),
            all_terms: how == Match::AllTerms,
            total,
            hits,
        });
    }
}

fn ranked(found: search::Ranked) -> Vec<(DocId, u32, Vec<PageHit>)> {
    (found.groups.into_iter())
        .map(|g| (g.doc, g.total, g.hits))
        .collect()
}

/// Gom theo file, file gặp trước đứng trước.
fn by_doc(hits: Vec<PageHit>) -> Vec<(DocId, u32, Vec<PageHit>)> {
    let mut out: Vec<(DocId, u32, Vec<PageHit>)> = Vec::new();
    let mut at = HashMap::new();
    for hit in hits {
        let i = *at.entry(hit.doc).or_insert_with(|| {
            out.push((hit.doc, 0, Vec::new()));
            out.len() - 1
        });
        out[i].1 += 1;
        out[i].2.push(hit);
    }
    out
}

/// Mỗi trang một hàng. Trang vừa mất chữ (đang nhận dạng lại) thì bỏ qua.
fn page_hits(c: &Connection, query: &Query, pages: &[PageHit]) -> Result<Vec<SearchHit>> {
    let mut out = Vec::with_capacity(pages.len());
    for hit in pages {
        let Some(text) = page::text(c, hit.doc, hit.page)? else {
            continue;
        };
        let hits = query.find_in(&text.text);
        let blurry = page::info(c, hit.doc, hit.page)?.is_some_and(|p| {
            p.source == Some(TextSource::Ocr) && p.quality.is_some_and(|q| q < OCR_BLURRY_BELOW)
        });
        out.push(SearchHit {
            blurry,
            ..search_hit(&text.text, &hits, search::best_hit(&hits), Some(hit.page))
        });
    }
    Ok(out)
}

/// Khớp cụm thì mỗi chỗ một hàng; chỉ có đủ các từ thì cả ghi chú một hàng.
fn note_hits(found: &NoteHit, how: Match) -> impl Iterator<Item = SearchHit> {
    let NoteHit { text, hits, .. } = found;
    let rows = match how {
        Match::Phrase => 0..hits.len(),
        Match::AllTerms => 0..1,
    };
    let headings = headings(text);
    rows.map(move |at| SearchHit {
        heading: (hits.get(at)).and_then(|h: &Hit| heading_at(&headings, h.range.start)),
        ..search_hit(text, hits, at, None)
    })
}

/// Các tiêu đề `#` của ghi chú kèm vị trí ký tự, bỏ qua khối code.
fn headings(markdown: &str) -> Vec<(u32, SharedString)> {
    let (mut out, mut at, mut fence) = (Vec::new(), 0, None);
    for line in markdown.split_inclusive('\n') {
        let start = at;
        at += line.chars().count() as u32;
        let words = line.trim();
        let mark = ["```", "~~~"].into_iter().find(|m| words.starts_with(m));
        match (fence, mark) {
            (None, Some(_)) => fence = mark,
            (Some(open), Some(m)) if open == m => fence = None,
            _ => {}
        }
        let title = words.trim_start_matches('#');
        let level = words.len() - title.len();
        if fence.is_none() && (1..=6).contains(&level) && title.starts_with(char::is_whitespace) {
            out.push((
                start,
                title
                    .trim()
                    .trim_end_matches('#')
                    .trim_end()
                    .to_owned()
                    .into(),
            ));
        }
    }
    out
}

fn heading_at(headings: &[(u32, SharedString)], at: u32) -> Option<SharedString> {
    let before = headings.partition_point(|h| h.0 <= at);
    Some(headings[before.checked_sub(1)?].1.clone())
}

// --- Tiến độ ---

/// Đánh dấu tay, theo đúng thứ tự. Lệnh ghi của kho chạy trọn gói nên lỗi thì không trang nào đổi.
/// Trả về các PDF đã đổi.
pub fn mark_pages(c: &Connection, marks: &[Mark], now: i64) -> Result<Vec<DocId>> {
    let mut changed = Vec::new();
    for Mark { doc, pages, mark } in marks {
        let (doc, pages) = (*doc, pages.clone().map(PageIx));
        match mark {
            PageMark::Read => progress::mark_read(c, doc, pages, ReadSource::Manual, now)?,
            PageMark::Unread => progress::mark_unread(c, doc, pages, now)?,
            PageMark::Skip => progress::set_skipped(c, doc, pages, true, now)?,
            PageMark::Count => progress::set_skipped(c, doc, pages, false, now)?,
        }
        if !changed.contains(&doc) {
            changed.push(doc);
        }
    }
    Ok(changed)
}

/// Thời gian đã xem của từng trang.
pub fn dwell(c: &Connection, doc: DocId) -> Result<Vec<(PageIx, u64)>> {
    let pages = progress::pages(c, doc)?.into_iter();
    Ok(pages
        .filter(|p| p.dwell_ms > 0)
        .map(|p| (p.page, p.dwell_ms))
        .collect())
}

/// Ghi thời gian xem và trang vừa thành đã đọc. Trả về các PDF có tiến độ đổi.
pub fn record_reading(c: &Connection, events: &[ReadEvent], now: i64) -> Result<Vec<DocId>> {
    let mut changed = Vec::new();
    for event in events {
        match *event {
            ReadEvent::Dwell { doc, page, add_ms } => {
                progress::add_dwell(c, doc, page, add_ms, now)?;
            }
            ReadEvent::PageBecameRead { doc, page } | ReadEvent::PageHeard { doc, page } => {
                let source = match event {
                    ReadEvent::PageHeard { .. } => ReadSource::Audio,
                    _ => ReadSource::Auto,
                };
                progress::mark_read(c, doc, [page], source, now)?;
                if !changed.contains(&doc) {
                    changed.push(doc);
                }
            }
        }
    }
    Ok(changed)
}

/// Chương và các đoạn đã đánh dấu.
pub fn progress(c: &Connection, project: ProjectId) -> Result<ProgressData> {
    let mut out = ProgressData::default();
    for d in doc::list(c, project)? {
        let Some(json) = page::outline(c, d.doc.id)? else {
            continue;
        };
        let outline: Vec<OutlineItem> = serde_json::from_str(&json)?;
        let chapters = chapters(&outline, d.doc.page_count.unwrap_or(0));
        if !chapters.is_empty() {
            out.chapters.push((d.doc.id, chapters));
        }
    }
    out.passages = (passage::in_project(c, project)?.into_iter())
        .map(|p| Passage {
            id: p.id,
            doc: p.doc,
            page: p.anchor.start.page,
            link: LinkTarget {
                doc_prefix: p.anchor.doc.prefix(),
                start: p.anchor.start,
                end: p.anchor.end,
                text_rev: p.anchor.text_rev,
            },
            text: p.anchor.quote.replace('\n', " ").into(),
            said: p.said.map(Into::into),
            stuck: p.stuck,
        })
        .collect();
    Ok(out)
}

/// Đoạn không còn thấy trong chữ mới của trang thì giữ chỗ cũ, như highlight.
pub fn stuck(c: &Connection, doc: DocId) -> Result<Vec<StuckMark>> {
    let texts = DocTexts::new(c, doc)?;
    let marks = passage::stuck_in_doc(c, doc)?.into_iter().map(|(id, a)| {
        let found = resolve(
            &texts, a.start, a.end, a.text_rev, &a.quote, &a.before, &a.after,
        );
        let (start, end) = found.passage().unwrap_or((a.start, a.end));
        StuckMark {
            id,
            start,
            end,
            quote: a.quote,
        }
    });
    Ok(marks.collect())
}

/// Dấu còn vướng đang nằm đúng ở đoạn này, kể cả khi chữ của trang đã đổi từ lúc đánh dấu.
pub fn stuck_at(c: &Connection, doc: DocId, span: (TextPos, TextPos)) -> Result<Option<i64>> {
    let marks = stuck(c, doc)?;
    let here = marks.iter().find(|m| (m.start, m.end) == span);
    Ok(here.map(|m| m.id))
}

/// Mục cấp 1 của mục lục. Nhiều file bọc cả mục lục trong một mục mang tên sách, nên lấy cấp nông nhất có từ hai
/// mục trở lên. Chương kéo tới đầu chương sau.
fn chapters(outline: &[OutlineItem], page_count: u32) -> Vec<Chapter> {
    let at = |level: u8| -> Vec<(u32, &str)> {
        (outline.iter().filter(|i| i.level == level))
            .filter_map(|i| Some((i.page?.0, i.title.trim())))
            .filter(|(page, title)| *page < page_count && !title.is_empty())
            .collect()
    };
    let deepest = outline.iter().map(|i| i.level).max().unwrap_or(0);
    let found = (0..=deepest).map(at).find(|items| items.len() > 1);
    let mut items = found.unwrap_or_else(|| at(0));
    items.sort_by_key(|i| i.0);
    let ends = items.iter().skip(1).map(|i| i.0).chain([page_count]);
    let pages = |start: u32, end: u32| -> Range<u32> { start..end.max(start + 1) };
    (items.iter().zip(ends))
        .map(|((start, title), end)| Chapter {
            title: (*title).to_owned().into(),
            pages: pages(*start, end),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::TempDir;
    use zbook_core::DocHash;
    use zbook_core::anchor::Anchor;
    use zbook_store::doc::NewDoc;
    use zbook_store::mark::{self, MarkKind};
    use zbook_store::page::{OcrReason, PageContent};
    use zbook_store::{Paths, open_connections, schema};
    use zbook_ui::model::search::KindFilter;

    const NOW: i64 = 1_798_000_000_000;

    struct Db {
        user: Connection,
        text: Connection,
        read: Connection,
        dir: TempDir,
    }

    impl Db {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let paths = Paths::new(dir.path());
            let (user, text, _) = open_connections(&paths, NOW).unwrap();
            let read = schema::connect_read(&paths.text_db, &paths.user_db, 2048).unwrap();
            Self {
                user,
                text,
                read,
                dir,
            }
        }

        fn project(&self, name: &str) -> ProjectId {
            let folder = self.dir.path().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            project::create(&self.user, name, &folder).unwrap().0
        }

        fn doc(&self, project: ProjectId, name: &str, pages: &[&str]) -> DocId {
            let new = NewDoc {
                hash: hash(name),
                title: name.to_owned(),
                path: PathBuf::from(format!("/pdf/{name}.pdf")),
                size: 1,
                mtime: 1,
            };
            let (id, _) = doc::add(&self.user, project, &new, NOW).unwrap();
            let n = pages.len();
            doc::set_opened(&self.user, id, n as u32).unwrap();
            page::begin_doc(&self.text, id, &new.hash, &vec![(595.0, 842.0); n]).unwrap();
            for (at, text) in pages.iter().enumerate() {
                self.write(id, at as u32, text, None);
            }
            id
        }

        fn write(&self, doc: DocId, page: u32, text: &str, quality: Option<f32>) {
            let content = PageContent {
                doc,
                page: PageIx(page),
                source: match quality {
                    Some(_) => TextSource::Ocr,
                    None => TextSource::Native,
                },
                text: text.to_owned(),
                geom: vec![[0, 0, 1, 1]; text.chars().count()],
                quality,
            };
            page::write_ready(&self.text, &content).unwrap();
        }

        fn note(&self, project: ProjectId, title: &str, text: &str) -> NoteId {
            let id = note::create(&self.user, project, &format!("{title}.md"), title).unwrap();
            let hash = *blake3::hash(text.as_bytes()).as_bytes();
            note::set_content_hash(&self.user, id, hash).unwrap();
            note::index(&self.text, id, project, hash, text).unwrap();
            id
        }
    }

    fn hash(name: &str) -> DocHash {
        DocHash(*blake3::hash(name.as_bytes()).as_bytes())
    }

    fn ask(project: ProjectId, query: &str) -> SearchRequest {
        SearchRequest {
            project,
            query: Query::parse(query),
            kind: KindFilter::All,
            scope: SearchScope::Project,
            step: SearchStep::Ranked,
        }
    }

    fn marked(hit: &SearchHit) -> Vec<&str> {
        hit.marks.iter().map(|m| &hit.text[m.clone()]).collect()
    }

    fn keys(found: &SearchResults) -> Vec<(ItemId, bool, u32, usize)> {
        (found.groups.iter())
            .map(|g| (g.item, g.all_terms, g.total, g.hits.len()))
            .collect()
    }

    #[test]
    fn a_page_is_one_result_and_a_note_place_is_one_result() {
        let db = Db::new();
        let p = db.project("p");
        let a = db.doc(
            p,
            "Giáo trình",
            &["Trang bìa", "ky vong rồi Kỳ vọng", "vọng về kỳ trước"],
        );
        let n = db.note(
            p,
            "Ghi",
            "Kỳ vọng ở đầu\n# Một\n```\n# không phải tiêu đề\n```\nkỳ vọng\n## Hai ##\nkỳ vọng nữa",
        );
        let request = ask(p, "kỳ vọng");
        let found = search(&db.read, &request).unwrap();
        let (pdf, note) = (ItemId::Pdf(a), ItemId::Note(n));
        assert_eq!(
            keys(&found),
            [(pdf, false, 1, 1), (note, false, 3, 3), (pdf, true, 1, 1)]
        );
        let hit = &found.groups[0].hits[0];
        // Nhảy tới chỗ đúng dấu, không phải chỗ đầu trang
        assert_eq!((hit.page, hit.at), (Some(PageIx(1)), 12));
        assert_eq!(marked(hit), ["ky vong", "Kỳ vọng"]);
        assert_eq!(found.groups[0].title, "Giáo trình");
        assert_eq!(found.groups[0].project_name, "p");
        let headings: Vec<_> = (found.groups[1].hits.iter())
            .map(|h| h.heading.as_ref().map(|h| h.as_ref()))
            .collect();
        assert_eq!(headings, [None, Some("Một"), Some("Hai")]);
        assert_eq!(found.groups[2].hits[0].page, Some(PageIx(2)));

        // Ctrl+F: mọi chỗ, theo thứ tự đọc
        let pages = [PageIx(0), PageIx(1), PageIx(2)];
        let places = find_on_pages(&db.read, a, &pages[..2], &request.query).unwrap();
        let at: Vec<_> = places.iter().map(|h| (h.page.unwrap().0, h.at)).collect();
        assert_eq!(at, [(1, 0), (1, 12)]);
        assert_eq!(find_in_note(&db.read, n, &request.query).unwrap().len(), 3);
        assert!(search(&db.read, &ask(p, "")).unwrap().groups.is_empty());
    }

    #[test]
    fn more_continues_where_search_stopped() {
        let db = Db::new();
        let p = db.project("p");
        let pages: Vec<String> = (0..9).map(|i| format!("ma trận số {i}")).collect();
        let pages: Vec<&str> = pages.iter().map(String::as_str).collect();
        let a = db.doc(p, "a", &pages);
        let n = db.note(p, "n", &"ma trận\n".repeat(8));
        let request = ask(p, "ma tran");
        let found = search(&db.read, &request).unwrap();
        assert_eq!(
            keys(&found),
            [
                (ItemId::Pdf(a), false, 9, 5),
                (ItemId::Note(n), false, 8, 5)
            ]
        );
        for group in &found.groups {
            let rest = search_more(&db.read, &request, group.key(), 5).unwrap();
            assert_eq!(rest.len(), group.total as usize - 5);
            assert!(rest.iter().all(|h| !group.has(h)));
        }
        let first = SearchRequest {
            step: SearchStep::First,
            ..request
        };
        assert_eq!(keys(&search(&db.read, &first).unwrap()), keys(&found));
    }

    #[test]
    fn scope_and_kind_narrow_the_search() {
        let db = Db::new();
        let (other, p) = (db.project("a khác"), db.project("p"));
        let far = db.doc(other, "xa", &["đạo hàm"]);
        let near = db.doc(p, "gần", &["đạo hàm", "đạo hàm riêng"]);
        // Một PDF ở hai project chỉ hiện một lần, ở project đang mở
        let shared = db.doc(p, "chung", &["đạo hàm"]);
        assert_eq!(db.doc(other, "chung", &["đạo hàm"]), shared);
        let n = db.note(p, "n", "đạo hàm");
        let found = |request: &SearchRequest| search(&db.read, request).unwrap();
        let items = |f: &SearchResults| f.groups.iter().map(|g| g.item).collect::<HashSet<_>>();

        let mut request = ask(p, "dao ham");
        request.scope = SearchScope::All;
        let all = found(&request);
        let projects: Vec<_> = all.groups.iter().map(|g| g.project).collect();
        assert_eq!(projects, [p, p, p, other]);
        assert_eq!(all.groups[3].item, ItemId::Pdf(far));

        request.scope = SearchScope::Project;
        request.kind = KindFilter::Note;
        let notes = found(&request);
        assert_eq!(items(&notes), HashSet::from([ItemId::Note(n)]));
        assert_eq!(notes.filtered_out, 3);
        request.kind = KindFilter::Pdf;
        assert_eq!(found(&request).filtered_out, 1);

        request.kind = KindFilter::All;
        for item in [ItemId::Pdf(near), ItemId::Note(n)] {
            request.scope = SearchScope::File(item);
            assert_eq!(items(&found(&request)), HashSet::from([item]));
        }
        doc::remove(&db.user, p, near, NOW).unwrap();
        request.scope = SearchScope::Project;
        assert!(!items(&found(&request)).contains(&ItemId::Pdf(near)));
    }

    #[test]
    fn unreadable_pages_are_reported() {
        let db = Db::new();
        let p = db.project("p");
        let a = db.doc(p, "a", &["đồ thị", "", "", ""]);
        db.write(a, 1, "đồ thị mờ", Some(0.4));
        page::need_ocr(&db.text, a, PageIx(2), OcrReason::NoText).unwrap();
        page::need_ocr(&db.text, a, PageIx(3), OcrReason::NoText).unwrap();
        for _ in 0..10 {
            page::record_failure(&db.text, a, PageIx(3), "hỏng").unwrap();
        }
        let elsewhere = db.project("khác");
        let b = db.doc(elsewhere, "b", &["x"]);
        page::need_ocr(&db.text, b, PageIx(0), OcrReason::NoText).unwrap();

        let found = search(&db.read, &ask(p, "do thi")).unwrap();
        assert_eq!(found.pending_pages, 1);
        assert_eq!(found.failed, [(a, PageIx(3))]);
        let mut blurry: Vec<_> = (found.groups[0].hits.iter())
            .map(|h| (h.page.unwrap().0, h.blurry))
            .collect();
        blurry.sort_unstable();
        assert_eq!(blurry, [(0, false), (1, true)]);
        assert!(!found.rebuilding);
        index::start_rebuild(&db.text).unwrap();
        assert!(search(&db.read, &ask(p, "do thi")).unwrap().rebuilding);
    }

    #[test]
    fn reading_is_written_and_read_back() {
        let db = Db::new();
        let c = &db.user;
        let p = db.project("p");
        let a = db.doc(p, "a", &["1", "2", "3", "4"]);
        let page = PageIx(0);
        let events = [
            ReadEvent::Dwell {
                doc: a,
                page,
                add_ms: 900,
            },
            ReadEvent::Dwell {
                doc: a,
                page,
                add_ms: 100,
            },
            ReadEvent::PageBecameRead { doc: a, page },
        ];
        assert!(record_reading(c, &events[..1], NOW).unwrap().is_empty());
        assert_eq!(record_reading(c, &events[1..], NOW).unwrap(), [a]);
        assert_eq!(dwell(&db.read, a).unwrap(), [(page, 1000)]);

        let mark = |pages, mark| Mark {
            doc: a,
            pages,
            mark,
        };
        let marks = [
            mark(1..3, PageMark::Read),
            mark(0..2, PageMark::Unread),
            mark(3..4, PageMark::Skip),
        ];
        assert_eq!(mark_pages(c, &marks, NOW).unwrap(), [a]);
        let now = progress::of_doc(c, a).unwrap();
        assert_eq!((now.read, now.total), (1, 3));
        assert!(dwell(&db.read, a).unwrap().is_empty());
        mark_pages(c, &[mark(3..4, PageMark::Count)], NOW).unwrap();
        assert_eq!(progress::of_doc(c, a).unwrap().total, 4);
    }

    #[test]
    fn progress_shows_chapters_and_passages() {
        let db = Db::new();
        let p = db.project("p");
        let a = db.doc(p, "a", &["x"; 10]);
        db.doc(p, "không mục lục", &["x"]);
        let item = |title: &str, level, page: Option<u32>| OutlineItem {
            title: title.to_owned(),
            level,
            page: page.map(PageIx),
            y: None,
        };
        let outline = [
            item("Tên sách", 0, Some(0)),
            item("1. Mở đầu", 1, Some(2)),
            item("1.1", 2, Some(3)),
            item("Không có trang", 1, None),
            item("2. Kết", 1, Some(6)),
        ];
        let json = serde_json::to_string(&outline).unwrap();
        page::set_outline(&db.text, a, Some(&json)).unwrap();
        let at = |ch| TextPos {
            page: PageIx(4),
            ch,
        };
        let anchor = Anchor {
            doc: hash("a"),
            start: at(0),
            end: at(5),
            text_rev: 1,
            quote: "hai\ndòng".to_owned(),
            before: String::new(),
            after: String::new(),
        };
        mark::add(&db.user, MarkKind::Stuck, &anchor, None, NOW).unwrap();

        let data = progress(&db.read, p).unwrap();
        assert_eq!(data.chapters.len(), 1);
        let chapters: Vec<_> = (data.chapters(a).iter())
            .map(|c| (c.title.as_ref(), c.pages.clone()))
            .collect();
        assert_eq!(chapters, [("1. Mở đầu", 2..6), ("2. Kết", 6..10)]);
        assert_eq!(data.passages.len(), 1);
        assert_eq!(data.passages[0].text, "hai dòng");
        assert!(data.passages[0].stuck);

        let one = [item("Chỉ một", 0, Some(1))];
        assert_eq!(super::chapters(&one, 5)[0].pages, 1..5);
    }

    #[test]
    fn a_stuck_passage_is_known_after_its_page_is_read_again() {
        let db = Db::new();
        let p = db.project("p");
        let d = db.doc(p, "a", &["mot hai ba bon nam sau"]);
        let at = |ch| TextPos {
            page: PageIx(0),
            ch,
        };
        let texts = DocTexts::new(&db.read, d).unwrap();
        let hai = Anchor::capture(&texts, hash("a"), at(4), at(7)).unwrap();
        let id = passage::mark_stuck(&db.user, &hai, NOW).unwrap();
        db.write(d, 0, "xyz mot hai ba bon nam sau", None);
        let on = |from, to| stuck_at(&db.read, d, (at(from), at(to))).unwrap();
        assert_eq!((on(4, 7), on(8, 11)), (None, Some(id)));
    }
}
