-- zbook.db, phiên bản 1. Không sửa file này sau khi phát hành: đổi schema bằng một bước nâng cấp mới.
CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;   -- store_uuid, schema

CREATE TABLE project(
  id INTEGER PRIMARY KEY, uuid TEXT NOT NULL UNIQUE, name TEXT NOT NULL,
  folder TEXT NOT NULL UNIQUE, sort_key TEXT NOT NULL,
  opened_at INTEGER, removed_at INTEGER,
  layout_json TEXT                      -- pane, tab, vị trí cuộn, mức zoom (LIB-06)
) STRICT;

CREATE TABLE doc(
  id INTEGER PRIMARY KEY AUTOINCREMENT, -- page_id của text.db dựa vào số này; xem 3.6
  hash BLOB NOT NULL UNIQUE,            -- BLAKE3 toàn bộ nội dung file
  title TEXT NOT NULL, page_count INTEGER,          -- NULL khi chưa mở được
  size INTEGER NOT NULL,
  state TEXT NOT NULL DEFAULT 'checking'
    CHECK(state IN ('checking','ok','locked','broken')),
  broken_reason TEXT,
  crash_pages TEXT NOT NULL DEFAULT '[]',   -- [[trang, số lần làm PDFium sập], …]; từ 2 lần thì không tự vẽ (5.1)
  page_theme TEXT NOT NULL DEFAULT 'original' CHECK(page_theme IN ('original','soft','dark')),
  finished_at INTEGER,                  -- "xong" chỉ do người dùng xác nhận
  added_at INTEGER NOT NULL
) STRICT;

CREATE TABLE doc_path(                  -- một nội dung có thể nằm ở nhiều chỗ
  doc_id INTEGER NOT NULL REFERENCES doc(id), path TEXT NOT NULL,
  size INTEGER NOT NULL, mtime INTEGER NOT NULL, seen_at INTEGER NOT NULL,
  PRIMARY KEY(doc_id, path)
) STRICT, WITHOUT ROWID;
CREATE INDEX doc_path_by_path ON doc_path(path);

CREATE TABLE note(
  id INTEGER PRIMARY KEY AUTOINCREMENT, project_id INTEGER NOT NULL REFERENCES project(id),
  rel_path TEXT NOT NULL,               -- đúng như trên đĩa
  path_key TEXT NOT NULL,               -- rel_path viết thường theo Unicode: NTFS coi "Ghi Chú.md" và "ghi chú.md" là một
  title TEXT NOT NULL, sort_key TEXT NOT NULL,
  content_hash BLOB,                    -- NULL: note mới, chưa từng ghi file
  removed_at INTEGER,                   -- không xóa dòng, để lần diễn đạt còn chỗ bám; không hồi sinh dòng cũ
  CHECK(path_key <> '')
) STRICT;
CREATE UNIQUE INDEX note_live ON note(project_id, path_key) WHERE removed_at IS NULL;

CREATE TABLE project_doc(
  project_id INTEGER NOT NULL REFERENCES project(id),
  doc_id INTEGER NOT NULL REFERENCES doc(id),
  sort_key TEXT NOT NULL,               -- khóa dạng phân số để kéo xếp chỉ sửa 1 dòng
  companion_note_id INTEGER REFERENCES note(id) ON DELETE SET NULL,
  removed_at INTEGER,                   -- gỡ mềm để Hoàn tác
  PRIMARY KEY(project_id, doc_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX project_doc_by_doc ON project_doc(doc_id);

CREATE TABLE doc_view(                  -- vị trí đọc gần nhất, dùng cho "Đọc tiếp"
  doc_id INTEGER PRIMARY KEY REFERENCES doc(id),
  page INTEGER NOT NULL, y_frac REAL NOT NULL, zoom REAL NOT NULL, fit TEXT NOT NULL,
  updated_at INTEGER NOT NULL
) STRICT;

CREATE TABLE page_read(
  doc_id INTEGER NOT NULL REFERENCES doc(id), page INTEGER NOT NULL,
  dwell_ms INTEGER NOT NULL DEFAULT 0,
  is_read INTEGER NOT NULL DEFAULT 0, source TEXT,   -- auto | manual | mark | learned
  skipped INTEGER NOT NULL DEFAULT 0,                -- PRO-06
  updated_at INTEGER NOT NULL, PRIMARY KEY(doc_id, page)
) STRICT, WITHOUT ROWID;

CREATE TABLE mark(                      -- highlight và "còn vướng"
  id INTEGER PRIMARY KEY, uuid TEXT NOT NULL UNIQUE,
  kind TEXT NOT NULL CHECK(kind IN ('highlight','stuck')),
  doc_id INTEGER NOT NULL REFERENCES doc(id), page INTEGER NOT NULL,   -- trang đầu, để tra nhanh
  anchor_json TEXT NOT NULL, color INTEGER, resolved_at INTEGER,
  created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX mark_by_page ON mark(doc_id, page);

CREATE TABLE attempt(                   -- Lần diễn đạt; nguồn cho quiz sau này
  id INTEGER PRIMARY KEY, uuid TEXT NOT NULL UNIQUE,
  parent_id INTEGER REFERENCES attempt(id),          -- lần trước, khi "Sửa và kiểm lại"
  doc_id INTEGER NOT NULL REFERENCES doc(id), page INTEGER NOT NULL,
  note_id INTEGER REFERENCES note(id) ON DELETE SET NULL,
  anchor_json TEXT NOT NULL, learner_text TEXT NOT NULL,
  headline TEXT,                        -- unverifiable | conflict | unsure | extra | missing | coverage_unknown | match
  result_json TEXT,                     -- từng ý: nhãn, câu gốc, cụm lệch, vì sao; ý còn thiếu
                                        -- headline và result_json NULL khi chỉ tự so
  created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX attempt_by_page ON attempt(doc_id, page);

CREATE TABLE ai_turn(
  id INTEGER PRIMARY KEY, project_id INTEGER REFERENCES project(id),
  op TEXT NOT NULL CHECK(op IN ('define','ask','check','dispute','summary')),
  session_uuid TEXT NOT NULL,           -- gom các lượt của một câu hỏi
  turn_no INTEGER, trigger TEXT,        -- start | guess | attempt | more_hint | explain | next_step
  attempt_id INTEGER REFERENCES attempt(id),         -- cho check, dispute
  doc_id INTEGER REFERENCES doc(id), page INTEGER,   -- để vẽ chấm ở lề mở lại thẻ
  anchor_json TEXT, input_text TEXT,    -- câu hỏi, phỏng đoán hoặc bài thử
  output_json TEXT,
  outcome TEXT NOT NULL,                -- answered | gated | not_found | unsure | cancelled | error
  used_unread INTEGER NOT NULL DEFAULT 0,            -- đã bấm "Vẫn hỏi"
  pages_json TEXT NOT NULL DEFAULT '[]',             -- [[doc_id, page, is_read], …] đã gửi cho model
  model TEXT, prompt_ver INTEGER, timing_json TEXT, created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX ai_turn_by_page ON ai_turn(doc_id, page);

CREATE TABLE recent_search(query TEXT PRIMARY KEY, used_at INTEGER NOT NULL) STRICT;
