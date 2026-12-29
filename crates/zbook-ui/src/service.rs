//! Hợp đồng giữa giao diện và phần còn lại của app. UI không gọi SQLite, không đọc đĩa: mọi việc như vậy nằm
//! sau [`LibraryService`] và trả về [`Task`] (07 mục 4.1, 4.3).

use anyhow::Result;
use gpui::{App, RenderImage, SharedString, Task};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use zbook_core::anchor::{LinkTarget, TextPos};
use zbook_core::query::Query;
use zbook_core::reading::ReadEvent;
use zbook_core::workspace::{TabKind, Workspace};
use zbook_core::{DocId, FolderId, NoteId, PageIx, ProjectId};

use crate::model::progress::{ProgressData, count, cut, join, overlap};
use crate::model::reading::ReadPlace;
use crate::model::search::{GroupKey, HitPos, SearchHit, SearchRequest, SearchResults};
use crate::theme::ThemeMode;

/// Một hàng trong sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum ItemId {
    Pdf(DocId),
    Note(NoteId),
}

impl From<ItemId> for TabKind {
    fn from(item: ItemId) -> Self {
        match item {
            ItemId::Pdf(id) => Self::Pdf(id),
            ItemId::Note(id) => Self::Note(id),
        }
    }
}

impl ItemId {
    pub fn from_tab(kind: TabKind) -> Option<Self> {
        match kind {
            TabKind::Pdf(id) => Some(Self::Pdf(id)),
            TabKind::Note(id) => Some(Self::Note(id)),
            TabKind::Progress => None,
        }
    }

    pub fn is_pdf(self) -> bool {
        matches!(self, Self::Pdf(_))
    }
}

/// Một dòng của cây trong sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Entry {
    Folder(FolderId),
    Item(ItemId),
}

impl From<ItemId> for Entry {
    fn from(item: ItemId) -> Self {
        Self::Item(item)
    }
}

impl Entry {
    pub fn item(self) -> Option<ItemId> {
        match self {
            Self::Item(item) => Some(item),
            Self::Folder(_) => None,
        }
    }

    pub fn folder(self) -> Option<FolderId> {
        match self {
            Self::Folder(id) => Some(id),
            Self::Item(_) => None,
        }
    }
}

/// Thư mục người dùng xếp trong project. PDF và ghi chú dùng chung một cây.
#[derive(Clone, Debug, PartialEq)]
pub struct FolderItem {
    pub id: FolderId,
    pub parent: Option<FolderId>,
    pub name: SharedString,
    /// Thư mục thật trên đĩa, nơi ghi chú bên trong nằm. PDF không nằm ở đây.
    pub path: PathBuf,
    pub sort_key: String,
}

/// Hai loại file của project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Group {
    Pdf,
    Note,
}

impl Group {
    pub const ALL: [Self; 2] = [Self::Pdf, Self::Note];

    pub fn of(item: ItemId) -> Self {
        if item.is_pdf() { Self::Pdf } else { Self::Note }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn other(self) -> Self {
        match self {
            Self::Pdf => Self::Note,
            Self::Note => Self::Pdf,
        }
    }
}

/// Đưa một dòng tới chỗ mới.
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    pub entry: Entry,
    /// `None`: ngoài mọi thư mục.
    pub to: Option<FolderId>,
    /// Thứ tự trong cả cây, chung cho thư mục, PDF và ghi chú.
    pub key: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewFolder {
    /// Dựng lại đúng thư mục vừa gỡ.
    pub id: Option<FolderId>,
    pub parent: Option<FolderId>,
    /// Đã có tên này thì thêm số.
    pub name: String,
    /// `None`: cuối danh sách.
    pub key: Option<String>,
    /// Dời luôn các dòng này vào thư mục mới; `to` của chúng bị bỏ qua.
    pub entries: Vec<Move>,
}

/// Cây sau một thao tác sắp xếp.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arrangement {
    /// Như [`PdfItem::rev`].
    pub rev: u64,
    pub folders: Vec<FolderItem>,
    pub notes: Vec<NoteItem>,
    /// Chỗ và khóa thứ tự của từng PDF.
    pub pdfs: Vec<(DocId, Option<FolderId>, String)>,
    /// Dòng không dời được, mỗi dòng một câu nói lý do. Các dòng khác vẫn đã dời.
    pub missed: Vec<SharedString>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectSummary {
    pub id: ProjectId,
    pub name: SharedString,
    pub folder: PathBuf,
    pub folder_missing: bool,
    pub pdf_count: usize,
    pub note_count: usize,
    pub read_pages: u32,
    pub total_pages: u32,
    /// Mili giây Unix.
    pub opened_ms: Option<i64>,
    /// Mấy cuốn đầu, đứng trên kệ ở trang chủ. Nhiều nhất [`SHELF_BOOKS`].
    pub books: Vec<Book>,
}

/// Số bìa sách trên kệ của mỗi project.
pub const SHELF_BOOKS: usize = 4;

/// Một cuốn trên kệ.
#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    pub id: DocId,
    /// Như [`PdfItem::link`]: đổi nội dung thì bìa cũng đổi.
    pub link: [u8; 8],
    pub title: SharedString,
    /// Đã mở được file, nên có trang đầu để vẽ bìa.
    pub ready: bool,
}

