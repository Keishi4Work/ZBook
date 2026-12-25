# UI: Project và thư viện (LIB)

Cập nhật 24/12/2026. Tab `library` trên canvas: https://claude.ai/artifact/Trm7phTAwf8Py5WHi2Bum8#page-library
Mã sinh: `design/src/library.py`; đặc tả chạy được: `design/src/library_proto.py` (artboard `library/Prototype`). Hành vi theo `05-product-spec.md` mục 4.1. Mục đánh dấu **[Đề xuất]** là phần spec chưa nói, chọn khi vẽ.

## Artboard và mã tính năng

| Artboard | Thể hiện |
|---|---|
| `Prototype` | Kéo xếp, thêm PDF, gỡ và hoàn tác, đổi tên, Ctrl P, bảng lệnh, đổi project, Đọc tiếp, sáng và tối |
| `Welcome`, `WelcomeDrop`, `NameProject`, `FolderExists`, `JustAdded` | L1, LIB-01, LIB-02 |
| `Home`, `HomeDark` | L7, LIB-06, PRO-02, PRO-03 |
| `ProjectMenu`, `RemoveProject` | LIB-01 |
| `AddDrop`, `MenuPdf`, `MenuNote`, `NewNote`, `Reorder`, `Collapsed`, `Many` | LIB-02, LIB-03, LIB-08 |
| `QuickOpen`, `QuickOpenDark`, `QuickType`, `QuickFuzzy`, `QuickNone`, `Commands` | LIB-04, LIB-07 |
| `EmptyProject`, `FileMissing`, `DriveOff`, `DifferentFile`, `Duplicate`, `Skipped`, `RemovedPdf`, `TrashedNote` | Bảng trạng thái ở 4.1 |

LIB-05 (kéo mở 2 pane) và LIB-09 (tab xem trước) nằm ở tab Khung ứng dụng.

## Mở app và trang tổng quan

- Mở app: vào trang tổng quan của project gần nhất, focus sẵn ở **Đọc tiếp**. Enter dựng lại đúng pane, tab, trang, zoom và vị trí con trỏ lần trước.
- **[Đề xuất]** Đổi project khi đang dùng thì vào thẳng bố cục đã lưu, không qua trang tổng quan. Đóng tab cuối cùng thì về trang tổng quan.
- **[Đề xuất]** Đường vào khác: menu ở tên project, hoặc lệnh "Về trang tổng quan của project". Dòng "Đã đọc x/y trang" ở đầu sidebar và link "Xem tiến độ" mở tab Tiến độ (xem `system.md`).
- Ảnh nhỏ trong thẻ Đọc tiếp là bố cục thật thu nhỏ. Lưu một ảnh khi đóng app hoặc đổi project, không vẽ lại PDF lúc khởi động. Không có ảnh thì chỉ hiện phần chữ.
- Tiêu đề mục ("4.3 Kỳ vọng có điều kiện") lấy từ mục lục PDF. Không có mục lục thì thay bằng tên file.
- Dải trang đã đọc: đúng vị trí các trang đã đọc, có thể đứt quãng; vạch đứng là chỗ dừng gần nhất. Gộp các đoạn hẹp hơn 1 px. File chưa bắt đầu không có dải, chỉ ghi "Chưa bắt đầu, n trang".
- "Đánh dấu đã xong" chỉ hiện khi mọi trang đã đọc. App không tự kết luận.

## Tạo project và thêm PDF

- Thả PDF khi chưa có project: hỏi tên. Tên gợi ý là tên thư mục chứa file nếu mọi file cùng một thư mục, không thì để trống. Enter là xong.
- Thư mục ghi chú mặc định `Documents\Zbook\<tên>`. Nếu đã có file `.md` trong đó thì báo số lượng và dùng luôn, không ghi đè.
- Hàng file hiện ngay, trước khi kiểm tra xong. Chữ bên phải của hàng, ưu tiên từ trên xuống: thiếu file, ổ chưa cắm, đang OCR `x/y`, đang kiểm tra (vòng xoay), đang chờ, phần trăm đã đọc, trống.
- Đích thả từ hệ điều hành: sidebar thì chỉ thêm; pane thì thêm và mở; nhiều file thả vào pane thì mở file đầu tiên **[Đề xuất]**.
- File trùng: không thêm, chọn sáng hàng cũ và báo. File không phải PDF: bỏ qua và báo số lượng, "Xem" mở danh sách.

## Sidebar

