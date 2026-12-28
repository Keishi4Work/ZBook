# 06. Thiết kế giao diện Zbook

Cập nhật 24/12/2026. Dành cho phiên code và người sửa canvas. **Phiên code đọc mục 1, 4, 5, 6**; mục 2 và 3 chỉ cần khi sửa canvas.

- **Canvas:** https://claude.ai/artifact/Trm7phTAwf8Py5WHi2Bum8 (slug `d9803d04-12e3-47bd-8cba-95fc8195370f`)
- **Bộ kit và mã sinh:** `design/`
- **Token cho code:** `design/tokens.json` (sinh từ CSS, không sửa tay)
- Hành vi theo `05-product-spec.md`. Kích thước, màu, chuyển động theo `02-ux-research.md`, trừ các chỗ ở mục 4.

## 1. Tab và chủ sở hữu

| Page id | Tên tab | Thư mục file trên canvas | Trạng thái |
|---|---|---|---|
| `ds` | Design system | `Main.dc.html`, `kit/`, `shared/zbook.css` | Xong |
| `frame` | Khung ứng dụng | `frame/` | Xong |
| `library` | Project | `library/` | Xong. LIB. Ghi chú: `docs/ui/library.md` |
| `pdf` | Đọc PDF | `pdf/` | Xong. PDF. Ghi chú: `docs/ui/pdf.md` |
| `search` | Tìm kiếm | `search/` | Xong. SEA, PDF-05. Ghi chú: `docs/ui/search.md` |
| `note` | Ghi chú | `note/` | Xong. NOTE. Ghi chú: `docs/ui/note.md` |
| `ai` | AI học tập | `ai/` | Xong, theo spec v0.4. Ghi chú: `docs/ui/ai.md` |
| `system` | Tiến độ, việc nền, cài đặt | `system/` | Xong. PRO, APP. Ghi chú: `docs/ui/system.md` |

Bản chạy thử (bấm Play trên canvas): `frame/Prototype`, `library/Prototype`, `pdf/Prototype`, `search/Prototype`, `note/Prototype`, `ai/Prototype`, `kit/Motion`.

Mỗi thread chỉ ghi vào thư mục mang tên page id của mình. Không dùng thư mục `ds/`: canvas dành riêng tên đó và sẽ giấu file bên trong.

> Mục 2 và 3 dành cho việc vẽ trên canvas. Phiên code bỏ qua, dùng hình ở `design/screens/`.

## 2. Cách vẽ một tab

Làm theo mẫu `design/src/frame.py`. Tạo `design/src/<page>.py`:

```python
import sys, os; sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from zb import *

side = sidebar(selected='Giáo trình Xác suất', opened=('Giáo trình Xác suất',))
trai = pane(tab('Giáo trình Xác suất', active=True), well(paper_expectation()), pdf_status(), focused=True)
write('pdf/Reading', 'Đang đọc', 1440, 900, app(side, [trai]))              # theme='dark' cho bản tối
layout('pdf', [('Đọc PDF', ['pdf/Reading'])])                               # mỗi hàng: tiêu đề, danh sách artboard
```

Rồi: `python3 design/src/<page>.py`, `node design/shot.cjs pdf/Reading`, xem `/tmp/shots/pdf__Reading.png`. `shot.cjs` cũng in ra chữ bị tràn. Nó chỉ dùng cho artboard tĩnh.

**Hàm có sẵn trong `zb.py`**

| Nhóm | Hàm |
|---|---|
| Khung | `app(side, [pane, pane], overlay)`, `titlebar`, `sidebar`, `pane`, `tab`, `divider`, `pdf_status`, `read_btn`, `ask_btn`, `note_status`, `pane_msg` |
| Điều khiển | `btn`, `ibtn`, `field`, `seg`, `check`, `switch`, `kbd`, `chip`, `tag`, `progress`, `ring`, `icon` |
| Lớp nổi | `selbar`, `selbar(compact=True)`, `hlbar`, `toast`, `banner`, class `z-menu`, `z-dialog`, `z-tip` |
| AI | `ai_card(title, body, acts, ic, right)`, `verdict('match' / 'off' / 'none' / 'miss' / 'unsure')`, `bracket` |
| Kéo thả | `ghost`, `pointer`, `drop`, class `z-dropzone` |
| Nội dung mẫu | `paper_expectation(paper, marks, zoom)`, `paper_exercise`, `scan_page`, `ocr_low`, `page_tag`, `quote_mark`, `note_expectation`, `well`; dữ liệu `PDFS`, `NOTES`, `READ`, `TOTAL` |

