# Giao diện đọc PDF: ghi chú cho người code

Cập nhật 24/12/2026. Hành vi gốc: `05-product-spec.md` mục 4.2. Màu, kích thước: `06-ui-design.md` và `design/tokens.json`.

- **Canvas:** https://claude.ai/artifact/Trm7phTAwf8Py5WHi2Bum8#page-pdf
- **Mã sinh:** `design/src/pdf.py` (artboard tĩnh), `design/src/pdf_proto.py` (bản chạy thử)
- **Kéo thả mở pane:** đặc tả chạy được ở `frame/Prototype`, không lặp lại ở tab này.
- Nhãn **[Đề xuất]**: thread này tự chọn, spec chưa nói. Đổi được.

## 1. Artboard theo mã tính năng

| Mã | Artboard (`pdf/…`) |
|---|---|
| PDF-01 cuộn, zoom, tới trang | `Reading`, `ReadingDark`, `View`, `GoTo`, `Prototype` |
| PDF-02 tab, nhớ vị trí | `Switcher`, `TabsMany`, `TabMenu`, `Prototype` |
| PDF-03 hai pane | `DragTab`, `SplitPdf`, `SplitPdfDark`, `SamePdf`, `Divider`, `DropOS` |
| PDF-04 chọn, copy | `Select`, `OcrSelect`, `OcrLow` |
| PDF-06 OCR | `OcrRunning`, `OcrDetail`, `OcrFailed`, `OcrLow`, `OcrStates` |
| PDF-07 thanh bôi đen | `Select`, `SelectDark`, `SelectNarrow` |
| PDF-08 highlight | `HlEdit`, `Prototype` |
| PDF-09 mục lục | `Outline`, `NoOutline` |
| PDF-10 quay lại | `Jump`, `Prototype` |
| PDF-11 màu trang | `View`, `ReadingDark`, `SplitPdfDark` |
| PDF-15 lớp chữ hỏng | `BrokenText` |
| NOTE-04, NOTE-06 phía PDF | `DragQuote`, `QuoteDone`, `Reading` (dấu ở lề) |
| Rỗng, tải, lỗi | `Empty`, `Loading`, `Password`, `PasswordWrong`, `Corrupt`, `Missing` |

`Prototype` còn chạy được thẻ AI: Hỏi, Kiểm tra ý hiểu, Giải nghĩa với phản hồi mẫu, để thử vị trí thẻ và thứ tự focus.

Không vẽ ở đây: tìm trong file (PDF-05, tab Tìm kiếm), mọi trạng thái của thẻ AI (tab AI học tập), PDF-12, 13, 14 (P1).

## 2. Đọc và chuyển trang

- **Vừa bề rộng** là mặc định: `zoom = min(1,25; (bề rộng vùng đọc − 28) / bề rộng trang)`. **[Đề xuất]** Trần 125% để dòng chữ không quá dài trên màn hình rộng; người dùng tự phóng thêm thì không bị chặn.
- Đổi zoom, mở mục lục, kéo vạch chia: giữ nguyên dòng ở **giữa** vùng đọc. Lưu điểm neo theo tọa độ trang, không theo pixel cuộn.
- Trong lúc kéo vạch chia: co giãn ảnh trang đã có, dừng kéo mới vẽ nét lại.
- **Kéo trang** (Keishi, 25/12/2026): nút bàn tay cạnh zoom, bật tắt theo từng tab. Đang bật thì kéo chuột đưa trang đi cả ngang lẫn dọc, không chọn chữ; bấm mà không kéo vẫn mở được highlight. Chưa có phím tắt.
- Nhấn số trang thành ô nhập, hiện trước tên mục chứa trang đó. Enter để tới, Esc để hủy.
- Nhấn mức zoom mở menu cách xem và màu trang. Hai thứ này nhớ theo **từng PDF**, khóa theo hash nội dung.
- Mục lục nằm trong pane, rộng 264, đẩy trang sang bên. **[Đề xuất]** Pane hẹp hơn 720 thì mục lục nổi đè lên trang và tự đóng sau khi chọn.
- Mục đang đọc được chọn sáng theo vị trí cuộn. Mục cha của nó tự mở.

