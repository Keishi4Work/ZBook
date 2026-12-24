# 04. Stack kĩ thuật (ngoài phần AI)

Cập nhật 2026-12-24. Phiên bản lấy từ crates.io cùng ngày. Phần model và harness AI nằm ở `03-ai-harness.md`.
Máy chuẩn: Legion 2020, GTX 1650 Ti (AI đã dùng khoảng 3,2-3,3 GB VRAM), Ryzen 5 4600H, 32 GB RAM. **Môi trường chính: Fedora, GNOME, fcitx5-unikey** (Keishi, 24/12 15:46 và 15:51 UTC); Windows vẫn hỗ trợ. Dung lượng VRAM 4 GB là suy ra từ dòng card.

## 1. Khuyến nghị

| Lớp | Chọn | Dự phòng |
|---|---|---|
| UI | **GPUI 0.3.0 qua `gpui-kit` 1.1.0** (Apache-2.0) | Tauri 2 + CodeMirror 6 + pdf.js |
| Editor markdown | **Fork `zorite-editor` 0.11.17** (MIT), đưa vào repo và đổi sang `gpui` 0.3.0 | Editor của `gpui-kit` ở chế độ hiện mã markdown có tô màu, kèm khung xem trước |
| PDF | **PDFium qua `pdfium-render` 0.9.8** (MIT/Apache), kèm `libpdfium.so` (Windows: `pdfium.dll`) | `hayro` 0.10.0 (thuần Rust) cho phần render |
| OCR | **Tesseract 5 với `vie+eng`**, chạy CPU trong tiến trình riêng (Apache-2.0) | PP-OCRv6 small qua `oar-ocr` 0.12.0, chỉ cho tài liệu tiếng Anh |
| Search | **SQLite FTS5 qua `rusqlite` 0.44**, có cột bỏ dấu tự làm | Tantivy 0.27.0 (MIT) sau cùng một trait |
| Semantic search | **Chưa làm ở bản đầu** | Lưu vector trong SQLite, quét thẳng |
| Lưu trữ | **Note là file `.md` thường; SQLite cho index, tiến độ, metadata** | |
| Toolchain | **Rust 1.101; Linux là đích build chính, MSVC trên Windows** | |

Stack này giữ đúng ưu tiên Rust và native, không cần webview. Gõ tiếng Việt, rủi ro lớn nhất, đã chạy đúng tự động trên GNOME Wayland với fcitx5-unikey sau hai bản vá (mục 2). Còn phải thử trên máy Fedora thật, và trên Windows.

## 2. UI