**Quy tắc**
- Dùng đúng nội dung mẫu chung: project "Xác suất", 6 PDF, 4 ghi chú, cùng số trang. Người xem phải thấy một app, không phải sáu app.
- Không sửa `zb.py`, `zbook.css`, `icons/` khi chỉ làm một tab, vì mọi tab dùng chung. Cần thêm gì thì viết hàm cục bộ trong file của mình, chỉ dùng biến token (`var(--accent)`), không gõ mã màu. Thiếu component dùng chung thì nhắn thread Design system.
- Kích thước lấy từ `02` mục 5. Tab, sidebar, thanh trạng thái không vẽ lại.
- Màn hình chính của mỗi tab có bản sáng và tối. Trạng thái phụ chỉ cần bản sáng.
- Artboard có nút bấm được: truyền `script=` vào `write()`. Mẫu ngắn: `kit/Motion` trong `src/ds.py`. Mẫu đầy đủ: `src/prototype.py`.
- Chữ trên giao diện là lời app nói với người dùng. Không đặt ghi chú thiết kế vào artboard, tên artboard là đủ.

## 3. Đưa lên canvas mà không ghi đè nhau

Mọi thread của Keishi đều sửa được canvas này. Máy chủ từ chối (409) mọi lần gửi dựa trên phiên bản cũ, nên không thể vô tình ghi đè. Vì vậy cứ đọc ngay trước khi gửi:

1. `read_file` với `slug` và `paths: ["project/canvas.json"]`. Ghi lại `version` và đường dẫn file đã lưu.
2. `python3 design/merge.py <page> <file vừa đọc> /tmp/<page>-canvas.json`. Script chỉ thay phần của page mình và giữ vị trí khung Keishi đã kéo.
3. `publish_files`: `base_version` = `version` ở bước 1, `mode: "patch"`, gồm `project/canvas.json` từ file `/tmp` và các file `project/<page>/….dc.html` của mình.
4. Bị 409: làm lại từ bước 1. Nếu danh sách `changed` có file của chính mình kèm `wouldOverwrite`, nghĩa là Keishi vừa sửa tay: đọc bản đó và giữ sửa đổi của Keishi.

- Chỉ sửa artboard đã có thì bỏ `canvas.json` ra khỏi lần gửi, khả năng đụng nhau thấp hơn.
- Không gửi `design/canvas/project/canvas.json`: đó là bản chép lúc 15:41 UTC 24/12, có thể đã cũ. Không dùng `mode: "replace"`, vì nó xóa file của các tab khác.
- Link tới một artboard: `<link canvas>#artboard-frame-TwoPane`. Link tới tab: `<link canvas>#page-search`.

## 4. Chỗ thiết kế khác với `02`, và lý do

| Chỗ | `02` | Đã vẽ | Lý do |
|---|---|---|---|
| Thẻ AI | Gạch trái 2 px màu nhấn | Thẻ nổi thường, icon và nhãn; `bracket()` đánh dấu đoạn nguồn ở lề trang | Dấu nằm ở đoạn đang nói tới thì có ích hơn nằm trên thẻ |
| "Còn thiếu" | Màu cảnh báo | Màu nhấn, icon vòng đứt | Thiếu ý không phải lỗi |
| "Chưa khớp" | Chưa nêu | Màu cảnh báo, icon mắt | Đỏ chỉ dành cho lỗi và xóa |
| "Khớp" | Xanh lá | Xanh lá, icon dấu bằng | Tránh dấu tích "đúng" theo `01` P5 |
| Thanh bôi đen | 4 màu, Trích, Copy, Hỏi AI | 6 nút theo PDF-07; pane dưới 480 chỉ còn icon | Theo spec |
| Tiến độ | | Một mức "đã đọc" trên thanh | AI không phán "đã hiểu". Đoạn đã diễn đạt và còn vướng hiện bằng chữ và số |

## 5. Quy tắc chung sau khi rà cả canvas

Spec v0.4 là gốc cho hành vi. Khi hình ở hai tab khác nhau một chi tiết nhỏ, theo mục này.

