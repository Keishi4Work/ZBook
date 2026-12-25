# 02. Nghiên cứu UX/UI và hướng thiết kế cho Zbook

Cập nhật: 24/12/2026. Người đọc chính: thread vẽ canvas UI, thread kiến trúc, phiên code.

Ký hiệu: **[Nguồn]** là điều đã đọc được ở nguồn cuối tài liệu. **[Đề xuất]** là quyết định thiết kế của tài liệu này, chưa thử với người dùng. Các con số ở phần đề xuất là điểm khởi đầu để tinh chỉnh khi có bản chạy được.

## 1. Tóm tắt: 12 quyết định

1. **Khung app:** một sidebar bên trái và vùng đọc tối đa 2 pane. Không có activity bar, panel dưới hay sidebar phải.
2. **Sidebar:** đúng 2 nhóm "PDF" và "Ghi chú", mỗi nhóm cuộn và thu gọn riêng.
3. **Mở file:** click mở ở pane đang focus. Kéo vào cạnh, Alt+click hoặc Ctrl+Enter mở ở pane kia. App không tự chia pane khi chỉ click.
4. **Tab:** mỗi pane có dải tab riêng, tab dính liền với nội dung, có tab xem trước (chữ nghiêng) để không tích tụ tab.
5. **Vị trí đọc:** luôn nhớ trang, vị trí cuộn và zoom của từng PDF, kể cả sau khi tắt app.
6. **Tìm kiếm:** Ctrl+P tìm tên file, Ctrl+Shift+F tìm nội dung mọi PDF và note. Kết quả nằm ở sidebar, nhóm theo tài liệu, luôn có đoạn ngữ cảnh và số trang.
7. **Trích dẫn:** một thao tác (kéo hoặc phím tắt) đưa đoạn chọn vào note kèm link về đúng chỗ. Link hai chiều.
8. **Soạn note:** ẩn cú pháp markdown, chỉ hiện ở đúng cụm có con trỏ, chữ không nhảy dòng khi hiện.
9. **Tiến độ:** đo theo các trang đã đọc, không theo trang xa nhất. Hiển thị nhỏ, trung tính, không streak hay huy hiệu.
10. **AI:** không có khung chat thường trực. AI là một "thẻ" neo cạnh đoạn đang đọc hoặc dưới đoạn paraphrase, chỉ mở khi được gọi.
11. **Visual:** nền trung tính, một màu nhấn chàm, màu riêng cho PDF (gạch) và note (xanh mòng két), luôn đi cùng icon.
12. **Motion:** 80 đến 200 ms. Kéo thả bám con trỏ 1:1. Chuyển tài liệu không có animation.

## 2. Học gì và tránh gì từ các app

| App | Học | Tránh |
|---|---|---|
| **VSCode** | Tab xem trước in nghiêng, kéo vào cạnh để chia, Alt+click và Ctrl+Enter mở sang bên, Ctrl+Tab theo thứ tự dùng gần nhất [1] | Số lượng vùng (activity bar, panel, 2 sidebar) quá nhiều cho nhu cầu học |
| **VSCode Modern UI** (10/2026) | Bớt sắc độ nền, tách vùng nhẹ, bỏ nhãn IN HOA, tab nối liền editor [2] | Giãn cách quá rộng, tab dạng viên thuốc rời, thanh chia khó nắm: cả ba đều bị người dùng phàn nàn và phải sửa [2][3] |
| **Obsidian** | File markdown thuần nằm trên đĩa, link tới đoạn chọn trong PDF, highlight sinh ra từ link [4] | Link mặc định tên "page 12" phải sửa tay [5], cú pháp bung ra khi di con trỏ [6], PDF quay về trang 1 [7] |
| **Notion** | Khoảng cách giữa đoạn khác khoảng cách dòng, danh sách xếp chặt hơn đoạn văn [8], menu "/" | Sidebar từng quá tải đến mức phải chia lại thành tab [9] |
| **Zotero** | Kéo highlight hoặc đoạn chọn thẳng vào note kèm link về trang [10], bảng tìm và chuyển tab bằng bàn phím, theme trang riêng [11] | Tìm toàn văn không có đoạn ngữ cảnh, người dùng phải mở từng PDF (phàn nàn kéo dài đến ít nhất 02/2025) [12]. Highlight và ghi chú kéo ra lại cho link khác nhau [13] |
| **PDF Expert** | Theme trang Ngày, Sepia, Đêm, tách khỏi layout [14] | Tính năng khác nhau giữa các máy |
| **LiquidText** | Trích đoạn luôn nối về nguồn [15] | Canvas tự do bị rối khi đầy, cảm giác choáng lúc đầu [16] |
| **MarginNote** | Chọn chữ là thành trích đoạn, đọc và ghi cùng màn hình | Toolbar đổi theo từng chế độ, tốn thời gian học [15] |
| **Heptabase** | Highlight là đối tượng dùng lại được [17] | Phải qua menu, copy link rồi paste embed. Quá nhiều bước cho lúc đang đọc |

