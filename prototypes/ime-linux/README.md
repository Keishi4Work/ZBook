# Gõ tiếng Việt tự động trên Linux

Hai script mở một desktop ảo, chạy fcitx5 với Unikey, gõ Telex rồi so chữ nhận được. Dùng cho S1 và cho 200 câu của N20 trên CI Ubuntu, không cần GPU hay màn hình.

| Script | Đường đi của chữ | Vai trò |
|---|---|---|
| `gnome-wayland.sh` | App, `text-input-v3`, GNOME Shell, giao diện IBus của fcitx5, Unikey | **Chính.** Keishi dùng Fedora, GNOME, fcitx5-unikey |
| `x11.sh` | App, XIM, fcitx5, Unikey | Phụ: XWayland và desktop X11 |

```
sudo apt-get install -y --no-install-recommends gnome-shell fcitx5 fcitx5-unikey python3-dbus python3-gi gir1.2-gtk-4.0 \
  xdotool xvfb openbox xterm dbus-x11 mesa-vulkan-drivers
./gnome-wayland.sh              # đối chứng với một app GTK 4
./gnome-wayland.sh ./spikes     # app phải ghi chữ trong editor ra $ZBOOK_IME_OUT khi nhận Enter
```

Python khác bản của hệ thống thì đặt `ZBOOK_IME_PYTHON=/usr/bin/python3.12`. Xem lỗi của GNOME Shell bằng `ZBOOK_IME_LOG=/tmp/shell.log`.

**Đã chạy** ngày 24/12/2026 trên Ubuntu 24.04 (GNOME Shell 46.0, fcitx5 5.1.7): cả hai script với app đối chứng đều ra đúng cả câu. Tức là GNOME trên Wayland có chuyển chữ của fcitx5 tới app chỉ dùng `text-input-v3`, không cần `GTK_IM_MODULE`.

**Chưa chạy** với cửa sổ GPUI, và chưa chạy trên Fedora, nơi GNOME Shell mới hơn. Chế độ gửi Backspace của `fcitx5-lotus` cũng chưa phủ.
