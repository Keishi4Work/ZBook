//! Kích thước lấy từ `design/zbook.css` và `design/src/*.py` mà `tokens.json` không có. Chỉ ở đây, không ở view.

use super::TextStep;
use super::tokens::space;

/// Cỡ chữ gốc của ô nhập trong `gpui-component` (dòng 1,25 rem = 20 px).
pub const REM: f32 = 16.0;

/// Viền focus và viền ô nhập đang gõ.
pub const FOCUS_LINE: f32 = 2.0;
pub const HAIRLINE: f32 = 1.0;

pub const ICON_SM: f32 = 14.0;
pub const ICON_XS: f32 = 12.0;
pub const ICON_LG: f32 = 24.0;

// Thanh tiêu đề
pub const OMNI_W: f32 = 360.0;
pub const OMNI_H: f32 = 26.0;
pub const WINDOW_BUTTON_W: f32 = 46.0;
/// Chỗ cho ba nút của macOS.
pub const TRAFFIC_LIGHTS: f32 = 72.0;

// Sidebar
pub const SIDE_SEARCH_H: f32 = 44.0;
pub const SIDE_PROGRESS_H: f32 = 40.0;
/// Từ bề rộng này chân sidebar đủ chỗ cho chữ "Cài đặt" cạnh các nút trạng thái.
pub const SIDE_WORDS: f32 = 240.0;
pub const GROUP_H: f32 = 28.0;
pub const PROGRESS_W: f32 = 1080.0;
/// Từ bề rộng này tab Tiến độ có hai cột.
pub const PROGRESS_WIDE: f32 = 900.0;
pub const PROGRESS_SIDE_W: f32 = 304.0;
pub const PROGRESS_GAP: f32 = 48.0;
pub const PROGRESS_ROW: f32 = 36.0;
pub const PROGRESS_CHAPTER: f32 = 30.0;
/// Tên bắt đầu sau mũi tên và icon.
pub const PROGRESS_NAME_X: f32 = 54.0;
/// Cột mũi tên, cột icon.
pub const PROGRESS_LEAD: f32 = 16.0;
pub const PROGRESS_MAP_W: f32 = 176.0;
pub const PROGRESS_MAP_NARROW: f32 = 88.0;
pub const PROGRESS_PAGES_W: f32 = 60.0;
pub const PROGRESS_PAGES_NARROW: f32 = 56.0;
pub const PROGRESS_SAID_W: f32 = 56.0;
pub const PROGRESS_STUCK_W: f32 = 48.0;
pub const PROGRESS_COUNT_NARROW: f32 = 32.0;
/// Dải trang của file dày hơn của chương.
pub const PROGRESS_FILE_BAR: f32 = 6.0;
/// Số đoạn hiện sẵn, rồi mỗi lần "Xem thêm".
pub const PASSAGES_SHOWN: usize = 20;
pub const PASSAGES_SAID_SHOWN: usize = 3;
/// Nền chip nguồn PDF: màu loại file ở mức này.
pub const SOURCE_BG: f32 = 0.1;
pub const CHECK: f32 = 16.0;
pub const PICK_BAR_BOTTOM: f32 = 18.0;
/// Cột số trang của kết quả tìm, chữ bắt đầu ngay sau.
pub const SEARCH_TEXT_X: f32 = 40.0;
pub const SEARCH_LINE: f32 = 18.0;
/// Icon của màn trống trong bảng tìm.
pub const ICON_EMPTY: f32 = 20.0;
pub const SEARCH_PAGE_W: f32 = 26.0;
/// Có trang vừa nhận dạng xong: chờ chừng này rồi tìm lại một lần cho cả đợt.
pub const SEARCH_AGAIN_MS: u64 = 1000;
/// Chữ đang chọn dài hơn mức này thì không điền vào ô tìm.
pub const SEARCH_PREFILL: usize = 200;
/// Số trang lỗi liệt kê trong menu.
pub const FAILED_LISTED: usize = 12;
pub const SEARCH_OVERDRAW: f32 = 200.0;
/// Ngừng gõ chừng này thì xếp hạng (07 mục 6.1).
pub const SEARCH_REST_MS: u64 = 150;
/// Số chỗ hiện sẵn ở mỗi file.
pub const SEARCH_FIRST_HITS: usize = 3;
/// Tách id của hàng ở hai nhóm khác nhau.
pub const SEARCH_ID_STEP: usize = 100_000;
/// Nền chỗ khớp trong danh sách ở theme tối.
pub const MATCH_DARK: f32 = 0.24;
pub const GROUP_GAP: f32 = 11.0;
/// Bước hàng: 28 cộng khe 1.
pub const ROW_STEP: f32 = 29.0;
/// Ghi chú cao tối đa bao nhiêu phần khi hai nhóm không vừa.
pub const NOTES_MAX_FRAC: f32 = 0.4;
/// Vạch chèn khi kéo xếp.
pub const INSERT_LINE: f32 = 2.0;
pub const INSERT_DOT: f32 = 7.0;
/// Khoảng đệm hai bên danh sách hàng.
pub const LIST_PAD: f32 = 6.0;
/// Mỗi cấp thư mục thụt vào chừng này, để chữ còn chỗ ở cấp sâu nhất.
pub const TREE_INDENT: f32 = 12.0;
/// Phần mép trên và mép dưới của một thư mục nhận việc xếp cạnh; ở giữa là đưa vào trong.
pub const INTO_EDGE: f32 = 0.25;
/// Kéo dừng trên một thư mục đang gập chừng này thì nó mở ra.
pub const HOVER_OPEN_MS: u64 = 600;
/// Số bước Hoàn tác giữ lại.
pub const UNDO_STEPS: usize = 20;
/// Ô đổi tên lùi ra để chữ không nhảy.
pub const RENAME_H: f32 = 24.0;
pub const EMPTY_DROP_H: f32 = 116.0;

