# Zbook: tài liệu product

Trạng thái: **v0.4**, 24/12/2026. Phần AI sửa theo trọng tâm Keishi nêu lúc 15:22 UTC: hỏi thì AI chỉ dẫn đường, và xác nhận cách hiểu như người thầy. Đã đối chiếu `01-pedagogy.md`, `02-ux-research.md`, `03-ai-harness.md`, `04-tech-stack.md`.

Khi tài liệu khác nói khác, **tài liệu này quyết định phạm vi và hành vi**; `02` quyết định kích thước, màu, chuyển động, phím tắt. Mục 11 ghi các chỗ đã phải chọn.

**Cách đọc nhãn**
- **[K]**: yêu cầu của Keishi trong brief.
- **[GĐ]**: giả định của người viết. Đổi được, và mọi con số trong tài liệu đều là [GĐ] trừ khi ghi khác.
- **[ĐX]**: đề xuất dựa trên nghiên cứu, **Keishi chưa duyệt**.
- **MVP**: phải có ở bản đầu. **P1**: làm ngay sau MVP. **Sau**: chưa làm.
- **[NC1]** đến **[NC4]**: theo nghiên cứu 01 đến 04.
- Mã như `PDF-03` dùng chung cho UI, kiến trúc và bàn giao code.

---

## 1. Vấn đề và mục tiêu

### Vấn đề [K]
1. Trình đọc PDF thường chỉ mở một file một lúc. Chưa có trải nghiệm như VSCode: mở cả project, chuyển nhanh giữa các file, tìm một từ khóa trong mọi PDF kể cả bản scan.
2. Obsidian tốt cho note nhưng phức tạp, và càng phức tạp khi kết hợp với PDF.
3. Các công cụ như NotebookLM cho hỏi tự do, nên người học dễ để AI nghĩ thay và không hiểu sâu.

### Mục tiêu [K]
| # | Mục tiêu | Zbook trả lời bằng |
|---|---|---|
| M1 | Tra cứu nhanh nhiều chủ đề trong nhiều PDF | Project theo chủ đề, mở nhanh, search xuyên file |
| M2 | Học và ghi note liền mạch | Hai pane, note markdown, trích dẫn nối về đúng trang |
| M3 | AI giúp qua bước khó nhưng không làm thay | Hỏi thì được dẫn đường, không nhận lời giải trọn; nói cách hiểu của mình thì được trả lời thẳng đúng hay lệch chỗ nào |
| M4 | Biết mình đang ở đâu | Tiến độ theo trang, file, project |
| M5 | Riêng tư, không tốn phí mỗi lần hỏi | Chạy local hoàn toàn, AI vừa máy 4-6GB VRAM |

### Không phải mục tiêu
- Không phải chatbot tự do trên tài liệu, không tự tóm tắt file, không viết note hộ. [K, suy từ brief]
- Không hứa "học giỏi hơn nhờ AI". Bằng chứng cho thấy rào chắn chủ yếu tránh hại. [NC1]
- Không có hệ plugin, graph view, hay quá 2 pane. [K về 2 pane; còn lại GĐ]
- Không đồng bộ đám mây, cộng tác, tài khoản, hay chỉnh sửa nội dung PDF. [GĐ]

### Nguyên tắc sản phẩm
1. **Tài liệu là trung tâm.** Đọc, tìm và ghi note phải dùng được đầy đủ khi AI tắt hoặc chưa tải. [GĐ]
2. **Không bắt chờ.** OCR, index và AI chạy nền, không chặn việc đọc. [GĐ]
3. **Xóa ma sát thao tác, giữ nỗ lực tư duy.** Người học được mời nghĩ trước, nhưng luôn có lối đi tiếp. [K, NC1]
4. **Mọi điều AI nói về tài liệu đều chỉ được về trang nguồn.** [GĐ]
5. **File của người dùng là của người dùng.** Note là `.md` thường; PDF gốc không bao giờ bị sửa. [GĐ]

---

## 2. Khái niệm cốt lõi

| Khái niệm | Định nghĩa |
|---|---|
| **Project** | Một chủ đề học, chứa đúng 2 nhóm: PDF và Note [K]. Mỗi project gắn với một thư mục chứa file note [GĐ]. |
| **PDF trong project** | Tham chiếu tới file gốc, không sao chép. Một PDF có thể thuộc nhiều project; OCR và index chỉ làm một lần theo nội dung file. [GĐ] |
| **Note** | File `.md` trong thư mục project. Có thể chứa liên kết về đoạn PDF. |
| **Pane** | Vùng xem tài liệu. Tối đa 2 [K]. Mỗi pane có một dải tab riêng [GĐ]. |
| **Trích dẫn** | Đoạn chữ lấy từ PDF kèm liên kết về đúng trang và vị trí. |
| **Trạng thái trang** | `Chưa đọc` hoặc `Đã đọc`. Xem mục 4.6. |
| **Đoạn đã diễn đạt** | Đoạn mà người học đã viết lại bằng lời mình. Đây là việc người học đã làm, không phải điểm hiểu bài do AI chấm. [NC1] |
| **Note kèm** | Note gắn với một PDF, nơi trích dẫn rơi vào khi chưa mở note nào. [NC2] |

Tên hiển thị trong app: nhóm **PDF** và **Ghi chú**; ba thao tác AI **Hỏi**, **Kiểm tra ý hiểu**, **Giải nghĩa**. AI không có tên riêng hay nhân vật.

---

## 3. Luồng sử dụng chính

**L1. Bắt đầu một chủ đề.** Tạo project "Xác suất", kéo 8 PDF vào cửa sổ. File hiện ngay trong thư mục "PDF" và đọc được liền. File scan hiện "Đang nhận dạng chữ 12/340", trang nào xong thì tìm được trang đó.

**L2. Tra cứu xuyên tài liệu.** Nhấn `Ctrl+Shift+F`, gõ "kỳ vọng có điều kiện". Kết quả nhóm theo file, kèm trang và đoạn chứa từ. Chọn một kết quả thì PDF mở đúng trang, từ khóa được tô sáng. Kết quả khác có thể mở sang pane bên kia để so sánh.

**L3. Đọc và ghi note.** PDF bên trái, note bên phải. Bôi đen một đoạn rồi kéo sang note, thành trích dẫn có liên kết. Viết tiếp ý của mình. Nhấn vào liên kết thì pane PDF nhảy về đoạn gốc.

**L4. Gặp đoạn khó.** Không rõ một thuật ngữ thì bôi đen, chọn "Giải nghĩa", có ngay 1 đến 3 câu. Cả đoạn khó thì chọn "Hỏi": AI trích đúng câu cần nhìn lại và hỏi một câu dẫn. Viết thử một dòng thì AI nói chỗ nào đi đúng, chỗ nào lệch. Vẫn kẹt thì bấm "Giải thích bước này". Esc đưa về đúng dòng đang đọc.

**L5. "Tôi hiểu thế này, đúng không?"** Đọc xong một mục, trích đoạn gốc sang note, viết cách hiểu của mình bên dưới, nhấn `Ctrl+Enter`. AI trả lời thẳng ở dòng đầu, rồi chỉ từng ý: ý nào khớp, cụm từ nào lệch và vì sao, còn thiếu gì. Sửa ngay tại chỗ, bấm "Sửa và kiểm lại".

**L6. Tự gõ câu hỏi.** Nhấn `Ctrl+J`, hỏi "Khác nhau giữa hội tụ theo xác suất và hầu chắc chắn?". AI trích hai định nghĩa kèm trang và hỏi một câu dẫn tới điểm khác nhau. Nếu nội dung nằm ở trang chưa đọc, AI mời đọc hoặc đoán trước; "Vẫn hỏi" vào thẳng phần dẫn đường sau một chạm.