**Thanh dưới:** Mục lục, Đã đọc, Hỏi, trạng thái nhận dạng chữ; số trang ở giữa, zoom bên phải. Quy tắc đầy đủ: `06` mục 5.

**Lịch sử vị trí.** Mọi cú nhảy (mục lục, số trang, link trong PDF, kết quả tìm, chip nguồn) đẩy vị trí cũ vào lịch sử riêng của pane. Cuộn thường thì không. Chip "Quay lại tr. n" ẩn khi cuộn khoảng 2 trang; `Alt+←` vẫn dùng được sau đó.

## 3. Tab

- Đổi tab là 0 ms: giữ trang đang xem của các tab gần đây trong bộ đệm, trở lại đúng vị trí cuộn.
- `Ctrl+Tab`: danh sách theo thứ tự dùng gần nhất **trong pane**. Giữ Ctrl để đi tiếp, thả để mở, Esc để thôi. **[Đề xuất]** Nhấn nhanh dưới 150 ms thì chuyển luôn, không hiện danh sách.
- Hết chỗ thì tab co dần, không dưới 104. Khi vẫn thiếu, nút mũi tên ở cuối dải mở danh sách đủ. Tab đang mở luôn nằm trong vùng nhìn thấy. Tab không mở chỉ hiện nút đóng khi hover.
- Tab nghiêng là tab xem trước. Highlight, trích hoặc cuộn quá một trang thì thành tab giữ lại.
- Thả nhiều PDF từ ngoài vào pane: thêm tất cả vào project, chỉ mở file đầu tiên. **[Đề xuất]**

## 4. Bôi đen và highlight

- Thanh hiện khi **thả chuột**, không hiện trong lúc đang quét. Vị trí: trên dòng đầu của đoạn chọn, cách 8; không đủ chỗ thì xuống dưới đoạn. Luôn nằm gọn trong pane. Cuộn hoặc Esc thì ẩn.
- Pane dưới 480: chỉ còn icon, tooltip kèm phím.
- Lưu highlight dưới dạng **khoảng ký tự cộng danh sách khung, mỗi dòng một khung, theo tọa độ trang** (không theo pixel màn hình). Zoom, xoay màu trang hay đổi pane đều không phải tính lại. `pdf_proto.py` hàm `lines()` cho thấy cách gộp khung.
- Vẽ highlight **dưới** chữ khi tự vẽ được lớp chữ. PDFium trả về ảnh trang đã có chữ, nên dùng phép nhân màu (multiply) trên trang Gốc và Dịu, screen hoặc bảng màu riêng trên trang Tối. Màu lấy từ token `hl-*`.
- Nút Highlight dùng màu gần nhất, vạch dưới icon cho biết màu đó. Nhấn vào highlight để đổi màu hoặc xóa. Xóa có Hoàn tác bằng `Ctrl+Z`. **[Đề xuất]**
- PDF đã OCR và PDF có sẵn chữ dùng chung một đường code chọn chữ.
- Dấu trích ở lề trái, cùng dòng đầu của đoạn. Nhiều đoạn trích cùng dòng thì gộp một dấu. Chấm AI đã thu gọn nằm ở dòng thứ hai.
- Khi đang kéo đoạn chọn sang ghi chú: vạch chèn nằm giữa hai khối, không chèn vào giữa câu.

## 5. Trạng thái nhận dạng chữ