impl From<&PdfItem> for Book {
    fn from(pdf: &PdfItem) -> Self {
        Self {
            id: pdf.id,
            link: pdf.link,
            title: pdf.title.clone(),
            ready: pdf.page_count.is_some() && !matches!(pdf.status, DocStatus::Locked),
        }
    }
}

/// Phần nhận dạng chữ trên máy này.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum OcrState {
    #[default]
    Checking,
    Ready,
    Missing,
    /// Có Tesseract nhưng thiếu dữ liệu của các ngôn ngữ này.
    NoLanguage(Vec<SharedString>),
    /// Có mà không chạy được, kèm lý do.
    Broken(SharedString),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OcrSetup {
    pub state: OcrState,
    /// Lệnh cài đủ mọi thứ còn thiếu. `None`: không biết trình quản lý gói của máy.
    pub install: Option<SharedString>,
}

/// Việc đang diễn ra với một PDF, đã xếp theo thứ tự ưu tiên hiển thị.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum DocStatus {
    #[default]
    Ready,
    Missing,
    /// Cả ổ không có, ví dụ `E:`.
    DriveOff(SharedString),
    /// File ở đó khác nội dung app đã đọc, chờ người dùng chọn có thay không.
    Changed,
    Checking,
    Queued,
    Ocr {
        done: u32,
        total: u32,
    },
    /// Cần mật khẩu.
    Locked,
    /// File hỏng hoặc kiểu mã hóa chưa hỗ trợ. Lý do để hiện khi mở.
    Broken(SharedString),
}

