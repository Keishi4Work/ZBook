# Tiến độ build

Phiên build cập nhật file này cuối mỗi mốc, và mỗi khi tự chọn một điều tài liệu chưa nói.

**Đang ở:** chưa bắt đầu. Việc kế tiếp: M0 trong `09-build-plan.md`.

## Mốc

| Mốc | Trạng thái | PR | Ghi chú |
|---|---|---|---|
| M0 | Đang làm | [5](https://github.com/Keishi4Work/ZBook/pull/5) | App thử gõ `spikes/`. Phần còn lại ở PR khác |
| M8 | Làm trước phần gói Linux | [5](https://github.com/Keishi4Work/ZBook/pull/5) | Job "Gói cài Linux". Thử lại khi có app `zbook` thật; giấy phép bên thứ ba và Windows chưa làm |

## Tiêu chí

Trạng thái: `đạt` (kèm số đo và máy đo), `chờ đo`, `chưa đạt`.

| Mã | Trạng thái | Số đo | Máy |
|---|---|---|---|

## Đã tự chọn

| Ngày | Chỗ tài liệu chưa nói | Đã chọn | Lý do |
|---|---|---|---|
| 24/12/2026 | Tên app_id | `io.github.keishi4work.Zbook`, app thử gõ `…ZbookSpikes` | Trùng tên file `.desktop`, GNOME mới hiện icon |
| 24/12/2026 | Chỗ đặt PDFium, llama.cpp khi cài | `<thư mục chứa binary>/../lib/zbook` | Giống nhau trong `.rpm` và AppImage |
| 24/12/2026 | Icon app | Bản tạm: hai trang cạnh nhau, một dòng tô vàng | Chưa có thiết kế, Keishi chưa duyệt |
| 24/12/2026 | Chỗ lưu kết quả thử gõ | Thư mục Tải về, không phải `spikes/out/` | AppImage không chạy trong repo |
| 24/12/2026 | Màu và cỡ chữ của `spikes/` | Ghi thẳng trong mã | App thử, bỏ sau M0 |
| 24/12/2026 | Khi nào chạy job "Gói cài Linux" | Bấm tay, hoặc PR sửa phần đóng gói | Mỗi lần 11 phút. Phép thử gõ cho mỗi lần sửa editor (M0) vẫn phải có trong CI chính |
