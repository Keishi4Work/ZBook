-- zbook.db, phiên bản 4. Không sửa file này sau khi phát hành.
-- Nơi nhận file mới khi người dùng không chọn thư mục nào. Không khóa ngoại: thư mục đã gỡ thì số này không trỏ tới
-- đâu và file mới nằm ngay trong project; hoàn tác việc gỡ trả lại đúng số cũ (folder.id không bao giờ dùng lại).
ALTER TABLE project ADD COLUMN pdf_folder_id INTEGER;
ALTER TABLE project ADD COLUMN note_folder_id INTEGER;
-- 1: PDF, note và thư mục của project đã chung một thứ tự, và đã có hai nơi nhận file ở trên. Project của bản cũ là 0,
-- được xếp lại ở lần mở đầu.
ALTER TABLE project ADD COLUMN one_tree INTEGER NOT NULL DEFAULT 0;