**Khoảng trống Zbook nhắm tới:** VSCode chuyển file nhanh nhưng không dành cho PDF. Zotero nối PDF với note tốt nhưng tìm kiếm thiếu ngữ cảnh. Obsidian viết tốt nhưng PDF cần plugin. Zbook gộp ba điểm mạnh này trong một khung ít thành phần hơn cả ba.

## 3. Bố cục

```
┌──────────────────────────────────────────────────────────────────┐
│ ▣ Giải tích ▾     [ Tìm hoặc mở…  Ctrl+P ]          ◧ ◨   – □ × │ 36
├───────────────┬───────────────────────────┬──────────────────────┤
│ ⌕ Tìm trong   │ Strang.pdf │ Spivak.pdf   │ Chuỗi hội tụ.md      │ 34
│   project     ├───────────────────────────┼──────────────────────┤
│               │                           │ # Chuỗi hội tụ       │
│ ▾ PDF       6 │      trang PDF            │ > "…trích…" [tr. 42] │
│  ▯ Strang 42% │      ▓▓ highlight ▓▓      │ Ý tôi hiểu là…       │
│  ▯ Spivak  8% │      ┌ Thẻ AI ─────┐      │  ✓ Kiểm tra ý hiểu   │
│  ▯ Bài giảng  │      │ gợi ý…      │      │                      │
│ ▾ Ghi chú   4 │      └─────────────┘      │                      │
│  ≡ Chuỗi …    │                           │                      │
│               │                           │                      │
│ ⚙  OCR 3/6    │  ‹ 42 / 512 ›   110%      │ Đã lưu               │ 26
└───────────────┴───────────────────────────┴──────────────────────┘
```

| Thành phần | Quy tắc |
|---|---|
| Sidebar | Rộng 256, kéo được 200 đến 400, ẩn hoàn toàn được |
| Pane | Tối thiểu 360. Mặc định chia 55/45 khi PDF đi với note, 50/50 khi cùng loại. Double-click thanh chia để về mặc định |
| Thanh chia | Nhìn thấy 1 px, vùng bắt chuột 9 px, hover 150 ms thì đổi màu nhấn dày 2 px |
| Cửa sổ | Tối thiểu 960×600. Khi 2 pane không đủ chỗ thì sidebar tự ẩn trước, pane không bị bóp dưới 360 |
| Chế độ tập trung | Ẩn sidebar, tab và thanh trạng thái, đưa chuột lên mép để hiện lại |

**Lý do mật độ gọn:** giao diện mới của VSCode chỉ tốn thêm khoảng 20 px ngang và 12 đến 18 px dọc ở 1920×1080 mà vẫn bị phàn nàn, phải thêm chế độ Compact [2]. Màn hình có 2 tài liệu còn chật hơn màn hình code.

## 4. Quyết định UX theo nhóm tính năng

### 4.1 Project và sidebar

- Tên project ở góc trái là nút đổi project. Mỗi project nhớ toàn bộ trạng thái: pane, tab, vị trí đọc, độ rộng.
- Mở app là vào thẳng project gần nhất, đúng chỗ đang đọc. Màn hình chọn project chỉ hiện ở lần đầu hoặc khi được gọi.
- Hàng PDF: icon, tên, phần trăm đã đọc. Hàng note: icon, tên. Hover mới hiện nút "…".
- Mỗi nhóm có một cấp thư mục con tùy chọn. Thứ tự mặc định do người dùng kéo, vì thứ tự học mang ý nghĩa.
- PDF đang OCR vẫn đọc được ngay. Hàng hiện vòng tiến trình thay cho phần trăm, trang đã xong thì tìm được luôn.
- **Trạng thái rỗng:** nhóm PDF là vùng thả có viền đứt "Thả PDF vào đây hoặc chọn file". Nhóm note là một nút "Ghi chú mới".
- **File bị mất hoặc đổi chỗ:** hàng mờ đi, có nút "Tìm lại file". Không xóa note hay highlight.
- **Tránh:** cây thư mục sâu, tag, graph, icon màu tùy biến. Đây là phần làm Obsidian phức tạp với nhu cầu này.

### 4.2 Tab, chuyển file và 2 pane

| Thao tác | Kết quả |
|---|---|
| Click file | Mở tab xem trước ở pane đang focus, thay tab xem trước cũ |
| Double-click, cuộn quá 1 trang, gõ chữ hoặc highlight | Tab xem trước thành tab giữ lại |
| Alt+click, Ctrl+Enter trong bảng tìm | Mở ở pane kia, tạo pane nếu chưa có |
| Ctrl+Tab | Chuyển theo thứ tự dùng gần nhất trong pane |
| Ctrl+1, Ctrl+2 | Focus pane trái, phải |
| Nút "Ghi chú kèm" trên PDF | Mở hoặc tạo note gắn với PDF này ở pane kia |
| Đóng tab cuối của một pane | Pane đóng, pane còn lại chiếm hết |

