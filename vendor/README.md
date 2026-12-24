# vendor

Chép từ crates.io ngày 24/12/2026 và coi như code của mình (`docs/07-architecture.md` R2).

| Crate | Bản gốc | Giấy phép |
|---|---|---|
| `zorite-editor` | 0.11.17 | MIT |
| `zorite-markdown` | 0.10.3 | MIT |
| `gpui-bidi` | 0.1.3 | MIT |
| `gpui_platform_linux` | 0.3.0 | Apache-2.0 |

Khác bản gốc:
- Ba crate của packetThrower: `gpui-pre` đổi thành `gpui` 0.3.0; các crate anh em trỏ bằng `path`.
- `zorite-editor`: bỏ `examples/`, `gpui_platform`, `os-spellcheck`; mỗi lần ghép dấu là một bước Undo; thêm test `zbook_vietnamese_input`.
- `gpui_platform_linux`: giữ chữ chốt khi cửa sổ mất focus lúc đang ghép dấu. Dùng qua `[patch.crates-io]`.

Hai bản vá dạng file và phép thử nằm ở `prototypes/linux-ime-gpui/`. Mỗi lần sửa mã ở đây thì ghi thêm một dòng vào danh sách trên. Giữ nguyên file giấy phép.
