# Bộ cài cho Windows

Dựng ngay trên Linux, không cần máy Windows hay GitHub Actions:

```
RELEASE=14 packaging/windows/package.sh      # dist/Zbook-0.1.0-14-windows-x64-setup.exe
```

| File | Việc |
|---|---|
| `package.sh` | Build `zbook.exe`, tải các phần đi kèm đã ghim SHA-256, xếp thư mục, gọi NSIS |
| `shaders.sh`, `hlslc.c` | Biên dịch shader của GPUI. GPUI đòi `fxc.exe`, ở đây gọi thẳng `d3dcompiler_47.dll` của Microsoft bằng Wine |
| `mingw-cc.sh` | GCC của MinGW, thêm một cờ riêng cho thư viện nén AAC |
| `vulkan-shim.c` | Để thư viện giọng đọc nạp được cả trên máy không có driver Vulkan |
| `ggml-pool.patch` | Giữ luồng tính giữa các lần chạy của ggml, chỉ áp cho bản Windows của thư viện giọng đọc |
| `zbook.nsi` | Bộ cài: theo người dùng, không cần quyền admin, đăng ký `zbook://` |
| `zbook.rc`, `zbook.ico` | Icon và phiên bản của file exe. Icon sinh từ `../linux/icons/` |

Thư viện giọng đọc do `../linux/audiocpp.sh <thư mục> windows` dựng, lần đầu mất khoảng 15 phút.

## Cài và gỡ

- Mặc định vào `%LOCALAPPDATA%\Programs\Zbook`. Tên người dùng Windows có chữ ngoài ASCII thì gợi ý `C:\Zbook`: Tesseract 5.5.6 dừng với lỗi khi đường dẫn của nó có chữ mà bảng mã của máy không ghi được.
- Cài đè lên bản cũ được. Zbook đang mở thì bộ cài nhắc đóng trước.
- Gỡ thì giữ nguyên dữ liệu ở `%LOCALAPPDATA%\Zbook` và `%APPDATA%\Zbook`, cùng các thư mục project.
- Cài im lặng: thêm `/S`.
- Bộ cài chưa ký số, nên SmartScreen hỏi lần đầu.

## Cạm bẫy

- MinGW không căn ngăn xếp theo 32 byte nên lệnh AVX đòi căn lề làm sập tiến trình: `audiocpp.sh` đã thêm cờ tránh.
- OpenMP của MinGW làm giọng đọc chậm khoảng 6 lần, nên bản Windows tắt OpenMP trong ggml. Tắt mà không giữ luồng lại thì vẫn chậm, vì mỗi giây có vài trăm lần tính nhỏ.
- llama.cpp và ONNX Runtime cần thư viện C++ của Microsoft (`msvcp140.dll`, `vcruntime140.dll`…). Bản đó phải mới bằng hoặc hơn bản đã build ra chúng, nên đừng thay bằng bản cũ.
- Wine 9 của Ubuntu 24.04 đủ để chạy test và bộ cài, nhưng không mở được giao diện: thiếu `icuuc.dll` và phần liệt kê font (`GetFontSet`) mà GPUI dùng. Bộ cài NSIS là chương trình 32 bit, cần thêm `wine32:i386`.
- Dưới Wine, `icuuc.dll` giả đủ để chạy test của crate `zbook`. Không được để file giả đó lọt vào bộ cài.

## Đã kiểm gì (0.1.0-14, 31/12/2026)

Bộ test chạy đạt trên Windows thật (Windows Server 2025 của GitHub Actions, bản dựng MSVC): 1.302 test, có OCR bằng đúng Tesseract đi kèm. Bộ cài và bản dựng MinGW mới thử bằng Wine 9 trên máy build Linux. Chưa ai mở giao diện trên Windows.

Wine 9 làm đỏ bốn test mà Windows thật đạt: đổi hoa thường tên file, và ba test xóa thứ đang mở rồi dùng lại tên đó ngay. Ngược lại, Wine bỏ qua lỗi quyền mở file: bản 0.1.0-13 không tải được model trên Windows thật mà ở Wine vẫn đạt.

| Phần | Kết quả |
|---|---|
| Lưu ghi chú, bản nháp, thư mục, chỉ mục, PDF, OCR, lõi AI, âm thanh | Test đạt trên Windows thật |
| Thư viện sách (`crates/zbook/tests/library.rs`) | Test đạt trên Windows thật, có tải model và gói giọng từ máy chủ giả |
| Mở app lần hai, chuyển yêu cầu sang bản đang chạy | Test đạt trên Windows thật. Cửa sổ có tự lên trước không thì chưa thấy |
| OCR bản quét tiếng Việt bằng `tesseract.exe` đi kèm | Đọc đúng |
| Giọng đọc | Lọc trang, đọc và xuất một trang PDF ra `.m4b` bằng CPU, thư mục dữ liệu có dấu; giọng tiếng Anh đọc được. Mới thử trong Wine |
| Bộ cài | Cài mới, cài đè, gỡ (dữ liệu còn nguyên), đăng ký `zbook://`, không động vào gì khi Zbook đang mở, tên người dùng có dấu thì cài vào `C:\Zbook`: đạt, đều ở chế độ im lặng. Các trang của bộ cài chưa xem |
| Giao diện, gõ tiếng Việt với Unikey, kéo thả, theme | Chưa kiểm |
| AI (`llama-server.exe`), card đồ họa cho AI và giọng đọc, loa | Chưa kiểm: `llama-server.exe` treo dưới Wine 9 |