- Pane đang focus có gạch 2 px màu nhấn trên tab đang mở. Pane không focus dùng gạch xám. Không làm mờ nội dung, vì người học đọc cả hai bên.
- Cùng một PDF được mở ở cả 2 pane (xem hình ở trang này, lời giải ở trang khác). Cùng một note thì focus vào chỗ đang mở.
- Alt+← và Alt+→ quay lại sau mọi cú nhảy (link, kết quả tìm, mục lục, nguồn của AI). Sau khi nhảy, góc dưới hiện chip "Quay lại tr. 42" cho tới khi người dùng cuộn khoảng 2 trang.
- **Tránh:** pane thứ 3, chia ngang, tab ghim, nhóm tab.

### 4.3 Kéo thả

Mọi thứ có thể kéo đều dùng một ngữ pháp: nhấc lên, vùng nhận sáng lên, thả.

| Kéo | Thả vào | Kết quả |
|---|---|---|
| File ở sidebar, tab | Giữa pane | Mở ở pane đó |
| File ở sidebar, tab | 25% mép trái hoặc phải khi có 1 pane | Chia đôi, xem trước chiếm nửa màn hình |
| File, tab khi đã có 2 pane | Bất kỳ đâu trong pane | Mở ở pane đó. Không có vùng mép vì không thể có pane thứ 3 |
| PDF từ hệ điều hành | Sidebar hoặc pane | Thêm vào project. Thả vào pane thì mở luôn |
| Đoạn chọn hoặc highlight | Note | Chèn trích dẫn kèm link, vạch chèn cho thấy vị trí |
| File ở sidebar | Trong note | Chèn link tới file |

- Bắt đầu kéo sau khi di chuột 4 px để không kéo nhầm lúc click.
- Bóng kéo là thẻ nhỏ gồm icon và tên, không phải ảnh chụp cả trang.
- Vùng nhận có nhãn chữ: "Mở bên phải", "Mở tại đây", "Trích vào ghi chú".
- Esc hủy kéo. Mọi thao tác kéo đều có đường bàn phím tương đương.

### 4.4 Tìm kiếm xuyên PDF

**Vì sao ở sidebar:** kết quả phải còn đó khi người dùng nhảy qua nhiều tài liệu. Hộp nổi biến mất sau mỗi lần chọn.

- Mỗi kết quả: số trang, 1 đến 2 dòng ngữ cảnh, từ khóa tô nền. Nhóm theo tài liệu, có số lượng.
- Phím ↑↓ xem trước ngay ở pane đang focus mà ô tìm vẫn giữ focus. Enter chuyển focus vào tài liệu. Esc trả về vị trí trước khi tìm.
- Trong trang: mọi chỗ khớp tô nhạt, chỗ hiện tại tô đậm, và vạch đánh dấu trên thanh cuộn.
- Bộ lọc chỉ gồm "Tất cả, PDF, Ghi chú". Tùy chọn "khớp chính xác" nằm sau một icon.
- **Tiếng Việt:** gõ không dấu vẫn tìm được có dấu, kết quả khớp dấu xếp trên. Đây là hành vi mặc định.
- Trang OCR kém tin cậy có nhãn "OCR mờ", để người dùng hiểu vì sao đoạn trích sai chữ.
- Khi còn file chưa index xong: "Đã tìm 4/6 tài liệu", kết quả mới thêm vào cuối, không đảo thứ tự đang đọc.
- Tìm theo ngữ nghĩa, nếu có, là nhóm riêng "Liên quan" bên dưới kết quả chính xác. Không trộn, vì người dùng cần tin rằng keyword là keyword.
- Mục tiêu cảm nhận: kết quả đầu tiên dưới 100 ms sau phím cuối. Kiến trúc cần xác nhận bằng đo đạc.

### 4.5 Đọc PDF

- Chọn chữ thì hiện thanh nhỏ phía trên: 4 màu highlight, "Trích vào note", "Copy", "Hỏi AI". Tối đa 7 nút, không có menu lồng.
- Highlight lưu ngoài file PDF, bản gốc không bị sửa.
- Mặc định cuộn dọc, vừa bề rộng. Có vừa trang, 2 trang và cắt lề. Cắt lề rất đáng làm vì pane hẹp.
- Màu trang: **Gốc, Dịu, Tối**, độc lập với theme app, nhớ theo từng PDF. "Tối" cần giữ nguyên hình ảnh.
- Đổi zoom hoặc kéo thanh chia thì giữ nguyên điểm đang đọc ở giữa màn hình.
- Trang chưa vẽ xong hiện bản mờ rồi rõ dần, không hiện khung trắng.
- **Lỗi:** PDF có mật khẩu hỏi ngay trong pane. PDF hỏng nêu rõ lý do và cho mở bằng app khác.