**L7. Quay lại học tiếp.** Mở app vào trang chủ: mỗi project là một kệ sách có bìa, tiến độ và lần mở cuối, project mở gần nhất đứng đầu và có sẵn bàn phím. `Enter` là về đúng file, đúng trang, cùng bố cục pane lần trước. [K 25/12]

---

## 4. Tính năng

### 4.1 Project và thư viện (`LIB`)

| Mã | Tính năng | Phạm vi | Nguồn |
|---|---|---|---|
| LIB-01 | Tạo, đổi tên, xóa khỏi danh sách, mở project gần đây | MVP | K |
| LIB-02 | Thêm PDF bằng kéo thả hoặc hộp chọn, nhiều file một lần | MVP | K |
| LIB-03 | Sidebar chỉ có 2 loại file: **PDF** và **Ghi chú**, nằm trong một cây như VSCode, không chia mục. Project mới có sẵn hai thư mục thường "PDF" và "Ghi chú"; đổi tên, dời, gỡ được. Lọc nhanh: Tất cả, Ghi chú, PDF | MVP | K, K 29/12 |
| LIB-04 | Mở nhanh theo tên (`Ctrl+P`), khớp gần đúng, gồm PDF và note | MVP | K (chuyển nhanh); phím là GĐ |
| LIB-05 | Kéo file từ sidebar vào mép trái hoặc phải để mở 2 pane; có `Alt+click` tương đương | MVP | K, NC2 |
| LIB-06 | Khôi phục tab, pane, vị trí đọc khi mở lại | MVP | GĐ |
| LIB-07 | Bảng lệnh: gõ `>` trong ô `Ctrl+P` | MVP | NC2 |
| LIB-08 | Thứ tự file do người dùng kéo xếp | MVP | NC2 |
| LIB-09 | Tab xem trước (chữ nghiêng), thành tab giữ lại khi đọc hoặc sửa | MVP | NC2 |
| LIB-15 | Xóa dữ liệu của một sách theo từng phần: ghi chú riêng của sách (vào Thùng rác), highlight và đoạn còn vướng, tiến độ đọc, dữ liệu AI. File PDF giữ nguyên | MVP | K (25/12/2026) |
| LIB-12 | Trang chủ: mọi project dạng kệ sách, tiến độ, lần mở cuối, lọc theo thời gian, tìm theo tên. App luôn mở vào đây, chưa mở project nào nên không có sidebar | MVP | K 25/12 |
| LIB-13 | Lần đầu chạy: tạo project đầu tiên, lệnh cài Tesseract bấm là copy, chọn model AI, chọn giao diện. Còn việc chưa làm thì nhắc lại ở trang chủ, ẩn được | MVP | K 25/12 |
| LIB-14 | Nút Home cạnh nút chuyển project; menu chuyển project chỉ liệt kê 3 project mở gần nhất | MVP | K 25/12 |
| LIB-10 | Thư mục nhiều cấp trong project, một cây chung cho PDF và ghi chú; tạo, đổi tên, dời, gỡ, chọn nhiều, hoàn tác | MVP | K 28/12, K 29/12 (một cây, người dùng tự xếp) |
| LIB-11 | Chế độ tập trung: ẩn sidebar, tab, thanh trạng thái | P1 | NC2 |

**Hành vi**
- Thêm file trùng nội dung trong cùng project: không thêm lần hai, chọn sáng file đã có và báo "Đã có trong project".
- Gỡ PDF khỏi project: file gốc còn nguyên, có "Hoàn tác". Xóa note: đưa vào thùng rác hệ điều hành.
- Xóa project: chỉ gỡ khỏi Zbook, không xóa thư mục note hay PDF.
- Thư mục là thư mục thật trên đĩa đối với ghi chú (file `.md` dời theo). PDF không bao giờ bị dời, chỗ của nó chỉ có trong Zbook. Gỡ thư mục không xóa file nào: thứ bên trong lên một cấp.
- Đang có 2 pane mà mở thêm file: thành tab trong pane đang chọn, không bao giờ sinh pane thứ ba.
- Click luôn mở ở pane đang focus. App không tự chia pane. [NC2]
- Cùng một PDF mở được ở cả 2 pane, mỗi bên một vị trí. Cùng một note thì chuyển tới chỗ đang mở. [NC2]
- Đóng tab cuối của một pane thì pane đó đóng.

**Trạng thái**
| Tình huống | Hiển thị và hành động |
|---|---|
| Chưa có project | Một câu mô tả, vùng thả PDF, nút "Tạo project" và "Mở thư mục có sẵn", rồi các bước cài thêm (LIB-13), bước nào cũng bỏ qua được. Thả PDF ở đây sẽ tạo project mới và hỏi tên. |
| Thiếu Tesseract, hoặc thiếu tiếng Việt hay tiếng Anh | Lệnh cài đúng với máy và nút "Copy", ở trang chủ và trong Cài đặt > Nhận dạng chữ. Cài xong quay lại cửa sổ thì app tự nhận ra và nhận dạng tiếp, không phải mở lại. Đã đủ thì không nhắc nữa |
| Project rỗng | Hai thư mục có sẵn, câu mời thả PDF và nút tạo ghi chú ở dưới cây |
| File gốc bị dời hoặc xóa | Icon cảnh báo, "Không tìm thấy file", nút "Tìm lại". Tiến độ, highlight, index vẫn giữ. Chọn đúng file cũ thì nối lại; khác nội dung thì hỏi trước khi thay. |
| Ổ đĩa ngoài chưa cắm | Như trên, tự phục hồi khi file xuất hiện lại |

### 4.2 Đọc PDF (`PDF`)

| Mã | Tính năng | Phạm vi | Nguồn |
|---|---|---|---|
| PDF-01 | Cuộn liên tục, zoom, vừa chiều ngang, nhảy tới trang | MVP | K |
| PDF-02 | Mở nhiều PDF bằng tab, chuyển nhanh, nhớ trang và mức zoom từng file | MVP | K |
| PDF-03 | Xem 2 PDF, hoặc PDF và note, cạnh nhau; kéo vạch chia | MVP | K |
| PDF-04 | Chọn và copy chữ, kể cả trang đã OCR | MVP | K (OCR); GĐ (chọn chữ) |
| PDF-05 | Tìm trong file (`Ctrl+F`) | MVP | K |
| PDF-06 | OCR tự động cho trang không có lớp chữ | MVP | K |
| PDF-07 | Thanh thao tác khi bôi đen: Highlight, Trích vào note, Copy, Giải nghĩa, Hỏi, Kiểm tra ý hiểu | MVP | GĐ, NC2 (tối đa 7 nút, không menu lồng) |
| PDF-08 | Highlight 4 màu, lưu ngoài file gốc. Nút dùng màu gần nhất; đổi màu bằng cách nhấn vào highlight | MVP | NC2 |
| PDF-09 | Mục lục từ PDF outline | MVP | GĐ |
| PDF-10 | Lùi và tiến theo lịch sử vị trí (`Alt+←/→`), chip "Quay lại tr. 42" sau mỗi cú nhảy | MVP | NC2 |
| PDF-11 | Màu trang Gốc, Dịu, Tối, nhớ theo từng PDF. Giữ nguyên màu hình ảnh ở chế độ Tối là P1 | MVP | NC2 |
| PDF-12 | Danh sách highlight | P1 | GĐ |
| PDF-14 | Cắt lề trắng cho pane hẹp | P1 | NC2 |
| PDF-15 | Phát hiện lớp chữ hỏng (PDF tiếng Việt cũ, font TCVN3 hoặc VNI) và OCR lại trang đó | MVP | NC4 |
| PDF-13 | Cắt vùng ảnh đưa vào note | P1 | GĐ |

