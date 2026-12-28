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

## Trang chủ (Keishi, 25/12/2026; chưa có hình trên canvas)

- App luôn mở vào đây, không tự mở project nào. Không có sidebar, thanh trên chỉ còn nút Home, nút chuyển project và Cài đặt.
- **Chưa có project:** vùng thả PDF, "Tạo project", "Mở thư mục có sẵn", rồi ba bước cài thêm: Tesseract (lệnh đúng với máy, nút "Copy", "Kiểm tra lại"), model AI, giao diện. Bước xong thì có dấu tích. Không bước nào chặn việc tạo project.
- **Đã có project:** mỗi project là một thẻ. Trên là kệ với tối đa ba bìa sách, còn lại ghi "+n"; dưới là tên, thanh phần trăm đã đọc, số PDF và ghi chú, lần mở cuối, nút "…" với cùng việc như menu chuyển project. Xếp theo lần mở, gần nhất trước, focus sẵn ở thẻ đầu.
- Lọc: Tất cả, 7 ngày qua, 30 ngày qua, Lâu hơn (gồm cả project chưa mở). Tìm theo tên khớp gần đúng, không cần dấu.
- Bìa là trang đầu của PDF, giữ đúng màu gốc ở mọi theme. Chưa vẽ được (khóa, hỏng, mất file) thì là bìa trơn ghi tên sách.
- Còn thiếu Tesseract hoặc model thì có phần "Hoàn tất cài đặt" ở trên kệ; bấm ✕ là không hiện lại, vẫn làm được trong Cài đặt.
- Về trang chủ: nút Home, `Alt+Home`, hoặc "Xem cả n project" trong menu chuyển project. Bố cục project đang mở được lưu trước khi rời.
- Menu chuyển project: ba project mở gần nhất, tính cả project đang mở.
- Thả PDF vào trang chủ là tạo project mới. Gỡ project đang mở thì về trang chủ.

## Trang tổng quan của project

- **[Đề xuất]** Mở project thì vào thẳng bố cục đã lưu, không qua trang tổng quan. Project chưa mở file nào, hoặc đóng tab cuối cùng, thì về trang tổng quan.
- **[Đề xuất]** Đường vào khác: menu ở tên project, hoặc bảng lệnh. Dòng "Đã đọc x/y trang" ở đầu sidebar và link "Xem tiến độ" mở tab Tiến độ (xem `system.md`).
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

- Ba mục, từ trên xuống: **Thư mục** (cây, xem mục dưới), **PDF**, **Ghi chú**. Đã có thư mục thì hai mục sau đổi tên thành "PDF chưa xếp", "Ghi chú chưa xếp".
- Thứ tự do người dùng xếp, mỗi nhóm riêng. File mới vào cuối nhóm.
- Kéo trong nhóm: vạch chèn 2 px nằm giữa hai hàng, các hàng trượt về chỗ mới trong 160 ms sau khi thả. Kéo ra khỏi sidebar thì vạch biến mất và chuyển sang vùng nhận của pane. Cùng một cử chỉ, đích quyết định kết quả. Esc hủy.
- Bàn phím **[Đề xuất]**: Alt+↑ và Alt+↓ đổi chỗ, F2 đổi tên, Del gỡ hoặc xóa, Alt+Enter mở bên cạnh.
- **[Đề xuất]** Khi hai nhóm không vừa chiều cao: nhóm PDF cuộn riêng, nhóm Ghi chú nằm dưới, cao tối đa 40% rồi cũng cuộn. Hai tiêu đề nhóm luôn thấy được. Danh sách trên 100 hàng cần vẽ ảo.
- "Đổi tên hiển thị" của PDF chỉ đổi trong Zbook, không đổi tên file gốc. Đổi tên ghi chú thì đổi tên file `.md`. App không tự sửa nội dung ghi chú khác, nên bản đầu không cập nhật liên kết giữa các ghi chú; việc đó đi cùng `[[note]]` ở P1.
- Ghi chú mới bằng nút `+` (tạo bằng `Ctrl+N` thì vào thẳng tiêu đề, xem `note.md`): hàng xuất hiện ở trạng thái sửa tên. Enter chốt tên và đưa con trỏ vào note; Esc giữ tên mặc định.

## Thư mục

