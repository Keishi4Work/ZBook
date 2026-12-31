//! Mọi chữ trên giao diện. Thêm tiếng Anh ở P1 bằng cách thay file này.

use crate::ai::{Download, Loading};
use crate::service::ProjectSummary;
use gpui::SharedString;
use jiff::{Timestamp, Zoned};
use std::ops::Range;

// Khung
pub const APP: &str = "Zbook";
pub const PICK_PROJECT: &str = "Chọn project";
pub const CHANGE_PROJECT: &str = "Đổi project";
pub const OMNI: &str = "Tìm hoặc mở file";
pub const TOGGLE_SIDEBAR: &str = "Ẩn hoặc hiện sidebar";
pub const TOGGLE_SPLIT: &str = "Chia hai pane";
pub const MINIMIZE: &str = "Thu nhỏ";
pub const MAXIMIZE: &str = "Phóng to";
pub const RESTORE: &str = "Khôi phục";
pub const CLOSE: &str = "Đóng";
pub const CLOSE_TAB: &str = "Đóng tab";
pub const ALL_TABS: &str = "Tất cả tab";
pub const CLOSE_OTHER_TABS: &str = "Đóng các tab khác";

// Sidebar
pub const FIND_IN_PROJECT: &str = "Tìm trong project";
pub const PDF: &str = "PDF";
pub const NOTES: &str = "Ghi chú";
pub const ADD_PDF: &str = "Thêm PDF";
pub const NEW_NOTE: &str = "Ghi chú mới";
/// Hai thư mục có sẵn của project mới, tạo trên đĩa với đúng tên này.
pub const PDF_FOLDER: &str = "PDF";
pub const NOTES_FOLDER: &str = "Ghi chú";
pub const ONLY_NOTES: &str = "Chỉ hiện ghi chú";
pub const ONLY_PDFS: &str = "Chỉ hiện PDF";
pub const NEW_FOLDER: &str = "Thư mục mới";
pub const NOT_STARTED: &str = "Chưa bắt đầu";
pub const QUEUED: &str = "Đang chờ";
pub const CHECKING: &str = "Đang kiểm tra";
pub const FIND_AGAIN: &str = "Tìm lại";
pub const FIND_ELSEWHERE: &str = "Tìm ở nơi khác";
pub const ROW_ACTIONS: &str = "Thao tác";
pub const DROP_HERE: &str = "Thả PDF vào đây";
pub const OR: &str = "hoặc ";
pub const PICK_FILES: &str = "chọn file";
pub const SETTINGS: &str = "Cài đặt";
pub const JOB_OCR: &str = "Đang nhận dạng chữ";
pub const JOB_BLOCKED: &str = "Không lấy được chữ từ PDF";
pub const JOB_OCR_BLOCKED: &str = "Chưa đọc được bản scan";
pub const JOB_CHECKING: &str = "Đang lấy chữ từ PDF";
pub const JOB_PAUSED: &str = "Đã tạm dừng nhận dạng chữ";
pub const JOB_WAITING_AI: &str = "Nhận dạng chữ chờ AI xong";
pub const JOB_DISK_FULL: &str = "Ổ đĩa đã đầy";

// Bảng Việc nền
pub const JOBS: &str = "Việc nền";
pub const JOBS_BACK: &str = "Quay lại việc nền";
pub const JOBS_PAUSE_ALL: &str = "Dừng tất cả";
pub const JOBS_RESUME_ALL: &str = "Tiếp tục tất cả";
pub const PAUSE_OCR: &str = "Tạm dừng nhận dạng chữ";
pub const RESUME_OCR: &str = "Nhận dạng tiếp";
pub const JOBS_VIEWED_FIRST: &str = "Trang bạn đang xem luôn được làm trước.";
pub const JOBS_STILL_READABLE: &str =
    "Trang chưa nhận dạng vẫn đọc được, chỉ chưa tìm và chưa hỏi AI được.";
pub const JOBS_ALL_FOUND: &str = "Mọi trang đều tìm được";
pub const JOBS_NONE: &str = "Không có việc nào đang chạy";
pub const DISK_FULL_HOW: &str =
    "Đã dừng việc nền, phần đã xong vẫn còn. Dọn trống thêm khoảng 200 MB rồi thử lại.";
pub const JOB_OPENING: &str = "Đang mở file";
pub const JOB_QUEUED: &str = "Đang chờ";
// Lý do một trang chưa nhận dạng được
pub const PAGE_TOO_SLOW: &str = "Quá lâu chưa xong";
pub const PAGE_CRASHED: &str = "Bộ đọc PDF dừng đột ngột ở trang này";
pub const PAGE_UNREADABLE: &str = "Không đọc được trang này";

// Menu ngữ cảnh
pub const OPEN_BESIDE: &str = "Mở bên cạnh";
pub const ALT_CLICK: &str = "Alt bấm";
pub const OPEN_COMPANION: &str = "Mở ghi chú kèm";
pub const MARK_READ: &str = "Đánh dấu đã đọc";
pub const RENAME_DISPLAY: &str = "Đổi tên hiển thị";
pub const RENAME: &str = "Đổi tên";
pub const REVEAL: &str = "Hiện trong thư mục";
pub const REMOVE_PDF: &str = "Gỡ khỏi project";
pub const CLEAR_BOOK: &str = "Xóa dữ liệu của sách";
pub const TRASH_NOTE: &str = "Chuyển vào Thùng rác";
pub const REMOVE_FROM_ZBOOK: &str = "Gỡ khỏi Zbook";
pub const CREATE_PROJECT: &str = "Tạo project";
pub const OPEN_FOLDER: &str = "Mở thư mục project có sẵn";
pub const FOLDER_MISSING: &str = "Không tìm thấy thư mục";

// Ghi chú
pub const NOTE_EMPTY: &str = "Chưa có nội dung";
pub const SAVING: &str = "Đang lưu…";
pub const SAVE_FAILED: &str = "Chưa lưu được";
pub const SAVE_PAUSED: &str = "Tạm dừng lưu";
pub const NOTE_DELETED: &str = "Đã vào Thùng rác";
pub const SAVE_FAILED_BODY: &str = "Nội dung vẫn giữ trong Zbook.";
pub const NOT_ON_DISK: &str = "Chữ này chưa nằm trên đĩa.";
pub const SAVE_ELSEWHERE: &str = "Lưu nơi khác";
pub const NOTE_MISSING: &str = "File đã bị dời hoặc xóa.";
pub const NOTE_MISSING_BODY: &str = "Nội dung vẫn còn ở đây.";
pub const NOTE_RECREATE: &str = "Tạo lại file";
pub const NOTE_NOT_TEXT: &str = "Không mở được ghi chú này";
pub const NOTE_NOT_TEXT_BODY: &str =
    "File không phải chữ UTF-8, nên Zbook không sửa để tránh làm hỏng nó.";
pub const NOTE_OPEN_FAILED: &str = "Chưa mở được ghi chú";
pub const WHICH_VERSION: &str = "Dùng bản nào?";
pub const CONFLICT_BODY: &str =
    "Ghi chú này vừa được sửa ở cả Zbook và một app khác. Chưa bản nào bị ghi đè.";
pub const VERSION_MINE: &str = "Bản trong Zbook";
pub const VERSION_OTHER: &str = "Bản từ app khác";
pub const VERSION_FILE: &str = "Bản trong file";
pub const USE_THIS: &str = "Dùng bản này";
pub const KEEP_BOTH: &str = "Giữ cả hai thành hai ghi chú";
pub const VERSION_UNREADABLE: &str = "Không đọc được bản này.";
pub const VERSION_CHANGED: &str = "Bản từ app khác vừa đổi, hãy xem lại rồi chọn";
pub const DRAFT_LEFT: &str = "Có bản chưa lưu của ghi chú này,";
pub const DRAFT_VERSION: &str = "Bản chưa lưu";
pub const DRAFT_BODY: &str =
    "Zbook còn giữ một bản chưa vào được file. Chọn một bản, bản kia vào Thùng rác.";
pub const DRAFT_VIEW: &str = "Xem";
pub const DRAFT_RESTORE: &str = "Khôi phục";
pub const DRAFT_DISCARD: &str = "Bỏ";
pub const BACK_TO_NOTE: &str = "Quay lại ghi chú";
pub const UNSAVED_TITLE: &str = "Chưa thoát được";
pub const UNSAVED_BODY: &str = "Chữ mới trong các ghi chú này chưa nằm ở đâu trên đĩa. Hãy bấm “Lưu nơi khác” trong ghi chú trước khi thoát.";
pub const UNSAVED_STAY: &str = "Ở lại";
pub const UNSAVED_QUIT: &str = "Thoát, bỏ chữ mới";

// Menu của trình soạn
pub const CUT: &str = "Cắt";
pub const COPY_MARKDOWN: &str = "Chép dạng markdown";
pub const PASTE: &str = "Dán";
pub const TURN_INTO: &str = "Đổi thành";
pub const BLOCK_TEXT: &str = "Chữ thường";
pub const HEADING_1: &str = "Tiêu đề 1";
pub const HEADING_2: &str = "Tiêu đề 2";
pub const HEADING_3: &str = "Tiêu đề 3";
pub const BULLETS: &str = "Danh sách";
pub const NUMBERS: &str = "Danh sách số";
pub const TODO: &str = "Việc cần làm";
pub const QUOTE: &str = "Trích dẫn";
pub const CALLOUT: &str = "Khung lưu ý";
pub const CODE: &str = "Code";
pub const MATH: &str = "Công thức";
pub const ROW_ABOVE: &str = "Thêm hàng phía trên";
pub const ROW_BELOW: &str = "Thêm hàng phía dưới";
pub const ROW_COPY: &str = "Nhân đôi hàng";
pub const COLUMN_LEFT: &str = "Thêm cột bên trái";
pub const COLUMN_RIGHT: &str = "Thêm cột bên phải";
pub const ALIGN_LEFT: &str = "Canh trái";
pub const ALIGN_CENTER: &str = "Canh giữa";
pub const ALIGN_RIGHT: &str = "Canh phải";
pub const TABLE_GRID: &str = "Kẻ ô";
pub const TABLE_STRIPED: &str = "Hàng xen màu";
pub const TABLE_HEADER: &str = "Nổi hàng đầu";
pub const TABLE_MINIMAL: &str = "Tối giản";
pub const ROW_DELETE: &str = "Xóa hàng";
pub const COLUMN_DELETE: &str = "Xóa cột";
pub const TABLE_DELETE: &str = "Xóa bảng";
pub const PROPERTIES_EDIT: &str = "Sửa thuộc tính";
pub const PROPERTY_DELETE: &str = "Xóa thuộc tính";
pub const IMAGE_DELETE: &str = "Xóa ảnh";

