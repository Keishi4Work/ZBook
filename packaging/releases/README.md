# Ra bản cài

Bộ cài gửi Keishi nằm ở trang [Releases](https://github.com/Keishi4Work/ZBook/releases) của repo. Repo để riêng tư nên phải đăng nhập tài khoản có quyền đọc repo mới tải được. Không đưa bộ cài lên Google Drive: Drive đánh dấu vi phạm (31/12/2026).

1. Chọn số bản kế tiếp, viết ghi chú vào `0.1.0-<số>.md` ở thư mục này, merge vào `main`.
2. Dựng thử ở máy build trước (`../windows/README.md`, `../linux/README.md`), vì mỗi lượt Actions đều tính tiền.
3. Tab Actions, chọn **Ra bản cài**, bấm *Run workflow*, điền số bản, chọn Windows, Linux hoặc cả hai. Hoặc:

   ```
   gh api -X POST repos/Keishi4Work/ZBook/actions/workflows/release.yml/dispatches \
       -f ref=main -f 'inputs[release]=14' -F 'inputs[windows]=true' -F 'inputs[linux]=false'
   ```

Workflow dựng bộ cài, tạo tag `v0.1.0-<số>` và đăng file. Mỗi số bản chỉ thuộc một commit: muốn thêm gói Linux vào bản đã có Windows thì chạy lại với `ref` là chính tag đó, chỉ chọn Linux. File đã đăng không bị ghi đè.