impl DocStatus {
    /// Có file để đọc, kể cả khi chưa nhận dạng chữ xong.
    pub fn can_open(&self) -> bool {
        !matches!(
            self,
            Self::Missing | Self::DriveOff(_) | Self::Changed | Self::Locked | Self::Broken(_)
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PdfItem {
    pub id: DocId,
    /// 8 byte đầu của hash, là phần nằm trong liên kết `zbook://` của ghi chú.
    pub link: [u8; 8],
    /// Như trên, của các bản đã thay bằng bản mới. Ghi chú cũ còn mang chúng.
    pub old_links: Vec<[u8; 8]>,
    pub title: SharedString,
    pub path: PathBuf,
    pub sort_key: String,
    /// `None`: ngoài mọi thư mục.
    pub folder: Option<FolderId>,
    pub page_count: Option<u32>,
    /// Các khoảng trang đã đọc, đếm từ 0, tăng dần, không chồng nhau.
    pub read: Vec<Range<u32>>,
    /// Các khoảng trang bỏ qua khỏi tiến độ, cùng quy ước với `read`. Trang vừa đọc vừa bỏ qua thì không tính.
    pub skipped: Vec<Range<u32>>,
    /// Trang đọc gần nhất, và phần của trang đó đã trôi qua mép trên vùng nhìn.
    pub last_page: Option<PageIx>,
    pub last_top: f32,
    /// Mức zoom lần trước; `None` là vừa bề rộng.
    pub last_zoom: Option<f32>,
    pub status: DocStatus,
    /// Người dùng đã xác nhận xong.
    pub finished: bool,
    /// Tăng theo thứ tự đọc từ kho. Kết quả của lệnh và sự kiện nền tới bằng hai đường, nên bản số nhỏ tới sau thì bỏ.
    pub rev: u64,
}

impl PdfItem {
    /// Trang đã đọc, không kể trang bỏ qua.
    pub fn read_pages(&self) -> u32 {
        count(&self.read_shown())
    }

    /// Các khoảng đã đọc sau khi trừ trang bỏ qua.
    pub fn read_shown(&self) -> Vec<Range<u32>> {
        self.skipped
            .iter()
            .fold(self.read.clone(), |read, gone| cut(&read, gone))
    }

    /// Số trang tính vào tiến độ.
    pub fn counted_pages(&self) -> Option<u32> {
        Some(self.page_count?.saturating_sub(count(&self.skipped)))
    }

    pub fn all_read(&self) -> bool {
        self.counted_pages()
            .is_some_and(|n| n > 0 && self.read_pages() >= n)
    }

    /// `None` khi chưa đọc trang nào.
    pub fn percent(&self) -> Option<u32> {
        let (read, total) = (self.read_pages(), self.counted_pages().filter(|n| *n > 0)?);
        (read > 0).then(|| percent(read, total))
    }

    pub fn mark(&mut self, pages: &Range<u32>, mark: PageMark) {
        debug_assert!(self.page_count.is_none_or(|n| pages.end <= n));
        match mark {
            PageMark::Read => self.read = join(&self.read, pages),
            PageMark::Unread => self.read = cut(&self.read, pages),
            PageMark::Skip => self.skipped = join(&self.skipped, pages),
            PageMark::Count => self.skipped = cut(&self.skipped, pages),
        }
    }

    /// Các thao tác hoàn tác `mark` trên `pages`, tính từ trạng thái trước khi đánh dấu.
    /// Chỉ đụng phần `mark` làm đổi: "chưa đọc" còn xóa cả thời gian đã xem.
    pub fn undo(&self, pages: &Range<u32>, mark: PageMark) -> Vec<Mark> {
        let without = |gone: &[Range<u32>]| {
            (gone.iter()).fold(vec![pages.clone()], |left, gone| cut(&left, gone))
        };
        let (parts, back) = match mark {
            PageMark::Read => (without(&self.read), PageMark::Unread),
            PageMark::Unread => (overlap(&self.read, pages), PageMark::Read),
            PageMark::Skip => (without(&self.skipped), PageMark::Count),
            PageMark::Count => (overlap(&self.skipped, pages), PageMark::Skip),
        };
        let mark = |pages| Mark {
            doc: self.id,
            pages,
            mark: back,
        };
        parts.into_iter().map(mark).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub doc: DocId,
    pub pages: Range<u32>,
    pub mark: PageMark,
}

/// Đánh dấu tay cho một khoảng trang. "Đã đọc" và "bỏ qua" độc lập với nhau.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageMark {
    Read,
    Unread,
    Skip,
    /// Tính lại trang đã bỏ qua.
    Count,
}

/// Phần trăm làm tròn như hình: 47/212 là 22%.
pub fn percent(read: u32, total: u32) -> u32 {
    if total == 0 {
        return 0;
    }
    (f64::from(read) * 100.0 / f64::from(total)).round() as u32
}

#[derive(Clone, Debug, PartialEq)]
pub struct NoteItem {
    pub id: NoteId,
    pub title: SharedString,
    pub path: PathBuf,
    pub sort_key: String,
    /// `None`: nằm ngay trong thư mục project.
    pub folder: Option<FolderId>,
    pub modified_ms: i64,
}

/// Chỗ dừng lần trước, cho thẻ "Đọc tiếp".
#[derive(Clone, Debug, PartialEq)]
pub struct LastSession {
    pub at_ms: i64,
    /// Tiêu đề mục lấy từ mục lục PDF; không có thì dùng tên file.
    pub heading: Option<SharedString>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectData {
    /// Như [`PdfItem::rev`].
    pub rev: u64,
    pub summary: ProjectSummary,
    /// Theo thứ tự `sort_key`.
    pub pdfs: Vec<PdfItem>,
    pub notes: Vec<NoteItem>,
    /// Theo thứ tự `sort_key`, không theo cấp.
    pub folders: Vec<FolderItem>,
    /// Số đoạn đã diễn đạt.
    pub expressed: u32,
    pub layout: SavedLayout,
    pub last_session: Option<LastSession>,
    /// Nơi nhận file mới khi không chọn thư mục nào: của PDF, rồi của ghi chú. `None`, hoặc thư mục không còn, là
    /// ngay trong project.
    pub homes: [Option<FolderId>; 2],
    /// Câu cần nói một lần khi mở, như project cũ vừa được xếp lại.
    pub notice: Option<SharedString>,
}

/// Bố cục lưu vào `project.layout_json` (LIB-06).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedLayout {
    pub workspace: Workspace,
    /// Phần bề rộng của pane trái.
    pub split: f32,
    /// Chỉ hiện loại file này trong sidebar.
    pub filter: Option<Group>,
    /// Các thư mục đang mở ra.
    pub open_folders: Vec<FolderId>,
    /// File dùng gần nhất trước.
    pub recent: Vec<ItemId>,
}

impl Default for SavedLayout {
    fn default() -> Self {
        Self {
            workspace: Workspace::default(),
            split: 0.5,
            filter: None,
            open_folders: Vec::new(),
            recent: Vec::new(),
        }
    }
}

/// Xem trước khi tạo project từ các file vừa thả.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportPreview {
    pub pdfs: Vec<ImportFile>,
    /// File không phải PDF, sẽ bị bỏ qua.
    pub skipped: Vec<PathBuf>,
    /// Tên thư mục chứa, khi mọi file cùng một thư mục.
    pub suggested_name: Option<SharedString>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportFile {
    pub path: PathBuf,
    pub title: SharedString,
    pub page_count: Option<u32>,
}

/// Thư mục ghi chú của một project sắp tạo.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteFolder {
    pub path: PathBuf,
    /// Cách viết ngắn để hiện, ví dụ `Documents\Zbook\Xác suất`.
    pub display: SharedString,
    pub existing_notes: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewProject {
    pub name: String,
    pub folder: PathBuf,
    pub pdfs: Vec<PathBuf>,
}

/// Kết quả thêm PDF. Hàng trả về ngay, trước khi trích chữ; thêm nhiều file thì phần còn lại tới qua
/// [`AppEvent::PdfAdded`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AddReport {
    pub added: Vec<PdfItem>,
    pub duplicates: Vec<DocId>,
    pub skipped: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperTheme {
    #[default]
    Original,
    Soft,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeMode,
    pub note_size: u32,
    pub note_serif: bool,
    /// Màu trang cho PDF mở lần đầu. `None`: theo theme, app tối thì trang Tối.
    pub paper: Option<PaperTheme>,
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    /// Người dùng đã đóng phần "Hoàn tất cài đặt" ở trang chủ.
    pub setup_hidden: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            note_size: crate::theme::tokens::text::NOTE_BODY.size as u32,
            note_serif: false,
            paper: None,
            sidebar_open: true,
            sidebar_width: crate::theme::tokens::size::SIDEBAR,
            setup_hidden: false,
        }
    }
}

/// Việc nền của kho: lấy chữ và nhận dạng chữ của mọi project.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Jobs {
    pub state: JobState,
    /// Người dùng đang tạm dừng nhận dạng chữ.
    pub paused: bool,
    /// File còn việc hoặc còn trang lỗi, theo thứ tự sẽ làm.
    pub docs: Vec<DocJob>,
    /// Phần đã xong của cả hàng đợi, 0 đến 1.
    pub part: Option<f32>,
    /// File nhận dạng xong gần nhất trong phiên này và số trang vừa nhận dạng.
    pub last_done: Option<(SharedString, u32)>,
    /// Số trang bỏ cuộc trong phiên này, chỉ tăng.
    pub failures: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum JobState {
    #[default]
    Idle,
    /// Lấy chữ có sẵn trong PDF.
    Checking,
    /// Còn trang phải nhận dạng, kể cả khi đang tạm dừng.
    Ocr,
    /// Tự nghỉ khi AI trả lời.
    WaitingForAi,
    /// Dừng hẳn vì hết chỗ ghi.
    DiskFull,
    /// Dừng hẳn, kèm lý do.
    Blocked(SharedString),
    /// Chỉ dừng nhận dạng chữ, kèm lý do hoặc cách sửa.
    OcrBlocked(SharedString),
}

/// Việc nền của một PDF.
#[derive(Clone, Debug, PartialEq)]
pub struct DocJob {
    pub id: DocId,
    /// Một project đang có file này.
    pub project: ProjectId,
    pub title: SharedString,
    /// Đang được làm, không phải đang chờ tới lượt.
    pub busy: bool,
    /// Số trang của file; 0 khi còn chưa mở.
    pub pages: u32,
    /// Trang chưa lấy chữ.
    pub pending: u32,
    /// Số trang đã nhận dạng và số trang phải nhận dạng.
    pub ocr: (u32, u32),
    pub failed: u32,
    /// Thời gian còn lại, làm tròn lên. `None` khi chưa đủ trang để đoán.
    pub minutes: Option<u32>,
}

impl DocJob {
    /// Còn việc phải làm, không chỉ còn trang lỗi.
    pub fn is_waiting(&self) -> bool {
        self.pages == 0 || self.pending > 0 || self.ocr.0 < self.ocr.1
    }
}

/// Một trang chưa nhận dạng được và lý do.
#[derive(Clone, Debug, PartialEq)]
pub struct FailedPage {
    pub page: PageIx,
    pub why: SharedString,
}

/// Thay đổi tới từ nền. UI gộp theo khung hình rồi mới cập nhật.
#[derive(Clone, Debug)]
pub enum AppEvent {
    /// Hàng đã có đổi trạng thái. Hàng không còn trong danh sách thì bỏ qua.
    Pdf {
        project: ProjectId,
        item: PdfItem,
    },
    /// PDF thêm xong sau khi [`LibraryService::add_pdfs`] hoặc `create_project` đã trả kết quả. Có thể tới trước
    /// khi giao diện mở project đó.
    PdfAdded {
        project: ProjectId,
        item: PdfItem,
    },
    Note {
        project: ProjectId,
        item: NoteItem,
    },
    /// Danh sách ghi chú và thư mục sau khi có file được thêm, dời, đổi tên hoặc xóa ngoài app.
    Notes {
        project: ProjectId,
        items: Vec<NoteItem>,
        folders: Vec<FolderItem>,
        /// Như [`PdfItem::rev`].
        rev: u64,
    },
    /// Việc nền hỏng mà người dùng cần biết, viết thành câu.
    Failed(SharedString),
    Projects(Vec<ProjectSummary>),
    Jobs(Jobs),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Excerpt {
    /// Khối trích dẫn markdown, dòng cuối là liên kết nguồn.
    pub block: String,
    /// Hàng PDF có tiến độ vừa đổi.
    pub changed: Vec<PdfItem>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Quoted {
    pub note: NoteItem,
    /// `false`: ghi chú đang mở, kể cả ở tab khuất, nên phải chèn vào trình soạn của nó.
    pub written: bool,
}

/// Chỗ hiện tại của một đoạn đã trích.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuoteSource {
    pub doc: DocId,
    pub page: PageIx,
    /// `None`: chữ của PDF đã khác, không còn thấy đúng đoạn.
    pub passage: Option<(TextPos, TextPos)>,
}

/// Một đoạn còn vướng trên trang.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StuckMark {
    /// Như [`Passage::id`](crate::model::progress::Passage::id).
    pub id: i64,
    pub start: TextPos,
    pub end: TextPos,
    /// Chữ của đoạn lúc đánh dấu.
    pub quote: String,
}

/// Một lần Kiểm tra ý hiểu vừa xong.
#[derive(Clone, Debug, PartialEq)]
pub struct Attempt {
    pub doc: DocId,
    pub span: (TextPos, TextPos),
    /// Lời của người học.
    pub said: String,
    /// Lần trước, khi "Sửa và kiểm lại".
    pub parent: Option<i64>,
    /// `None`: viết trong thẻ cạnh trang.
    pub note: Option<NoteId>,
    /// `None`: người học tự so, AI không kết luận.
    pub headline: Option<&'static str>,
    /// Nhận xét từng ý, dạng JSON.
    pub result: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedAttempt {
    pub id: i64,
    /// Số đoạn đã diễn đạt trong project.
    pub expressed: u32,
}

/// Dữ liệu học của một PDF mà người dùng có thể xóa.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BookData {
    pub highlights: u32,
    /// Đoạn từng đánh dấu còn vướng, kể cả đã rõ.
    pub stuck: u32,
    pub read_pages: u32,
    /// Đã từng mở, hoặc có trang bỏ qua hay dấu "đã xong", dù chưa đọc trang nào.
    pub progress: bool,
    /// Lời người học tự diễn đạt.
    pub attempts: u32,
    /// Lượt hỏi, giải nghĩa, tóm tắt.
    pub turns: u32,
    /// Ghi chú của project chỉ nhắc tới PDF này.
    pub notes: Vec<(NoteId, SharedString)>,
    /// Ghi chú có nhắc tới PDF này nhưng không xóa theo: còn nhắc sách khác, hoặc còn chữ chưa nằm trong file.
    pub kept_notes: Vec<SharedString>,
    /// Số byte tiếng đọc đã tạo. Kho không biết số này, khung tự điền.
    pub speech: u64,
    /// Project khác cũng đang có PDF này. Mọi thứ trừ ghi chú là chung cho các project.
    pub elsewhere: Vec<SharedString>,
}

/// Phần người dùng chọn xóa.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BookClear {
    /// Vào Thùng rác của hệ điều hành.
    pub notes: Vec<NoteId>,
    /// Highlight và đoạn còn vướng.
    pub marks: bool,
    pub progress: bool,
    /// Lượt hỏi AI và lời tự diễn đạt.
    pub ai: bool,
    /// Tiếng đọc đã tạo. Không nằm trong kho nên khung tự xóa.
    pub speech: bool,
}

