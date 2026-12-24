# App thử gõ tiếng Việt

Phép thử S1, theo `docs/m0-checklist.md`. 11 bước: app nạp chữ, người thử gõ theo câu mẫu, app tự so và ghi lại mọi phím cùng mọi thay đổi editor nhận được. Kết quả lưu vào thư mục Tải về, tên `zbook-thu-go-<số>.json`, mỗi khi chuyển bước và khi bấm "Lưu và đóng".

- Editor và GPUI lấy từ `vendor/`, đã áp hai bản vá ở `prototypes/linux-ime-gpui/`.
- Thư mục này là workspace Cargo riêng: `cd spikes && cargo run --release`.
- Đóng thành AppImage: `packaging/linux/package.sh spikes spikes/target/release/spikes`.
- `$ZBOOK_IME_OUT`: file nhận chữ trong ô ghi chú sau mỗi thay đổi, cho bài gõ tự động.