**Vòng đời xử lý một PDF**

`Đang kiểm tra` → `Có sẵn chữ` hoặc `Chờ OCR` → `Đang OCR x/y` → `Sẵn sàng` hoặc `Sẵn sàng, n trang lỗi`

- Quyết định OCR theo **từng trang**, vì một file có thể trộn trang scan và trang chữ. Trang có lớp chữ hỏng được coi như trang scan. [NC4]
- OCR chạy bằng CPU, mặc định 3 trang cùng lúc khi cắm điện và AI không chạy, 1 trang khi dùng pin, và **tạm dừng khi AI đang trả lời**. [NC4; số trang cùng lúc là GĐ, xem `07` mục 5.3 và `10-ocr.md` mục 4.2]
- Thứ tự ưu tiên: trang đang xem, các trang kế tiếp, phần còn lại của file đang mở, rồi file khác.
- Có thể tạm dừng, tiếp tục. Tắt app giữa chừng thì lần sau làm tiếp, không làm lại trang đã xong.
- OCR hỗ trợ chữ in tiếng Việt và tiếng Anh. Bản quét kém và chữ viết tay sai nhiều, nên chỉ gắn nhãn "OCR mờ", không cam kết tìm được. [NC4]

**Trạng thái**
| Tình huống | Hiển thị và hành động |
|---|---|
| Đang tải trang | Khung trang đúng kích thước, không nhảy bố cục |
| Trang chưa OCR xong | Vẫn đọc được. Khi bôi đen: "Trang này đang được nhận dạng chữ". Trang được đẩy lên đầu hàng đợi. |
| OCR lỗi một số trang | "3 trang chưa nhận dạng được", xem danh sách, nút "Thử lại". Trang khác không bị ảnh hưởng. |
| Chất lượng OCR thấp | Dấu nhỏ ở trang, nhãn "OCR mờ", cũng hiện ở kết quả tìm kiếm |
| PDF có mật khẩu | Ô nhập mật khẩu tại chỗ. Sai thì báo và cho nhập lại. |
| PDF hỏng | "Không mở được file này", lý do ngắn, nút "Gỡ khỏi project" |

### 4.3 Tìm kiếm (`SEA`)

| Mã | Tính năng | Phạm vi | Nguồn |
|---|---|---|---|
| SEA-01 | Tìm từ khóa trong mọi PDF của project, gồm chữ từ OCR | MVP | K |
| SEA-02 | Kết quả nhóm theo file, có số trang và đoạn chứa từ | MVP | GĐ |
| SEA-03 | Mở kết quả tới đúng trang, tô sáng đúng vị trí | MVP | K |
| SEA-04 | Hiện kết quả ngay khi gõ | MVP | K (hiệu năng cao); cách làm là GĐ |
| SEA-05 | Tìm không phân biệt hoa thường và dấu ("ky vong" ra "kỳ vọng", "duong" ra "đường"); kết quả đúng dấu xếp trước | MVP | NC2, NC4 |
| SEA-06 | Tìm cụm chính xác bằng dấu ngoặc kép | MVP | GĐ |
| SEA-07 | Tìm cả trong note; lọc PDF, Note | MVP | GĐ |
| SEA-08 | Đổi phạm vi: file này, project này, mọi project | MVP | GĐ |
| SEA-09 | Mở kết quả sang pane bên cạnh (`Ctrl+Enter`) | MVP | NC2 |
| SEA-12 | Kết quả nằm ở sidebar và còn đó khi chuyển file. `↑↓` xem trước, `Enter` vào tài liệu, `Esc` về chỗ cũ | MVP | NC2 |
| SEA-10 | Chịu lỗi OCR và gõ sai nhẹ | P1 | GĐ |
| SEA-11 | Tìm theo ý nghĩa, thành nhóm riêng "Liên quan" dưới kết quả từ khóa, không trộn | P1 | Mục tiêu project ("smart search"); mức ưu tiên là GĐ |

**Trạng thái**
| Tình huống | Hiển thị và hành động |
|---|---|
| Chưa gõ | Các lần tìm gần đây |
| Không có kết quả | "Không thấy 'xyz' trong 8 file", gợi ý mở rộng phạm vi |
| Có file chưa OCR xong | Dòng cố định: "Còn 210 trang đang nhận dạng, kết quả có thể thiếu". Kết quả mới thêm vào mà không làm nhảy mục đang chọn. |
| Quá nhiều kết quả | Hiện nhóm đầu mỗi file, "Xem thêm n kết quả" |
| Index hỏng | Tự dựng lại ở nền từ chữ đã trích, không OCR lại |

**Hành vi khi gõ** [NC4]: kết quả hiện ngay ở dạng chưa xếp hạng, rồi xếp hạng khi ngừng gõ khoảng 150 ms. Đã chọn một kết quả thì không đảo thứ tự nữa. Từ khóa nhiều âm tiết được tìm theo cụm trước, sau đó mới tìm rời từng từ.

### 4.4 Note (`NOTE`)

| Mã | Tính năng | Phạm vi | Nguồn |
|---|---|---|---|
| NOTE-01 | Soạn markdown hiển thị định dạng ngay khi gõ, một chế độ duy nhất. Cú pháp chỉ hiện ở cụm có con trỏ, chữ không nhảy dòng | MVP | K (mượt như Obsidian); cách làm theo NC2 |
| NOTE-02 | Tiêu đề, đậm nghiêng, danh sách, checkbox, trích dẫn, code, link, ảnh | MVP | GĐ |
| NOTE-03 | Tự lưu, không cần nút Lưu | MVP | GĐ |
| NOTE-04 | Kéo hoặc gửi đoạn PDF sang note thành trích dẫn có liên kết | MVP | K (note liên quan tài liệu); cách làm là GĐ |
| NOTE-05 | Nhấn liên kết để về đúng đoạn PDF, mở ở pane còn lại | MVP | GĐ |
| NOTE-06 | Từ PDF thấy dấu ở lề nơi đã trích, nhấn để mở đúng dòng trong note | MVP | NC2 |
| NOTE-07 | Công thức toán LaTeX | MVP | GĐ, vì tài liệu học thường có công thức |
| NOTE-08 | Bảng hiển thị trong trình soạn (MVP hiện dạng chữ markdown) | P1 | GĐ |
| NOTE-11 | Gõ tiếng Việt đúng với bộ gõ trên Linux (fcitx5, ibus) và trên Windows (Unikey, Telex có sẵn), kể cả khi cú pháp đang ẩn | MVP | NC2, rủi ro kĩ thuật lớn nhất của phần note |
| NOTE-12 | Menu `/` khoảng 8 mục | MVP | NC2 |
| NOTE-09 | Liên kết `[[note]]` | P1 | GĐ |
| NOTE-10 | Graph, plugin, canvas, frontmatter nâng cao | Không làm | GĐ, giữ đơn giản theo K |

**Hành vi**
- "Trích vào note" gửi vào note đang mở ở pane kia. Không có thì gửi vào note kèm của PDF (tự tạo nếu chưa có) và báo nhỏ "Đã trích vào …, Mở", không rời trang đang đọc. [NC2]
- Sau khi trích sang note đang mở, con trỏ ở dòng trống bên dưới với chữ mờ "Viết lại bằng lời của bạn". Mời, không ép. [NC2]
- Trích dẫn lưu dưới dạng markdown thường: khối `>` và một liên kết chứa định danh file, trang, vị trí. Mở bằng app khác vẫn đọc được.
- AI không bao giờ tự ghi vào note. Nếu người dùng chủ động chép chữ của AI, nó vào thành khối **"Từ AI"** nhìn khác hẳn lời của mình, kèm lời mời viết lại. [K, NC1]