impl BookClear {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BookCleared {
    /// Hàng mới của PDF; `None` khi nó vừa rời project.
    pub item: Option<PdfItem>,
    pub trashed: Vec<NoteId>,
    /// Ghi chú được chọn mà vẫn còn: không vào được Thùng rác, hoặc vừa có thêm trích dẫn sách khác.
    pub missed: Vec<SharedString>,
    /// Số đoạn đã diễn đạt còn lại của project.
    pub expressed: u32,
}

/// Dữ liệu khi mở app.
#[derive(Clone, Debug)]
pub struct Startup {
    pub projects: Vec<ProjectSummary>,
    pub settings: Settings,
    pub jobs: Jobs,
    /// Chuyện phải báo ngay, ví dụ vừa mở kho từ bản sao lưu.
    pub notice: Option<SharedString>,
}

/// UI gọi các hàm này trên luồng chính. Bản thật chạy việc ở luồng `db-user`, `db-read`, `io-notes` và không chặn.
/// Hàm ghi trả về khi đã commit; lỗi thì UI báo và nạp lại.
pub trait LibraryService: 'static {
    /// Giờ địa phương. Tách ra để test cố định được ngày.
    fn now(&self) -> jiff::Zoned {
        jiff::Zoned::now()
    }

    fn startup(&self, cx: &App) -> Task<Result<Startup>>;
    /// Kênh sự kiện nền; chỉ lấy được một lần.
    fn events(&self) -> Option<flume::Receiver<AppEvent>>;

