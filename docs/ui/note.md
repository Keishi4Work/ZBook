# Tab Ghi chú: ghi chú cho người code

Cập nhật 24/12/2026. Phạm vi NOTE-01 đến 07, 11, 12 của `05-product-spec.md`. Hành vi theo spec, kích thước và màu theo `06-ui-design.md`.

- Canvas: https://claude.ai/artifact/Trm7phTAwf8Py5WHi2Bum8#page-note
- Bản chạy thử (đặc tả kéo, chèn, đi lại): `note/Prototype`, mã ở `design/src/note_proto.py`
- Mã sinh các hình: `design/src/note.py`

Mục đánh dấu **[đề xuất]** là quyết định của bản vẽ, spec chưa nêu.

## Màn hình

| Artboard | Mã | Nội dung |
|---|---|---|
| `Beside`, `BesideDark`, `Narrow` | NOTE-01, 04, 06 | PDF cạnh ghi chú, cửa sổ 1440 và 1100 |
| `Write` | NOTE-02, 07 | Chỉ có ghi chú, cột chữ tối đa 680 |
| `Syntax` | NOTE-01, 11 | Lúc nào ký hiệu markdown hiện |
| `Slash`, `Format` | NOTE-02, 12 | Menu `/`, thanh định dạng khi bôi đen |
| `Formula`, `FormulaError` | NOTE-07 | Sửa công thức khối, gõ dở |
| `Quote1` đến `Quote3`, `QuoteNoNote` | NOTE-04 | Trích bằng nút hoặc kéo; khi chưa mở ghi chú |
| `Jump`, `Backlink` | NOTE-05, 06 | Ghi chú về PDF, PDF về ghi chú |
| `FromAI` | mục 4.4 | Khối "Từ AI" (tab AI cũng có bản này) |
| `FromOcr`, `PageOcr` | PDF-06 | Trích từ trang OCR mờ, trang chưa OCR xong |
| `New`, `Reload`, `SaveFail`, `SourceLost`, `Conflict` | mục 4.4, Trạng thái | Mới, tự nạp, lỗi ghi, mất nguồn, hai bên cùng sửa |

## Hiện ký hiệu mà chữ không nhảy

1. `#`, `##`, `###` vẽ ở lề trái, ngoài cột chữ. Chữ tiêu đề không dịch.
2. Đậm, nghiêng, gạch ngang, code: ký hiệu hiện trong dòng, chỉ ở cụm có con trỏ. **Luôn tính chỗ xuống dòng như khi ký hiệu đang ẩn**; dòng có ký hiệu được phép tràn vào lề phải 32 px. Nhờ vậy di con trỏ không làm chữ xuống dòng lại. **[đề xuất]**
3. Liên kết và công thức: chữ giữ nguyên, mã nguồn sửa ở ô nổi ngay dưới. Hiện mã LaTeX tại chỗ thì dài hơn hẳn hình vẽ và sẽ làm nhảy dòng. **[đề xuất]**
4. Ô nổi đè lên nội dung bên dưới, không đẩy xuống. Esc hoặc đưa con trỏ ra ngoài thì đóng.
5. Chiều cao dòng cố định theo loại khối.

Quy tắc 2 và 3 chưa thử trên `zorite-editor`. Nếu fork chỉ hỗ trợ hiện tại chỗ, bản đầu có thể nhận hành vi sẵn có của nó cho công thức và liên kết, nhưng quy tắc 1 và 5 nên giữ.

**Bộ gõ tiếng Việt (NOTE-11, N20):** đang ghép dấu thì không ẩn hay hiện ký hiệu, không mở menu, không tự sửa, không định dạng lại cụm. Làm các việc đó khi ghép xong. Có hai kiểu gõ và cả hai phải đúng. **Ghép có gạch chân**: đường chính trên Linux (fcitx5-unikey trên GNOME, ibus), và Telex có sẵn của Windows. **Backspace rồi chèn, không gạch chân**: Unikey trên Windows, và chế độ Uinput của fcitx5-lotus; chuỗi đó phải được coi là một lần sửa khi hoàn tác. Chữ đang ghép vẫn là chữ người dùng đã gõ: mất focus hay đóng tab lúc đang ghép thì giữ lại, không bỏ.

## Menu `/` và phím

- 8 mục: Tiêu đề 1 đến 3, Danh sách, Việc cần làm, Trích dẫn, Code, Công thức. Bảng là P1 nên chưa có trong menu.
- Mở khi gõ `/` ở đầu dòng hoặc sau dấu cách. `↑↓`, `Enter`, `Esc`. Gõ tiếp để lọc, không cần dấu. Không có mục nào khớp thì tự đóng, giữ nguyên chữ đã gõ. **[đề xuất]**
- `Ctrl+B`, `I`, `E`, `K`, `M`: đậm, nghiêng, code, liên kết, công thức. `Ctrl+E` và `Ctrl+M` là **[đề xuất]**.
- Ảnh vào ghi chú bằng dán hoặc kéo file, không có mục riêng trong menu. **[đề xuất]**

## Trích đoạn PDF

**Kéo**
- Bắt đầu sau 4 px từ trong vùng chọn. Bóng kéo rộng tối đa 256: icon trích, đầu đoạn, số trang.
- Vạch chèn bám **khe giữa hai khối** gần con trỏ nhất, không chèn vào giữa đoạn và không chèn trước tiêu đề đầu tiên. Vạch nằm trong lớp nổi, không đẩy nội dung.
- Rời pane ghi chú thì vạch biến mất, thả ra ngoài không làm gì. Esc hủy.
- Kéo gần mép trên hoặc dưới pane thì tự cuộn. Bản chạy thử chưa có phần này.