### 4.6 Nối note với PDF

Người dùng Obsidian than phải sửa tên link mỗi lần dán [5]. Vì vậy link của Zbook có nhãn dùng được ngay:

```markdown
> Chuỗi hội tụ khi dãy tổng riêng có giới hạn hữu hạn.
> [Strang, tr. 42](../pdf/strang.pdf#page=42&hl=a1b2)
```

- Vẫn là markdown chuẩn, mở bằng app khác vẫn đọc được. Cú pháp cuối cùng do tài liệu kiến trúc chốt.
- Trong editor, link hiện thành chip `Strang · 42`. Click mở PDF ở **pane kia** để note không bị che, đoạn nguồn sáng lên 1,2 giây.
- Chiều ngược lại: đoạn đã trích có dấu nhỏ ở lề PDF, click thì mở đúng dòng trong note.
- Sau khi trích, con trỏ nằm ở dòng trống ngay dưới trích dẫn, có chữ gợi ý mờ "Viết lại bằng lời của bạn". Đây là chỗ UI khuyến khích paraphrase mà không ép.
- Nếu chưa mở note nào, "Trích vào note" thêm vào note kèm của PDF và báo nhỏ "Đã trích vào Chuỗi hội tụ, Mở". Không giật người dùng khỏi trang đang đọc.
- Nguồn bị xóa thì chip gạch xám, nội dung trích vẫn còn.

### 4.7 Soạn markdown

- Một chế độ duy nhất, không có nút chuyển Xem và Sửa. Ctrl+Shift+M xem mã nguồn khi cần.
- `**`, `*`, `` ` ``, link chỉ hiện ở đúng cụm có con trỏ. Dấu `#` của tiêu đề nằm ở lề trái nên chữ không dịch ngang.
- Chiều cao dòng cố định theo loại khối, nên hiện hay ẩn cú pháp không làm trang nhảy dọc.
- Người dùng chia hai phe: có người thấy cú pháp bung ra gây mất tập trung, có người cần thấy để sửa lỗi [6]. Hiện theo cụm là điểm giữa.
- Menu "/" chỉ có khoảng 8 mục: tiêu đề 1 đến 3, danh sách, việc cần làm, trích dẫn, code, công thức, bảng. Bôi đen hiện thanh định dạng nhỏ.
- Công thức LaTeX cần có từ đầu, vì tài liệu học thường có công thức.
- Tự lưu, chữ "Đã lưu" ở thanh dưới, không có hộp thoại.
- **Bộ gõ tiếng Việt là tiêu chí nghiệm thu bắt buộc.** Trong lúc ghép dấu không được vẽ lại cụm, không mở menu, không tự sửa. Công cụ mới vẫn hỏng chỗ này, như Cursor CLI trên Linux chỉ hiện chữ sau khi bấm cách [18]. Cần thử với Unikey, bộ gõ Windows, IBus/Fcitx và Telex trên macOS trước khi chọn UI framework.

### 4.8 Tiến độ đọc

- Phần trăm là số trang đã đọc chia tổng số trang. Nhảy tới trang cuối không làm tiến độ thành 100%.
- Khởi điểm đề xuất: một trang tính là đã đọc khi hiện ít nhất một nửa trong tổng cộng 8 giây và người dùng có hoạt động. Con số này là phỏng đoán, cần chỉnh được và cần thử thực tế.
- Người dùng luôn sửa được: "Đánh dấu đã đọc tới đây", "Chưa đọc", "Bỏ qua phần này" (phụ lục, mục lục).
- **Ba mức hiển thị:** phần trăm ở hàng sidebar, một dòng tổng ở đầu project ("Đã đọc 214/1.030 trang"), và dải mảnh 3 px cạnh thanh cuộn cho biết đoạn nào đã đọc.
- Tài liệu chỉ "xong" khi người dùng xác nhận. App gợi ý nhẹ, không tự kết luận là đã hiểu.
- **Tránh:** streak, điểm, nhắc nhở, màu đỏ cho phần chưa đọc.

### 4.9 AI không phá flow

**Bằng chứng thời điểm:** trong một thí nghiệm nhỏ (42 người, tác vụ phân loại số), bị ngắt giữa một cụm bước tốn thời gian nối lại hơn bị ngắt ở ranh giới cụm, khoảng 639 so với 515 ms [19]. Đây là tác vụ phòng thí nghiệm, không phải đọc sách, nên chỉ ủng hộ hướng đi chứ không chứng minh. Suy ra: AI không chủ động chen vào lúc đang đọc.

| Nơi gọi | Hành động | Hiển thị |
|---|---|---|
| Đoạn chọn trong PDF | "Giúp tôi qua chỗ này" | Thẻ neo cạnh đoạn, gợi ý theo nấc |
| Đoạn tự viết dưới trích dẫn | "Kiểm tra ý hiểu" (Ctrl+Enter) | Kết quả ngay dưới đoạn, trong note |
| Phần đã đọc | "Hỏi nhanh" (Ctrl+J) | Thẻ neo, câu trả lời kèm link trang |

