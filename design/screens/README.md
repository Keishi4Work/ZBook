# Hình màn hình

Chụp từ canvas thiết kế, mỗi hình một trạng thái. Chỉ mở hình của việc đang làm. Hình có đuôi `Dark` là theme tối. Hành vi ở `docs/ui/<tab>.md`; kích thước và màu lấy từ `../tokens.json`, không đo từ hình.

`Prototype` là bản bấm thử, không có hình; logic nằm ở `../src/prototype.py`, `library_proto.py`, `pdf_proto.py`, `search_proto.py`, `note_proto.py`, `ai_prototype.py`.

## Design system

| Hình | Nội dung |
|---|---|
| [`kit/Main`](kit/Main.png) | Màu |
| [`kit/Type`](kit/Type.png) | Chữ, khoảng cách, icon |
| [`kit/Components`](kit/Components.png) | Component, sáng |
| [`kit/ComponentsDark`](kit/ComponentsDark.png) | Component, tối |
| [`kit/AiCards`](kit/AiCards.png) | Thẻ AI: Hỏi ba lượt, Kiểm tra ý hiểu, Giải nghĩa, sáng |
| [`kit/AiCardsDark`](kit/AiCardsDark.png) | Thẻ AI, tối |
| [`kit/Motion`](kit/Motion.png) | Motion, bấm Chạy để xem |

## Khung ứng dụng

| Hình | Nội dung |
|---|---|
| [`frame/TwoPane`](frame/TwoPane.png) | PDF cạnh ghi chú, sáng |
| [`frame/TwoPaneDark`](frame/TwoPaneDark.png) | PDF cạnh ghi chú, tối, trang tối |
| [`frame/OnePane`](frame/OnePane.png) | Một pane |
| [`frame/TwoPdf`](frame/TwoPdf.png) | Hai PDF cạnh nhau, chip Quay lại sau khi nhảy |
| [`frame/Drag1`](frame/Drag1.png) | 1. Nhấc lên: di quá 4 px, thẻ hiện trong 80 ms |
| [`frame/Drag2`](frame/Drag2.png) | 2. Giữa pane: mở thành tab tại đây |
| [`frame/Drag3`](frame/Drag3.png) | 3. Cách mép 25%: khung trượt sang nửa phải, 120 ms |
| [`frame/Drag4`](frame/Drag4.png) | 4. Thả: pane mở rộng trong 200 ms, nội dung có ngay |
| [`frame/Drag5`](frame/Drag5.png) | 5. Xong: hai pane, pane mới giữ focus |
| [`frame/Drag6`](frame/Drag6.png) | Khi đã có hai pane: cả pane là một vùng nhận, không có pane thứ ba |
| [`frame/Narrow`](frame/Narrow.png) | Cửa sổ 1100×700, sidebar 256 |
| [`frame/Min`](frame/Min.png) | Cửa sổ nhỏ nhất 960×600, sidebar tự ẩn |
| [`frame/Focus`](frame/Focus.png) | Chế độ tập trung, chỉ còn tài liệu |

## Project

