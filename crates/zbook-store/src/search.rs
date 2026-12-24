//! Tìm kiếm ba bước (07 mục 6). Mọi hàm chạy trên kết nối đọc, thường là luồng `search`.

use crate::error::Result;
use crate::index::{Match, PageHit, Scope, Scored, TextIndex};
use crate::util::{all, exec, first};
use rusqlite::Connection;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use zbook_core::query::{Column, Hit, Query, Snippet, snippet};
use zbook_core::tuning::{
    SEARCH_ALL_TERMS_BELOW, SEARCH_FIRST_LIMIT, SEARCH_PER_DOC, SNIPPET_CHARS,
};
use zbook_core::{DocId, NoteId, PageIx};

/// Các kết quả của một file, tốt nhất trước.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocGroup {
    pub doc: DocId,
    /// Tổng số trang khớp trong file; phần chưa có trong `hits` lấy bằng [`more`].
    pub total: u32,
    pub hits: Vec<PageHit>,
}

/// Kết quả S2 hoặc S3.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ranked {
    /// File có trang khớp nhất đứng trước.
    pub groups: Vec<DocGroup>,
    pub total_pages: u32,
}

/// Bước S1, chạy sau mỗi phím: chưa xếp hạng, tối đa `SEARCH_FIRST_LIMIT` trang.
pub fn first_hits(index: &impl TextIndex, query: &Query, scope: Scope) -> Result<Vec<PageHit>> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    index.first(query, scope, SEARCH_FIRST_LIMIT)
}

/// Bước S2, khi ngừng gõ: xếp hạng, đếm theo file, tối đa `SEARCH_PER_DOC` trang mỗi file.
pub fn ranked(index: &impl TextIndex, query: &Query, scope: Scope) -> Result<Ranked> {
    if query.is_empty() {
        return Ok(Ranked::default());
    }
    Ok(group(index.scored(query, scope, Match::Phrase)?))
}

/// Có nên chạy S3 sau khi S2 ra `phrase_pages` trang không.
pub fn wants_all_terms(query: &Query, phrase_pages: u32) -> bool {
    (phrase_pages as usize) < SEARCH_ALL_TERMS_BELOW
        && query
            .columns()
            .first()
            .is_some_and(|c| query.all_terms_match(*c).is_some())
}

/// Bước S3, nhãn "Có đủ các từ": trang có mọi từ nhưng không thành cụm, nên không trùng kết quả S2.
pub fn all_terms(index: &impl TextIndex, query: &Query, scope: Scope) -> Result<Ranked> {
    if query.is_empty() {
        return Ok(Ranked::default());
    }
    let phrase: HashSet<_> = index
        .scored(query, scope, Match::Phrase)?
        .iter()
        .map(|s| (s.hit.doc, s.hit.page))
        .collect();
    let mut found = index.scored(query, scope, Match::AllTerms)?;
    found.retain(|s| !phrase.contains(&(s.hit.doc, s.hit.page)));
    Ok(group(found))
}

/// "Xem thêm n kết quả" của một file: nối tiếp đúng thứ tự `hits` của S2 (hoặc S3).
pub fn more(
    index: &impl TextIndex,
    query: &Query,
    how: Match,
    doc: DocId,
    offset: usize,
    limit: usize,
) -> Result<Vec<PageHit>> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let scope = Scope::Doc(doc);
    // Điểm bm25 chỉ phụ thuộc cả kho chứ không phụ thuộc phạm vi, nên thứ tự trong file giống hệt S2.
    let mut found = index.scored(query, scope, how)?;
    if how == Match::AllTerms {
        let phrase: HashSet<_> = index
            .scored(query, scope, Match::Phrase)?
            .iter()
            .map(|s| s.hit.page)
            .collect();
        found.retain(|s| !phrase.contains(&s.hit.page));
    }
    found.sort_unstable_by(better);
    Ok(found
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|s| s.hit)
        .collect())
}

/// Mọi trang khớp cụm trong một file, theo thứ tự trang, cho `Ctrl+F`.
pub fn pages_in_doc(index: &impl TextIndex, query: &Query, doc: DocId) -> Result<Vec<PageHit>> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let mut hits = index.first(query, Scope::Doc(doc), i32::MAX as usize)?;
    hits.sort_unstable_by_key(|h| h.page);
    Ok(hits)
}

/// Đúng dấu trước, rồi điểm, rồi số trang để thứ tự luôn ổn định.
fn better(a: &Scored, b: &Scored) -> Ordering {
    b.hit
        .accent_exact
        .cmp(&a.hit.accent_exact)
        .then(a.score.total_cmp(&b.score))
        .then(a.hit.doc.cmp(&b.hit.doc))
        .then(a.hit.page.cmp(&b.hit.page))
}

fn group(found: Vec<Scored>) -> Ranked {
    let total_pages = found.len() as u32;
    let mut by_doc: HashMap<DocId, Vec<Scored>> = HashMap::new();
    for s in found {
        by_doc.entry(s.hit.doc).or_default().push(s);
    }
    let mut groups: Vec<(Scored, DocGroup)> = by_doc
        .into_iter()
        .map(|(doc, mut v)| {
            let total = v.len() as u32;
            if v.len() > SEARCH_PER_DOC {
                v.select_nth_unstable_by(SEARCH_PER_DOC - 1, better);
                v.truncate(SEARCH_PER_DOC);
            }
            v.sort_unstable_by(better);
            let hits = v.iter().map(|s| s.hit).collect();
            (v[0], DocGroup { doc, total, hits })
        })
        .collect();
    groups.sort_unstable_by(|a, b| better(&a.0, &b.0));
    Ranked {
        groups: groups.into_iter().map(|(_, g)| g).collect(),
        total_pages,
    }
}

