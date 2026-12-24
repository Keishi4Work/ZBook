# AI học tập: ghi chú cho người code

Cập nhật 24/12/2026, bản 2. Canvas: https://claude.ai/artifact/Trm7phTAwf8Py5WHi2Bum8#page-ai
Hành vi theo `05-product-spec.md` mục 4.5. File này chỉ ghi phần giao diện mà spec chưa nói. **[Đề xuất]** là quyết định của bản vẽ. Mã sinh: `design/src/ai.py`, `ai_prototype.py`.

## 1. Ba thao tác, hiện ở đâu

| Thao tác | Gọi từ | Hiện ở đâu | Artboard |
|---|---|---|---|
| **Hỏi** | Thanh bôi đen, hoặc `Ctrl+J`, hoặc nút "Hỏi" ở thanh dưới pane PDF | Bôi đen: thẻ neo vào đoạn. Tự gõ: thẻ bật lên từ nút, góc dưới trái pane | `ai/Ask`, `ai/Gate`, `H0` đến `H6`, `Q0` đến `Q8`, `X1`, `X2` |
| **Kiểm tra ý hiểu** | `Ctrl+Enter` hoặc nút ở thanh dưới của ghi chú (xem `note.md`), hoặc thanh bôi đen | Khối phẳng ngay dưới đoạn vừa viết. Chưa mở ghi chú thì ở trong thẻ | `ai/Check`, `K0` đến `K13` |
| **Giải nghĩa** | Thanh bôi đen | Thẻ neo vào đoạn, trả lời thẳng | `D1` |

`ai/Prototype` bấm thử được cả ba. Phản hồi trong đó là mẫu, chọn bằng luật từ khóa, không có model.

## 2. Đặt thẻ neo

Lấy cách đầu tiên vừa chỗ:
1. **Bên phải đoạn**: từ mép phải cột chữ tới mép pane còn ít nhất 320 + 24. Thẻ rộng 320 đến 360, đỉnh ngang đầu đoạn.
2. **Dưới đoạn**: cách 10, mép phải thẳng mép phải cột chữ. Không đủ chiều cao thì cuộn trang vừa đủ; đoạn nguồn vẫn phải thấy.
3. **Dính đáy pane**: pane hẹp hơn 480 (`ai/Narrow`).

- PDF hai cột: neo theo cột của đoạn, thẻ nằm dưới đoạn và rộng bằng cột, không hẹp hơn 280 (`ai/TwoCol`).
- Không bao giờ che đoạn nguồn. Thẻ cao quá phần còn lại của pane thì thân thẻ cuộn, hàng nút luôn thấy.
- Mỗi pane mở một thẻ. Mở thẻ khác thì thẻ trước thu thành chấm 24 px ở lề, bấm để mở lại đúng trạng thái cũ, không gọi model lại.
- Ngoặc lề (`z-bracket`) nằm trái đoạn nguồn khi thẻ mở, và khi có phản hồi Kiểm tra ý hiểu cho đoạn đó.
- **Esc** theo thứ tự: đóng menu, thu thẻ, bỏ chọn chữ. Vị trí cuộn không đổi, focus về PDF.
- Mở và thu dùng `move` 160 ms. Chữ hiện ngay, không chạy từng chữ.

## 3. Hỏi

Trạng thái của một thẻ, do code giữ: `luot1`, `luot2`, `khop`, `chua_khop`, `giai_thich`.