**Thanh dưới của pane PDF.** Trái: Mục lục, Đã đọc (hoặc Chưa đọc, Bỏ qua, theo trang đang xem), Hỏi, rồi trạng thái nhận dạng chữ nếu có. Giữa: số trang. Phải: nút bàn tay (bật thì kéo chuột là kéo trang, tắt thì chọn chữ) rồi zoom. Pane dưới 480 thì các nút trái chỉ còn icon có tooltip. Bản chạy thử chỉ vẽ nút bấm được, nên thanh dưới ở đó có thể ít nút hơn.

**Ba thao tác AI.** Hỏi (`messages-square`), Kiểm tra ý hiểu (`message-square-check`), Giải nghĩa (`book-a`). Trên canvas không còn tên "Gỡ khó" và "Hỏi nhanh". Nhãn: Khớp, Chưa khớp, Không có trong đoạn này, Chưa chắc, và mục Còn thiếu. Màu và icon: `VERDICT` trong `zb.py`. `kit/AiCards` lấy thẳng từ các hàm trong `ai.py`, nên sửa thẻ ở `ai.py` rồi chạy lại `ds.py`. Không có chấm đếm lượt trên thẻ.

**Vị trí thẻ AI cạnh PDF.** Lề phải của trang, nếu đủ chỗ. Không đủ thì ngay dưới đoạn nguồn. Vẫn tràn thì dính đáy pane. Trang hai cột (`ai/TwoCol`): neo theo cột chứa đoạn chọn, nằm dưới đoạn, rộng bằng cột; cột hẹp hơn 280 trên màn hình thì thẻ giữ 280 và không vượt mép pane. Câu tự gõ (`Ctrl+J` hoặc nút Hỏi) luôn mở từ nút Hỏi ở góc dưới trái; đang chọn đoạn nào thì thẻ kèm đoạn đó (`ai/Q0`). `pdf/Prototype` có cả ba vị trí đầu; đã bấm thử lề phải và dưới đoạn. Trang hai cột chưa thử với PDF thật.

**Lề trang.** Dấu trích ở dòng đầu của đoạn, chấm AI đã thu gọn ở dòng thứ hai. Cả hai giữ 24×24 dù trang phóng to hay nhỏ.

**Màn báo giữa pane** (mất file, ổ chưa cắm, hỏng, mật khẩu): một khuôn duy nhất, `pane_msg`. `pdf/Missing` và `library/FileMissing` là cùng một màn.

**Trang quét.** Nhãn "OCR mờ" và "Chưa nhận dạng được" ở góc phải trên của trang (`ocr_low`, `page_tag`), không dùng banner.

**Đỏ** chỉ dành cho lỗi và xóa file thật. Gỡ khỏi project không đỏ vì không mất gì.

### Bảng phím duy nhất

Trên macOS thay Ctrl bằng Cmd, trừ `Ctrl+Tab`. Cột cuối: phím chỉ có hiệu lực khi focus ở đó.