// Tab
pub const TAB_MAX: f32 = 220.0;
pub const TAB_MIN: f32 = 104.0;
pub const TAB_LINE: f32 = 2.0;

// Pane
/// Hai pane 360 và vạch chia.
pub const TWO_PANES_MIN: f32 = 721.0;
/// Pane hẹp hơn mức này thì thanh dưới chỉ còn icon.
pub const PANE_COMPACT: f32 = 480.0;
// Mục lục cạnh trang PDF
pub const OUTLINE_W: f32 = 264.0;
pub const OUTLINE_HEAD: f32 = 36.0;
pub const OUTLINE_INDENT: f32 = 14.0;
/// Chỗ cho tên mục ở cấp ngoài cùng và số trang của nó.
pub const OUTLINE_TITLE_W: f32 =
    OUTLINE_W - HAIRLINE - 2.0 * LIST_PAD - space::S6 - ICON_SM - space::S4 - space::S8;
/// Mục sâu hơn cấp này không thụt thêm, để còn chỗ cho chữ.
pub const OUTLINE_DEPTH: usize = 5;
/// Pane hẹp hơn mức này thì mục lục nổi đè lên trang.
pub const OUTLINE_FLOATS: f32 = 720.0;
/// Mục đang đọc là mục chứa dòng nằm ở chừng này chiều cao vùng nhìn.
pub const OUTLINE_LINE: f32 = 0.25;
pub const PAGE_BOX_W: f32 = 44.0;
pub const PAGE_BOX_H: f32 = 20.0;
pub const SPLIT_PDF_NOTE: f32 = 0.55;
/// Một lần bấm lệnh nới pane.
pub const SPLIT_STEP: f32 = 0.05;