- **Thẻ AI:** rộng 360, cao tối đa 50% pane, không che đoạn nguồn, kéo đi được. Esc thu thành chấm nhỏ ở lề để mở lại sau.
- **Gợi ý theo nấc:** mỗi lần chỉ hiện một nấc, nút "Gợi ý thêm" do người học bấm. Nội dung các nấc theo tài liệu sư phạm và harness.
- **Kiểm tra ý hiểu:** ba nhóm "Khớp", "Còn thiếu", "Cần xem lại", mỗi ý kèm link trang nguồn. Không chấm điểm, không viết sẵn câu thay thế, vì sửa hộ là làm thay.
- **Phần chưa đọc:** ghi "Bạn chưa đọc phần này" kèm nút "Mở tr. 57" và "Tôi đã học phần này rồi". Luôn có lối đi tiếp, vì app không biết người dùng đã học ở nơi khác hay chưa. Chính sách chặn cuối cùng theo tài liệu sư phạm.
- **Chữ AI không tự vào note.** Người dùng tự gõ hoặc copy. Phần copy từ AI có đánh dấu nguồn.
- **Trạng thái bắt buộc phải vẽ:** đang nạp model, đang đọc nguồn (nêu trang), đang trả lời (có nút Dừng), không tìm thấy căn cứ, thiếu VRAM, chưa cài model. AI tắt hoặc lỗi thì đọc, tìm và ghi vẫn chạy bình thường.
- **Tránh:** khung chat trống "Hỏi gì cũng được", nút AI nhấp nháy, tóm tắt tự động khi mở PDF, icon lấp lánh ở mọi nơi.

## 5. Hướng visual

**Tính cách:** một chiếc bàn học yên tĩnh. Khung app lùi lại, tài liệu là vùng sáng và sắc nét nhất. Lấy kỷ luật ít màu của theme 2026 nhưng không sao chép màu.

**Tham chiếu đã kiểm tra trong mã nguồn VSCode 1.152** [20]:

| | Dark 2026 | Light 2026 |
|---|---|---|
| Editor | `#121314` | `#FFFFFF` |
| Sidebar, tab, thanh trạng thái | `#191A1B` | `#FAFAFD` |
| Chữ | `#BBBEBF` | `#202020` |
| Viền | `#2A2B2C` | `#F0F1F2` |
| Nhấn | `#3994BC` | `#0069CC` |

Khung và editor chỉ lệch nhau rất ít sắc độ, phân vùng nhờ viền mảnh. VSCode dùng chữ 13 px cho thân, 12 cho nhãn, 11 cho phụ, hai độ đậm 400 và 600, bo góc 4/6/8/12 [20].

### 5.1 Token màu

| Token | Sáng | Tối | Dùng cho |
|---|---|---|---|
| `bg.chrome` | `#F7F7F5` | `#191A1C` | Sidebar, thanh tab, thanh trạng thái |
| `bg.surface` | `#FFFFFF` | `#131416` | Note, tab đang mở |
| `bg.sunken` | `#EFEFEC` | `#0E0F10` | Nền quanh trang PDF, ô nhập |
| `bg.raised` | `#FFFFFF` | `#222326` | Thẻ AI, menu, bảng lệnh |
| `bg.hover` | `#1F20230D` | `#FFFFFF0F` | Hover (5% và 6%) |
| `bg.selected` | `#DDE1EF` | `#2E3343` | Hàng đang chọn |
| `border.subtle` | `#E6E6E2` | `#2A2B2F` | Chia vùng, chỉ trang trí |
| `border.control` | `#83868C` | `#6E7178` | Viền ô nhập, checkbox |
| `text.primary` | `#1F2023` | `#D6D7DA` | Nội dung |
| `text.secondary` | `#5C5E63` | `#A0A2A8` | Nhãn, tab không mở |
| `text.tertiary` | `#67696F` | `#8E9097` | Phần trăm, số trang |
| `accent` | `#3B5BCC` | `#8FA6F5` | Focus, link, nút chính, vùng thả |
| `accent.on` | `#FFFFFF` | `#131416` | Chữ trên nền nhấn |
| `accent.soft` | `#3B5BCC1F` | `#8FA6F52E` | Nền vùng thả |
| `kind.pdf` | `#A34E1E` | `#E39A6C` | Icon PDF |
| `kind.note` | `#1B7472` | `#6FC2BE` | Icon note |
| `success` | `#2A7548` | `#74C08F` | "Khớp" |
| `warning` | `#8F6200` | `#DDB94F` | "Còn thiếu", OCR mờ |
| `danger` | `#B3372F` | `#EE8A82` | Lỗi, xóa |

**Highlight** (nền sáng, và khi hiển thị trên trang tối):