**Nút Trích hoặc `Ctrl+Shift+E`**
- Chèn sau khối có con trỏ gần nhất trong ghi chú đang mở; chưa từng đặt con trỏ thì chèn cuối ghi chú. **[đề xuất]**
- Không có ghi chú nào mở ở pane kia: ghi vào ghi chú kèm (tên trùng tên PDF), giữ nguyên trang và focus, báo "Đã trích vào ghi chú …" kèm "Mở".

**Sau khi trích vào ghi chú đang mở**
- Chèn khối trích dẫn và một dòng trống bên dưới, focus vào dòng trống, chữ mờ "Viết lại bằng lời của bạn". Chữ mờ không được ghi vào file. Backspace ở dòng trống thì xóa dòng đó.
- Một lần `Ctrl+Z` gỡ cả khối trích và dòng trống.
- Trích **không** tự tạo highlight. Dấu ở lề là icon trích màu `kind-note`, 24×24 dù trang phóng to hay nhỏ.

**Lưu**
```markdown
> Nếu E|X| < ∞ thì E[E[X | Y]] = E[X].
> [Giáo trình Xác suất, tr. 142](zbook://doc/3f9a1c0be27d4418?p=142&s=1203&e=1388&r=1)
```
- Cú pháp địa chỉ theo `07-architecture.md` mục 3.5.
- Editor vẽ dòng liên kết thành chip nằm nối tiếp câu trích.
- Dấu ở lề PDF dựng lại được từ các file `.md`, nên không cần lưu riêng.
- Khối "Từ AI" nên lưu dạng `> [!ai] Từ AI`, Obsidian vẫn đọc được. **[đề xuất]**

## Đi lại giữa ghi chú và nguồn

- Bấm chip: mở PDF ở pane kia, cuộn cho đoạn nguồn nằm khoảng 1/3 trên của pane, viền màu nhấn giữ 700 ms rồi mờ 500 ms. Chỉ có một pane thì mở pane thứ hai.
- Đoạn nguồn đã nằm trong tầm nhìn thì chỉ sáng viền, không cuộn.
- PDF nhảy khỏi trang khác thì có chip "Quay lại tr. …" (PDF-10).
- Bấm dấu ở lề: mở ghi chú, khối trích sáng cùng kiểu. Một đoạn được trích nhiều nơi thì mở menu nhỏ liệt kê các ghi chú. **[đề xuất, chưa vẽ]**

## Thanh dưới

- Trái: `Đã lưu`, `Đang lưu…`, `Chưa lưu được` (đỏ), `Đã nạp bản mới lúc 15:04`, `Tạm dừng lưu`. "Đang lưu…" chỉ hiện khi ghi quá 300 ms, để không nhấp nháy. **[đề xuất]**
- "Kiểm tra ý hiểu, Ctrl Enter" chỉ hiện khi con trỏ ở đoạn có chữ nằm ngay dưới một trích dẫn và AI đang bật. Đặt ở thanh dưới để không chen vào dòng chữ. **[đề xuất]** Phản hồi xem tab AI.
- Số từ không đếm chip, chữ mờ, ký hiệu markdown.

## Trạng thái

| Tình huống | Hành vi |
|---|---|
| Ghi chú mới | `Ctrl+N`: con trỏ ở tiêu đề, file được tạo ở chữ đầu tiên với tên tạm, rồi lấy tên theo tiêu đề một lần khi con trỏ rời dòng đó. Nút `+` ở sidebar: đặt tên tại chỗ trước. Chi tiết ở `07` mục 8.2 |
| File đổi ở app khác, bên này chưa sửa | Tự nạp, giữ vị trí cuộn và con trỏ nếu khối đó còn. Chỉ báo ở thanh dưới |
| Hai bên cùng sửa | Dừng tự lưu ghi chú này, hiện "Dùng bản nào?" chỉ với đoạn khác nhau. Nút chính là "Giữ cả hai thành hai ghi chú" vì không mất gì. Bản không chọn đưa vào thùng rác hệ điều hành **[đề xuất]**. Pane dưới 600 px thì xếp hai bản chồng nhau. Đóng tab khi chưa chọn thì lần mở sau hỏi lại |
| Không ghi được | Thanh báo cố định, có "Thử lại" và "Lưu nơi khác". Vẫn gõ tiếp được; giữ bản nháp trong kho của app |
| PDF nguồn bị gỡ | Chip xám gạch ngang kèm "Tìm lại". Chữ trích giữ nguyên |
| Trang OCR mờ | Nhãn "OCR mờ" sau chip, rê vào thì nhắc so lại trang gốc. Người dùng sửa chữ trích thì bỏ nhãn **[đề xuất]** |
| Trang chưa OCR xong | Kéo chọn thành khung chữ nhật, báo "Trang này đang được nhận dạng chữ", trang lên đầu hàng đợi |
| Công thức sai cú pháp | Giữ hình gần nhất ở 50%, viền đỏ và một câu nói rõ chỗ sai. Rời ô thì vẫn lưu nguyên mã |

## Chưa kiểm chứng

- Bản chạy thử là HTML và mỗi đoạn là một ô nhập riêng. Nó chỉ chứng minh luồng trích, không chứng minh được editor, bộ gõ tiếng Việt hay việc chọn chữ qua nhiều đoạn.
- Trong bản chạy thử chỉ chọn được 4 câu định sẵn, không bôi đen tự do.