    /// Đọc lại danh sách project cho trang chủ.
    fn projects(&self, cx: &App) -> Task<Result<Vec<ProjectSummary>>>;
    /// Ảnh trang đầu của một PDF, cho kệ sách ở trang chủ. `None`: không vẽ được, dùng bìa chữ.
    fn cover(&self, _: DocId, _: &App) -> Task<Result<Option<Arc<RenderImage>>>> {
        Task::ready(Ok(None))
    }
    /// Xem máy đã có Tesseract và đủ dữ liệu ngôn ngữ chưa.
    fn check_ocr(&self, cx: &App) -> Task<OcrSetup>;

    fn open_project(&self, id: ProjectId, cx: &App) -> Task<Result<ProjectData>>;
    /// Thư mục ghi chú sẽ dùng. `chosen` là thư mục người dùng tự chọn, `None` thì theo tên project.
    fn note_folder(
        &self,
        project_name: &str,
        chosen: Option<PathBuf>,
        cx: &App,
    ) -> Task<Result<NoteFolder>>;
    fn preview_import(&self, paths: Vec<PathBuf>, cx: &App) -> Task<Result<ImportPreview>>;
    fn create_project(&self, new: NewProject, cx: &App) -> Task<Result<ProjectData>>;
    /// Mở thư mục đã từng là project.
    fn adopt_project(&self, folder: PathBuf, cx: &App) -> Task<Result<ProjectData>>;
    fn rename_project(&self, id: ProjectId, name: String, cx: &App) -> Task<Result<()>>;
    /// Chỉ rời khỏi danh sách, không đụng file nào.
    fn remove_project(&self, id: ProjectId, cx: &App) -> Task<Result<()>>;