// Trang giữ chỗ
pub const PAPER_W: f32 = 612.0;
pub const PAPER_H: f32 = 792.0;
pub const PAPER_PAD_X: f32 = 64.0;
pub const PAPER_PAD_Y: f32 = 52.0;
/// Lề hai bên trang khi vừa bề rộng.
pub const PAPER_MARGIN: f32 = 28.0;
pub const PAPER_ZOOM: (f32, f32) = (0.4, 1.25);
pub const NOTE_PAD_X: f32 = 32.0;
pub const NOTE_PAD_Y: f32 = 28.0;
/// Con trỏ cách mép trên và dưới của vùng nhìn ít nhất chừng này.
pub const NOTE_CARET_PAD: f32 = 40.0;
/// Font KaTeX có chữ thường thấp hơn font ghi chú, cùng cỡ thì trông nhỏ hơn hẳn.
pub const MATH_SCALE: f32 = 1.15;
/// Chỗ trống dưới cuối ghi chú, để dòng đang gõ không dính mép dưới.
pub const NOTE_BOTTOM: f32 = 160.0;
/// Kết quả tìm nằm ở khoảng này của vùng nhìn, tính từ trên.
pub const NOTE_FOUND_AT: f32 = 0.3;
/// Chữ trong khối "Từ AI".
pub const NOTE_AI: TextStep = TextStep {
    size: 14.0,
    line: 22.0,
    weight: 400.0,
};
/// Chỗ khớp và đoạn nguồn của trích dẫn nằm ở chừng này chiều cao vùng nhìn sau khi nhảy tới.
pub const FOUND_AT: f64 = 0.5;
pub const PASSAGE_AT: f64 = 1.0 / 3.0;
/// Viền và nền của đoạn nguồn vừa được tới.
pub const FLASH_LINE: f32 = 2.0;
pub const FLASH_TINT: f32 = 0.14;
/// "Đang lưu…" chỉ hiện khi lần ghi trễ hơn nhịp thường 300 ms (ui/note.md, Thanh dưới): 500 ms từ chữ cuối,
/// 1.500 ms từ chữ đầu tiên chưa lưu.
pub const SAVE_LATE_IDLE_MS: u64 = 800;
pub const SAVE_LATE_MAX_MS: u64 = 1800;
pub const SAVE_LOOK_MS: u64 = 200;
/// Hai bên cùng sửa thì đợi người dùng ngừng gõ chừng này rồi mới hỏi, để không giật bàn phím giữa câu.
pub const CONFLICT_PAUSE_MS: u64 = 1500;
/// Đổi tên file theo tiêu đề không được thì thử lại sau chừng này.
pub const NAME_RETRY_MS: u64 = 700;
/// Lúc thoát, việc đổi tên đó chỉ được giữ app lại chừng này.
pub const NAME_WAIT_MS: u64 = 2000;
pub const COMPARE_W: f32 = 896.0;
/// Mỗi bản dài hơn mức này thì cuộn riêng, để các nút vẫn trong tầm nhìn.
pub const COMPARE_H: f32 = 360.0;
/// Hẹp hơn mức này thì hai bản xếp chồng nhau.
pub const COMPARE_STACK: f32 = 600.0;
pub const BANNER_H: f32 = 36.0;
/// Hẹp hơn thì các nút của thanh báo xuống dòng dưới.
pub const BANNER_TEXT_MIN: f32 = 160.0;
pub const MESSAGE_W: f32 = 380.0;
pub const PASSWORD_W: f32 = 300.0;
/// Các dòng của khung chờ: phần bề rộng của cột chữ, theo `design/screens/pdf/Loading.png`.
pub const PAPER_LINES: [f32; 12] = [
    0.52, 1.0, 0.96, 0.98, 0.72, 0.0, 1.0, 0.94, 0.99, 0.97, 0.4, 0.0,
];
pub const PAPER_LINE_H: f32 = 10.0;
pub const PAPER_LINE_GAP: f32 = 15.0;
pub const PAPER_GAP: f32 = 12.0;
pub const READ_MAP_W: f32 = 3.0;
/// Vạch của trang có chỗ khớp, bên trái dải đã đọc. Hai vạch gần hơn `MATCH_TICK_NEAR` thì gộp.
pub const MATCH_TICK_W: f32 = 8.0;
pub const MATCH_TICK_NOW_W: f32 = 12.0;
pub const MATCH_TICK_H: f32 = 3.0;
pub const MATCH_TICK_GAP: f32 = 2.0;
pub const MATCH_TICK_NEAR: f32 = 3.0;

// Tìm trong một file, chip quay lại
pub const FIND_W: f32 = 400.0;
pub const FIND_TOP: f32 = 8.0;
pub const FIND_RIGHT: f32 = 20.0;
pub const CHIP_BOTTOM: f32 = 16.0;
/// Chip không rộng quá chừng này phần của pane.
pub const CHIP_MAX: f32 = 0.8;
pub const CHIP_RADIUS: f32 = 14.0;
/// Nhịp đếm thời gian đọc.
pub const READ_TICK_MS: u64 = 1000;

// Trang PDF
/// Trang hở ra ít hơn mức này thì chưa hiện câu "Không hiện được trang này".
pub const PAGE_ERROR_H: f32 = 80.0;
/// Người dùng tự phóng thì không bị chặn ở trần của "vừa bề rộng".
pub const PDF_ZOOMS: [f32; 13] = [
    0.25, 0.5, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 2.0, 2.5, 3.0, 4.0,
];
/// Một dòng của con lăn, và một lần bấm mũi tên.
pub const PDF_LINE: f32 = 36.0;
/// Phần màn hình giữ lại khi sang màn hình kế.
pub const PDF_OVERLAP: f32 = 48.0;
/// Thanh nổi cách đoạn chọn và mép pane.
pub const BAR_GAP: f32 = 8.0;
pub const BAR_PAD: f32 = 4.0;
pub const BAR_LINE_H: f32 = 18.0;
pub const SWATCH: f32 = 16.0;
/// Vạch dưới icon cho biết màu sẽ tô.
pub const HL_STROKE: f32 = 3.0;
pub const HL_STROKE_INSET: f32 = 6.0;
/// Nền highlight và vùng chọn nới ra trên dưới chữ, để dòng tô không cụt dấu.
pub const MARK_PAD: f32 = 2.0;

