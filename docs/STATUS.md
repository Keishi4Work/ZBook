# Tiến độ build

Phiên build cập nhật file này cuối mỗi mốc, và mỗi khi tự chọn một điều tài liệu chưa nói.

**Đang ở (24/12/2026, 16:55 UTC):** lõi và khung app đã ghép ở PR 9. App chạy bằng **dữ liệu mẫu trong bộ nhớ** (`MemoryLibrary`), chưa nối kho và PDF thật. Dừng việc nặng từ 17:00 UTC theo lời Keishi.

**Làm tiếp theo thứ tự này:**

1. Merge các PR đang mở khi CI xanh: 9 (khung, phải vào trước), PR sửa lỗi theo lượt soát, 7 (đường lưu ghi chú), 5 (app thử gõ, đóng gói Fedora), 10 (bảng tìm, tab Tiến độ), 11 (tài liệu OCR). PR 7 và 5 có bản riêng của `Cargo.toml` gốc, `Cargo.lock` và `vendor/`: lấy bản của `main`, rồi thêm lại dependency và `pub mod notes;`. Xóa `store.yml`, `ci.yml` đã chạy test đó.
2. `crates/zbook-platform` theo `07` mục 2.3: khóa một phiên bản cho mỗi `data_dir` **trước khi mở DB**, luồng `proc-spawn`, `PDEATHSIG`, ưu tiên thấp cho worker, tìm thư viện ở `../lib/zbook`. Dời các `cfg` theo hệ điều hành về đây.
3. Nối dữ liệu thật ở `crates/zbook`: `LibraryService` với `zbook-store`, `IngestSink` với `Ingest`, `ContentProvider` với `PdfView`. Báo người dùng khi `OpenReport.user` là `Restored` hoặc `Lost`. Gọi `install_panic_hook` của PR 7.
4. OCR theo `docs/10-ocr.md` (PR 11, Keishi chưa duyệt): trait `OcrEngine`, cột `ocr_engine` và `ocr_pass`, ngưỡng "OCR mờ" 0,85, nhiều trang cùng lúc, 20 trang đầu của mỗi file trước.
5. `xtask fetch-runtime`, `gen-corpus`, `bench`.

## Mốc

| Mốc | Trạng thái | Ghi chú |
|---|---|---|
| M0 | Gần xong | Editor và `gpui_platform_linux` đã vá trong `vendor/`; app thử ở `spikes/` (PR 5). Còn: `xtask fetch-runtime`, `xtask m0` đo S2 đến S4 |
| M1 | Gần xong | Lõi, kho, khung app xong. Còn: nối kho thật vào khung, hộp "file khác nội dung" khi Tìm lại |
| M2 | Phần lõi xong | Mở, vẽ, trích chữ, mục lục, luồng vẽ, worker. Còn: `PdfView`, chọn chữ, highlight, `gen-corpus`, `bench` |
| M3 | Phần lõi xong | OCR, lập lịch, chỉ mục, tìm ba bước. Còn: nối `IngestSink` vào kho, giao diện tìm, trung tâm việc nền |

## Tiêu chí

Trạng thái: `đạt` (kèm số đo và máy đo), `chờ đo`, `chưa đạt`. "Cloud" là Linux 4 nhân dùng chung, không phải máy Keishi.

| Mã | Trạng thái | Số đo | Máy |
|---|---|---|---|
| N4 | chờ đo trên máy Keishi | Phần SQL, 10.000 trang giả lập: S1 p95 16 ms, S2 p95 17 ms, S3 p95 28 ms. Chưa tính vẽ | Cloud, release |
| N5 | chờ đo | OCR đúng trên trang mẫu tự tạo, chưa thử bản quét thật | Cloud |
| N6 | đạt phần lõi và kho | Test tự động; phần bấm kết quả mở đúng trang chưa có giao diện | Cloud |
| N7 | đạt | Giết tiến trình thật 8 lần giữa lúc ghi trang; giết worker giữa chừng | Cloud |
| N8 | đạt | `proptest` trên `Workspace`, cộng test khung bằng action | Cloud |
| N11 | đạt phần `zbook-pdf` | So mã băm trước và sau | Cloud |
| N23 | chờ đo | 0,7 giây mỗi trang mẫu thưa; trang sách thật sẽ chậm hơn | Cloud, release |
| N24 | chờ đo | Một file `.VnTime` tự tạo được nhận ra | Cloud |