// Thư mục
pub const NEW_SUBFOLDER: &str = "Thư mục con mới";
pub const ADD_PDF_HERE: &str = "Thêm PDF vào đây";
pub const NEW_NOTE_HERE: &str = "Ghi chú mới ở đây";
pub const MOVE_TO: &str = "Chuyển tới…";
pub const GROUP_NEW: &str = "Gom vào thư mục mới";
pub const OPEN_IN_FILES: &str = "Mở trong trình quản lý file";
pub const DISSOLVE: &str = "Gỡ thư mục, giữ file";
pub const OUTSIDE: &str = "Ngoài cùng";
pub const MOVE_PLACEHOLDER: &str = "Tìm thư mục, hoặc gõ tên để tạo mới";
pub const MOVE_NOWHERE: &str = "Chưa có thư mục nào khác. Gõ tên để tạo thư mục mới.";
pub const HINT_MOVE: &str = "Chuyển";
pub const PICKED_REMOVE: &str = "Mỗi lần chỉ gỡ hoặc xóa được một file.";
pub const OUT_OF_FOLDERS: &str = "Đưa ra ngoài cùng";
pub const INTO_NEW_FOLDER: &str = "Tạo thư mục mới từ các mục này";

// Kéo thả
pub const DROP_OPEN_LEFT: &str = "Mở bên trái";
pub const DROP_OPEN_RIGHT: &str = "Mở bên phải";
pub const DROP_OPEN_HERE: &str = "Mở tại đây";
pub const DROP_CREATE: &str = "Thả để tạo project mới";

// Chưa có project
pub const WELCOME_TITLE: &str = "Mỗi chủ đề là một project";
pub const WELCOME_BODY: &str = "Gom PDF và ghi chú của một chủ đề vào một chỗ, tìm trong tất cả cùng lúc, rồi học tiếp đúng chỗ đang dở.";
pub const WELCOME_DROP: &str = "Thả PDF vào đây để tạo project từ các file đó";
pub const LOCAL_ONLY: &str = "Mọi thứ chạy trên máy này. PDF gốc không bị sửa hay sao chép.";
pub const EMPTY_BODY: &str =
    "Thả PDF vào bất kỳ đâu trong cửa sổ này. Bạn cũng có thể viết ghi chú trước rồi thêm PDF sau.";

// Trang chủ
pub const LIBRARY: &str = "Trang chủ";
pub const YOUR_PROJECTS: &str = "Project của bạn";
pub const FIND_PROJECT: &str = "Tìm project";
pub const OPENED: &str = "Lọc theo lần mở gần nhất";
pub const OPENED_ANY: &str = "Tất cả";
pub const OPENED_WEEK: &str = "7 ngày qua";
pub const OPENED_MONTH: &str = "30 ngày qua";
pub const OPENED_OLDER: &str = "Lâu hơn";
pub const NO_PROJECT_FOUND: &str = "Không có project nào như vậy";
pub const SHOW_ALL_PROJECTS: &str = "Xem lại tất cả";
pub const OPEN_FOLDER_SHORT: &str = "Mở thư mục có sẵn";
pub const NO_PDF_YET: &str = "Chưa có PDF";

pub fn all_projects(n: usize) -> String {
    format!("Xem cả {n} project")
}

/// Số cuốn không đủ chỗ trên kệ.
pub fn more_books(n: usize) -> String {
    format!("+{n}")
}

pub fn shelf(pdfs: usize, notes: usize) -> String {
    format!("{pdfs} PDF, {notes} ghi chú")
}

/// Nhãn cho trình đọc màn hình của một project ở trang chủ.
pub fn project_card(p: &ProjectSummary, now: &Zoned) -> String {
    let read = match p.total_pages {
        0 => String::new(),
        total => format!(", đã đọc {}%", crate::service::percent(p.read_pages, total)),
    };
    let books = shelf(p.pdf_count, p.note_count);
    format!("{}, {books}{read}, {}", p.name, project_sub(p, false, now))
}

// Cài đặt lần đầu, và phần nhận dạng chữ
pub const SETUP: &str = "Cài thêm, lúc nào cũng được";
pub const SETUP_LEFT: &str = "Hoàn tất cài đặt";
pub const SETUP_HIDE: &str = "Ẩn phần này";
pub const OCR: &str = "Nhận dạng chữ";
pub const OCR_WHAT: &str = "Đọc chữ trong sách quét";
pub const OCR_WHY: &str = "Trang quét là ảnh. Zbook cần Tesseract để đọc chữ trong ảnh, nhờ đó bạn tìm, trích và hỏi AI được.";
pub const OCR_READY: &str = "Đã cài đủ";
pub const OCR_READY_HINT: &str =
    "Tesseract có tiếng Việt và tiếng Anh. Sách quét được đọc ngay trên máy, không gửi đi đâu.";
pub const OCR_MISSING: &str = "Chưa cài";
pub const OCR_PARTLY: &str = "Còn thiếu";
pub const OCR_BROKEN: &str = "Không chạy được";
pub const OCR_CHECKING: &str = "Đang xem";
pub const OCR_RUN: &str =
    "Copy lệnh này, dán vào Terminal rồi nhấn Enter. Cài xong quay lại đây là Zbook tự nhận ra.";
pub const OCR_BY_HAND: &str =
    "Cài Tesseract kèm dữ liệu tiếng Việt (vie) và tiếng Anh (eng), rồi quay lại đây.";
pub const OCR_HOW: &str = "Cách cài";
pub const OCR_AUTO: &str = "Tự nhận dạng ở nền";
pub const OCR_AUTO_HINT: &str =
    "Khi tắt, trang quét vẫn đọc được, chỉ chưa tìm và chưa hỏi AI được.";
pub const COPIED: &str = "Đã copy";
pub const OCR_CHECK: &str = "Kiểm tra lại";
pub const VOICE: &str = "Giọng đọc";
pub const VOICE_ABOUT: &str = "Đọc PDF thành tiếng như sách nói, ngay trên máy này. Bỏ qua số trang, đầu trang và chú thích hình.";
pub const VOICE_ON_CPU: &str = "Đang tạo giọng bằng CPU.";
pub const VOICE_NO_ROOM: &str =
    "Đang tạo giọng bằng CPU, vì card đồ họa phải chừa chỗ cho AI. Card trống thì tự chuyển sang.";
pub const VOICE_CARD_FAILED: &str = "Đang tạo giọng bằng CPU, vì card đồ họa gặp lỗi.";
pub fn voice_on(card: &str) -> String {
    format!("Đang tạo giọng bằng {card}.")
}
pub const VOICE_NO_RUNTIME: &str =
    "Bản cài này thiếu phần tạo giọng đọc. Cài lại Zbook từ gói đầy đủ để nghe sách.";
pub const VOICE_KIT: &str = "Giọng đọc tiếng Việt và tiếng Anh";
pub const VOICE_KIT_HINT: &str = "VieNeu v3 Turbo và phần nhận ra nội dung chính của trang.";
pub const ENGLISH_KIT: &str = "Giọng chuyên tiếng Anh";
pub const ENGLISH_KIT_HINT: &str =
    "Phonon của Gradium, giọng Mỹ và giọng Anh. Chưa tải thì giọng tiếng Việt đọc luôn tiếng Anh.";
pub const WORDS_KIT: &str = "Tô sáng theo từng từ";
pub const WORDS_KIT_HINT: &str = "Chưa tải thì Zbook tô cả câu đang đọc.";
pub const KIT_READY: &str = "Đã tải";
pub const REMOVE_KIT: &str = "Xóa khỏi máy";
pub const READERS: &str = "Người đọc";
pub const READERS_HINT: &str =
    "Mỗi giọng đọc được cả hai thứ tiếng. Đổi giọng thì phần sau được tạo lại.";
pub const MAIN_READERS_HINT: &str =
    "Đọc tiếng Việt, và câu tiếng Việt có xen từ tiếng Anh. Đổi giọng thì phần sau được tạo lại.";
pub const ENGLISH_READERS: &str = "Người đọc tiếng Anh";
pub const ENGLISH_READERS_HINT: &str =
    "Đọc sách tiếng Anh, và các câu tiếng Anh trong sách tiếng Việt.";
pub const SAMPLE: &str = "Nghe thử";
pub const STOP_SAMPLE: &str = "Dừng nghe thử";
pub const EXPORTS: &str = "Đang xuất";
pub const PAINT: &str = "Tô chỗ đang đọc";
pub const PAINT_WORDS: &str = "Câu và từ";
pub const PAINT_SENTENCE: &str = "Chỉ câu";
pub const PAINT_OFF: &str = "Không tô";
pub const MADE_AUDIO: &str = "Tiếng đã tạo";
pub const MADE_AUDIO_HINT: &str =
    "Giữ lại để lần sau nghe hoặc xuất ngay. File đã xuất không bị xóa.";
pub const CLEAR_AUDIO: &str = "Xóa hết";
pub const COUNTING: &str = "đang đếm";

// Nghe sách
pub const LISTEN: &str = "Nghe";
pub const CMD_LISTEN: &str = "Nghe sách từ chỗ đang đọc";
pub const LISTEN_BACK: &str = "Câu trước";
pub const LISTEN_NEXT: &str = "Câu sau";
pub const LISTEN_PLAY: &str = "Phát";
pub const LISTEN_PAUSE: &str = "Tạm dừng";
pub const LISTEN_RATE: &str = "Tốc độ đọc";
pub const LISTEN_CLOSE: &str = "Đóng trình nghe";
pub const LISTEN_ANYWAY: &str = "Nghe ngay";
pub const LISTEN_HERE: &str = "Về chỗ đang đọc";
pub const LISTEN_READY: &str = "Nghe được rồi";
pub const LISTEN_DONE: &str = "Đã nghe hết";
pub const LISTEN_LOOKING: &str = "Đang xem qua cuốn sách";
pub const LISTEN_PREPARING: &str = "Đang chuẩn bị giọng đọc";
pub const LISTEN_REFILL: &str = "Đang tạo tiếp";
pub const LISTEN_NEEDS_PDF: &str = "Mở một PDF rồi bấm Nghe.";
pub const LISTEN_NO_TEXT: &str = "sách này không có chữ nào để đọc";
pub const LISTEN_NO_FILE: &str = "không thấy file PDF ở chỗ cũ";
pub const LISTEN_SETTINGS: &str = "Cài đặt giọng đọc";
pub const EXPORT_BOOK: &str = "Xuất sách nói";
pub const EXPORTING_ALREADY: &str = "Cuốn này đang được xuất.";
pub const STOP_EXPORT: &str = "Dừng xuất";
pub const EXPORT_ONE: &str = "Một file có chương (.m4b)";
pub const EXPORT_ONE_HINT: &str = "Mở bằng app sách nói trên điện thoại. Nhảy được chương.";
pub const EXPORT_MANY: &str = "Mỗi chương một file (.m4a)";
pub const EXPORT_MANY_HINT: &str = "Mở được bằng gần như mọi app nghe nhạc.";
pub const EXPORT_PART: &str = "Phần xuất";
pub const EXPORT_WHOLE: &str = "Cả sách";
pub const EXPORT_CHAPTER: &str = "Chương này";
pub const EXPORT_WHERE: &str = "Chọn nơi lưu";
pub const EXPORT_LOOKING: &str = "Đang tìm các chương trong sách.";
pub const EXPORT_STAY: &str = "Bạn vẫn đọc và ghi chú được trong lúc đó. Tắt app giữa chừng thì lần sau làm tiếp từ câu đang dở.";
pub const EXPORT_SHOW: &str = "Mở thư mục";

