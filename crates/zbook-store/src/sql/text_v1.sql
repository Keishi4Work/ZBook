-- text.db, phiên bản 1. Không sửa file này sau khi phát hành: đổi schema bằng một bước nâng cấp mới.
CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;   -- store_uuid phải khớp zbook.db

CREATE TABLE doc_ref(doc_id INTEGER PRIMARY KEY, hash BLOB NOT NULL UNIQUE,
  lang TEXT,                            -- vi | en | mixed, đoán từ chữ đã trích
  outline_json TEXT) STRICT;

CREATE TABLE page(
  page_id INTEGER PRIMARY KEY,          -- doc_id * 100000 + page
  doc_id INTEGER NOT NULL, page INTEGER NOT NULL,
  width REAL NOT NULL, height REAL NOT NULL,         -- point, sau khi xoay
  state TEXT NOT NULL CHECK(state IN ('pending','need_ocr','ready','failed')),
  source TEXT CHECK(source IN ('native','ocr')),
  ocr_reason TEXT,                      -- no_text | broken_text
  quality REAL,                         -- 0..1; dưới ngưỡng thì hiện "OCR mờ"
  text TEXT,                            -- NFC, '\n' cuối dòng
  geom BLOB,                            -- zstd, xem 3.4
  word_count INTEGER, text_rev INTEGER NOT NULL DEFAULT 1,
  tries INTEGER NOT NULL DEFAULT 0, error TEXT
) STRICT;
CREATE INDEX page_todo ON page(state, doc_id, page);
CREATE INDEX page_by_doc ON page(doc_id, page);

CREATE VIRTUAL TABLE page_fts USING fts5(
  body, fold, content='', contentless_delete=1,
  tokenize="unicode61 remove_diacritics 0", prefix='1 2 3');       -- rowid = page_id

CREATE TABLE note_text(note_id INTEGER PRIMARY KEY, project_id INTEGER NOT NULL,
  content_hash BLOB NOT NULL, text TEXT NOT NULL) STRICT;
CREATE VIRTUAL TABLE note_fts USING fts5(
  body, fold, content='', contentless_delete=1,
  tokenize="unicode61 remove_diacritics 0", prefix='1 2 3');       -- rowid = note_id

CREATE TABLE note_link(                 -- quét từ .md mỗi lần lưu; cho dấu ở lề PDF (NOTE-06)
  note_id INTEGER NOT NULL, line INTEGER NOT NULL, link_no INTEGER NOT NULL,
  doc_prefix BLOB NOT NULL,             -- 8 byte đầu của hash, đúng như trong link
  page INTEGER NOT NULL, anchor_json TEXT NOT NULL,
  PRIMARY KEY(note_id, line, link_no)
) STRICT, WITHOUT ROWID;
CREATE INDEX note_link_by_doc ON note_link(doc_prefix, page);

CREATE TABLE key_points(                -- cache ý chính của đoạn gốc
  passage_hash BLOB NOT NULL, model TEXT NOT NULL, prompt_ver INTEGER NOT NULL,
  points_json TEXT NOT NULL, created_at INTEGER NOT NULL,
  PRIMARY KEY(passage_hash, model, prompt_ver)
) STRICT, WITHOUT ROWID;