Trên Windows mới biên dịch và chạy test trong CI, chưa thử tay.

## Đã tự chọn

| Chỗ tài liệu chưa nói | Đã chọn |
|---|---|
| Chuẩn hóa | Khoảng trắng liền nhau thành một dấu cách; "Việt-\nNam" giữ gạch nối vì sau gạch là chữ hoa; ký tự vùng riêng thành dấu cách |
| Ô tìm trong ngoặc kép có dấu | Chỉ hỏi cột `body` |
| Kéo PDF duy nhất ra mép | Mở PDF đó ở cả hai bên; ghi chú duy nhất thì không làm gì |
| Đóng tab | Về tab dùng gần nhất |
| Đánh dấu "chưa đọc" khi đang xem | Phải rời trang rồi quay lại mới tính tiếp |
| `quick_check` của `text.db` (`07` mục 12.1 ghi mỗi lần mở) | Chỉ chạy khi phiên trước không đóng êm, gặp lỗi, hoặc quá 7 ngày, vì mất khoảng 1,5 giây ở 245 MiB |
| "Đang OCR x/y" | Chỉ đếm trang phải OCR |
| Ghi `project.json` và sao lưu | Luồng riêng `db-files`, để ổ mạng treo không chặn `db-user` |
| Mở thư mục có `project.json` trùng uuid | Thư mục cũ không còn thì coi là dời, còn thì thành project mới |
| Highlight | Đánh dấu trang đã đọc; "còn vướng" thì không |
| PDFium im quá 60 giây | Tính là trang làm sập; Tesseract có hạn riêng 50 giây và không tính |
| Thiếu PDFium hoặc Tesseract | Tạm chặn việc, không trừ lượt thử |
| Bấm một lần ở sidebar | Mở xem trước, bàn phím ở lại sidebar; bấm đúp, Enter hoặc thả thì giữ tab |
| Màu trang PDF chưa chọn | App tối dùng trang Tối |
| Kéo thả nội bộ | Tự theo dõi chuột, vì `on_drag` của GPUI có ngưỡng cứng 2 px và vẽ lại cả cửa sổ |
| `Ctrl+P` khi ô trống | File đang mở xuống dưới, theo chữ trong `ui/library.md`, khác hình `QuickOpen` |
| Chuỗi giao diện | `crates/zbook-ui/src/strings.rs`, chưa dùng `.ftl` |

## Lượt soát PR 9 tìm ra, chưa sửa

| Chỗ | Lỗi | Sửa trước khi |
|---|---|---|
| `zbook-ingest/src/supervisor.rs`, `lost()` và `blame()` | Worker bị hệ điều hành giết, hoặc bị chính app giết vì quá 60 giây, vẫn tính là trang làm sập PDFium | nối ingest |
| `zbook-pdf/src/render_thread.rs`, `Drop` | `join()` không hạn giờ, PDFium kẹt thì app treo lúc thoát | nối `PdfView` |
| `zbook-ui`, `Shell::reload` | Ghi lỗi khi gỡ hoặc hoàn tác PDF thì bố cục tab không trở lại như cũ | nối kho |
| `zbook-store/src/project_file.rs` | Sau khi khôi phục sao lưu, chưa gộp PDF mới hơn từ `project.json`; nhận cả đường dẫn UNC và tương đối từ file lạ; tên trống thì không mở được thư mục | nối kho |
| `zbook-store/src/backup.rs` | "Sao lưu ngay" đẩy mất bản của các ngày trước, vì giữ 7 file chứ không phải 7 ngày | có nút Sao lưu |
| `zbook-store/src/project.rs`, `create_with` | Tạo project trên thư mục của project đang mở thì đổi tên nó | nối kho |
| `zbook-ingest/src/supervisor.rs`, `waiting_on_time()` | Có thể thức 4 lần mỗi giây sau một lần worker chết | M8 |

## Còn yếu, đã biết

- Ngưỡng `text::quality` mới thử trên văn bản mẫu.
- Sách tiếng Việt từng bị quét bằng OCR tiếng Anh, mất hết dấu, có thể được coi là dùng được.
- GPUI chỉ chờ 200 ms khi thoát: đường lưu ghi chú không được dựa vào đó (`07` mục 8.2).
- Giết worker đang treo có thể để sót một tiến trình Tesseract tới khi nó chạy xong.