/// `1:05`, `1:02:09`.
pub fn length(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

pub fn listen_broken(why: &str) -> String {
    format!("Không đọc được: {why}. Bấm phát để thử lại.")
}

pub fn listen_ocr(pages: u32) -> String {
    format!("còn {pages} trang đang chờ nhận dạng chữ, xong rồi mới nghe được")
}

pub fn export_ocr(pages: u32) -> String {
    format!("còn {pages} trang chờ nhận dạng chữ. Đợi xong, đóng trình nghe rồi xuất lại")
}

pub fn sample_failed(why: &str) -> String {
    format!("Không đọc thử được: {why}")
}

/// `1×`, `1,25×`.
pub fn rate(rate: f64) -> String {
    format!("{rate}×").replace('.', ",")
}

/// "Còn khoảng 6 phút".
pub fn listen_wait(seconds: f64) -> String {
    let what = match seconds.ceil() as u64 {
        s @ 0..60 => format!("{} giây", s.div_ceil(5).max(1) * 5),
        s => format!("{} phút", s.div_ceil(60)),
    };
    format!("nghe được sau khoảng {what}")
}

pub fn listen_page(page: u32) -> String {
    format!("tr. {page}")
}

pub fn exporting(part: f32) -> String {
    format!("Đang xuất sách nói {}%", (part * 100.0) as u32)
}

pub fn export_title(title: &str) -> String {
    format!("Xuất sách nói “{title}”")
}

/// Ước từ số trang: một trang chữ đọc khoảng hai phút, nén 64 kbps.
pub fn export_guess(pages: u32, chapters: usize, speed: Option<f64>) -> String {
    let seconds = f64::from(pages) * 120.0;
    let mb = seconds * 8_100.0 / 1e6;
    let mut out = match chapters {
        0 => format!("{pages} trang, chưa tìm ra chương nên chia mỗi phần khoảng 30 phút."),
        n => format!("{pages} trang, {n} chương."),
    };
    out += &format!(
        " Nghe khoảng {}, dung lượng tối đa khoảng {} MB.",
        long_time(seconds),
        (mb / 5.0).ceil() * 5.0
    );
    if let Some(speed) = speed.filter(|s| *s > 0.05) {
        out += &format!(" Máy này cần khoảng {}.", long_time(seconds / speed));
    }
    out
}

fn long_time(seconds: f64) -> String {
    match (seconds / 60.0).ceil() as u64 {
        m @ 0..90 => format!("{m} phút"),
        m => format!(
            "{} giờ",
            format!("{:.1}", m as f64 / 60.0).replace('.', ",")
        ),
    }
}

pub fn exported(title: &str, broken: usize) -> String {
    match broken {
        0 => format!("Đã xuất sách nói “{title}”"),
        n => format!("Đã xuất sách nói “{title}”, bỏ qua {n} câu không đọc được"),
    }
}

pub fn export_failed(why: &str) -> String {
    format!("Chưa xuất được sách nói: {why}")
}

pub fn get_kit(bytes: u64) -> String {
    format!("Tải {} MB", bytes / 1_000_000)
}

pub fn kit_freed(bytes: u64) -> String {
    format!(
        "Giải phóng {}. Muốn dùng lại thì phải tải lại.",
        space(bytes)
    )
}

/// `820 MB`, `1,4 GB`.
pub fn space(bytes: u64) -> String {
    match bytes {
        0 => "chưa có gì".to_owned(),
        b if b < 1_000_000_000 => format!("{} MB", b.div_ceil(1_000_000)),
        b => format!("{} GB", gb(b)),
    }
}

/// "Nữ, miền Bắc, tin tức".
pub fn reader(female: bool, english: bool, region: &str, style: &str) -> String {
    let who = if female { "Nữ" } else { "Nam" };
    let style = style.strip_prefix("Phong cách ").unwrap_or(style);
    let accent = if english { "giọng" } else { "miền" };
    format!("{who}, {accent} {region}, {}", style.to_lowercase())
}

// Nút trạng thái ở chân sidebar
pub const LIGHT_AI: &str = "AI";
pub const LIGHT_OCR: &str = "OCR";
pub const LIGHT_VOICE: &str = "Nghe";
pub const LIGHT_READY: &str = "sẵn sàng";
pub const LIGHT_AI_IDLE: &str = "sẵn sàng, model được nạp khi bạn hỏi lần đầu";
pub const LIGHT_AI_SLOW: &str = "chạy được nhưng chậm, bấm để xem lý do";
pub const LIGHT_AI_STARTING: &str = "đang khởi động";
pub const LIGHT_AI_CHECKING: &str = "đang kiểm tra file model";
pub const LIGHT_AI_NONE: &str = "chưa có model, bấm để chọn";
pub const LIGHT_AI_PARTLY: &str = "model chưa tải xong, bấm để tải tiếp";
pub const LIGHT_AI_FAILED: &str = "không chạy được, bấm để thử lại";
pub const LIGHT_AI_NO_RUNTIME: &str = "bản cài này không chạy được AI, bấm để xem cách sửa";
pub const LIGHT_OCR_CHECKING: &str = "đang xem máy đã cài đủ chưa";
pub const LIGHT_OCR_MISSING: &str = "chưa cài, bấm để xem cách cài";
pub const LIGHT_OCR_PARTLY: &str = "thiếu dữ liệu ngôn ngữ, bấm để xem cách cài";
pub const LIGHT_OCR_BROKEN: &str = "không chạy được, bấm để xem lý do";
pub const LIGHT_VOICE_NONE: &str = "chưa tải giọng, bấm để tải";
pub const LIGHT_VOICE_PARTLY: &str = "giọng chưa tải xong, bấm để tải tiếp";
pub const LIGHT_VOICE_NO_RUNTIME: &str = "bản cài này không đọc thành tiếng được";

/// Nhãn và chú thích của một nút trạng thái.
pub fn light(what: &str, state: &str) -> String {
    format!("{what}: {state}")
}

pub fn light_loading(percent: u32) -> String {
    format!("đang tải model, {percent}%")
}
pub const AI_WHAT: &str = "AI gợi ý và kiểm tra ý hiểu";
pub const AI_WHY: &str = "Tải một model về máy, khoảng vài GB. AI chỉ gợi ý, không làm bài thay.";
pub const AI_HAS_MODEL: &str = "Đã có model";
pub const AI_PICK: &str = "Chọn model";
pub const LOOK_WHY: &str = "Đổi lại bất cứ lúc nào trong Cài đặt.";

/// Tên ngôn ngữ theo mã của Tesseract.
pub fn ocr_lang(code: &str) -> &str {
    match code {
        "vie" => "tiếng Việt",
        "eng" => "tiếng Anh",
        other => other,
    }
}

pub fn ocr_needs(langs: &[SharedString]) -> String {
    format!(
        "Đã có Tesseract nhưng thiếu dữ liệu {}.",
        langs.join(" và ")
    )
}

// Tạo và gỡ project
pub const PROJECT_NAME: &str = "Tên project";
pub const NAME_HINT: &str = "Gợi ý theo tên thư mục chứa các file này.";
pub const NOTE_FOLDER: &str = "Nơi lưu ghi chú";
pub const CHANGE: &str = "Đổi";
pub const FILES_STAY: &str = "Các file vẫn nằm ở chỗ cũ.";
pub const CANCEL: &str = "Hủy";
pub const SAVE: &str = "Lưu";
pub const KEEP: &str = "Giữ lại";
pub const REMOVE_PROJECT_BODY: &str = "Thư mục ghi chú và các PDF vẫn nằm trên máy. Tiến độ và highlight được giữ lại, bạn có thể mở lại thư mục này bất cứ lúc nào.";
pub const RENAME_PROJECT: &str = "Đổi tên project";
pub const SKIPPED_TITLE: &str = "File bị bỏ qua";
pub const SKIPPED_BODY: &str = "Các file này không phải PDF nên không được thêm.";

// Xóa dữ liệu của sách
pub const CLEAR_STAYS: &str = "Chọn phần muốn xóa. File PDF gốc luôn được giữ nguyên.";
pub const CLEAR_ALL: &str = "Chọn tất cả";
pub const CLEAR_NONE: &str = "Chưa có gì";
pub const CLEAR_NOTES: &str = "Ghi chú";
pub const CLEAR_NOTES_HINT: &str =
    "Chỉ gồm ghi chú nói riêng về sách này. Vào Thùng rác, lấy lại được.";
pub const CLEAR_MARKS: &str = "Highlight và đoạn còn vướng";
pub const CLEAR_PROGRESS: &str = "Tiến độ đọc";
pub const CLEAR_AI: &str = "Dữ liệu AI";
pub const CLEAR_SPEECH: &str = "Tiếng đọc đã tạo";
pub const CLEAR_FOREVER: &str = "Highlight, tiến độ và dữ liệu AI đã xóa thì không lấy lại được.";
pub const CLEAR_CHOSEN: &str = "Xóa phần đã chọn";

// Trang tổng quan
pub const SEE_PROGRESS: &str = "Xem tiến độ";
pub const CONTINUE: &str = "Đọc tiếp";
pub const START_READING: &str = "Bắt đầu đọc";
pub const RECENT_NOTES: &str = "Ghi chú mới sửa";
pub const ALL_READ: &str = "Đã đọc hết.";
pub const MARK_DONE: &str = "Đánh dấu đã xong";
pub const DONE: &str = "Đã xong";

// Mở nhanh
pub const QUICK_PLACEHOLDER: &str = "Tìm hoặc mở file";
pub const QUICK_NONE: &str = "Không có file nào tên như vậy.";
pub const QUICK_NO_COMMAND: &str = "Không có lệnh nào tên như vậy.";
pub const HINT_OPEN: &str = "Mở";
pub const HINT_BESIDE: &str = "Mở bên cạnh";
pub const HINT_COMMANDS: &str = "Lệnh";
pub const HINT_RUN: &str = "Chạy lệnh";
pub const HINT_CHOOSE: &str = "Chọn";
pub const HINT_CLOSE: &str = "Đóng";
pub const OPEN_ON_LEFT: &str = "Đang mở bên trái";
pub const OPEN_ON_RIGHT: &str = "Đang mở bên phải";
pub const IS_OPEN: &str = "Đang mở";

// Bảng lệnh
pub const CMD_SPLIT: &str = "Chia hai pane";
pub const CMD_UNSPLIT: &str = "Đóng pane thứ hai";
pub const CMD_ADD_PDF: &str = "Thêm PDF vào project";
pub const CMD_HIDE_SIDEBAR: &str = "Ẩn sidebar";
pub const CMD_SHOW_SIDEBAR: &str = "Hiện sidebar";
pub const CMD_HOME: &str = "Về trang tổng quan của project";
pub const CMD_LIBRARY: &str = "Về trang chủ";
pub const CMD_THEME: &str = "Đổi giao diện sáng hoặc tối";
pub const CMD_SETTINGS: &str = "Mở cài đặt";
pub const CMD_FOCUS_SIDEBAR: &str = "Tới danh sách file";
pub const CMD_FOCUS_LEFT: &str = "Tới pane trái";
pub const CMD_FOCUS_RIGHT: &str = "Tới pane phải";
pub const CMD_TAB_LEFT: &str = "Mở tab này ở bên trái";
pub const CMD_TAB_RIGHT: &str = "Mở tab này ở bên phải";
pub const CMD_TAB_BACK: &str = "Dời tab sang trái trong dải";
pub const CMD_TAB_FORWARD: &str = "Dời tab sang phải trong dải";
pub const CMD_KEEP_TAB: &str = "Giữ tab xem trước";
pub const CMD_CLOSE_TAB: &str = "Đóng tab";
pub const CMD_NEXT_TAB: &str = "Tab dùng gần nhất";
pub const CMD_SPLIT_EVEN: &str = "Chia đều hai pane";
pub const CMD_SPLIT_LEFT: &str = "Đẩy vạch chia sang trái";
pub const CMD_SPLIT_RIGHT: &str = "Đẩy vạch chia sang phải";
pub const CMD_MOVE_UP: &str = "Đưa file đang chọn lên";
pub const CMD_MOVE_DOWN: &str = "Đưa file đang chọn xuống";
pub const CMD_OPEN_BESIDE: &str = "Mở file đang chọn bên cạnh";
pub const CMD_RENAME: &str = "Đổi tên file đang chọn";
pub const CMD_REMOVE: &str = "Gỡ hoặc xóa file đang chọn";
pub const CMD_CREATE_PROJECT: &str = "Tạo project";
pub const CMD_OPEN_FOLDER: &str = "Mở thư mục project có sẵn";

// Pane
pub const OUTLINE: &str = "Mục lục";
pub const CLOSE_OUTLINE: &str = "Đóng mục lục";
pub const OUTLINE_LOADING: &str = "Đang đọc mục lục của file…";
pub const NO_OUTLINE: &str =
    "File này không có mục lục. Bạn có thể nhấn vào số trang ở thanh dưới để tới trang cần đọc.";
pub const GO_TO_PAGE: &str = "Tới trang";
pub const CMD_OUTLINE: &str = "Mở hoặc đóng mục lục";
pub const CMD_GO_TO_PAGE: &str = "Tới trang số…";
pub const ENTER_TO_GO: &str = "Enter để tới";
pub const NEEDS_PDF: &str = "Mở một PDF trước đã.";
pub const READ: &str = "Đã đọc";
pub const UNREAD: &str = "Chưa đọc";
pub const PREV_PAGE: &str = "Trang trước";
pub const NEXT_PAGE: &str = "Trang sau";
pub const ZOOM_OUT: &str = "Thu nhỏ";
pub const ZOOM_IN: &str = "Phóng to";
pub const HAND: &str = "Kéo trang bằng chuột";
pub const SAVED: &str = "Đã lưu";
pub const NOTE_HINT: &str = "Viết gì đó…";
pub const NOTE_TITLE_HINT: &str = "Tiêu đề";
pub const PROGRESS_TAB: &str = "Tiến độ";
pub const DOCUMENT: &str = "Tài liệu";
pub const PAGE_COLUMN: &str = "Trang";
pub const SAID: &str = "Diễn đạt";
pub const STUCK: &str = "Vướng";
pub const NO_STUCK: &str = "Không còn đoạn nào vướng.";
pub const NO_SAID: &str = "Chưa diễn đạt đoạn nào.";
pub const CLEARED: &str = "Đã gỡ khỏi Còn vướng";
pub const MARK_STUCK: &str = "Đánh dấu còn vướng";
pub const UNMARK_STUCK: &str = "Bỏ đánh dấu còn vướng";
pub const MARKED_STUCK: &str = "Đã đánh dấu còn vướng";
pub const STUCK_HERE: &str = "Đoạn còn vướng";
pub const SKIPPED_PAGES: &str = "Bỏ qua";
pub const SKIP_PAGES: &str = "Bỏ qua khỏi tiến độ";
pub const COUNT_PAGES: &str = "Tính lại vào tiến độ";
pub const MARK_UNREAD: &str = "Đánh dấu chưa đọc";
pub const MARK_BY_PAGE: &str = "Đánh dấu theo trang…";
pub const MARK_TO_HERE: &str = "Đánh dấu đã đọc tới đây";
pub const MARK_PAGE_READ: &str = "Trang này đã đọc";
pub const MARK_PAGE_UNREAD: &str = "Trang này chưa đọc";
pub const SKIP_PAGE: &str = "Bỏ qua trang này";
pub const COUNT_PAGE: &str = "Tính lại trang này";
pub const OPEN_PDF: &str = "Mở PDF";
pub const OPEN_CHAPTER: &str = "Mở chương";
pub const FROM_PAGE: &str = "Từ trang";
pub const TO_PAGE: &str = "đến";
pub const MARK_AS: &str = "Đánh dấu là";
pub const OPEN_FIRST_PDF: &str = "Mở PDF đầu tiên";
pub const READ_BEFORE: &str = "Đã đọc trước phần nào?";
pub const READ_BEFORE_BODY: &str =
    "Đánh dấu chương hoặc file đã đọc, để AI biết bạn đã học phần đó.";
pub const PICK_READ: &str = "Chọn phần đã đọc";
pub const PICK_HINT: &str = "Đánh dấu nhầm thì sửa lại được bất cứ lúc nào.";
pub const NOW_CLEAR: &str = "Đã rõ";
pub const ALL_PAGES_READ: &str = "Đã đọc hết các trang.";
pub const MARK_FINISHED: &str = "Đánh dấu đã xong";
pub const PROGRESS_FOOT: &str = "Tự ghi khi bạn đọc, sửa tay được";
pub const FILE_MISSING: &str = "Không tìm thấy file";
pub const FILE_BROKEN: &str = "Không mở được file";
pub const ENCRYPTION_UNSUPPORTED: &str = "Kiểu mã hóa này chưa được hỗ trợ";
pub const FILE_CHANGED: &str = "File đã đổi nội dung";
/// Cho chỗ hẹp.
pub const CHANGED: &str = "Đã đổi";
pub const FIND_OLD_FILE: &str = "Tìm bản cũ";
pub const USE_NEW_FILE: &str = "Dùng bản mới";
pub const NEEDS_PASSWORD: &str = "Cần mật khẩu";
/// Cho chỗ hẹp.
pub const LOCKED: &str = "Có khóa";
pub const PASSWORD: &str = "Mật khẩu";
pub const PASSWORD_TITLE: &str = "File này có mật khẩu";
pub const PASSWORD_WHY: &str = "Zbook không lưu mật khẩu này.";
/// Lý do trong nhật ký viết như một mệnh đề, lên màn hình thì thành câu.
pub fn sentence(why: &str) -> String {
    let mut chars = why.trim_end_matches('.').chars();
    let first = chars.next().into_iter().flat_map(char::to_uppercase);
    first.chain(chars).chain(['.']).collect()
}

pub const PASSWORD_WRONG: &str = "Mật khẩu chưa đúng, thử lại nhé.";
pub const UNLOCK: &str = "Mở";
pub const TRY_AGAIN: &str = "Thử mở lại";
pub const TRYING: &str = "Đang thử…";
pub const PAGE_NOT_SHOWN: &str = "Không hiện được trang này";
pub const RETRY: &str = "Thử lại";
pub const PAGE_NOT_READY: &str = "Trang này đang được nhận dạng chữ";
pub const HIGHLIGHT: &str = "Highlight";
pub const HIGHLIGHTS_UNREAD: &str = "Không đọc được highlight";
pub const HIGHLIGHT_COLORS: [&str; 4] = ["vàng", "xanh lá", "xanh dương", "hồng"];
pub const REMOVE_HIGHLIGHT: &str = "Xóa highlight";
pub const COPY: &str = "Copy";
/// Nhãn ngắn trên thanh đoạn chọn.
pub const QUOTE_SHORT: &str = "Trích";
pub const QUOTE_TO_NOTE: &str = "Trích vào ghi chú";
pub const SELECTION_BAR: &str = "Thao tác với đoạn chọn";
pub const HIGHLIGHT_BAR: &str = "Sửa highlight";

pub const SLASH_MENU: &str = "Đổi kiểu khối";
pub const FORMAT_BAR: &str = "Định dạng chữ đang chọn";
pub const BOLD: &str = "Đậm";
pub const ITALIC: &str = "Nghiêng";
pub const STRIKE: &str = "Gạch ngang";
pub const LINK: &str = "Liên kết";
pub const QUOTE_OWN_WORDS: &str = "Viết lại bằng lời của bạn";
pub const QUOTE_REFUSED: &str = "ghi chú chưa nhận được đoạn trích";
pub const QUOTE_NO_SOURCE: &str = "PDF của trích dẫn này không có trong project";
pub const QUOTE_LOST: &str = "không còn thấy đúng đoạn đã trích trong PDF";
pub const QUOTE_MOVED: &str = "Không còn thấy đúng đoạn này, chỉ mở được trang";
pub const BAD_LINK: &str = "liên kết này không đúng dạng";

pub fn quoted_times(times: usize) -> String {
    format!("Đã trích {times} lần")
}

pub fn quoted_into(note: &str) -> String {
    format!("Đã trích vào {note}")
}

pub fn quote_too_long(pages: u32) -> String {
    format!("Mỗi đoạn trích dài tối đa {pages} trang")
}

pub fn stuck_too_long(pages: u32) -> String {
    format!("Mỗi đoạn đánh dấu dài tối đa {pages} trang")
}

pub fn highlight_too_long(pages: u32) -> String {
    format!("Mỗi highlight dài tối đa {pages} trang")
}
pub fn recolor(name: &str) -> String {
    format!("Đổi sang {name}")
}

// Cài đặt
pub const AI: &str = "AI học tập";
pub const USE_AI: &str = "Dùng AI học tập";
pub const USE_AI_HINT: &str = "Khi tắt, mọi nút AI biến mất. Đọc, tìm và ghi chú vẫn đầy đủ.";
pub const PRELOAD_AI: &str = "Nạp AI sẵn khi mở app";
pub const PRELOAD_AI_HINT: &str =
    "Câu hỏi đầu tiên không phải chờ. Model chiếm bộ nhớ GPU trong lúc bạn dùng Zbook.";
pub const MODEL: &str = "Model";
pub const FIRST_MODEL: &str = "Chọn một model để bắt đầu";
pub const OWN_MODEL: &str = "Chọn file có sẵn trên máy (.gguf)";
pub const DOWNLOAD_PAGE: &str = "Mở trang của model này";
pub const PAUSE_DOWNLOAD: &str = "Tạm dừng tải";
pub const READ_ON: &str = "Bạn cứ đọc tiếp, tải xong AI sẽ trả lời.";
pub const RESUME_DOWNLOAD: &str = "Tải tiếp";
pub const RELOAD: &str = "Tải lại";
pub const DROP_DOWNLOAD: &str = "Bỏ, xóa phần đã tải";
pub const OTHER_DRIVE: &str = "Lưu ở ổ khác";
pub const PICK_FOLDER: &str = "Lưu vào thư mục này";
pub const USE_THIS_MODEL: &str = "Dùng model này";
pub const RESTART_AI: &str = "Khởi động lại AI";
pub const REVEAL_MODEL: &str = "Mở thư mục";
pub const REMOVE_MODEL: &str = "Xóa khỏi máy";
pub const REMOVE_MODEL_ASK: &str = "Xóa hẳn file này khỏi máy?";
pub const MODEL_IS_LINK: &str = "Đây chỉ là lối tắt tới file thật ở chỗ khác, xóa nó không giải phóng được gì. Bạn mở thư mục để xóa file thật nhé.";
pub const MODEL_NOT_THERE: &str =
    "Không thấy file ở chỗ cũ, có thể ổ chứa nó chưa cắm. Zbook chỉ bỏ nó khỏi danh sách.";
pub const MODEL_CHANGED: &str =
    "File đã đổi từ lần kiểm trước nên Zbook không xóa. Bạn xem lại file trong thư mục nhé.";
pub const HAS_FILE: &str = "File đã có trên máy, đã kiểm tra";
pub const OFFLINE: &str = "Mất mạng";
pub const DAMAGED: &str = "File lỗi";
pub const NO_SPACE: &str = "Thiếu dung lượng";
pub const NOT_LOADED: &str = "Chưa tải được";
pub const OPEN_SETTINGS: &str = "Mở cài đặt";
pub const SUGGESTED: &str = "Nên dùng";
pub const IN_USE: &str = "Đang dùng";
pub const SLOW: &str = "Chạy chậm";
pub const AI_IS_DOWN: &str = "AI đang tắt";
pub const MODEL_IDLE: &str = "Sẵn sàng. Model chỉ vào bộ nhớ khi bạn hỏi lần đầu.";
pub const MODEL_UP: &str = "Đang chạy trên máy này.";
pub const MODEL_BUSY: &str = "Đang trả lời.";
pub const MODEL_STARTING: &str = "Đang khởi động, câu hỏi của bạn vẫn được giữ.";
pub const MODEL_FAILED: &str = "Không chạy được sau nhiều lần thử. Bài viết của bạn vẫn còn.";
pub const NO_RUNTIME: &str =
    "Bản cài này thiếu chương trình chạy AI (llama-server). Cài lại Zbook bản mới để dùng AI.";
pub const AI_PRIVATE: &str =
    "Model tải từ huggingface.co. Sau đó AI chạy hoàn toàn trên máy bạn, không cần mạng.";
pub const LOOK: &str = "Giao diện";
pub const THEME: &str = "Theme";
pub const LIGHT: &str = "Sáng";
pub const DARK: &str = "Tối";
pub const MONO: &str = "Đơn sắc sáng";
pub const MONO_DARK: &str = "Đơn sắc tối";
pub const MONO_BOTH: &str = "Đơn sắc";
pub const WOOD: &str = "Gỗ";
pub const FOLLOW_SYSTEM_HINT: &str = "Tự đổi bản sáng và bản tối cùng máy. Gỗ chỉ có một bản.";
pub const PAPER_COLOR: &str = "Màu trang PDF";
pub const PAPER_HINT: &str = "Dùng cho PDF mở lần đầu. Đổi riêng từng PDF ngay khi đọc.";
pub const PAPER_ORIGINAL: &str = "Gốc";
pub const PAPER_SOFT: &str = "Dịu";
pub const PAPER_DARK: &str = "Tối";
pub const NOTE_SIZE: &str = "Cỡ chữ";
pub const NOTE_FONT: &str = "Kiểu chữ";
pub const SANS: &str = "Không chân";
pub const SERIF: &str = "Có chân";
pub const SMALLER: &str = "Nhỏ hơn";
pub const BIGGER: &str = "Lớn hơn";
/// Câu mẫu; phần trong ngoặc nhọn là biến toán, in nghiêng có chân.
pub const NOTE_SAMPLE: &[(&str, bool)] = &[
    ("Biết thêm ", false),
    ("Y", true),
    (" thì mình đoán ", false),
    ("X", true),
    (" sát hơn, nhưng ", false),
    ("Y", true),
    (" vẫn ngẫu nhiên.", false),
];

// Thông báo
pub const UNDO: &str = "Hoàn tác";
pub const VIEW: &str = "Xem";

// Tìm trong nội dung
pub const ALL_KINDS: &str = "Tất cả";
pub const EXACT_PHRASE: &str = "Đúng cụm từ";
pub const CLOSE_SEARCH: &str = "Đóng tìm kiếm";
pub const SEARCH_RESULTS: &str = "Kết quả tìm";
pub const SCOPE: &str = "Phạm vi tìm";
pub const SCOPE_FILE: &str = "File này";
pub const SCOPE_PROJECT: &str = "Project này";
pub const SCOPE_ALL: &str = "Mọi project";
pub const RECENT_SEARCHES: &str = "Tìm gần đây";
pub const SEARCH_INTRO: &str = "Tìm chữ trong mọi PDF và ghi chú. Gõ không dấu cũng được.";
pub const FORGET: &str = "Xóa khỏi danh sách";
pub const FORGET_ALL: &str = "Xóa lịch sử tìm";
pub const NO_ACCENTS: &str = "Gõ không cần dấu";
pub const NO_RESULT_HINT: &str =
    "Có thể tài liệu dùng cách gọi khác, hoặc từ này nằm ở trang chưa nhận dạng xong.";
pub const NO_RESULT_HINT_READY: &str = "Có thể tài liệu dùng cách gọi khác. Thử ít từ hơn.";
pub const SEARCH_EVERYWHERE: &str = "Tìm trong mọi project";
pub const LOOSE: &str = "Không có đúng cụm này. Đây là các trang có đủ các từ.";
pub const ALL_TERMS: &str = "Có đủ các từ";
pub const REBUILDING: &str = "Đang dựng lại chỉ mục, kết quả sẽ có dần.";
pub const OCR_BLURRY: &str = "OCR mờ";
pub const NEW_HIT: &str = "Mới";
pub const HINT_LOOK: &str = "Xem";
pub const HINT_AGAIN: &str = "Tìm lại";
pub const SEARCH_ON: &str = "để tìm tiếp";
pub const FIND_IN_FILE: &str = "Tìm trong file";
pub const FIND_NEXT: &str = "Chỗ sau";
pub const FIND_PREVIOUS: &str = "Chỗ trước";
pub const FIND_IN_WHOLE_PROJECT: &str = "Tìm trong cả project";
pub const NOT_IN_FILE: &str = "Không có trong file này.";
pub const NOT_IN_PROJECT: &str = "Không có trong file này, cũng không có trong project.";
pub const CMD_BACK: &str = "Quay lại chỗ đang đọc";
pub const HINT_BESIDE_SHORT: &str = "Bên cạnh";

pub fn search_totals(count: u32, files: usize, loose: bool) -> String {
    let what = if loose { "trang" } else { "kết quả" };
    format!("{} {what}, {files} tài liệu", number(count))
}

pub fn more_hits(n: u32) -> String {
    format!("Xem thêm {} kết quả", number(n))
}

pub fn pending_pages(n: u32) -> String {
    format!(
        "Còn {} trang đang nhận dạng, kết quả có thể thiếu",
        number(n)
    )
}

pub fn failed_pages(n: usize) -> String {
    format!("{n} trang chưa nhận dạng được nên không tìm được.")
}

pub fn see_pages(n: usize) -> String {
    format!("Xem {n} trang")
}

pub fn more_pages(n: usize) -> String {
    format!("và {n} trang khác")
}

/// Tên file kèm số trang, ngắn, cho menu và chip.
pub fn at_page(title: &str, page: Option<u32>) -> String {
    page.map_or_else(
        || title.to_owned(),
        |n| format!("{title}, {}", self::page(n)),
    )
}

pub fn back_to(title: &str, page: Option<u32>) -> String {
    format!("Quay lại {}", at_page(title, page))
}

pub fn no_hits() -> String {
    search_totals_of(0, "")
}

fn search_totals_of(count: u32, rest: &str) -> String {
    if count == 0 {
        "0 kết quả".to_owned()
    } else {
        format!("{} kết quả{rest}", number(count))
    }
}

pub fn note_totals(count: u32, notes: usize) -> String {
    search_totals_of(count, &format!(", {notes} ghi chú"))
}

/// Phạm vi tìm: `6 PDF, 4 ghi chú`.
pub fn files(pdfs: usize, notes: usize) -> String {
    format!(
        "{} PDF, {} ghi chú",
        number(pdfs as u32),
        number(notes as u32)
    )
}

pub fn not_found(query: &str, place: &str) -> String {
    format!("Không thấy “{query}” trong {place}")
}

pub fn every_project() -> &'static str {
    "mọi project"
}