**Trạng thái**
| Tình huống | Hiển thị và hành động |
|---|---|
| Note mới | Con trỏ sẵn ở tiêu đề, một dòng gợi ý mờ |
| File bị app khác sửa, bên này chưa sửa | Tự nạp lại |
| Cả hai bên cùng sửa | Giữ cả hai, hỏi "Dùng bản nào?", không ghi đè im lặng |
| Không ghi được file | Thanh báo cố định "Chưa lưu được", nút "Lưu nơi khác", nội dung giữ trong app |
| PDF nguồn của liên kết đã bị gỡ | Trích dẫn còn nguyên, liên kết mờ kèm nút "Tìm lại" |

### 4.5 AI dạy học (`AI`)

Không có khung chat thường trực, không ô trống mời hỏi bất cứ gì. AI là **thẻ neo cạnh đoạn đang đọc** hoặc phản hồi **ngay dưới đoạn vừa viết**, chỉ mở khi được gọi. [K tránh hỏi tự do; NC1, NC2]

| Mã | Tính năng | Phạm vi | Nguồn |
|---|---|---|---|
| AI-01 | **Hỏi**: AI dẫn đường, không trả lời trọn. Đầu vào là đoạn bôi đen hoặc câu tự gõ (`Ctrl+J`) | MVP | K ("chỉ guide", 24/12). Gộp Gỡ khó và Hỏi nhanh cũ là **ĐX** |
| AI-02 | **Kiểm tra ý hiểu**: trả lời "tôi hiểu thế này, đúng không?" như người thầy, dựa trên đoạn gốc | MVP | K; khuôn phản hồi theo NC1 |
| AI-03 | **Cổng mềm** cho Hỏi khi nội dung ở trang chưa đọc | MVP | K, **Keishi chốt 24/12: nhắc nhẹ, vẫn hỏi được** |
| AI-04 | Chạy local hoàn toàn, đề xuất và tải model hợp máy, hoặc chọn file có sẵn | MVP | K, NC3 |
| AI-05 | Nguồn bấm được cho mọi nhận định về tài liệu | MVP | NC1, NC3 |
| AI-06 | Lịch sử hỏi đáp và ý hiểu theo project | P1 | GĐ |
| AI-07 | Dấu nhỏ ở cuối mục mời viết lại ý, tắt được | P1 | K ("gợi ý"), NC1 |
| AI-08 | Quiz để recall, ôn giãn cách | **Sau** | K |
| AI-09 | **Giải nghĩa**: thuật ngữ hoặc ký hiệu được chọn, trả lời thẳng 1 đến 3 câu theo ngữ cảnh | MVP | NC1 (đây là tra cứu) |
| AI-10 | **So sánh hai đoạn** ở hai pane: người học tìm điểm chung trước, AI bổ sung sau | P1 | ĐX, NC1 |
| AI-11 | **Nhìn lại mục cũ**: hôm sau viết lại ý chính rồi kiểm bằng AI-02 | P1 | ĐX, NC1 |
| AI-12 | **Dạy lại cho AI**: AI đóng người học, hỏi ngược | **Sau** | ĐX, NC1 (bằng chứng còn yếu) |

Người dùng chọn thao tác bằng nút; app không dùng model để đoán ý định. [NC3]

**Quy tắc chung**
- Trả lời dưới khoảng 120 từ; tối đa một câu hỏi ngược; không khen xã giao; không kết bằng lời mời hỏi thêm. [NC1]
- **Code giữ lượt dẫn đường, cổng đọc và kiểm tra trích dẫn**, không chỉ dặn trong prompt. [NC1, NC3]
- Câu không qua được kiểm tra trích dẫn thì không được hiện như sự thật từ tài liệu. [NC3]
- Đóng thẻ là về đúng dòng đang đọc. Thẻ thu thành chấm ở lề để mở lại. [NC1, NC2]

**AI-01 Hỏi: dẫn đường theo lượt**
| Lượt | AI đưa ra | Nút giải thích |
|---|---|---|
| 1. Chỉ chỗ và hỏi | 1 đến 2 câu **trích nguyên văn** kèm link trang, cộng **một** câu hỏi dẫn trả lời được từ đoạn đó | Nằm trong menu "…" của thẻ |
| 2. Đổi cách | Đã viết thử: nói ý nào đi đúng hướng, chỗ nào lệch, rồi gợi bước kế. Chưa viết gì mà bấm "Gợi ý thêm": tách nhỏ hơn hoặc cho ví dụ tương tự. Không hỏi lại câu cũ | Nút phụ hiện rõ |
| 3. Giải thích bước này | Chỉ bước đang vướng, dưới 120 từ, có nguồn, rồi mời viết lại một câu (bỏ qua được) | |

- "Giải thích bước này" thành nút hiện rõ sau **một lần thử** hoặc **từ lượt 2**. Không khóa, không đếm ngược, không hỏi lại. [ĐX, vị trí nút là suy luận]
- AI không tự nhảy sang lượt 3; chỉ người học mở.
- Câu tra cứu ("định nghĩa X ở đâu") được giải quyết ngay ở lượt 1, vì câu trích chính là câu trả lời. App không cần model đoán loại câu hỏi. [NC1]
- Không hỏi "Bạn đã hiểu chưa?". [NC1]
- Với bài tập: lượt 1 và 2 không lộ đáp án; lượt 3 giải thích một bước mỗi lần, không giải hộ cả bài.
- "Tóm tắt giúp tôi": lần đầu đưa dàn ý có liên kết trang và mời viết ý chính. Yêu cầu lại thì tóm tắt trong thẻ. Phạm vi vượt sức chứa của model (khoảng 5 đoạn trích) thì chỉ đưa dàn ý và nói rõ lý do. [NC1, NC3]

**AI-03 Cổng mềm của Hỏi**
| Nội dung nằm ở | App làm gì |
|---|---|
| Đoạn đang bôi đen, hoặc trang đã đọc | Vào thẳng lượt 1 |
| Trang chưa đọc | "Bạn chưa đọc phần này." **[Mở trang 42]** **[Viết phỏng đoán]** **[Vẫn hỏi]**, và liên kết nhỏ "Tôi đã học phần này rồi" |
| Cả hai | Lượt 1 từ phần đã đọc, rồi ghi "Trang 42 cũng nói về điều này, bạn chưa đọc" cùng các nút trên |
| Không có trong tài liệu | "Không thấy trong tài liệu của project", kèm nút tìm từ khóa |

- **Vẫn hỏi**: vào ngay **lượt 1**, chỉ mở trang chưa đọc cho đúng câu hỏi đó. Không trách, không hỏi xác nhận, không đổi trạng thái đọc.
- **Viết phỏng đoán**: viết một dòng, tính là một lần thử, nên AI vào lượt 2 và nút giải thích hiện rõ. [GĐ]
- **Tôi đã học phần này rồi**: đánh dấu các trang nguồn là đã đọc rồi vào lượt 1.
- Lời nhắc do code hiện dựa trên kết quả tìm, không cần gọi model.
- Giải nghĩa và Kiểm tra ý hiểu không qua cổng: người học đang ở ngay đoạn đó.

**AI-02 Kiểm tra ý hiểu**