| Phím | Việc | Phạm vi |
|---|---|---|
| `Ctrl+P` | Mở nhanh, gõ `>` ra bảng lệnh | Mọi nơi |
| `Ctrl+Shift+F` / `Ctrl+F` | Tìm trong project / trong tài liệu | Mọi nơi |
| `Ctrl+\`, `Ctrl+1`, `Ctrl+2` | Mở hoặc đóng pane thứ hai, chuyển focus pane | Mọi nơi |
| `Ctrl+Tab`, `Ctrl+W` | Tab dùng gần nhất, đóng tab | Pane |
| `Alt+←`, `Alt+→` | Lùi, tiến sau khi nhảy | Pane |
| `Alt+Home` | Về trang chủ | Mọi nơi |
| `Ctrl+Shift+B` | Ẩn hoặc hiện sidebar | Mọi nơi |
| `Ctrl+N` | Ghi chú mới | Mọi nơi |
| `Ctrl+J` | Hỏi, kèm đoạn chọn nếu có | Mọi nơi |
| `Ctrl+Shift+E` | Trích đoạn chọn vào ghi chú | PDF |
| `Ctrl+0` | Vừa bề rộng | PDF |
| `Ctrl+Shift+O` | Mở hoặc đóng mục lục của PDF đang xem | Mọi nơi |
| `Ctrl+Shift+L` | Nghe sách, rồi tạm dừng hoặc đọc tiếp | PDF |
| `Ctrl+G` | Tới trang số… | Mọi nơi |
| `Ctrl+Enter` | Kiểm tra ý hiểu của đoạn này | Ghi chú |
| `Ctrl+Enter` | Mở ở pane kia | Mở nhanh, kết quả tìm |
| `Ctrl+B`, `I`, `E`, `K`, `M` | Đậm, nghiêng, code, liên kết, công thức | Ghi chú |
| `F2`, `Del`, `Alt+↑`, `Alt+↓`, `Alt+Enter` | Đổi tên, gỡ hoặc xóa, đổi chỗ, mở bên cạnh | Sidebar |
| `Ctrl+Shift+M` | Chuyển file hoặc thư mục đang chọn tới thư mục khác | Mọi nơi |
| `←`, `→` | Đóng, mở thư mục; từ file thì về thư mục chứa nó | Sidebar |
| `Ctrl+Z` | Hoàn tác lần sắp xếp, gỡ gần nhất | Sidebar |
| `Ctrl` hoặc `Shift` + bấm | Chọn nhiều hàng | Sidebar |
| `Enter`, `Shift+Enter` | Chỗ khớp sau, trước | Thanh tìm trong file |
| `Esc` | Đóng lớp trên cùng, hủy kéo | Mọi nơi |

Khi bộ gõ đang ghép dấu, `Enter`, `Esc` và mũi tên thuộc về bộ gõ. Không gán `Ctrl+Space` (phím bật bộ gõ của fcitx5) và `Ctrl+Shift+U` (nhập mã Unicode trên Linux).

### Lựa chọn của bản vẽ mà spec chưa nêu

Keishi chưa duyệt các mục này. Cứ làm theo, và giữ cho dễ đổi. Chi tiết và các lựa chọn nhỏ hơn: tìm nhãn **[Đề xuất]**, **[TK]**, **[UI]** trong từng file ở `docs/ui/`.

| Lựa chọn | Ghi chú |
|---|---|
| Tiến độ mở thành tab trong pane, không phải màn riêng | `ui/system.md` mục 1 |
| Mở app vào trang chủ (Keishi, 25/12), focus ở project mở gần nhất | `ui/library.md` |
| Gỡ PDF làm ngay, có Hoàn tác 8 giây; gỡ project thì hỏi | `ui/library.md` |
| OCR báo ở thanh dưới và góc trang, không banner | `ui/pdf.md` mục 5 |
| Trích không tự tạo highlight | `ui/note.md` |
| Sửa công thức và liên kết ở ô nổi, chữ không nhảy | `ui/note.md`; chưa thử trên `zorite-editor` |
| Nút Đã đọc và Hỏi ở thanh dưới pane PDF | Mục này |
| Sau lượt 2 của Hỏi, thẻ dừng ở "Khớp" hoặc "Chưa khớp" thay vì hỏi tiếp | `ui/ai.md` mục 3 |
| Tìm nhiều từ mà có đúng cụm thì hiện chỗ khớp cụm trước | `ui/search.md` mục 3 |

## 6. Ghi chú cho người code

- **Cấu trúc:** thanh tiêu đề 36, sidebar 256, tối đa 2 pane, mỗi pane tự có dải tab 34 và thanh dưới 26. Không có thanh trạng thái chung.
- **Focus:** gạch 2 px trên tab đang mở, màu nhấn ở pane đang focus, xám ở pane kia. Không làm mờ nội dung.
- **Kéo thả:** `src/prototype.py` là đặc tả chạy được. Ngưỡng 4 px; mép 25% khi có 1 pane; khi có 2 pane thì cả pane là một vùng nhận. Kéo tab cuối khỏi pane thì pane đóng. Esc hủy.
- **Mở file:** cùng PDF mở được ở cả hai pane; cùng ghi chú thì chuyển tới chỗ đang mở.
- **Mở pane:** nội dung của pane mới giữ nguyên bề rộng đích trong 200 ms, chỉ phần nhìn thấy rộng ra. Chữ không xuống dòng lại giữa chừng.
- **Thanh chia:** mỗi pane không dưới 360. Không đủ 720 cho hai pane thì ẩn sidebar trước.
- **Theme và màu trang PDF độc lập:** Gốc, Dịu, Tối. Khi app ở theme tối, nên đề nghị trang Tối ở lần đầu.
- **Tương phản:** đã tính lại bằng `src/ds.py`. Mọi màu chữ, nhấn, loại file, trạng thái đạt ít nhất 4,5:1 trên cả 4 nền. Trên `bg-selected` chỉ dùng `text-primary` và `text-secondary`.
- **Icon:** bộ riêng của Zbook, xem mục 7.

**Chưa kiểm chứng:** bản chạy thử là HTML, không chứng minh được framework Rust nào sẽ đạt cùng độ mượt. Hình vẽ nút cửa sổ kiểu Windows. Trên GNOME, app tự vẽ thanh tiêu đề, còn nút nào hiện và nằm bên nào thì theo thiết lập của desktop (`07` mục 10.2b): mặc định chỉ có nút đóng.

## 7. Bộ icon và bốn theme (25/12/2026)

Keishi muốn asset riêng thay icon có sẵn, và bốn theme: sáng, tối, đơn sắc, gỗ (nghiêng tối). Bộ icon Keishi đã duyệt (25/12/2026 09:20Z); đơn sắc phải có cả bản sáng và bản tối, gỗ phải có chất gỗ chứ không phẳng. Hình: `/mnt/project-files/design/theme-icon/`.

**Icon.** Nguồn là `design/icons.py`. Sửa hoặc thêm hình ở đó, chạy `python3 design/icons.py`, rồi `cargo run -p xtask -- gen-theme`. Đừng sửa thẳng file SVG: lần sinh sau sẽ ghi đè, và xóa file không có trong `icons.py`.

- Lưới 24, vùng vẽ 3,5 đến 20,5, nét đầu tròn, khung bo 3. App giữ nét dày 1,5 px ở mọi cỡ.
- Tờ giấy có một góc vát 45 độ, không vẽ nếp gấp. Sách, sổ và khung có gáy là một vạch dọc bên trái.
- Đồ vật và trạng thái có một mảng tô nhạt 13% cùng màu. Kính lúp, mũi tên, chữ và nút cửa sổ chỉ có nét.
- Dùng các hình chung (`PAGE`, `PAGE_CUT`, `BOOK`, `FOLDER`, `RING`, `BUBBLE`, `FRAME`) trước khi vẽ mới. Xem thử ở 14 và 16 px, không chỉ ở cỡ lớn.
- Tên file là tên ý nghĩa mà code gọi. Vẽ lại thì giữ tên.

**Theme.** Màu ở `design/zbook.css`; `python3 design/tokens.py` đo tương phản và ghi `tokens.json`, rồi chạy `xtask -- gen-theme`. Test `every_theme_is_readable` giữ chữ và icon ở 4,5:1 trên mọi nền.

| Theme | Ý | Trang PDF khi chưa chọn |
|---|---|---|
| Sáng | Giấy trắng ấm, nhấn chàm | Gốc |
| Tối | Than trung tính, nhấn chàm nhạt | Tối |
| Đơn sắc sáng, Đơn sắc tối | Mực trên giấy, và bản đảo. Khung không có màu; chỉ highlight, chỗ khớp và lỗi có màu. PDF và ghi chú phân biệt bằng hình icon | Gốc; bản tối thì Tối |
| Gỗ | Óc chó sẫm, chữ kem, nhấn mật ong. Khung, bàn đọc, kệ sách có chất gỗ | Dịu |

- Ảnh gỗ sinh bằng `design/wood.py` ra `assets/wood/`; script dừng nếu chữ hay icon dưới 4,5:1 trên chỗ sáng nhất của tấm nào. Đổi màu gỗ thì chạy lại.
- Dùng gỗ qua `ui::wood`, theme khác thì hàm không vẽ gì nên view cứ gọi, không cần hỏi theme. `Panel` ván đứng (sidebar, mục của Cài đặt), `Beam` thanh tiêu đề, `Strip` dải tab, thanh dưới và mép kệ, `Board` thẻ project, `Desk` mặt bàn sau trang PDF, trang chủ và lưng kệ, `Leaf` chỗ viết và tab Tiến độ, chỉ thoáng thấy vân.
- Chiều sâu: `wood::resting` bóng của vật đặt trên gỗ, `wood::standing` bóng của sách đứng, `wood::carved` ô khoét lõm, `wood::rounded_face` mặt nút hơi cong. Hộp thoại, menu và thẻ AI giữ phẳng.
- View không hỏi "đang là theme nào". Cần rẽ nhánh thì dùng `theme.dark`, hoặc `theme.shown` khi buộc phải biết đúng bản; Gỗ cũng là nền tối.