pub fn files_and(pdfs: usize, notes: usize) -> String {
    format!(
        "{} PDF và {} ghi chú",
        number(pdfs as u32),
        number(notes as u32)
    )
}

/// Không có gì ở loại đang lọc. `pdf`: đang lọc PDF.
pub fn not_in_kind(query: &str, pdf: bool) -> String {
    let what = if pdf { "PDF" } else { "ghi chú" };
    format!("Không có {what} nào chứa “{query}”")
}

/// Loại kia có bao nhiêu kết quả. `pdf`: loại kia là PDF.
pub fn elsewhere(n: u32, pdf: bool) -> String {
    format!("Có {} kết quả trong {}.", number(n), kind(pdf))
}

pub fn see_kind(n: u32, pdf: bool) -> String {
    format!("Xem {} kết quả trong {}", number(n), kind(pdf))
}

fn kind(pdf: bool) -> &'static str {
    if pdf { "PDF" } else { "ghi chú" }
}

pub fn see_in_project(n: u32) -> String {
    format!("Xem {} kết quả trong project", number(n))
}

pub fn find_count(at: usize, total: usize) -> String {
    format!("{} / {}", number(at as u32), number(total as u32))
}

pub fn follow_system() -> &'static str {
    if cfg!(windows) {
        "Theo Windows"
    } else if cfg!(target_os = "macos") {
        "Theo macOS"
    } else {
        "Theo hệ thống"
    }
}

