# Tiến độ build

Phiên build cập nhật file này cuối mỗi mốc, và mỗi khi tự chọn một điều tài liệu chưa nói.

**Đang ở:** chưa bắt đầu. Việc kế tiếp: M0 trong `09-build-plan.md`.

## Mốc

| Mốc | Trạng thái | PR | Ghi chú |
|---|---|---|---|
| M0 | Đang làm | [5](https://github.com/Keishi4Work/ZBook/pull/5) | App thử gõ `spikes/`. Phần còn lại ở PR khác |
| M8 | Làm trước phần gói Linux | [5](https://github.com/Keishi4Work/ZBook/pull/5) | Job "Gói cài Linux". Thử lại khi có app `zbook` thật; giấy phép bên thứ ba và Windows chưa làm |
| M5, phần đường lưu note | Xong phần không giao diện; `NoteView` chưa làm | nhánh `claude/project-thread-m57ygd` | `crates/zbook-store/src/notes/`. Chưa nối DB |

## Tiêu chí

Trạng thái: `đạt` (kèm số đo và máy đo), `chờ đo`, `chưa đạt`.

| Mã | Trạng thái | Số đo | Máy |
|---|---|---|---|
| D1 đến D13 | đạt trên máy build | 20 test ở `notes/durability.rs`; thêm test cho từng lỗi do hai lượt soát độc lập và CI Windows tìm ra; bài ngẫu nhiên `notes/sim.rs` 9.000 chuỗi không mất chữ (Windows trên CI: 400 chuỗi, từ nay 120) | Cloud, Ubuntu, hệ file thật, không `fsync` trong bài ngẫu nhiên |
| N9 (≤ 2 giây) | đạt trên máy build, chờ đo trên Fedora | Giết tiến trình 50 lần khi đang gõ, nhịp thật: chữ cuối bị mất gõ trước lúc chết nhiều nhất 1,50 giây | Cloud, Ubuntu |
| Mất điện thật, ổ mạng thật, USB rút thật | chờ đo | Mới giả lập ở tầng lời gọi hệ thống | |

## Đã tự chọn

| Ngày | Chỗ tài liệu chưa nói | Đã chọn | Lý do |
|---|---|---|---|
| 24/12/2026 | Tên app_id | `io.github.keishi4work.Zbook`, app thử gõ `…ZbookSpikes` | Trùng tên file `.desktop`, GNOME mới hiện icon |
| 24/12/2026 | Chỗ đặt PDFium, llama.cpp khi cài | `runtime/` cạnh binary, ở `/usr/lib/zbook`; `/usr/bin/zbook` là symlink | Khớp cách `zbook-pdf` tìm file, giống nhau trong `.rpm` và AppImage |
| 24/12/2026 | Icon app | Bản tạm: hai trang cạnh nhau, một dòng tô vàng | Chưa có thiết kế, Keishi chưa duyệt |
| 24/12/2026 | Chỗ lưu kết quả thử gõ | Thư mục Tải về, không phải `spikes/out/` | AppImage không chạy trong repo |
| 24/12/2026 | Màu và cỡ chữ của `spikes/` | Ghi thẳng trong mã | App thử, bỏ sau M0 |
| 24/12/2026 | Khi nào chạy job "Gói cài Linux" | Chỉ bấm tay, khi ra bản cho Keishi | Keishi yêu cầu tiết kiệm phút GitHub Actions. Phép thử gõ khi sửa editor chạy trên máy build |
| 24/12/2026 | Nháp ghi sau 1,5 giây thì trùng lúc với lần lưu file | Nháp ghi sau 1,6 giây nếu file chưa nhận chữ | Lưu bình thường thì không phải ghi nháp thừa, vẫn dưới 2 giây |
| 24/12/2026 | Đóng tab khi file đang bị khóa | Giữ buffer không editor để thử lại tiếp, không cần mở lại note | Khóa nhả ra là chữ vào file, nháp tự hết |
| 24/12/2026 | Hệ file không có `RENAME_EXCHANGE` | Dời file cũ sang tên phụ, rồi đổi tên bản mới vào mà không đè, thay cho "hash lại rồi rename" | Không có khe nào để đè mất bản app khác vừa ghi; đổi lại có một khoảnh khắc không có file, file kèm lo phục hồi |
| 24/12/2026 | File người dùng đặt chỉ đọc | Không ghi, báo "Chưa lưu được" | Đổi tên đè được cả file chỉ đọc, nên phải tự kiểm |
| 24/12/2026 | Hai cửa sổ Zbook chạy cùng lúc | **Chưa xử lý ở tầng này.** Bin `zbook` phải bảo đảm một tiến trình cho mỗi `data_dir` | Hai tiến trình sẽ dọn nhầm file phụ và nháp của nhau |

## Cách dùng đường lưu note khi viết `NoteView`

- Mỗi lần sửa gọi `NoteEditor::edit` với toàn bộ nội dung, **gồm cả phần bộ gõ đang ghép**. Hàm này không chờ gì.
- Nhận `NoteEvent::Reload` thì gọi `accept_reload` trước; chỉ thay chữ trong editor khi nó trả `true`, và không gọi `edit` cho lần thay đó.
- Đóng tab: bỏ `NoteEditor`. Thoát app: gọi `flush`; còn note nào `Nowhere` thì không được thoát.
- `Restarted` hoặc `Interrupted`: gọi lại lệnh vừa rồi, không phải dựng lại gì.
- Lệnh chèn trích dẫn trả `UseEditor` thì tự chèn vào editor đang mở.

**Bước kế tiếp của đường lưu note:** nối `NoteEvent::Saved`, `Renamed`, `Folder` vào DB của `zbook-store`; một tiến trình cho mỗi `data_dir` và `install_panic_hook` ở bin `zbook`; rồi `NoteView` theo `docs/ui/note.md`.
