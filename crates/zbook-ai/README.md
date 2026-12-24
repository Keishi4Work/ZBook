# zbook-ai

Phần AI không giao diện: chạy `llama-server`, và `Tutor` với bốn việc Hỏi, Kiểm tra ý hiểu, Giải nghĩa, Tóm tắt. Không phụ thuộc `gpui`. Test chạy bằng model kịch bản (`Scripted`) và server giả, không cần tải model.

## Dùng từ giao diện

| Việc | Gọi |
|---|---|
| Hỏi bằng câu tự gõ | `Tutor::open` → `Ready`, `Unread` ("Bạn chưa đọc phần này", nút "Vẫn hỏi" gọi lại với `ReadScope` rộng hơn) hoặc `NotFound`; rồi `Tutor::ask` với `AskEvent` |
| Kiểm tra ý hiểu | `CheckSession::new` rồi `Tutor::check`. Gọi lại `check` với bài đã sửa thì chỉ câu đổi mới được đối chiếu lại |
| "Tôi không đồng ý" | `Tutor::dispute(session, câu, lý do)` |
| Giải nghĩa, Tóm tắt | `Tutor::define`, `Tutor::summarize` |

Mỗi lượt là một luồng `TurnEvent`, luôn kết thúc bằng `Done(Outcome)`. Bỏ luồng giữa chừng là hủy lượt, phiên giữ trạng thái cũ. Lượt cũ về muộn hơn lượt mới thì nhận `Superseded` và không ghi đè gì.

## Do code giữ, không giao cho prompt

- Lượt 1 và 2 chỉ dẫn. Model tự giải bài ở một lượt gọi riêng, rồi một lượt khác xem lời dẫn có nói ra đáp án không; lộ thì sinh lại một lần, vẫn lộ thì chỉ hiện câu gốc.
- Model chỉ trỏ số câu (`s1`, `h1`); chữ trích lấy từ tài liệu.
- Dòng kết luận do `verdict::headline` ghép từ nhãn từng câu.
- "Lệch" mà lời giải thích hỏng thì vẫn là lệch. Hai lần nhận xét trái nhau thì không khen.
- Câu chỉ xin đáp án không được coi là một lời thử đúng.

## Đã tự chọn

- Lượt kiểm lộ trả lời hỏng thì coi là lộ và giữ lời dẫn lại.
- Lời khen ý người học tự viết chỉ so bằng code, vì model hay coi "bạn đúng" là lộ đáp án.
- Khiếu nại xong rồi "Kiểm lại": câu đó được đối chiếu lại mà không đưa lý do của người học cho model; hai lần khác nhau thì thành "Chưa chắc".
- Quá 8 câu thì các câu sau không được đối chiếu và dòng kết luận nói rõ, không bao giờ "Đúng với đoạn này".
- Hai lần kiểm ý còn thiếu khác nhau thì coi là chưa biết, không coi là thiếu.
- Không thấy GPU thì chạy CPU và không nhớ bậc đó.

## Chưa có

- `PassageSource` trên tìm kiếm của `zbook-store`; hiện chỉ có bản tạm trong `xtask`.
- Tải model (URL, tải tiếp khi đứt) và nhật ký lượt (`TurnLog`).
- Hiện dần khi JSON đang về: mỗi lượt gọi đọc hết JSON rồi mới hiện, nên câu trích đầu tiên chậm hơn thiết kế (N16).
- Chạy trên Windows thật: Job Object mới kiểm biên dịch.

## Đo

`cargo xtask eval`, xem `eval/README.md`. Kết quả gần nhất ở `docs/STATUS.md`.