| Hình | Nội dung |
|---|---|
| [`library/Welcome`](library/Welcome.png) | Chưa có project |
| [`library/WelcomeDrop`](library/WelcomeDrop.png) | 1. Kéo 6 PDF từ máy vào cửa sổ |
| [`library/NameProject`](library/NameProject.png) | 2. Đặt tên project |
| [`library/JustAdded`](library/JustAdded.png) | 3. File có ngay, việc nền chạy sau |
| [`library/Home`](library/Home.png) | Mở app: đọc tiếp đúng chỗ lần trước |
| [`library/HomeDark`](library/HomeDark.png) | Mở app, bản tối |
| [`library/ProjectMenu`](library/ProjectMenu.png) | Đổi project từ góc trái trên |
| [`library/RemoveProject`](library/RemoveProject.png) | Gỡ project: chỉ rời khỏi danh sách |
| [`library/AddDrop`](library/AddDrop.png) | Thả PDF vào sidebar: thêm vào project, không đổi trang đang đọc |
| [`library/MenuPdf`](library/MenuPdf.png) | Thao tác với PDF: nút … hoặc chuột phải |
| [`library/MenuNote`](library/MenuNote.png) | Thao tác với ghi chú |
| [`library/NewNote`](library/NewNote.png) | Ghi chú mới: đặt tên tại chỗ, Enter để viết ngay |
| [`library/Reorder`](library/Reorder.png) | Kéo để xếp theo thứ tự học |
| [`library/Collapsed`](library/Collapsed.png) | Gập một nhóm |
| [`library/Many`](library/Many.png) | 50 PDF: nhóm PDF cuộn riêng, Ghi chú luôn thấy được |
| [`library/QuickOpen`](library/QuickOpen.png) | Ctrl P: file vừa rời đi đứng đầu, Enter là quay lại |
| [`library/QuickOpenDark`](library/QuickOpenDark.png) | Ctrl P, bản tối |
| [`library/QuickType`](library/QuickType.png) | Gõ không dấu vẫn ra |
| [`library/QuickFuzzy`](library/QuickFuzzy.png) | Gõ chữ đầu: “bt” |
| [`library/QuickNone`](library/QuickNone.png) | Không có file nào khớp |
| [`library/Commands`](library/Commands.png) | Bảng lệnh: gõ > |
| [`library/EmptyProject`](library/EmptyProject.png) | Project rỗng |
| [`library/FileMissing`](library/FileMissing.png) | File gốc bị dời hoặc xóa |
| [`library/DriveOff`](library/DriveOff.png) | Ổ đĩa ngoài chưa cắm |
| [`library/DifferentFile`](library/DifferentFile.png) | Tìm lại nhưng nội dung khác |
| [`library/Duplicate`](library/Duplicate.png) | Thêm file đã có: chọn sáng file cũ |
| [`library/Skipped`](library/Skipped.png) | Thả lẫn file không phải PDF |
| [`library/RemovedPdf`](library/RemovedPdf.png) | Gỡ PDF: không hỏi trước, có Hoàn tác |
| [`library/TrashedNote`](library/TrashedNote.png) | Xóa ghi chú: vào Thùng rác của máy |
| [`library/FolderExists`](library/FolderExists.png) | Thư mục đã có sẵn ghi chú |

## Đọc PDF

