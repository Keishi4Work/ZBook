-- zbook.db, phiên bản 3. Không sửa file này sau khi phát hành.
CREATE TABLE folder(                    -- thư mục người dùng xếp trong project, chứa cả PDF lẫn note
  id INTEGER PRIMARY KEY AUTOINCREMENT, project_id INTEGER NOT NULL REFERENCES project(id),
  rel_path TEXT NOT NULL,               -- "Chương 1/Bài tập", dấu "/", đúng như thư mục thật trong thư mục project
  path_key TEXT NOT NULL,               -- như note.path_key
  sort_key TEXT NOT NULL,
  CHECK(path_key <> '')
) STRICT;
CREATE UNIQUE INDEX folder_by_path ON folder(project_id, path_key);
-- Chỗ của PDF chỉ có trong Zbook: file PDF không dời đi đâu. Note thì nằm đúng trong thư mục thật, nên thư mục của nó
-- đọc từ note.rel_path. NULL: chưa xếp.
ALTER TABLE project_doc ADD COLUMN folder_id INTEGER REFERENCES folder(id) ON DELETE SET NULL;
