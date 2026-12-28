# Tiến độ, việc nền, cài đặt: ghi chú cho người code

Cập nhật 24/12/2026. Tab `system` trên [canvas](https://claude.ai/artifact/Trm7phTAwf8Py5WHi2Bum8#page-system). Mã sinh: `design/src/system.py`. Hành vi gốc: `05-product-spec.md` mục 4.2, 4.5, 4.6, 4.7. Chỗ ghi **[TK]** là quyết định của bản thiết kế, spec chưa nêu, Keishi chưa xác nhận.

## 1. Ba nơi, ba cách mở

| Nơi | Mở bằng | Dạng |
|---|---|---|
| Tiến độ | Nhấn dòng "Đã đọc 276/1.454 trang" đầu sidebar; menu "Đã đọc" ở thanh dưới PDF; bảng lệnh | Tab trong pane đang focus, mỗi project một tab **[TK]** |
| Việc nền | Nhấn dòng việc nền ngay trên hàng Cài đặt ở chân sidebar, dòng này chỉ có khi có việc; bảng lệnh | Lớp nổi 360 px, neo trên dòng đó, Esc hoặc nhấn ra ngoài để đóng |
| Cài đặt | Nút "Cài đặt" góc dưới trái sidebar; nút trạng thái cùng hàng mở thẳng mục của nó; bảng lệnh | Hộp thoại 800×600 giữa cửa sổ, nền tối 36% đen; cao tối đa bằng cửa sổ trừ 48, nội dung cuộn |

Tiến độ là tab để đặt cạnh PDF được. Nó không phải file, không hiện trong hai nhóm của sidebar, và vẫn tính vào giới hạn 2 pane.
Trang tổng quan của project chỉ xem nhanh và dẫn sang đây.

### Chân sidebar (Keishi, 28/12)

Một hàng luôn đứng yên: "Cài đặt" bên trái, các nút trạng thái **AI**, **OCR**, **Nghe** bên phải. Rê chuột thì nói rõ trạng thái, bấm thì mở đúng mục Cài đặt. Việc nền, hoặc gợi ý phím lúc đang tìm, có hàng riêng ở trên. Code: `views/lights.rs`.

| Dấu | Nghĩa |
|---|---|
| ✓ | Dùng được. AI chưa nạp model hay chạy chậm vẫn là ✓, chú thích nói thêm |
| ⊕ | Chưa cài hoặc còn thiếu, bấm để cài |
| Vòng quay, vòng phần trăm | Đang khởi động hoặc kiểm tra, đang tải model |
| ⓘ đỏ | Hỏng |
| Vòng nét đứt mờ | Bản này chưa có |

Mỗi trạng thái một hình, vì theme Đơn sắc không có màu. Tắt AI thì nút AI biến mất như mọi nút AI khác. Sidebar hẹp hơn 240 px thì "Cài đặt" chỉ còn icon.
**Nghe** chờ phần sách nói: nối trạng thái thật vào `lights::voice`, thay nội dung `Section::Voice` trong `views/settings/mod.rs`.

## 2. Tiến độ (PRO)

| Màn hình | Artboard |
|---|---|
| Chính, sáng và tối | `Progress`, `ProgressDark` |
| Pane hẹp cạnh PDF | `ProgressBeside` |
| Danh sách đoạn đã diễn đạt | `ProgressSaid` |
| Chưa đọc gì, và chọn phần đã đọc từ trước | `ProgressEmpty`, `ProgressPick` |
| Sửa khi đang đọc, theo chương, theo khoảng trang | `MarkPage`, `MarkChapter`, `MarkRange` |
| Sau khi bỏ qua và xác nhận xong | `MarkSkipped` |

- **Dải trang** vẽ đúng vị trí các trang đã đọc, không phải thanh phần trăm. Dùng chung dữ liệu với dải 3 px cạnh thanh cuộn (PRO-08). Thanh tổng ở đầu trang thì là phần trăm.
- **Bố cục:** nội dung tối đa 1080. Pane từ 900 trở lên có hai cột (danh sách, cột 304); hẹp hơn thì xếp dọc, cột "Diễn đạt" và "Vướng" đổi thành icon có tooltip.
- **Chương** lấy từ outline của PDF. Không có outline thì không có mũi tên mở; menu của file có "Đánh dấu theo trang…" mở `MarkRange`. Outline nhiều cấp chỉ dùng cấp 1 **[TK]**.
- **Bấm một đoạn** mở đúng chỗ ở pane còn lại; đang có một pane thì chia pane. Đây là ngoại lệ có chủ ý của quy tắc "click mở ở pane đang focus", vì danh sách cần còn đó, giống liên kết trong note (NOTE-05). Đoạn nguồn sáng 700 ms rồi mờ 500 ms.
- **"Đã rõ"** gỡ đánh dấu còn vướng, có thông báo kèm "Hoàn tác". Không hỏi lại, không nhờ AI kiểm.
- **Bỏ qua** trừ trang khỏi cả tử số và mẫu số. Mẫu: 276/1.454 thành 276/1.432, giáo trình 168/420 thành 168/398.
- **"Đánh dấu đã xong"** chỉ hiện khi mọi trang không bị bỏ qua đều đã đọc. App không tự kết luận.
- Mọi thao tác đánh dấu áp dụng ngay và hoàn tác được, kể cả đánh dấu cả file. Tính lại phần trăm ở mọi project có PDF đó.
- 0 trang đã đọc thì ghi "Chưa bắt đầu", không vẽ dải và không ghi 0%.
- "Đọc tiếp" về file và trang đọc gần nhất, không phải trang chưa đọc đầu tiên.

## 3. Việc nền (APP-04)

Dòng việc nền ở chân sidebar là bản tóm tắt. Khi nhiều việc cùng lúc, hiện việc có mức cao nhất:
lỗi cần xử lý (ổ đĩa đầy, trang lỗi) > đã tạm dừng > tạm nghỉ khi AI trả lời > đang nhận dạng chữ > dựng chỉ mục > tải model. Không có gì để báo thì không hiện chữ nào (Keishi, 25/12).

| Trạng thái | Artboard | Hành vi |
|---|---|---|
| Đang chạy, đang chờ | `Jobs`, `JobsDark` | Thời gian còn lại chỉ hiện sau khoảng 10 trang, làm tròn phút |
| AI đang trả lời | `JobAi` | Tự nghỉ, tự chạy lại; không cần người dùng làm gì |
| Người dùng tạm dừng | `JobPaused` | Nhớ qua lần mở app sau. Trang đang xem cũng không OCR |
| Còn trang lỗi | `JobErrors`, `JobErrorPages` | Bấm trang để mở. "Thử lại" chỉ chạy các trang lỗi. Hạn 60 giây mỗi trang **[TK]** |
| Dựng lại chỉ mục | `JobIndex` | Từ chữ đã trích, không OCR lại |
| Hết dung lượng | `JobDisk` | Dừng mọi việc ghi đĩa, giữ phần đã xong |
| Mất mạng khi tải | `JobOffline` | Tự tải tiếp; OCR không bị ảnh hưởng |
| Không có việc | `JobIdle` | |

- Không bật thông báo khi OCR xong. Chỉ báo khi cần người dùng làm gì đó.
- "OCR mờ" không phải lỗi và không vào danh sách này.
- Lập chỉ mục từng trang ngay sau OCR không hiện thành việc riêng. Chỉ việc dựng lại toàn bộ mới hiện.

## 4. Cài đặt (APP-01, APP-05, APP-07)

Năm mục: **Giao diện** (`SetLook`), **AI học tập** (`SetAi`, `SetAiDark`, `SetAiNone`, `SetAiOff`), **Nhận dạng chữ** (Keishi, 25/12; chưa có hình), **Giọng đọc** (Keishi, 28/12; chờ phần sách nói), **Dữ liệu** (`SetData`, `SetDataSync`). Áp dụng ngay, không có nút Lưu. Mở lại đúng mục đã xem lần trước.

- **Giao diện:** năm thẻ theme (Sáng, Tối, Đơn sắc sáng, Đơn sắc tối, Gỗ) và công tắc "Theo hệ thống" (hình trong tab vẽ bản cũ có ba thẻ, làm theo câu này). Cỡ chữ ghi chú 14 đến 20 px **[TK]**. Màu trang PDF ở đây chỉ là mặc định cho PDF mở lần đầu. Giảm chuyển động theo hệ điều hành, không có công tắc.
- **Nhận dạng chữ:** Tesseract đã đủ, chưa cài, thiếu ngôn ngữ hay không chạy được; lệnh cài kèm "Copy" và "Kiểm tra lại"; công tắc "Tự nhận dạng ở nền" là một với "Tạm dừng" ở Việc nền.
- **Dữ liệu:** đổi thư mục thì hiện nút "Mở lại Zbook để chuyển"; lúc mở lại, app sao chép, kiểm tra, trỏ sang nơi mới, rồi mới xóa nơi cũ (`07` mục 3.1). Hình trong tab vẽ kiểu chuyển ngay, làm theo câu này. Từ chối thư mục đang được OneDrive, Dropbox hay Google Drive đồng bộ, vì SQLite có thể hỏng. "Xuất bản sao" tạo file JSON.
- **Cập nhật:** chỉ kiểm tra khi bấm.
- **Bật tắt AI:** tắt thì nhả model khỏi VRAM ngay, giữ file và lịch sử.
- **Nạp AI sẵn khi mở app** (Keishi, 25/12): mặc định bật, chỉ hiện khi AI đang bật. Bật là nạp ngay (`07` mục 9.1).

### Model

| Trạng thái | Artboard | Hành vi |
|---|---|---|
| Đang tải, tạm dừng, mất mạng | `ModelLoading`, `ModelPaused`, `ModelOffline` | Tải tiếp bằng HTTP Range vào file `.part`. Đóng cài đặt vẫn tải; tiến độ có ở Việc nền |
| Kiểm tra file | `ModelVerify` | SHA-256, chưa cho dùng |
| File lỗi | `ModelBad` | Xóa file hỏng, "Tải lại" |
| Thiếu chỗ | `ModelNoSpace` | Kiểm tra trước khi tải, gồm cả phần dự phòng |
| Đang khởi động | `ModelStart` | |
| Thiếu VRAM | `ModelLowVram` | Đã giảm số lớp trên GPU; vẫn dùng được |
| Hỏng liên tục | `ModelCrash` | Sau lần chạy đầu và 2 lần tự khởi động lại |
| File `.gguf` không hợp | `ModelWrong` | So với danh sách model Zbook hỗ trợ |

- Menu "…" của model đã có: Khởi động lại AI, Mở thư mục, Xóa khỏi máy (hỏi lại, nêu dung lượng được giải phóng).
- Chỉ nạp một model mỗi lúc. Đổi model khi đang trả lời thì đợi câu đó xong.
- Nhãn "Nên dùng" thuộc về **Bolt E4B**, model mặc định Keishi chọn 24/12. Hình vẽ (cả `ai/S1`) còn gắn cho Bonsai vì vẽ trước đó; code đọc từ cấu hình, không theo hình.
- token/giây chỉ hiện sau khi đã chạy trên chính máy đó. Trước khi tải chỉ ghi dung lượng và VRAM.
- Kích thước file và VRAM trong hình là số Keishi đo. "GTX 1650 Ti" là chữ mẫu, app đọc tên GPU thật.
- **Cần kiểm tra trước khi phát hành:** giấy phép của Bolt E4B. Nguồn thứ ba ghi OpenMDW-1.1, tôi chưa đọc bản gốc.

## 5. Bàn phím

Tiến độ: `↑↓` đi giữa các hàng, `←→` gập mở, `Enter` mở, phím menu mở "…". Cài đặt: `↑↓` đổi mục, `Tab` vào nội dung, `Esc` đóng và trả focus về nơi đã mở.

## 6. Khớp với tab khác

- **Nút "Đã đọc" ở thanh dưới PDF** (`MarkPage`) là phần thêm của tab này, nay có ở mọi hình PDF. Vị trí: ngay sau nút Mục lục; nhãn đổi theo trang đang xem: "Đã đọc", "Chưa đọc", "Bỏ qua". Pane dưới 480 chỉ còn icon.
- **OCR của file đang mở** xem ở thanh dưới PDF (`pdf/OcrDetail`); lớp Việc nền gom mọi file. Cùng một hàng đợi, nên dừng ở chỗ này thì chỗ kia cũng dừng.
- Mục lục giáo trình trong hình lấy đúng số trang của `pdf/Outline`.

## 7. Chưa vẽ

Màn hình tiến trình khi chuyển thư mục dữ liệu, hộp thoại xóa model, kết quả kiểm tra cập nhật. Cả ba dùng `z-dialog` và `z-prog` có sẵn.
Các artboard là hình tĩnh, chưa bấm thử được.