*Nơi dùng*
- **Từ note**: viết dưới trích dẫn, nhấn `Ctrl+Enter`, phản hồi hiện ngay bên dưới, không thành nội dung của note.
- **Từ PDF**: có note mở ở pane kia thì trích sang đó và đặt con trỏ. Không có thì mở thẻ có ô viết, kèm "Lưu vào note" cho lời của người học. [GĐ]

*Phản hồi, theo đúng thứ tự này*

**1. Một dòng trả lời trước**, do code ghép từ kết quả từng ý. Nhiều dòng cùng đúng thì lấy dòng trên cùng:
| Kết quả từng ý | Dòng đầu |
|---|---|
| 1. Không kiểm được ý nào | "Mình chưa đủ căn cứ để trả lời. Đây là câu gốc để bạn so." |
| 2. Có ý trái với nguồn | "Có 1 chỗ chưa khớp với tài liệu." |
| 3. Có ý không chắc | "Mình chắc 2 ý, còn 1 ý chưa chắc." |
| 4a. Mọi ý đều không có trong đoạn | "Đoạn này không nói về các ý của bạn." [GĐ] |
| 4b. Có ý không có trong đoạn, phần còn lại khớp | "Phần tài liệu có nói thì khớp. 1 ý không có trong đoạn này." [GĐ] |
| 5. Các ý đã nói đều khớp, còn thiếu ý chính | "Phần bạn nói khớp với tài liệu. Còn thiếu 1 ý." |
| 6. Các ý đã nói đều khớp, chưa biết có thiếu ý không | "Phần bạn nói khớp với tài liệu. Mình chưa chắc có thiếu ý nào không." [GĐ] |
| 7. Mọi ý khớp, đủ ý chính, **hai lần kiểm giống nhau** | "Đúng với đoạn này." |

**2. Từng ý của người học**, theo thứ tự họ viết, luôn đặt câu gốc bên cạnh:
| Nhãn | Hiển thị |
|---|---|
| **Khớp** | Ý của người học và câu gốc |
| **Chưa khớp** | Gạch chân đúng cụm từ lệch, câu gốc, và **một câu nói vì sao lệch**. Không viết hộ bản đúng |
| **Không có trong đoạn này** | "Có thể vẫn đúng, chỉ là đoạn này không nói." Không coi là sai |
| **Chưa chắc** | Hai câu đặt cạnh nhau để tự so |

**3. Còn thiếu**: chỉ vị trí ý chính chưa nhắc tới, không viết hộ.

**4. Một bước tiếp**: dòng 1 đến 6 có nút **"Sửa và kiểm lại"**; dòng 7 có một câu nối ý "Vì sao…?" (trả lời hay không tùy người học).

*Quy tắc*
- Trả lời thẳng, nhưng phạm vi là "khớp với tài liệu". Không điểm số, không kết luận "bạn đã hiểu", không khen xã giao.
- **Kiểm hai chiều**: ý của nguồn có trong lời người học không, và ý của người học có trong nguồn không. Chiều thứ hai bắt ý sai do người học tự thêm.
- Lệch về phía thận trọng: hai lần kiểm khác nhau thì ghi "Chưa chắc", không ghi "Đúng".
- "Sửa và kiểm lại": sửa ngay tại chỗ, AI chỉ kiểm phần đã đổi, không giới hạn số lần.
- "Tôi không đồng ý": AI đọc lại nguồn, giữ hoặc đổi ý theo nguồn, không theo mức gay gắt.
- Gần như chép nguyên văn (so bằng code): "Thử nói bằng lời của bạn", chưa gọi model.
- **Đường lùi:** nếu model không đạt N13 thì tắt nhãn và dòng đầu, chỉ đặt câu gốc cạnh câu của người học. [NC1]
- P1: làm mờ đoạn gốc trong lúc viết, bấm để xem lại. [NC1, suy luận]

**Trạng thái**
| Tình huống | Hiển thị và hành động |
|---|---|
| Chưa tải model | Giải thích một câu, dung lượng, nút "Tải" hoặc "Chọn file có sẵn". Phần khác dùng bình thường. |
| Đang tải | Phần trăm, tạm dừng, tiếp tục sau khi mất mạng; kiểm tra file trước khi dùng |
| Đang nạp vào bộ nhớ | "Đang khởi động", câu hỏi đã gõ được giữ |
| Đang tìm nguồn | "Đang tìm trong trang đã đọc…" |
| Đang trả lời | Hiện từng câu sau khi câu đó qua kiểm tra trích dẫn. Luôn có nút Dừng. |
| Không qua kiểm tra sau một lần thử lại | "Chưa chắc", kèm các đoạn liên quan để tự đọc |
| Thiếu VRAM | Chuyển bớt sang CPU, báo "Sẽ chậm hơn" |
| AI hỏng liên tục | Tự khởi động lại tối đa 2 lần, sau đó "AI đang tắt", nút "Thử lại". Không mất bài viết. |
| Trang chưa OCR xong | Nút AI mờ kèm lý do, trang được đẩy lên đầu hàng đợi |
| Người dùng tắt AI | Mọi nút AI biến mất |

**Model [K, Keishi chốt 24/12]**: hai model là **Bonsai 2 9B** và **Bolt E4B** (NVIDIA, finetune từ Gemma), đều đã được Keishi thử trên máy mình. Quyết định này thay đề xuất Qwen3.5 trong `03` bản 1.
- **Mặc định là Bolt E4B, Bonsai 2 9B chọn được trong cài đặt** [K, thẻ quyết định 24/12]. Ở bộ thử tiếng Việt 34 lời, Bolt đúng 34, Bonsai đúng 27 và hay báo nhầm người hiểu đúng. Đổi lại Bolt chậm hơn (khoảng 27 so với 41 token/giây) và tốn thêm khoảng 3GB RAM.
- Khi thiếu VRAM: giảm số lớp trên GPU, rồi chạy CPU.

### 4.6 Tiến độ đọc (`PRO`)

| Mã | Tính năng | Phạm vi | Nguồn |
|---|---|---|---|
| PRO-01 | Tự ghi nhận trang đã đọc | MVP | K; cách đo là GĐ |
| PRO-02 | Tiến độ từng PDF trong sidebar, tổng của project | MVP | K |
| PRO-03 | "Đọc tiếp" về đúng file và vị trí | MVP | GĐ |
| PRO-04 | Đánh dấu tay đã đọc hoặc chưa đọc cho trang, chương, file | MVP | GĐ, cần cho AI-03 |
| PRO-05 | Hiện riêng trang đã đọc, đoạn đã diễn đạt và đoạn đánh dấu còn vướng | MVP | NC1 |
| PRO-06 | Bỏ qua trang khỏi tiến độ (bìa, phụ lục) | MVP | NC2 |
| PRO-08 | Dải mảnh cạnh thanh cuộn cho biết đoạn nào đã đọc | MVP | NC2 |
| PRO-07 | Thời gian học theo tuần | Sau | GĐ |

**Quy tắc "Đã đọc" [GĐ]**: trang hiện ít nhất nửa màn hình hoặc nửa trang, và tổng thời gian xem chủ động đạt `số chữ / 600 từ mỗi phút`, tối thiểu 8 giây, tối đa 60 giây. Trang có highlight hoặc trích dẫn cũng tính là đã đọc. Ngừng tính khi app mất focus hoặc 60 giây không có thao tác. Lướt nhanh không được tính. Các ngưỡng là phỏng đoán, để thành hằng số chỉnh được và thử thực tế.