    fn add_pdfs(
        &self,
        project: ProjectId,
        paths: Vec<PathBuf>,
        folder: Option<FolderId>,
        cx: &App,
    ) -> Task<Result<AddReport>>;
    /// Gỡ mềm; [`Self::restore_pdf`] trả lại đúng `sort_key` cũ.
    fn remove_pdf(&self, project: ProjectId, id: DocId, cx: &App) -> Task<Result<()>>;
    fn restore_pdf(&self, project: ProjectId, id: DocId, cx: &App) -> Task<Result<()>>;
    /// Nối lại file bị thiếu. Trả về hàng đã cập nhật; file khác nội dung thì hàng thành [`DocStatus::Changed`].
    fn relocate_pdf(
        &self,
        project: ProjectId,
        id: DocId,
        path: PathBuf,
        cx: &App,
    ) -> Task<Result<PdfItem>>;
    /// Nhận nội dung mới của một PDF đang [`DocStatus::Changed`]. Hàng trả về mang số khác khi nội dung ấy đã là một
    /// PDF khác: PDF cũ nhập vào đó và không còn nữa.
    fn replace_pdf(&self, project: ProjectId, id: DocId, cx: &App) -> Task<Result<PdfItem>>;
    /// Cửa sổ vừa được chọn lại: so file PDF của project đang mở với đĩa. Thay đổi tới qua [`AppEvent::Pdf`].
    fn check_files(&self) {}
    /// Đánh dấu tay, theo đúng thứ tự, được hết hoặc không gì cả. "Chưa đọc" cũng xóa thời gian đã xem.
    /// Trả về các hàng đã đổi, như chúng nằm trong `project`.
    fn mark_pages(
        &self,
        project: ProjectId,
        marks: Vec<Mark>,
        cx: &App,
    ) -> Task<Result<Vec<PdfItem>>>;
    /// Thời gian đã xem của từng trang, để tính tiếp khi mở lại file.
    fn dwell(&self, _: DocId, _: &App) -> Task<Result<Vec<(PageIx, u64)>>> {
        Task::ready(Ok(Vec::new()))
    }
    /// Ghi thời gian xem và trang vừa thành đã đọc. Trả về các hàng có tiến độ đổi.
    fn record_reading(
        &self,
        _: ProjectId,
        _: Vec<ReadEvent>,
        _: &App,
    ) -> Task<Result<Vec<PdfItem>>> {
        Task::ready(Ok(Vec::new()))
    }
    /// Nhớ chỗ đang đọc để lần sau mở lại đúng đó. Trả về các hàng đã đổi.
    fn save_place(&self, _: ProjectId, _: ReadPlace, _: &App) -> Task<Result<Vec<PdfItem>>> {
        Task::ready(Ok(Vec::new()))
    }
    fn mark_finished(
        &self,
        project: ProjectId,
        id: DocId,
        finished: bool,
        cx: &App,
    ) -> Task<Result<Vec<PdfItem>>>;