| Hình | Nội dung |
|---|---|
| [`pdf/Reading`](pdf/Reading.png) | Đang đọc, sáng |
| [`pdf/ReadingDark`](pdf/ReadingDark.png) | Đang đọc, tối, trang Tối |
| [`pdf/Outline`](pdf/Outline.png) | Mục lục mở bằng nút ở góc trái thanh dưới |
| [`pdf/Jump`](pdf/Jump.png) | Vừa nhảy từ mục lục: chip đưa về chỗ cũ |
| [`pdf/View`](pdf/View.png) | Nhấn vào mức zoom: cách xem và màu trang của riêng file này |
| [`pdf/GoTo`](pdf/GoTo.png) | Nhấn vào số trang để gõ trang cần tới, thấy trước tên mục |
| [`pdf/Switcher`](pdf/Switcher.png) | Ctrl Tab: danh sách theo thứ tự dùng gần nhất, kèm trang đang đọc dở |
| [`pdf/TabsMany`](pdf/TabsMany.png) | Nhiều tab trong pane hẹp: tab co lại, phần còn lại nằm trong danh sách |
| [`pdf/TabMenu`](pdf/TabMenu.png) | Chuột phải vào tab |
| [`pdf/DragTab`](pdf/DragTab.png) | Kéo tab vào mép phải: thấy trước nửa màn hình sẽ mở |
| [`pdf/SplitPdf`](pdf/SplitPdf.png) | Thả xong: bài tập mở cạnh lý thuyết |
| [`pdf/SplitPdfDark`](pdf/SplitPdfDark.png) | Hai PDF cạnh nhau, tối, mỗi file một màu trang |
| [`pdf/SamePdf`](pdf/SamePdf.png) | Cùng một file ở hai pane, mỗi bên một vị trí |
| [`pdf/Divider`](pdf/Divider.png) | Kéo vạch chia: trang co giãn theo bề rộng, giữ nguyên dòng đang đọc |
| [`pdf/DropOS`](pdf/DropOS.png) | Kéo PDF từ ngoài vào: thêm vào project và mở luôn |
| [`pdf/Select`](pdf/Select.png) | Bôi đen: sáu thao tác hiện ngay trên đoạn chọn |
| [`pdf/SelectDark`](pdf/SelectDark.png) | Bôi đen, tối, trang Tối |
| [`pdf/HlEdit`](pdf/HlEdit.png) | Nhấn vào một highlight: đổi màu hoặc xóa |
| [`pdf/SelectNarrow`](pdf/SelectNarrow.png) | Pane hẹp hơn 480: thanh chỉ còn icon |
| [`pdf/DragQuote`](pdf/DragQuote.png) | Kéo đoạn chọn sang ghi chú: vạch cho thấy chỗ sẽ chèn |
| [`pdf/QuoteDone`](pdf/QuoteDone.png) | Trích khi chưa mở ghi chú nào: vẫn ở nguyên trang đang đọc |
| [`pdf/OcrRunning`](pdf/OcrRunning.png) | File scan đọc được ngay, trang đang xem được làm trước |
| [`pdf/OcrSelect`](pdf/OcrSelect.png) | Bôi đen khi chữ chưa sẵn sàng: nói rõ lý do, không im lặng |
| [`pdf/OcrDetail`](pdf/OcrDetail.png) | Nhấn vào tiến trình ở thanh dưới |
| [`pdf/OcrFailed`](pdf/OcrFailed.png) | Vài trang lỗi: trang khác vẫn dùng bình thường |
| [`pdf/OcrLow`](pdf/OcrLow.png) | Bản scan mờ: có nhãn ở góc trang, vẫn bôi đen và trích được |
| [`pdf/BrokenText`](pdf/BrokenText.png) | PDF cũ lỗi font: nhìn vẫn đẹp nhưng không tìm được, nên tự nhận dạng lại |
| [`pdf/OcrStates`](pdf/OcrStates.png) | Các trạng thái khác của nhận dạng chữ |
| [`pdf/Empty`](pdf/Empty.png) | Chưa mở tài liệu nào |
| [`pdf/Loading`](pdf/Loading.png) | Đang tải trang: khung đúng kích thước, chữ hiện vào đúng chỗ |
| [`pdf/Password`](pdf/Password.png) | PDF có mật khẩu: nhập ngay trong pane |
| [`pdf/PasswordWrong`](pdf/PasswordWrong.png) | Sai mật khẩu |
| [`pdf/Corrupt`](pdf/Corrupt.png) | PDF hỏng |
| [`pdf/Missing`](pdf/Missing.png) | File gốc bị dời hoặc xóa |
| [`pdf/NoOutline`](pdf/NoOutline.png) | File không có mục lục |

## Tìm kiếm

| Hình | Nội dung |
|---|---|
| [`search/Before`](search/Before.png) | Bắt đầu: Ctrl Shift F, các lần tìm gần đây |
| [`search/Results`](search/Results.png) | Đang xem trước: ô tìm giữ focus, trang nhảy theo ↑↓ |
| [`search/ResultsDark`](search/ResultsDark.png) | Đang xem trước, tối |
| [`search/Beside`](search/Beside.png) | Ctrl Enter: mở kết quả sang pane bên cạnh để so sánh |
| [`search/Scan`](search/Scan.png) | Kết quả trong trang quét, có nhãn OCR mờ |
| [`search/Fold`](search/Fold.png) | Gõ không dấu |
| [`search/Exact`](search/Exact.png) | Đúng cụm: nút “” hoặc tự gõ ngoặc kép |
| [`search/Loose`](search/Loose.png) | Không có đúng cụm: hiện trang có đủ các từ |
| [`search/Notes`](search/Notes.png) | Chỉ ghi chú: hiện tiêu đề mục thay số trang |
| [`search/Scope`](search/Scope.png) | Đổi phạm vi |
| [`search/All`](search/All.png) | Mọi project: nhóm theo project trước |
| [`search/Pending`](search/Pending.png) | Đang nhận dạng chữ: kết quả mới thêm vào cuối |
| [`search/None`](search/None.png) | Không có kết quả |
| [`search/NoneFilter`](search/NoneFilter.png) | Không có vì đang lọc |
| [`search/Failed`](search/Failed.png) | Có trang không nhận dạng được |
| [`search/Rebuild`](search/Rebuild.png) | Đang dựng lại chỉ mục |
| [`search/Related`](search/Related.png) | P1: nhóm “Liên quan” theo ý nghĩa, tách riêng |
| [`search/Find`](search/Find.png) | Ctrl F: tìm trong file đang mở, chỉ trong pane đang focus |
| [`search/FindNone`](search/FindNone.png) | Ctrl F không thấy: chuyển sang tìm cả project |

