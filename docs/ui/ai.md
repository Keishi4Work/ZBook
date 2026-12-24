# AI học tập: ghi chú cho người code

Cập nhật 24/12/2026. Canvas: https://claude.ai/artifact/Trm7phTAwf8Py5WHi2Bum8#page-ai
Hành vi theo `05-product-spec.md` mục 4.5. File này chỉ ghi phần giao diện mà spec chưa nói. Mã sinh: `design/src/ai.py`, `ai_prototype.py`.

## 1. Ba nơi AI xuất hiện

| Thao tác | Gọi từ | Hiện ở đâu | Artboard |
|---|---|---|---|
| Giải nghĩa, Gỡ khó | Thanh bôi đen | Thẻ neo vào đoạn trong PDF | `ai/Unstick`, `U0` đến `U4`, `D1` |
| Kiểm tra ý hiểu | `Ctrl+Enter`, hoặc nút ở thanh dưới của ghi chú (xem `note.md`), hoặc thanh bôi đen | Khối phẳng ngay dưới đoạn vừa viết | `ai/Check`, `K0` đến `K6` |
| Hỏi nhanh | `Ctrl+J`, hoặc nút "Hỏi nhanh" ở thanh dưới của pane PDF | Thẻ bật lên từ nút đó, góc dưới trái pane | `ai/Gate`, `Q0` đến `Q7` |

`ai/Prototype` bấm thử được cả bốn. Phản hồi trong đó là mẫu, chọn bằng từ khóa.

## 2. Đặt thẻ neo

Tính theo thứ tự, lấy cách đầu tiên vừa chỗ:
1. **Bên phải đoạn**: từ mép phải cột chữ tới mép pane còn ít nhất 320 + 24. Thẻ rộng 320 đến 360, đỉnh ngang đầu đoạn.
2. **Dưới đoạn**: cách 10, mép phải thẳng mép phải cột chữ. Không đủ chiều cao thì cuộn trang vừa đủ, đoạn nguồn vẫn phải thấy.
3. **Dính đáy pane**: pane hẹp hơn 480. Thẻ rộng bằng pane, bỏ bo góc (`ai/Narrow`).

- Không bao giờ che đoạn nguồn. Thẻ cao tối đa 50% pane, thân thẻ cuộn. Kéo được bằng thanh đầu thẻ.
- Thẻ cuộn theo trang. Mỗi pane mở một thẻ; mở thẻ khác thì thẻ trước thu thành chấm.
- Ngoặc lề (`z-bracket`) nằm trái đoạn nguồn khi thẻ mở, và khi có phản hồi Kiểm tra ý hiểu cho đoạn đó.
- **Chấm ở lề**: 24 px, icon của thao tác, nằm ngoài ngoặc lề. Bấm để mở lại đúng trạng thái cũ, không gọi model lại.
- **Esc** theo thứ tự: thu thẻ, rồi bỏ chọn chữ. Vị trí cuộn không đổi, focus về PDF.
- Mở và thu dùng `move` 160 ms. Chữ bên trong hiện ngay, không chạy từng chữ.

## 3. Gỡ khó

- Bậc 1 đánh dấu thẳng lên trang: nền `accent-soft`, gạch dưới 2 px `accent`, đúng cụm model chỉ ra. Cụm phải khớp chữ trên trang (dùng lại bước so khớp trích dẫn). Không khớp thì trích nguyên cụm trong thẻ.
- "Giải thích luôn" có ở bậc 1 và 2, luôn là nút thứ hai, không hỏi lại.
- Bậc 2: `Enter` gửi, `Shift+Enter` xuống dòng. Nút Gửi chỉ thành nút chính khi đã có chữ. Bỏ qua `Enter` khi bộ gõ đang ghép dấu.
- Bậc 3 đặt câu người học đã viết phía trên lời giải thích, không nhận xét đúng sai.
- "Viết lại một câu" trích đoạn sang ghi chú và đặt con trỏ (cùng đường với NOTE-04). "Còn vướng" là nút bật tắt, ghi vào PRO-05.
- Bài tập: bậc 3 có tên bước và nút "Bước tiếp theo", mỗi lần một bước (`ai/X2`). Đây là giả định Q4 của spec.

## 4. Kiểm tra ý hiểu

