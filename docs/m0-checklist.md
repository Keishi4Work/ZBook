# Phiếu thử M0 cho Keishi

Khoảng 20 phút, trên máy Legion. Phiên build phải chuẩn bị xong mọi thứ dưới đây trước khi nhờ.

**Chuẩn bị sẵn**
- `spikes.exe` chạy được bằng một cú bấm, không cần quyền admin.
- Mỗi câu mẫu hiện sẵn trên màn hình; Keishi gõ lại, app tự so và báo đúng hay sai. Keishi không phải tự soát.
- Nút "Lưu kết quả" ghi `spikes/out/s1-<giờ>.json`: chuỗi sự kiện phím Windows nhận được, chữ trong editor sau mỗi phím, bộ gõ đang chọn. Nhờ vậy một lần thử là đủ để tìm lỗi.

## Phần 1. Gõ tiếng Việt (S1), cần Keishi

Làm với từng bộ gõ Keishi có dùng. Unikey Telex là bắt buộc; Unikey VNI, EVKey và Telex của Windows nếu có.

| # | Việc | Ô editor | Ô đối chứng |
|---|---|---|---|
| 1 | Gõ nhanh: "Tiếng Việt nghiêng ngả, đường xuyên Trường Sơn" | | |
| 2 | Cùng câu đó, giữa một cụm **đậm** có sẵn | | (bỏ) |
| 3 | Cùng câu đó, trong tiêu đề và trong chữ của một liên kết | | (bỏ) |
| 4 | Chèn "kỳ vọng" vào giữa dòng có chữ hai bên | | |
| 5 | Đầu dòng trống, cuối dòng, ngay sau dấu chấm | | |
| 6 | Gõ `tieengs`, bấm ngay sang ô kia khi chưa cách, rồi quay lại | | |
| 7 | Gõ sai, xóa bằng Backspace, gõ lại dấu | | |
| 8 | `Ctrl+Z` vài lần sau khi gõ một câu | | |
| 9 | Gõ tự do hai phút như lúc ghi note thật | | |

Đạt khi không mất dấu, không lặp chữ, con trỏ không nhảy. Dòng 9 là cảm nhận của Keishi: có thấy trễ hay giật không?

## Phần 2. Máy tự đo (S2, S3, S4)

Phiên build tự chạy nếu nó đang ở trên máy Legion. Nếu không, Keishi chạy một lệnh:

```
cargo xtask m0 --bonsai <đường dẫn file Bonsai> --bolt <đường dẫn file Bolt>
```

Lệnh tự đo và ghi `spikes/out/m0.json`:
- Tên và VRAM của từng GPU, card nào đang vẽ giao diện, card nào chạy model.
- Với mỗi model, bản Vulkan và CUDA: thời gian nạp, tốc độ đọc prompt, tốc độ sinh, VRAM, thời gian tới câu đầu với prompt 1.700 token, số token phải đọc lại ở câu thứ hai.
- Tỉ lệ khung hình trên 33 ms khi cuộn 2 PDF trong lúc model trả lời.
- Thời gian vẽ sau một phím trong note 5.000 dòng.

Đóng game và trình duyệt trước khi đo. Cắm sạc.
