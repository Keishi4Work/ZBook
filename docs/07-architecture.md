# 07. Kiến trúc và giải pháp kĩ thuật Zbook

Cập nhật 24/12/2026: **Linux là môi trường chính** (Fedora, GNOME, fcitx5-unikey, theo Keishi 15:46 và 15:51 UTC), Windows vẫn hỗ trợ. Dành cho phiên Claude Code sẽ build app. Đọc cùng `05-product-spec.md` v0.4 (hành vi, mã `PDF-03`, `N4`…), `02-ux-research.md` (kích thước, chuyển động, phím tắt), `06-ui-design.md` (giao diện), `03-ai-harness.md` bản 2 (prompt, schema chi tiết), `04-tech-stack.md` (lý do chọn thư viện).

**Thứ tự ưu tiên khi lệch nhau:** tin nhắn của Keishi, rồi `05`, rồi tài liệu này, rồi `03`/`04`. Mục 15 liệt kê các chỗ tài liệu này cố ý khác `03`/`04`.

**Nhãn:** **[Đo]** đã chạy thử, ghi rõ ở đâu. **[Nguồn]** đọc trực tiếp từ mã nguồn hoặc tài liệu chính thức của thư viện. **[Cần đo]** là phỏng đoán, phải đo trên máy Keishi. Wayland của GNOME là đích chính; phiên X11 không được hỗ trợ cho việc gõ tiếng Việt (11.4). Mọi hằng số không có nhãn là giá trị khởi điểm, đặt trong `zbook-core::tuning` để chỉnh một chỗ.

---

## 1. Tóm tắt quyết định

| # | Quyết định | Lý do ngắn |
|---|---|---|
| A1 | Một app Rust native, GPUI 0.3.0 qua `gpui-kit` =1.1.0 | Keishi ưu tiên Rust native; `04` mục 2 |
| A2 | Lõi nghiệp vụ không phụ thuộc GPUI | Nếu phải bỏ GPUI vì lỗi gõ tiếng Việt thì chỉ thay lớp UI |
| A3 | Ba loại tiến trình con: `zbook --worker` (trích chữ, OCR), `tesseract`, `llama-server` | OCR lỗi hay tràn VRAM không kéo sập app; PDF hỏng được phát hiện ở worker trước (5.1) |
| A4 | Hai file SQLite: `zbook.db` (không mất được) và `text.db` (dựng lại được) | Ghi OCR hàng loạt không chặn ghi tiến độ; hỏng index không đụng dữ liệu người dùng |
| A5 | Note là file `.md`, DB chỉ giữ chỉ mục | Mở được bằng app khác |
| A6 | UI vẽ bằng GPU tích hợp, model chạy trên GTX 1650 Ti | Model đã dùng khoảng 3,2 đến 3,3 trong 4 GB VRAM; tránh hai bên giành nhau |
| A7 | AI là máy trạng thái bằng Rust; model chỉ điền JSON theo schema | Lượt dẫn đường, cổng đọc, kiểm trích dẫn và dòng kết luận phải do code giữ (`05` mục 4.5) |
| A8 | Pane là kiểu dữ liệu chứa tối đa 2 phần tử, không dùng khung dock tổng quát | N8 đúng ngay từ kiểu dữ liệu |
| A9 | Model: **Bolt E4B mặc định**, Bonsai 2 9B chọn được. Mặc định là một dòng `default` ở `models.toml` | Keishi chốt 24/12, 16:36 UTC. Kiểm tra ý hiểu đúng 34/34 lời thử, Bonsai 27/34; đổi lại chậm hơn (khoảng 27 so với 41 token/giây) và tốn thêm khoảng 3 GB RAM (`03`) |
| A10 | Mọi khác biệt giữa Linux và Windows nằm sau trait `Platform` trong `zbook-platform` (2.3) | Linux làm trước, Windows thêm sau mà không sửa lõi |

**Gõ tiếng Việt trong editor GPUI**, rủi ro lớn nhất trước đây, đã chạy đúng trên GNOME Wayland với fcitx5-unikey trong môi trường tự động, sau hai bản vá (mục 13, S1). Còn phải thử trên máy thật của Keishi.

---

## 2. Tổng thể

```
┌────────────────────────── zbook (1 tiến trình, 1 cửa sổ) ──────────────────────────┐
│ Luồng UI (GPUI): vẽ, nhận phím chuột, giữ trạng thái màn hình. KHÔNG đọc đĩa.      │
│    │ gọi service (async)                      ▲ AppEvent                            │
│    ▼                                          │                                     │
│ pdf-render   db-user   db-text   search ×1   io-notes     net (tokio 1 luồng)       │
│ (PDFium)     (ghi)     (ghi)     read ×2     (file, watcher)  (llama HTTP, tải)     │
└─────┬───────────┬─────────┬──────────┬─────────┬──────────────────┬─────────────────┘
      │           ▼         ▼          │         ▼                  ▼ 127.0.0.1 + key
      │        zbook.db   text.db ◄────┘     <project>/*.md     llama-server (GTX)
      ▼
  zbook --worker  (ưu tiên thấp; PDFium riêng) ──► tesseract (0 đến 4 trang cùng lúc, mục 5.3)
```

**App chết kiểu gì thì tiến trình con cũng phải chết theo:**
- **Linux:** đặt `PR_SET_PDEATHSIG = SIGKILL` trong `pre_exec`, rồi kiểm `getppid()` để tránh trường hợp cha đã chết trước đó. Tín hiệu này bắn khi **luồng** tạo ra tiến trình con kết thúc, không phải khi cả app kết thúc **[Đo]**, nên mọi tiến trình con phải được tạo từ một luồng sống suốt đời app (`proc-spawn`), không tạo từ pool. Worker tự làm vậy với `tesseract`. Thêm lớp thứ hai: worker thoát khi stdin đóng.
- **Windows:** một Job Object có cờ kill-on-close. Tạo tiến trình ở trạng thái treo, gán vào Job, rồi mới cho chạy; **không** gán chính app vào Job, nếu không trình duyệt mở từ link trong note cũng bị đóng theo. Dùng cờ `CREATE_NO_WINDOW`.

Chỉ một phiên bản app chạy cùng lúc cho mỗi `data_dir`. Đây là điều kiện an toàn dữ liệu, không chỉ là tiện lợi: hai tiến trình sẽ dọn nhầm file phụ và nháp của nhau, nên phải lấy được khóa trước khi mở DB. Lần mở thứ hai gửi tham số (`zbook://…`, đường dẫn PDF) cho bản đang chạy rồi thoát: Linux dùng khóa `flock` và Unix socket trong `$XDG_RUNTIME_DIR/zbook/`, Windows dùng named pipe. Trên Wayland, app không tự đưa mình lên trước được nếu thiếu `XDG_ACTIVATION_TOKEN`; bản mở sau phải chuyển token này sang bản đang chạy **[Cần thử]**. GNOME từ chối thì chỉ hiện thông báo "Zbook đã sẵn sàng", và như vậy là chấp nhận được.

### 2.1 Workspace Cargo

```
ZBook/
  rust-toolchain.toml        channel = "1.101.0"   (gpui-macros 0.3.0 không build với 1.97)
  Cargo.lock                 luôn commit
  crates/
    zbook-core/     kiểu dữ liệu, quy tắc thuần. Không I/O, không GPUI, không thread
    zbook-platform/ khác biệt giữa Linux và Windows (2.3). Không GPUI
    zbook-store/    SQLite, migration, thư mục project, file note, sao lưu
    zbook-pdf/      bọc PDFium: mở, vẽ, trích chữ và tọa độ, outline
    zbook-ingest/   nhập file, giám sát worker, giao thức worker, OCR, đánh chỉ mục
    zbook-ai/       vòng đời llama-server, HTTP client, 3 thao tác, kiểm trích dẫn, tải model
    zbook-ui/       view GPUI, theme, phím tắt, kéo thả
    zbook/          bin: ghép mọi thứ; tham số --worker vào chế độ worker
  vendor/
    zorite-editor/ zorite-markdown/ gpui-bidi/    fork, đổi sang gpui 0.3.0, giữ LICENSE
    gpui_platform_linux/                          bản 0.3.0 cộng một bản vá bộ gõ, dùng qua [patch.crates-io]
  assets/           icon (cắt metadata), font, prompts/, models.toml
  runtime/          KHÔNG commit: libpdfium.so hoặc pdfium.dll, tesseract/, llama/ (xtask tải, kiểm SHA-256)
  xtask/            fetch-runtime, package, bench, eval, gen-corpus
  tests/fixtures/   PDF nhỏ tự tạo, không dùng tài liệu có bản quyền
```

Chiều phụ thuộc, cấm đi ngược:

```
zbook ─► zbook-ui ─► zbook-ingest ─► {zbook-store, zbook-pdf} ─► zbook-core
                 ├─► zbook-ai ─────────────────────────────────► zbook-core
                 └─► vendor/zorite-editor
```

- `zbook-core`, `store`, `pdf`, `ingest`, `ai` **không được** có `gpui` trong cây phụ thuộc. CI kiểm bằng `cargo tree -i gpui -p <crate>`.
- Chỉ `zbook-ai::net` được mở kết nối mạng (N18). `clippy.toml` cấm `reqwest::Client::new` ở nơi khác.

### 2.2 Trách nhiệm của `zbook-core`

Phần quan trọng nhất phải đúng nằm ở đây, là hàm thuần, test được không cần cửa sổ:

| Module | Nội dung | Phục vụ |
|---|---|---|
| `ids` | `DocId(i64)`, `DocHash([u8;32])`, `PageIx(u32)` tính từ 0, `NoteId`, `ProjectId` | |
| `text::normalize` | NFC, chữ thường, bỏ dấu, đ thành d, nối từ gạch cuối dòng; trả kèm bảng ánh xạ về ký tự gốc | SEA-05, N6 |
| `text::quality` | Chấm lớp chữ hỏng, chất lượng OCR | PDF-15, N24 |
| `anchor` | `Anchor`, link `zbook://`, thuật toán tìm lại đoạn | NOTE-04, 05, N10 |
| `workspace` | `Workspace { panes: ArrayVec<Pane, 2>, focused }` và mọi thao tác mở, kéo, đóng. `Tab` là `Pdf`, `Note` hoặc `Progress` (tab Tiến độ không phải file) | LIB-05, 09, N8 |
| `reading` | `ReadTracker`, nhận đồng hồ từ ngoài | PRO-01 |
| `query` | Phân tích ô tìm, sinh biểu thức FTS5 | SEA-04 đến 08 |
| `gate` | Cổng mềm và `PassageSet` | AI-03, N12 |
| `guide` | Máy trạng thái 3 lượt của Hỏi, vị trí nút giải thích | AI-01, N14 |
| `verify` | So khớp câu trích, độ chép nguyên văn | AI-05, N15 |
| `verdict` | Hạ nhãn thiếu căn cứ, ghép dòng đầu của Kiểm tra ý hiểu | AI-02, N13 |
| `tuning` | Mọi hằng số | |

### 2.3 `zbook-platform`: chỗ duy nhất có `cfg(target_os)`

| Việc | Linux (làm trước) | Windows |
|---|---|---|
| Tiến trình con chết theo app | `PR_SET_PDEATHSIG`, luồng `proc-spawn` | Job Object |
| Ưu tiên thấp cho worker | `nice 10` và `ioprio` mức idle; riêng tiến trình `tesseract` chạy `SCHED_IDLE` | `BELOW_NORMAL` |
| Thay file note an toàn (8.2) | `renameat2(RENAME_EXCHANGE)` | `ReplaceFileW` có bản sao lưu |
| Danh tính file (8.3) | `(st_dev, st_ino)` | Số ổ và file ID của NTFS |
| Thư mục | XDG (3.1) | `%APPDATA%`, `%LOCALAPPDATA%` |
| Thùng rác | Crate `trash`, theo chuẩn freedesktop | Crate `trash` |
| Một phiên bản duy nhất, `zbook://` | Unix socket; file `.desktop` với `MimeType=x-scheme-handler/zbook` | Named pipe; khóa registry của người dùng |
| Chọn GPU cho UI (11.1) | `GPUI_DEVICE_ID` | Vá hàm chọn card |
| Đọc thiết lập "giảm chuyển động" | Portal `Settings`, khóa `org.gnome.desktop.interface enable-animations` | `SPI_GETCLIENTAREAANIMATION` |

GPUI 0.3.0 trên Linux: `register_url_scheme` trả lỗi "unimplemented" [Nguồn: `linux/platform.rs:1164`], nên phải tự cài file `.desktop`. `app_id` của cửa sổ phải trùng tên file đó: `io.github.keishi4work.Zbook` (app thử `spikes` là `io.github.keishi4work.ZbookSpikes`), nếu không GNOME hiện biểu tượng trống.

---

## 3. Dữ liệu

### 3.1 Nơi lưu

```
Linux:    config ~/.config/zbook/config.json     data_dir mặc định ~/.local/share/zbook
Windows:  config %APPDATA%\Zbook\config.json     data_dir mặc định %LOCALAPPDATA%\Zbook
          (Linux theo $XDG_CONFIG_HOME và $XDG_DATA_HOME khi có đặt)

config.json   theme, cỡ chữ, data_dir, ai_enabled, model, đường dẫn .gguf dùng tại chỗ,
              bậc VRAM chạy được gần nhất, tên GPU đã chọn
<data_dir>/
  zbook.db      dữ liệu người dùng, KHÔNG dựng lại được
  text.db       chữ trích, tọa độ, chỉ mục, cache; dựng lại được
  backups/      zbook-<ngày-giờ>-v<schema>.db và userdata.json
  drafts/       bản nháp note chưa vào được file .md, mỗi bản một file (8.2)
  covers/       bìa sách ở trang chủ, vẽ lại được, tên file là hash của PDF
  models/       file .gguf, file .part khi đang tải
  logs/         xoay vòng, tối đa 20 MB, không ghi nội dung tài liệu hay câu hỏi
<thư mục project>
  *.md, assets/*.png; thư mục con có *.md là thư mục trong sidebar (8.6)
  .zbook/project.json    id, tên, thứ tự, thư mục, danh sách PDF (hash, đường dẫn, tên, thư mục)
```