| Màu | Sáng | Trang tối |
|---|---|---|
| Vàng | `#FFE28A` | `#554E36` |
| Xanh lá | `#BFE8C5` | `#434F47` |
| Xanh dương | `#BFDDF7` | `#434C55` |
| Hồng | `#F9CADB` | `#53474D` |

Kết quả tìm: chỗ khớp `#FFE28A`, chỗ hiện tại `#FFB938` kèm viền 1 px `#8F6200`. Trang "Dịu": nền `#F6EEDD`, chữ `#3B3226`.

**Tương phản đã tính theo công thức WCAG:** mọi màu chữ, nhấn, loại file và trạng thái ở trên đạt ít nhất 4,5:1 trên cả 4 nền `bg.*` đặc. `border.control` đạt ít nhất 3:1. Chữ trên highlight đạt ít nhất 5,7:1.

Ba quy tắc đi kèm:
- Trên `bg.selected`, chữ phụ phải dùng `text.secondary`, vì `text.tertiary` chỉ còn khoảng 4:1.
- AI không có màu riêng. Thẻ AI dùng nền nổi, gạch trái 2 px màu nhấn, icon và nhãn chữ. Thêm một màu tím sẽ làm AI giành sự chú ý với tài liệu.
- Màu không bao giờ là tín hiệu duy nhất. PDF và note khác cả hình icon. Trạng thái luôn có chữ.

**Theme mặc định:** theo hệ điều hành. Tổng quan của NN/g cho thấy nền sáng thường đọc tốt hơn với thị lực bình thường, nhất là chữ nhỏ, nhưng app đọc dài nên có chế độ tối [21]. Vì vậy cả hai theme đều phải hoàn chỉnh.

### 5.2 Chữ

| Vai trò | Font | Cỡ / dòng | Độ đậm |
|---|---|---|---|
| UI thân, sidebar | Inter | 13 / 20 | 400 |
| Tab, nhãn | Inter | 12 / 16 | 400, đang mở 500 |
| Phụ (số trang, trạng thái) | Inter, số cùng bề rộng | 11 / 16 | 400 |
| Tiêu đề hộp thoại | Inter | 15 / 22 | 600 |
| Note thân | Inter, tùy chọn Source Serif 4 | 16 / 26 | 400 |
| Note H1 / H2 / H3 | như thân | 26/34, 20/28, 17/26 | 600 |
| Code | JetBrains Mono | 14 / 22 | 400 |

- Cả ba font có bộ ký tự tiếng Việt và giấy phép OFL, đã kiểm tra trong kho Google Fonts [22]. Đóng gói kèm app để chạy offline.
- Note dùng sans mặc định để khác với phần lớn sách PDF chữ có chân, nhìn là biết đâu là lời mình.
- Cột note rộng tối đa 680 px. Dòng 26 px đủ chỗ cho dấu chồng như "ễ", "ậ".
- Không viết IN HOA nhãn nhóm. VSCode cũng đã bỏ [2].

### 5.3 Khoảng cách, bo góc, đổ bóng, icon

- **Thang khoảng cách:** 2, 4, 6, 8, 12, 16, 20, 24, 32.
- **Chiều cao:** thanh tiêu đề 36, tab 34, hàng sidebar 28, thanh trạng thái 26, nút 28, ô nhập 32. Vùng bấm tối thiểu 24×24.
- **Note:** giữa đoạn 12, giữa mục danh sách 4, trước H2 28, sau H2 8. Lề pane 32, giảm còn 20 khi pane hẹp hơn 480.
- **Bo góc:** 4 (hàng, chip), 6 (nút, ô nhập), 8 (thẻ, menu), 12 (hộp thoại). Trang PDF và pane bo 0.
- **Đổ bóng:** chỉ cho lớp nổi. Sáng `0 4px 16px #0000001F`, tối `0 6px 20px #00000080`, cả hai kèm viền 1 px.
- **Icon:** *(từ 25/12/2026 app dùng bộ icon riêng, xem `06` mục 7; tên file giữ như dưới đây)* Lucide, giấy phép ISC [23], cỡ 16, nét 1,5. Hình gợi ý: PDF `file-text`, note `notebook-pen`, tìm `search`, chia pane `columns-2`, trích `quote`, kiểm tra ý hiểu `message-square-check`, gợi ý `lightbulb`. Nút chỉ có icon phải có tooltip kèm phím tắt. Các tên này đều có trong Lucide 1.96.0.
- **Focus bàn phím:** viền 2 px màu nhấn, cách 1 px.

### 5.4 Motion

Material khuyên 150 đến 200 ms cho desktop, ngắn hơn di động [24]. Zbook theo khoảng này.

