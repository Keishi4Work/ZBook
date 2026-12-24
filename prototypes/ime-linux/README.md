# Gõ tiếng Việt tự động trên GNOME, app đối chứng

`gnome-wayland.sh` mở GNOME Shell không màn hình, chạy fcitx5 với Unikey, gõ một câu Telex rồi so chữ nhận được. Không cần GPU hay màn hình. Dùng để biết lỗi nằm ở app hay ở môi trường: app GTK 4 đối chứng đúng mà app của mình sai thì lỗi ở app.

Phép thử đầy đủ với cửa sổ GPUI (200 câu, đổi cửa sổ, Undo) và hai bản vá bắt buộc: `../linux-ime-gpui/`.

```
sudo apt-get install -y --no-install-recommends gnome-shell fcitx5 fcitx5-unikey python3-dbus python3-gi gir1.2-gtk-4.0 mesa-vulkan-drivers
./gnome-wayland.sh              # app GTK 4 đối chứng
./gnome-wayland.sh ./spikes     # app phải ghi chữ trong editor ra $ZBOOK_IME_OUT khi nhận Enter
```

Python khác bản của hệ thống thì đặt `ZBOOK_IME_PYTHON=/usr/bin/python3.12`. Xem lỗi của GNOME Shell bằng `ZBOOK_IME_LOG=/tmp/shell.log`.

Đã chạy đúng ngày 24/12/2026 trên Ubuntu 24.04 (GNOME Shell 46.0, fcitx5 5.1.7). Chưa chạy trên Fedora.
