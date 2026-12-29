//! Các phép đọc ghi file mà đường lưu note được dùng.
//!
//! Lõi chỉ gọi qua [`NoteFs`], nên test chèn được lỗi, độ trễ, ghi xen và "sập" vào giữa hai phép.
//! Mỗi hàm phải là một bước không chia nhỏ được, hoặc nói rõ nó để lại gì khi dừng giữa chừng.

use std::io;
use std::path::{Path, PathBuf};

/// Định danh file của hệ thống, để nhận ra note bị app khác đổi tên.
/// Linux cấp lại số inode rất nhanh, nên luôn phải so thêm hash nội dung.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileId {
    pub volume: u64,
    pub index: u128,
}

pub trait NoteFs: Send + Sync + 'static {
    /// Đọc trọn nội dung.
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;

    /// Tạo file mới, ghi hết rồi `sync_all`. Tên đã có thì `AlreadyExists`, không đụng file đó.
    /// Dừng giữa chừng có thể để lại file dở, nên chỉ dùng cho tên tạm hoặc tên chưa ai dùng.
    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;

    /// Tráo nội dung hai tên trong một bước. Không hỗ trợ thì `Unsupported` và không đổi gì.
    /// Linux: `renameat2(RENAME_EXCHANGE)`.
    fn exchange(&self, a: &Path, b: &Path) -> io::Result<()>;

    /// Thay `target` bằng `tmp`, bản cũ của `target` sang tên `backup`. Không hỗ trợ thì
    /// `Unsupported` và không đổi gì. Windows: `ReplaceFileW`; nếu lỗi 1177 thì `target`
    /// đã được đổi tên về trước khi hàm trả lỗi.
    fn replace_with_backup(&self, tmp: &Path, target: &Path, backup: &Path) -> io::Result<()>;

    /// Đổi tên, không bao giờ đè. Đích đã có thì `AlreadyExists`.
    fn rename_noreplace(&self, from: &Path, to: &Path) -> io::Result<()>;

    /// Đổi tên, đè đích nếu có. Chỉ dùng trong thư mục nháp của app.
    fn rename_replace(&self, from: &Path, to: &Path) -> io::Result<()>;

    fn remove(&self, path: &Path) -> io::Result<()>;

    /// Tạo một thư mục; thư mục cha phải có sẵn.
    fn create_dir(&self, path: &Path) -> io::Result<()>;

    /// Xóa thư mục, chỉ khi nó trống.
    fn remove_dir(&self, path: &Path) -> io::Result<()>;

    /// Đẩy thay đổi tên trong thư mục xuống đĩa. Hệ không cần thì trả `Ok`.
    fn sync_dir(&self, dir: &Path) -> io::Result<()>;

    /// Tên các mục trực tiếp trong thư mục; `true` là thư mục con.
    fn list(&self, dir: &Path) -> io::Result<Vec<(PathBuf, bool)>>;

    fn file_id(&self, path: &Path) -> io::Result<FileId>;

    /// Đường dẫn thật sau khi theo symlink. File chưa có thì `NotFound`.
    fn resolve(&self, path: &Path) -> io::Result<PathBuf>;

    /// Đích của symlink (đã ghép thư mục), kể cả khi đích không còn. Không phải symlink thì `None`.
    fn link_target(&self, path: &Path) -> Option<PathBuf>;

    /// `true` khi người dùng đã đặt file chỉ đọc. Phải tự kiểm vì đổi tên đè được cả file chỉ đọc.
    fn is_readonly(&self, path: &Path) -> io::Result<bool>;

    /// Chép quyền truy cập từ `from` sang `to`; lỗi thì bỏ qua được.
    fn copy_permissions(&self, from: &Path, to: &Path) -> io::Result<()>;
}

/// Thùng rác. Chuyển xong mới được mất bản ở chỗ cũ.
pub trait Trash: Send + Sync + 'static {
    /// Đưa file vào Thùng rác. Lỗi thì file còn nguyên chỗ cũ.
    fn trash_file(&self, path: &Path) -> io::Result<()>;

    /// Đưa một nội dung không nằm ở file nào vào Thùng rác, dưới tên `name` (đã có đuôi `.md`).
    fn trash_bytes(&self, name: &str, bytes: &[u8]) -> io::Result<()>;
}