| Token | Thời gian | Đường cong | Dùng cho |
|---|---|---|---|
| `instant` | 0 | | Chuyển tab, đổi trang, kết quả tìm, gõ chữ |
| `fast` | 80 ms | linear | Hover, nhấn |
| `base` | 120 ms | `cubic-bezier(0, 0, 0.2, 1)` | Menu, thanh chọn chữ, vùng thả hiện ra |
| `move` | 160 ms | `cubic-bezier(0.4, 0, 0.2, 1)` | Tab dạt chỗ, thu gọn nhóm, thẻ AI |
| `layout` | 200 ms | `cubic-bezier(0.4, 0, 0.2, 1)` | Mở và đóng pane, ẩn sidebar |
| `flash` | giữ 700, mờ 500 ms | linear | Chỉ đoạn nguồn sau khi nhảy |

**Kịch bản kéo thả mở tài liệu:**
1. Di quá 4 px: thẻ kéo hiện trong 80 ms, hàng gốc còn 50% độ đậm.
2. Trong lúc kéo: thẻ bám con trỏ 1:1, không trễ, không lò xo.
3. Vào vùng nhận: nền `accent.soft` và nhãn hiện trong 120 ms. Đổi từ "giữa" sang "mép" thì khung trượt 120 ms.
4. Thả: khung xem trước trở thành pane trong 200 ms, nội dung hiện ngay từ khung đầu.
5. Hủy: thẻ mờ đi 120 ms, không bay về chỗ cũ.

**Quy tắc hiệu năng:**
- Trong lúc kéo thanh chia hoặc chạy `layout`, co giãn ảnh trang đã có rồi vẽ nét lại khi dừng. Không vẽ lại PDF ở mỗi khung hình.
- Mọi animation ngắt được và không khóa thao tác.
- Khi hệ điều hành bật giảm chuyển động: `move` và `layout` về 0, giữ đổi màu.
- Không nảy, không parallax, không animation lúc mở app.

## 6. Phím tắt

| Phím (macOS dùng Cmd thay Ctrl) | Việc |
|---|---|
| Ctrl+P | Mở file, gõ `>` để chạy lệnh |
| Ctrl+Shift+F | Tìm trong cả project |
| Ctrl+F | Tìm trong tài liệu |
| Ctrl+\ | Mở hoặc đóng pane thứ 2 |
| Ctrl+1, Ctrl+2 | Focus pane |
| Ctrl+Tab (cả macOS) | Tab dùng gần nhất |
| Alt+←, Alt+→ | Lùi, tiến sau khi nhảy |
| Ctrl+Shift+B | Ẩn hoặc hiện sidebar |
| Ctrl+Shift+E | Trích đoạn chọn vào note |
| Ctrl+J | Hỏi AI về đoạn chọn |
| Ctrl+Enter trong note | Kiểm tra ý hiểu của đoạn này |
| Ctrl+N | Ghi chú mới |

Ctrl+B dành cho in đậm trong note nên sidebar không dùng phím quen của VSCode. Trên macOS, Lùi và Tiến nên là Cmd+[ và Cmd+], vì Option+mũi tên dùng để nhảy từ khi soạn.

## 7. Danh sách màn hình cho canvas

Vẽ cả sáng và tối cho màn hình đánh dấu ★. Khung chuẩn 1440×900, thêm một khung 1100×700 để kiểm tra chỗ chật.

| Tab canvas | Màn hình và trạng thái |
|---|---|
| **Nền tảng** | Bảng token, chữ, icon, nút, hàng sidebar (thường, hover, chọn, OCR, mất file) |
| **Project và đọc** | ★ PDF cạnh note, một pane, sidebar rỗng, đang OCR, tiến độ, chế độ tập trung |
| **Đa nhiệm** | 5 bước kéo thả ở mục 5.4, 2 PDF cạnh nhau, tab xem trước và tab giữ lại, chip "Quay lại" |
| **Tìm kiếm** | ★ Kết quả nhóm theo PDF, Ctrl+P, đang index dở, không có kết quả, "OCR mờ" |
| **Ghi chú** | ★ Soạn thảo, cú pháp hiện theo cụm, trích dẫn và chip nguồn, menu "/", nguồn bị mất |
| **AI** | ★ Thẻ gợi ý theo nấc, kiểm tra ý hiểu, hỏi nhanh, phần chưa đọc, nạp model, thiếu VRAM, không có căn cứ |

## 8. Đối chiếu mục tiêu ban đầu

| Mục tiêu của Keishi | Quyết định đáp ứng |
|---|---|
| Nhiều PDF trong project, chuyển nhanh | 4.1, 4.2, Ctrl+P, Ctrl+Tab, nhớ vị trí |
| Tìm một keyword qua nhiều PDF đã OCR | 4.4 |
| Theo dõi tiến độ trong project | 4.8 |
| Markdown mượt, đơn giản hơn Obsidian | 4.6, 4.7 |
| 2 nhóm file, tối đa 2 cửa sổ | 3, 4.1, 4.3 |
| AI giúp qua bước khó, không làm thay | 4.9 |
| Học bằng paraphrase | Dòng gợi ý sau trích dẫn, "Kiểm tra ý hiểu" |
| Hiện đại, tối giản, tín hiệu rõ, kéo thả mượt | 5 |

