# Đổi zorite-editor sang gpui 0.3.0

Đã chạy 2026-12-24 trên Linux, Rust 1.101.0, không cửa sổ: 95/95 test gốc của `zorite-editor` 0.11.17 đạt, không sửa mã nguồn, chỉ sửa `Cargo.toml`. Test tiếng Việt bên dưới cũng đạt.

1. Lấy `zorite-editor` 0.11.17, `zorite-markdown` 0.10.3, `gpui-bidi` 0.1.3 từ crates.io, dùng `Cargo.toml.orig`.
2. Trong cả ba: `gpui = { package = "gpui-pre", … }` thành `gpui = "=0.3.0"` (giữ `optional`, `features`); các crate anh em trỏ bằng `path`.
3. Trong `zorite-editor`: bỏ dev-dependency `gpui_platform`, `os-spellcheck` và `examples/`.
4. Chèn `zbook_vietnamese_input.rs` vào module `tests` của `src/lib.rs`, ngay sau hàm `paint`, rồi `cargo test -p zorite-editor --lib`.

Test này phát lại Backspace kèm ký tự Unicode (kiểu Unikey) và composition (kiểu Telex Windows) trong 13 ngữ cảnh markdown, vẽ lại sau mỗi bước. Nó gọi thẳng hàm nhập của editor, nên **không** kiểm lớp nhận phím của Windows. Phần đó vẫn phải thử trên máy thật.
