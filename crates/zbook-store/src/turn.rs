//! Nhật ký lượt AI. Chỉ ghi: xem lại lượt cũ là AI-06, P1.

use crate::error::Result;
use crate::util::exec;
use rusqlite::Connection;
use zbook_core::anchor::Anchor;
use zbook_core::gate::SourceRef;
use zbook_core::{DocId, PageIx, ProjectId};

#[derive(Clone, Debug)]
pub struct Turn {
    pub project: ProjectId,
    /// `define`, `ask`, `check`, `dispute` hoặc `summary`.
    pub op: &'static str,
    /// Gom các lượt của một câu hỏi.
    pub session: String,
    /// Đếm từ 1.
    pub turn: u32,
    pub trigger: &'static str,
    /// Lần diễn đạt mà lượt này kiểm.
    pub attempt: Option<i64>,
    pub doc: DocId,
    /// `None`: câu tự gõ, không về đoạn nào.
    pub page: Option<PageIx>,
    pub anchor: Option<Anchor>,
    /// Câu hỏi, phỏng đoán hoặc bài thử.
    pub input: Option<String>,
    /// JSON những gì người học đã thấy.
    pub output: String,
    /// `answered`, `gated`, `not_found`, `unsure`, `cancelled` hoặc `error`.
    pub outcome: &'static str,
    /// Các trang đã gửi cho model.
    pub pages: Vec<SourceRef>,
    pub model: Option<String>,
    pub prompt: u32,
    /// Từ lúc gửi tới lúc xong, mili giây.
    pub took_ms: u64,
}

pub fn log(conn: &Connection, t: &Turn, now: i64) -> Result<()> {
    let pages: Vec<_> = (t.pages.iter())
        .map(|p| (p.doc.0, p.page.0, p.is_read))
        .collect();
    let anchor = t.anchor.as_ref().map(serde_json::to_string).transpose()?;
    exec(
        conn,
        "INSERT INTO ai_turn(project_id, op, session_uuid, turn_no, trigger, attempt_id, doc_id, page,
                             anchor_json, input_text, output_json, outcome, used_unread, pages_json,
                             model, prompt_ver, timing_json, created_at)
         VALUES(?1, ?2, ?3, ?4, ?5, (SELECT id FROM attempt WHERE id = ?6),
                (SELECT id FROM doc WHERE id = ?7), ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                json_object('total_ms', ?17), ?18)",
        rusqlite::params![
            t.project.0,
            t.op,
            t.session,
            t.turn,
            t.trigger,
            t.attempt,
            t.doc.0,
            t.page.map(|p| p.0),
            anchor,
            t.input,
            t.output,
            t.outcome,
            t.pages.iter().any(|p| !p.is_read),
            serde_json::to_string(&pages)?,
            t.model,
            t.prompt,
            t.took_ms as i64,
            now,
        ],
    )?;
    Ok(())
}
