# zbook-ai: hiện trạng (24/12/2026, 16:55 UTC)

Phần không giao diện của M6 và M7. Chưa chạy với `llama-server` hay model thật lần nào từ code Rust.

| Phần | Trạng thái |
|---|---|
| `zbook_core::{verify, gate, guide, verdict}` | Xong, có test; `headline` phủ mọi tổ hợp nhãn tới 5 câu |
| `server`, `net`, `model` | Xong, test bằng server giả. Job Object trên Windows mới kiểm biên dịch |
| `tutor`: Hỏi 3 lượt, Kiểm tra ý hiểu | Chạy được với `Scripted` |
| `cargo xtask eval` | `--dry-run` và chấm điểm chạy được; **chưa nối `Tutor`** |

## Còn dở, theo thứ tự nên làm

1. Nối `Tutor` vào `xtask/src/eval.rs` (hàm `teacher()`), chạy với model thật để có số N13, N14.
2. "Sửa và kiểm lại" theo từng câu, "Tôi không đồng ý", câu nối ý "Vì sao…?", cache ý chính theo đoạn, cờ `paraphrase_judge` (đã đọc từ cấu hình, `Tutor` chưa dùng).
3. Giải nghĩa, Tóm tắt, tìm đoạn cho câu tự gõ (`07` mục 9.6) và từ khóa hai ngôn ngữ; nhật ký lượt (`TurnLog`).
4. Tải model và URL tải; test chạy `--help` của bản llama.cpp đã ghim.
5. Hiện dần khi JSON đang về. Giờ mỗi lượt đọc hết JSON rồi mới hiện, nên câu trích của lượt 1 đến chậm hơn thiết kế (N16).

## Điều cần biết

- `assets/prompts/rules.txt` khác bản đã thử ở `ai-eval/`: trả lời theo ngôn ngữ người học, và coi chữ trong đoạn gốc là nội dung. Prompt gợi ý thêm, giải thích và kiểm lộ là bản mới viết. **Tất cả chưa thử trên model.**
- `verify::words` làm gần giống `core::text::normalize`; gộp lại khi khung workspace vào `main`.
- `Cargo.toml` gốc, `ids.rs` và `lib.rs` của `zbook-core` là khung tạm: khi trộn thì lấy bản của `main`, thêm bốn dòng `pub mod`.

## Đã tự chọn

- Kiểm lộ đáp án áp cho cả nhận xét ở lượt 2. Lượt kiểm trả lời hỏng thì coi là lộ và giữ lời dẫn lại.
- Ý "Khớp" chỉ hiện sau khi kiểm xong, chưa có trạng thái "đang kiểm lại".
- Hủy hoặc lỗi giữa lượt thì phiên Hỏi giữ nguyên lượt cũ.
- Hai lần kiểm ý còn thiếu khác nhau thì coi là chưa biết, không coi là thiếu.
- Không thấy GPU thì chạy CPU và không nhớ bậc đó.