/// `1.454`
pub fn number(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

pub fn read_of(read: u32, total: u32) -> String {
    format!("Đã đọc {}/{} trang", number(read), number(total))
}

pub fn read_part(read: u32, total: u32, percent: u32) -> String {
    format!(
        "Đã đọc {} trên {} trang, {percent}%",
        number(read),
        number(total)
    )
}

pub fn continue_at(title: &str, page: u32) -> String {
    format!("Đọc tiếp {title}, trang {page}")
}

pub fn chapters_of(title: &str) -> String {
    format!("Các chương của {title}")
}

pub fn more_passages(n: usize) -> String {
    format!("Xem thêm {n} đoạn")
}

pub fn only_pages(total: u32) -> String {
    format!("File này có {total} trang")
}

pub fn fold_heading(open: bool, title: &str) -> String {
    match open {
        true => format!("Gập {title}"),
        false => format!("Mở {title}"),
    }
}

pub fn still_stuck(n: usize) -> String {
    format!("Còn vướng {n}")
}

pub fn have_said(n: usize) -> String {
    format!("Đã diễn đạt {n}")
}

/// `tr. 370-391`, đếm từ 1.
pub fn page_range(pages: &std::ops::Range<u32>) -> String {
    let (from, to) = (pages.start + 1, pages.end);
    if from >= to {
        page(to)
    } else {
        format!("tr. {from}-{to}")
    }
}

pub fn mark_chapter(title: &str) -> String {
    format!("Đánh dấu đã đọc “{title}”")
}

pub fn marks_for(title: &str) -> String {
    format!("Đánh dấu {title}")
}

pub fn marked_read(n: u32, of: &str) -> String {
    format!("Đã đánh dấu đọc {} của {of}", pages(n))
}

pub fn marked_unread(n: u32, of: &str) -> String {
    format!("Đã đánh dấu chưa đọc {} của {of}", pages(n))
}

pub fn skipped(n: u32, of: &str) -> String {
    format!("Đã bỏ qua {} của {of}", pages(n))
}

pub fn counted(n: u32, of: &str) -> String {
    format!("Đã tính lại {} của {of}", pages(n))
}

pub fn mark_range_title(title: &str) -> String {
    format!("Đánh dấu trang của “{title}”")
}

pub fn out_of(n: u32) -> String {
    format!("trên {}", number(n))
}

pub fn mark_n_pages(n: u32) -> String {
    format!("Đánh dấu {}", pages(n))
}

/// Thanh đang chọn phần đã đọc: `Đã chọn 3 chương, 120 trang`.
pub fn picked(files: usize, chapters: usize, n: u32) -> String {
    let mut parts = Vec::new();
    if files > 0 {
        parts.push(format!("{files} PDF"));
    }
    if chapters > 0 {
        parts.push(format!("{chapters} chương"));
    }
    if parts.is_empty() {
        return "Chưa chọn phần nào".to_owned();
    }
    parts.push(pages(n));
    format!("Đã chọn {}", parts.join(", "))
}

pub fn picked_part(files: usize, chapters: usize) -> String {
    match (files, chapters) {
        (0, n) => format!("{n} chương"),
        (n, 0) => format!("{n} PDF"),
        (f, c) => format!("{f} PDF và {c} chương"),
    }
}

pub fn pages(n: u32) -> String {
    format!("{} trang", number(n))
}

pub fn page_n(n: u32) -> String {
    format!("Trang {n}")
}

pub fn page(n: u32) -> String {
    format!("tr. {n}")
}

pub fn page_of(n: u32, total: u32) -> String {
    format!("tr. {n} / {total}")
}

pub fn not_started(total: Option<u32>) -> String {
    match total {
        Some(n) => format!("{NOT_STARTED}, {}", pages(n)),
        None => NOT_STARTED.to_owned(),
    }
}

pub fn expressed(n: u32) -> String {
    format!("{n} đoạn đã diễn đạt.")
}

/// Nhãn của dòng việc nền ở chân sidebar.
pub fn jobs(label: &str) -> String {
    format!("{JOBS}: {label}")
}

fn of_pages((done, total): (u32, u32)) -> String {
    format!("{}/{}", number(done), number(total))
}

/// Dòng dưới tên file trong bảng Việc nền.
pub fn ocr_left(at: (u32, u32), minutes: Option<u32>) -> String {
    let left = minutes.map(|m| format!(", {}", time_left(u64::from(m) * 60)));
    format!("{}{}", ocr(at.0, at.1), left.unwrap_or_default())
}

pub fn ocr_paused_at(at: (u32, u32)) -> String {
    format!("Đã tạm dừng ở {}", of_pages(at))
}

pub fn ocr_resting(at: (u32, u32)) -> String {
    format!("Tạm nghỉ khi AI trả lời, {}", of_pages(at))
}

pub fn job_queued(at: (u32, u32)) -> String {
    match at {
        (0, total) => format!("{JOB_QUEUED}, {}", pages(total)),
        at => format!("{JOB_QUEUED}, {}", of_pages(at)),
    }
}

pub fn reading_text(done: u32, total: u32) -> String {
    format!("Đang lấy chữ, {} trang", of_pages((done, total)))
}

pub fn pages_failed(n: u32) -> String {
    format!("{} chưa nhận dạng được", pages(n))
}

pub fn retry_failed(n: u32) -> String {
    format!("{RETRY} {}", pages(n))
}

pub fn rest_found(n: u32) -> String {
    format!("{} còn lại đã tìm được.", pages(n))
}

pub fn just_recognized(title: &str, n: u32) -> String {
    format!("{title} vừa nhận dạng xong {}", pages(n))
}

// Thanh dưới của pane PDF
pub fn ocr_paused(at: (u32, u32)) -> String {
    format!("Đã tạm dừng, {}", of_pages(at))
}

pub fn ocr_rests(at: (u32, u32)) -> String {
    format!("Tạm nghỉ, {}", of_pages(at))
}

pub fn ocr(done: u32, total: u32) -> String {
    format!("Nhận dạng chữ {done}/{total}")
}

/// Mở app bằng bản sao lưu. `when` là ngày giờ của bản đó.
pub fn restored(when: Option<&str>) -> String {
    let from = when.map_or_else(String::new, |w| format!(" lúc {w}"));
    format!("Dữ liệu bị hỏng nên Zbook mở bản sao lưu{from}. File hỏng vẫn được giữ lại.")
}

pub const DATA_LOST: &str =
    "Dữ liệu bị hỏng và không có bản sao lưu nào dùng được. File hỏng vẫn được giữ lại.";

pub const CANNOT_START: &str = "Zbook chưa mở được dữ liệu";
pub const CANNOT_START_HINT: &str = "Chưa có gì bị xóa. Đóng Zbook, xử lý lỗi bên dưới rồi mở lại.";

pub fn log_at(path: &str) -> String {
    format!("Chi tiết nằm trong {path}")
}

/// Tên của ghi chú kèm một PDF, cũng là tên file.
pub fn companion_title(pdf: &str) -> String {
    format!("Ghi chú {pdf}")
}

/// Các file vừa thêm mà không đọc được.
pub fn unreadable(titles: &[String]) -> String {
    match titles {
        [one] => format!("Không đọc được {one}"),
        [first, rest @ ..] => format!("Không đọc được {first} và {} file khác", rest.len()),
        [] => String::new(),
    }
}

pub fn drive(name: &str) -> String {
    format!("Ổ {name}")
}

pub fn drive_off(name: &str) -> String {
    format!("Ổ đĩa {name} chưa được kết nối")
}

pub fn file_changed_body(path: &str) -> String {
    format!(
        "{path} khác với bản bạn đã đọc. Dùng bản mới thì tiến độ, highlight và ghi chú vẫn còn; \
         trang đã đọc tính theo số trang."
    )
}

/// `count`: số PDF của project cùng nằm trên ổ này. `page` đếm từ 1.
pub fn drive_off_body(count: usize, page: Option<u32>) -> String {
    let (what, these) = match count {
        0 | 1 => ("File này".to_owned(), "file này"),
        n => (format!("{n} PDF trong project"), "các file này"),
    };
    let at = page.map(|p| format!(" ở trang {p}")).unwrap_or_default();
    format!(
        "{what} nằm trên ổ này. Cắm ổ vào thì file tự mở lại{at}. \
         Trong lúc đó bạn vẫn tìm được chữ trong {these}."
    )
}

pub fn last_seen(path: &str) -> String {
    format!("Lần cuối thấy ở {path}. Highlight, ghi chú và tiến độ vẫn còn.")
}

pub fn row_actions(name: &str) -> String {
    format!("{ROW_ACTIONS} với {name}")
}

pub fn empty_title(project: &str) -> String {
    format!("{project} chưa có tài liệu")
}

pub fn unread_summary(pdfs: usize, total: u32) -> String {
    format!("{NOT_STARTED}. {pdfs} PDF, {}.", pages(total))
}

pub fn fresh_summary(pdfs: usize, total: u32) -> String {
    format!("{pdfs} PDF, {}. {NOT_STARTED}.", pages(total))
}

pub fn ocr_note(name: &str) -> String {
    format!(
        "Bạn đọc được mọi file ngay bây giờ. {name} là bản quét, trang nào nhận dạng chữ xong thì tìm được trang đó."
    )
}

pub fn overview_of(project: &str) -> String {
    format!("Tổng quan của {project}")
}

pub fn create_from(n: usize) -> String {
    if n == 0 {
        CREATE_PROJECT.to_owned()
    } else {
        format!("{CREATE_PROJECT} từ {n} PDF")
    }
}

pub fn more_files(n: usize) -> String {
    format!("và {n} file nữa")
}

pub fn folder_has_notes(n: usize) -> String {
    format!("Thư mục này đã có {n} ghi chú. Chúng sẽ hiện trong project.")
}

pub fn remove_project_title(name: &str) -> String {
    format!("Gỡ “{name}” khỏi Zbook?")
}

/// `place`: một trong các nhãn `DROP_OPEN_*`.
pub fn drop_add_open(project: &str, place: &str) -> String {
    format!("Thêm vào {project} và {}", place.to_lowercase())
}

pub fn drop_add(n: usize, project: &str) -> String {
    format!("Thêm {n} PDF vào {project}")
}

pub fn pdf_count(n: usize) -> String {
    format!("{n} PDF")
}

pub fn into_folder(name: &str) -> String {
    format!("Chuyển vào “{name}”")
}

/// `folder` là `None` khi ra ngoài mọi thư mục.
pub fn moved(count: usize, first: &str, folder: Option<&str>) -> String {
    let what = match count {
        1 => format!("“{first}”"),
        n => format!("{n} mục"),
    };
    match folder {
        Some(folder) => format!("Đã chuyển {what} vào “{folder}”"),
        None => format!("Đã đưa {what} ra ngoài cùng"),
    }
}

/// Project của bản cũ vừa được xếp thành một cây. `stayed`: số ghi chú còn ở ngoài.
pub fn tidied(pdfs: usize, notes: usize, stayed: usize) -> Option<String> {
    let mut done = Vec::new();
    if pdfs > 0 {
        done.push(format!("{pdfs} PDF vào “{PDF_FOLDER}”"));
    }
    if notes > 0 {
        done.push(format!("{notes} ghi chú vào “{NOTES_FOLDER}”"));
    }
    let left = match stayed {
        0 => String::new(),
        n => format!(" {n} ghi chú ở nguyên chỗ cũ để không hỏng liên kết hoặc chữ chưa lưu."),
    };
    (!done.is_empty()).then(|| format!("Đã xếp {}.{left}", done.join(" và ")))
}

pub fn dissolved(name: &str) -> String {
    format!("Đã gỡ thư mục “{name}”. File bên trong vẫn còn.")
}

pub fn not_moved(first: &str, more: usize) -> String {
    match more {
        0 => first.to_owned(),
        n => format!("{first} (và {n} mục khác)"),
    }
}

/// Dòng không dời được, và vì sao.
pub fn stayed(name: &str, why: &str) -> String {
    format!("“{name}” vẫn ở chỗ cũ: {why}")
}

pub fn create_folder(name: &str) -> String {
    format!("Tạo thư mục “{name}”")
}

pub fn move_title(count: usize, first: &str) -> String {
    match count {
        1 => format!("Chuyển “{first}” vào thư mục"),
        n => format!("Chuyển {n} mục vào thư mục"),
    }
}

pub fn picked_rows(count: usize) -> String {
    format!("{count} mục đang chọn")
}

pub fn find_content(query: &str) -> String {
    format!("Tìm “{query}” trong nội dung")
}

pub fn create_note(name: &str) -> String {
    format!("Tạo ghi chú “{name}”")
}

pub fn clear_title(name: &str) -> String {
    format!("Xóa dữ liệu của “{name}”")
}

/// Kể ba ghi chú đầu, còn lại đếm.
fn some_notes(names: &[gpui::SharedString]) -> String {
    const NAMED: usize = 3;
    let named = names[..names.len().min(NAMED)].join(", ");
    match names.len().saturating_sub(NAMED) {
        0 => named,
        more => format!("{named} và {more} ghi chú khác"),
    }
}

pub fn clear_kept(notes: &[gpui::SharedString]) -> String {
    let notes = some_notes(notes);
    format!("Giữ lại vì còn nhắc sách khác hoặc còn chữ chưa lưu: {notes}")
}

pub fn clear_marks(highlights: u32, stuck: u32) -> String {
    let mut parts = Vec::new();
    if highlights > 0 {
        parts.push(format!("{} highlight", number(highlights)));
    }
    if stuck > 0 {
        parts.push(format!("{} đoạn đã đánh dấu vướng", number(stuck)));
    }
    parts.join(", ")
}

pub fn clear_progress(read: u32) -> String {
    let what = if read > 0 {
        format!("{} đã đọc và chỗ đang đọc", pages(read))
    } else {
        "Thời gian xem và chỗ đang đọc".to_owned()
    };
    format!("{what}. Sách trở về như chưa mở.")
}

pub fn clear_speech(bytes: u64) -> String {
    format!("{}, muốn nghe lại thì phải tạo lại", space(bytes))
}

pub fn clear_ai(turns: u32, attempts: u32) -> String {
    let mut parts = Vec::new();
    if turns > 0 {
        parts.push(format!("{} lượt hỏi, giải nghĩa, tóm tắt", number(turns)));
    }
    if attempts > 0 {
        parts.push(format!("{} lời bạn tự diễn đạt", number(attempts)));
    }
    parts.join(", ")
}

pub fn clear_elsewhere(projects: &str) -> String {
    format!("Sách này cũng nằm trong {projects}, nên các phần đó cũng mất ở đấy.")
}

pub fn cleared(name: &str) -> String {
    format!("Đã xóa phần đã chọn của {name}")
}

/// `more`: có phần khác đã xóa xong.
pub fn clear_missed(notes: &[gpui::SharedString], more: bool) -> String {
    let notes = some_notes(notes);
    if !more {
        return format!("Chưa xóa được ghi chú: {notes}.");
    }
    format!("Chưa xóa được ghi chú: {notes}. Các phần khác đã xóa xong.")
}

pub fn removed_pdf(name: &str) -> String {
    format!("Đã gỡ {name}. File gốc vẫn còn trên máy.")
}

pub fn trashed_note(name: &str) -> String {
    format!("Đã chuyển {name} vào Thùng rác")
}

pub fn duplicate(name: &str) -> String {
    format!("{name} đã có trong project")
}

pub fn duplicates(n: usize) -> String {
    format!("{n} file đã có trong project")
}

/// Sau khi thêm PDF. `None` khi không có gì để nói.
pub fn added(added: usize, skipped: usize) -> Option<String> {
    let skip = format!("Bỏ qua {skipped} file không phải PDF.");
    match (added, skipped) {
        (0, 0) => None,
        (0, _) => Some(skip),
        (n, 0) => Some(format!("Đã thêm {n} PDF.")),
        (n, _) => Some(format!("Đã thêm {n} PDF. {skip}")),
    }
}

pub fn failed(what: &str) -> String {
    format!("Chưa làm được: {what}")
}

pub fn px(n: u32) -> String {
    format!("{n} px")
}

pub fn words(n: usize) -> String {
    format!("{} từ", number(n as u32))
}

pub fn close_named(name: &str) -> String {
    format!("Đóng {name}")
}

/// "2 đoạn giống nhau" trong màn so hai bản.
pub fn same_parts(n: usize) -> String {
    format!("… {} đoạn giống nhau", number(n as u32))
}

pub fn clock(ms: i64, now: &Zoned) -> String {
    let at = local(ms, now);
    format!("{:02}:{:02}", at.hour(), at.minute())
}

pub fn reloaded(clock: &str) -> String {
    format!("Đã nạp bản mới lúc {clock}")
}

/// Giờ của bản nháp: "lúc 15:04 hôm qua".
pub fn draft_at(ms: i64, now: &Zoned) -> String {
    let day = day(ms, now);
    let day = match day.as_str() {
        "Hôm nay" => "hôm nay".to_owned(),
        "Hôm qua" => "hôm qua".to_owned(),
        _ => format!("ngày {day}"),
    };
    format!("lúc {} {day}", clock(ms, now))
}

/// Bản được giữ thêm mang tên này.
pub fn kept_as(who: &str, title: &str) -> String {
    format!("{who} được lưu thành “{title} (2)”")
}

fn local(ms: i64, now: &Zoned) -> Zoned {
    Timestamp::from_millisecond(ms)
        .unwrap_or(Timestamp::UNIX_EPOCH)
        .to_zoned(now.time_zone().clone())
}

fn days_ago(at: &Zoned, now: &Zoned) -> i32 {
    now.date()
        .since(at.date())
        .map_or(0, |span| span.get_days())
}

/// `Hôm nay`, `Hôm qua`, `20 tháng 12`, `3 tháng 1, 2025`.
pub fn day(ms: i64, now: &Zoned) -> String {
    let at = local(ms, now);
    match days_ago(&at, now) {
        0 => "Hôm nay".to_owned(),
        1 => "Hôm qua".to_owned(),
        _ if at.year() == now.year() => format!("{} tháng {}", at.day(), at.month()),
        _ => format!("{} tháng {}, {}", at.day(), at.month(), at.year()),
    }
}

/// `Lần trước, hôm qua 22:40`
pub fn last_time(ms: i64, now: &Zoned) -> String {
    let at = local(ms, now);
    let day = day(ms, now);
    let day = match day.as_str() {
        "Hôm nay" => "hôm nay",
        "Hôm qua" => "hôm qua",
        other => other,
    };
    format!("Lần trước, {day} {:02}:{:02}", at.hour(), at.minute())
}

/// Dòng phụ trong menu project.
pub fn project_sub(p: &ProjectSummary, current: bool, now: &Zoned) -> String {
    if p.folder_missing {
        return FOLDER_MISSING.to_owned();
    }
    if current {
        return format!("{} PDF, {} ghi chú", p.pdf_count, p.note_count);
    }
    let Some(ms) = p.opened_ms else {
        return "Chưa mở lần nào".to_owned();
    };
    match days_ago(&local(ms, now), now) {
        0 => "Mở hôm nay".to_owned(),
        1 => "Mở hôm qua".to_owned(),
        n @ 2..=6 => format!("Mở {n} ngày trước"),
        _ => format!("Mở {}", day(ms, now)),
    }
}

// AI học tập (docs/ui/ai.md)
pub const ASK: &str = "Hỏi";
pub const CHECK: &str = "Kiểm tra ý hiểu";
pub const DEFINE: &str = "Giải nghĩa";
pub const FOLD_CARD: &str = "Thu thành chấm ở lề";
pub const FOLD_BLOCK: &str = "Thu gọn";
pub const NOT_IN_THE_NOTE: &str = "Không lưu vào ghi chú";
pub const YOUR_WORDS: &str = "Bạn viết";
pub const THE_SOURCE: &str = "Tài liệu";
pub const MORE_ACTIONS: &str = "Thêm thao tác";
pub const YOUR_ANSWER: &str = "Câu trả lời của bạn";
pub const TRY_ANSWER: &str = "Thử trả lời một câu";
pub const SEND: &str = "Gửi";
pub const MORE_HINT: &str = "Gợi ý thêm";
pub const EXPLAIN_STEP: &str = "Giải thích bước này";
pub const NEXT_STEP: &str = "Giải thích bước sau";
pub const REWRITE: &str = "Viết lại một câu";
pub const COPY_QUOTE: &str = "Copy câu trích";
pub const COPY_MEANING: &str = "Copy lời giải nghĩa";
pub const COPY_EXPLANATION: &str = "Copy lời giải thích";
pub const EXPLANATION: &str = "Giải thích";
pub const YOU_WROTE: &str = "Bạn đã viết";
pub const NOT_MATCHED: &str = "Ý này chưa khớp với câu gốc.";
pub const NOT_JUDGED: &str =
    "Mình chưa đủ căn cứ để nói câu này khớp hay chưa. Đây là câu gốc để bạn so.";
pub const STOP: &str = "Dừng";
pub const ASK_AGAIN: &str = "Hỏi lại";
pub const STOPPED: &str = "Đã dừng.";
pub const AI_UNSURE: &str = "Mình chưa có câu trả lời khớp với tài liệu. Bạn đọc lại đoạn này nhé.";
pub const AI_FAILED: &str = "AI chưa trả lời được lần này.";
pub const AI_REFUSED: &str = "Đoạn này có thể dài quá sức của model. Thử chọn đoạn ngắn hơn.";
pub const NO_TEXT_HERE: &str = "Đoạn này chưa có chữ để hỏi. Đợi nhận dạng chữ xong rồi thử lại.";
pub const GENERAL_KNOWLEDGE: &str = "Kiến thức chung, không có trong tài liệu";
pub const HOW_DO_YOU_SEE_IT: &str = "Bạn hiểu đoạn này thế nào?";
pub const OWN_WORDS: &str = "Viết bằng lời của bạn";
pub const RUN_CHECK: &str = "Kiểm tra";
pub const CHECK_AGAIN: &str = "Kiểm lại";
pub const FIX_AND_CHECK: &str = "Sửa và kiểm lại";
pub const CHECK_ANYWAY: &str = "Vẫn kiểm tra";
pub const NO_LEAD: &str = "Mình chưa có câu dẫn đủ chắc. Bạn đọc thẳng câu gốc này:";
pub const NO_REMARK: &str = "Mình chưa đủ chắc để nhận xét câu này. Bạn so thẳng với câu gốc:";
pub const TOO_LONG_TO_CHECK: &str =
    "Đoạn này dài quá để đối chiếu cho chắc. Bôi đen đoạn ngắn hơn, khoảng một trang sách.";
pub const READS_ONLY_THE_START: &str = "Đoạn này dài, AI chỉ đọc phần đầu.";
pub const REASON_UNFINISHED: &str = "Lý do ở khối trước còn viết dở. Gửi nó hoặc bấm Thôi đã nhé.";
pub const QUESTION_UNFINISHED: &str = "Câu hỏi trước còn dở, mở lại cho bạn.";
pub const TOO_CLOSE: &str = "Câu này gần giống nguyên văn. Thử nói bằng lời của bạn.";
pub const DISAGREE: &str = "Tôi không đồng ý";
pub const WHY_DISAGREE: &str = "Vì sao? Bỏ trống cũng được";
pub const READ_AGAIN: &str = "Đọc lại nguồn";
pub const NEVER_MIND: &str = "Thôi";
pub const STILL_NOT_MATCHED: &str = "Đã đọc lại tài liệu. Ý này vẫn chưa khớp.";
pub const SAVE_MY_WORDS: &str = "Lưu lời của bạn vào ghi chú";
pub const COMPARE_YOURSELF: &str = "Đặt câu gốc cạnh lời của bạn để tự so.";
pub const V_MATCH: &str = "Khớp";
pub const V_CONFLICT: &str = "Chưa khớp";
pub const V_ELSEWHERE: &str = "Không có trong đoạn này";
pub const V_UNSURE: &str = "Chưa chắc";
pub const V_MISSING: &str = "Còn thiếu";
pub const V_CHECKING: &str = "Đang kiểm lại";
pub const MAY_STILL_HOLD: &str = "Có thể vẫn đúng, chỉ là đoạn này không nói.";
pub const CANNOT_TELL: &str = "Mình chưa phân định được ý này. Bạn so hai câu trên nhé.";
pub const JUST_CHECKED: &str = "Vừa kiểm lại";
pub const LINK_IDEAS: &str = "Nối ý";
pub const AI_STARTING: &str = "Đang khởi động AI…";
pub const AI_READING: &str = "Đang đọc đoạn này…";
pub const AI_CHECKING_HINT: &str = "Đang soạn câu dẫn…";
pub const AI_KEY_POINTS: &str = "Đang tìm ý chính của đoạn…";
pub const AI_COVERAGE: &str = "Đang xem còn thiếu ý nào…";
pub const AI_SECOND_CHECK: &str = "Đang kiểm lần thứ hai…";
pub const AI_SLOWER: &str = "GPU đang thiếu bộ nhớ, AI sẽ chậm hơn";
pub const AI_ON_CPU: &str = "Không dùng được GPU, AI chạy bằng CPU nên chậm hơn";
pub const PICK_MODEL: &str = "Chọn file có sẵn";
pub const CHECKING_MODEL: &str = "Đang kiểm tra file model, mất khoảng nửa phút. Bạn cứ đọc tiếp.";
pub const AI_DOWN: &str =
    "AI đang tắt. Đã tự khởi động lại mà chưa được. Câu hỏi của bạn vẫn còn đây.";
pub const AI_WAITING: &str = "AI vừa ngắt giữa chừng. Câu hỏi của bạn vẫn còn đây.";

pub const ASK_PROJECT: &str = "Hỏi về tài liệu trong project";
pub const ABOUT_SELECTION: &str = "Về đoạn đang chọn";
pub const EDIT_QUESTION: &str = "Sửa câu hỏi";
pub const AI_SEARCHING: &str = "Đang tìm trong tài liệu…";
pub const NOT_READ_YET: &str = "Bạn chưa đọc phần này.";
pub const WRITE_GUESS: &str = "Viết phỏng đoán";
pub const ASK_ANYWAY: &str = "Vẫn hỏi";
pub const SKIP_GUESS: &str = "Bỏ qua, vẫn hỏi";
pub const YOUR_GUESS: &str = "Phỏng đoán của bạn";
pub const I_LEARNED_THIS: &str = "Tôi đã học phần này rồi";
pub const NOT_FOUND_TO_ASK: &str = "Không thấy trong tài liệu của project.";
pub const CMD_ASK: &str = "Hỏi về tài liệu";
pub const ASK_NEEDS_PDF: &str = "Mở một PDF rồi hỏi về nó.";

pub const SUMMARY: &str = "Tóm tắt";
pub const COPY_SUMMARY: &str = "Copy lời tóm tắt";
pub const MAIN_IDEA: &str = "Theo bạn, ý chính của phần này là gì?";
pub const WRITE_MAIN_IDEA: &str = "Viết ý chính trong một câu";
pub const SUM_UP_ANYWAY: &str = "Vẫn tóm tắt";
pub const AI_SUMMING_UP: &str = "Đang tóm tắt…";
/// Ghi chú của một project không đang mở.
pub fn note_in(title: &str, project: &str) -> String {
    format!("{title} (project {project})")
}

pub const PASSAGE_MISSING: &str = "Chưa thấy đoạn này trong bản mới của PDF. Thẻ vẫn dùng đoạn cũ, còn lời bạn viết thì không tính vào tiến độ.";
pub const PASSAGE_GONE: &str =
    "Không còn thấy đoạn này trong PDF nên chưa trích được. Lời của bạn vẫn ở trong thẻ.";
pub const TOO_LONG_TO_SUM_UP: &str = "Phần này dài hơn mức AI đọc được một lần nên chỉ có dàn ý. Hỏi từng mục, hoặc bôi đen một đoạn.";

/// Phần sách đang được tóm tắt. `pages` đếm từ 0.
pub fn part(title: Option<&str>, at: &Range<u32>) -> String {
    let at = match at.end - at.start {
        0 | 1 => page(at.start + 1),
        _ => format!("tr. {} đến {}", at.start + 1, at.end),
    };
    match title {
        Some(title) => format!("{title}, {at}"),
        None => at,
    }
}

pub fn more_items(n: usize) -> String {
    format!("Còn {n} mục nữa")
}

pub fn left_out(n: u32) -> String {
    format!("Chưa tính {} bạn chưa đọc.", pages(n))
}

pub fn open_page(page: u32) -> String {
    format!("Mở trang {page}")
}

pub fn also_unread(page: u32) -> String {
    format!("Trang {page} cũng nói về điều này, bạn chưa đọc.")
}

pub fn learned(n: u32) -> String {
    format!("Đã đánh dấu đọc {}", pages(n))
}

pub fn not_searchable(waiting: u32) -> String {
    format!(
        "Còn {} đang nhận dạng chữ, chưa tìm được trong đó.",
        pages(waiting)
    )
}

pub fn search_for(terms: &str) -> String {
    format!("Tìm “{terms}”")
}

/// Câu hỏi gửi cho model khi người học bôi đen rồi bấm Hỏi mà không gõ gì.
pub fn stuck_on(term: &str) -> String {
    if term.chars().count() > 200 {
        "Tôi chưa hiểu đoạn này.".into()
    } else {
        format!("Tôi chưa hiểu chỗ này: “{term}”")
    }
}

pub fn quoted(text: &str) -> String {
    format!("“{text}”")
}

pub fn needs_model(name: &str, bytes: u64) -> String {
    let size = gb(bytes);
    format!(
        "Cần một model AI trên máy này. Tải {name} một lần ({size} GB), sau đó chạy không cần mạng."
    )
}

/// Hệ thập phân, như trang tải và trình quản lý file ghi.
fn gb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1e9).replace('.', ",")
}