## Ghi chú

| Hình | Nội dung |
|---|---|
| [`note/Beside`](note/Beside.png) | Ghi chú cạnh PDF, sáng |
| [`note/BesideDark`](note/BesideDark.png) | Ghi chú cạnh PDF, tối |
| [`note/Write`](note/Write.png) | Chỉ có ghi chú: công thức, danh sách, ảnh, code |
| [`note/Narrow`](note/Narrow.png) | Cửa sổ 1100×700 |
| [`note/Syntax`](note/Syntax.png) | Ký hiệu markdown chỉ hiện ở cụm có con trỏ |
| [`note/Slash`](note/Slash.png) | Gõ / ở đầu dòng |
| [`note/Format`](note/Format.png) | Bôi đen trong ghi chú |
| [`note/Formula`](note/Formula.png) | Sửa công thức, hình vẽ cập nhật theo từng phím |
| [`note/FormulaError`](note/FormulaError.png) | Công thức gõ dở: giữ hình vẽ gần nhất |
| [`note/Quote1`](note/Quote1.png) | 1. Bôi đen: bấm Trích, hoặc kéo thẳng đoạn chọn |
| [`note/Quote2`](note/Quote2.png) | 2. Đang kéo: vạch chèn bám khe giữa hai đoạn |
| [`note/Quote3`](note/Quote3.png) | 3. Thả: con trỏ chờ sẵn dưới trích dẫn |
| [`note/QuoteNoNote`](note/QuoteNoNote.png) | Chưa mở ghi chú nào: trích vào ghi chú kèm, vẫn ở trang đang đọc |
| [`note/Jump`](note/Jump.png) | Bấm nguồn trong ghi chú: PDF về đúng đoạn, viền sáng 1,2 giây |
| [`note/Backlink`](note/Backlink.png) | Bấm dấu ở lề trang: ghi chú về đúng dòng |
| [`note/FromAI`](note/FromAI.png) | Chép từ thẻ AI: khối riêng, kèm lời mời viết lại |
| [`note/FromOcr`](note/FromOcr.png) | Trích từ bản quét mờ: rê vào nhãn thì nhắc so lại với trang gốc |
| [`note/PageOcr`](note/PageOcr.png) | Bôi đen ở trang chưa có chữ: báo chờ, trang được ưu tiên |
| [`note/New`](note/New.png) | Ghi chú mới: con trỏ ở tiêu đề |
| [`note/Reload`](note/Reload.png) | File đổi ở app khác, bên này chưa sửa: tự nạp |
| [`note/SaveFail`](note/SaveFail.png) | Không ghi được file |
| [`note/SourceLost`](note/SourceLost.png) | PDF nguồn đã bị gỡ: chữ trích còn nguyên |
| [`note/Conflict`](note/Conflict.png) | Hai nơi cùng sửa |

## AI học tập