// Thẻ AI
pub const CARD_MIN_W: f32 = 320.0;
pub const CARD_NARROW_W: f32 = 280.0;
/// Khe giữa cột chữ và thẻ ở bên phải, và lề của thẻ với mép pane.
pub const CARD_SIDE_GAP: f32 = 12.0;
/// Thẻ nằm dưới đoạn cách bấy nhiêu.
pub const CARD_BELOW: f32 = 10.0;
/// Chiều cao phải có cho thẻ nằm dưới đoạn; thiếu thì trang cuộn lên.
pub const CARD_ROOM: f32 = 320.0;
/// Pane hẹp hơn mức này thì thẻ dính đáy pane, và thanh đoạn chọn chỉ còn icon.
pub const CARD_DOCK: f32 = 480.0;
/// Khối kiểm tra trong ghi chú rộng từ mức này thì chia hai cột.
pub const CHECK_WIDE: f32 = 400.0;
/// Khối đó cách đoạn văn ở trên và ở dưới.
pub const CHECK_GAP: f32 = 8.0;
pub const CARD_HEAD: f32 = 36.0;
pub const CARD_GAP: f32 = 10.0;
pub const CARD_MENU_W: f32 = 200.0;
pub const CHIP_H: f32 = 20.0;
pub const TAG_H: f32 = 18.0;
/// Nền của chip và nhãn: màu của loại file ở mức này.
pub const CHIP_TINT: f32 = 0.10;
pub const CARD_QUOTE: TextStep = TextStep {
    size: 14.0,
    line: 22.0,
    weight: 400.0,
};
/// Ngoặc ở lề trái đoạn nguồn.
pub const BRACKET_W: f32 = 6.0;
pub const BRACKET_GAP: f32 = 16.0;
/// Chấm của thẻ đã thu, cách cột chữ.
pub const DOT_GAP: f32 = 46.0;
/// Số chữ đầu của đoạn trích hiện trong menu, khi một ghi chú trích nhiều chỗ ngang nhau.
pub const QUOTE_HEAD: usize = 24;
/// Nét gạch dưới câu trích đang được hỏi, và cụm lệch.
pub const FOCUS_UNDER: f32 = 2.0;
/// Bề rộng thanh đoạn chọn khi có chữ trên nút.
pub const SELECTION_BAR_W: f32 = 206.0;
pub const SELECTION_BAR_AI_W: f32 = 474.0;
/// Pane hẹp hơn thì thanh đoạn chọn chỉ còn icon.
pub const SELECTION_BAR_MIN_PANE: f32 = 500.0;

// Nghe sách
pub const READER_ROW: f32 = 36.0;
/// Sáu hàng rưỡi, để thấy là còn cuộn được.
pub const READERS_H: f32 = 236.0;
pub const RADIO_DOT: f32 = 8.0;
pub const PLAYER_H: f32 = 52.0;
pub const PLAYER_LINE: f32 = 16.0;
pub const PLAY: f32 = 32.0;
/// Độ đậm của nền câu và nền từ đang đọc.
pub const VOICE_SENTENCE: f32 = 0.15;
pub const VOICE_WORD: f32 = 0.34;
/// Gạch dưới từ đang đọc.
pub const VOICE_LINE: f32 = 2.0;
/// Lớp phủ trên phần không đọc.
pub const VOICE_VEIL: f32 = 0.55;
/// Phần đã tạo sẵn trên thanh thời gian.
pub const VOICE_BUFFER: f32 = 0.45;
/// Chỗ đang đọc ở trong khoảng này của chiều cao pane thì không cần cuộn.
pub const VOICE_BAND: (f32, f32) = (0.04, 0.72);
/// Cuộn tới thì đặt nó ở đây.
pub const VOICE_AT: f32 = 0.28;
/// Phải chờ lâu hơn chừng này giây thì có nút "Nghe ngay".
pub const VOICE_WAIT: f64 = 15.0;