pub fn get_model(bytes: u64) -> String {
    format!("Tải {} GB", gb(bytes))
}

pub fn freed(bytes: u64) -> String {
    let gb = gb(bytes);
    format!("Giải phóng {gb} GB. Muốn dùng lại model này thì phải tải lại.")
}

pub fn size_of_model(bytes: u64) -> String {
    format!("{} GB", gb(bytes))
}

pub fn model_not_removed(why: &str) -> String {
    format!("Không xóa được file model: {why}")
}

pub fn use_model(name: &str) -> String {
    format!("Dùng {name}")
}

pub fn vram(gb: f32) -> String {
    format!("Dùng khoảng {gb:.1} GB VRAM").replace('.', ",")
}

pub fn loading_percent(percent: u32) -> String {
    format!("Đang tải {percent}%")
}

/// Một dòng ở góc dưới sidebar.
pub fn loading_model(download: &Download) -> String {
    match download.state {
        Loading::Offline => "Mất mạng, chờ tải tiếp model".to_owned(),
        Loading::Checking => "Đang kiểm tra file model".to_owned(),
        _ => format!("Đang tải model, {}%", download.percent()),
    }
}

/// `1,1/2,6 GB, 9 MB/giây, còn khoảng 3 phút`
pub fn download(download: &Download) -> String {
    let at = if download.total < 1_000_000_000 {
        let mb = |bytes: u64| bytes / 1_000_000;
        format!("{}/{} MB", mb(download.got), mb(download.total))
    } else {
        format!("{}/{} GB", gb(download.got), gb(download.total))
    };
    match &download.state {
        Loading::Running { rate } => match rate.filter(|rate| *rate > 0) {
            Some(rate) => {
                let left = download.total.saturating_sub(download.got) / rate;
                format!("{at}, {}, {}", speed(rate), time_left(left))
            }
            None => at,
        },
        Loading::Paused => format!("Đã tạm dừng ở {at}"),
        Loading::Offline => format!("Mất mạng ở {at}. Có mạng lại sẽ tự tải tiếp."),
        Loading::Checking => "Đã tải xong, đang kiểm tra file".to_owned(),
        Loading::Damaged => "File tải về không khớp bản gốc nên chưa dùng.".to_owned(),
        Loading::NoSpace { need, free } => format!(
            "Cần {} GB, gồm phần chừa lại cho ghi chú. Ổ đĩa còn {} GB.",
            gb(*need),
            gb(*free)
        ),
        Loading::Unwritable(dir) => format!("Không ghi được vào {}", dir.display()),
        Loading::Failed(why) => format!("Chưa tải được: {why}"),
    }
}