| Hình | Nội dung |
|---|---|
| [`ai/Ask`](ai/Ask.png) | Hỏi: AI trích câu gốc và hỏi một câu dẫn, không trả lời hộ |
| [`ai/Check`](ai/Check.png) | Kiểm tra ý hiểu: trả lời thẳng một dòng, rồi so từng ý với câu gốc |
| [`ai/Gate`](ai/Gate.png) | Hỏi về phần chưa đọc: nhắc nhẹ, vẫn hỏi được |
| [`ai/AskDark`](ai/AskDark.png) | Hỏi, tối |
| [`ai/CheckDark`](ai/CheckDark.png) | Kiểm tra ý hiểu, tối |
| [`ai/GateDark`](ai/GateDark.png) | Hỏi về phần chưa đọc, tối |
| [`ai/H0`](ai/H0.png) | 1. Bôi đen đoạn vướng, chọn Hỏi |
| [`ai/H1`](ai/H1.png) | 2. Lượt 1: câu gốc và một câu dẫn. Giải thích nằm trong menu |
| [`ai/H2`](ai/H2.png) | 3a. Lượt 2, đã viết thử: chỗ đúng, chỗ lệch, gợi bước kế |
| [`ai/H3`](ai/H3.png) | 3b. Lượt 2, chưa viết gì: tách câu hỏi nhỏ hơn |
| [`ai/H6`](ai/H6.png) | 4a. Tự trả lời được: xác nhận bằng câu gốc, mời viết lại |
| [`ai/H4`](ai/H4.png) | 4b. Giải thích bước này: chỉ bước đang vướng, có nguồn |
| [`ai/H5`](ai/H5.png) | 5. Esc: thẻ thu thành chấm ở lề, đọc tiếp đúng dòng |
| [`ai/K0`](ai/K0.png) | 1. Sau khi trích: mời viết, không ép |
| [`ai/K1`](ai/K1.png) | 2. Đang so với đoạn gốc |
| [`ai/K2`](ai/K2.png) | 3. Bấm Sửa và kiểm lại: con trỏ về đúng cụm lệch |
| [`ai/K3`](ai/K3.png) | 4. Chỉ phần vừa sửa được kiểm lại |
| [`ai/K4`](ai/K4.png) | 5. Mọi ý khớp, đủ ý chính, hai lần kiểm giống nhau |
| [`ai/K5`](ai/K5.png) | Ý tự thêm mà tài liệu không nói: không coi là sai |
| [`ai/K12`](ai/K12.png) | Mọi ý đều nằm ngoài đoạn |
| [`ai/K6`](ai/K6.png) | Hai lần kiểm khác nhau: nói rõ chưa chắc ý nào |
| [`ai/K13`](ai/K13.png) | Khớp, nhưng chưa biết có thiếu ý không |
| [`ai/K7`](ai/K7.png) | Không kiểm được: đặt câu gốc cạnh lời của mình |
| [`ai/K8`](ai/K8.png) | Tôi không đồng ý: đọc lại nguồn, đổi hay giữ đều theo câu gốc |
| [`ai/K9`](ai/K9.png) | Gần như chép nguyên văn: nhắc ngay, chưa gọi AI |
| [`ai/K10`](ai/K10.png) | Gọi từ PDF khi chưa mở ghi chú: viết ngay trong thẻ |
| [`ai/K11`](ai/K11.png) | Phản hồi trong thẻ: cùng thứ tự, xếp dọc |
| [`ai/Q0`](ai/Q0.png) | Ctrl J khi đang chọn một đoạn |
| [`ai/Q1`](ai/Q1.png) | Trang đã đọc: vào thẳng lượt 1 |
| [`ai/Q2`](ai/Q2.png) | Câu tra cứu: câu trích đã là câu trả lời |
| [`ai/Q3`](ai/Q3.png) | Phần chưa đọc, bấm Vẫn hỏi: vào lượt 1, không ra lời giải |
| [`ai/Q4`](ai/Q4.png) | Phần chưa đọc, bấm Viết phỏng đoán |
| [`ai/Q5`](ai/Q5.png) | Phỏng đoán tính là một lần thử: vào lượt 2 |
| [`ai/Q6`](ai/Q6.png) | Có ở cả phần đã đọc và chưa đọc |
| [`ai/Q7`](ai/Q7.png) | Không có trong tài liệu |
| [`ai/Q8`](ai/Q8.png) | Nhờ tóm tắt: dàn ý trước, vẫn tóm tắt được |
| [`ai/X1`](ai/X1.png) | Bài tập, lượt 1: chỉ vào đề bài, không lộ đáp án |
| [`ai/X2`](ai/X2.png) | Bài tập, giải thích: mỗi lần một bước, không giải hộ cả bài |
| [`ai/D1`](ai/D1.png) | Giải nghĩa: trả lời ngay, không hỏi ngược |
| [`ai/Narrow`](ai/Narrow.png) | Pane dưới 480 px: thẻ dính đáy, không che đoạn |
| [`ai/TwoCol`](ai/TwoCol.png) | PDF hai cột: thẻ nằm dưới đoạn, rộng bằng cột |
| [`ai/S1`](ai/S1.png) | Chưa có model |
| [`ai/S2`](ai/S2.png) | Đang tải model |
| [`ai/S3`](ai/S3.png) | Đang khởi động: câu hỏi được giữ |
| [`ai/S4`](ai/S4.png) | Đang tìm nguồn |
| [`ai/S5`](ai/S5.png) | Câu trích hiện ngay khi tìm thấy, câu dẫn đến sau |
| [`ai/S6`](ai/S6.png) | Lời dẫn không khớp nguồn sau một lần thử lại |
| [`ai/S7`](ai/S7.png) | Thiếu VRAM: vẫn chạy, báo sẽ chậm hơn |
| [`ai/S8`](ai/S8.png) | AI dừng nhiều lần liên tiếp |
| [`ai/S9`](ai/S9.png) | Trang chưa nhận dạng xong: nút mờ kèm lý do |
| [`ai/S10`](ai/S10.png) | Người dùng tắt AI: nút AI biến mất |

