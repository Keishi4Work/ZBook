# Tìm kiếm (SEA, PDF-05): ghi chú cho người code

Canvas: https://claude.ai/artifact/Trm7phTAwf8Py5WHi2Bum8#page-search. Mã sinh: `design/src/search.py`, bản chạy thử: `design/src/search_proto.py` (artboard `search/Prototype`). Hành vi gốc theo `05-product-spec.md` mục 4.3. Mục có **[UI]** là quyết định thêm khi vẽ, đổi được.

`Ctrl+P` và bảng lệnh thuộc tab Project. Hàng "Tìm trong nội dung" ở đó mở bảng này kèm từ đang gõ.

## 1. Cấu trúc bảng tìm

Ô "Tìm trong project" luôn nằm ở đầu sidebar. Khi ô có focus, phần bên dưới đổi từ danh sách file sang kết quả. Sidebar không đổi bề rộng (256, kéo được 200-400).

Từ trên xuống:
1. Ô tìm, nút đóng.
2. Lọc `Tất cả | PDF | Ghi chú`, nút `“”` (đúng cụm).
3. Dòng tổng "24 chỗ, 5 tài liệu" và menu phạm vi (File này, Project này, Mọi project).
4. Tối đa **một** dòng báo cố định (mục 4).
5. Danh sách: hàng file 28 px, dưới là các chỗ khớp. Mỗi chỗ: cột số trang 26 px, tối đa 2 dòng ngữ cảnh 12/18.
6. Chân sidebar: gợi ý phím khi ô tìm có focus, lời nhắc `Ctrl Shift F` khi không.

- Nhóm mặc định hiện 3 chỗ đầu, rồi "Xem thêm n kết quả" mở phần còn lại tại chỗ. **[UI]**
- Kết quả trong ghi chú không có số trang. Khi lọc Ghi chú, dòng phụ cho biết chỗ khớp nằm ở mục nào. **[UI]**
- Phạm vi "Mọi project" nhóm theo project trước, rồi theo file. Project đang mở đứng đầu. **[UI]**
- Danh sách phải ảo hóa: từ phổ biến có thể khớp hàng nghìn chỗ.

## 2. Phím và chuột

| Thao tác | Kết quả |
|---|---|
| `Ctrl+Shift+F` | Mở bảng, focus ô tìm, chọn sẵn chữ cũ. Đang có đoạn chọn thì điền đoạn đó **[UI]** |
| `↑` `↓` | Xem trước ngay ở pane đang focus, trong tab xem trước. Ô tìm vẫn giữ focus |
| Click kết quả | Như `↑↓` |
| `Enter` | Giữ tab lại, chuyển focus vào tài liệu. Chưa chọn gì thì lấy kết quả đầu |
| `Ctrl+Enter`, `Alt+click`, nút khi rê chuột | Mở ở pane kia, tạo pane nếu chưa có. Pane gốc trở về chỗ đang đọc |
| `Esc` lần 1 | Đang xem trước thì trả pane về đúng file, trang, vị trí cuộn cũ. Từ khóa và kết quả còn nguyên |
| `Esc` lần 2, nút × | Đóng bảng, sidebar về danh sách file |
| `Alt+←`, chip "Quay lại …" | Về chỗ cũ sau khi đã `Enter` |

- "Chỗ cũ" chụp **một lần** trước lượt xem trước đầu tiên, gồm tab, trang, vị trí cuộn và pane focus. Mũi tên tiếp theo không ghi đè. Nhờ vậy lịch sử `Alt+←` chỉ thêm một mục, không phải mỗi lần bấm mũi tên một mục.
- Trang xem trước không tính vào tiến độ đọc, cho tới khi người dùng `Enter` hoặc cuộn. **[UI]**
- Bỏ qua mọi phím điều khiển khi bộ gõ đang ghép dấu (Unikey, Telex): `Enter` lúc đó là chốt chữ, không phải mở kết quả.
- Kết quả còn đó khi chuyển file hoặc khi focus sang tài liệu.

## 3. Khớp chữ và thứ tự

Chuẩn hóa: NFC, chữ thường, bỏ dấu, `đ` thành `d`. FTS5 không tự đổi `đ`. Giữ ánh xạ vị trí từ chuỗi bỏ dấu về ký tự gốc để tô đúng chữ.

| Người dùng gõ | Tìm |
|---|---|
| Không dấu: `ky vong` | Mọi cách đặt dấu |
| Có dấu: `kỳ vọng` | Như trên, chỗ đúng dấu xếp trước. Chỗ khác dấu vẫn có, thường là chữ OCR rơi dấu |
| Ngoặc kép hoặc bật `“”` | Đúng cụm, trọn từ. Đã gõ dấu thì phải đúng dấu **[UI]** |
| Nhiều từ, có đúng cụm | Chỗ khớp cụm trước. Dưới 20 trang thì thêm ở cuối nhóm "Có đủ các từ", không trộn vào trên |
| Nhiều từ, không có đúng cụm | Trang có đủ các từ, kèm dòng "Không có đúng cụm này. Đây là các trang có đủ các từ." Dòng tổng đếm "trang" thay cho "chỗ" |