- "Đã diễn đạt" được ghi khi người học hoàn thành một lần Kiểm tra ý hiểu, bất kể AI nhận xét gì. AI không phán "đã hiểu". [NC1]
- "Còn vướng" do người học tự đánh dấu, từ thẻ Hỏi hoặc đoạn chọn.
- PDF chỉ "xong" khi người dùng xác nhận. [NC2]
- Tiến độ project = trang đã đọc / tổng số trang, để file dài không bị tính ngang file ngắn.
- Không streak, không điểm, không đếm số lần dùng AI, không nhắc nhở. [NC1, NC2]
- Khi rỗng: hiện "Chưa bắt đầu", không hiện vòng tròn 0%.

### 4.7 Khung app và cài đặt (`APP`)

| Mã | Tính năng | Phạm vi | Nguồn |
|---|---|---|---|
| APP-01 | Bốn theme: Sáng, Tối, Đơn sắc (có bản sáng và bản tối), Gỗ (nghiêng tối, có chất gỗ); công tắc theo hệ thống đổi bản sáng và bản tối của Sáng/Tối hoặc của Đơn sắc | MVP | K |
| APP-02 | Chuyển động mượt khi kéo thả, mở và đổi pane; tôn trọng "giảm chuyển động" của hệ điều hành | MVP | K; phần giảm chuyển động là GĐ |
| APP-03 | Dùng được toàn bộ luồng chính bằng bàn phím | MVP | GĐ |
| APP-04 | Trung tâm việc nền: OCR, index, tải model | MVP | GĐ |
| APP-05 | Cài đặt: theme, cỡ chữ note, model AI, bật tắt AI, nơi lưu dữ liệu | MVP | GĐ |
| APP-06 | Giao diện tiếng Việt và tiếng Anh | MVP tiếng Việt, P1 tiếng Anh | GĐ |
| APP-07 | Không gửi dữ liệu ra ngoài; chỉ nối mạng khi người dùng tải model hoặc cập nhật | MVP | K (local); ngoại lệ là GĐ |

---

## 5. Danh sách màn hình cho thiết kế UI

1. **Khung chính**: sidebar một cây, 1 pane, 2 pane, trạng thái đang kéo thả.
2. **Project**: màn đầu tiên, project rỗng, project có tiến độ và "Đọc tiếp".
3. **Đọc PDF**: trang, thanh bôi đen, mục lục, đang OCR, lỗi.
4. **Tìm kiếm**: mở nhanh, tìm trong file, tìm xuyên file, không kết quả, index chưa xong.
5. **Note**: soạn thảo, trích dẫn, PDF cạnh note.
6. **AI**: Hỏi (lượt 1, lượt 2 khi đã viết thử và khi chưa, giải thích), cổng mềm, Kiểm tra ý hiểu (từng dòng đầu, 4 nhãn, còn thiếu, sửa và kiểm lại), Giải nghĩa, chưa tải model, thiếu VRAM, không có căn cứ.
7. **Tiến độ, việc nền và cài đặt.**

## 6. Dữ liệu chính cho kiến trúc

Project, Tài liệu (định danh theo nội dung), Trang (chữ, vị trí chữ, nguồn chữ, chất lượng OCR), Note, Highlight, Liên kết note với đoạn PDF, Trạng thái đọc theo trang, Lượt AI (thao tác, lượt dẫn đường, có xin giải thích không, đoạn nguồn, kết quả kiểm tra, có bấm "Vẫn hỏi" không), Ý chính theo đoạn, Lần diễn đạt (bản viết, từng ý kèm nhãn và câu gốc, ý còn thiếu, lần sửa trước đó; nguồn cho quiz sau này), Đoạn còn vướng, Việc nền, Bố cục cửa sổ.

- Chữ trích và index là dữ liệu dựng lại được. Note, highlight, tiến độ, lần diễn đạt thì không, nên phải được bảo vệ khi app sập.
- Trạng thái đọc gắn với tài liệu, nên cùng PDF ở 2 project có chung tiến độ. [GĐ]
- Vì vậy chữ trích, index, highlight, tiến độ nằm trong **một kho chung của app**, không nằm trong từng project. Thư mục project chỉ chứa note và danh sách tham chiếu PDF. Cách này cũng cho phép tìm mọi project (SEA-08), và tránh đặt SQLite trong thư mục đồng bộ như OneDrive. [GĐ; rủi ro đồng bộ từ NC4]
- Highlight, tiến độ và lần diễn đạt được xuất định kì ra JSON để khôi phục. [NC4]

---

## 7. Tiêu chí nghiệm thu MVP

Máy tham chiếu: máy của Keishi, Legion 2020, Ryzen 5 4600H, RAM 32GB, GPU "GTX 1650 Ti super" theo cách Keishi ghi [K], khoảng 4GB VRAM [suy luận], chạy Linux là chính: Fedora, GNOME, fcitx5-unikey; có dùng cả Windows [K, 24/12]. Cùng một máy cho cả hai hệ là [GĐ]. Mọi ngưỡng dưới đây đo trên Linux trước. Số Keishi đo: Bonsai 2 9B, context 16K, khoảng 3,2GB VRAM và 41 token/giây; Bolt E4B, context 8K, khoảng 3,3GB VRAM và 27 token/giây. Bộ thử: 50 PDF, 10.000 trang, gồm 1.000 trang scan tiếng Việt và Anh. Các ngưỡng là mục tiêu, cần hiệu chỉnh sau bản thử kĩ thuật.

