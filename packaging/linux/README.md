# Đóng gói cho Linux

| File | Việc |
|---|---|
| `package.sh` | Binary đã build thành `.rpm` (chỉ `zbook`) và AppImage (`zbook`, `spikes`) |
| `test-fedora.sh` | Trong container Fedora dùng một lần: cài và gỡ `.rpm`, kiểm `zbook://`, mở `zbook` rồi đọc một PDF, gõ tiếng Việt vào `spikes` |
| `check-pdf.py` | Kiểm app đang chạy đã trích được chữ từ PDF |
| `audiocpp.sh` | Dựng `libaudiocpp.so` từ đúng commit đã thử, giữ trong cache |
| `zbook.spec` | Gói `.rpm`: file, phụ thuộc, đăng ký `zbook://` |
| `AppRun` | Lệnh chạy trong AppImage, kèm `--install-desktop` và `--remove-desktop` |
| `*.desktop`, `icons/` | Mục trong menu và icon. Icon là bản tạm, Keishi chưa duyệt |

Trên máy build Ubuntu: `package.sh`, rồi thử trong GNOME Shell không màn hình:

```
prototypes/ime-linux/gnome-wayland.sh dist/Zbook-spikes-*.AppImage       # gõ tiếng Việt
ZBOOK_IME_OPEN_ONLY=io.github.keishi4work.Zbook ZBOOK_IME_THEN=$PWD/packaging/linux/check-pdf.py \
    prototypes/ime-linux/gnome-wayland.sh dist/Zbook-0*.AppImage <thư mục có PDF>
```

Job **Gói cài Linux** (`.github/workflows/package-linux.yml`) build, đóng gói, rồi thử trên Fedora. Chỉ chạy khi bấm tay ở tab Actions, dành cho bản gửi Keishi; gói nằm trong mục Artifacts của lần chạy, tên `zbook-linux`.

Trước khi bấm, thử ở máy: `xtask ci` không đụng tới `spikes/`, nên đổi `vendor/` mà quên app thử gõ thì job hỏng ngay bước đầu.

```
(cd spikes && cargo check --locked --all-targets)
cargo build --release --locked -p zbook && packaging/linux/package.sh zbook target/release/zbook
```

## Người dùng cài thế nào

```
sudo dnf install ./zbook-0.1.0-1.x86_64.rpm      # cập nhật cũng bằng lệnh này
sudo dnf remove zbook                            # ghi chú và dữ liệu còn nguyên
```

AppImage không cần cài: `chmod +x Zbook-*.AppImage` rồi chạy. Muốn đọc được bản quét thì cần `sudo dnf install tesseract tesseract-langpack-vie tesseract-langpack-eng`; bản `.rpm` tự kéo theo. Muốn có trong menu và mở được link `zbook://` thì chạy thêm với `--install-desktop`; đổi chỗ file thì chạy lại lệnh đó.

## App phải theo

- **app_id** của cửa sổ là `io.github.keishi4work.Zbook` (`spikes`: `io.github.keishi4work.ZbookSpikes`), trùng tên file `.desktop`. Lệch thì GNOME trên Wayland không hiện icon.
- **File đi kèm** nằm ở `runtime/` cạnh binary, đúng thứ tự tìm của `zbook-pdf::runtime`. Binary thật ở `lib/zbook/zbook`, `bin/zbook` là symlink. PDFium và llama.cpp (bản Vulkan, chỉ `llama-server` và thư viện nó nạp) do `package.sh` tải và kiểm SHA-256, ONNX Runtime cũng vậy. Thư viện giọng đọc không có bản dựng sẵn đúng ý nên `audiocpp.sh` tự dựng. File model không đóng kèm.
- **Tiến trình con** mở bằng `current_exe()`. Không dựa vào `argv[0]`.
- **Link** `zbook://…` tới qua tham số đầu tiên. App đang mở thì tiến trình mới phải chuyển link sang đó rồi thoát.
- Không ghi gì cạnh binary: `/usr` và AppImage đều chỉ đọc.

## Lý do vài lựa chọn

- Build trên Ubuntu 22.04 (glibc 2.35), để chạy được trên bản phân phối cũ hơn Fedora mới.
- Tesseract là `Recommends`: `dnf` tự cài kèm, nhưng thiếu nó thì app vẫn cài và chạy được.
- AppImage không đặt `LD_LIBRARY_PATH`, vì Tesseract của hệ thống sẽ nạp nhầm thư viện. Ba thư viện `xkb` đi kèm được tìm bằng RPATH.
- `.rpm` chưa ký, nên chỉ cài từ file tải về, chưa có kho để `dnf upgrade` tự cập nhật.
- Đường dẫn AppImage có dấu `%` thì GNOME không mở được link.