- Thứ tự do người dùng xếp, mỗi nhóm riêng. File mới vào cuối nhóm.
- Kéo trong nhóm: vạch chèn 2 px nằm giữa hai hàng, các hàng trượt về chỗ mới trong 160 ms sau khi thả. Kéo ra khỏi sidebar thì vạch biến mất và chuyển sang vùng nhận của pane. Cùng một cử chỉ, đích quyết định kết quả. Esc hủy.
- Bàn phím **[Đề xuất]**: Alt+↑ và Alt+↓ đổi chỗ, F2 đổi tên, Del gỡ hoặc xóa, Alt+Enter mở bên cạnh.
- **[Đề xuất]** Khi hai nhóm không vừa chiều cao: nhóm PDF cuộn riêng, nhóm Ghi chú nằm dưới, cao tối đa 40% rồi cũng cuộn. Hai tiêu đề nhóm luôn thấy được. Danh sách trên 100 hàng cần vẽ ảo.
- "Đổi tên hiển thị" của PDF chỉ đổi trong Zbook, không đổi tên file gốc. Đổi tên ghi chú thì đổi tên file `.md`. App không tự sửa nội dung ghi chú khác, nên bản đầu không cập nhật liên kết giữa các ghi chú; việc đó đi cùng `[[note]]` ở P1.
- Ghi chú mới bằng nút `+` (tạo bằng `Ctrl+N` thì vào thẳng tiêu đề, xem `note.md`): hàng xuất hiện ở trạng thái sửa tên. Enter chốt tên và đưa con trỏ vào note; Esc giữ tên mặc định.

## Gỡ và xóa

- Gỡ PDF: làm ngay, báo 8 giây kèm **Hoàn tác**, không hỏi trước. Hoàn tác trả lại thứ tự, tab và pane.
- Xóa ghi chú: chuyển vào Thùng rác của hệ điều hành. Không được thì báo lỗi, tuyệt đối không xóa hẳn.
- Xóa dữ liệu của sách (LIB-10): hộp `ClearDialog`, mở từ menu của PDF ở sidebar, menu của file trong tab Tiến độ, hoặc bảng lệnh. Bốn phần chọn riêng: ghi chú (bỏ chọn được từng cái), highlight và đoạn còn vướng, tiến độ đọc, dữ liệu AI. Mỗi phần nói rõ đang có bao nhiêu. Không chọn sẵn gì, bàn phím ở nút "Hủy". Ghi chú còn nhắc sách khác thì giữ và kể tên. File PDF không bao giờ bị đụng tới.
- Gỡ project: có hỏi, vì cả project rời khỏi danh sách. Không đụng file nào trên đĩa.

## Thiếu file

- Kiểm tra khi mở project, khi mở file và khi có ổ đĩa được cắm hoặc rút. Không quét định kỳ.
- Phân biệt "Không tìm thấy file" (ổ có, file không) với "Ổ đĩa E: chưa được kết nối" (cả ổ không có). Trường hợp sau tự phục hồi, không cần bấm gì.
- "Tìm lại": so nội dung file. Trùng thì nối lại, không hỏi. Khác thì hiện hộp so sánh với ba lựa chọn. Sau khi nối một file, thử luôn các file thiếu khác trong cùng thư mục **[Đề xuất]**.
- Màn "Không tìm thấy file" ở tab Đọc PDF (`pdf/Missing`) và `FileMissing` ở đây là một: chỉ code một lần, đặt trong pane.
- Tìm kiếm vẫn ra kết quả từ file thiếu, vì chữ đã nằm trong kho của app.

## Mở nhanh (Ctrl P)

- Ô trống: xếp theo lần dùng gần nhất, file đang mở xuống dưới. File vừa rời đi được chọn sẵn, nên Ctrl P rồi Enter là nhảy qua lại giữa hai file.
- Khớp không phân biệt hoa thường và dấu, gồm đ. Thứ tự: khớp từ đầu tên, khớp giữa tên, khớp chữ đầu của các từ ("bt" ra "Bài tập", "Bài giảng tuần"). Bằng nhau thì theo gần nhất. Dùng dạng NFC trước khi bỏ dấu để tô đúng chữ khớp.
- Hàng cuối luôn là "Tìm … trong nội dung": mở Ctrl Shift F với từ đang gõ. Không có file khớp thì hàng này được chọn sẵn, kèm "Tạo ghi chú …".
- Enter mở ở pane đang focus. Ctrl Enter mở ở pane kia. Esc đóng và trả focus về đúng chỗ cũ.
- `>` ở đầu chuyển sang bảng lệnh. Không có animation khi kết quả đổi.
- Trong lúc bộ gõ đang ghép dấu, Enter thuộc về bộ gõ, không mở file.

## Chưa kiểm chứng

- Bản chạy thử là HTML: chứng minh hành vi, không chứng minh độ mượt trong Rust.
- Kéo file thật từ hệ điều hành chỉ được vẽ tĩnh. Cần thử nhận nhiều file cùng lúc trong framework đã chọn.
- Ngưỡng 8 giây của thông báo Hoàn tác và 40% của nhóm Ghi chú là phỏng đoán.