- `zbook.db` là nguồn thật. `project.json` là bản chép để mở lại project trên máy khác hoặc khi mất DB: app ghi sau mỗi thay đổi (gộp 1 giây), chỉ đọc khi mở một thư mục mà DB chưa biết.
- Các chỗ khác trong tài liệu viết đường dẫn kiểu Windows (`drafts\`) vẫn áp dụng cho Linux. Trong DB và `project.json`, đường dẫn tương đối luôn dùng `/`.
- Project mới mặc định ở thư mục Tài liệu của hệ điều hành (`xdg-user-dir DOCUMENTS`, có thể là `~/Documents` hoặc `~/Tài liệu`), trong `Zbook/<tên>`, đổi được lúc tạo. Đổi tên project không đổi tên thư mục. Tên note là tên file; đổi tên note là đổi tên file.
- Thêm lại project hoặc PDF đã gỡ thì **hồi sinh dòng cũ** (`removed_at = NULL`), không chèn dòng mới. So đường dẫn: Linux phân biệt hoa thường, so nguyên byte sau khi giải symlink; Windows chuẩn hóa hoa thường trước. Tên file tiếng Việt có thể ở dạng NFC hoặc NFD: **không** đổi tên file đã có, chỉ chuẩn hóa khi so và khi tìm.
- Đổi `data_dir`: ghi yêu cầu, chuyển file ở lần mở app sau, trước khi mở DB: sao chép, kiểm tra, trỏ sang nơi mới, rồi mới xóa nơi cũ. Màn Cài đặt có nút "Mở lại Zbook để chuyển".
- `meta.ocr_paused` nhớ việc người dùng đã tạm dừng OCR, còn hiệu lực qua lần mở sau.
- Từ chối đặt `data_dir` trong thư mục đồng bộ (OneDrive, Dropbox, Google Drive, Nextcloud) hoặc ổ mạng (đọc loại hệ file bằng `statfs`). Thư mục note thì được phép.

**Vì sao hai file DB.** Spec chọn một kho chung của app; tài liệu này giữ đúng ý đó nhưng tách vật lý làm hai. SQLite chỉ cho một người ghi mỗi file. Nếu chung một file, một giao dịch ghi index dài sẽ làm việc lưu highlight và tiến độ phải chờ. Tách ra cũng cho phép sao lưu nhanh phần quý (dự kiến vài MB) và xóa hẳn phần dựng lại được khi hỏng.

### 3.2 `zbook.db`

`PRAGMA journal_mode=WAL; synchronous=FULL; foreign_keys=ON;` Thời gian là mili giây Unix.

```sql
-- zbook.db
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

CREATE TABLE doc_alias(                 -- bản 2: hash cũ của PDF đã thay bằng nội dung mới
  hash BLOB PRIMARY KEY, doc_id INTEGER NOT NULL REFERENCES doc(id)
) STRICT, WITHOUT ROWID;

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

-- bản 3: thư mục trong project
CREATE TABLE folder(                    -- thư mục người dùng xếp trong project, chứa cả PDF lẫn note
  id INTEGER PRIMARY KEY AUTOINCREMENT, project_id INTEGER NOT NULL REFERENCES project(id),
  rel_path TEXT NOT NULL,               -- "Chương 1/Bài tập", dấu "/", đúng như thư mục thật trong thư mục project
  path_key TEXT NOT NULL,               -- như note.path_key
  sort_key TEXT NOT NULL,
  CHECK(path_key <> '')
) STRICT;
CREATE UNIQUE INDEX folder_by_path ON folder(project_id, path_key);
-- Chỗ của PDF chỉ có trong Zbook: file PDF không dời đi đâu. Note thì nằm đúng trong thư mục thật, nên thư mục của nó
-- đọc từ note.rel_path. NULL: ngay trong project, không ở thư mục nào.
ALTER TABLE project_doc ADD COLUMN folder_id INTEGER REFERENCES folder(id) ON DELETE SET NULL;

-- bản 4: một cây
ALTER TABLE project ADD COLUMN pdf_folder_id INTEGER;   -- nơi nhận PDF mới. Không có khóa ngoại: thư mục bị gỡ rồi
ALTER TABLE project ADD COLUMN note_folder_id INTEGER;  -- hoàn tác thì về đúng id cũ, và lại là nơi nhận
ALTER TABLE project ADD COLUMN one_tree INTEGER NOT NULL DEFAULT 0;  -- project cũ đã được xếp vào hai thư mục có sẵn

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
```

### 3.3 `text.db`

`journal_mode=WAL; synchronous=NORMAL; page_size=8192;`

```sql
-- text.db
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
  ocr_reason TEXT,                      -- no_text | outlined | broken_text
  quality REAL,                         -- 0..1; dưới 0,85 thì hiện "OCR mờ"
  text TEXT,                            -- NFC, '\n' cuối dòng
  geom BLOB,                            -- zstd, xem 3.4
  ocr_engine TEXT,                      -- 'tesseract-5', 'paddleocr-vl-1.8'; trang chữ có sẵn thì NULL
  ocr_pass INTEGER NOT NULL DEFAULT 0,  -- 0 chưa, 1 lượt nhanh, 2 lượt kỹ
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
```

Mọi ghi chép về một trang (chữ, tọa độ, FTS, `state`) nằm trong **một giao dịch**. Vì vậy "trang đã xong" luôn nghĩa là đã tìm được, và tắt app lúc nào cũng tiếp tục được đúng chỗ (N7) mà không cần bảng hàng đợi riêng: hàng đợi chính là `page.state`, cộng bước đối chiếu ở 3.6.

### 3.4 Chữ và tọa độ

- Hệ tọa độ dùng chung cho PDF có chữ, OCR, highlight, kết quả tìm: gốc trên trái, trang **đã xoay và cắt theo CropBox**, chuẩn hóa về `0..65535` mỗi chiều (`u16`). Đổi zoom hay DPI không phải tính lại.
- `geom` là mảng `[x0,y0,x1,y1]` cho từng ký tự Unicode của `text`, 8 byte mỗi ký tự, nén zstd. OCR chỉ có hộp từng từ nên chia đều theo số ký tự. `\n` có hộp rỗng.
- PDFium có thể trả dấu rời (NFD). Khi chuyển sang NFC, hộp của các ký tự bị gộp lấy hợp. Mọi vị trí trong app đếm theo **ký tự Unicode của `text`**, không phải byte.
- Chuỗi đưa vào FTS được sinh từ `text`: nối từ bị gạch cuối dòng, đổi `\n` thành dấu cách. FTS chỉ trả về trang; vị trí chính xác do `text::normalize` tìm lại trên `text` rồi ánh xạ ngược. Cùng một hàm dùng cho cả lúc đánh chỉ mục, lúc tìm và lúc kiểm trích dẫn.

### 3.5 Neo đoạn PDF và liên kết trong note

```rust
pub struct Anchor {
    pub doc: DocHash,
    pub start: TextPos, pub end: TextPos,   // TextPos { page: PageIx, ch: u32 }; cho phép vắt trang
    pub text_rev: u32,
    pub quote: String,                      // nguyên văn, tối đa 2.000 ký tự
    pub before: String, pub after: String,  // 32 ký tự mỗi bên
}
```

Trong note, trích dẫn là markdown thường:

```markdown
> Kỳ vọng có điều kiện là phép chiếu trực giao…
> [Giáo trình Xác suất, tr. 42](zbook://doc/3f9a1c0be27d4418?p=42&s=1203&e=1388&r=1)
```

`doc` là 16 ký tự hex đầu của hash; `p` là số trang người đọc thấy theo thứ tự file, tính từ 1; vắt trang thì thêm `p2`. Chữ trong khối `>` đóng vai trò `quote`, nên link tự đủ, không cần tra DB.

**Tìm lại đoạn**, dừng ở bước đầu tiên thành công:
1. Cùng `text_rev`: dùng thẳng `s..e`, đối chiếu nhanh với `quote`.
2. Tìm `quote` đã chuẩn hóa trong trang đó (neo vắt trang thì tìm trên chữ của các trang ghép lại); nhiều chỗ khớp thì chọn theo `before`/`after`, rồi theo gần `s` nhất.
3. So khớp mờ (≥ 0,85) trong trang đó và hai trang kề.
4. Mở đúng trang, báo "Không còn thấy đúng đoạn này".

Bước 2 và 3 cần cho trường hợp OCR lại làm đổi chữ. Neo của `mark` được cập nhật sang `text_rev` mới khi tìm lại được; file note của người dùng thì **không** tự sửa.

Chữ chép từ AI là khối callout: `> [!ai] Từ AI` rồi nội dung. Bản fork editor thêm loại callout này (bản gốc chỉ có 5 loại của GitHub) [Nguồn]. Obsidian vẫn hiện nó như một khối trích dẫn.

### 3.6 Giữ hai DB khớp nhau

SQLite cấp lại số `id` cũ sau khi khôi phục bản sao lưu, kể cả với `AUTOINCREMENT` **[Đo]**. Nếu bỏ qua, một PDF mới có thể thừa hưởng chữ của cuốn sách khác. Hai DB cũng không commit cùng lúc. Vì vậy **mỗi lần mở app** chạy `store::reconcile`:

1. So `(doc.id, doc.hash)` với `doc_ref`. Cùng hash khác id: đổi lại theo hash. Hash lạ: xóa khỏi `text.db`.
2. `doc` thiếu `doc_ref`, hoặc số dòng `page` khác `page_count`: đưa lại vào hàng trích chữ.
3. Xóa `note_text`, `note_fts`, `note_link` của `note_id` không còn hoặc lệch `content_hash`, rồi đánh chỉ mục lại.
4. Khôi phục `zbook.db` từ sao lưu thì đổi `store_uuid` để buộc chạy lại đủ ba bước trên.

---
## 4. Concurrency: giữ UI luôn mượt

### 4.1 Luật cho luồng UI

Luồng UI chỉ dựng view và đọc trạng thái có sẵn trong bộ nhớ. **Cấm** trên luồng này: đọc ghi file, gọi SQLite, gọi PDFium, chuẩn hóa chuỗi dài hơn một trang, `block_on`, chờ khóa có thể bị giữ bởi luồng khác. Mỗi khung hình có 16,6 ms; phần của app nhắm dưới 8 ms ở p95.

### 4.2 Các luồng

| Luồng | Số | Việc | Ghi chú |
|---|---|---|---|
| UI | 1 | GPUI | |
| `pdf-render` | 1 | Mọi lời gọi PDFium trong tiến trình chính | PDFium không an toàn đa luồng; hàng đợi ưu tiên 4.3 |
| `db-user` | 1 | Ghi `zbook.db` | Gộp giao dịch 50 ms; hàm quan trọng trả `Future` khi đã commit |
| `db-text` | 1 | Ghi `text.db` | Mỗi giao dịch tối đa 32 trang hoặc 100 ms |
| `search` | 1 | Một kết nối đọc riêng cho tìm kiếm | Hủy bằng progress handler so `generation` nguyên tử, không dùng `InterruptHandle` vì có thể hủy nhầm truy vấn vừa bắt đầu |
| `db-read` | 2 | Đọc chung | |
| `io-notes` | 1 | Đọc ghi note, watcher | |
| `io-drafts` | 1 | Ghi bản nháp note | Tách khỏi `io-notes` để ổ chứa note bị treo không làm mất chữ (8.2) |
| `net` | 1 | Tokio `current_thread`: HTTP tới llama-server | Hủy bằng cách drop future |
| `model-load` | 0 đến 1 | Tải và kiểm file model, chỉ có khi người dùng bấm tải | Tách khỏi `net` để câu trả lời không khựng khi ghi vài GB |
| Pool nền của GPUI | theo máy | Đổi màu trang, giải nén `geom`, dựng công thức | Việc thuần CPU, ngắn |

Kết nối đọc mở `text.db` rồi `ATTACH` `zbook.db` ở chế độ chỉ đọc, để lọc theo project và trạng thái đọc ngay trong SQL.

### 4.3 Quy ước trao đổi

- UI gọi service bằng hàm `async` trả về `Task`. Với việc **đọc** (tìm, vẽ, AI), view giữ `Task`; đóng view thì việc tự hủy.
- Việc **ghi** không bao giờ thuộc về view. Editor đưa bản chụp nội dung cho `io-notes`, và luồng này chịu trách nhiệm tới khi ghi xong (8.2).
- Mỗi yêu cầu có thể bị thay thế (tìm kiếm, vẽ trang, thẻ AI) mang một số `generation`. Kết quả về với số cũ bị bỏ.
- Service báo thay đổi qua một `flume` channel `AppEvent`. Một task trên luồng UI rút channel, **gộp** sự kiện theo khung hình rồi cập nhật Entity. Tiến độ OCR báo tối đa 4 lần mỗi giây.
- Ưu tiên của `pdf-render`: (0) mảnh đang nhìn thấy ở pane focus, (1) mảnh đang nhìn thấy ở pane kia, (2) kích thước trang khi mở file, (3) một màn hình kế tiếp theo hướng cuộn, (4) ảnh nhỏ. Yêu cầu ra khỏi vùng nhìn bị rút khỏi hàng đợi trước khi chạy.
- PDFium không ngắt được giữa chừng. Trang quá nặng (> 100 ms) được ghi nhớ và lần sau chỉ vẽ theo mảnh.

---

## 5. Luồng 1: nhập PDF, trích chữ, OCR, chỉ mục

Số đo, model đã so và lý do của phần OCR: [`10-ocr.md`](10-ocr.md). Là đề xuất, Keishi chưa duyệt.

```
thả file ─► hiện ngay tên file ở sidebar (chưa cần đọc nội dung)
   └► băm BLAKE3 (2 file song song) ─► đã có hash? ── có ─► chỉ thêm project_doc
                                              └ chưa ─► doc + project_doc ─► worker
worker: mở file ─► kích thước trang, outline ─► từng trang: trích chữ ─► chấm chất lượng
   ├ dùng được        ─► page.state = ready, ghi FTS
   ├ không có chữ     ─► need_ocr (no_text, hoặc outlined nếu là nét vẽ)
   └ lớp chữ hỏng     ─► need_ocr (broken_text)
need_ocr ─► vẽ xám 200 đến 300 dpi ─► tesseract ─► chữ, tọa độ, độ tin cậy ─► ready | failed
```

**N1 (50 file trong 2 giây).** Danh sách hiện từ tên file trước khi băm. Hàng chưa có hash sống trong bộ nhớ và trong `meta.pending_import` (JSON), nên app sập giữa lúc nhập thì lần sau hỏi làm tiếp. Trùng nội dung chỉ biết sau khi băm: khi đó hàng tạm gộp vào hàng có sẵn, kèm báo "Đã có trong project".

**Mở file không khóa file.** Đọc PDF qua `std::fs::File` và `load_pdf_from_reader`, để app khác vẫn đổi tên hay xóa file được trên cả hai hệ. Không ánh xạ PDF vào bộ nhớ: trên Linux, app khác cắt ngắn file thì app nhận SIGBUS và sập. Chỉ mở quyền đọc (N11).

### 5.1 Worker

- Cùng file chạy, gọi bằng `std::env::current_exe()` với tham số `--worker`, giao tiếp qua stdin/stdout: khung `u32 độ dài + serde_json`. Ảnh trang không đi qua kênh này. Log ra stderr.
- Tin nhắn vào: `OpenDoc{doc, path, password?}`, `Extract{doc, pages}`, `Ocr{doc, page, dpi}`, `Pause`, `Resume`, `Cancel{doc}`. Ra: `DocInfo`, `PageText`, `PageNeedsOcr`, `PageFailed`, `Progress`, `Broken`.
- Tiến trình chính giữ quyền ghi DB. Worker không mở SQLite.
- Tiến trình chính gửi việc theo lô nhỏ (trích 16 trang, OCR 1 trang), nên đổi ưu tiên có hiệu lực sau tối đa một trang.
- Worker chết hoặc im lặng quá 60 giây: khởi động lại; trang đang làm tăng `tries`; `tries = 2` thì `failed`. **Chỉ khi worker chết trong lúc gọi PDFium** mới cộng một lần vào `doc.crash_pages`; Tesseract lỗi hay quá giờ thì không, vì trang đó vẫn đọc được bình thường. Chết ngay ở `OpenDoc` hai lần thì `doc.state = broken`.
- **Bảo vệ tiến trình chính.** App không vẽ file `broken` hay trang trong `crash_pages`; chỗ đó hiện "Không hiện được trang này" và "Thử lại". Người dùng có thể mở file trước khi worker kiểm xong, nên `pdf-render` ghi `(doc, page)` đang vẽ vào một file đánh dấu ánh xạ bộ nhớ; lần mở app sau mà dấu còn thì cộng một lần vào `crash_pages`. Từ 2 lần thì không tự vẽ nữa, và luôn có nút "Thử lại". Cần 2 lần vì mất điện hay bị tắt ngang đúng lúc đang vẽ cũng để lại dấu. Nhờ vậy khôi phục tab không thành vòng lặp sập.
- Ưu tiên thấp theo 2.3. Tesseract chạy với `OMP_THREAD_LIMIT=1`.
- Mật khẩu PDF chỉ giữ trong bộ nhớ, không lưu.

### 5.2 Khi nào cần OCR

Tính trên từng trang, hàm thuần trong `text::quality`:

1. `no_text`: ảnh phủ trên 50% diện tích và trang có dưới 200 ký tự. Mức 200 để không bỏ sót trang quét có đóng thêm số trang hoặc tên phần mềm.
2. `outlined`: dưới 20 ký tự và không rơi vào mục 1. Vẽ thử ở 50 dpi, có mực trên 0,5% diện tích thì cần OCR (chữ đã chuyển thành nét vẽ); không thì là trang trắng, `ready` với chữ rỗng.
3. `broken_text` nếu có một trong các dấu hiệu: tên font bắt đầu bằng `.Vn` (TCVN3) hoặc `VNI-`; trên 5% ký tự là U+FFFD hoặc vùng riêng; trên 15% từ chứa ký hiệu lạ giữa chữ cái (`®`, `¸`, `µ`, `¶`, `©`…); hoặc tỉ lệ âm tiết tiếng Việt hay từ tiếng Anh hợp lệ dưới 60%. Dấu hiệu cuối áp dụng cho **mọi** trang có chữ, không chỉ chữ tàng hình do phần mềm scan nhúng; trang toàn công thức hoặc bảng số có thể bị nhận nhầm, nên phải có mẫu trong bộ thử.

Các ngưỡng cần chỉnh bằng bộ giáo trình cũ của N24. TCVN3 và VNI là bảng mã cố định nên có thể **chuyển mã thẳng** thay vì OCR, vừa nhanh vừa đúng hơn; để P1, vì spec chốt OCR lại.

### 5.3 OCR

- Thứ tự tìm file đi kèm (PDFium, llama.cpp, Tesseract): `<thư mục chứa binary>/../lib/zbook` (bản đã đóng gói, RPM và AppImage giống nhau), rồi `runtime/` (khi phát triển); riêng Tesseract tìm tiếp trong `PATH`. RPM khai `tesseract` và `tesseract-langpack-vie` ở mức Recommends: dnf cài kèm theo mặc định, thiếu thì app vẫn cài và chạy được. Thiếu Tesseract, hoặc thiếu `vie` hay `eng` trong `--list-langs`: trang chủ và Cài đặt > Nhận dạng chữ đưa lệnh cài kèm nút "Copy", có bản quét đang chờ thì chân sidebar hiện "Chưa đọc được bản scan"; mọi thứ khác vẫn chạy. App kiểm lại mỗi khi cửa sổ được dùng lại, đủ rồi thì tự nhận dạng tiếp.
- Lệnh: `tesseract stdin stdout -l vie+eng --psm 3 --dpi <số đã vẽ> tsv`. Ảnh xám PNM đẩy qua stdin.
- Độ phân giải theo ảnh nhúng, kẹp trong 200 đến 300 dpi; trang không có ảnh nhúng (`outlined`, `broken_text`) thì 300 dpi (tạm chọn, chưa đo); `--dpi` truyền đúng số đã vẽ. Không phóng to ảnh gốc dưới 200 dpi để chạy lại: 5 trang đã thử không tốt hơn.
- `quality` = trung bình độ tin cậy theo từ, có trọng số độ dài, chia 100. **Dưới 0,85 gắn nhãn "OCR mờ"; dưới 0,91 vào hàng đợi lượt kỹ** khi có lượt đó. Hai số này lấy từ 20 trang, để trong cấu hình.
- **Số trang cùng lúc:** cắm điện và AI không chạy là 3, lên 4 khi 30 giây không thao tác; dùng pin là 1; `AiBusy` hoặc tạm dừng là 0. Một worker điều phối các tiến trình `tesseract`; vẽ trang vẫn tuần tự vì PDFium chỉ có một luồng. Trên Linux các tiến trình này chạy `SCHED_IDLE`. Nếu cuộn trang không giữ được N3 trên máy Keishi thì hạ số này trước.
- **Nhường AI:** nhận tín hiệu `AiBusy` thì không phát trang mới; trang đang chạy được làm nốt (khoảng 2 đến 3 giây). Chạy tiếp 2 giây sau khi AI xong.
- **Thứ tự:** trang đang xem và 5 trang kế được OCR ngay, không đợi gì. Phần OCR còn lại đợi trích xong chữ có sẵn của mọi file, rồi theo thứ tự: phần còn lại của file đang mở, **20 trang đầu của từng file khác**, phần còn lại theo thứ tự trong project. Bộ lập lịch là hàm thuần nhận danh sách trang và vị trí xem, trả về trang kế tiếp.
- **Trait `OcrEngine`** (chữ ký ở `10` mục 5) nằm trong worker. M3 chỉ cài Tesseract.
- **Lượt kỹ, sau M3:** PaddleOCR-VL-1.8 đọc lại trang kém bằng GPU khi máy rảnh, thay phiên VRAM với model dạy học; Tesseract vẫn cho hộp từng từ. Chỉ làm nếu trên máy Keishi dưới 20 giây mỗi trang. Cách chạy ở `10` mục 4.5. Trang giữ `state = ready` trong lúc chờ; có kết quả mới thì tăng `text_rev` và ghi lại FTS.

### 5.4 Trạng thái hiển thị

Vòng đời ở `05` mục 4.2 được **suy ra** từ đếm `page.state`, không lưu riêng: chưa có dòng `page` nào hoặc còn `pending` là "Đang kiểm tra"; còn `need_ocr` là "Đang OCR x/y"; hết thì "Sẵn sàng" hoặc "Sẵn sàng, n trang lỗi".

---

## 6. Luồng 2: tìm kiếm

### 6.1 Ba bước cho mỗi lần gõ

| Bước | Khi nào | Truy vấn | Trả về |
|---|---|---|---|
| S1 | Mỗi phím, hủy truy vấn trước | Cụm, từ cuối là tiền tố, **không** xếp hạng, `LIMIT 200` | Trang khớp, hiện ngay |
| S2 | Ngừng gõ 150 ms | Cùng cụm, `ORDER BY rank`, tối đa 5 kết quả mỗi file; đếm theo file | Thứ tự và tổng số |
| S3 | S2 ra dưới 20 trang và có từ 2 âm tiết | `AND` các từ | Thêm vào cuối, dưới nhãn "Có đủ các từ" |

```sql
-- S1, phạm vi project; ?1 = fold:"ky vong co dieu k"*
SELECT rowid FROM page_fts
WHERE page_fts MATCH ?1
  AND rowid/100000 IN (SELECT doc_id FROM u.project_doc
                       WHERE project_id = ?2 AND removed_at IS NULL)
LIMIT 200;
```

**[Đo]** trên máy cloud 4 nhân, SQLite 3.55, một kho 30.000 trang giả lập (250 PDF), mỗi truy vấn hai âm tiết, 60 lần:

| Truy vấn | p50 | p95 |
|---|---|---|
| S1, lọc project 50 PDF | 1,3 ms | 9,1 ms |
| S2, cụm xếp hạng, lọc project | 9,2 ms | 29,4 ms |
| Đếm theo file, lọc project | 7,8 ms | 21,4 ms |
| S3, AND xếp hạng, mọi project | 28,6 ms | 49,4 ms |

S1 có thể dùng hết 200 chỗ cho vài file đầu; S2 sửa lại trong 150 ms. "Xem thêm n kết quả" gọi `more(doc_id, offset)`.

Kho chung không làm chậm tìm trong một project. Số này nằm trong N4 (100 ms và 300 ms), còn phải đo lại trên máy Keishi với dữ liệu thật. Vẫn giữ trait `TextIndex` để có thể thay bằng Tantivy nếu p95 thực tế vượt 50 ms.

### 6.2 Quy tắc truy vấn

- Tách từ theo đúng luật của `unicode61`: dãy chữ và số. Người dùng gõ gì cũng được đưa vào trong ngoặc kép đã escape, không bao giờ nối thẳng vào cú pháp FTS5.
- Từ có dấu hoặc có "đ": tìm ở `body`, rồi bổ sung từ `fold` xếp sau. Từ không dấu: chỉ `fold`.
- `"cụm trong ngoặc"`: khớp chính xác, từ cuối không phải tiền tố, không chạy S3.
- Phạm vi: file này, project này, mọi project. Note tìm song song bằng `note_fts`.

### 6.3 Đoạn trích và tô sáng

FTS chỉ cho biết trang. App đọc `page.text` của các hàng **đang nhìn thấy** trong danh sách ảo hóa, tìm vị trí bằng `text::normalize`, cắt đoạn khoảng 120 ký tự quanh chỗ khớp. Khi mở trang, `geom` cho ra khung tô sáng. `Ctrl+F` trong file dùng cùng đường này với phạm vi một file.

### 6.4 Danh sách không nhảy

`SearchSession` giữ mục đang chọn theo `page_id + vị trí`, không theo số thứ tự. Khi người dùng đã chọn một kết quả, kết quả mới (từ S2, S3 hoặc OCR vừa xong) chỉ được **thêm vào cuối nhóm**, không đảo thứ tự. Ô tìm rỗng hiện `recent_search`.

`SearchSession.origin` nhớ `(pane, tab, ViewAnchor)` lúc bắt đầu tìm: `Esc` về đó. `↑↓` xem trước trong một tab xem trước và **không** ghi vào lịch sử; `Enter` thì ghi.

### 6.5 Mở nhanh `Ctrl+P`

Khớp gần đúng bằng `nucleo-matcher` trên tên file đã bỏ dấu, nằm sẵn trong bộ nhớ. Gõ `>` thì khớp danh sách lệnh.

---

## 7. Luồng 3: đọc PDF

### 7.1 View

`PdfView` tự viết, không dùng `gpui-pdf` (thư viện này theo `gpui-pre` và `hayro`), nhưng nên đọc nó để học cách ảo hóa trang và chọn chữ.

- **Bố cục trước, ảnh sau.** Kích thước mọi trang có sẵn từ bảng `page` hoặc lấy một lần khi mở. Trang chưa vẽ là khung trống đúng cỡ nên không nhảy.
- **Vị trí** là `ViewAnchor { page, y_frac }`, không phải pixel. Đổi zoom, kéo vạch chia, đổi DPI đều giữ điểm đọc.
- **Mảnh ảnh.** Trang được vẽ một lần rồi cắt thành dải cao 512 px. Zoom lớn (trang vượt 12 megapixel) thì chỉ vẽ dải nhìn thấy bằng `clip`. Mỗi khung hình nhận tối đa 2 dải mới, để việc nạp texture không làm khựng.
- **Cache RAM** theo byte, LRU, khóa `(doc, page, bậc zoom, màu trang, dải)`, trần 256 MB.
- **Texture** do GPUI quản: 0.3.0 tự loại ảnh đã bỏ và giữ tối đa 64 MB texture ảnh không còn hiển thị, app không chỉnh được [Nguồn: `gpui` `window.rs:1228`]. Hệ quả: quay lại tab cũ có thể phải nạp lại, nên bộ hạn chế 2 dải mỗi khung phải tính cả lần nạp lại. Vẫn gọi `cx.drop_image` khi loại khỏi cache để trả bộ nhớ sớm.
- **Zoom và kéo vạch chia:** phóng ảnh cũ ngay, vẽ lại sau khi dừng 120 ms.
- **Cuộn nhanh:** hiện ảnh nhỏ (rộng 160 px) của trang nếu có, không thì khung trống; bỏ qua trang lướt qua dưới 80 ms.
- **Màu trang:** đổi màu trên bitmap ở pool nền. "Tối" đảo độ sáng; "Dịu" nhân với `#F6EEDD`. Đổi chế độ thì ảnh cũ ở lại tới khi có ảnh mới.
- **N2:** giữ handle PDFium của 8 file gần nhất và dải đang nhìn thấy của 6 tab gần nhất.

### 7.2 Chọn chữ

Bấm chuột tìm ký tự gần nhất trong `geom`, kéo theo thứ tự ký tự của `text`. Khung vẽ gộp theo dòng. PDF có chữ và trang OCR dùng chung một đường.

**Chọn bằng bàn phím** (N19, vì L3 và L4 cần chọn đoạn): action `ToggleCaret` đặt con trỏ chữ vào trang; mũi tên di chuyển, `Shift` cộng mũi tên chọn, `Enter` mở thanh thao tác, `Esc` thoát.

Trang chưa `ready` thì hiện câu ở `05` mục 4.2 và đẩy trang lên đầu hàng OCR.

### 7.3 Lịch sử vị trí

Mỗi pane có một ngăn xếp `(doc, ViewAnchor)`. Chỉ các cú nhảy (link, kết quả tìm, mục lục, nguồn AI, nhảy trang) được ghi; cuộn thì không. Chip "Quay lại tr. 42" ẩn sau khi cuộn 2 trang.

### 7.4 Tiến độ đọc

`PdfView` báo mỗi giây cho `ReadTracker` danh sách `VisiblePage { page, page_frac, viewport_frac }`, kèm trạng thái focus cửa sổ và lần thao tác cuối. `ReadTracker` là hàm thuần có đồng hồ giả để test, áp quy tắc ở `05` mục 4.6, và chỉ phát `PageBecameRead` một lần. Thời gian xem được ghi DB mỗi 5 giây và khi rời trang.

- Tính cho **mọi** pane PDF đang nhìn thấy khi app có focus và còn thao tác trong 60 giây, kể cả khi người học đang gõ note ở pane bên cạnh.
- Trang đang **xem trước** từ kết quả tìm không được tính, cho tới khi người dùng `Enter`, bấm vào trang hoặc cuộn.
- Trang chưa có `word_count` (chờ OCR) dùng ngưỡng 30 giây.
- Đánh dấu tay "chưa đọc" đặt `dwell_ms = 0` và `source = 'manual'`; trang chỉ tự thành đã đọc lại sau một lần xem mới đủ thời gian.

---

## 8. Luồng 4: note

### 8.1 Editor

Fork `zorite-editor` 0.11.17 trong `vendor/`. Nó đã có ẩn cú pháp quanh con trỏ, bảng, checkbox, ảnh, công thức qua provider, `set_search`, sự kiện `OpenLink`, và chỉ vẽ dòng trong khung nhìn [Nguồn]. Việc phải thêm:

| Việc | Chỗ |
|---|---|
| Đổi `gpui-pre` sang `gpui` 0.3.0 | `Cargo.toml` của 3 crate vendor |
| Callout `[!ai]` | `zorite-markdown::syntax::AlertKind` |
| Dòng nguồn `zbook://` hiện thành chip "tr. 42" | provider của host |
| Vùng gắn view ngay dưới một đoạn, cho phản hồi Kiểm tra ý hiểu | dùng cơ chế khoảng chừa sẵn của embed; không nằm trong nội dung note |
| Menu `/`, chữ mờ gợi ý, kéo thả đoạn PDF vào đúng dòng | `zbook-ui` |

`zorite-editor` viết lại khối `$$` khi nạp [Nguồn: `lib.rs:438`]. Bỏ bước đó trong bản fork, dạng chuẩn hóa chỉ dùng để hiển thị; nếu không, gõ một chữ ở đầu file cũng làm đổi công thức ở cuối file.

**Bộ gõ đi hai đường khác nhau.** Trên Linux, chữ đang gõ là *marked text* (gạch chân) rồi được chốt cả từ, kèm dấu cách. Trên Windows, Unikey gửi Backspace rồi chèn. Quy tắc cho đường marked text, đường chính:
- Mỗi lần ghép dấu là **một bước Undo**, chụp trước chữ đầu tiên. Bản gốc của editor ghi cả phần đang ghép vào lịch sử, nên Ctrl+Z không xóa được từ đầu tiên **[Đo]**; đã vá (`prototypes/linux-ime-gpui/zorite-editor-0.11.17.patch`).
- Phần đang ghép vẫn nằm trong nội dung editor. Bản chụp để lưu lấy luôn phần đó, để mất điện giữa chừng không mất từ đang gõ.
- Không chạy menu `/`, tự đóng ngoặc, tìm trong note hay đổi vùng hiện ký hiệu markdown theo phần đang ghép; đợi chốt. Phím tắt có Ctrl thì bộ gõ tự chốt trước rồi mới tới app **[Đo]**: Ctrl+A, Ctrl+B, Ctrl+Z đều đúng.
- **Chữ chốt có thể tới sau khi cửa sổ mất focus.** Hàm xử lý mất focus chỉ gọi lưu, không xóa hay khóa editor.
- Ô tìm kiếm chạy truy vấn theo cả phần đang ghép, vì người dùng chờ kết quả hiện ngay khi gõ (N4).

Chuỗi Backspace rồi chèn ký tự của Unikey (Windows, và chế độ giả phím của vài bộ gõ Linux) phải gộp thành một bước Undo. Vòng nạp rồi ghi phải giữ nguyên từng byte ở phần không sửa: test bằng bộ file `.md` thật (Obsidian, CRLF, xuống dòng lẫn lộn, khối `$$`), sửa một chữ rồi so diff.

Editor tự cao theo nội dung, nên `NoteView` bọc nó trong một vùng cuộn. Công thức xếp bằng `ratex-layout` 0.1.16 (MIT) rồi tự vẽ bằng `tiny-skia` (`crates/zbook-ui/src/views/note/math/`) trên pool nền, cache theo nội dung và cỡ chữ; lỗi thì hiện LaTeX gốc. Không dùng `ratex-render`: nó làm rơi dấu tiếng Việt trong `\text{…}` **[Đo]**, nên lời trong công thức vẽ bằng Source Serif 4. **[Cần đo]** độ phủ LaTeX của nó trên công thức trong tài liệu của Keishi.

### 8.2 Lưu

Mục tiêu: chữ người dùng đã gõ luôn nằm ở ít nhất một chỗ trên đĩa, trễ tối đa 2 giây (N9), và không chỗ nào bị xóa khi chưa chắc chỗ kia có nó.

**Một chủ sở hữu.** Mỗi note đang được sửa có đúng một `NoteBuffer` trong `io-notes`, khóa theo `note_id`, giữ: bản chụp mới nhất `Arc<str>`, số lần sửa `rev`, `saved_rev`, trạng thái `Clean | Dirty | Conflict | Missing | Blocked`. Mỗi note có tối đa **một** editor; hai tab cùng note dùng chung nó. Trích dẫn, đổi tên, xóa và watcher đều đi qua `NoteBuffer`, theo thứ tự trên một luồng. Không nơi nào khác được ghi file `.md`.

**`base_hash` đi cùng bản chụp.** Đó là hash của bản trên đĩa mà editor đang dựa vào, và chỉ đổi khi editor đã nhận bản mới hoặc khi app vừa ghi xong. Không bao giờ lấy hash hiện có trên đĩa làm `base_hash` cho chữ đang ở editor. `io-notes` khởi động lại thì mọi editor gửi lại bản chụp, `base_hash` và trạng thái.

**Nhịp.** Mỗi lần sửa, editor đưa bản chụp và `rev`. Lưu sau 500 ms ngừng gõ, và không quá 1,5 giây kể từ thay đổi đầu chưa lưu. "Đã sửa" tính bằng `rev`, không so nội dung.

**Một lần ghi:**
1. Đọc file trên đĩa, tính hash. Khác `base_hash` hoặc không còn file: sang 8.3, không ghi. File người dùng đặt chỉ đọc: không ghi, sang `Blocked` với "Chưa lưu được". Phải tự kiểm, vì đổi tên đè được cả file chỉ đọc.
2. Ghi file tạm `.~zbook-<uuid>.tmp` cùng thư mục, `sync_all`. Ghi cạnh nó file kèm `.~zbook-<uuid>.json` gồm tên note và `base_hash`.
3. Thay file, giữ lại bản bị thay để kiểm.
   - **Linux:** `renameat2(tạm, note, RENAME_EXCHANGE)` đổi chỗ hai file trong một bước; file tạm giờ mang nội dung cũ, chính là "bản sao lưu" nói dưới đây **[Đo: ext4, btrfs]**. Rồi `fsync` thư mục. Trước đó chép quyền (`mode`) của file gốc sang file tạm; note là symlink thì ghi vào file đích, không thay symlink. Hệ file không hỗ trợ (`EINVAL`: FAT, vài ổ mạng và FUSE) thì đổi tên file cũ sang `.bak`, rồi đưa bản mới vào bằng đổi tên **không đè** (`RENAME_NOREPLACE` hoặc tương đương). Không hash lại rồi `rename` đè, vì còn khe mất bản app khác vừa ghi. Đổi lại có một khoảnh khắc không có file; app chết đúng lúc đó thì file kèm lo phục hồi.
   - **Windows:** `ReplaceFileW` có tên file sao lưu. Lỗi 1177 nghĩa là file gốc đang mang tên bản sao lưu: đổi tên nó về ngay [Nguồn: tài liệu Win32 `ReplaceFileW`].

   Tính hash bản sao lưu. Khác `base_hash` nghĩa là app khác vừa ghi xen vào giữa bước 1 và 3: giữ bản sao lưu làm "bản trên đĩa" và sang `Conflict`. Trùng thì xóa bản sao lưu và file kèm.
4. Thành công: `base_hash` = hash vừa ghi, `saved_rev` = `rev` của bản chụp, đọc lại danh tính file (thay file làm inode hoặc file ID đổi, mà 8.3 dùng nó để nhận ra đổi tên). Sau đó cập nhật `note_text`, `note_fts`, `note_link` ở nền.
5. Thất bại: thử lại 3 lần trong 1 giây, rồi sang `Blocked`: hiện "Chưa lưu được", "Thử lại" và "Lưu nơi khác", và tự thử lại mỗi 5 giây, vì watcher không báo khi app khác nhả khóa.

**Bản nháp** do luồng riêng `io-drafts` ghi, để ổ mạng hay ổ đang ngủ treo một lần ghi `.md` thì nháp vẫn chạy. Bản chụp nào sau **1,6 giây** (trễ hơn nhịp lưu 1,5 giây một chút, để lần lưu bình thường không ghi nháp thừa) chưa được xác nhận nằm trong file `.md`, vì bất kì lý do gì (treo, lỗi, xung đột, mất file), đều được ghi vào nháp với cùng nhịp. Nháp cũng không ghi được (thường là hết đĩa) thì nói rõ "Chữ này chưa nằm trên đĩa" và chặn đóng app cho tới khi người dùng lưu nơi khác hoặc tự chọn bỏ.

Mỗi nháp là một file `drafts\<uuid>.json`: `project_uuid`, đường dẫn note, `base_hash`, đường dẫn bản sao lưu nếu có, lý do, giờ, nội dung. Nối về note bằng `project_uuid` và đường dẫn, không bằng `note_id`, vì id có thể bị cấp lại (3.6). Để ngoài SQLite vì nó phải ghi được cả khi DB hỏng, bị khóa hay vừa khôi phục từ sao lưu.
- Chỉ `NoteBuffer` đã tạo ra nháp mới được tự xóa nó, khi `saved_rev` ≥ `rev` trong nháp và không ở `Conflict`. `rev` không so được giữa hai buffer.
- Mở app, hoặc mở lại một note đang có nháp kể cả trong cùng phiên: nháp có nội dung trùng file trên đĩa và không kèm bản sao lưu thì xóa im lặng. Còn lại thì hiện "Có bản chưa lưu của …", với Xem, Khôi phục, Bỏ. Chưa chọn thì nháp còn nguyên, kể cả khi người dùng gõ tiếp vào note đó, kể cả khi note hay project đã bị gỡ.
- "Bỏ" và mọi bản không được chọn đều vào Thùng rác dưới dạng `.md`. Ổ không có Thùng rác (USB, ổ mạng) thì chép vào `<data_dir>\trash\`, chép xong mới xóa bản gốc. Áp dụng cho cả lệnh xóa note.

**File `.~zbook-*` còn sót** được xét khi mở project, theo file kèm: note đang thiếu file mà có bản sao lưu thì đổi tên về; bản sao lưu có hash bằng `base_hash` trong file kèm thì xóa; khác thì mở `Conflict` với nó là "bản trên đĩa". File tạm trùng nội dung file hiện tại thì xóa, khác thì chuyển thành nháp.

**Đóng và thoát.** Đóng tab, đổi project, thoát app: kết thúc phần đang ghép dấu của bộ gõ, lấy bản chụp cuối, rồi **chờ** ghi xong file; quá 2 giây thì chờ nháp thay thế. Khi đóng tab, `io-notes` tự ghi nháp cuối và giành quyền file nháp đó, nếu không `io-drafts` đang ghi dở có thể đè bản cũ lên. File đang bị khóa thì giữ buffer không có editor để thử lại tiếp. GPUI chỉ cho tác vụ async 200 ms khi thoát [Nguồn: `gpui` `app.rs:85`], nên lúc thoát phải chờ đồng bộ trong hàm xử lý; đây là ngoại lệ duy nhất của luật 4.1. Tắt máy có thể không gọi hàm đó, khi ấy dựa vào nhịp 1,5 giây; trên Linux bắt thêm `SIGTERM` để ghi nốt.

**Note mới.** Dòng `note` có ngay, file chưa có (`content_hash` NULL) cho tới chữ đầu tiên. Ghi lần đầu bằng chế độ chỉ-tạo-mới; tên đã có thì thêm số, không bao giờ đè. Tạo bằng `Ctrl+N` thì con trỏ ở tiêu đề, file mang tên tạm `Ghi chú mới.md`, rồi đổi theo tiêu đề **một lần** khi con trỏ rời dòng đó; sau này sửa tiêu đề không đổi tên file. Tạo bằng nút `+` ở sidebar thì tên do người dùng gõ tại chỗ. Bỏ ký tự Windows cấm và tên dành riêng (`CON`, `NUL`…) trên cả hai hệ, để thư mục note chép qua lại được. Tên file tối đa 255 **byte** trên Linux, chữ có dấu chiếm 2 đến 3 byte, nên cắt theo byte ở ranh giới ký tự.

**Đổi tên và xóa** là lệnh trong cùng hàng đợi, chạy sau khi ghi nốt chữ chưa lưu. Đổi tên không đè file có sẵn, và các lần ghi đang chờ chuyển sang đường dẫn mới. Chỉ **xóa** mới hủy các lần ghi còn chờ; nếu không, một lần tự lưu trễ sẽ tạo lại file vừa xóa.

**Định dạng.** Bỏ BOM và đổi CRLF thành LF khi nạp, trả lại đúng kiểu cũ khi ghi; file lẫn hai kiểu thì nhớ theo từng dòng. File không phải UTF-8 chỉ mở để đọc.

### 8.3 Sửa từ bên ngoài

`notify` 9.0.1 theo dõi thư mục project, gộp 300 ms, bỏ qua file `.~zbook-*`. Sự kiện được xử lý trên chính `io-notes`, nên không chạy xen với một lần ghi. Hash tính từ byte thô trên đĩa.

| File trên đĩa | Trong app | Xử lý |
|---|---|---|
| bằng `base_hash` | bất kì | Lưu bình thường |
| khác | chưa sửa | Nạp lại, giữ con trỏ theo dòng, là một bước Undo. Luồng UI chỉ nhận bản mới, cùng `base_hash` mới, nếu buffer sạch từ **trước** lúc bắt đầu đọc file và `rev` **vẫn bằng** khi đọc xong; người dùng vừa gõ thêm thì thành dòng dưới |
| khác | đang sửa dở | `Conflict`: ngừng ghi file, chữ vào nháp, hỏi "Dùng bản nào?" |
| không còn | chưa sửa | `Missing`: tab báo "File đã bị dời hoặc xóa", nội dung còn trên màn hình. Gõ tiếp thì thành dòng dưới |
| không còn | đang sửa dở | Tìm xem có bị đổi tên không; không thấy thì chữ vào nháp và hỏi, không âm thầm tạo lại file |

- `Missing` và `Blocked` tự hết khi file hoặc ổ đĩa trở lại và hash vẫn bằng `base_hash`; khi đó ghi luôn chữ đang chờ. Nhiều app lưu bằng cách xóa rồi tạo lại, và ổ USB có thể rút ra cắm vào.
- **Giải quyết xung đột:** "Giữ cả hai" là nút chính: chép bản từ app khác ra `<tên> (2).md` (chỉ-tạo-mới, tên đã có thì tăng số), xong mới ghi bản trong Zbook vào file gốc. Chọn một bản thì ghi bản được chọn xong, đưa bản kia vào Thùng rác, rồi mới xóa nháp. Trước khi ghi vẫn kiểm hash, vì file có thể lại đổi trong lúc người dùng đang cân nhắc. Đóng tab khi chưa chọn thì nháp còn đó và lần mở sau hỏi lại.
- Kiểm tra trong bảng chạy **ngay trước mỗi lần ghi**, không chỉ khi watcher báo. Note bị đổi tên từ ngoài được nhận lại theo cặp sự kiện đổi tên của watcher hoặc danh tính file (2.3); `content_hash` chỉ dùng khi đúng một file khớp, vì note rỗng hay note mẫu trùng nhau.

### 8.4 Trích dẫn hai chiều

- PDF sang note: `ExcerptDrop { anchor, text }` chèn khối ở 3.5 dưới dạng **một** bước Undo. Không có note đang mở ở pane kia thì dùng `project_doc.companion_note_id`, tạo nếu chưa có. Note kèm có thể đang mở ở một tab khuất và còn chữ chưa lưu, nên: note có editor, kể cả ở tab khuất, thì chèn vào editor đó và để nó gửi bản chụp; chỉ khi không có editor nào, `NoteBuffer` mới tự chèn. Không bao giờ nối thẳng vào file.
- Note sang PDF: `OpenLink("zbook://…")` đi qua `anchor::resolve`, mở ở pane còn lại và nháy sáng đoạn. Đang có một pane thì mở pane thứ hai: đây là hành động do người dùng bấm link, không phải app tự chia. Link `http(s)` mở trình duyệt; giao thức khác bị bỏ qua.
- Dấu ở lề PDF: `PdfSource::quotes` đọc `note_link` theo `doc_prefix` rồi tìm lại từng đoạn (mục 3.5); đọc lại mỗi khi có note vừa lưu.
- Trang có trích dẫn được tính là đã đọc (`source = 'mark'`), ghi **một lần lúc trích**. Quét lại `note_link` không được đánh dấu lại, nếu không trang người học vừa đặt "chưa đọc" sẽ tự đổi về.

*Mục 8.2 và 8.3 đã chỉnh theo bản cài đặt ở PR 7 (`notes/durability.rs`, lý do trong `docs/STATUS.md`; hai thứ này có trong `main` khi PR đó được merge).*

### 8.5 Test bắt buộc cho việc không mất chữ

Mỗi dòng là một test tự động. Điều kiện chung: sau khi mở lại app, mọi chữ gõ trước đó hơn 2 giây phải nằm ở file, bản nháp hoặc Thùng rác.

| # | Tình huống |
|---|---|
| D1 | Giết tiến trình ở điểm ngẫu nhiên khi đang gõ, 50 lần, gồm cả giữa ghi file tạm và thay file |
| D2 | File `.md` bị app khác khóa 5 giây trong lúc gõ, giết app khi còn khóa |
| D3 | App khác ghi file đúng giữa bước 1 và bước 3 của một lần lưu, rồi đóng hoặc giết app khi chưa chọn bản nào |
| D4 | File đổi từ ngoài, người dùng gõ một chữ trước khi bản mới nạp xong |
| D5 | Còn nháp từ phiên trước, người dùng bỏ qua lời hỏi, gõ tiếp và lưu thành công, rồi sập lần nữa: phải còn nội dung của cả hai. Làm lại trong cùng một phiên: đóng tab đang xung đột rồi mở lại |
| D6 | Trích vào note kèm đang mở ở tab khuất và chưa lưu, rồi mở tab đó và gõ |
| D7 | Xóa, đổi tên note khi đang gõ; đổi tên trùng file có sẵn; `A.md` và `a.md`; xóa `A.md` rồi tạo lại `A.md` |
| D8 | Rút ổ đĩa chứa note khi đang gõ, cắm lại; ổ treo 10 giây mỗi lần ghi, giết app lúc đang treo; bỏ một bản trên ổ không có Thùng rác |
| D9 | Hết đĩa ở ổ chứa note; hết đĩa ở cả hai ổ rồi bấm đóng app |
| D10 | `zbook.db` hỏng và được khôi phục từ sao lưu khi đang có nháp |
| D11 | Đóng tab và đóng app khi bộ gõ đang ghép dấu |
| D12 | Panic ở luồng UI, `db-user` và `io-notes` khi có chữ chưa lưu, kể cả khi note đang `Conflict` |
| D13 | `Ctrl+N` rồi gõ một đoạn dài ngay dòng tiêu đề, không xuống dòng, giết app |
| D14 | Dời note, đổi tên hay dời cả thư mục khi đang gõ; giết app ở từng bước; app khác vừa sửa file; đích có file trùng tên hoặc là liên kết trỏ ra ngoài |

### 8.6 Thư mục

- **Ghi chú:** thư mục của note là thư mục thật, đọc từ `note.rel_path`. **PDF:** `project_doc.folder_id`, file không dời. Bảng `folder` giữ thứ tự, và giữ thư mục chỉ có PDF hoặc đang rỗng. Thư mục, PDF và ghi chú trong cùng một thư mục dùng chung một dãy `sort_key` nên đứng xen nhau được.
- Dời note và đổi tên thư mục chạy trên `io-notes`, sau khi ghi nốt chữ chưa lưu; còn nháp hoặc đang xung đột thì không dời, và nói rõ note nào ở lại. Mọi bước là đổi tên không đè. Trên đĩa xong mới ghi DB; chết ở giữa thì lần quét sau tự khớp lại.
- Trùng tên ở đích: note thêm số như khi tạo mới, thư mục được dời cũng vậy; đổi tên thư mục thành tên đã có thì báo lỗi.
- Quét thư mục project đi vào thư mục con (tối đa 1.000), bỏ qua thư mục ẩn, liên kết và project khác nằm lồng bên trong. App khác đổi tên thư mục thì nhận ra nhờ hash của note bên trong, PDF trong đó đi theo.
- **Project cũ** (`one_tree = 0`): sau lượt quét lúc mở project, `tidy` dời ghi chú ở ngoài cùng vào "Ghi chú", đặt PDF ở ngoài vào "PDF", rồi đánh dấu trong cùng một giao dịch với PDF. Dừng giữa chừng thì lần sau làm tiếp. Ổ chưa gắn thì chưa làm. Ghi chú ở lại khi còn nháp, không đọc được, hoặc dời đi thì hỏng một liên kết tương đối (`core::links`: tìm nhóm lớn nhất dời được mà không cắt liên kết nào).
- `zbook-core/src/links.rs`; `zbook-store/src/folder.rs`, `notes/moves.rs`; `zbook/src/library/folders.rs`; `zbook-ui/src/model/tree.rs`.

---

## 9. Luồng 5: AI

`03-ai-harness.md` giữ prompt, schema JSON và lý do. Mục này quy định cấu trúc, vòng đời và các bất biến.

### 9.1 Vòng đời `llama-server`

```
Off ─► NoModel ─► Downloading ─► Stopped ─► Starting ─► Ready ⇄ Busy
                                   ▲           │ lỗi       │ rảnh 10 phút
                                   │           ▼           ▼
                                   │        Failed ◄── (2 lần khởi động lại) 
                                   └───────────────────── Stopped
```

- **Nạp sẵn** (Keishi, 25/12): 2 giây sau khi cửa sổ hiện, app nạp model ở nền để câu hỏi đầu tiên không phải chờ. Có công tắc trong Cài đặt, mặc định bật, chỉ khi đã có model. Tắt thì khởi động ở lần gọi AI đầu tiên. Câu hỏi gõ trước khi xong nằm trong thẻ, tự chạy khi `Ready`.
- Rảnh 10 phút thì app **dừng tiến trình** để trả VRAM. Đang nạp sẵn thì cửa sổ còn được dùng là chưa rảnh: 10 phút tính từ lúc chuyển sang cửa sổ khác, quay lại thì nạp lại (`LlamaServer::keep`, `Inner::warm`). Không dùng `--sleep-idle-seconds`: một cơ chế, một trạng thái, dễ test hơn.
- `/health` được hỏi mỗi 200 ms khi khởi động, quá 60 giây là lỗi.
- Tiến trình chết sau khi đã `Ready`: giữ yêu cầu hiện tại, khởi động lại, chạy lại **một** lần. Quá 2 lần trong 10 phút thì `Failed`, thẻ hiện "AI đang tắt" và "Thử lại". Xuống bậc VRAM lúc khởi động **không** tính vào 2 lần này, để luôn tới được bậc CPU.

**Bậc thang VRAM**, báo "Sẽ chậm hơn" mỗi khi đi xuống. Đi xuống khi khởi động thất bại, **hoặc** khi tốc độ sinh đo được trong `timings` thấp hơn một nửa mức đã nhớ cho bậc đó trong 3 lượt liền. Trên Linux, thiếu VRAM thường làm server báo lỗi ngay lúc nạp. Dấu hiệu thứ hai chủ yếu cho Windows, vốn có thể lặng lẽ dùng RAM chung nên server vẫn chạy nhưng rất chậm **[Cần đo]**.

| Bậc | Bonsai 2 9B | Bolt E4B |
|---|---|---|
| 0 | 33/33 lớp, 16K (số Keishi đo) | 37/43 lớp, 8K (số Keishi đo) |
| 1 | 33/33 lớp, 8K | 30/43 lớp, 8K |
| 2 | 24/33 lớp, 8K | 20/43 lớp, 8K |
| 3 | CPU: `--device none -ngl 0` | CPU: `--device none -ngl 0` |

Không tự đổi sang model kia. Bậc chạy được gần nhất được nhớ cho lần sau.

### 9.2 Lệnh khởi động

```
llama-server -m <gguf> --host 127.0.0.1 --port <trống>
  --device <GPU rời> -ngl <bậc> -c <bậc> --fit off -np 1 -ctk f16 -ctv f16
  --jinja --no-ui --offline --cache-ram 512
  -b 512 --ctx-checkpoints 8 --checkpoint-min-step 0
```

- **Tắt suy nghĩ ở mọi yêu cầu bằng cả hai tham số**: `chat_template_kwargs: {"enable_thinking": false}` và `thinking_budget_tokens: 0`. Thiếu tham số sau, Bolt vẫn suy nghĩ khi có schema và trả `content` rỗng **[Đo: `ai-eval/README.md`]**. `GenRequest` đặt sẵn cả hai, không cho nơi gọi bỏ qua.
- `LLAMA_API_KEY` ngẫu nhiên mỗi lần chạy, truyền qua biến môi trường.
- **`--device` phải chỉ rõ.** Máy Keishi nhiều khả năng có thêm GPU Radeon trong CPU 4600H, và bản Vulkan thấy cả hai. App chạy `--list-devices` một lần, chọn GPU rời nhiều VRAM nhất, nhớ theo tên.
- **Linux: thử bản CUDA trước, Vulkan là dự phòng.** Báo cáo của người dùng khác cho thấy tốc độ sinh của hai bản gần nhau, còn đọc prompt thì Vulkan chậm hơn ([diễn đàn NVIDIA](https://forums.developer.nvidia.com/t/vulkan-as-alternative-backend-for-llama-cpp/363516)); đọc prompt lại là phần quyết định N16. S3 đo cả hai rồi chọn. Dùng gói CUDA 12.8 thay vì 13.5, vì cần driver ít mới hơn. Bản CUDA không thấy GPU Radeon nên cũng không chọn nhầm.
- **Cần driver NVIDIA chính thức** (Fedora: `akmod-nvidia` từ RPM Fusion). Có `/proc/driver/nvidia/version` là có driver này; nhánh 595 vẫn hỗ trợ GTX 1650 ([NVIDIA](https://www.nvidia.com/en-us/drivers/details/265870/)). Không có thì máy dùng driver mở của Mesa: vẫn chạy bản Vulkan, nhưng báo "Model sẽ chậm vì máy chưa cài driver NVIDIA".
- Đặt `LD_LIBRARY_PATH` tới thư mục của gói llama khi tạo tiến trình, không đặt cho cả app.
- **`--checkpoint-min-step` mặc định là 8.192 token** [Nguồn: README llama-server], dài hơn mọi prompt của Zbook. Đặt 0 để checkpoint có tác dụng, rồi xác nhận bằng `timings` trong phản hồi: ở câu thứ hai cùng đoạn, số token phải đọc lại chỉ nên xấp xỉ độ dài câu hỏi.
- **Đọc prompt lâu không phải là treo.** `return_progress` cùng `-b 512` làm server báo sau mỗi 512 token; app chỉ tắt server khi 5 phút không có báo nào. Trước đó, CPU chậm đọc một mục dài quá 5 phút thì bị tắt rồi làm lại mãi.
- Đặt `-ngl` và `-c` bằng số đã đo thay cho `--fit`, để cùng một máy luôn ra cùng một cấu hình.
- Tên cờ thay đổi theo bản. Ghim một build (`03` đã thử b12939), và có một test chạy `--help` để xác nhận đủ cờ.

### 9.3 Cấu hình model

```toml
# assets/models.toml
[[model]]
id = "bonsai2-9b-q2_0"
file = "Ternary-Bonsai-2-9B-Q2_0.gguf"
sha256 = "1f884aa56aacd2bbbb2e4b7abaead2b1102b74a9c75a23fc33dab916813a384d"
license = "Apache-2.0"
ladder = [ {ngl=33, ctx=16384}, {ngl=33, ctx=8192}, {ngl=24, ctx=8192}, {ngl=0, ctx=8192} ]
paraphrase_judge = true             # tắt nếu không đạt N13

[[model]]
id = "bolt-e4b-q4_k_m"
default = true                      # Keishi chọn 24/12
file = "Nemotron-3.5-Bolt-E4B-Q4_K_M.gguf"
sha256 = "813360d24b7a366bd376f6ad479d4064d33c00568a9ca69eee514832f31f6514"
license = "OpenMDW-1.1"
ladder = [ {ngl=37, ctx=8192}, {ngl=30, ctx=8192}, {ngl=20, ctx=8192}, {ngl=0, ctx=8192} ]
paraphrase_judge = true
```

Tham số lấy mẫu, URL tải và template cũng nằm ở đây. Đổi model mặc định là sửa một dòng, không đụng code. Keishi đã có sẵn cả hai file, nên "Chọn file có sẵn" phải làm trước "Tải": kiểm SHA-256, khớp thì dùng tại chỗ, không chép. Không khớp model nào thì từ chối và nói rõ "File này không phải bản Zbook đã kiểm thử".

### 9.4 Ranh giới code

Ba thao tác theo `05` v0.4: **Hỏi** và **Kiểm tra ý hiểu** là trọng tâm, **Giải nghĩa** là tra cứu ngắn.

```rust
#[async_trait]
pub trait LlmBackend: Send + Sync {
    async fn ensure_ready(&self) -> Result<Readiness, AiError>;
    /// Hủy bằng cách drop stream: đóng kết nối thì server ngừng sinh.
    async fn generate(&self, req: GenRequest) -> Result<BoxStream<'static, Result<Chunk, AiError>>, AiError>;
}
// LlamaServer (thật) · Scripted (test: trả JSON soạn sẵn, có độ trễ, có lỗi)

pub struct Tutor { llm: Arc<dyn LlmBackend>, search: Arc<dyn PassageSource>, log: Arc<dyn TurnLog> }
impl Tutor {
    pub fn define(&self, sel: Anchor) -> TurnStream;                             // AI-09
    pub fn ask(&self, s: &mut AskSession, ev: AskEvent) -> TurnStream;           // AI-01, AI-03
    pub fn check(&self, src: Anchor, learner: String, prev: Option<AttemptId>) -> TurnStream;  // AI-02
    pub fn dispute(&self, attempt: AttemptId, claim: ClaimId, reason: String) -> TurnStream;
    pub fn summarize(&self, target: SummaryTarget, scope: ReadScope) -> TurnStream;
}

pub enum AskEvent { Start, Guess(String), Attempt(String), MoreHint, ExplainStep, NextStep }

pub enum TurnEvent {
    Status(Status),
    Gate(Vec<PageRef>),                       // chỉ có ở trang chưa đọc; code dựng, không gọi model
    Quote(Cited),                             // lượt 1
    OnTrack(LearnerSpan), OffTrack { span: LearnerSpan, source: Cited, why: Guided },   // lượt 2
    Hint(Guided), Question(Guided),
    Sentence(Cited), General(GeneralKnowledge),                                          // lượt 3, Giải nghĩa
    Claim(ClaimResult), Missing(Vec<Cited>), Headline(Headline), LinkQuestion(Guided),   // Kiểm tra ý hiểu
    AlsoUnread(Vec<PageRef>), Done(Outcome),
}
pub enum Outcome { Answered, Gated, NotFound, Unsure { passages: Vec<Passage> }, Unavailable(Reason), Cancelled }
```

`enum ReadScope { ReadOnly, AllForThisTurn }`: chỉ trang đã đọc, hoặc mọi trang cho đúng lượt này. `LearnerSpan` là khoảng ký tự trong lời người học: câu `h_i`, hoặc `wrong_phrase` khi tìm thấy nguyên văn trong câu đó.

### 9.5 Bất biến phải giữ bằng kiểu dữ liệu

1. **Cổng đọc.** `GenRequest` chỉ nhận `PassageSet`, và `PassageSet` chỉ có hai cách tạo: `gate::select(hits, scope)` khi người học tự gõ câu hỏi hoặc xin tóm tắt; `PassageSet::from_selection(anchor)` khi có đoạn đang bôi đen, và cho Giải nghĩa, Kiểm tra ý hiểu. Spec không áp cổng cho đoạn người học đang ở đó.
2. **"Vẫn hỏi".** `ReadScope::AllForThisTurn` cần một `AskAnyway` dùng một lần. Chỉ hai handler được tạo nó: "Vẫn hỏi" (vào lượt 1) và "Viết phỏng đoán" (vào lượt 2). Kiểu dữ liệu không tự chứng minh được có cú bấm, nên quy ước này có test riêng cộng 50 câu của N12.
3. **Một câu hỏi là một `AskSession`.** Đoạn trích được chọn một lần và giữ nguyên qua các lượt, nên trang chưa đọc chỉ mở cho đúng câu đó. Không có gì mang sang câu hỏi sau.
4. **Lượt dẫn đường** do `guide::next(state, event)` quyết định, là hàm thuần (9.7). Lượt 3 chỉ tới từ `ExplainStep` hoặc `NextStep`; model không tự nhảy lượt.
5. **Dòng kết luận do code ghép.** `Headline` chỉ tạo được bởi `verdict::headline`. Trong schema gửi cho model không có trường kết luận chung nào.
6. **Chữ hiển thị.** Chữ thô của model là `RawModelText`, view không nhận kiểu này. Các kiểu được vẽ:

| Kiểu | Tạo bởi | Dùng cho |
|---|---|---|
| `Cited` | `verify::cite`, từ số câu `s_i` có thật trong đoạn. Phần trích hiện **chữ của PDF**, không phải chữ model chép lại | Mọi câu nói về tài liệu |
| `Guided` | `verify::guided`: giới hạn độ dài, lọc chữ lạ, câu hỏi kết thúc bằng "?"; ở lượt 1 và 2 của Hỏi thêm kiểm lộ đáp án | Câu hỏi dẫn, gợi ý, "vì sao lệch", câu nối ý |
| `GeneralKnowledge` | Chỉ thao tác Giải nghĩa | Luôn kèm nhãn "Kiến thức chung, không có trong tài liệu" |

7. **Không ghi note.** `zbook-ai` không phụ thuộc trực tiếp `zbook-store`; nó nhận các trait hẹp `PassageSource` và `TurnLog` do `zbook` ghép vào, trong đó không có hàm ghi note.

### 9.6 Tìm đoạn khi người học tự gõ câu hỏi

Có đoạn đang bôi đen thì dùng đoạn đó và bỏ qua mục này.

1. Bỏ từ hỏi và từ dừng tiếng Việt, tiếng Anh; sinh cả âm tiết đơn và **cặp âm tiết liền nhau** (`"hoi tu"`, `"xac suat"`), vì từ tiếng Việt thường gồm hai âm tiết. Nối bằng `OR`, xếp hạng bm25. Chạy **hai truy vấn riêng**, mỗi truy vấn 20 trang: một chỉ gồm trang có `page_read.is_read = 1`, một gồm mọi trang. Gộp làm một thì trang chưa đọc có thể chiếm hết chỗ và người học bị báo "chưa đọc" oan.
2. Trong mỗi trang chọn cửa sổ khoảng 1.200 ký tự, cắt ở ranh giới đoạn, có nhiều từ khóa nhất.
3. Điểm phủ = tổng trọng số hiếm của các từ khóa có mặt, chia cho tổng của câu hỏi. Ngưỡng "đủ căn cứ" khởi điểm 0,5.
4. Rơi vào ô nào của bảng cổng mềm (`05` AI-03) là quyết định của `gate`, không cần model.
5. **Câu Việt, tài liệu Anh.** Nếu không đoạn nào đủ căn cứ và project có tài liệu khác ngôn ngữ câu hỏi (`doc_ref.lang`), gọi một lượt `{keywords}` chỉ thấy câu hỏi, rồi làm lại từ bước 1 đúng một lần. Lượt này báo "Đang tìm bằng cả tiếng Anh…". Cache theo câu hỏi trong phiên.

### 9.7 Hỏi: dẫn đường theo lượt

`AskSession { question, passages, turn, attempts, asked_questions, more_hints }`

| Sự kiện | Tới | Đầu ra của model |
|---|---|---|
| `Start` | Lượt 1 | `{ "answer_key", "sources": ["s2"], "question" }`, 1 đến 2 số câu |
| `Guess(text)`, `Attempt(text)` | Lượt 2, có bài thử | `{ "h1": {"source","why","status"}, …, "question" }`, `status` là `dung_huong`, `lech` hoặc `khong_chac` |
| `Attempt(text)` khi đang ở lượt 2 | Điểm dừng `khop` hoặc `chua_khop` (`ui/ai.md` mục 3), không hỏi tiếp | Như trên, không có `question` |
| `MoreHint` | Lượt 2, chưa có bài thử | `{ "answer_key", "sources", "hint", "question" }`, tách nhỏ hơn hoặc cho ví dụ tương tự |
| `ExplainStep` | Lượt 3 | `{ "step", "sentences": [{"source","text"}] }`, dưới 120 từ |
| `NextStep` | Lượt 3, bước kế của bài tập | Như trên, kèm tên các bước đã giải thích |

- **Trỏ theo số câu, không chép lại chữ.** Code tách đoạn gốc thành `s1..sn` và lời người học thành `h1..hn`, sinh schema theo đúng số câu của lượt đó (`enum`), rồi tự lấy chữ từ số. Khi phải chép hay tự tách ý, Bolt từng bịa ý của người học từ đoạn gốc rồi báo khớp **[Đo: `ai-eval/README.md`]**. Prompt nguyên văn lấy ở file đó.
- `answer_key` là điều người học cần tự nhận ra. Nó chỉ giúp model chọn đúng câu gốc: **không hiển thị, không stream, không ghi vào thẻ hay log**. Kiểu Rust của nó không có đường nào sang `Guided`.
- Từ đây, `right` là các câu `dung_huong`, `off` là các câu `lech` có `source` khác `none`; `lech` mà `source = none` thì bỏ, không hiện nhận xét.
- **Vị trí nút** là hàm thuần `guide::explain_button(state) -> InMenu | Visible`: `Visible` khi đã có một lần thử hoặc `turn ≥ 2`. Không có trạng thái "khóa".
- **Không hỏi lại câu cũ.** Danh sách `asked_questions` nằm trong prompt, và code so độ giống sau chuẩn hóa: từ 0,7 trở lên là lặp, sinh lại một lần. Vẫn lặp thì bỏ câu hỏi, chỉ hiện gợi ý.
- **Kiểm lộ đáp án ở lượt 1 và 2.** Câu trích nguyên văn hiện ngay khi qua `verify`. Câu hỏi và gợi ý được giữ lại tới khi qua hai bước: code so với `answer_key` để bắt sớm trường hợp rõ (trùng quá nửa cụm 2 âm tiết), rồi **luôn** thêm một lượt gọi ngắn `{ "reason", "gives_final_answer" }`. `answer_key` có thể sai, nên không trùng với nó không có nghĩa là an toàn, và không dùng nó để chấm bài của người học. Bước này bắt buộc nhưng **chưa thử**: 2 trong 6 câu hỏi của Bolt và 1 trong 6 của Bonsai đã để lộ đáp án. Lộ thì sinh lại một lần; vẫn lộ thì chỉ hiện câu trích và nút "Gợi ý thêm". Người học vẫn thấy câu trích trong lúc chờ, nên bước kiểm không kéo dài N16.
- `sources` rỗng, hoặc JSON hỏng sau một lần thử lại: `Unsure`, hiện các đoạn liên quan.
- "Gợi ý thêm" chỉ có ở lượt 1, nên mỗi câu hỏi một lần, vì hỏi thêm câu cùng kiểu khi đang kẹt ít tác dụng (`01` mục 3A). Sau đó còn ô viết thử và nút giải thích.
- **Điểm dừng sau lượt 2** do code chọn: có `off` hợp lệ thì `chua_khop`; không có `off` và có `right` hợp lệ thì `khop`. Không có cả hai thì hiện câu gốc với các nút của `chua_khop`, nhưng không ghi "chưa khớp" **[giả định của tài liệu này]**. "Thử lại" quay về ô viết của lượt 2.
- Câu tra cứu không cần nhận diện riêng: câu trích ở lượt 1 chính là câu trả lời.
- "Tóm tắt giúp tôi" nhận ra bằng mẫu chữ. Lần đầu trả dàn ý từ outline bằng code; PDF không có outline thì dùng dòng đầu mỗi trang trong phạm vi. Yêu cầu lại thì tóm tắt nếu vừa 5 đoạn.

### 9.8 Kiểm tra ý hiểu: hai chiều, code kết luận

**Tìm đích trong note** (`Ctrl+Enter`): `core::anchor::check_target(md, caret)` lấy trích dẫn `zbook://` gần nhất phía trên con trỏ; lời người học là phần từ sau trích dẫn đó tới trích dẫn hoặc tiêu đề kế tiếp. Không có trích dẫn phía trên thì báo "Trích một đoạn PDF vào trên đoạn này để đối chiếu".

```
0  code    chép nguyên văn? (verify::overlap > 80% cụm 4 âm tiết) ─► "Thử nói bằng lời của bạn"
1  code    tách lời người học thành câu h1..hn (tối đa 8), đoạn gốc thành s1..sn
2  model   A: ý chính của đoạn gốc, KHÔNG thấy lời người học; có cache
3  model   B: từng câu của người học so với nguồn        (bắt ý sai tự thêm)
4  model   C: từng ý chính có trong lời người học không  (bắt ý còn thiếu)
5  code    hạ các nhãn thiếu căn cứ xuống "Chưa chắc"
6  model   chỉ khi mọi ý khớp và không thiếu: chạy lại B và C với seed khác, kèm câu nối ý
7  code    verdict::headline ─► dòng đầu
```

```json
A { "points": [ { "source": "s1", "idea": "…" } ] }        // code đánh số k1, k2, …
B { "h1": { "source": "s1|…|none", "why": "…", "status": "khop|trai|khong_co|khong_chac", "wrong_phrase": "…" }, "h2": … }
C { "k1": { "covered_by": "h1|…|none", "status": "co|thieu|khong_chac" }, "k2": … }
```

Schema của B và C sinh theo số câu thật, mọi khóa đều bắt buộc, giữ đúng thứ tự trường (`why` trước `status`). `maxLength` 160 cho `why` và 120 cho `wrong_phrase`, vì Bonsai từng viết lặp tới hết token. B đã thử trên 34 bài bằng cả hai model; A và C mới thử với Bolt: ý chính rút ra hợp lý ở 6/6 đoạn, đối chiếu đúng 24/25 ý (`ai-eval/README.md`, `03` mục 4.6 và 7.1).

**Bước 5, code hạ nhãn.** Nhãn của model chỉ được giữ khi có đủ căn cứ; thiếu thì thành "Chưa chắc":

| Nhãn | Giữ khi |
|---|---|
| Khớp (`khop`) | `source` khác `none` |
| Chưa khớp (`trai`) | `source` khác `none`, và có `why`. `source = none` mà không câu gốc nào trùng chủ đề thì đổi thành "Không có trong đoạn này" |
| Không có trong đoạn này (`khong_co`) | `source` là `none` |

- `wrong_phrase` chỉ dùng để gạch chân. Không tìm thấy nguyên văn trong câu của người học thì gạch cả câu, không hạ nhãn.
- JSON bị cắt hoặc hỏng: thử lại một lần, rồi mọi câu chưa có nhãn thành "Chưa chắc".
- **Không bỏ sót lời người học.** Mỗi câu là một khóa bắt buộc nên model không lờ đi câu nào được. Câu gồm hai ý mà một ý sai thì prompt yêu cầu ghi `trai`; model gắn nhãn sai thì chỉ có lần kiểm thứ hai và N13 bắt được.
- Nhãn đúng nhưng lý do sai là có thật (Bonsai, bài c04) và code không bắt được. Vì vậy câu gốc luôn hiện cạnh nhận xét.
- Hai lần chạy khác nhãn ở ý nào thì ý đó thành "Chưa chắc", rồi mới ghép dòng đầu.

**Bước 7.** `verdict::headline(claims, coverage, agreed)`, với `Coverage` là `Known(ý còn thiếu)` hoặc `Unknown`, đi từ trên xuống, lấy dòng đầu tiên đúng:

| # | Điều kiện | Dòng đầu |
|---|---|---|
| 1 | Không ý nào có nhãn khác "Chưa chắc", hoặc bước B lỗi sau một lần thử lại | "Mình chưa đủ căn cứ để trả lời. Đây là câu gốc để bạn so." |
| 2 | Có n ý "Chưa khớp" | "Có n chỗ chưa khớp với tài liệu." |
| 3 | Có ý "Chưa chắc" | "Mình chắc a ý, còn b ý chưa chắc." |
| 4 | Có ý "Không có trong đoạn này" | "Phần tài liệu có nói thì khớp. n ý không có trong đoạn này." |
| 5 | Còn thiếu n ý chính | "Phần bạn nói khớp với tài liệu. Còn thiếu n ý." |
| 6 | Chưa biết có thiếu ý không: bước A hoặc C lỗi, hoặc C có `khong_chac` | "Phần bạn nói khớp với tài liệu. Mình chưa chắc có thiếu ý nào không." |
| 7 | Còn lại, và `agreed = true` | "Đúng với đoạn này." |

Nếu mọi ý đều "Không có trong đoạn này" thì dòng 4 đổi thành "Đoạn này không nói về các ý của bạn." `agreed = false` ở dòng 7 không xảy ra vì ý lệch đã thành "Chưa chắc"; code vẫn kiểm và trả dòng 1 nếu gặp. Lời dài hơn 8 câu thì các câu dư là "Chưa chắc", kèm lời mời kiểm từng phần.

**Hiện dần.** Dòng đầu phải đứng trước nhưng được tính sau cùng, nên chỗ của nó hiện trạng thái đang làm ("Đang tách ý chính", "Đang so câu 2/4", "Đang kiểm lại lần hai"). Ý "Chưa khớp" hiện ngay khi qua bước 5. Ý "Khớp" hiện là "đang kiểm lại" tới khi xong, để không có nhãn nào đổi từ khớp sang khác trước mắt người học.

**Sửa và kiểm lại.** `check(…, prev)` so câu cũ và mới bằng hash sau chuẩn hóa. Câu không đổi giữ nhãn; B chỉ chạy cho câu đã đổi; C chỉ chạy cho ý chính đang thiếu hoặc từng dựa vào câu đã đổi. Muốn ra dòng 7 thì bước 6 vẫn chạy trên **toàn bộ** lời. Mỗi lần là một dòng `attempt` mới có `parent_id`.

**"Tôi không đồng ý".** Gửi đoạn gốc, ý đang bàn và lý do của người học; **không** gửi nhãn cũ. Chỉ đổi nhãn khi model trỏ được một câu gốc khác (`source` khác lần trước và có thật).

**Bước tiếp.** Dòng 7: một câu nối ý "Vì sao…?". Dòng 1 đến 6: nút "Sửa và kiểm lại".

**Đường lùi N13.** `paraphrase_judge = false` thì bỏ bước 2 đến 7, chỉ đặt câu gốc cạnh câu của người học. Vẫn ghi `attempt`.

**Trích ý chính sớm.** Khi người học trích đoạn sang note và AI đang `Ready`, bước A chạy nền với ưu tiên thấp, bị hủy ngay khi có yêu cầu thật. Không tự khởi động model chỉ để làm việc này.

### 9.9 Lượt gọi và thời gian chờ

| Thao tác | Lượt gọi | Đầu ra tối đa (token) |
|---|---|---|
| Giải nghĩa | 1 | 200 |
| Hỏi, lượt 1 | 1 cộng kiểm lộ; thêm 1 nếu cần từ khóa hai ngôn ngữ | 200 + 80 |
| Hỏi, lượt 2 | 1 cộng kiểm lộ | 250 + 80 |
| Hỏi, lượt 3; Tóm tắt lần hai | 1 | 450 |
| Kiểm tra ý hiểu | A (có cache), B, C; thêm B và C nếu có thể ra "Đúng" | 300; 120 × số câu + 40; 150 |
| "Tôi không đồng ý" | 1 | 250 |

- Mỗi lượt được thử lại tối đa một lần, seed khác, giữ nguyên tiền tố prompt.
- Thứ tự prompt: quy tắc cố định và đoạn trích trong `system`; câu hỏi, bài thử, lời người học trong `user`. `03` đã đo rằng để chung thì model phải đọc lại gần hết. B và C dùng chung đoạn trích nên nằm liền nhau.
- Stream: bộ đọc JSON tăng dần phát ra từng phần tử mảng ngay khi phần tử đó đóng ngoặc; `verify` kiểm rồi mới hiện.

**Câu đầu của Hỏi và Giải nghĩa** ≈ (token phải đọc ÷ tốc độ đọc) + (khoảng 80 token ÷ tốc độ sinh). Phần sau là khoảng 2 giây với Bonsai và 3 giây với Bolt, theo số Keishi đo. **Tốc độ đọc prompt trên GTX 1650 Ti chưa ai đo**; để đạt 8 giây (N16) với 1.700 token thì cần khoảng 340 token/giây với Bolt (mặc định) và 280 với Bonsai. Không đạt thì làm lần lượt: giảm còn 2 đoạn; đọc trước quy tắc cố định ngay khi mở thẻ; đổi giữa gói CUDA và Vulkan nếu chưa thử; cuối cùng nới N16.

**Kiểm tra ý hiểu** không theo ngưỡng 8 giây. Riêng phần sinh chữ của B và C, theo số đo khoảng 70 token mỗi câu ở B và 100 token ở C: lời 3 câu mất khoảng 8 giây với Bonsai và 12 giây với Bolt, lời 8 câu khoảng 16 và 25 giây; ra "Đúng với đoạn này" thì gấp đôi **[Tính]**. Vì vậy phải hiện dần, có nút Dừng, và đo trước khi đặt ngưỡng.

---

## 10. Lớp UI

### 10.1 Entity và nguồn trạng thái

| Entity | Giữ | Sửa bởi |
|---|---|---|
| `AppModel` | Project đang mở, cài đặt, theme | Lệnh |
| `WorkspaceModel` | `zbook_core::Workspace` (pane, tab, focus) | Chỉ qua hàm của core |
| `LibraryModel` | Danh sách PDF, note, tiến độ, trạng thái xử lý | `AppEvent` |
| `PdfView`, `NoteView` | Trạng thái một tab | Chính nó |
| `SearchModel` | `SearchSession` | Ô tìm, `AppEvent` |
| `AiCard` | Một lượt AI, neo vào `Anchor` hoặc dòng note | `TurnEvent` |
| `JobsModel` | OCR, index, tải model | `AppEvent` |

- Mọi thao tác người dùng là một **action** có tên của GPUI. Phím tắt, menu, bảng lệnh và test cùng gọi action đó, nên APP-03 và N19 không cần đường riêng.
- Theme sinh từ `design/tokens.json` thành hằng Rust bằng `xtask`; không gõ mã màu trong view.
- Chuỗi giao diện nằm trong một file `strings/vi.ftl` để thêm tiếng Anh ở P1.

### 10.2 Pane và kéo thả

Tự viết bằng API kéo thả của GPUI, theo đặc tả chạy được `design/src/prototype.py`. Không dùng `dock` của `gpui-kit`, vì nó cho chia tùy ý và phải chặn ngược để đạt N8.

- Trong khi kéo, chỉ khung xem trước và thẻ kéo được vẽ lại. View PDF và note được cache.
- Mở pane: nội dung pane mới dựng ở **bề rộng đích** ngay từ đầu, phần nhìn thấy trượt ra trong 200 ms.
- Đọc "giảm chuyển động" của hệ điều hành (2.3) một lần khi mở app và khi hệ thống báo đổi. Bật thì mọi thời lượng bằng 0.
- **Thả file từ trình quản lý file** vào sidebar: GPUI phát `ExternalPaths`. Đã thử kéo hai file từ một app GTK sang cửa sổ GPUI trên GNOME Wayland, đường dẫn có dấu tiếng Việt nhận đúng **[Đo]**.

### 10.2b Khung cửa sổ trên GNOME

GNOME Wayland không vẽ thanh tiêu đề cho app, nên Zbook tự vẽ (`WindowDecorations::Client`), đúng như thiết kế đã có thanh tiêu đề riêng. Việc phải làm thêm trên Linux: vùng kéo giãn quanh mép, bóng và góc bo khi không phóng to, bấm đúp để phóng to, chuột phải mở menu cửa sổ. Nút cửa sổ đọc từ `cx.button_layout()`: GNOME mặc định chỉ có nút đóng, và người dùng có thể để nút ở bên trái. Tỉ lệ lẻ (125%, 150%) dùng `wp_fractional_scale_v1`, GPUI đã hỗ trợ [Nguồn: `wayland/client.rs`]; vẽ mảnh PDF theo tỉ lệ thật của cửa sổ, không làm tròn.

### 10.3 Thẻ AI

Thẻ là lớp nổi trong pane, neo theo `Anchor` nên đi cùng trang khi cuộn. Phản hồi Kiểm tra ý hiểu là view gắn dưới đoạn note. Esc hủy lượt đang chạy, thu thẻ thành chấm ở lề, trả focus về đúng `ViewAnchor` trước khi mở. Chấm lấy từ `ai_turn` theo `(doc_id, page)` và chỉ hiện các lượt của phiên này; xem lại lượt cũ là AI-06, P1.

---

## 11. Ngân sách tài nguyên trên máy của Keishi

Máy: Ryzen 5 4600H (6 nhân 12 luồng), 32 GB RAM, GTX 1650 Ti. Bản laptop của card này có 4 GB VRAM theo [Notebookcheck](https://www.notebookcheck.net/Lenovo-Legion-5-15ARH05-82B500C5GE.482256.0.html); Keishi chưa xác nhận đúng cấu hình.

### 11.1 GPU nào làm gì

**Linux.** GPUI xếp card theo thứ tự: `GPUI_DEVICE_ID` nếu có đặt, card mà GNOME đang dùng để vẽ màn hình, card rời, card tích hợp [Nguồn: `gpui_renderer_wgpu` 0.3.0, `wgpu_context.rs:606`]. Trên laptop hai card, GNOME thường vẽ bằng card tích hợp, nên UI mặc định đã nằm đúng chỗ.

| Tình huống | UI chạy trên | VRAM còn cho model |
|---|---|---|
| Hybrid, màn hình laptop | Radeon tích hợp | Gần đủ 4 GB |
| BIOS chỉ bật card rời, hoặc GNOME đang vẽ bằng NVIDIA | GTX 1650 Ti | Trừ phần GNOME, trình duyệt và UI |

Khi khởi động, app đọc `Window::gpu_specs()` và tên card của model. Trùng nhau mà máy có card tích hợp (`/sys/class/drm/card*/device/vendor`, `device`) thì đặt `GPUI_DEVICE_ID` rồi tự chạy lại một lần, vì biến này phải có trước khi GPUI khởi tạo. Máy chỉ có một card dùng được thì bắt đầu từ bậc 1 của 9.1. Đọc VRAM còn trống bằng `nvidia-smi --query-gpu=memory.free`, không có thì bỏ qua. **[Cần đo]**: việc GPUI liệt kê card có đánh thức card NVIDIA và tốn pin không.

**Windows.** GPUI dùng card đầu tiên mà DXGI liệt kê, không có tùy chọn [Nguồn: `gpui_renderer_d3d11` 0.3.0, `directx_devices.rs:115`], thường là card nối với màn hình chính. Trùng card với model thì cũng bắt đầu từ bậc 1; nếu cần ép UI sang card tích hợp thì vá hàm chọn card bằng `EnumAdapterByGpuPreference(MINIMUM_POWER)`. Không dựa vào `QueryVideoMemoryInfo`: nó báo ngân sách của tiến trình gọi, không phải VRAM còn trống cho `llama-server`.

### 11.2 Bảng ngân sách

| Tài nguyên | Trần | Ghi chú |
|---|---|---|
| VRAM của model | 3,3 GB | Số Keishi đo |
| Texture ảnh trang | Phần đang hiện, khoảng 40 MB cho 2 pane, cộng 64 MB GPUI tự giữ | **[Cần đo]** |
| Cache ảnh trang trong RAM | 256 MB | |
| RAM tiến trình chính | 700 MB khi mở 2 PDF | Gồm cache ảnh; nếu UI chạy trên GPU tích hợp thì texture cũng nằm trong RAM |
| RAM worker cộng Tesseract | 400 MB | Tesseract khoảng 62 MB mỗi tiến trình (`04`), tối đa 4 tiến trình là khoảng 250 MB; cần đo lại cả cụm |
| RAM của model | tới khoảng 6,5 GB với Bolt | File ánh xạ bộ nhớ, máy có 32 GB |
| CPU nền | 0 đến 4 tiến trình OCR (mục 5.3), 1 luồng trích chữ, ưu tiên thấp | |
| Đĩa cho 10.000 trang | khoảng 150 MB `text.db` | **[Cần đo]**; riêng FTS 30.000 trang là 170 MB **[Đo]** |

### 11.3 Thời gian

| Tiêu chí | Ngân sách | Đạt bằng |
|---|---|---|
| N1 | 2 giây | Danh sách trước, băm sau |
| N2 | 500 ms: mở 50, kích thước 100, vẽ 150, nạp 50, dư 150 | Kích thước trang có sẵn từ DB ở lần mở sau |
| N3 | 8 ms app mỗi khung hình | Mảnh ảnh, 2 dải mỗi khung, view cache |
| N4 | 100 ms: hủy 5, SQL 50, dựng đoạn trích 15, vẽ 16 | S1 không xếp hạng |
| N9 | 1,5 giây | Mục 8.2 |
| N16 | 8 giây | Mục 9.9 |
| N23 | 300 trang trong 10 phút, tức 2 giây mỗi trang gồm cả vẽ và ghi | Trang sách kín chữ trên cloud: 1 trang cùng lúc mất 2,46 giây (không đạt), 2 trang 1,13, 4 trang 0,66 (`10` mục 4.2) |

### 11.4 Wayland, không X11

Zbook chạy Wayland thuần. **Không ép app sang XWayland để né lỗi nào**, vì gõ tiếng Việt qua X11 với GPUI 0.3.0 đang hỏng **[Đo]**: với fcitx5, kết nối XIM lỗi ("Can't read xim message") rồi chỉ ra chữ không dấu; với ibus-unikey, phần chữ đứng sau chữ có dấu bị mất ("Tiếng Việt người" thành "TiếViệngườ", trùng [gpui#220](https://github.com/zed-industries/gpui/issues/220)).

- `gpui-kit` mặc định chỉ bật feature `x11`. Phải tự bật `wayland` cho `gpui` và `gpui_platform`.
- App vẫn build kèm `x11` để mở được ở phiên X11, nhưng khi đó hiện một lần: "Gõ tiếng Việt chưa chạy đúng trên X11, hãy đăng nhập bằng phiên Wayland". GNOME trên Fedora từ bản 43 không còn phiên X11.
- fcitx5 trên GNOME nói chuyện với GNOME Shell bằng giao thức của IBus, GNOME Shell chuyển chữ tới app qua `text-input-v3`. Không cần `GTK_IM_MODULE` hay client riêng cho fcitx5.
- GPUI không báo surrounding text, nên bộ gõ luôn ở chế độ gạch chân. Đây là hành vi đúng, không phải lỗi để sửa ở bản đầu.

---

## 12. Lỗi, an toàn, kiểm thử

### 12.1 Xử lý lỗi

Mỗi crate có `enum Error` riêng bằng `thiserror`. Lỗi tới UI được đổi thành `UserFacing { message, action }`; người dùng không thấy chuỗi lỗi gốc, log thì có.

| Sự cố | Hành vi |
|---|---|
| `text.db` hỏng (`quick_check` khi mở, hoặc lỗi `CORRUPT`) | FTS hỏng nhưng bảng `page` còn: `delete-all` rồi chèn lại từ `page.text`, không OCR lại (lệnh `rebuild` không dùng được với bảng contentless). Cả file hỏng: đổi tên giữ lại, tạo mới, xử lý lại từ PDF |
| `store_uuid` hai DB lệch | Nối lại `doc_id` theo `hash`; không nối được thì xử lý lại |
| `zbook.db` hỏng | Mở bản sao lưu gần nhất, báo rõ mất từ thời điểm nào, giữ file hỏng |
| Hết đĩa | Dừng OCR và tải model; ưu tiên chỗ cho note. Cả file note lẫn `drafts\` đều không ghi được: xem 8.2, bước 5 |
| PDF bị dời | `doc_path` sai: hiện "Không tìm thấy file". Tự thử lại khi cửa sổ lấy focus. "Tìm lại" so hash |
| File cùng đường dẫn đổi nội dung | So kích thước và giờ sửa, rồi băm. Hỏi trước khi thay; đồng ý thì chính `doc` đó mang hash mới, tiến độ giữ theo số trang, highlight tìm lại bằng `anchor::resolve`, hash cũ vào `doc_alias` để link trong ghi chú còn dẫn tới. Hash mới đã là một `doc` khác thì nhập hai `doc` làm một |
| Luồng dịch vụ panic | Bắt tại ranh giới luồng, ghi log, khởi động lại luồng; panic ở luồng UI có thể kết thúc ngay tiến trình, nên panic hook chỉ ghi các bản chụp đang chờ ra `drafts\` bằng file thường, không đọc Entity, không đụng SQLite, không chờ khóa (`try_lock`) |

**Sao lưu:** mỗi ngày một lần và trước mỗi migration, `VACUUM INTO` ra file tạm rồi đổi tên. Tên có ngày giờ và số schema, vì lệnh này báo lỗi nếu file đã tồn tại. Giữ 7 bản hằng ngày và 3 bản trước migration, đếm riêng; kèm `userdata.json` (highlight, tiến độ, lần diễn đạt, khóa theo hash) để đọc được cả khi không có app.

### 12.2 An toàn và riêng tư

- Nội dung PDF là dữ liệu không tin cậy: đi vào model trong `<passages>`, model không có tool, đầu ra bị schema và `verify` giới hạn. Câu chèn lệnh trong PDF vì thế chỉ ảnh hưởng được tới nội dung một câu trả lời.
- PDFium tắt JavaScript và XFA (bản dựng không có V8).
- `llama-server` chỉ nghe `127.0.0.1`, có key, tắt giao diện web, chạy `--offline`.
- Kết nối ra ngoài chỉ có hai: tải model và kiểm tra cập nhật, đều do người dùng bấm. Không telemetry.
- Windows: manifest `asInvoker`, không bao giờ chạy quyền admin (Unikey không gõ được vào cửa sổ quyền cao hơn, theo `04`).

### 12.3 Kiểm thử

| Tầng | Cách | Bao phủ |
|---|---|---|
| Lõi | Unit test và `proptest`: chuẩn hóa có ánh xạ ngược, neo sau khi đổi chữ, workspace không bao giờ quá 2 pane, lượt dẫn đường và vị trí nút, cổng đọc, `verdict::headline` cho mọi tổ hợp nhãn | N6, N8, N10, N12, phần code của N13 và N14 |
| Kho | SQLite thật trong thư mục tạm; mọi migration chạy từ bản mẫu của từng phiên bản cũ | |
| PDF, OCR | PDF mẫu tự tạo: có chữ, scan, trộn, xoay, có mật khẩu, hỏng, font `.VnTime` | N5, N24 |
| Ngắt đột ngột | Giết tiến trình ở điểm ngẫu nhiên khi đang OCR và khi đang gõ, 50 lần | N7, N9 |
| Lưu note | Bảng tình huống ở 8.5, mỗi dòng một test với hệ file thật; ổ đĩa giả lập lỗi qua trait `NoteFs` | N9 |
| UI không cửa sổ | `#[gpui::test]`: chạy L1 đến L7 bằng action, worker và AI giả | N8, N17, N19 |
| UI thật | Tính năng `driver` của `gpui-kit`, hoặc GNOME Shell không màn hình với Vulkan phần mềm (llvmpipe): điều khiển cửa sổ thật và chụp ảnh | So với canvas |
| Gõ tiếng Việt, Linux | GNOME Shell không màn hình, fcitx5-unikey thật, gõ 200 câu và các tình huống ở S1; không cần GPU, chạy được trên CI (`prototypes/linux-ime-gpui/`) | N20 |
| Gõ tiếng Việt, Windows | `SendInput` phát lại chuỗi phím kiểu Unikey (Backspace rồi ký tự Unicode) cho 200 câu; Telex của Windows kiểm tay | N20 |
| AI | `Scripted` cho luồng; `xtask eval` chạy bộ câu hỏi trên model thật, xuất bảng so model | N12 đến N15, N21, N22 |
| Hiệu năng | `xtask gen-corpus` tạo 50 PDF, 10.000 trang; `xtask bench` xuất JSON, so với lần trước | N1 đến N4, N16, N23 |
| File gốc | So hash trước và sau cả bộ test | N11 |
| Mạng | Đếm kết nối ra ngoài 127.0.0.1 trong một phiên | N18 |

CI trên GitHub: `ubuntu-24.04` là job chính, chạy `fmt`, `clippy -D warnings`, mọi test, build, và phép thử gõ tiếng Việt; `windows-latest` build và chạy test lõi. Bench và eval chạy trên máy Keishi, vì CI không có GPU.

---

## 13. Thứ tự xây dựng

Mỗi mốc kết thúc bằng một bản chạy được. Mỗi tiêu chí có một trong ba trạng thái: **đạt trên máy build**, **chờ đo trên máy Keishi**, **chưa đạt**. Chỉ "chưa đạt" mới chặn mốc sau; "chờ đo" gom lại để Keishi chạy một lần bằng `xtask bench` và `xtask eval`. Hai ngoại lệ phải có Keishi: S1 và lần dùng thử ở M4.

**Bước 0:** chép `docs/`, `design/` và `prototypes/` từ thư mục chung của project vào repo, vì phiên code trên máy Keishi không đọc được thư mục đó.

### M0. Bốn phép thử rủi ro, trước mọi tính năng

Một app nhỏ `spikes/`, chạy tự động trên CI Linux trước, rồi **trên máy Fedora của Keishi**. Kết quả ghi vào `docs/spikes.md` trong repo. S1 trên Windows làm ở M8, dùng lại cùng app.

| Phép thử | Làm gì | Đạt khi |
|---|---|---|
| **S1 gõ tiếng Việt** | Cửa sổ có 2 ô: editor đã fork, và ô nhập của `gpui-kit` làm đối chứng. Linux: fcitx5-unikey trên GNOME Wayland. Windows: Unikey, EVKey, Telex có sẵn | Không mất dấu, lặp chữ, nhảy con trỏ ở: đoạn thường, giữa **đậm**, tiêu đề, link, đầu và cuối dòng; gõ nhanh; bấm chuột chỗ khác và đổi cửa sổ khi đang ghép dấu; Backspace; Undo |
| **S2 GPU** | 2 PDF cuộn liên tục khi model đang trả lời | N3 đạt; biết UI chạy trên card nào; VRAM không tràn |
| **S3 model** | `llama-server` Vulkan và CUDA với cả hai file | Có số: tốc độ đọc, tốc độ sinh, VRAM, thời gian nạp; schema chạy khi tắt suy nghĩ; `timings` cho thấy tiền tố được dùng lại |
| **S4 editor lớn** | Note 5.000 dòng, có công thức | Gõ một phím vẽ xong dưới 16 ms ở p95. Không đạt: tối ưu trong fork; vẫn chậm thì giới hạn vùng định dạng quanh khung nhìn với note trên 2.000 dòng |

**S1 trên Linux: phần tự động đã đạt [Đo, 24/12].** Cửa sổ GPUI 0.3.0 thật với editor đã fork, trong GNOME Shell 46 không màn hình, fcitx5 5.1.7 và Unikey thật, phím đi qua Mutter như bàn phím thật:

| Phép thử | Kết quả |
|---|---|
| 200 câu, 2.046 từ, gõ liên tục khoảng 50 phím mỗi giây | Sai 0 câu |
| Giữa **đậm**, tiêu đề, danh sách, xóa lùi, mũi tên, Ctrl+A, Ctrl+B khi đang ghép | Đúng |
| Ctrl+Z | Bản gốc kẹt ở từ đầu tiên; đã vá, lùi từng từ về rỗng |
| Đổi cửa sổ khi đang ghép dấu | Bản gốc mất từ đang gõ. GNOME báo mất focus trước rồi mới gửi chữ chốt, GPUI bỏ chữ đó. Đã vá, giữ được từ |
| Bấm chuột khi đang ghép dấu | Mất từ với fcitx5 trước 5.1.20; giữ được khi áp thay đổi của bản đó ([commit](https://github.com/fcitx/fcitx5/commit/10ca8e0c7)). Trang gói Fedora ghi 5.1.21 cho cả 43 và 44 |

Hai bản vá, app thử và script ở `prototypes/linux-ime-gpui/`. Thiếu bản vá `gpui_platform_linux` thì việc chuyển sang trình duyệt giữa lúc gõ làm mất chữ, nên bản vá này là **bắt buộc**, không phải tùy chọn.

**Còn phải thử trên máy Keishi (khoảng 5 phút):** GNOME Shell mới hơn bản 46, fcitx5 thật của Fedora, driver thật, và cảm giác gõ. Đầu phiếu thử ghi `fcitx5 --version` và `gnome-shell --version`.

**Điểm quyết định cho S1.** So hai ô để biết lỗi nằm ở đâu:

| Editor fork | Ô `gpui-kit` | Kết luận và việc làm |
|---|---|---|
| Đạt | Đạt | Đi tiếp |
| Hỏng | Đạt | Lỗi ở editor. Sửa trong fork, tối đa **3 vòng sửa rồi thử lại** với Keishi. Vẫn hỏng: dùng editor của `gpui-kit`, hiện mã markdown có tô màu, và báo Keishi vì NOTE-01 bị hạ mức |
| Hỏng | Hỏng | Lỗi ở nền GPUI. Vá `gpui_platform_linux` (hoặc `_windows`) qua `[patch.crates-io]`, tối đa 3 vòng. Vẫn hỏng: **dừng và hỏi Keishi** về chuyển sang Tauri 2 với CodeMirror 6 |
| Đạt | Hỏng | Ô tìm kiếm và ô Hỏi dùng editor fork ở chế độ một dòng |

Chuyển sang Tauri thì `core`, `store`, `pdf`, `ingest`, `ai` giữ nguyên; chỉ thay `zbook-ui` và phần ghép. Đây là lý do của quyết định A2. Trên Linux, Tauri dùng WebKitGTK, khác hẳn WebView2 của Windows, nên phải chạy lại đúng S1 và S2 trước khi đổi. Với kết quả ở trên, khả năng phải dùng tới đường này trên Linux là thấp.

**Khi Keishi chưa rảnh để thử:** S1 tự động đã đạt nên được viết `NoteView` trên Linux ngay sau khi áp hai bản vá và phép thử đó chạy xanh trong CI. Phần thử tay của Keishi gộp vào lần dùng thử M4.

### M1 đến M7

| Mốc | Nội dung | Xong khi |
|---|---|---|
| **M1 Nền** | Workspace Cargo, CI, `xtask fetch-runtime`, theme từ token, hai DB, migration, `reconcile`, sao lưu; khung cửa sổ, 2 pane, tab, kéo thả, bảng lệnh, cài đặt (LIB-01, 03 đến 09, APP-01 đến 03, 05) | N8; khung giống tab Khung ứng dụng trên canvas |
| **M2 Nhập và đọc** | LIB-02: băm, worker, trích chữ có sẵn và tọa độ; `PdfView`, chọn chữ bằng chuột và bàn phím, highlight, mục lục, lịch sử, màu trang | N1, N2, N3, N11 |
| **M3 OCR và tìm** | OCR, PDF-15, chỉ mục, tìm kiếm đủ 3 bước, trung tâm việc nền | N4 đến N7, N23, N24 |
| **M4 Tiến độ, hoàn thiện lát 1** | `ReadTracker`, tiến độ, "Đọc tiếp", các trạng thái lỗi của LIB và PDF | L1, L2, L7. **Keishi dùng thử** |
| **M5 Note** | Editor, lưu, xung đột, trích dẫn hai chiều, tìm trong note, công thức, menu `/` | D1 đến D13 (mục 8.5), N9, N10, N20, L3. **Lát 2** |
| **M6 AI nền và Hỏi** | Vòng đời server, chọn và tải model, `verify`, `gate`; Giải nghĩa trước để dựng phần trích nguồn, rồi Hỏi đủ 3 lượt và cổng mềm, Tóm tắt; `xtask eval` với bộ N14, N15, N21 | N12, N14 đến N18, N21, L4, L6 |
| **M7 Kiểm tra ý hiểu** | Kiểm hai chiều, dòng đầu, "Sửa và kiểm lại", "Tôi không đồng ý"; bộ eval N13, N22; quyết định `paraphrase_judge` | N13, N22, L5. **Lát 3** |
| **M8 Đóng gói và Windows** | Linux: RPM cho Fedora trước, kèm file `.desktop` đăng ký `zbook://`, Recommends `tesseract` và `tesseract-langpack-vie`, Requires `openssl-libs`, `vulkan-loader`, `libwayland-client`; model và gói CUDA tải trong app, không nằm trong RPM. Windows: cài đặt Windows của `zbook-platform`, S1 bằng Unikey, bộ cài theo người dùng. Giấy phép bên thứ ba, chạy lại mọi tiêu chí | N1 đến N24 trên Linux; trên Windows theo `09` |

**Làm song song được** sau M1, mỗi nhánh một crate nên ít đụng nhau: (a) `zbook-pdf` và `PdfView`; (b) `zbook-ingest` và tìm kiếm; (c) editor và lưu note, khi S1 đã đạt; (d) `zbook-ai` với backend `Scripted`. Chốt chữ ký ở `zbook-core` trước khi tách nhánh.

**Đo N13 sớm.** Đây là rủi ro lớn nhất của trọng tâm "tôi hiểu thế này, đúng không?". Ngay khi `LlamaServer` chạy được ở M6, chạy bước A, B, C của mục 9.8 bằng `xtask eval` trên bộ 60 cặp, chưa cần giao diện. Kết quả quyết định M7 làm bản đầy đủ hay bản đặt hai câu cạnh nhau.

---

## 14. Rủi ro còn mở

| # | Rủi ro | Dấu hiệu | Phương án |
|---|---|---|---|
| R1 | Gõ tiếng Việt sai trong GPUI | Linux: phần tự động đã đạt, chờ thử trên Fedora thật. Windows: chưa thử | Hai bản vá; bảng quyết định ở mục 13 |
| R11 | Bản vá `gpui_platform_linux` phải bê theo mỗi lần nâng GPUI | Phép thử đổi cửa sổ trong CI đỏ | Gửi bản vá lên `zed-industries/gpui` khi Keishi đồng ý; giữ phép thử |
| R12 | GNOME hoặc fcitx5 mới đổi cách gửi chữ | Phép thử gõ trên máy Keishi khác CI | Ghi phiên bản trong phiếu thử; chạy lại script với bản đó |
| R2 | `zorite-editor` gần như do một người làm, 18.800 dòng | Lỗi khó sửa trong fork | Coi là code của mình; giữ 95 test gốc và test tiếng Việt chạy trong CI |
| R3 | Đọc prompt chậm trên GTX 1650 Ti | S3 dưới 340 token/giây với Bolt | Mục 9.9 |
| R4 | Model nói "Đúng" cho ý sai, hoặc "Chưa khớp" cho ý đúng | N13, đo sớm ở M6 | Chỉnh prompt; sau đó `paraphrase_judge = false` |
| R5 | Bộ dò lớp chữ hỏng báo nhầm, OCR đè chữ tốt | N24, đếm trang `broken_text` trên PDF bình thường | Giữ bản có tỉ lệ âm tiết hợp lệ cao hơn giữa hai bản |
| R6 | GPUI 0.3 còn đổi API | | Khóa phiên bản, chỉ nâng ở mốc riêng |
| R7 | Ngưỡng "đủ căn cứ" 0,5 sai | Tỉ lệ từ chối nhầm ở N21 | Chỉnh bằng bộ câu hỏi, không chỉnh bằng cảm giác |
| R8 | Chưa rõ Keishi đo số liệu trên Linux hay Windows, bằng CUDA hay Vulkan | S3 | Đo cả hai trên Fedora, dùng bản nhanh hơn |
| R9 | PDFium trong app sập vì trang hỏng | Dấu đang vẽ còn lại khi mở app | Mục 5.1; nếu xảy ra thường xuyên thì chuyển cả phần vẽ sang một tiến trình riêng |
| R10 | Kiểm tra ý hiểu chờ quá lâu | S3, mục 9.9 | Trích ý chính sớm; gộp B và C thành một lượt nếu N13 không giảm |

---

## 15. Chỗ tài liệu này khác `03`, `04` và `05`

| Chỗ | Tài liệu kia | Ở đây | Lý do |
|---|---|---|---|
| Kho dữ liệu | `04`: `zbook.db` trong từng project | Kho chung theo `05`, tách `zbook.db` và `text.db` | Mục 3.1 |
| Link trong note | `04`: `../pdfs/a.pdf#page=12` | `zbook://doc/<hash>` | PDF được tham chiếu, có thể đổi chỗ; cần vị trí đoạn chứ không chỉ trang. Đổi lại, bấm link trong Obsidian phải có Zbook đã cài |
| Khung chia pane | `04`: dùng dock của `gpui-kit` | Tự viết | N8 |
| PDF chạy ở đâu | `04`: một luồng PDFium | Luồng vẽ trong app, trích chữ và OCR ở worker | Nhập 50 file không tranh với trang đang xem; PDF hỏng không làm sập app |
| Lúc rảnh | `03` bản 2: `--sleep-idle-seconds 300` | App dừng tiến trình sau 10 phút | Mục 9.1 |
| Lớp trên GPU | `03` bản 2: `-ngl auto --fit on` | Số Keishi đo, có bậc thang | Lặp lại được |
| Kết quả trả về của model | `03` bản 2: chép câu trích | Trỏ theo số câu | Mục 9.7, 9.8 |
| Checkpoint | `03`: chỉ đặt số lượng | Thêm `--checkpoint-min-step 0` | Mặc định 8.192 dài hơn prompt của Zbook |
| Thao tác AI | `03` bản 2: 4 thao tác, thang 3 bậc, kiểm một chiều | 3 thao tác, lượt dẫn đường, kiểm hai chiều | `05` v0.4 theo trọng tâm Keishi nêu 15:22 UTC. Schema ở mục 9.7 và 9.8 thay schema cùng tên trong `03` |
| OCR cùng lúc | `04`, và `05` trước 24/12 16:47: một trang mỗi lúc | 3 đến 4 khi cắm điện, vẫn dừng khi AI trả lời | Một trang mỗi lúc không đạt N23 của chính `05`; số đo ở `10` mục 4.2 |
| Bảng AI | `03` bản 2: `ai_turns`, `attempts`, `key_points` | Hai bảng đầu ở `zbook.db`, `key_points` ở `text.db` | Lần diễn đạt không dựng lại được, ý chính thì được |

---

## 16. Tra ngược từ tính năng và mục tiêu

| Mã | Nơi hiện thực |
|---|---|
| LIB-01 đến 09 | `core::workspace`, `store::project`, `ui::library`; mục 5, 6.5, 10.2 |
| PDF-01 đến 05, 07 đến 11 | `zbook-pdf`, `ui::pdf`; mục 7 |
| PDF-06, 15 | `zbook-ingest`, `core::text::quality`; mục 5 |
| SEA-01 đến 09, 12 | `store::search`, `core::query`, `ui::search`; mục 6 |
| NOTE-01 đến 07, 11, 12 | `vendor/zorite-editor`, `store::notes`, `core::anchor`; mục 8 |
| AI-01 | `core::guide`, `Tutor::ask`; mục 9.7 |
| AI-02 | `core::verdict`, `Tutor::check`, `dispute`; mục 9.8 |
| AI-03 | `core::gate`; mục 9.5, 9.6 |
| AI-04, 05, 09 | `zbook-ai`, `core::verify`; mục 9.1 đến 9.5 |
| PRO-01 đến 06, 08 | `core::reading`, bảng `page_read`, `mark`, `attempt`; mục 7.4 |
| APP-01 đến 07 | `ui::shell`, `ui::settings`, `config.json`; mục 10, 12.2 |

P1 đã có chỗ đặt mà không phải đổi schema: tìm theo ý nghĩa thêm một bảng vector vào `text.db`; lịch sử AI đã có `ai_turn`; so sánh hai đoạn (AI-10) thêm một cách tạo `PassageSet` từ hai vùng chọn; nhìn lại mục cũ (AI-11) và quiz đọc từ `attempt`.

| Yêu cầu gốc của Keishi | Kiến trúc trả lời |
|---|---|
| Nhiều PDF, chuyển nhanh, tìm xuyên file đã OCR | Handle và ảnh giữ nóng; một kho chỉ mục chung; OCR nền theo trang |
| Note mượt, hai cửa sổ song song | Editor native ẩn cú pháp; `ArrayVec<Pane, 2>` |
| Hỏi thì AI chỉ dẫn đường, không trả lời trọn | `guide::next` giữ lượt; kiểm lộ đáp án ở lượt 1 và 2; chỉ người học mở được lượt 3 |
| "Mình hiểu thế này, đúng không?" như hỏi thầy | Kiểm hai chiều, từng ý kèm câu gốc và vì sao lệch; code ghép câu trả lời thẳng; sửa và kiểm lại tại chỗ |
| Chạy local, vừa 4-6 GB VRAM | UI và OCR tránh card rời; bậc thang VRAM; mạng chỉ khi người dùng bấm |
| Rust, native, search nhanh | GPUI, FTS5, p95 dưới 50 ms trên 30.000 trang giả lập |

---

## 17. Chưa kiểm chứng

- Chưa có gì trong tài liệu này chạy trên máy của Keishi. Phần gõ tiếng Việt và kéo thả đã chạy trên Ubuntu 24.04 với GNOME 46, chưa chạy trên Fedora. 4 GB VRAM vẫn là suy luận.
- Hành vi chọn GPU ở 11.1 suy từ mã nguồn GPUI, chưa quan sát trên máy hai card.
- Một phiên bản duy nhất kèm `XDG_ACTIVATION_TOKEN`, và phần Windows của `zbook-platform` chưa chạy thử. `PR_SET_PDEATHSIG` và `RENAME_EXCHANGE` mới thử bằng chương trình C nhỏ.
- Cú pháp gọi `driver` của `gpui-kit` và `pdfium-render` với `clip` mới đọc mã, chưa biên dịch cùng nhau.
- Mọi ngưỡng trong `zbook-core::tuning` là giá trị khởi điểm.
- Hai lượt phản biện độc lập đã đọc bản nháp và các lỗi họ tìm ra đã được sửa ở đây; bản đã sửa đã được đọc lại khi bàn giao (24/12): phần lưu note (8.2, 8.3, 8.5), `crash_pages` và cách tính trang đã đọc được viết lại. Các thay đổi này cũng chưa chạy thử.
- Mục 9.4 đến 9.9 viết lại theo spec v0.4, chưa được phản biện lại. Bước B của 9.8 và lượt 1, 2 của Hỏi đã thử bằng tiếng Việt trên bộ nhỏ (`ai-eval/`); bước A và C mới thử với Bolt; lượt 3, bước kiểm lộ đáp án và Giải nghĩa thì chưa.
