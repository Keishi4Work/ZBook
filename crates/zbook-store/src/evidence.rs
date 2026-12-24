//! Trang làm căn cứ cho câu hỏi tự gõ (07 mục 9.6): khớp bất kì từ khóa nào, khác với ô tìm vốn đòi cả cụm.

use crate::error::Result;
use crate::index::split_page_id;
use crate::util::{all, first};
use rusqlite::Connection;
use zbook_core::text::quality::Lang;
use zbook_core::{DocId, PageIx, ProjectId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evidence {
    pub doc: DocId,
    pub page: PageIx,
    pub is_read: bool,
    pub text: String,
}

const IN_PROJECT: &str = "page_fts.rowid / 100000 IN
    (SELECT doc_id FROM u.project_doc WHERE project_id = ?2 AND removed_at IS NULL)";

/// Từ khóa đã bỏ dấu; từ ghép thành một cụm. Dấu ngoặc kép giữ cho `OR`, `NEAR` trong câu hỏi chỉ là chữ.
fn any_of(terms: &[String]) -> Option<String> {
    let quoted = terms.iter().filter(|t| !t.is_empty());
    let quoted: Vec<_> = quoted
        .map(|t| format!("\"{}\"", t.replace('"', " ")))
        .collect();
    (!quoted.is_empty()).then(|| format!("fold : ({})", quoted.join(" OR ")))
}

/// Tối đa `limit` trang có ít nhất một từ khóa, khớp nhất trước. `read_only`: chỉ trang đã đọc.
pub fn pages(
    conn: &Connection,
    project: ProjectId,
    terms: &[String],
    read_only: bool,
    limit: usize,
) -> Result<Vec<Evidence>> {
    let Some(expression) = any_of(terms) else {
        return Ok(Vec::new());
    };
    all(
        conn,
        &format!(
            "SELECT p.page_id, COALESCE(r.is_read, 0), p.text
             FROM page_fts JOIN page p ON p.page_id = page_fts.rowid
             LEFT JOIN u.page_read r ON r.doc_id = p.doc_id AND r.page = p.page
             WHERE page_fts MATCH ?1 AND {IN_PROJECT} AND p.text IS NOT NULL
               AND (?3 = 0 OR r.is_read = 1)
             ORDER BY page_fts.rank LIMIT ?4"
        ),
        (expression, project.0, read_only, limit as i64),
        |r| {
            let (doc, page) = split_page_id(r.get(0)?);
            Ok(Evidence {
                doc,
                page,
                is_read: r.get(1)?,
                text: r.get(2)?,
            })
        },
    )
}

/// Số trang của project chứa từng từ khóa, và tổng số trang đã có chữ.
pub fn frequency(
    conn: &Connection,
    project: ProjectId,
    terms: &[String],
) -> Result<(Vec<u32>, u32)> {
    let sql = format!("SELECT count(*) FROM page_fts WHERE page_fts MATCH ?1 AND {IN_PROJECT}");
    let count = |term: &String| {
        let Some(expression) = any_of(std::slice::from_ref(term)) else {
            return Ok(0);
        };
        let n = first(conn, &sql, (expression, project.0), |r| r.get(0))?;
        Ok(n.unwrap_or(0))
    };
    let counts = terms.iter().map(count).collect::<Result<_>>()?;
    let total = first(
        conn,
        "SELECT count(*) FROM page WHERE text IS NOT NULL AND doc_id IN
           (SELECT doc_id FROM u.project_doc WHERE project_id = ?1 AND removed_at IS NULL)",
        [project.0],
        |r| r.get(0),
    )?;
    Ok((counts, total.unwrap_or(0)))
}

/// Project có tài liệu không viết bằng `lang` không. Tài liệu trộn hai thứ tiếng cũng tính là có.
pub fn has_other_language(conn: &Connection, project: ProjectId, lang: Lang) -> Result<bool> {
    let docs = all(
        conn,
        "SELECT doc_id FROM u.project_doc WHERE project_id = ?1 AND removed_at IS NULL",
        [project.0],
        |r| r.get(0).map(DocId),
    )?;
    for doc in docs {
        if crate::page::lang(conn, doc)?.is_some_and(|l| l != lang) {
            return Ok(true);
        }
    }
    Ok(false)
}