| Trạng thái | Thân thẻ | Nút | Menu "…" |
|---|---|---|---|
| `luot1` | Câu trích và chip trang, câu dẫn (chữ đậm vừa), ô viết | Gửi, Gợi ý thêm | Giải thích bước này, Đánh dấu còn vướng, Copy câu trích |
| `luot2`, đã viết | "Bạn đã viết", chỗ đúng, chỗ lệch, câu dẫn mới, ô viết | Gửi, **Giải thích bước này** | Đánh dấu còn vướng, Copy câu trích |
| `luot2`, chưa viết | Câu tách nhỏ hơn hoặc ví dụ, ô viết | Gửi, **Giải thích bước này** | như trên |
| `khop` **[Đề xuất]** | Lời người học, nhãn Khớp, câu gốc | Viết lại một câu, Bỏ qua | như trên |
| `chua_khop` **[Đề xuất]** | Lời người học, "Ý này chưa khớp với câu gốc", câu gốc | **Giải thích bước này**, Thử lại | như trên |
| `giai_thich` | "Bước này: …", lời giải thích có nguồn | Viết lại một câu, Bỏ qua | như trên |

- Chuyển trạng thái: `luot1` sang `luot2` khi gửi hoặc bấm Gợi ý thêm. Gửi ở `luot2` thì sang `khop` hoặc `chua_khop`. `giai_thich` chỉ do người học mở.
- Hai trạng thái `khop` và `chua_khop` để thẻ có điểm dừng, không hỏi mãi.
- Câu trích phải khớp chữ trên trang (dùng bước so khớp trích dẫn). Cụm trọng tâm được đánh dấu trên trang: nền `accent-soft`, gạch dưới 2 px `accent`.
- Câu trích hiện ngay khi tìm thấy, câu dẫn đến sau (`S5`).
- `Enter` gửi, `Shift+Enter` xuống dòng. Bỏ qua `Enter` khi bộ gõ đang ghép dấu. Nút Gửi chỉ thành nút chính khi đã có chữ.
- "Viết lại một câu" trích đoạn sang ghi chú và đặt con trỏ (NOTE-04). "Đánh dấu còn vướng" ghi vào PRO-05.
- Bài tập: phần giải thích có tên bước và "Giải thích bước sau", mỗi lần một bước (`X2`).
- `Ctrl+J` khi đang chọn đoạn: thẻ tự gõ mở kèm "Về đoạn đang chọn" (`Q0`). Bấm Hỏi trên thanh bôi đen thì vào thẳng `luot1`, không cần gõ.
- Câu tự gõ: câu hỏi nằm trên đầu thẻ, có bút chì để sửa. Không có lịch sử hội thoại.

**Phần chưa đọc**
- Màn nhắc do code dựng từ kết quả tìm, không chờ model. Ba nút ngang hàng nhau (`ai/Gate`).
- "Vẫn hỏi" vào `luot1` (`Q3`). "Viết phỏng đoán" rồi gửi thì vào `luot2` (`Q4`, `Q5`).
- Nguồn chưa đọc luôn có nhãn "Chưa đọc" cạnh số trang.
- "Mở trang 171" thu thẻ, nhảy trang, hiện chip "Quay lại tr. 142".

## 4. Kiểm tra ý hiểu

- Khối phản hồi **không nằm trong file .md**: lớp phủ chiếm chỗ dưới đoạn văn, không vào Undo, không tính số từ. Nhãn "Không lưu vào ghi chú" luôn hiện.
- Thứ tự: dòng trả lời (15 px, đậm), từng ý theo thứ tự người học viết, Còn thiếu, rồi nút hoặc câu nối ý.
- Mỗi ý là hai cột: **Bạn viết** và **Tài liệu**. Khối hẹp hơn 400 px hoặc trong thẻ thì xếp dọc (`K11`).
- Câu gốc luôn là chữ có chân (`font-read`) trong ngoặc kép, lời của app là Inter.
- Cụm lệch gạch chân 2 px `warning`, ở cả câu trong ghi chú lẫn cột "Bạn viết".
- "Còn thiếu" chỉ nói vị trí. Bấm chip trang thì câu đó sáng lên trên PDF.