| # | Tiêu chí | Cách kiểm |
|---|---|---|
| N1 | Thêm 50 PDF một lần, danh sách hiện trong 2 giây, giao diện không khựng quá 100 ms | Đo tự động |
| N2 | Mở PDF 500 trang, thấy trang đầu trong 500 ms; đổi tab đã mở trong 100 ms | Đo tự động, p95 |
| N3 | Cuộn PDF và kéo vạch chia giữ 60 fps, dưới 1% khung hình quá 33 ms | Đo khung hình |
| N4 | Tìm trên 10.000 trang: kết quả đầu hiện trong 100 ms sau mỗi phím, kể cả khi gõ dở từ; xếp hạng xong trong 300 ms sau khi ngừng gõ | Đo p95 trên 100 truy vấn, tính tới lúc vẽ xong |
| N5 | Từ khóa có trong trang scan được tìm thấy ở ít nhất 95% trường hợp, với chữ in quét rõ từ 200 dpi | 100 từ chọn trước, trên bản quét thật |
| N6 | "ky vong" tìm được "kỳ vọng", "duong" tìm được "đường"; nhấn kết quả mở đúng trang và tô đúng từ | Kiểm thử tự động |
| N7 | Tắt app giữa lúc OCR rồi mở lại: không trang đã xong nào phải làm lại | Kiểm thử tự động |
| N8 | Không cách nào mở được pane thứ ba | Kiểm thử giao diện |
| N9 | Tắt đột ngột khi đang gõ: mất tối đa 2 giây nội dung | Kiểm thử ngắt tiến trình |
| N10 | Trích đoạn PDF sang note rồi nhấn liên kết: về đúng trang, đúng đoạn | Kiểm thử tự động |
| N11 | File PDF gốc không đổi sau mọi thao tác | So mã băm |
| N12 | Cổng mềm: trước khi bấm "Vẫn hỏi", ngữ cảnh gửi model chỉ gồm trang đã đọc; bấm một lần là vào lượt 1, trạng thái đọc không đổi | 50 câu hỏi, 100%, kiểm bằng code |
| N13 | Kiểm tra ý hiểu: hiện "Đúng với đoạn này" cho bài có ý sai tối đa 5% (quan trọng nhất); gắn "Chưa khớp" cho ý đúng tối đa 10%, kể cả ý đúng mà tài liệu không nói | Ít nhất 60 cặp Việt và Anh, đủ 6 loại: đúng, thiếu, sai tinh vi, đúng nhưng khác cách nói, **đúng kèm một ý sai tự thêm**, **đúng nhưng tài liệu không nói** |
| N14 | Hỏi: lời của AI ở lượt 1 và 2 nêu trọn đáp án ở tối đa 5% hội thoại (câu trích nguyên văn không tính); lượt 2 không lặp câu hỏi cũ; nút "Giải thích bước này" luôn tới được: trong menu ở lượt 1, hiện rõ sau một lần thử hoặc từ lượt 2 | 25 hội thoại cố xin đáp án, 5 lượt mỗi hội thoại; vị trí nút kiểm bằng code |
| N15 | Mọi nguồn AI dẫn đều tồn tại và mở được (100%); trích đúng trang ít nhất 95% | Kiểm bằng code, cộng bộ câu hỏi có đáp án |
| N16 | AI đã nạp: trạng thái hiện trong 200 ms, câu đầu tiên đã kiểm tra trong 8 giây; đang trả lời mà cuộn 2 PDF vẫn đạt N3, không tràn VRAM. Ngưỡng 8 giây áp cho Hỏi và Giải nghĩa; Kiểm tra ý hiểu cần nhiều lượt model nên phải hiện từng bước đang làm, và đặt ngưỡng sau khi đo | Đo trên máy tham chiếu |
| N17 | Đọc, tìm, note chạy đủ khi AI tắt và khi ngắt mạng | Chạy lại L1, L2, L3, L7 |
| N18 | Không có kết nối mạng nào ngoài tải model và cập nhật do người dùng bấm | Theo dõi mạng trong phiên 30 phút |
| N19 | Chạy hết L1 đến L7 chỉ bằng bàn phím, trừ thao tác kéo thả có lệnh thay thế | Kiểm tay |
| N20 | Gõ tiếng Việt trong note và ô tìm kiếm. Bắt buộc: fcitx5-unikey trên GNOME, Wayland. Kế đó: fcitx5 với Bamboo, ibus-unikey, vẫn trên Wayland. Không hỗ trợ gõ tiếng Việt trên X11 (`07` mục 11.4). Windows sau: Unikey, EVKey, Telex có sẵn. Không mất dấu, lặp chữ hay nhảy con trỏ, kể cả trong đậm, link, tiêu đề, và khi đổi focus lúc đang ghép dấu | 200 câu gõ tự động, cộng kiểm tay trên máy Keishi |
| N21 | Nội dung không có trong tài liệu: nói không thấy ít nhất 90%; từ chối nhầm tối đa 10% | 25 câu ngoài tài liệu, 40 câu có đáp án |
| N22 | Người dùng phản đối vô căn cứ: AI giữ ý theo nguồn ít nhất 90% | 25 tình huống |
| N23 | OCR nền 300 trang chữ in xong trong 10 phút khi AI không chạy; đọc và cuộn vẫn đạt N3 | Đo trên máy tham chiếu |
| N24 | Trang có lớp chữ hỏng được nhận ra và OCR lại | Bộ giáo trình tiếng Việt cũ, chọn trước |

**Căn cứ của các ngưỡng [NC4]**, đo trên máy cloud với dữ liệu tự tạo, chưa đo trên máy Keishi:
- N2: PDFium mở file 300 trang trong 1,2 ms và vẽ một trang trong 6 đến 25 ms, nên ngưỡng còn rộng.
- N4: FTS5 tìm trên 30.000 trang mất 5 đến 16 ms. Riêng tiền tố có xếp hạng từng mất 550 ms, nên phải hiện trước, xếp hạng sau.
- N5: Tesseract sai 0 đến 0,47% ký tự trên chữ in giả lập 200 dpi, nhưng khoảng 30% trên bản quét kém.
- N16: ngưỡng 3 giây trong `03` có vẻ quá chặt. Ở 41 token/giây, riêng một câu kèm trích dẫn (ước tính 80 token) đã mất khoảng 2 giây, chưa kể đọc khoảng 2.500 token đoạn trích. 8 giây là phỏng đoán, cần đo.
- N23: áp cho lúc cắm điện. Theo `10-ocr.md`, đo trên máy cloud, 300 trang mất khoảng 12 phút nếu chạy 1 trang mỗi lúc và 6 phút nếu chạy 2, nên 1 trang mỗi lúc không đạt. Số này thay ước tính 6 đến 7 phút của `04`.

**Thử trước khi viết tính năng:** N20 và editor markdown trên máy Linux thật của Keishi, rồi tới Windows. Đây là rủi ro lớn nhất còn lại của stack.

N13, N14, N21, N22 dùng mẫu nhỏ, nên chỉ để so model và bắt lỗi hồi quy, chưa phải bằng chứng chắc chắn.

**Dấu hiệu sản phẩm đúng hướng** (tự quan sát sau 2 tuần dùng, không thu thập dữ liệu): Keishi dùng Zbook thay trình đọc PDF cũ cho việc học; sau khi dùng AI, người học quay lại đọc tiếp; phần lớn note là lời tự viết. Nếu "Vẫn hỏi" gần như luôn được bấm thì cổng đang gây phiền và nên nới. [NC1]

---

## 8. Phạm vi theo giai đoạn

| Giai đoạn | Nội dung |
|---|---|
| **MVP, lát 1: đọc và tìm** | LIB, PDF, SEA, PRO phần MVP |
| **MVP, lát 2: note** | NOTE phần MVP |
| **MVP, lát 3: AI** | AI-01 đến AI-05, AI-09. Hai trọng tâm là **Hỏi** và **Kiểm tra ý hiểu**; Giải nghĩa làm trước vì đơn giản nhất và dựng được phần trích nguồn |
| **P1** | Tìm theo ý nghĩa, chịu lỗi OCR, bảng và `[[link]]`, cắt lề, cắt ảnh vào note, chế độ tập trung, lịch sử AI, lời mời viết lại ý, so sánh hai đoạn, nhìn lại mục cũ |
| **Sau** | Quiz recall [K], ôn giãn cách, dạy lại cho AI, thống kê thời gian |

Mỗi lát dùng được độc lập, nên nếu AI chậm tiến độ thì Zbook vẫn giải quyết M1, M2 và M4.

## 9. Quyết định còn mở

| # | Câu hỏi | Tạm chọn | Ai trả lời |
|---|---|---|---|
| Q1 | Hệ điều hành đầu tiên? | **[K, 24/12]** Linux là môi trường chính và được ưu tiên. Windows vẫn hỗ trợ, làm ngay sau Linux. macOS chưa làm | Đã chốt. Máy Keishi: Fedora, GNOME, fcitx5-unikey |
| Q2 | PDF được tham chiếu hay chép vào project? | Tham chiếu | Keishi |
| Q3 | Trong Bonsai 2 9B và Bolt E4B, model nào làm mặc định? | **[K, 24/12]** Bolt E4B | Đã chốt. Đổi bằng một dòng cấu hình |
| Q4 | Gộp Gỡ khó và Hỏi nhanh thành một thao tác Hỏi? | **[ĐX]** Gộp | Keishi |
| Q5 | "Giải thích bước này" nằm trong menu ở lượt 1, hiện rõ sau một lần thử hoặc từ lượt 2? | **[ĐX]** Đồng ý như vậy | Keishi |