- Khối phản hồi **không nằm trong file .md**. Trong editor nó là lớp phủ chiếm chỗ dưới đoạn văn, không chọn được bằng con trỏ, không vào Undo, không tính vào số từ.
- Nhãn "Không lưu vào ghi chú" luôn hiện ở đầu khối.
- Thứ tự cố định: Đã có, Còn thiếu, Cần xem lại, câu nối ý. Nhóm rỗng thì ẩn.
- Câu gốc luôn là chữ có chân (`font-read`) trong ngoặc kép. Lời của app là Inter. Nhìn font là biết ai nói.
- Cụm bị "Cần xem lại" gạch chân 2 px `warning` ngay trong câu của người học. Sửa cụm đó thì gạch chân mất, khối giữ nguyên tới lần kiểm sau.
- "Còn thiếu" nói vị trí ("nửa sau của câu gốc"), không nói hộ nội dung.
- "Các ý chính của đoạn gốc đều đã có" chỉ hiện khi hai lần kiểm khớp nhau.
- Chép gần nguyên văn (`K3`): so bằng code, có "Vẫn kiểm tra" để đi tiếp. Nút này là đề xuất thêm so với spec.
- "Tôi không đồng ý" mở một dòng nhập lý do (bỏ trống được), rồi đọc lại nguồn. `K4` là khi giữ ý; khi đổi ý thì mục đó chuyển nhóm.
- `K5` là đường lùi khi model không đạt N13: một cờ cấu hình, cùng khối, không có nhãn nhận xét.

## 5. Hỏi nhanh

- Không có lịch sử hội thoại trong thẻ. Mỗi lần một câu hỏi, bút chì để sửa và hỏi lại. Danh sách "Gần đây" chỉ có ở bản chạy thử, thuộc AI-06 (P1).
- Có đoạn đang chọn thì đoạn đó hiện phía trên ô nhập (`Q0`).
- Màn nhắc phần chưa đọc do code dựng từ kết quả tìm, hiện ngay, không chờ model. Ba nút ngang hàng nhau, "Vẫn hỏi" không bị làm mờ.
- Nguồn chưa đọc có nhãn "Chưa đọc" cạnh số trang, kể cả sau khi đã trả lời.
- "Mở trang 188" thu thẻ, nhảy trang, hiện chip "Quay lại tr. 142".
- Không có nguồn: nêu cả số trang chưa nhận dạng xong, để người học biết kết quả có thể thiếu.

## 6. Nguồn và trạng thái

- Nguồn trong PDF đang mở chỉ ghi "tr. 142". Nguồn ở file khác ghi tên ngắn: "Giáo trình · 142".
- Bấm nguồn cùng trang: đoạn sáng 700 ms rồi mờ 500 ms, không cuộn nếu đang thấy.
- Câu nào qua kiểm tra trích dẫn mới hiện. Trong lúc chờ có một dòng trạng thái và nút Dừng; dừng thì giữ các câu đã hiện.
- Dòng trạng thái phải hiện trong 200 ms (N16) và dùng `role="status"`.

| Trạng thái | Artboard |
|---|---|
| Chưa có model, đang tải, đang khởi động | `S1`, `S2`, `S3` |
| Đang tìm nguồn, đang trả lời | `S4`, `S5` |
| Không khớp nguồn sau một lần thử lại | `S6` |
| Thiếu VRAM, AI dừng nhiều lần | `S7`, `S8` |
| Trang chưa OCR, người dùng tắt AI | `S9`, `S10` |

- Các trạng thái này thay **thân thẻ**, không mở hộp thoại. Chữ người học đã gõ luôn được giữ.
- `S1`: dung lượng và mức vừa GPU lấy từ số Keishi đo. App cần đọc VRAM thật rồi mới ghi "Nên dùng".
- Tắt AI: bỏ ba nút AI trên thanh bôi đen, nút Hỏi nhanh, chấm ở lề và nút kiểm tra ở thanh dưới của ghi chú.

## 7. Chữ của AI vào ghi chú

Chép từ thẻ rồi dán vào ghi chú thì thành khối "Từ AI", có nguồn và dòng mời viết lại. Hình ở `note/FromAI`, cú pháp `> [!ai] Từ AI` theo `07-architecture.md`.

## 8. Chưa kiểm chứng

- Thẻ nằm cạnh đoạn chưa thử với PDF hai cột. Cột trái sẽ rơi vào cách 2 (dưới đoạn), nên cần thử thật.
- Khối phản hồi chiếm chỗ giữa văn bản phụ thuộc khả năng chèn khối của editor được chọn ở `04`. Không làm được thì dùng thẻ neo cạnh đoạn, nội dung giữ nguyên.
- Lời văn trong artboard là mẫu viết tay, không phải đầu ra của Bonsai hay Bolt.