| Dòng đầu | Artboard |
|---|---|
| Có 1 chỗ chưa khớp với tài liệu. | `ai/Check`, `K2` |
| Phần bạn nói khớp với tài liệu. Còn thiếu 1 ý. | `K3` |
| Đúng với đoạn này. | `K4` |
| Phần tài liệu có nói thì khớp. 1 ý không có trong đoạn này. | `K5` |
| Đoạn này không nói về các ý của bạn. | `K12` |
| Mình chắc 1 ý, còn 1 ý chưa chắc. | `K6` |
| Phần bạn nói khớp với tài liệu. Mình chưa chắc có thiếu ý nào không. | `K13` |
| Mình chưa đủ căn cứ để trả lời. Đây là câu gốc để bạn so. | `K7` |

**Sửa và kiểm lại**
- Bấm thì con trỏ về ghi chú và chọn sẵn đúng cụm lệch. Không có cụm lệch thì con trỏ về cuối đoạn.
- Nút đổi thành "Kiểm lại `Ctrl Enter`". Nhãn cũ giữ nguyên trong lúc sửa.
- Chỉ ý có chữ thay đổi được gửi đi kiểm. Ý đó có nhãn "Vừa kiểm lại"; ý khác giữ kết quả. Dòng đầu tính lại từ mọi ý.

**Khác**
- Chỉ "Đúng với đoạn này." mới có câu nối ý, và không có nút sửa. Trả lời câu nối ý là tùy, không có ô nhập.
- "Tôi không đồng ý" chỉ có khi còn ý Chưa khớp. Mở một dòng lý do (bỏ trống được), rồi đọc lại nguồn (`K8`).
- Gần như chép nguyên văn (`K9`): so bằng code. "Vẫn kiểm tra" để đi tiếp là **[Đề xuất]**.
- Model không đạt N13: một cờ cấu hình, dùng bố cục `K7` và bỏ dòng đầu.

## 5. Nguồn và trạng thái

- Nguồn trong PDF đang mở chỉ ghi "tr. 142". Nguồn ở file khác ghi tên ngắn: "Giáo trình · 142".
- Bấm nguồn cùng trang: đoạn sáng 700 ms rồi mờ 500 ms, không cuộn nếu đang thấy.
- Dòng trạng thái hiện trong 200 ms (N16), dùng `role="status"`, luôn có nút Dừng.

| Trạng thái | Artboard |
|---|---|
| Chưa có model, đang tải, đang khởi động | `S1`, `S2`, `S3` |
| Đang tìm nguồn, đang soạn câu dẫn | `S4`, `S5` |
| Lời dẫn không khớp nguồn sau một lần thử lại | `S6` |
| Thiếu VRAM, AI dừng nhiều lần | `S7`, `S8` |
| Trang chưa OCR, người dùng tắt AI | `S9`, `S10` |

- Các trạng thái này thay **thân thẻ**, không mở hộp thoại. Chữ người học đã gõ luôn được giữ.
- `S1`: dung lượng và mức vừa GPU lấy từ số Keishi đo. App cần đọc VRAM thật rồi mới ghi "Nên dùng".
- Tắt AI: bỏ ba nút AI trên thanh bôi đen, nút Hỏi ở thanh dưới, chấm ở lề và nút kiểm tra ở ghi chú.
- Chép từ thẻ rồi dán vào ghi chú thì thành khối "Từ AI", xem `note/FromAI` và `07-architecture.md`.

## 6. Chưa kiểm chứng

- Lời văn trong artboard là mẫu viết tay, không phải đầu ra của Bonsai hay Bolt. Khó nhất với model nhỏ: câu dẫn của Hỏi và câu "vì sao lệch".
- Chọn đúng cụm lệch cần model trả về cụm trích nguyên văn từ lời người học; code phải so khớp trước khi gạch chân. Không khớp thì gạch cả ý.
- Khối phản hồi chiếm chỗ giữa văn bản phụ thuộc khả năng chèn khối của editor chọn ở `04`. Không làm được thì dùng thẻ như `K11`.