// Kéo thả
pub const GHOST_DX: f32 = 10.0;
pub const GHOST_DY: f32 = 8.0;
pub const GHOST_MAX: f32 = 220.0;
/// Bóng của đoạn PDF đang kéo.
pub const GHOST_QUOTE_MAX: f32 = 256.0;
/// Số chữ đầu của đoạn cho vào bóng kéo.
pub const GHOST_QUOTE: usize = 80;
/// Kéo tới cách mép ghi chú chừng này thì ghi chú cuộn theo; sát mép là nhanh nhất, tính bằng pixel mỗi giây.
pub const DRAG_EDGE: f32 = 48.0;
pub const DRAG_EDGE_SPEED: f32 = 900.0;
/// Nới vùng nhận quanh danh sách khi xếp lại.
pub const REORDER_SLOP: (f32, f32) = (10.0, 20.0);

// Trang tổng quan
pub const HOME_W: f32 = 800.0;
pub const HOME_TOP: f32 = 40.0;
pub const HOME_TOP_NEW: f32 = 56.0;
pub const HOME_GAP: f32 = 22.0;
pub const HOME_GAP_NEW: f32 = 28.0;
pub const HOME_ROW: f32 = 36.0;
pub const HOME_NAME_W: f32 = 200.0;
pub const HOME_META_W: f32 = 170.0;
pub const HOME_NOTE_META_W: f32 = 120.0;
pub const RESUME_BUTTON: f32 = 36.0;
pub const PREVIEW_W: f32 = 416.0;
pub const PREVIEW_H: f32 = 250.0;
pub const PREVIEW_ZOOM: f32 = 0.4;
pub const RING_STROKE: f32 = 2.0;
pub const READ_MAP_H: f32 = 14.0;
pub const PROGRESS_H: f32 = 4.0;

// Màn chưa có project
pub const WELCOME_W: f32 = 560.0;
/// Trang chủ lần đầu, đủ rộng cho lệnh cài.
pub const START_W: f32 = 640.0;
pub const WELCOME_DROP_H: f32 = 156.0;
/// Trang chủ: kệ sách của từng project.
pub const GALLERY_W: f32 = 1080.0;
pub const GALLERY_PAD: f32 = 32.0;
pub const PROJECT_CARD_MIN: f32 = 300.0;
pub const SHELF_H: f32 = 148.0;
/// Mặt kệ các cuốn sách đứng lên.
pub const SHELF_EDGE: f32 = 6.0;
pub const COVER_W: f32 = 84.0;
pub const COVER_H: f32 = 118.0;
/// Gáy màu của bìa chữ.
pub const COVER_SPINE: f32 = 4.0;
pub const COVER_LINES: usize = 5;
pub const COVER_RADIUS: f32 = 3.0;
pub const GALLERY_SEARCH_W: f32 = 240.0;
/// Nền che các kệ khi đang kéo file vào.
pub const DROP_VEIL: f32 = 0.85;
/// Từ số này trở lên mới hiện ô tìm và bộ lọc.
pub const GALLERY_FILTER_FROM: usize = 2;
/// PDF ở trang chủ đổi liên tục khi đang nhập: gộp lại rồi mới đọc danh sách.
pub const GALLERY_REFRESH_MS: u64 = 1000;
/// Số project trong menu chuyển nhanh.
pub const PROJECTS_IN_MENU: usize = 3;
/// Nút chép báo "Đã chép" trong chừng này.
pub const COPIED_MS: u64 = 2000;
pub const EMPTY_W: f32 = 440.0;
pub const EMPTY_LIFT: f32 = 60.0;

