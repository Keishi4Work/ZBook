# Zbook

App desktop native bằng Rust để học quanh PDF, chạy local hoàn toàn. **Linux là môi trường chính, Windows vẫn hỗ trợ**; mỗi mốc xong trên Linux trước. Người dùng: Keishi, viết tiếng Việt. Trả lời tiếng Việt, ngắn, nói kết quả trước. Giao diện app bằng tiếng Việt.

## Đọc gì, khi nào
Đừng đọc hết `docs/`. Bắt đầu ở `docs/README.md`, nó chỉ đúng mục cho từng việc. Kế hoạch và tiêu chí nghiệm thu: `docs/09-build-plan.md`. Tiến độ hiện tại: `docs/STATUS.md` (cập nhật cuối mỗi mốc).

Khi tài liệu lệch nhau: lời Keishi, rồi `docs/05-product-spec.md`, rồi `docs/08-handoff.md` mục 4, rồi `docs/07-architecture.md`, rồi phần còn lại.

## Không được phá
- Không mất chữ người dùng đã gõ. Mọi thay đổi ở đường lưu note phải qua D1 đến D13 (`07` mục 8.5).
- Không sửa file PDF gốc. AI không bao giờ ghi vào note.
- Không quá 2 pane, không khung chat tự do, không streak, không điểm số.
- Không kết nối mạng ngoài tải model và kiểm tra cập nhật do người dùng bấm.
- Luồng UI không đọc đĩa, không gọi SQLite hay PDFium (`07` mục 4.1).
- `zbook-core`, `platform`, `store`, `pdf`, `ingest`, `ai` không phụ thuộc `gpui`.
- Cổng đọc, lượt dẫn đường và kiểm trích dẫn nằm trong code Rust, không chỉ trong prompt.

## Cạm bẫy đã biết
- Rust 1.101 (`rust-toolchain.toml`); `gpui-macros` 0.3.0 không build với 1.97. Khóa `gpui-kit = "=1.1.0"`, không thêm crate nào kéo `gpui-pre`.
- FTS5 không tự đổi `đ` thành `d`: dùng `core::text::normalize`.
- Trang trong DB và code đếm từ 0; trên giao diện và trong link `zbook://` đếm từ 1.
- Bonsai cần llama.cpp từ b11556; bản cũ hơn nạp được nhưng ra chữ vô nghĩa. Ghim b12939.
- Trên Linux, chữ có dấu tới dạng đang ghép (marked text) rồi mới chốt; trên Windows, Unikey gửi Backspace rồi chèn. Mọi thay đổi ở editor phải test cả hai kiểu.
- **Hai bản vá trong `prototypes/linux-ime-gpui/` là bắt buộc** (`gpui_platform_linux` và `zorite-editor`). Thiếu bản đầu thì đổi cửa sổ giữa lúc gõ làm mất chữ. Nâng GPUI thì phải bê theo và chạy lại phép thử gõ.
- Linux chạy Wayland thuần. Không ép sang X11 hay XWayland: gõ tiếng Việt ở đó hỏng. `gpui-kit` chỉ bật sẵn `x11`, phải tự bật `wayland`.
- Tiến trình con trên Linux phải tạo từ luồng `proc-spawn` (`07` mục 2). `cfg(target_os)` chỉ được nằm trong `zbook-platform` (`07` mục 2.3).
- Trên Windows, app không chạy quyền admin, nếu không Unikey không gõ được.
- Không ghi màu hay kích thước trong view: sinh từ `design/tokens.json`.

## Cách làm
- Một nhánh và một PR cho mỗi mốc, không đẩy thẳng lên `main`. Keishi cho phép tự merge PR của mình (24/12/2026) khi CI xanh và đã có một agent khác soát. Không force-push `main`, không xóa lịch sử.
- **Tiết kiệm GitHub Actions** (Keishi, 24/12/2026): repo riêng tư, mỗi phút chạy đều tính tiền. Kiểm tra ở máy của phiên bằng `cargo run -p xtask -- ci` (Actions chạy đúng lệnh này), gom commit rồi push một lần. Push không kích hoạt Actions; đừng thêm trigger `push` hay `pull_request` tự chạy.
- Ngay trước khi merge PR có code: gắn nhãn `ci` **một lần** (Linux). Chạy lại thì gỡ nhãn rồi gắn lại, sau khi đã sửa xong ở máy. Nhãn `ci-windows` chỉ khi sửa phần riêng của Windows trong `zbook-platform`, cách lưu file, worker, hoặc sắp ra bản Windows. PR chỉ sửa tài liệu không cần CI. Ra bản cài: workflow "Ra bản cài" bấm tay, đăng lên GitHub Releases (`packaging/releases/README.md`), không dùng Google Drive.
- Test chạy trước khi báo xong. Ghi rõ từng tiêu chí: đạt trên máy build, chờ đo trên máy Keishi, chưa đạt. Không ghi "đạt" cho thứ chưa đo.
- Hành vi chưa có trong tài liệu: chọn cách đơn giản nhất, ghi một dòng vào `docs/STATUS.md`. Chỉ hỏi Keishi khi nó đổi mục tiêu hoặc không quay lại được.
- Các cổng G1 đến G3 cần Keishi, việc làm trong lúc chờ ghi ở `docs/09-build-plan.md`. G1 không chặn mốc nào.