    /// Những gì đang giữ về một PDF, để người dùng chọn phần muốn xóa.
    fn book_data(&self, project: ProjectId, doc: DocId, cx: &App) -> Task<Result<BookData>>;
    /// Xóa phần đã chọn. File PDF không bao giờ bị đụng tới. Lỗi thì chưa xóa gì.
    fn clear_book(
        &self,
        project: ProjectId,
        doc: DocId,
        what: BookClear,
        cx: &App,
    ) -> Task<Result<BookCleared>>;

    fn create_note(
        &self,
        project: ProjectId,
        title: String,
        folder: Option<FolderId>,
        cx: &App,
    ) -> Task<Result<NoteItem>>;
    /// Mở hoặc tạo ghi chú gắn với PDF, trong cùng thư mục với PDF.
    fn companion_note(&self, project: ProjectId, doc: DocId, cx: &App) -> Task<Result<NoteItem>>;
    /// Trích một đoạn PDF. Các trang của đoạn thành đã đọc (05 mục 4.6).
    fn excerpt(
        &self,
        project: ProjectId,
        doc: DocId,
        span: (TextPos, TextPos),
        cx: &App,
    ) -> Task<Result<Excerpt>>;
    /// Ghi khối trích vào cuối ghi chú kèm của PDF, tạo ghi chú đó nếu chưa có.
    fn quote_to_companion(
        &self,
        project: ProjectId,
        doc: DocId,
        block: String,
        cx: &App,
    ) -> Task<Result<Quoted>>;
    /// Chỗ hiện tại của một đoạn đã trích; `quote` là chữ trong khối trích. `None`: không còn PDF đó.
    fn quote_source(
        &self,
        link: LinkTarget,
        quote: String,
        cx: &App,
    ) -> Task<Result<Option<QuoteSource>>>;
    /// Chuyển vào Thùng rác của hệ điều hành. Không được thì trả lỗi, không xóa hẳn.
    fn trash_note(&self, project: ProjectId, id: NoteId, cx: &App) -> Task<Result<()>>;

    /// PDF: chỉ đổi tên hiển thị. Ghi chú: đổi tên file `.md`.
    fn rename_item(
        &self,
        project: ProjectId,
        item: ItemId,
        name: String,
        cx: &App,
    ) -> Task<Result<()>>;

    /// Tạo thư mục, trên đĩa cũng có. Kèm `entries` thì gom chúng vào đó.
    fn create_folder(
        &self,
        project: ProjectId,
        new: NewFolder,
        cx: &App,
    ) -> Task<Result<(FolderId, Arrangement)>>;
    /// Đổi tên thư mục, cả trên đĩa. Ghi chú đang mở bên trong đi theo.
    fn rename_folder(
        &self,
        project: ProjectId,
        id: FolderId,
        name: String,
        cx: &App,
    ) -> Task<Result<Arrangement>>;
    /// Dời theo thứ tự đã cho. Ghi chú và thư mục dời cả trên đĩa, file PDF ở yên chỗ cũ. `drop`: xong thì gỡ thư mục
    /// này; thứ gì còn bên trong được đưa lên thư mục chứa nó, không có gì bị xóa.
    fn move_entries(
        &self,
        project: ProjectId,
        moves: Vec<Move>,
        drop: Option<FolderId>,
        cx: &App,
    ) -> Task<Result<Arrangement>>;

    /// Chương và các đoạn đã đánh dấu, cho tab Tiến độ.
    fn progress(&self, _: ProjectId, _: &App) -> Task<Result<ProgressData>> {
        Task::ready(Ok(ProgressData::default()))
    }
    /// Đánh dấu hoặc gỡ "còn vướng" của một đoạn.
    fn set_stuck(&self, _passage: i64, _stuck: bool, _: &App) -> Task<Result<()>> {
        Task::ready(Err(anyhow::anyhow!("chưa nối dữ liệu tiến độ")))
    }
    /// Đánh dấu một đoạn còn vướng, trả về [`StuckMark::id`]. `quote` khác rỗng thì đoạn là câu đó, tìm từ `span`.
    fn mark_stuck(
        &self,
        _: DocId,
        _span: (TextPos, TextPos),
        _quote: String,
        _: &App,
    ) -> Task<Result<i64>> {
        Task::ready(Err(anyhow::anyhow!("chưa nối dữ liệu tiến độ")))
    }
    /// Các đoạn còn vướng của một PDF, ở chỗ hiện tại của chúng trên trang.
    fn stuck(&self, _: DocId, _: &App) -> Task<Result<Vec<StuckMark>>> {
        Task::ready(Ok(Vec::new()))
    }
    fn save_attempt(&self, _: ProjectId, _: Attempt, _: &App) -> Task<Result<SavedAttempt>> {
        Task::ready(Err(anyhow::anyhow!("chưa nối dữ liệu tiến độ")))
    }