## 9. Điều chưa chắc, cần thử sớm

1. **Gõ tiếng Việt và ẩn cú pháp theo cụm** trong UI framework được chọn. Rủi ro lớn nhất, nên làm bản thử trước.
2. **Co giãn PDF mượt khi kéo thanh chia** trên máy có GPU đang chạy model.
3. **Ngưỡng 8 giây** cho một trang đã đọc.
4. **Thẻ AI neo cạnh đoạn** có đủ chỗ khi pane chỉ rộng 360 hay không. Phương án lùi: thẻ dính đáy pane.
5. **Giới hạn nghiên cứu:** dựa trên tài liệu chính thức, blog, diễn đàn và mã theme. Chưa dùng trực tiếp các app và chưa phỏng vấn người dùng. Ý kiến diễn đàn không đại diện cho mọi người dùng.

## 10. Nguồn

1. [VSCode, User interface](https://code.visualstudio.com/docs/editing/userinterface)
2. [VSCode blog, Modernizing the VS Code UI, 15/10/2026](https://code.visualstudio.com/blogs/2026/10/15/modern-ui)
3. [Windows Forum, tổng hợp phản hồi về Modern UI](https://windowsforum.com/news/vs-code-modern-ui-compact-density-connected-tabs-and-classic-ui-rollback-settings.448521/)
4. [PDF++, Backlink highlighting](https://ryotaushio.github.io/obsidian-pdf-plus/backlink-highlighting-basics.html)
5. [Obsidian Forum, dán link đoạn chọn PDF](https://forum.obsidian.md/t/qol-changes-for-pasting-pdf-selection-links-in-notes/86484)
6. [Obsidian Forum, chế độ WYSIWYG](https://forum.obsidian.md/t/fully-visual-editor-mode-wysiwyg/41517)
7. [Obsidian Forum, nhớ trang PDF](https://forum.obsidian.md/t/remember-pdf-page-location/6053) (2020 đến 2023, chưa xác nhận tình trạng hiện nay)
8. [Notion, Updating the design of Notion pages](https://www.notion.com/fr/blog/updating-the-design-of-notion-pages)
9. [AlternativeTo, Notion 3.4](https://alternativeto.net/news/2026/3/notion-3-4-adds-dashboard-sidebar-revamp-tabs-block-page-archiving-and-presentation-mode/)
10. [Zotero, PDF Reader and Note Editor](https://www.zotero.org/support/pdf_reader)
11. [Zotero 8 changelog](https://www.zotero.org/support/8.0_changelog)
12. [Zotero Forums, hiển thị kết quả tìm kiếm](https://forums.zotero.org/discussion/36113/better-display-of-search-results/p2)
13. [Zotero Forums, kéo thả không nhất quán](https://forums.zotero.org/discussion/comment/426197/)
14. [PDF Expert, Reading mode](https://support.readdle.com/pdfexpert/reading-pdfs/reading-mode)
15. [Paperlike, LiquidText và MarginNote](https://paperlike.com/blogs/paperlikers-insights/liquidtext-vs-marginnote)
16. [Capterra, đánh giá LiquidText](https://www.capterra.com/p/264823/Liquid-Text/reviews/)
17. [Heptabase, đọc PDF](https://wiki.heptabase.com/pdf-annotation)
18. [Cursor Forum, lỗi gõ tiếng Việt](https://forum.cursor.com/t/vietnamese-characters-dont-appear-while-typing-they-only-appear-after-the-space-bar/161269)
19. [Hirsch và cộng sự, Frontiers in Psychology, 2025](https://pmc.ncbi.nlm.nih.gov/articles/PMC11775001/)
20. Mã nguồn VSCode, nhánh main: [2026-dark.json](https://raw.githubusercontent.com/microsoft/vscode/main/extensions/theme-defaults/themes/2026-dark.json), [2026-light.json](https://raw.githubusercontent.com/microsoft/vscode/main/extensions/theme-defaults/themes/2026-light.json), [baseSizes.ts](https://raw.githubusercontent.com/microsoft/vscode/main/src/vs/platform/theme/common/sizes/baseSizes.ts)
21. [NN/g, Dark mode](https://www.nngroup.com/articles/dark-mode/)
22. Google Fonts: [Inter](https://raw.githubusercontent.com/google/fonts/main/ofl/inter/METADATA.pb), [Source Serif 4](https://raw.githubusercontent.com/google/fonts/main/ofl/sourceserif4/METADATA.pb), [JetBrains Mono](https://raw.githubusercontent.com/google/fonts/main/ofl/jetbrainsmono/METADATA.pb)
23. [Lucide, giấy phép](https://lucide.dev/license)
24. [Material Design 1, Duration & easing](https://m1.material.io/motion/duration-easing.html) (bản cũ, không còn cập nhật)