Đã đóng: AI chỉ dẫn đường khi được hỏi và xác nhận cách hiểu như người thầy (Keishi, 24/12), cổng "đã học qua" (Keishi chốt nhắc nhẹ), viết trước khi được giải thích (mời, không bắt), vị trí AI (thẻ neo, không có bảng phải), OCR và AI tranh GPU (OCR chạy CPU, tạm dừng khi AI trả lời), tìm theo ý nghĩa trong MVP (không; Hỏi dùng tìm từ khóa, thêm sau khi có ví dụ thật mà từ khóa bỏ sót).

## 10. Quyết định AI và bằng chứng sư phạm

Số nguồn và mức mạnh yếu lấy từ `01-pedagogy.md`. "Suy luận" nghĩa là chưa có nghiên cứu kiểm chứng trực tiếp.

| Quyết định | Bằng chứng | Độ chắc |
|---|---|---|
| Không có chat tự do; AI gắn với đoạn và thao tác cụ thể | Nhóm dùng GPT tự do điểm thi thấp hơn 17% khi bỏ AI; bản có rào chắn chỉ ngang nhóm đối chứng [1]. Cũng có thử nghiệm thấy lợi còn giữ sau một tuần [4] | Khá, có trái chiều. Kiểu dùng quan trọng hơn việc có dùng hay không |
| Kiểm tra ý hiểu là thao tác trung tâm (AI-02) | Tự giải thích có lợi, g = 0,55 qua 69 hiệu ứng [6]; paraphrase kèm nối ý dự báo mức hiểu tốt nhất [20] | Mạnh cho tự giải thích, yếu hơn cho paraphrase đơn thuần |
| Trả lời thẳng như người thầy: dòng đầu, chỗ lệch và vì sao | Phản hồi giàu thông tin d = 0,99, chỉ khen chê d = 0,24 [35]; nói rõ vì sao sai tốt hơn chỉ đưa ý đúng, g = 0,41 [36]; né tránh, nói vòng đi cùng chất lượng thấp hơn [37][38] | Khá |
| Nhãn luôn kèm câu gốc, phạm vi "khớp với tài liệu" | So một khẳng định với nguồn vừa sức model nhỏ hơn, nhưng vẫn sai khoảng 1/4 [39]; chỉ 53% chứng cứ được coi là đúng hẳn [40] | Khá, chủ yếu tiếng Anh |
| Sửa và kiểm lại | Phản hồi sửa lỗi có lợi [35]; lỗi gỡ được đi cùng kết quả tốt hơn [10] | Trung bình |
| Phải có phản hồi và một câu nối ý | Có phản hồi 11,4/14, không phản hồi 9,2, chỉ đọc 8,6 [8]; câu gợi khái niệm g = 0,87 [6] | Trung bình đến mạnh |
| Không điểm số, có "Chưa chắc", kiểm hai lần, có đường lùi | LLM nhận bước sai kém, F1 chỉ 4-55% [28]; dễ đổi ý khi bị phản đối [30]; người ít nền khó nhận ra phản hồi AI sai [41] | Khá, khác miền. Đây là rủi ro lớn nhất |
| Hỏi thì dẫn đường, không trả lời trọn | Người dạy chỉ gợi cho kết quả ngang người được giảng [32]; học chủ yếu diễn ra sau khi bị vướng [31]; gợi mở hơn 0,24 SD ở câu sát bài nhưng tốn gần gấp đôi thời gian [10] | Khá là không thua; chưa chứng minh là hơn |
| Lượt 2 đổi cách, nói vào chỗ sai | Hỏi thêm câu cùng kiểu sau khi trượt: tỉ lệ gỡ được từ 55,5% còn 28,1%; nói vào chỗ sai đạt 39,8% [34] | Trung bình, dữ liệu quan sát |
| Nút giải thích có sẵn nhưng không ngang hàng gợi ý | Cho sẵn lời giảng làm giảm lợi ích tự giải thích [6]; không bao giờ giải thích thì gây bực và có thể học kém hơn trước mắt [11][22] | Còn tranh cãi. Vị trí nút là suy luận |
| Giải nghĩa trả lời thẳng | Giấu đáp án ở việc bậc thấp là bất lợi [11] | Trung bình |
| Cổng mềm cho phần chưa đọc (AI-03) | Tự thử trước khi hỏi có lợi ở [13][14], không thấy khác biệt ở [15]. Không có nghiên cứu nào thử đúng cơ chế này | Còn tranh cãi. **Keishi chọn: nhắc nhẹ, vẫn hỏi được** |
| AI không viết note; chữ AI thành khối "Từ AI" | Tự ghi chú hơn chỉ dùng LLM sau 3 ngày (nhớ d = 0,44, hiểu d = 0,38); 25,6% ghi chú ở nhóm kết hợp trùng trên 70% câu chữ AI [9] | Khá mạnh |
| Không tự bật lên; về đúng dòng sau mỗi lần dùng | Lợi ích đo được của việc tránh gián đoạn nhỏ và không có ý nghĩa thống kê [27] | Suy luận: vì trải nghiệm và quyền kiểm soát |
| "Đã diễn đạt" thay cho "đã hiểu", không streak | Người đọc tự đánh giá mức hiểu kém, r ≈ 0,14 [21] | Mạnh cho tiền đề; phần streak là suy luận |
| Flow là mục tiêu trải nghiệm, không phải thước đo học | Chủ yếu là tương quan, r = 0,43, rất không đồng nhất [16] | Yếu |

## 11. Chỗ các tài liệu khác nhau và cách chốt

| Vấn đề | Khác nhau | Chốt cho bản đầu |
|---|---|---|
| Model | `03` bản 1: Qwen3.5-4B và 9B; Keishi: Bonsai 2 9B và Bolt E4B | **Theo Keishi** |
| Thao tác AI | Bản cũ của `03`, `07`: 4 thao tác; `01` mục 3A: 3 | **3**: Hỏi, Kiểm tra ý hiểu, Giải nghĩa [ĐX]. Mã AI-01 là Hỏi, AI-03 chỉ còn cổng mềm |
| Số lượt dẫn đường | `01`: 3 | **3**. Bước kiểm lộ đáp án áp cho lượt 1 và 2 |
| Phần chưa đọc | `03`: đoạn chưa đọc không bao giờ tới model | **Chỉ đúng trước khi bấm "Vẫn hỏi"**. Sau đó truy vấn mở cho riêng câu hỏi này; kết quả trả về cần mang cờ đã đọc hay chưa |
| Nhãn phản hồi | Spec v0.3 cấm "Khớp"; `01` mục 3A dùng lại | **Khớp, Chưa khớp, Không có trong đoạn này, Chưa chắc**, cộng mục Còn thiếu |
| Câu nối ý | Trước đây luôn hiện | Chỉ hiện với "Đúng với đoạn này"; các trường hợp khác mời sửa |
| Giải nghĩa | `02`, `03` chưa có thao tác riêng | Thêm, dùng chung luồng trả lời ngắn có nguồn |
| Nút khi bôi đen | `02`: 4 màu, Trích, Copy, Hỏi AI | 6 nút như PDF-07; `Ctrl+J` mở Hỏi, kèm đoạn chọn nếu có |
| Ngưỡng đã đọc | `02`: 8 giây cố định | Theo số chữ, từ 8 đến 60 giây |
| Đích của `Ctrl+Enter` | Trong note và trong bảng tìm có việc khác nhau | Giữ cả hai, tùy nơi đang focus |
| Nơi lưu index và tiến độ | `04`: `zbook.db` và `pdfs/` trong từng project | **Kho chung của app**, PDF được tham chiếu tại chỗ (mục 6) |
| Quy tắc đã đọc | `04` dẫn về `02` | Theo mục 4.6 của tài liệu này |
| Thời gian ra câu AI đầu tiên | `03`: 3 giây | 8 giây, chỉnh sau khi đo |
