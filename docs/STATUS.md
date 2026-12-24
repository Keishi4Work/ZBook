# Tiến độ build

Phiên build cập nhật file này cuối mỗi mốc, và mỗi khi tự chọn một điều tài liệu chưa nói.

**Đang ở (24/12/2026, 17:03 UTC):** lõi và khung app đã ghép ở PR 9. App chạy bằng **dữ liệu mẫu trong bộ nhớ** (`MemoryLibrary`), chưa nối kho và PDF thật. Keishi cho chạy tiếp lúc 16:58 UTC; việc đang làm là mục 2 và 3.

**Làm tiếp theo thứ tự này:**

1. Ghép các PR đang mở: 10 (bảng tìm, tab Tiến độ), 12 (màn hình đọc PDF, nháp), 14 (lõi AI, nháp). Các PR này có bản tạm của `Cargo.toml` gốc, `Cargo.lock`, `vendor/`, `zbook-core/src/lib.rs`, `ids.rs`: lấy bản của `main`, rồi thêm lại dependency và các dòng `pub mod` của PR đó (PR 14: `gate`, `guide`, `verdict`, `verify`).
2. `crates/zbook-platform` theo `07` mục 2.3: khóa một phiên bản cho mỗi `data_dir` **trước khi mở DB**, luồng `proc-spawn`, `PDEATHSIG`, ưu tiên thấp cho worker, tìm thư viện ở `../lib/zbook`. Dời các `cfg` theo hệ điều hành về đây.
3. Nối dữ liệu thật ở `crates/zbook`: `LibraryService` với `zbook-store`, `IngestSink` với `Ingest`, `ContentProvider` với `PdfView`. Báo người dùng khi `OpenReport.user` là `Restored` hoặc `Lost`. Đường lưu ghi chú: xem mục "Cách dùng đường lưu note" ở dưới.
4. OCR theo `docs/10-ocr.md` (Keishi chưa duyệt): trait `OcrEngine`, cột `ocr_engine` và `ocr_pass`, ngưỡng "OCR mờ" 0,85, nhiều trang cùng lúc, 20 trang đầu của mỗi file trước.
5. `xtask fetch-runtime`, `gen-corpus`, `bench`.

## Mốc

| Mốc | Trạng thái | Ghi chú |
|---|---|---|
| M0 | Gần xong | Editor và `gpui_platform_linux` đã vá trong `vendor/`; app thử gõ ở `spikes/`. Còn: `xtask fetch-runtime`, `xtask m0` đo S2 đến S4 |
| M1 | Gần xong | Lõi, kho, khung app xong. Còn: nối kho thật vào khung, hộp "file khác nội dung" khi Tìm lại |
| M2 | Phần lõi xong | Mở, vẽ, trích chữ, mục lục, luồng vẽ, worker. Còn: `PdfView`, chọn chữ, highlight, `gen-corpus`, `bench` |
| M3 | Phần lõi xong | OCR, lập lịch, chỉ mục, tìm ba bước. Bảng tìm và `Ctrl+F` đã có, chạy bằng dữ liệu mẫu (PR 10). Còn: nối `IngestSink` và tìm kiếm thật, trung tâm việc nền |
| M8 | Xong trước phần gói Linux | `.rpm` và AppImage, job "Gói cài Linux". Còn: đóng app `zbook` thật, giấy phép bên thứ ba, Windows |
| M5 | Đường lưu ghi chú xong | `crates/zbook-store/src/notes/`. Chưa nối DB, chưa có `NoteView` |
| M4 | Đang làm | Tab Tiến độ, đánh dấu và bỏ qua trang, tính thời gian đọc: xong giao diện, chạy bằng dữ liệu mẫu (PR 10) |

## Tiêu chí

Trạng thái: `đạt` (kèm số đo và máy đo), `chờ đo`, `chưa đạt`. "Cloud" là Linux 4 nhân dùng chung, không phải máy Keishi.