// --- Đoạn trích và khoảng tô (07 mục 6.3) ---

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageSnippet {
    pub doc: DocId,
    pub page: PageIx,
    pub snippet: Snippet,
}

/// Đoạn trích cho các hàng đang nhìn thấy. Trang không còn chữ thì vắng mặt trong kết quả.
pub fn snippets(
    conn: &Connection,
    query: &Query,
    pages: &[(DocId, PageIx)],
) -> Result<Vec<PageSnippet>> {
    let mut out = Vec::with_capacity(pages.len());
    for &(doc, page) in pages {
        if let Some(t) = crate::page::text(conn, doc, page)? {
            let hits = query.find_in(&t.text);
            out.push(PageSnippet {
                doc,
                page,
                snippet: snippet(&t.text, &hits, best_hit(&hits), SNIPPET_CHARS),
            });
        }
    }
    Ok(out)
}

/// Chỗ đáng cho người dùng thấy nhất: đúng dấu và cả cụm trước.
pub fn best_hit(hits: &[Hit]) -> usize {
    (0..hits.len())
        .min_by_key(|&i| (!hits[i].phrase, !hits[i].accent_exact, i))
        .unwrap_or(0)
}

/// Mọi chỗ cần tô trên một trang, theo ký tự của `page.text`. Đổi ra khung bằng `geom`.
pub fn hits_on_page(
    conn: &Connection,
    query: &Query,
    doc: DocId,
    page: PageIx,
) -> Result<Vec<Hit>> {
    Ok(crate::page::text(conn, doc, page)?
        .map(|t| query.find_in(&t.text))
        .unwrap_or_default())
}

// --- Note ---

/// Một note khớp. Note thường ngắn nên trả cả chữ, để nơi gọi cắt đoạn trích cho từng chỗ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteHit {
    pub note: NoteId,
    pub accent_exact: bool,
    pub text: String,
    /// Mọi chỗ khớp, theo ký tự của `text`.
    pub hits: Vec<Hit>,
}

/// Tìm trong note của project hoặc mọi project, đúng dấu trước rồi theo hạng. Phạm vi một PDF thì rỗng.
/// `only`: chỉ một note. `AllTerms` không trả lại note đã khớp cụm.
pub fn notes(
    conn: &Connection,
    query: &Query,
    how: Match,
    scope: Scope,
    only: Option<NoteId>,
    limit: usize,
) -> Result<Vec<NoteHit>> {
    let project = match scope {
        Scope::Doc(_) => return Ok(Vec::new()),
        Scope::Project(p) => p.0,
        Scope::All => 0,
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &col in query.columns() {
        let expr = match how {
            Match::Phrase => query.phrase_match(col),
            Match::AllTerms => query.all_terms_match(col),
        };
        let Some(expr) = expr else {
            continue;
        };
        let ids = all(
            conn,
            "SELECT rowid FROM note_fts WHERE note_fts MATCH ?1
               AND rowid IN (SELECT n.id FROM u.note n JOIN u.project p ON p.id = n.project_id
                             WHERE n.removed_at IS NULL AND p.removed_at IS NULL
                               AND (?2 = 0 OR n.project_id = ?2) AND (?3 = 0 OR n.id = ?3))
             ORDER BY rank",
            (expr, project, only.map_or(0, |n| n.0)),
            |r| r.get::<_, i64>(0),
        )?;
        for id in ids {
            if out.len() == limit {
                return Ok(out);
            }
            if !seen.insert(id) {
                continue;
            }
            let text: Option<String> = first(
                conn,
                "SELECT text FROM note_text WHERE note_id = ?1",
                [id],
                |r| r.get(0),
            )?;
            let Some(text) = text else { continue };
            let hits = query.find_in(&text);
            if how == Match::AllTerms && hits.iter().any(|h| h.phrase) {
                continue;
            }
            out.push(NoteHit {
                note: NoteId(id),
                accent_exact: col == Column::Body,
                text,
                hits,
            });
        }
    }
    Ok(out)
}

// --- Lần tìm gần đây (zbook.db) ---

pub const RECENT_KEEP: usize = 50;

/// Ghi nhận một lần tìm mà người dùng đã dùng kết quả. Chuỗi trống thì bỏ qua.
pub fn remember(conn: &Connection, query: &str, now: i64) -> Result<()> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(());
    }
    crate::util::atomic(conn, || {
        exec(
            conn,
            "INSERT INTO recent_search(query, used_at) VALUES(?1, ?2)
             ON CONFLICT(query) DO UPDATE SET used_at = excluded.used_at",
            (query, now),
        )?;
        exec(
            conn,
            "DELETE FROM recent_search WHERE query NOT IN
               (SELECT query FROM recent_search ORDER BY used_at DESC, query LIMIT ?1)",
            [RECENT_KEEP as i64],
        )?;
        Ok(())
    })
}

pub fn recent(conn: &Connection, limit: usize) -> Result<Vec<String>> {
    all(
        conn,
        "SELECT query FROM recent_search ORDER BY used_at DESC, query LIMIT ?1",
        [limit as i64],
        |r| r.get(0),
    )
}

/// Xóa một lần tìm, hoặc tất cả (`None`).
pub fn forget(conn: &Connection, query: Option<&str>) -> Result<()> {
    exec(
        conn,
        "DELETE FROM recent_search WHERE ?1 IS NULL OR query = ?1",
        [query],
    )?;
    Ok(())
}