- Một cây chung cho PDF và ghi chú, tối đa 8 cấp. Trong một thư mục, thứ tự luôn là thư mục con, PDF, ghi chú; mỗi loại do người dùng xếp.
- **Tạo:** nút thư mục ở đầu mục, "Thư mục con mới" trong menu, "Gom vào thư mục mới" khi đang chọn vài hàng, hoặc thả file lên tiêu đề "Thư mục". Hàng mới ở trạng thái sửa tên.
- **Kéo:** thả vào thư mục thì cả khối của nó sáng lên kèm chữ "Chuyển vào …"; thả giữa hai hàng cùng loại thì có vạch chèn, thụt đúng cấp. Với hàng thư mục, một phần tư trên và dưới là "cạnh", phần giữa là "vào trong". Dừng 600 ms trên thư mục đang đóng thì nó mở. Gần mép danh sách thì tự cuộn. Kéo cả nhóm đang chọn được.
- **Không kéo:** "Chuyển tới…" (`Ctrl+Shift+M`) mở ô gõ tên thư mục, tên chưa có thì tạo luôn.
- Mọi lần dời đều có "Hoàn tác" trong thông báo và `Ctrl+Z` ở sidebar, lùi được 20 bước, về đúng chỗ và đúng thứ tự cũ.
- **Gỡ thư mục** (Del): làm ngay, không hỏi. Thứ bên trong lên một cấp, thư mục rỗng trên đĩa bị xóa, file lạ thì giữ nguyên.
- Thêm PDF hoặc ghi chú bằng cách thả vào một thư mục, hoặc từ menu của nó, thì vào thẳng thư mục đó. `Ctrl+N` tạo ghi chú trong thư mục của file đang mở.

## Gỡ và xóa

- Gỡ PDF: làm ngay, báo 8 giây kèm **Hoàn tác**, không hỏi trước. Hoàn tác trả lại thứ tự, tab và pane.
- Xóa ghi chú: chuyển vào Thùng rác của hệ điều hành. Không được thì báo lỗi, tuyệt đối không xóa hẳn.
- Xóa dữ liệu của sách (LIB-15): hộp `ClearDialog`, mở từ menu của PDF ở sidebar, menu của file trong tab Tiến độ, hoặc bảng lệnh. Bốn phần chọn riêng: ghi chú (bỏ chọn được từng cái), highlight và đoạn còn vướng, tiến độ đọc, dữ liệu AI. Mỗi phần nói rõ đang có bao nhiêu. Không chọn sẵn gì, bàn phím ở nút "Hủy". Ghi chú còn nhắc sách khác thì giữ và kể tên. File PDF không bao giờ bị đụng tới.
- Gỡ project: có hỏi, vì cả project rời khỏi danh sách. Không đụng file nào trên đĩa.

## Thiếu file

- Kiểm tra khi mở project, khi mở file và khi có ổ đĩa được cắm hoặc rút. Không quét định kỳ.
- Phân biệt "Không tìm thấy file" (ổ có, file không) với "Ổ đĩa E: chưa được kết nối" (cả ổ không có). Trường hợp sau tự phục hồi, không cần bấm gì.
- "Tìm lại": so nội dung file. Trùng thì nối lại, không hỏi. Khác thì hiện hộp so sánh với ba lựa chọn. Sau khi nối một file, thử luôn các file thiếu khác trong cùng thư mục **[Đề xuất]**.
- Màn "Không tìm thấy file" ở tab Đọc PDF (`pdf/Missing`) và `FileMissing` ở đây là một: chỉ code một lần, đặt trong pane.
- Tìm kiếm vẫn ra kết quả từ file thiếu, vì chữ đã nằm trong kho của app.

## Mở nhanh (Ctrl P)

- Ô trống: xếp theo lần dùng gần nhất, file đang mở xuống dưới. File vừa rời đi được chọn sẵn, nên Ctrl P rồi Enter là nhảy qua lại giữa hai file.
- File nằm trong thư mục thì tên thư mục hiện nhạt bên cạnh.
- Khớp không phân biệt hoa thường và dấu, gồm đ. Thứ tự: khớp từ đầu tên, khớp giữa tên, khớp chữ đầu của các từ ("bt" ra "Bài tập", "Bài giảng tuần"). Bằng nhau thì theo gần nhất. Dùng dạng NFC trước khi bỏ dấu để tô đúng chữ khớp.
- Hàng cuối luôn là "Tìm … trong nội dung": mở Ctrl Shift F với từ đang gõ. Không có file khớp thì hàng này được chọn sẵn, kèm "Tạo ghi chú …".
- Enter mở ở pane đang focus. Ctrl Enter mở ở pane kia. Esc đóng và trả focus về đúng chỗ cũ.
- `>` ở đầu chuyển sang bảng lệnh. Không có animation khi kết quả đổi.
- Trong lúc bộ gõ đang ghép dấu, Enter thuộc về bộ gõ, không mở file.

## Chưa kiểm chứng

- Bản chạy thử là HTML: chứng minh hành vi, không chứng minh độ mượt trong Rust.
- Kéo file thật từ hệ điều hành chỉ được vẽ tĩnh. Cần thử nhận nhiều file cùng lúc trong framework đã chọn.
- Ngưỡng 8 giây của thông báo Hoàn tác và 40% của nhóm Ghi chú là phỏng đoán.
