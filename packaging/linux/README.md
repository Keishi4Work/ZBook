# Đóng gói cho Linux

| File | Việc |
|---|---|
| `package.sh` | Binary đã build thành `.rpm` (chỉ `zbook`) và AppImage (`zbook`, `spikes`) |
| `test-fedora.sh` | Trong container Fedora dùng một lần: cài và gỡ `.rpm`, kiểm `zbook://`, chạy và gõ tiếng Việt vào `spikes`. Chưa mở cửa sổ `zbook` |
| `zbook.spec` | Gói `.rpm`: file, phụ thuộc, đăng ký `zbook://` |
| `AppRun` | Lệnh chạy trong AppImage, kèm `--install-desktop` và `--remove-desktop` |
| `*.desktop`, `icons/` | Mục trong menu và icon. Icon là bản tạm, Keishi chưa duyệt |

Trên máy build Ubuntu: `package.sh`, rồi `prototypes/ime-linux/gnome-wayland.sh <file AppImage>` để mở và gõ thử trong GNOME Shell không màn hình.

Job **Gói cài Linux** (`.github/workflows/package-linux.yml`) build, đóng gói, rồi thử trên Fedora. Chỉ chạy khi bấm tay ở tab Actions, dành cho bản gửi Keishi; gói nằm trong mục Artifacts của lần chạy, tên `zbook-linux`.

## Người dùng cài thế nào

```
sudo dnf install ./zbook-0.1.0-1.x86_64.rpm      # cập nhật cũng bằng lệnh này
sudo dnf remove zbook                            # ghi chú và dữ liệu còn nguyên
```

AppImage không cần cài: `chmod +x Zbook-*.AppImage` rồi chạy. Muốn đọc được bản quét thì cần `sudo dnf install tesseract tesseract-langpack-vie`; bản `.rpm` tự kéo theo. Muốn có trong menu và mở được link `zbook://` thì chạy thêm với `--install-desktop`; đổi chỗ file thì chạy lại lệnh đó.

## App phải theo

- **app_id** của cửa sổ là `io.github.keishi4work.Zbook` (`spikes`: `io.github.keishi4work.ZbookSpikes`), trùng tên file `.desktop`. Lệch thì GNOME trên Wayland không hiện icon.
- **File đi kèm** nằm ở `runtime/` cạnh binary, đúng thứ tự tìm của `zbook-pdf::runtime`. Binary thật ở `lib/zbook/zbook`, `bin/zbook` là symlink. PDFium do `package.sh` tải và kiểm SHA-256; llama.cpp chưa đóng.
- **Tiến trình con** mở bằng `current_exe()`. Không dựa vào `argv[0]`.
- **Link** `zbook://…` tới qua tham số đầu tiên. App đang mở thì tiến trình mới phải chuyển link sang đó rồi thoát.
- Không ghi gì cạnh binary: `/usr` và AppImage đều chỉ đọc.

## Lý do vài lựa chọn

- Build trên Ubuntu 22.04 (glibc 2.35), để chạy được trên bản phân phối cũ hơn Fedora mới.
- Tesseract là `Recommends`: `dnf` tự cài kèm, nhưng thiếu nó thì app vẫn cài và chạy được.
- AppImage không đặt `LD_LIBRARY_PATH`, vì Tesseract của hệ thống sẽ nạp nhầm thư viện. Ba thư viện `xkb` đi kèm được tìm bằng RPATH.
- `.rpm` chưa ký, nên chỉ cài từ file tải về, chưa có kho để `dnf upgrade` tự cập nhật.
- Đường dẫn AppImage có dấu `%` thì GNOME không mở được link.