## Tiến độ, việc nền, cài đặt

| Hình | Nội dung |
|---|---|
| [`system/Progress`](system/Progress.png) | Tiến độ của project, sáng |
| [`system/ProgressDark`](system/ProgressDark.png) | Tiến độ của project, tối |
| [`system/ProgressBeside`](system/ProgressBeside.png) | Bấm một đoạn còn vướng: PDF mở ở pane kia, đúng đoạn |
| [`system/ProgressSaid`](system/ProgressSaid.png) | Danh sách đoạn đã diễn đạt |
| [`system/ProgressEmpty`](system/ProgressEmpty.png) | Project chưa đọc trang nào |
| [`system/ProgressPick`](system/ProgressPick.png) | Chọn phần đã đọc từ trước |
| [`system/MarkPage`](system/MarkPage.png) | Sửa trạng thái ngay khi đang đọc |
| [`system/MarkChapter`](system/MarkChapter.png) | Đánh dấu tay cho một chương |
| [`system/MarkSkipped`](system/MarkSkipped.png) | Sau khi bỏ qua Phụ lục và xác nhận xong một PDF |
| [`system/MarkRange`](system/MarkRange.png) | PDF không có mục lục: đánh dấu theo khoảng trang |
| [`system/Jobs`](system/Jobs.png) | Việc nền, mở từ góc dưới sidebar, sáng |
| [`system/JobsDark`](system/JobsDark.png) | Việc nền, tối |
| [`system/JobIdle`](system/JobIdle.png) | Không có việc nào |
| [`system/JobAi`](system/JobAi.png) | AI đang trả lời: OCR tự nhường, tự chạy lại |
| [`system/JobPaused`](system/JobPaused.png) | Người dùng tạm dừng |
| [`system/JobErrors`](system/JobErrors.png) | Xong nhưng còn trang lỗi |
| [`system/JobErrorPages`](system/JobErrorPages.png) | Danh sách trang lỗi, bấm để mở trang |
| [`system/JobIndex`](system/JobIndex.png) | Dựng lại chỉ mục tìm kiếm |
| [`system/JobDisk`](system/JobDisk.png) | Hết dung lượng đĩa |
| [`system/JobOffline`](system/JobOffline.png) | Mất mạng khi tải model |
| [`system/SetAi`](system/SetAi.png) | Cài đặt AI, đã có model, sáng |
| [`system/SetAiDark`](system/SetAiDark.png) | Cài đặt AI, tối |
| [`system/SetLook`](system/SetLook.png) | Cài đặt giao diện |
| [`system/SetData`](system/SetData.png) | Cài đặt dữ liệu |
| [`system/SetAiNone`](system/SetAiNone.png) | Lần đầu, chưa có model |
| [`system/SetAiOff`](system/SetAiOff.png) | Đã tắt AI |
| [`system/SetDataSync`](system/SetDataSync.png) | Chọn nhầm thư mục đồng bộ |
| [`system/ModelLoading`](system/ModelLoading.png) | Đang tải |
| [`system/ModelPaused`](system/ModelPaused.png) | Tạm dừng tải |
| [`system/ModelOffline`](system/ModelOffline.png) | Mất mạng |
| [`system/ModelVerify`](system/ModelVerify.png) | Kiểm tra file |
| [`system/ModelBad`](system/ModelBad.png) | File tải về bị lỗi |
| [`system/ModelNoSpace`](system/ModelNoSpace.png) | Không đủ chỗ trên đĩa |
| [`system/ModelStart`](system/ModelStart.png) | Đang khởi động |
| [`system/ModelLowVram`](system/ModelLowVram.png) | Thiếu VRAM |
| [`system/ModelCrash`](system/ModelCrash.png) | AI hỏng liên tục |
| [`system/ModelWrong`](system/ModelWrong.png) | File có sẵn không dùng được |
