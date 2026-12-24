# Gõ tiếng Việt vào cửa sổ GPUI trên GNOME Wayland

Thử ngày 24/12/2026 trên máy cloud: Ubuntu 24.04, GNOME Shell 46 không màn hình, fcitx5 5.1.7 và fcitx5-unikey, GPUI 0.3.0, editor `zorite-editor` đã fork. Phím gõ qua `org.gnome.Mutter.RemoteDesktop`, đi đúng đường của bàn phím thật.

## Hai bản vá cần có

- `gpui_platform_linux-0.3.0.patch`: GNOME gửi `wl_keyboard.leave` trước rồi mới gửi chữ chốt cuối; GPUI bỏ chữ đó vì không còn cửa sổ focus. Bản vá giao chữ cho cửa sổ mà `text_input` đang đứng. Dùng qua `[patch.crates-io]`.
- `zorite-editor-0.11.17.patch`: mỗi lần ghép dấu là một bước Undo, ghi trước chữ đầu tiên. Bản gốc ghi cả phần đang ghép vào lịch sử, nên Ctrl+Z không xóa được từ đầu tiên.

`patch -p1 -d <thư mục crate> < file.patch`

## Kết quả

| Việc | GPUI gốc | Đã vá, fcitx5 dưới 5.1.20 | Đã vá, fcitx5 có sửa của 5.1.20 |
|---|---|---|---|
| Gõ cả câu | đúng | đúng | đúng |
| Bấm chuột khi đang ghép dấu | mất từ đang gõ (bộ gõ cũ) | mất từ đang gõ | giữ từ |
| Chuyển cửa sổ khi đang ghép dấu | mất từ | mất từ | giữ từ |
| Ctrl+Z | kẹt ở từ đầu tiên | từng từ, về rỗng | từng từ, về rỗng |

fcitx5 5.1.20 đổi cách báo phần đang ghép (commit 10ca8e0c7). Ở đây tôi áp thay đổi tương đương vào bản 5.1.7, không chạy bản 5.1.20 thật. Trang gói của Fedora ghi 5.1.21 cho cả Fedora 43 và 44.

X11 và XWayland: hỏng. fcitx5 báo "Can't read xim message" rồi không gõ được dấu; ibus-unikey mất chữ cuối (zed-industries/gpui#220). Không dùng đường này.

200 câu lấy từ tài liệu của project (`cau-mau.txt`, 2.046 từ), gõ khoảng 50 phím mỗi giây với bản đã vá: đúng cả 200. Editor đã vá: 97/97 test, gồm một test mới cho Undo.

Kéo hai file từ một app GTK sang cửa sổ GPUI (`d1.sh`): nhận đủ đường dẫn, kể cả tên có dấu.

## Chạy lại

`gnome.sh <file bước>` mở GNOME Shell ẩn, `spike` là cửa sổ thử, `g7.sh` là ba phép thử lỗi, `g8.sh` gõ 200 câu trong `cau-mau-telex.txt`, `d1.sh` thử kéo thả. Đặt `APP` là đường dẫn file chạy. Các script dùng `/tmp/ime`.