| Mã | Trạng thái | Số đo | Máy |
|---|---|---|---|
| N4 | chờ đo trên máy Keishi | Phần SQL, 10.000 trang giả lập: S1 p95 16 ms, S2 p95 17 ms, S3 p95 28 ms. Cắt 200 đoạn trích thêm p95 16 ms. Chưa tính vẽ | Cloud, release |
| N5 | chờ đo | OCR đúng trên trang mẫu tự tạo, chưa thử bản quét thật | Cloud |
| N6 | đạt phần lõi và kho | Test tự động; phần bấm kết quả mở đúng trang chưa có giao diện | Cloud |
| N7 | đạt | Giết tiến trình thật 8 lần giữa lúc ghi trang; giết worker giữa chừng | Cloud |
| N8 | đạt | `proptest` trên `Workspace`, cộng test khung bằng action | Cloud |
| D1 đến D13 | đạt trên máy build | 20 test ở `notes/durability.rs`; thêm test cho từng lỗi do hai lượt soát độc lập và CI Windows tìm ra; bài ngẫu nhiên `notes/sim.rs` 9.000 chuỗi không mất chữ (Windows trên CI: 400 chuỗi, từ nay 120) | Cloud, Ubuntu, hệ file thật, không `fsync` trong bài ngẫu nhiên |
| N9 (≤ 2 giây) | đạt trên máy build, chờ đo trên Fedora | Giết tiến trình 50 lần khi đang gõ, nhịp thật: chữ cuối bị mất gõ trước lúc chết nhiều nhất 1,50 giây | Cloud, Ubuntu |
| Mất điện thật, ổ mạng thật, USB rút thật | chờ đo | Mới giả lập ở tầng lời gọi hệ thống | |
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
| Đường lưu ghi chú: nháp ghi sau 1,5 giây thì trùng lúc với lần lưu file | Nháp ghi sau 1,6 giây nếu file chưa nhận chữ |
| Đường lưu ghi chú: đóng tab khi file đang bị khóa | Giữ buffer không editor để thử lại tiếp, không cần mở lại note |
| Đường lưu ghi chú: hệ file không có `RENAME_EXCHANGE` | Dời file cũ sang tên phụ, rồi đổi tên bản mới vào mà không đè, thay cho "hash lại rồi rename" |
| Đường lưu ghi chú: file người dùng đặt chỉ đọc | Không ghi, báo "Chưa lưu được" |
| Đường lưu ghi chú: hai cửa sổ Zbook chạy cùng lúc | **Chưa xử lý ở tầng này.** Bin `zbook` phải bảo đảm một tiến trình cho mỗi `data_dir` |
| Tên `app_id` | `io.github.keishi4work.Zbook`, app thử gõ `…ZbookSpikes`: trùng tên file `.desktop` thì GNOME mới hiện icon |
| Chỗ đặt PDFium, llama.cpp khi cài | `<thư mục chứa binary>/../lib/zbook`, giống nhau trong `.rpm` và AppImage |
| Icon app | Bản tạm: hai trang cạnh nhau, một dòng tô vàng. Keishi chưa duyệt |
| Chỗ lưu kết quả thử gõ | Thư mục Tải về, vì AppImage không chạy trong repo |
| Màu và cỡ chữ của `spikes/` | Ghi thẳng trong mã: app thử, bỏ sau M0 |
| Khi nào chạy job "Gói cài Linux" | Bấm tay, hoặc PR sửa phần đóng gói (mỗi lần 11 phút). Phép thử gõ cho mỗi lần sửa editor vẫn phải có trong CI chính |
| Chuỗi giao diện | `crates/zbook-ui/src/strings.rs`, chưa dùng `.ftl` |
| Kết quả ở project khác | Mũi tên chỉ chọn, không xem trước; `Enter` mở project đó và nhảy tới trang; không có "Bên cạnh" |
| `Alt+←` khi đang xem trước kết quả | Như `Esc`: về chỗ cũ |
| Lật trang hoặc cuộn khi đang xem trước kết quả | Coi là ở lại đọc: giữ tab đó, `Esc` không kéo về nữa |
| `Enter` khi kết quả của câu vừa gõ chưa về | Chờ kết quả rồi mở, không mở kết quả của câu cũ |
| Đổi project khi đang xem trước | Trả bố cục về trước lượt xem trước rồi mới lưu |
| Không ghi được thời gian đọc | Giữ lại, thử lại mỗi giây, chỉ báo một lần |
| Số kết quả của một file | PDF: mỗi trang khớp một kết quả, nhảy tới chỗ đúng dấu nhất và tô mọi chỗ trong trang; ghi chú: mỗi chỗ khớp một kết quả. Đếm từng chỗ trong mọi trang khớp thì phải đọc chữ của tất cả các trang đó. `Ctrl+F` vẫn đếm từng chỗ |
| Rất nhiều file cùng khớp | Cắt đoạn trích cho tối đa 200 hàng, sau đó mỗi file còn một hàng và nút "Xem thêm" |
| Chương trong tab Tiến độ khi mục lục bọc trong một mục mang tên sách | Lấy cấp nông nhất có từ hai mục trở lên |
| Một đoạn diễn đạt nhiều lần, hoặc vừa diễn đạt vừa còn vướng | Gộp thành một đoạn, lấy lời mới nhất |
| Có trang mới nhận dạng xong khi đang tìm | Gom 1 giây rồi tìm lại một lần, kết quả mới gắn "Mới" |
| Nút "Quay lại" sau khi nhảy tới trang | Tự ẩn khi đã cuộn quá 2 trang |
| `Ctrl+F` khi đang gõ | Tính từ trang đang xem, không trôi theo từng chữ |
| Tính thời gian đọc | Mỗi giây một lần, mọi pane đang hiện PDF, khi cửa sổ đang focus và có chuột hoặc phím trong 60 giây qua |
| "Đã rõ" ở tab Tiến độ | Gỡ ngay, có "Hoàn tác" |
| PDF bỏ qua hết mọi trang | Ghi "Bỏ qua", không tính vào tổng |