| Trạng thái | Thanh dưới của pane | Góc phải trên của trang | Nhấn vào thanh dưới |
|---|---|---|---|
| Đang kiểm tra | Đang kiểm tra | Không | Bảng nhỏ, không có nút |
| Đang chờ | Đang chờ | Không | Nói đang làm file nào |
| Đang OCR | Vòng tiến trình, x/y | "Đang nhận dạng trang này" | Tiến trình, Tạm dừng |
| Nhường AI | Tạm nghỉ, x/y | Không | Nói sẽ tự chạy tiếp |
| Đã tạm dừng | Đã tạm dừng, x/y | Không | Tiếp tục |
| Xong, có trang lỗi | "3 trang chưa nhận dạng được" | "Chưa nhận dạng được", Thử lại | Danh sách trang, Thử lại tất cả |
| Xong, scan mờ | Không | "OCR mờ", hover để biết lý do | |
| Lớp chữ hỏng | "Đang nhận dạng lại x/y" | "Đang nhận dạng lại trang này" | Giải thích, so chữ trước và sau |
| Sẵn sàng | Không | Không | |

- **Không dùng banner và không tự bật bảng.** OCR là việc nền; trang không được bị đẩy xuống khi trạng thái đổi. Chỉ trang đang được xử lý mới có nhãn.
- Bôi đen trên trang chưa xong: vẽ khung chọn, hiện "Trang này đang được nhận dạng chữ" khoảng 1,8 giây, và đẩy trang lên đầu hàng đợi. Trang xong thì chọn được ngay, không cần mở lại file.
- Mẫu số là số trang **cần** OCR, không phải tổng số trang của file.
- **PDF-15:** gợi ý phát hiện là tỉ lệ âm tiết tiếng Việt hợp lệ của lớp chữ quá thấp, trong khi trang vẫn có nhiều ký tự (`04` mục rủi ro số 5). Dòng so sánh trong bảng lấy từ chính file đó: một cụm ngắn đọc từ lớp chữ hỏng, và cùng chỗ đó sau OCR. Chưa OCR xong trang nào thì bỏ dòng so sánh. Chuỗi TCVN3 trong hình là mẫu minh họa.
- Trang PDF-15 chưa OCR lại xong thì không đưa lớp chữ hỏng vào index, để kết quả tìm không có ký tự lạ. **[Đề xuất]**

## 6. Rỗng, tải, lỗi

- **Tải:** khung trang đúng kích thước lấy từ PDFium trước khi vẽ. Chỉ hiện khung xương khi quá 100 ms, tránh nháy. **[Đề xuất]**
- **Mật khẩu:** nhập ngay trong pane. Sai thì giữ focus ở ô và chọn hết chữ. Không lưu mật khẩu; mở lại app phải nhập lại. **[Đề xuất]**
- **Hỏng:** luôn có một câu lý do. Không hiện mã lỗi của PDFium; ghi mã vào log.
- **Mất file:** hiện đường dẫn cuối. File xuất hiện lại thì tự mở, không cần bấm. Khác nội dung thì hỏi trước khi thay.
- Lỗi chỉ chiếm pane của file đó. Pane bên kia và các tab khác không đổi.

## 7. Chuyển động

Đổi tab, đổi trang: 0. Thanh bôi đen, menu, chip: 120 ms. Mở mục lục: 200 ms cùng đường cong `layout`. Đoạn đích sau khi nhảy từ chip nguồn hoặc kết quả tìm: sáng 700 ms, mờ 500 ms. Hệ điều hành bật giảm chuyển động thì chỉ giữ đổi màu.

## 8. Bàn phím

`Ctrl+0` vừa bề rộng, `Ctrl+W` đóng tab **[Đề xuất]**; còn lại theo bảng phím ở `06` mục 5. Khi đã bôi đen, `Tab` đưa focus vào thanh, mũi tên trái phải để đi, Enter để chọn, Esc về trang.

## 9. Chưa kiểm chứng

- Bản chạy thử là HTML. Nó chứng minh cách tính tọa độ và luồng thao tác, không chứng minh độ mượt trong GPUI.
- Phép nhân màu cho highlight trên ảnh trang chưa thử trong GPUI. Nếu không có sẵn, trộn màu khi dựng texture của trang.
- Các con số ở mục **[Đề xuất]** là phỏng đoán.