// Lớp nổi
pub const QUICK_OPEN_W: f32 = 560.0;
pub const QUICK_OPEN_TOP: f32 = 40.0;
pub const QUICK_ROW: f32 = 32.0;
pub const QUICK_VISIBLE: usize = 8;
pub const MENU_W: f32 = 240.0;
/// Menu `/` trong ghi chú.
pub const SLASH_W: f32 = 232.0;
pub const MENU_WIDE_W: f32 = 300.0;
pub const PROJECT_MENU_W: f32 = 320.0;
pub const PROJECT_ROW: f32 = 44.0;
pub const PROJECT_SUBMENU_W: f32 = 200.0;
pub const TAB_LIST_W: f32 = 280.0;
pub const NUMBER_W: f32 = 96.0;
pub const DIALOG_W: f32 = 420.0;
pub const DIALOG_WIDE_W: f32 = 460.0;
pub const DIALOG_TOP: f32 = 140.0;
/// Hộp hỏi ngắn.
pub const ASK_TOP: f32 = 250.0;
pub const TOAST_BOTTOM: f32 = 42.0;
pub const SWITCH_W: f32 = 32.0;
pub const SWITCH_H: f32 = 18.0;
pub const SETTINGS_W: f32 = 802.0;
pub const SETTINGS_H: f32 = 602.0;
pub const SETTINGS_NAV_W: f32 = 184.0;
/// Bảng Việc nền, và phần cuộn được của nó.
pub const JOBS_W: f32 = 360.0;
pub const JOBS_MAX_H: f32 = 340.0;
/// Cột "Trang 204" trong danh sách trang lỗi.
pub const JOBS_PAGE_W: f32 = 64.0;
pub const THEME_CARD_H: f32 = 74.0;
pub const SKETCH_LINE: f32 = 3.0;
pub const SKETCH_TITLE: f32 = 5.0;

/// Hoàn tác và thông báo giữ 8 giây.
pub const TOAST_MS: u64 = 8_000;
/// Gộp sự kiện nền theo khung hình 60 Hz.
pub const FRAME_MS: u64 = 16;
/// Chờ người dùng thao tác xong rồi mới ghi bố cục.
pub const LAYOUT_SAVE_MS: u64 = 300;
pub const TOOLTIP_MS: u64 = 500;
/// Nền tối sau hộp thoại (`design/src/library.py`, `scrim`).
pub const SCRIM: u32 = 0x0000_0038;

pub const NOTE_SIZE: (u32, u32) = (14, 20);

/// Khoảng giữa icon nhỏ và chữ đi liền nó.
pub const GAP_TIGHT: f32 = 5.0;
/// Hộp cài đặt không cao quá phần này của cửa sổ.
pub const DIALOG_MAX_FRAC: f32 = 0.94;
/// Bề rộng trang giấy trong hình xem trước của thẻ Đọc tiếp.
pub const PREVIEW_PAGE_W: f32 = 0.9;
// Theme Gỗ (`ui/wood.rs`). Cỡ ảnh trên màn hình, trước khi giãn dọc theo thớ.
pub const WOOD_PANEL_W: f32 = 400.0;
pub const WOOD_BEAM_W: f32 = 3600.0;
/// Dải tab và thanh dưới lấy vân từ chỗ này của thanh gỗ.
pub const WOOD_STRIP_X: f32 = -900.0;
pub const WOOD_BOARD_W: f32 = 600.0;
pub const WOOD_DESK: (f32, f32) = (1920.0, 1200.0);
/// Bóng của thanh tiêu đề và dải tab đổ xuống tấm bên dưới; cạnh vát của thanh.
pub const WOOD_FALL: f32 = 10.0;
pub const WOOD_BEVEL: f32 = 5.0;
pub const WOOD_SHINE: f32 = 0.14;
pub const WOOD_SHADE: f32 = 0.55;
/// Nút hơi cong: mức sáng ở đỉnh và tối ở đáy.
pub const WOOD_FACE: f32 = 0.22;
/// Bóng của vật đặt trên gỗ: lệch xuống, độ nhòe.
pub const WOOD_REST: (f32, f32) = (5.0, 16.0);
pub const WOOD_STAND: (f32, f32) = (5.0, 5.0);
/// Độ rõ của vân ở chỗ đọc và viết.
pub const WOOD_LEAF: f32 = 0.45;
pub const WOOD_SHELF_EDGE: f32 = 12.0;
/// Phần sidebar trong thẻ chọn theme.
pub const SKETCH_SIDE: f32 = 0.26;

/// Độ mờ của nút không dùng được, của hàng đang bị kéo đi, của phím tắt trên nút đặc.
pub const DISABLED: f32 = 0.45;
pub const LIFTED: f32 = 0.5;
pub const KEY_DIM: f32 = 0.75;

/// Đoạn đã đánh dấu trong tab Tiến độ: chữ trong sách và lời của người học.
pub const PASSAGE: TextStep = TextStep {
    size: 15.0,
    line: 23.0,
    weight: 400.0,
};
pub const PASSAGE_SAID: TextStep = TextStep {
    size: 14.0,
    line: 22.0,
    weight: 400.0,
};
/// Khoảng giữa phần đầu và bảng khi tab Tiến độ đủ rộng.
pub const PROGRESS_WIDE_GAP: f32 = 28.0;