### Vì sao GPUI
- Đã chín hơn nhiều trong tháng 12/2026: GPUI tách thành [repo riêng](https://github.com/zed-industries/gpui) với bản 0.3.0 (09/12), [`gpui-kit`](https://github.com/longbridge/gpui-kit) lên 1.0 (14/12) và 1.1.0 (21/12).
- `gpui-kit` có sẵn phần lớn thứ Zbook cần: tab kéo thả, chia pane, danh sách ảo hóa, cây file, command palette, theme, animation, hiển thị markdown, test UI không cần cửa sổ.
- Trên Linux, GPUI vẽ bằng Vulkan qua `wgpu` và dùng `cosmic-text` cho chữ; trên Windows là DirectX 11 và DirectWrite.
- Có sẵn app cùng loại để tham khảo: [MarkVerse](https://github.com/markverse-app/markverse) là editor markdown WYSIWYG trên `gpui-kit` 1.1.0, có bản Windows khoảng 33 MB, giấy phép MIT (riêng kernel editor là Apache-2.0).

### So sánh

| | Ưu | Nhược với Zbook |
|---|---|---|
| **GPUI + gpui-kit** | Native, có dock và editor sẵn, có editor live preview mã nguồn mở | Trước 1.0, API còn đổi; lần build đầu lâu |
| Tauri 2 | CodeMirror và pdf.js rất chín, viết nhanh | Không native; có lỗi IME ở tầng WebView2; thêm tiến trình trình duyệt |
| Slint 1.19 | Ổn định | GPL, royalty-free hoặc trả phí; chưa tìm thấy editor live preview |
| Iced 0.14 | MIT | Bản mới nhất từ 12/2025; phải tự làm editor và dock |
| egui 0.38 | Đơn giản | Hợp công cụ nội bộ hơn; phải tự làm editor live preview |

Rune, framework mới hơn, chưa có bản phát hành nào nên không xét ([so sánh 20/12](https://www.bitdoze.com/gpui-vs-rune/)).

### Gõ tiếng Việt
**Linux (chính).** Đã gõ thật vào một cửa sổ GPUI 0.3.0 trong GNOME Shell 46 không màn hình, bằng fcitx5-unikey:

| Đường | Kết quả |
|---|---|
| Wayland, GNOME, fcitx5-unikey | Đúng dấu. Cần hai bản vá: chữ chốt tới sau khi cửa sổ mất focus bị GPUI bỏ; Ctrl+Z kẹt ở từ đầu tiên |
| X11 hoặc XWayland, fcitx5 | Hỏng: "Can't read xim message", chỉ ra chữ không dấu |
| X11 hoặc XWayland, ibus-unikey | Hỏng: mất chữ cuối của mỗi từ, trùng [gpui#220](https://github.com/zed-industries/gpui/issues/220) |

Nên chạy Wayland thuần. fcitx5 trước 5.1.20 làm mất từ đang gõ khi bấm chuột; Fedora 43 và 44 có [5.1.21](https://packages.fedoraproject.org/pkgs/fcitx5/fcitx5-libs/fedora-44.html). Bản vá, script và kết quả đầy đủ: `prototypes/linux-ime-gpui/README.md`; cách dùng trong app: `07` mục 8.1, 11.4, 13.

**Windows.** Có hai cơ chế khác nhau và phải thử cả hai:
- **Unikey/EVKey** gửi phím Backspace rồi chèn ký tự Unicode.
- **Telex có sẵn của Windows** dùng composition của IME.

| Framework | Bằng chứng tìm được |
|---|---|
| GPUI | Mã nguồn 0.3.0 xử lý cả ký tự chèn (`VK_PACKET` rồi `WM_CHAR`) lẫn composition. Zalux, app chat Việt viết bằng GPUI, từng [không gõ được bằng Unikey](https://github.com/todo-laterx/zalux-r/issues/12), nay đã đóng. Còn mở: [composition không kết thúc khi ô nhập mất focus](https://github.com/zed-industries/gpui/issues/218) và [báo cáo mất chữ tiếng Việt trong khung chat của Zed](https://github.com/zed-industries/zed/issues/64707), không có chi tiết để tái hiện. |
| Tauri/WebView2 | [WebView2 làm rơi ký tự IME đầu trong contentEditable](https://github.com/MicrosoftEdge/WebView2Feedback/issues/5625). SoloMD đã [bỏ contentEditable trên Windows](https://solomd.app/blog/webview2-ime-why-we-left-contenteditable/) vì lỗi này. Báo cáo là với tiếng Trung. |
| egui | VectorCraft từng [mất dấu với Unikey](https://github.com/storytold/vectorcraft/pull/3307) do xử lý Backspace và chữ sai thứ tự; đã sửa trong app. |
| Slint, Iced | Không tìm thấy báo cáo cụ thể về Unikey. Đây là thiếu dữ liệu, không phải bằng chứng là chạy tốt. |

Không framework nào sạch lỗi, nên tiêu chí này không loại GPUI, và chuyển sang Tauri cũng không tự giải quyết được.

Với lỗi của Zalux, họ có thêm manifest `asInvoker` hai ngày sau khi issue đóng. Suy đoán của tôi là cửa sổ chạy quyền cao hơn Unikey thì Unikey không can thiệp được. Tôi không đọc được phần thảo luận để xác nhận. Zbook nên khai báo `asInvoker` và không bao giờ chạy với quyền admin.

### Editor markdown
`zorite-editor` ẩn ký hiệu markdown và chỉ hiện lại quanh con trỏ, giống Obsidian. Nó có bảng, công thức, ảnh, checkbox, wiki-link, undo và có test IME.

- **Vướng mắc:** bản trên crates.io dùng `gpui-pre`, còn `gpui-kit` 1.1.0 dùng `gpui` 0.3.0. Hai kiểu dữ liệu không ghép được với nhau.
- **Đã kiểm chứng:** đổi dependency của `zorite-editor`, `zorite-markdown` và `gpui-bidi` sang `gpui` 0.3.0 thì một app nhỏ gồm `gpui-kit` và editor này qua được `cargo check` cho Windows (target GNU), không phải sửa dòng code nào của editor.
- **Trên Linux:** 95/95 test gốc đạt với `gpui` 0.3.0, và editor chạy trong cửa sổ thật cạnh ô nhập của `gpui-kit`.
- **Chưa kiểm chứng:** chưa chạy trên Windows, chưa build bằng MSVC.
- **Lưu ý:** thư viện này gần như do một người làm và ít người dùng. Vì vậy phải fork vào repo và coi là code của mình.

## 3. PDF

PDFium là engine của Chrome, cho cả ảnh trang lẫn tọa độ từng ký tự. Đo trên PDF tiếng Việt 300 trang tự tạo, máy cloud 4 nhân:

| Việc | Kết quả |
|---|---|
| Mở file | 1,2 ms |
| Lấy 706.565 ký tự kèm tọa độ | 430 ms cho cả 300 trang |
| Render trang rộng 900 px | 5,6 ms |
| Render trang rộng 1800 px | 24,5 ms |

Dấu tiếng Việt được giữ đúng. PDF thật có ảnh và font phức tạp sẽ chậm hơn.

- PDFium không an toàn đa luồng, nên mọi lời gọi đi qua **một luồng riêng** có hàng đợi ưu tiên: trang đang xem, trang kế, rồi index.
- Chỉ giữ texture của trang gần khung nhìn và đặt trần bộ nhớ, vì VRAM còn ít. Khi zoom, phóng ảnh cũ trước rồi thay bằng ảnh nét.
- Không chọn MuPDF vì AGPL-3.0. [`gpui-pdf`](https://docs.rs/gpui-pdf) (MIT, dùng `hayro`) đáng đọc để học cách ảo hóa trang và chọn chữ.

## 4. OCR

Đo trên trang A4 tự tạo ở 200 dpi, 2 font, 3 mức nhiễu. Số là tỉ lệ lỗi ký tự (CER):

| | Tiếng Việt | Tiếng Anh | Thời gian mỗi trang |
|---|---|---|---|
| **Tesseract 5.3.4** (`vie+eng`, 1 luồng) | **0-0,47%** | 0% | 0,8-1,5 giây, khoảng 62 MB RAM |
| PP-OCRv6 small (ONNX, CPU) | 14,6-16,7% | 0-0,09% | 1,9-3,3 giây |

PP-OCRv6 bỏ hẳn nhiều chữ có dấu ("hợp" thành "hp", "thực vật" thành "thc vt"), nên bỏ dấu khi search cũng không cứu được. [Benchmark Nôm](https://nom-vn.nrl.ai/tasks/ocr) cũng cho kết quả tương tự với PP-OCRv5 (24,7% trên chữ in sạch) và chọn Tesseract cho chữ in.

Giới hạn: ảnh thử là chữ in giả lập. Theo Nôm, Tesseract sai khoảng 30% trên bản quét kém và 69% trên chữ viết tay. Bản đầu nên báo "OCR chất lượng thấp" cho các trang này.

Cách chạy:
- Linux dùng gói của bản phân phối (Fedora: `tesseract`, `tesseract-langpack-vie`); Windows đóng gói `tesseract.exe`. Cả hai cần `vie` và `eng`, gọi như tiến trình con và lấy đầu ra TSV, có sẵn tọa độ từng từ và độ tin cậy. Tiến trình con hỏng không kéo theo app, và cách này tránh phải build Tesseract trong Cargo.
- Không dùng GPU. Mặc định **1 worker** ưu tiên thấp, tối đa 3 khi máy rảnh, và **tạm dừng khi AI đang trả lời**.
- OCR theo trang, trang đang xem trước. Lưu từng trang để tắt app rồi mở lại vẫn chạy tiếp.
- Chỉ OCR trang không có text layer dùng được. Ước tính 300 trang mất khoảng 6-7 phút với 1 worker, cần đo lại trên máy của Keishi.

## 5. Search

FTS5 đủ nhanh và nằm chung file với metadata, nên không phải đồng bộ hai kho. Đo trên 30.000 trang giả lập, khoảng 400 từ mỗi trang:

| Truy vấn | FTS5 | Tantivy |
|---|---|---|
| Cụm không dấu "quang hop" | 6,1 ms | 1,4 ms |
| Cụm có dấu "quang hợp" | 4,8 ms | 1,1 ms |
| Hai từ (AND) | 16 ms | 0,3 ms |
| Tạo index | 16,8 giây | 3,9 giây |

Tantivy nhanh hơn, nhưng cả hai đều dưới ngưỡng người dùng nhận ra. Chuyển sang Tantivy nếu truy vấn thường vượt 50 ms trên dữ liệu thật.

**Quy tắc cho tiếng Việt:**
- `remove_diacritics` có sẵn của FTS5 **không đổi "đ" thành "d"**: gõ "duong" không ra "đường" (đã thử). Vì vậy app phải tự chuẩn hóa: NFC, chữ thường, bỏ dấu, đ thành d.
- Index hai cột: `body` giữ dấu và `fold` bỏ dấu. Query có dấu thì tìm ở `body` trước rồi bổ sung từ `fold`; query không dấu chỉ tìm ở `fold`.
- Không cần tách từ tiếng Việt. Nhiều âm tiết thì tìm theo cụm trước, theo AND sau.

**Khi đang gõ dở từ:** tìm theo tiền tố có xếp hạng từng mất khoảng 550 ms ở trường hợp xấu. Bật `prefix='1 2 3'` và chưa xếp hạng thì còn dưới 1 ms trong phép thử riêng (có xếp hạng: 10-72 ms). Nên trả kết quả chưa xếp hạng ngay khi gõ, rồi xếp hạng khi ngừng gõ khoảng 150 ms.

**Highlight đúng vị trí:** lưu text của trang và tọa độ từng từ, cùng bảng ánh xạ từ chuỗi bỏ dấu về ký tự gốc. FTS5 trả về trang; app tìm vị trí trong trang rồi vẽ khung. PDF có text và PDF quét dùng chung một định dạng này.

**Semantic search để sau.** Mục tiêu cốt lõi là tìm keyword, BM25 cũng đủ làm nguồn trang cho AI ở bản đầu, và model embedding sẽ tranh tài nguyên với LLM. Thêm khi có ví dụ thật mà keyword không tìm ra.

## 6. Lưu trữ

```
<thư mục project>/
  pdfs/            file PDF; cho phép tham chiếu file nằm ngoài
  notes/*.md       markdown thường, mở được bằng Obsidian
  .zbook/
    project.json   tên, danh sách file, thứ tự
    zbook.db       SQLite (WAL): text và tọa độ, FTS5, tiến độ, trạng thái OCR
```

- **Nguồn thật** là file `.md` và PDF. Index dựng lại được. Tiến độ đọc và highlight thì không, nên cần xuất định kì ra JSON trong `.zbook/`.
- Nhận diện PDF bằng hash nội dung, để đổi tên hay di chuyển file không mất tiến độ.
- Liên kết note tới PDF là link markdown thường, ví dụ `[tr. 12](../pdfs/a.pdf#page=12)`.
- Lưu note bằng cách ghi file tạm rồi đổi tên. Theo dõi thay đổi từ bên ngoài bằng `notify` 9.0.1; nếu note đang sửa dở thì hỏi, không ghi đè.
- Tiến độ lưu theo trang (thời gian xem, đã đọc hay chưa). Quy tắc tính nằm ở `02-ux-research.md`.
- Cảnh báo khi project nằm trong thư mục đồng bộ như OneDrive, vì SQLite WAL có thể hỏng ở đó.

## 7. Rủi ro cần kiểm chứng sớm

Làm mục 1 và 2 **trước khi viết tính năng**.

| # | Rủi ro | Cách thử | Nếu hỏng |
|---|---|---|---|
| 1 | Bộ gõ sai trong editor: fcitx5-unikey trên Fedora (đã đạt phần tự động); Unikey, EVKey, Telex trên Windows (chưa thử) | App nhỏ trên máy Keishi: gõ "tiếng Việt", "đường", "nghiêng" nhanh, ở giữa dòng, trong heading, chữ đậm và ô tìm kiếm; đổi focus khi đang ghép dấu | Sửa ở fork; sau đó thử editor của gpui-kit; cuối cùng mới sang Tauri |
| 2 | Fork `zorite-editor` lỗi khi chạy với `gpui` 0.3.0 | Bộ test đã đạt trên Linux. Còn: mở note 5.000 dòng, build MSVC | Editor của gpui-kit |
| 3 | UI thiếu VRAM khi AI đang chạy | Mở 2 PDF, cuộn nhanh trong lúc AI trả lời, theo dõi VRAM | Giảm cache trang; cho app dùng GPU tích hợp nếu máy có |
| 4 | OCR làm AI chậm | Đo token/giây khi có và không có OCR nền | Giữ 1 worker, tạm dừng khi AI chạy |
| 5 | PDF tiếng Việt cũ dùng font TCVN3/VNI cho text layer rác | Thử vài giáo trình cũ; đo tỉ lệ âm tiết hợp lệ | Bỏ text layer, OCR lại trang đó |
| 6 | GPUI đổi API | Khóa đúng phiên bản và giữ `Cargo.lock` | Chỉ nâng cấp ở mốc riêng |

## 8. Ghi chú cho người build

- `gpui-macros` 0.3.0 **không biên dịch được với Rust 1.97**; 1.101 thì được. Ghim toolchain bằng `rust-toolchain.toml`.
- Khóa `gpui-kit = "=1.1.0"`; nó tự kéo `gpui` 0.3.0. Không thêm crate nào phụ thuộc `gpui-pre`.
- `gpui-kit` chỉ bật sẵn feature `x11`: phải tự bật `wayland` cho `gpui` và `gpui_platform`.
- Linux cần khi build (tên gói Ubuntu): `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libwayland-dev`, `libxcb1-dev`, `libfontconfig-dev`, `clang`, `pkg-config`. Khi chạy cần Vulkan.
- Windows cần Visual Studio Build Tools (Desktop development with C++) và Windows SDK.
- Lần build đầu lâu: `cargo check` cho Windows mất khoảng 1,5 phút trên máy cloud 4 nhân, build đầy đủ sẽ lâu hơn. Thư mục target khoảng 2,5 GB.
- Mã thử nghiệm nằm ở `prototypes/pdf-search-ocr/`. Đây là mã đo tạm, đường dẫn viết cứng, không dùng làm nền cho app.
