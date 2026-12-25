-- zbook.db, phiên bản 2. Không sửa file này sau khi phát hành.
CREATE TABLE doc_alias(                 -- nội dung cũ của PDF đã thay bằng bản mới; link trong ghi chú còn mang hash cũ
  hash BLOB PRIMARY KEY, doc_id INTEGER NOT NULL REFERENCES doc(id)
) STRICT, WITHOUT ROWID;
CREATE INDEX doc_alias_by_doc ON doc_alias(doc_id);