fn speed(rate: u64) -> String {
    match rate as f64 / 1e6 {
        mb if mb >= 10.0 => format!("{mb:.0} MB/giây"),
        mb if mb >= 1.0 => format!("{mb:.1} MB/giây").replace('.', ","),
        mb => format!("{:.0} KB/giây", mb * 1e3),
    }
}

fn time_left(seconds: u64) -> String {
    match seconds.div_ceil(60) {
        0 | 1 => "còn chưa tới 1 phút".to_owned(),
        minutes if minutes < 90 => format!("còn khoảng {minutes} phút"),
        minutes => format!("còn khoảng {} giờ", (minutes + 30) / 60),
    }
}

/// Nhãn của lời AI trong ghi chú, ví dụ `Từ AI, Giải nghĩa “kỳ vọng”`.
pub fn from_ai(what: &str, of: Option<&str>) -> String {
    let of = of.map(|of| format!(" {}", quoted(of))).unwrap_or_default();
    format!("Từ AI, {what}{of}")
}

pub fn general_knowledge(text: &str) -> String {
    format!("{GENERAL_KNOWLEDGE}: {text}")
}

pub fn this_step(step: &str) -> String {
    format!("Bước này: {step}")
}

pub fn comparing(at: usize, total: usize) -> String {
    format!("Đang so câu {at}/{total}…")
}