    /// Tìm trong nội dung. Bỏ [`Task`] là hủy truy vấn.
    fn search(&self, _: SearchRequest, _: &App) -> Task<Result<SearchResults>> {
        Task::ready(Err(anyhow::anyhow!("chưa nối chỉ mục tìm kiếm")))
    }
    /// Các chỗ khớp tiếp theo của một file, nối đúng thứ tự `hits` của [`Self::search`].
    fn search_more(
        &self,
        _: SearchRequest,
        _: GroupKey,
        _offset: usize,
        _: &App,
    ) -> Task<Result<Vec<SearchHit>>> {
        Task::ready(Err(anyhow::anyhow!("chưa nối chỉ mục tìm kiếm")))
    }
    /// Mọi chỗ khớp trong một file theo thứ tự đọc, cho `Ctrl+F`.
    fn find_in_file(&self, _: ItemId, _: Query, _: &App) -> Task<Result<Vec<HitPos>>> {
        Task::ready(Err(anyhow::anyhow!("chưa nối chỉ mục tìm kiếm")))
    }
    /// Các lần tìm đã mở ít nhất một kết quả, mới nhất trước.
    fn recent_searches(&self, _: &App) -> Task<Result<Vec<SharedString>>> {
        Task::ready(Ok(Vec::new()))
    }
    fn remember_search(&self, _query: String, _: &App) -> Task<Result<()>> {
        Task::ready(Ok(()))
    }
    /// `None`: xóa hết.
    fn forget_search(&self, _query: Option<String>, _: &App) -> Task<Result<()>> {
        Task::ready(Ok(()))
    }

    /// Tạm dừng hoặc chạy tiếp việc nhận dạng chữ của mọi file. Nhớ qua lần mở app sau.
    fn pause_ocr(&self, paused: bool, cx: &App) -> Task<Result<()>>;
    /// Chạy lại việc nền đã dừng hẳn, như sau khi dọn đĩa. Đang tạm dừng thì vẫn tạm dừng.
    fn retry_jobs(&self);
    /// Làm lại các trang lỗi của một file.
    fn retry_pages(&self, doc: DocId, cx: &App) -> Task<Result<()>>;
    /// Các trang lỗi của một file, theo thứ tự trang.
    fn failed_pages(&self, doc: DocId, cx: &App) -> Task<Result<Vec<FailedPage>>>;

    fn save_layout(&self, project: ProjectId, layout: SavedLayout, cx: &App) -> Task<Result<()>>;
    fn save_settings(&self, settings: Settings, cx: &App) -> Task<Result<()>>;
}

#[cfg(test)]
mod tests {
    use super::{PageMark, percent};

    #[test]
    fn skipped_pages_leave_both_sides_of_the_count() {
        let mut pdf = crate::fake::sample_pdf(420, &[0..142, 172..198]);
        pdf.mark(&(369..391), PageMark::Skip);
        assert_eq!((pdf.read_pages(), pdf.counted_pages()), (168, Some(398)));
        pdf.mark(&(0..10), PageMark::Skip);
        assert_eq!((pdf.read_pages(), pdf.counted_pages()), (158, Some(388)));
    }

    #[test]
    fn undo_puts_back_only_what_the_mark_changed() {
        let mut pdf = crate::fake::sample_pdf(100, &[0..10, 20..30]);
        pdf.mark(&(25..28), PageMark::Skip);
        let before = pdf.clone();
        for mark in [
            PageMark::Read,
            PageMark::Unread,
            PageMark::Skip,
            PageMark::Count,
        ] {
            let undo = pdf.undo(&(5..60), mark);
            pdf.mark(&(5..60), mark);
            let skips = matches!(mark, PageMark::Skip | PageMark::Count);
            for m in undo {
                assert_eq!(matches!(m.mark, PageMark::Skip | PageMark::Count), skips);
                pdf.mark(&m.pages, m.mark);
            }
            assert_eq!(pdf, before);
        }
    }

    #[test]
    fn percent_rounds_like_the_screens() {
        assert_eq!(percent(168, 420), 40);
        assert_eq!(percent(47, 212), 22);
        assert_eq!(percent(23, 156), 15);
        assert_eq!(percent(276, 1454), 19);
        assert_eq!(percent(5, 0), 0);
    }
}
