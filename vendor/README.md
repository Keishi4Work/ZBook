# vendor

Chép từ crates.io ngày 24/12/2026 và coi như code của mình (`docs/07-architecture.md` R2).

| Crate | Bản gốc | Giấy phép |
|---|---|---|
| `zorite-editor` | 0.11.17 | MIT |
| `zorite-markdown` | 0.10.3 | MIT |
| `gpui-bidi` | 0.1.3 | MIT |
| `gpui_platform_linux` | 0.3.0 | Apache-2.0 |

Khác bản gốc:
- Ba crate của packetThrower: `gpui-pre` đổi thành `gpui` 0.3.0; các crate anh em trỏ bằng `path`.
- `zorite-editor`: bỏ `examples/`, `gpui_platform`, `os-spellcheck`; mỗi lần ghép dấu là một bước Undo; thêm test `zbook_vietnamese_input`.
- `zorite-editor`, cho `NoteView`:
  - Nạp chữ thì giữ nguyên từng byte. Bản gốc tự xếp lại dấu `$$` khi mở; ở đây chỉ còn làm vậy khi dán, và chỉ khi công thức mở bằng ô sửa riêng của bản gốc (`set_math_as_text` tắt nó).
  - `SyntaxStyle::pages`: tắt `[[trang]]`, `#thẻ`, `((id))`, ` ^id`, `![[…]]` và bảng `khóa:: giá trị`. `SyntaxStyle::color_menu`: tắt các hàng màu trong menu, vì chúng ghi HTML vào file.
  - Dấu `#` của tiêu đề vẽ ở lề, chỉ ở dòng có con trỏ; `Home` dừng sau dấu.
  - Viền bảng dùng màu `rule`, nhạt hơn chữ.
  - `set_type_scale`: giãn dòng và cỡ tiêu đề, một lần cho cả app.
  - Hàm mới: `generation`, `is_composing`, `finish_composing`, `selection`, `painted_bounds`, `move_caret_near`. `unmark_text` báo cho nơi đang nghe.
  - Nhãn liên kết có `\[` và `\]`: vẫn là liên kết bấm được, và không hiện dấu `\`. Phần nhận ra liên kết sửa ở `zorite-markdown`.
  - `Esc` khi không có menu nào mở thì chuyển tiếp cho app.
  - Ghi chú dài: cùng một khung hình không xếp chữ hai lần ở cùng bề rộng, dòng ngoài vùng nhìn không gọi lại bộ xếp chữ và không dò liên kết.
  - Nhảy xa trong ghi chú dài: vẽ thêm một khung hình để chỗ mới không trống; dòng có con trỏ luôn được xếp chữ để nơi dùng biết con trỏ ở đâu.
  - `set_gap` và `gap_top`: chừa một khoảng trống dưới một dòng để nơi dùng vẽ khối của mình vào đó (Kiểm tra ý hiểu). Khoảng trống không phải chữ; dòng bị gập thì nó mất theo, và nó nằm dưới lề của bảng. Thêm `set_selection`, `diagnostics`.
  - Vạch của khối trích chạy hết các dòng đã xuống, không chỉ dòng đầu.
  - Công thức, `set_math_as_text`: LaTeX là chữ thường của ghi chú, con trỏ đi vào thì hiện mã tại chỗ và bấm vào hình thì con trỏ ở cuối mã. Không phát `EditMath`, `MathMenu`. Khối `$$` đang mở hiện như khối code.
  - Công thức, `set_block_math_provider`: nơi dùng nhận cả "trong dòng hay thành khối", trả về `MathImage` có phần dưới chân chữ, để hình nằm đúng chân chữ và đúng điểm ảnh. Bỏ `block_math_em`. `drawn_math` cho biết chỗ của từng hình.
  - Công thức trong dòng xuống dòng như một từ (khoảng trống giữ chỗ là U+00A0), co lại khi rộng hơn cột chữ (dưới 40% thì hiện mã), ẩn theo tiêu đề đang gập.
  - Bấm vào hình thì chờ thả chuột mới hiện mã, vì mã đẩy các dòng khác đi; rê quá 4 px thì chọn trọn công thức. Chọn hay xóa cả từ bằng phím cũng lấy trọn, trừ khi mã đang hiện.
  - Bên trong `$…$` và `$$` không đọc markdown: `\,`, `*`, `_` hiện đủ, `Enter` không tạo thêm dấu đầu dòng, xóa không gỡ dấu markdown, `Tab` không thụt cả dòng. `$` trong code và trong địa chỉ của liên kết là chữ thường.
  - `math_fences`: `$$` chưa có dấu đóng thì chưa là khối, và không làm lệch cách ghép các khối khác.
  - `Backspace` và `Delete` (cả với `Ctrl`) không nối dòng chữ vào dấu `$$`, chỉ đưa con trỏ qua. Mũi tên trái phải và lên xuống đi vào mã, không nhảy qua.
  - `SyntaxStyle::chips`: nơi dùng cho biết địa chỉ nào vẽ thành chip và màu của nó. Dấu ngoặc đang ẩn thành khoảng trống hai đầu chip; dòng chỉ có chip dùng cỡ chữ nhỏ hơn. Con trỏ vào thì hiện mã như liên kết thường.
  - `AlertKind::Ai` (`> [!ai] tiêu đề`, nhận ở `zorite-markdown`) và `SyntaxStyle::aside`: vẽ khối đó thành thẻ có nền, icon và cỡ chữ riêng. Mọi hàm biết `CodeBg` là khối code thì phân biệt bằng `CodeBg::aside`.
    Khối này không gập được bằng `[!ai]-`, vì thẻ không có mũi tên để mở lại.
  - `star_pairs`: ghép dấu `*` và `**` theo CommonMark thay cho cách tìm dấu đóng gần nhất, nên `*a **b***` và `***a** b*` lồng nhau đúng, còn `2 * 3 * 4` và `****` hiện đủ dấu sao. Rộng hơn CommonMark ở `**“a”**b`. `~~` sát dấu cách cũng là chữ. Dấu cách vừa gõ ở cuối cụm đậm thì không làm cụm đó hết đậm. Địa chỉ web không ăn dấu sao ở sau nó (`url_end`).
  - `line_marks`: cho nơi dùng biết trên một dòng đâu là dấu markdown, đúng như trình soạn đọc.
  - Chép hay cắt một phần của khối `[!ai]` qua nhiều dòng thì chữ vẫn mang `> [!ai]`; cắt trọn một khối như vậy từ đầu tiêu đề thì cả dấu đang ẩn đi theo.
  - `set_block_paste` và `EditorEvent::PasteBlock`: chữ dán là một khối thì không chèn vào con trỏ mà giao cho nơi dùng.
- `gpui_platform_linux`: giữ chữ chốt khi cửa sổ mất focus lúc đang ghép dấu. Dùng qua `[patch.crates-io]`.

Hai bản vá dạng file và phép thử nằm ở `prototypes/linux-ime-gpui/`. Mỗi lần sửa mã ở đây thì ghi thêm một dòng vào danh sách trên. Giữ nguyên file giấy phép.