/// Chỉ nói vị trí của ý còn thiếu, không viết hộ.
pub fn missing_at(opening: &str) -> String {
    format!("Ý ở câu gốc bắt đầu bằng “{opening}…”")
}

pub fn file_page(title: &str, page: u32) -> String {
    format!("{title} · {page}")
}

pub fn ask_too_long(pages: u32) -> String {
    format!("Chỉ hỏi được đoạn dài tối đa {pages} trang")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Zoned {
        "2026-12-24T09:00:00+00:00[UTC]".parse().unwrap()
    }

    fn ms(s: &str) -> i64 {
        s.parse::<Timestamp>().unwrap().as_millisecond()
    }

    #[test]
    fn days_read_like_the_screens() {
        assert_eq!(day(ms("2026-12-24T00:10:00Z"), &now()), "Hôm nay");
        assert_eq!(day(ms("2026-12-23T23:50:00Z"), &now()), "Hôm qua");
        assert_eq!(day(ms("2026-12-20T08:00:00Z"), &now()), "20 tháng 12");
        assert_eq!(day(ms("2025-01-03T08:00:00Z"), &now()), "3 tháng 1, 2025");
        assert_eq!(
            last_time(ms("2026-12-23T22:40:00Z"), &now()),
            "Lần trước, hôm qua 22:40"
        );
    }

    #[test]
    fn numbers_use_dots() {
        assert_eq!(number(276), "276");
        assert_eq!(number(1454), "1.454");
        assert_eq!(number(1234567), "1.234.567");
        assert_eq!(read_of(276, 1454), "Đã đọc 276/1.454 trang");
    }
}