- Khớp từ đầu âm tiết, cho phép gõ dở âm tiết cuối: `kỳ vọ` ra `kỳ vọng`.
- Hiện ngay khi gõ, xếp hạng sau khi ngừng 150 ms. Đã chọn một kết quả thì không đảo thứ tự nữa.
- Đổi từ khóa, bộ lọc hoặc phạm vi thì bỏ lựa chọn và trả pane về chỗ cũ.
- FTS5 trả về trang. App tự tìm từng chỗ khớp trong trang để có số "chỗ". Phần đếm này có thể chạy sau khi nhóm đầu đã hiện.

## 4. Trạng thái

Dòng báo cố định, ưu tiên từ trên xuống, chỉ hiện một:

| Tình huống | Artboard | Hành vi |
|---|---|---|
| Dựng lại chỉ mục | `Rebuild` | Tự chạy từ chữ đã trích, không OCR lại. Kết quả có dần theo từng file |
| Không có đúng cụm | `Loose` | Xem mục 3 |
| Còn trang đang nhận dạng | `Pending` | Đếm trong phạm vi đang tìm. Kết quả mới vào cuối, nhãn "Mới". Giữ nguyên vị trí màn hình của mục đang chọn |
| Có trang không nhận dạng được | `Failed` | "Xem 3 trang" mở danh sách trang lỗi của tab Đọc PDF |

Trong vùng danh sách:

| Tình huống | Artboard | Hành vi |
|---|---|---|
| Chưa gõ | `Before` | Các lần tìm gần đây, xóa được. Chỉ lưu từ khóa đã mở ít nhất một kết quả **[UI]** |
| Không có kết quả | `None` | Nút "Tìm trong mọi project" |
| Không có vì đang lọc | `NoneFilter` | Nói rõ nhóm kia có bao nhiêu chỗ, một nút để chuyển **[UI]** |
| Trang OCR mờ | `Scan` | Nhãn ở kết quả và ở góc trang. Đoạn trích giữ nguyên chữ OCR sai, để người dùng hiểu vì sao |
| Tìm theo ý nghĩa (P1) | `Related` | Nhóm riêng dưới cùng, không trộn, không tô chữ |

## 5. Trên trang

- Mọi chỗ khớp trong file: `match`. Chỗ hiện tại: `match-current` và viền 1 px `match-current-line`. Chỗ hiện tại ở giữa màn hình theo chiều dọc nếu chưa nhìn thấy.
- Vạch 8×3 cạnh thanh cuộn cho mỗi chỗ khớp, chỗ hiện tại rộng hơn. Vạch nằm bên trái dải tiến độ đọc. Gộp các vạch cách nhau dưới 3 px.
- Đổi kết quả không có chuyển động. Dấu của chỗ hiện tại còn đó nên không cần nháy.
- Trang quét: khung tô lấy từ tọa độ từ do OCR trả về, cùng định dạng với PDF có chữ.
- Đóng bảng tìm thì mọi dấu biến mất.
- Theme tối: trong danh sách, nền chỗ khớp là `match` 24% để không chói, chữ giữ `text-primary`.

## 6. Tìm trong một file (`Ctrl+F`)

- Thanh nổi 400 px ở góc phải trên của pane đang focus, co theo pane hẹp. Mỗi pane một thanh riêng.
- `Enter` tới chỗ sau, `Shift+Enter` về chỗ trước, `Esc` đóng và ở lại trang hiện tại. **[UI]**
- Cùng quy tắc bỏ dấu, ngoặc kép như mục 3. Đếm "3 / 9".
- Nút project trên thanh chuyển từ khóa sang `Ctrl+Shift+F`. Không thấy trong file thì hiện ngay số chỗ trong project (`FindNone`).
- Dùng được trong ghi chú.

## 7. Đã thử và chưa thử

- Đã thử trên bản chạy thử: gõ có dấu và không dấu, `đ`, đúng cụm, không đúng cụm, lọc, phạm vi, xem trước, `Enter`, `Ctrl+Enter`, chip Quay lại, theme tối. Dữ liệu mẫu khoảng 20 trang.
- `Esc` có trong mã, nhưng khi bấm Play trên canvas thì trình xem cũng bắt phím này và thoát Play. Dùng chip Quay lại hoặc nút × để xem hành vi.
- Chưa chứng minh: tốc độ 100 ms (N4) và gõ Unikey (N20). Cả hai cần đo trong app thật.