## Lượt soát PR 9 tìm ra, chưa sửa

| Chỗ | Lỗi | Sửa trước khi |
|---|---|---|
| `zbook-ingest/src/supervisor.rs`, `lost()` và `blame()` | Worker bị hệ điều hành giết, hoặc bị chính app giết vì quá 60 giây, vẫn tính là trang làm sập PDFium | nối ingest |
| `zbook-pdf/src/render_thread.rs`, `Drop` | `join()` không hạn giờ, PDFium kẹt thì app treo lúc thoát | nối `PdfView` |
| `zbook-ui`, `Shell::reload` | Ghi lỗi khi gỡ hoặc hoàn tác PDF thì bố cục tab không trở lại như cũ | nối kho |
| `zbook-store/src/project_file.rs` | Sau khi khôi phục sao lưu, chưa gộp PDF mới hơn từ `project.json`; nhận cả đường dẫn UNC và tương đối từ file lạ; tên trống thì không mở được thư mục | nối kho |
| `zbook-store/src/backup.rs` | "Sao lưu ngay" đẩy mất bản của các ngày trước, vì giữ 7 file chứ không phải 7 ngày | có nút Sao lưu |
| `zbook-store/src/project.rs`, `create_with` | Tạo project trên thư mục của project đang mở thì đổi tên nó | nối kho |
| `zbook-store/src/backup.rs`, `restore_latest` | Bản sao lưu mới nhất không đọc được (cấm đọc, chỉ đọc, lỗi đĩa) thì kho không bao giờ mở được, dù còn bản cũ lành | nối kho |
| `zbook-store/src/project_file.rs`, `keep_foreign` | Sau khi khôi phục sao lưu, lần đổi đầu tiên đè mất danh sách PDF mới hơn trong `project.json`, không giữ bản chép; file không đọc được cũng bị đè | nối kho |
| `zbook-store/src/project_file.rs` | `project.json` bị xóa thì không tự ghi lại khi mở project | nối kho |
| `zbook-ui`, `open_project` | Mở project chậm rồi đổi ý (bấm lại project cũ, tạo project, gỡ project): kết quả về muộn vẫn chiếm màn hình | nối kho |
| `zbook-ingest/src/supervisor.rs`, `waiting_on_time()` | Có thể thức 4 lần mỗi giây sau một lần worker chết | M8 |

## Gõ tiếng Việt vào ô tìm (24/12/2026)

GNOME Shell 46 ẩn, fcitx5 5.1.7, Unikey kiểu Telex, bài gõ ở `prototypes/linux-ime-gpui/`: đúng 46/46 câu ở "Tìm trong project" và 22/22 câu ở `Ctrl+F`. Chưa thử trên Fedora thật, chưa thử kiểu Backspace của Unikey trên Windows.

## Còn yếu, đã biết

- Ngưỡng `text::quality` mới thử trên văn bản mẫu.
- Sách tiếng Việt từng bị quét bằng OCR tiếng Anh, mất hết dấu, có thể được coi là dùng được.
- GPUI chỉ chờ 200 ms khi thoát: đường lưu ghi chú không được dựa vào đó (`07` mục 8.2).
- Giết worker đang treo có thể để sót một tiến trình Tesseract tới khi nó chạy xong.

## Cách dùng đường lưu note khi viết `NoteView`

- Mỗi lần sửa gọi `NoteEditor::edit` với toàn bộ nội dung, **gồm cả phần bộ gõ đang ghép**. Hàm này không chờ gì.
- Nhận `NoteEvent::Reload` thì gọi `accept_reload` trước; chỉ thay chữ trong editor khi nó trả `true`, và không gọi `edit` cho lần thay đó.
- Đóng tab: bỏ `NoteEditor`. Thoát app: gọi `flush`; còn note nào `Nowhere` thì không được thoát.
- `Restarted` hoặc `Interrupted`: gọi lại lệnh vừa rồi, không phải dựng lại gì.
- Lệnh chèn trích dẫn trả `UseEditor` thì tự chèn vào editor đang mở.

**Bước kế tiếp của đường lưu note:** nối `NoteEvent::Saved`, `Renamed`, `Folder` vào DB của `zbook-store`; một tiến trình cho mỗi `data_dir` và `install_panic_hook` ở bin `zbook`; rồi `NoteView` theo `docs/ui/note.md`.
