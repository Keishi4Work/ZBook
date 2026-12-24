# Gõ tiếng Việt tự động trên Linux

`run.sh` mở một màn hình X11 ảo, chạy fcitx5 với Unikey, gõ Telex bằng `xdotool` rồi so chữ nhận được. Dùng nó cho S1 và cho 200 câu của N20 trên CI Ubuntu.

```
sudo apt-get install -y --no-install-recommends fcitx5 fcitx5-unikey xdotool xvfb openbox xterm dbus-x11
./run.sh                 # đối chứng với xterm
./run.sh ./spikes        # app phải ghi chữ trong editor ra $ZBOOK_IME_OUT khi nhận Enter
```

**Đã chạy** ngày 24/12/2026 trên Ubuntu 24.04, fcitx5 5.1.7, với `xterm`: ra đúng cả câu.
**Chưa chạy** với cửa sổ GPUI. GPUI cần Vulkan; trên CI cài `mesa-vulkan-drivers` để có driver phần mềm.

Phủ được: X11 qua XIM, kiểu ghép dấu có gạch chân (marked text). Không phủ: Wayland, và chế độ gửi Backspace của `fcitx5-lotus`. Hai phần đó gõ tay theo `docs/m0-checklist.md`.
