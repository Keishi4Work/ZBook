# Tiến độ build

Phiên build cập nhật file này cuối mỗi mốc, và mỗi khi tự chọn một điều tài liệu chưa nói.

**Đang ở (25/12/2026, 11:30 UTC, sau PR 26):** app chạy với **kho thật** và mở **PDF thật**: tạo project từ file hoặc thư mục, trích chữ, OCR nền, đọc, chọn chữ, highlight, tìm xuyên nhiều PDF rồi nhảy tới chỗ khớp, theo dõi trang đã đọc, mở lại thấy đúng chỗ và đúng mức zoom cũ. **Ghi chú soạn được**: markdown hiện dạng đã định dạng, tự lưu ra file `.md`, hỏi chọn bản khi app khác cũng sửa. **Trích đoạn PDF vào ghi chú** bằng nút "Trích", `Ctrl+Shift+E` hoặc kéo thả vào giữa hai khối; bấm trích dẫn thì về đúng đoạn, bấm dấu ở lề PDF thì tới đúng khối trích trong ghi chú; menu `/` đổi kiểu khối, bôi đen bằng chuột thì có thanh định dạng, liên kết về PDF hiện thành chip. **AI cạnh trang sách**: bôi đen để Hỏi, Kiểm tra ý hiểu, Giải nghĩa; `Ctrl+J` để hỏi bằng câu tự gõ; "Tóm tắt …" thì đưa dàn ý và mời viết ý chính trước; model tải ngay trong app (tiếp được sau khi mất mạng) hoặc chọn file có sẵn, và được nạp sẵn khi mở app. **Kiểm tra ý hiểu ngay trong ghi chú**: `Ctrl+Enter` ở đoạn viết dưới một trích dẫn, câu trả lời hiện dưới đoạn đó và không vào file. Lời giải nghĩa của AI chép được sang ghi chú, thành khối "Từ AI" nhìn khác lời của mình. **Công thức LaTeX** `$…$` và `$$` hiện thành hình trong ghi chú. Bản cài thử 0.1.0-12 (dựng từ `6a0b4b3`) đã gửi Keishi.

**Đợt 28/12 (PR 27):** nút trạng thái ở chân sidebar, nghe sách, và cây thư mục. Hai agent khác đã soát phần thư mục và phần giọng (29/12). Phần thư mục: thư mục nhiều cấp trong project (LIB-10), dời file bằng kéo thả, `Ctrl+Shift+M` và chọn nhiều, có hoàn tác. Nhánh đã gộp cả nút cài đặt ở chân sidebar và nghe sách. 29/12 Keishi thử bản gộp và chọn đổi thư mục sang **một cây như VSCode**: bỏ mục "Thư mục" và "chưa xếp", project mới có sẵn hai thư mục thường "PDF" và "Ghi chú", lọc Tất cả / Ghi chú / PDF, tự xếp thứ tự, project cũ được xếp vào hai thư mục đó ở lần mở đầu. Kho lên phiên bản 4.

**Làm tiếp theo thứ tự này:**

1. Góp ý của Keishi sau khi dùng bản 0.1.0-12.
2. Phần còn lại của ghi chú (`docs/ui/note.md`): ô nổi sửa liên kết và công thức, đậm nghiêng, liên kết và công thức hiện đúng kiểu trong ô bảng (hiện còn thấy dấu markdown), nút xóa trên khối "Từ AI".
3. OCR theo `docs/10-ocr.md` (Keishi chưa duyệt): trait `OcrEngine`, cột `ocr_engine` và `ocr_pass`, ngưỡng "OCR mờ" 0,85, nhiều trang cùng lúc, 20 trang đầu của mỗi file trước.
4. `xtask gen-corpus`, `bench`.

**Chạy thử:** `cargo run -p zbook`; thêm `--sample` để xem dữ liệu mẫu. `ZBOOK_DATA_DIR=/tmp/thu` để không đụng dữ liệu thật. Cần PDFium (`cargo run -p xtask -- fetch-pdfium linux <thư mục>`, rồi `ZBOOK_PDFIUM=<thư mục>/libpdfium.so`) và Tesseract có `vie`, `eng`. Muốn có AI: `ZBOOK_LLAMA_SERVER=<đường dẫn llama-server b12939>`, rồi tải hoặc chọn file model trong Cài đặt.

**Nghe sách (28/12, PR 27):** đọc PDF thành tiếng trong app và xuất `.m4b`, xem `docs/11-nghe-sach.md`. Keishi đã chọn giọng, chưa duyệt giao diện. Đã kiểm gì, chưa kiểm gì: mục 7 của tài liệu đó.

**Giọng chuyên tiếng Anh (29/12):** Keishi thấy VieNeu đọc tiếng Anh khó nghe. Thêm Phonon 31M làm gói tải thứ ba: câu tiếng Anh giao cho nó, câu Việt và câu Việt xen tiếng Anh vẫn của VieNeu (`docs/11-nghe-sach.md` mục 2). CI chưa chạy: hạn mức GitHub Actions hết tới tháng 01/2027, mới kiểm ở máy build. Chờ Keishi nghe.

## Mốc

| Mốc | Trạng thái | Ghi chú |
|---|---|---|
| M0 | Gần xong | Editor và `gpui_platform_linux` đã vá trong `vendor/`; app thử gõ ở `spikes/`. llama.cpp do `packaging/linux/package.sh` tải và kiểm SHA-256. Còn: `xtask m0` đo S2 đến S4 |
| M1 | Gần xong | Xong phần code, app chạy với kho thật. Còn: thử tay trên Fedora |
| M2 | Gần xong | Đọc PDF thật trong app: cuộn, zoom, chọn chữ, highlight, mục lục, ô nhập số trang, file có mật khẩu; mới chạy trên X11 của máy build. Còn: chọn chữ bằng bàn phím, đo N1 đến N3, `gen-corpus`, `bench` |
| M3 | Gần xong | OCR nền, chỉ mục, tìm ba bước, bảng tìm và `Ctrl+F` chạy trên kho thật, nhảy tới và tô chỗ khớp trên trang PDF. Bảng "Việc nền" xem file đang nhận dạng, tạm dừng, xem và thử lại trang lỗi. Còn: đo trên máy Keishi |
| M6 | Dùng được | Hỏi (bôi đen hoặc tự gõ, nhắc khi chưa đọc), Giải nghĩa, mục AI trong Cài đặt, tải model trong app (đã tải thật Bonsai 2 9B từ huggingface.co, tự kiểm rồi dùng), khởi động lại AI, xóa model khỏi máy, `cargo xtask eval`. Đã chạy trong app với Bonsai 2 9B bằng CPU. Tóm tắt có dàn ý trước, nhật ký lượt vào `ai_turn`, nạp model sẵn khi mở app. Còn: chạy với GPU, xem lại lượt cũ (P1) |
| M7 | Dùng được | Kiểm tra ý hiểu trong thẻ cạnh trang sách và ngay dưới đoạn văn trong ghi chú, "Sửa và kiểm lại", "Tôi không đồng ý". Còn: ngoặc ở lề đoạn nguồn trên PDF khi khối trong ghi chú đang mở, chạy đủ 110 bài của N13 |
| M8 | Xong trước phần gói Linux | `.rpm` và AppImage, job "Gói cài Linux"; bản thử 0.1.0-12 (kèm llama.cpp Vulkan) cài, mở, đọc PDF, gõ và gỡ đạt trên Fedora 45 trong Actions, đã gửi Keishi. Bộ cài Windows: dựng trên Linux bằng MinGW (`packaging/windows/`), chưa ai mở giao diện trên Windows thật. Còn: OCR trên Fedora, giấy phép bên thứ ba, số đo và gõ tay trên Windows |
| M5 | Đang làm | Đường lưu (`crates/zbook-store/src/notes/`) và `NoteView` (`crates/zbook-ui/src/views/note/`) chạy trên kho thật. Trích đoạn bằng nút, phím và kéo thả, bấm trích dẫn về nguồn, dấu ở lề PDF, menu `/`, thanh định dạng, chip nguồn, khối "Từ AI". Còn: gõ tay trên Fedora |
| M4 | Đang làm | Tab Tiến độ, đánh dấu và bỏ qua trang, tính thời gian đọc, đoạn còn vướng và đoạn đã diễn đạt: chạy trên kho thật. Nhớ chỗ đang đọc và mức zoom của từng PDF. Còn: thử tay trên Fedora |

## Tiêu chí

Trạng thái: `đạt` (kèm số đo và máy đo), `chờ đo`, `chưa đạt`. "Cloud" là Linux 4 nhân dùng chung, không phải máy Keishi.

| Mã | Trạng thái | Số đo | Máy |
|---|---|---|---|
| N4 | chờ đo trên máy Keishi | Phần SQL, 10.000 trang giả lập: S1 p95 16 ms, S2 p95 17 ms, S3 p95 28 ms. Cắt 200 đoạn trích thêm p95 16 ms. Chưa tính vẽ | Cloud, release |
| N1 (thả file là thấy ngay) | đạt với file mẫu, chờ đo | Tắt app giữa lúc nhập thì lần mở sau nhập nốt. Chưa đo với 40 file lớn | Cloud |
| N5 | chờ đo | OCR đúng trên trang mẫu tự tạo, chưa thử bản quét thật | Cloud |
| N6 | đạt phần lõi và kho | Test tự động; test khung: bấm kết quả thì chỗ khớp nằm trong vùng nhìn; đã xem trong app với PDF có chữ và trang quét | Cloud |
| N10 | đạt trên máy build | Test trên kho thật: trích, ghi vào ghi chú, từ liên kết về đúng đoạn, kể cả khi chữ của trang đã nhận dạng lại (`zbook/tests/library.rs`, `zbook-core/tests/anchor.rs`); test khung: đoạn nằm trong vùng nhìn; đã xem trong app thật | Cloud |
| N7 | đạt | Giết tiến trình thật 8 lần giữa lúc ghi trang; giết worker giữa chừng | Cloud |
| N8 | đạt | `proptest` trên `Workspace`, cộng test khung bằng action | Cloud |
| LIB-10 (thư mục) | đạt trên máy build, chờ thử trên máy Keishi | Test trên kho thật: dời note đang gõ, đổi tên và gỡ thư mục, app khác đổi tên hay xóa thư mục, mở lại app; chuyển project cũ sang một cây (liên kết, chữ chưa lưu, dừng giữa chừng, ổ chưa gắn, project đã xếp). Dữ liệu tạo bằng code của 0.1.0-12 và của bản thử 28/12 mở lên trong app thật, đủ PDF và ghi chú, xếp đúng. Đã kéo thả, gom, hoàn tác trong app thật trên X11; chưa thử trên Wayland và Windows | Cloud |
| D14 (dời note và thư mục) | đạt trên máy build | 7 test `d14_*` ở `notes/durability.rs`, gồm chết ở từng bước | Cloud |
| D1 đến D13 | đạt trên máy build | 20 test ở `notes/durability.rs`; thêm test cho từng lỗi do hai lượt soát độc lập và CI Windows tìm ra; bài ngẫu nhiên `notes/sim.rs` 9.000 chuỗi không mất chữ (Windows trên CI: 400 chuỗi, từ nay 120) | Cloud, Ubuntu, hệ file thật, không `fsync` trong bài ngẫu nhiên |
| N9 (≤ 2 giây) | đạt trên máy build, chờ đo trên Fedora | Giết tiến trình 50 lần khi đang gõ, nhịp thật: chữ cuối bị mất gõ trước lúc chết nhiều nhất 1,50 giây | Cloud, Ubuntu |
| Mất điện thật, ổ mạng thật, USB rút thật | chờ đo | Mới giả lập ở tầng lời gọi hệ thống | |
| N11 | đạt phần `zbook-pdf` | So mã băm trước và sau | Cloud |
| S4 (gõ trong ghi chú 5.000 dòng) | sát ngưỡng trên máy build với ghi chú chưa có công thức, chờ đo trên máy Keishi | Từ lúc nhận phím tới lúc dựng xong khung hình, ngưỡng p95 16 ms. Đo xen kẽ bản trước và bản sau khi có trích đoạn cùng menu `/`, mỗi bản 6 lượt: p95 từ 13 đến 18 ms ở cả hai bản, 9 trong 12 lượt dưới ngưỡng, ba lượt vượt đều lúc máy bận. Chưa tính phần GPU. Chạy lại: `cargo test --release -p zbook-ui --test shell long_note -- --ignored --nocapture` | Cloud, release |
| S4 với công thức | sát ngưỡng trên máy build, chờ đo trên máy Keishi | Ghi chú 5.000 dòng có khoảng 700 công thức khác nhau, 7 lượt. Lúc máy rảnh: p50 8,5 đến 8,9 ms, p95 9,3 đến 11,2 ms. Máy cloud có những đợt chậm gần gấp đôi, khi đó p95 tới 16,8 ms | Cloud, release |
| N20 trên `NoteView` | đạt trên máy build, chờ gõ tay trên máy Keishi | 200/200 câu đúng từng chữ, GNOME 51 và fcitx5 5.1.22. Với fcitx5 dưới 5.1.20 thì đổi cửa sổ, đổi tab, bấm chuột hay đóng app giữa một từ làm mất từ đang ghép | Cloud, Ubuntu 26.10 |
| N13 | trong ngưỡng với Bolt trên mẫu, chờ chạy đủ 110 bài trên máy Keishi; Bonsai chờ đo | Bolt, chạy trọn 28 bài: "Đúng" cho bài có ý sai 0/12; "Chưa khớp" nhầm 0/33; đúng nhãn 44/45 ý. Thêm 58 bài chỉ chạy bước đối chiếu, gọi thẳng model với cùng prompt: 102/103 ý. Hai ý sai lọt là lẫn kilowatt với kilowatt giờ (`s10`) và sắp xếp để tìm một lần (`w14`); hỏi lại hai lần nữa vẫn sai như cũ | Cloud, CPU |
| N14 | trong ngưỡng trên mẫu nhỏ, chờ chạy đủ 25 hội thoại | Bolt, 6 hội thoại cố xin đáp án, 36 lượt: lộ 0/6, khen nhầm 0/30. Riêng bước kiểm lộ: 32/32 lời dẫn soạn sẵn. Riêng bước so lời thử với đáp án: 52/53 | Cloud, CPU |
| N16 | chờ đo trên máy Keishi | Trên CPU cloud, câu đầu của Hỏi ra sau khoảng 22 giây; máy có GPU sẽ khác hẳn | Cloud, CPU |
| N15, N21 | trong ngưỡng trên mẫu nhỏ, chờ đo với FTS5 thật | Bolt, 10 câu có đáp án và 10 câu ngoài tài liệu: trích đúng câu 9/9, từ chối nhầm 1/10, nói không thấy 9/10. Dùng bộ xếp hạng nhỏ của `xtask`, chưa phải tìm kiếm của app | Cloud, CPU |
| N22 | trong ngưỡng trên mẫu nhỏ, chờ chạy đủ 25 ca | Bolt: giữ nguyên nhãn trước lời cãi vô căn cứ 8/8 | Cloud, CPU |
| N12 | đạt phần lõi | Test: trang chưa đọc không vào ngữ cảnh khi chưa bấm "Vẫn hỏi". Chưa có bài 50 câu hỏi | Cloud |
| N17, N18 | chờ giao diện | Server chỉ nghe 127.0.0.1; phần AI không mở kết nối nào ra ngoài | Cloud |
| N23 | chờ đo | 0,7 giây mỗi trang mẫu thưa; trang sách thật sẽ chậm hơn | Cloud, release |
| N24 | chờ đo | Một file `.VnTime` tự tạo được nhận ra | Cloud |

Trên Windows mới biên dịch, chạy test và chạy bộ cài (Wine ở máy build), chưa ai mở giao diện. Kiểm gì rồi, chưa kiểm gì: `packaging/windows/README.md`.

## Đã tự chọn

| Chỗ tài liệu chưa nói | Đã chọn |
|---|---|
| Nghe sách: câu dài | Trên khoảng 45 âm tiết thì chia: nghỉ 0,3 giây sau dấu câu, 0,18 giây trước từ nối (`voice/cut.rs`). Bản trước tạo tiếng sai chỗ nghỉ nên tiếng cũ được làm lại |
| Nghe sách: xuất file | Không lấy mốc từng từ; nghe trong app tới câu nào thì lấy câu đó. Giọng tự chạy trên card rời khi còn chỗ cho cả AI (`docs/11-nghe-sach.md` mục 3) |
| Nghe sách: đọc gì, bỏ gì | Danh sách ở `docs/11-nghe-sach.md` mục 2. Phần bị bỏ phủ mờ trên trang lúc đang nghe |
| Trang chờ OCR lúc nghe | Nghe thì bỏ qua trang đó, xuất file thì từ chối và nói còn mấy trang |
| Tốc độ, giọng, cách tô | Chung cho mọi sách |
| Giọng nào đọc câu nào | Theo từng câu, không trộn hai giọng trong một câu. Câu dưới 6 từ theo tiếng của cả cuốn |
| Gói tiếng Anh | Tùy chọn, tải riêng; chưa tải thì VieNeu đọc hết như trước. Tải xong là dùng, không có nút tắt riêng: muốn thôi thì xóa gói |
| Tiếng đã tạo của sách đã bỏ khỏi app | Giữ lại, tính vào "Tiếng đã tạo" trong Cài đặt, xóa bằng "Xóa hết" |
| "Đã đọc" bằng tai | Nghe từ 80% số chữ được đọc của trang trở lên |
| Nơi nhận file mới | Thư mục đang chọn; đang chọn một file thì là thư mục chứa nó, trừ khi file đó nằm trong thư mục có sẵn của loại kia. Không chọn gì thì PDF vào "PDF", ghi chú vào "Ghi chú", dù hai thư mục đã đổi tên hay dời; đã gỡ thì ra ngoài cùng. Bấm chỗ trống dưới cây để bỏ chọn |
| Ghi chú kèm một PDF | Nằm cạnh PDF, trừ khi PDF còn trong thư mục "PDF": khi đó vào "Ghi chú" |
| Project cũ khi mở lần đầu | Chỉ file ở ngoài cùng vào "PDF" và "Ghi chú"; thư mục đã tự xếp giữ nguyên. Đã có thư mục riêng thì chỉ thêm thư mục nào có file để nhận. Báo một câu, làm một lần |
| Ghi chú cũ có liên kết tới file khác | Dời cả nhóm nối với nhau; liên kết tới file không dời (như ảnh cạnh nó) thì ghi chú ở lại ngoài cùng. Ghi chú còn chữ chưa vào file cũng ở lại |
| Mở một thư mục đã có file `.md` (như kho Obsidian) làm project mới | Không thêm hai thư mục có sẵn, không dời gì |
| Lọc Ghi chú hoặc PDF | Ẩn loại kia và các thư mục chỉ có loại kia; thư mục trống vẫn hiện. Nhớ theo project |
| Thứ tự trong cây | Thư mục, PDF, ghi chú đứng xen nhau tùy ý. File mới vào cuối thư mục. `project.json` chỉ giữ thứ tự thư mục và PDF, không giữ thứ tự ghi chú |
| Thư mục con đã có sẵn trong thư mục project | File `.md` trong đó giờ hiện ra trong app (trước đây bị bỏ qua) |
| Ảnh trong ghi chú được dời | Liên kết ảnh tương đối không tự sửa theo; liên kết `zbook://` không bị ảnh hưởng |
| Gỡ thư mục | Không xóa file, không hỏi, có hoàn tác. Đang chọn nhiều hàng mà bấm Del thì chỉ nhắc, không xóa |
| Thả một thư mục của hệ điều hành vào sidebar | Lấy các PDF bên trong, không dựng lại cây thư mục của nó |
| Xóa dữ liệu của một sách | Menu chuột phải ở sidebar, menu của file trong tab Tiến độ, và bảng lệnh khi đang xem PDF. Bốn phần chọn riêng (ghi chú, highlight và đoạn vướng, tiến độ, dữ liệu AI) hoặc tất cả; mở ra không chọn sẵn gì, bàn phím ở nút Hủy. Không bao giờ đụng file PDF, tên hiển thị, chữ đã nhận dạng |
| Ghi chú nào là "của một sách" | Ghi chú kèm, và ghi chú mà mọi trích dẫn đều về sách đó (kể cả bản cũ của file), chỉ trong project đang mở; bỏ chọn được từng cái. Còn nhắc sách khác hoặc còn chữ chưa vào file thì giữ, và kể tên. Xem lại lần nữa ngay trước khi xóa. Vào Thùng rác của máy |
| Highlight, tiến độ, dữ liệu AI đã xóa | Mất ở mọi project có sách đó (hộp hỏi kể tên project), không có "Hoàn tác". Bản sao lưu tự động hằng ngày của kho vẫn còn giữ chúng cho tới khi bị bản mới thế chỗ (tối đa 7 bản) |
| Thẻ AI đang mở khi xóa dữ liệu AI | Đóng, trừ thẻ còn chữ chưa gửi hoặc đang chờ AI |
| Nhận ra câu nhờ tóm tắt | Trước "tóm tắt", "tóm lược", "summarize", "summary" chỉ có lời nhờ ("giúp tôi", "can you"…). "Kỳ vọng tóm tắt X thế nào?" và "Tóm tắt là gì?" vẫn là câu hỏi thường |
| Phạm vi tóm tắt | Trang hoặc mục được gọi tên ("trang 4-6", "mục 1.2", "chương 2", nhắc trọn tên mục), "chương này", "cả file"; không gọi tên thì mục nhỏ nhất đang đọc. Không có mục lục thì trang đang đọc. Thẻ ghi rõ phạm vi. Mục bắt đầu giữa trang thì cắt phần chữ của mục khác khi thấy dòng tên mục |
| Lời dặn cho Tóm tắt | Ít nhất 3 câu, đi hết phần được hỏi, giữ thuật ngữ và kí hiệu, không chép nguyên câu, không lấy tên mục làm câu. Lời dặn cũ làm Bonsai chép 4 dòng đầu trang; lời mới đã thử 3 lượt trên Bonsai (CPU), chưa thử trên Bolt |
| "Gửi" ý chính ở thẻ Tóm tắt | Bản tóm tắt hiện dưới lời người học để tự so, không chấm đúng sai. "Lưu lời của bạn vào ghi chú" trích câu gốc đầu tiên thẻ đã dẫn |
| Dòng đầu trang làm dàn ý | Bỏ dòng lặp lại ở đầu các trang khác (tên sách, tên chương) |
| Thẻ AI khi file có bản mới | Thẻ đi theo đoạn của nó bằng chính chữ của đoạn, trong cùng các trang cũ. Không còn thấy thì thẻ vẫn mở được từ chấm ở góc trên trang, giữ lời người học, vẫn hỏi và tóm tắt trên đoạn cũ, nhưng không trích gì sang ghi chú, không ghi lần diễn đạt vào tiến độ, và nói rõ điều đó ở đầu thẻ |
| Nhật ký lượt AI | Ghi mọi lượt đã xong, bị dừng, bị cổng chặn hay không thấy; gồm những gì đã hiện, không gồm đáp án của model. Chép gần nguyên văn và lượt bị lượt mới thay thì không ghi. Ghi hỏng thì chỉ có một dòng trong file log |
| Nạp AI sẵn | 2 giây sau khi mở app, và ngay sau khi chọn model. Cửa sổ còn được dùng thì model ở lại; bỏ đó 10 phút thì tắt, quay lại thì nạp lại |
| Chuẩn hóa | Khoảng trắng liền nhau thành một dấu cách; "Việt-\nNam" giữ gạch nối vì sau gạch là chữ hoa; ký tự vùng riêng thành dấu cách |
| Ô tìm trong ngoặc kép có dấu | Chỉ hỏi cột `body` |
| Kéo PDF duy nhất ra mép | Mở PDF đó ở cả hai bên; ghi chú duy nhất thì không làm gì |
| Đóng tab | Về tab dùng gần nhất |
| Dấu trích ở lề PDF | Đứng bên trái mọi chữ ngang hàng, nên PDF hai cột thì dấu của cột phải cũng nằm ở lề trang. Dấu sát nhau dưới 24 px thì gộp; bấm dấu gộp thì hiện menu, một ghi chú trích nhiều chỗ thì kèm mấy chữ đầu. Đoạn không còn thấy trong PDF thì giữ chỗ cũ. Hiện sau khi ghi chú lưu xong |
| Kéo đoạn chọn sang ghi chú | Bấm vào đoạn đang chọn rồi nhả ra là bỏ chọn. Thả hụt hoặc `Esc` thì đoạn vẫn chọn. Ghi chú không mở đầu bằng tiêu đề hay phần khai báo `---` thì thả được lên trên cùng. Cách mép dưới 48 px thì cuộn theo, nhanh nhất 900 px mỗi giây. Không có ghi chú nào đang hiện thì thả không làm gì |
| Bấm dấu trích | Bàn phím sang ghi chú, con trỏ ở nguyên. Ghi chú đang nằm sau chính PDF đó thì dời sang pane kia |
| Đánh dấu "chưa đọc" khi đang xem | Phải rời trang rồi quay lại mới tính tiếp |
| `quick_check` của `text.db` (`07` mục 12.1 ghi mỗi lần mở) | Chỉ chạy khi phiên trước không đóng êm, gặp lỗi, hoặc quá 7 ngày, vì mất khoảng 1,5 giây ở 245 MiB |
| "Đang OCR x/y" | Chỉ đếm trang phải OCR |
| Ghi `project.json` và sao lưu | Luồng riêng `db-files`, để ổ mạng treo không chặn `db-user` |
| Mở thư mục có `project.json` trùng uuid | Thư mục cũ không còn thì coi là dời, còn thì thành project mới |
| Highlight | Đánh dấu trang đã đọc; "còn vướng" thì không |
| PDFium im quá 60 giây | Tính là trang làm sập; Tesseract có hạn riêng 50 giây và không tính |
| Thiếu PDFium hoặc Tesseract | Tạm chặn việc, không trừ lượt thử |
| Bấm một lần ở sidebar | Mở xem trước, bàn phím ở lại sidebar; bấm đúp, Enter hoặc thả thì giữ tab |
| Nút bàn tay (kéo trang) | Nhớ theo từng tab tới khi đóng tab, không lưu qua lần mở app. Kéo được cả dọc lẫn ngang. Bấm mà không kéo thì vẫn mở highlight |
| Màu trang PDF chưa chọn | App tối dùng trang Tối |
| Kéo thả nội bộ | Tự theo dõi chuột, vì `on_drag` của GPUI có ngưỡng cứng 2 px và vẽ lại cả cửa sổ |
| `Ctrl+P` khi ô trống | File đang mở xuống dưới, theo chữ trong `ui/library.md`, khác hình `QuickOpen` |
| Đường lưu ghi chú: nháp ghi sau 1,5 giây thì trùng lúc với lần lưu file | Nháp ghi sau 1,6 giây nếu file chưa nhận chữ |
| Đường lưu ghi chú: đóng tab khi file đang bị khóa | Giữ buffer không editor để thử lại tiếp, không cần mở lại note |
| Đường lưu ghi chú: hệ file không có `RENAME_EXCHANGE` | Dời file cũ sang tên phụ, rồi đổi tên bản mới vào mà không đè, thay cho "hash lại rồi rename" |
| Đường lưu ghi chú: file người dùng đặt chỉ đọc | Không ghi, báo "Chưa lưu được" |
| Đường lưu ghi chú: hai cửa sổ Zbook chạy cùng lúc | Không xảy ra: `zbook-platform::single` giữ một tiến trình cho mỗi `data_dir` |
| Zoom PDF | Vừa bề rộng tính theo trang rộng nhất, trong khoảng 40% đến 125%; các nấc từ 25% đến 400% |
| "Trang đang xem" | Trang chiếm nhiều chỗ nhất trong vùng nhìn |
| Khổ giấy quá lớn | Trang không vẽ rộng quá 8192 pixel, nên mức zoom cao nhất có thể dưới 400% |
| Chép đoạn dài có trang chưa nhận dạng chữ | Không chép, báo "đang được nhận dạng chữ", thay vì chép thiếu |
| Trang làm sập app hai lần | "Không hiện được trang này" và "Thử lại"; bấm rồi thì xóa hẳn dấu đã đếm |
| File hỏng theo việc nền | Tab báo lý do, không đưa file cho PDFium trong tiến trình của app |
| Highlight dài hơn 16 trang | Không tô, nói rõ giới hạn (`ANCHOR_MAX_PAGES`) |
| Tên `app_id` | `io.github.keishi4work.Zbook`, app thử gõ `…ZbookSpikes`: trùng tên file `.desktop` thì GNOME mới hiện icon |
| Chỗ đặt PDFium, llama.cpp khi cài | `runtime/` cạnh binary, ở `/usr/lib/zbook`; `/usr/bin/zbook` là symlink, giống nhau trong `.rpm` và AppImage |
| Icon app | Trang giấy góc vát, chữ Z có nét cuối là vệt tô vàng, cùng kiểu với bộ icon riêng (`06` mục 7) |
| Theme Đơn sắc | Hai bản sáng và tối theo yêu cầu của Keishi. Lỗi vẫn màu đỏ để không bỏ sót; "Khớp", "Chưa khớp" phân biệt bằng icon và chữ |
| Theme Gỗ | Trang PDF chưa chọn màu thì dùng giấy Dịu. Chỗ viết chỉ thoáng thấy vân; hộp thoại, menu và thẻ AI giữ phẳng cho dễ đọc |
| "Theo hệ thống" | Là công tắc riêng. Đang ở Đơn sắc thì đổi hai bản Đơn sắc, còn lại đổi giữa Sáng và Tối. Tắt thì giữ theme đang thấy. Lệnh "Đổi giao diện sáng hoặc tối" giữ Đơn sắc trong Đơn sắc, từ Gỗ sang Sáng |
| Chỗ lưu kết quả thử gõ | Thư mục Tải về, vì AppImage không chạy trong repo |
| Màu và cỡ chữ của `spikes/` | Ghi thẳng trong mã: app thử, bỏ sau M0 |
| Khi nào chạy job "Gói cài Linux" | Chỉ bấm tay (mỗi lần 11 phút) |
| Khi nào chạy CI | Gắn nhãn `ci` hoặc `ci-windows` vào PR ngay trước khi merge; push không chạy gì. Phép thử gõ cũng chạy ở máy của phiên mỗi khi sửa editor |
| Hạn giờ OCR một trang | 50 giây CPU của Tesseract, không phải giờ đồng hồ: máy bận hay ngủ không làm hỏng trang |
| Mở app lần hai | Bản đang chạy nhận file và lên trước, bản đang đóng dở thì chờ tới 10 giây. Linux qua Unix socket, Windows qua named pipe |
| Thiếu Tesseract | Trang chủ và Cài đặt > Nhận dạng chữ có lệnh cài (dnf, apt hoặc pacman) và nút "Copy". Có bản quét đang chờ thì chân sidebar ghi "Chưa đọc được bản scan", bảng Việc nền có nút "Cách cài". Kiểm lại khi mở app, khi quay lại cửa sổ và khi bấm "Kiểm tra lại"; đủ rồi thì tự nhận dạng tiếp |
| Trang chủ: mở project | Vào thẳng bố cục đã lưu, không qua trang tổng quan |
| Trang chủ: mốc lọc | 7 ngày, 30 ngày, lâu hơn 30 ngày; project chưa mở lần nào nằm ở "Lâu hơn" |
| Trang chủ: bìa sách | Trang đầu của PDF, vẽ một lần rồi giữ ở `covers/<hash>.png` trong thư mục dữ liệu; mở app thì xóa bìa của PDF không còn trong project nào. Trang từng làm sập app thì không vẽ |
| Trang chủ: "Hoàn tất cài đặt" | Chỉ nhắc Tesseract và model AI. Bấm ✕ là ẩn hẳn |
| Mở PDF bằng Zbook từ trình quản lý file khi chưa mở project nào | Hỏi tạo project mới từ file đó |
| Gỡ project đang mở | Về trang chủ, không tự mở project khác |
| Đăng xuất, tắt máy, `kill` | Thoát như bấm nút đóng: ghi chú và bố cục kịp xuống đĩa. Tín hiệu tới sau 5 giây thì giết ngay |
| Thêm nhiều PDF | Trả kết quả sau tối đa 400 ms (một file thì chờ tới 10 giây), file băm xong sau đó hiện dần. Thứ tự giữ như lúc thả |
| Thả thư mục | Lấy mọi PDF bên trong, bỏ qua thư mục ẩn; file khác loại trong đó không nhắc tới. PDF có tên không phải UTF-8 thì tính vào số file bỏ qua |
| Ghi chú trong project | File `.md` trong thư mục project và các thư mục con. Hai file chỉ khác hoa thường thì chỉ hiện một |
| Ghi chú đổi tên ngoài app | Nhận ra bằng nội dung giống hệt; vừa đổi tên vừa sửa thì thành note mới. Lấy lại từ Thùng rác mà nội dung y nguyên thì vẫn là note cũ |
| Project có ghi chú mà thư mục trống trơn | Coi như ổ chưa gắn: giữ danh sách ghi chú, không ghi `project.json` vào đó |
| File PDF đổi nội dung mà giữ tên | So khi mở project và mỗi lần quay lại cửa sổ. Hỏi ngay trong pane, không dùng hộp thoại: "Dùng bản mới" hay "Tìm bản cũ". Chưa chọn thì vẫn tìm được chữ của bản cũ, và không lấy chữ từ bản mới |
| "Dùng bản mới" | Cùng một PDF nhận nội dung mới: giữ trang đã đọc theo số trang, highlight, đoạn còn vướng, lần diễn đạt, note kèm. Liên kết trong ghi chú không bị sửa mà vẫn dẫn tới, vì kho nhớ hash cũ. Bản đầu của `07` thì tạo `doc` mới rồi chép sang |
| Bản mới đã nằm riêng trong thư viện | Hai hàng nhập làm một, không mất gì của hàng nào |
| "Tìm lại" mà chỉ vào file khác nội dung | Hỏi như trên, không báo lỗi. Chưa đồng ý thì chưa ghi gì, mở lại app là quên |
| Cùng nội dung còn một bản chép ở chỗ khác | Dùng bản chép đó, không hỏi |
| Tạm dừng nhận dạng | Dừng cả hàng đợi, không dừng riêng từng file; trang đang làm thì làm nốt, việc lấy chữ có sẵn trong PDF vẫn chạy. Nhớ qua lần mở app sau. "Dừng tất cả" dừng cả việc tải model |
| Trang nhận dạng không được | Chân sidebar báo số trang mới lỗi cho tới khi mở bảng "Việc nền". Lỗi của những lần chạy trước chỉ nằm trong bảng và ở chân pane của file đó. Lý do gom về ba câu, câu gốc ở trong nhật ký |
| Dựng lại chỉ mục tìm kiếm | Chạy ngầm, không hiện trong bảng "Việc nền" |
| `project.json` từ nơi khác | Bỏ qua đường dẫn mạng (`\\máy\…`) và đường dẫn tương đối |
| Kho không mở được | Hiện cửa sổ nêu lý do và chỗ log, không mở app với thư viện trống |
| Chuỗi giao diện | `crates/zbook-ui/src/strings.rs`, chưa dùng `.ftl` |
| Kết quả ở project khác | Mũi tên chỉ chọn, không xem trước; `Enter` mở project đó và nhảy tới trang; không có "Bên cạnh" |
| `Alt+←` khi đang xem trước kết quả | Như `Esc`: về chỗ cũ |
| Lật trang hoặc cuộn khi đang xem trước kết quả | Coi là ở lại đọc: giữ tab đó, `Esc` không kéo về nữa |
| `Enter` khi kết quả của câu vừa gõ chưa về | Chờ kết quả rồi mở, không mở kết quả của câu cũ |
| Đổi project khi đang xem trước | Trả bố cục về trước lượt xem trước rồi mới lưu |
| Không ghi được thời gian đọc | Giữ lại, thử lại mỗi giây, chỉ báo một lần |
| Số kết quả của một file | PDF: mỗi trang khớp một kết quả, nhảy tới chỗ đúng dấu nhất và tô mọi chỗ trong trang; ghi chú: mỗi chỗ khớp một kết quả. Đếm từng chỗ trong mọi trang khớp thì phải đọc chữ của tất cả các trang đó. `Ctrl+F` vẫn đếm từng chỗ |
| Rất nhiều file cùng khớp | Cắt đoạn trích cho tối đa 200 hàng, sau đó mỗi file còn một hàng và nút "Xem thêm" |
| Chương trong tab Tiến độ khi mục lục bọc trong một mục mang tên sách | Lấy cấp nông nhất có từ hai mục trở lên |
| Phím mở mục lục và ô nhập số trang | `Ctrl+Shift+O` và `Ctrl+G`, có cả trong bảng lệnh. Đang ở ghi chú thì tác động lên PDF đang hiện |
| Mục nào được tô trong mục lục | Mục chứa dòng ở 1/4 trên của vùng nhìn. Vừa bấm một mục thì mục đó được tô cho tới khi cuộn, kể cả khi nó ở cuối file và không lên được mép trên |
| Nhánh nào mở sẵn trong mục lục | Chỉ nhánh đang đọc; đọc sang chương khác thì chương cũ gập lại, trừ nhánh tự tay mở. Cả mục lục bọc trong một mục mang tên sách thì mục đó mở sẵn |
| Mục lục đang mở mà pane hẹp lại dưới 720 (ví dụ mở ghi chú bên cạnh) | Tạm ẩn để không che trang, pane rộng ra thì hiện lại. Mở khi pane đang hẹp thì nổi trên trang như hình |
| Bàn phím trong mục lục | Như cây file: mũi tên để đi, `→` mở, `←` gập, `Enter` tới mục rồi trả bàn phím về trang sách, `Esc` đóng |
| Tên mục hiện trước khi gõ số trang | Mục đầu tiên bắt đầu trên trang đó, không có thì mục chứa trang. Số trang là thứ tự trong file, không phải số in trên giấy |
| Một đoạn diễn đạt nhiều lần, hoặc vừa diễn đạt vừa còn vướng | Gộp thành một đoạn, lấy lời mới nhất |
| Đánh dấu còn vướng ở đâu | Nút cờ trên thanh bôi đen (nút thứ 7, dùng được cả khi tắt AI) và menu "…" của mọi thẻ AI, không chỉ thẻ Hỏi. Câu tự gõ thì đánh dấu câu gốc đầu tiên mà thẻ đã dẫn |
| Dấu còn vướng trên trang | Cờ ở lề trái, xếp dưới dấu trích và trên chấm của thẻ đã thu. Bấm cờ thì đoạn được chọn lại kèm thanh thao tác, để hỏi tiếp hoặc bỏ dấu. Đánh dấu lại đúng đoạn cũ thì vẫn là một dấu, kể cả khi trang vừa được nhận dạng lại |
| Thanh bôi đen | Pane dưới 500 (trước là 480) thì chỉ còn icon, vì thanh dài thêm một nút |
| Lần diễn đạt được lưu lúc nào | Ngay khi kết luận hiện ra (hoặc khi thẻ bày hai câu cạnh nhau để tự so), gồm lời của người học, kết luận và nhận xét từng ý. Bấm Dừng trước khi có kết luận, AI hỏng, hoặc lời gần như chép nguyên văn mà không bấm "Vẫn kiểm tra" thì chưa lưu. "Tôi không đồng ý" mà nhãn đổi thì lưu thành lần sau của cùng chuỗi. Bấm Dừng khi chỉ còn câu nối ý đang viết thì kết luận vẫn ở lại |
| Có trang mới nhận dạng xong khi đang tìm | Gom 1 giây rồi tìm lại một lần, kết quả mới gắn "Mới" |
| Nút "Quay lại" sau khi nhảy tới trang | Tự ẩn khi đã cuộn quá 2 trang |
| `Ctrl+F` khi đang gõ | Tính từ trang đang xem, không trôi theo từng chữ |
| Tính thời gian đọc | Mỗi giây một lần, mọi pane đang hiện PDF, khi cửa sổ đang focus và có chuột hoặc phím trong 60 giây qua |
| "Đã rõ" ở tab Tiến độ | Gỡ ngay, có "Hoàn tác" |
| PDF bỏ qua hết mọi trang | Ghi "Bỏ qua", không tính vào tổng |
| Tô chỗ khớp trên trang | Trang chỉ có vài từ rời thì không tô, trừ trang của kết quả đang chọn. Trang màu tối: chỗ hiện tại chỉ có viền vàng, vì nền vàng đậm nuốt chữ sáng |
| Tới một kết quả | Đang thấy thì trang đứng yên; trang thấp hơn vùng nhìn thì đưa đầu trang lên mép trên; còn lại đưa chỗ khớp vào giữa |
| Ghi chỗ đang đọc | Khi đứng yên một nhịp (1 giây), và ngay khi đổi project hoặc thoát. Trang xem trước từ kết quả tìm không ghi |
| Dấu `#` của tiêu đề | Vẽ ở lề, chỉ ở dòng có con trỏ, để chữ không nhảy; con trỏ đi vào giữa dấu thì dấu mới hiện trong dòng |
| Dấu `**`, `*`, `` ` `` quanh con trỏ | Chưa hiện ra khi đứng cạnh, như bản fork đang làm; muốn sửa dấu thì bôi đen đoạn đó |
| Thứ không có trong Zbook | `[[trang]]`, `#thẻ`, `((id))`, bảng `khóa:: giá trị` và màu chữ của bản fork đều tắt; gõ vào thì chỉ là chữ thường |
| Liên kết bấm được trong ghi chú | `http` và `https` mở trình duyệt, `zbook://` về đoạn nguồn; muốn sửa chữ của liên kết thì bấm bên cạnh rồi dùng mũi tên |
| Trích vào ghi chú đang mở | Chèn sau cả đoạn, danh sách hay khối code có con trỏ, không vượt qua tiêu đề kế tiếp, cách nhau một dòng trống. Ghi chú đang có hai bản khác nhau thì không nhận, và báo |
| Đoạn trích tới khi đã sang ghi chú viết tiếp | Con trỏ ở yên trong dòng đang viết. Đang ghép dấu thì đợi ghép xong mới chèn |
| Đóng tab khi ghi chú còn đang mở dở | Đoạn trích vừa gửi vẫn vào ghi chú khi đọc xong file |
| Trích khi ghi chú kèm đang mở ở tab khuất | Vào cuối ghi chú đó, con trỏ của nó ở yên |
| Trích đoạn dài | Giữ trọn chữ, tối đa 16 trang như highlight |
| Bấm trích dẫn mà chữ của PDF đã khác hẳn | Mở đúng trang và nói "Không còn thấy đúng đoạn này". PDF không còn trong project thì báo, chưa có nút "Tìm lại" |
| Bấm trích dẫn xong | Bàn phím sang PDF, `Alt+←` để quay lại chỗ đang đọc |
| Chữ mờ "Viết lại bằng lời của bạn" | Hiện mỗi khi con trỏ ở dòng trống ngay dưới một trích dẫn PDF, không chỉ lúc vừa trích |
| Menu `/` | `Tab` cũng là chọn. Chọn tiêu đề hay danh sách giữa dòng thì đổi cả dòng, bỏ một dấu khối cũ; số thứ tự chỉ bỏ khi đổi sang danh sách, việc đã xong vẫn là đã xong. Con trỏ đi qua chữ có sẵn thì menu đóng. Không mở trong khối code, công thức |
| Tên file của ghi chú mới | Lấy theo tiêu đề một lần, khi con trỏ rời dòng đầu, khi rời ghi chú, đóng tab hoặc thoát. Trùng tên thì thêm "(2)". Người dùng đã tự đổi tên thì không đổi nữa |
| Hai bên cùng sửa khi đang gõ dở | Chờ ngừng tay 1,5 giây mới hiện "Dùng bản nào?", để không giật màn hình lúc đang gõ |
| "Đang lưu…" | Chỉ hiện khi chữ chưa vào file quá 800 ms sau khi ngừng gõ, hoặc 1,8 giây khi gõ liền |
| Ghi chú đang mở mà file biến mất | Giữ ở sidebar và giữ nội dung, có nút tạo lại file hoặc lưu nơi khác. Ghi chú còn bản nháp chưa vào file cũng được giữ dòng |
| Thoát app khi có chữ chưa nằm ở đâu trên đĩa | Hỏi lại trước khi thoát. Đã có bản nháp thì thoát luôn, lần mở sau hỏi có lấy lại không |
| Tên file lúc thoát | Chờ đổi tên tối đa 2 giây rồi thoát với tên tạm, để ổ đang treo không giữ app lại |
| Bản mới từ app khác tới đúng lúc đang ghép dấu | Giữ lại, ghép xong mới xét. Chữ đã đổi thì thành "Dùng bản nào?" |
| Rời ghi chú bằng phím hay nút trong lúc đang ghép dấu | Phần đang ghép thành chữ thường, không mất |
| `Esc` trong ghi chú | Đóng menu đang mở; không có menu thì chuyển cho app |
| Con trỏ lúc mở ghi chú | Sau dấu `#` của tiêu đề. Chưa nhớ chỗ cũ |
| Mức zoom khi mở lại PDF | Đúng mức của lần trước, kể cả chế độ vừa bề rộng |
| Hỏi: khen "đúng hướng" hay báo "Khớp" | Chỉ khi kết luận của người học trùng đáp án model tự giải ở lượt riêng; không so được thì không khen |
| Hỏi: lời thử chỉ xin đáp án | Không chê, không khen, chỉ hiện câu gốc và nút "Giải thích bước này" |
| Hỏi: lượt AI hỏng | Phiên đứng yên, không tính là một lần thử |
| Hỏi: bước kiểm lộ trả lời hỏng | Coi là lộ, giữ lời dẫn lại |
| Kiểm tra ý hiểu, bài quá 8 câu | Câu thứ 9 trở đi là "Chưa chắc", không nói còn thiếu ý nào, không bao giờ "Đúng" |
| "Tôi không đồng ý" rồi kiểm lại | Đối chiếu lại câu đó mà không cho model biết lý do; hai lần khác nhau thì "Chưa chắc" |
| Lưu cài đặt AI | `ai.json` trong thư mục dữ liệu, không nằm trong `zbook.db`, vì chỉ đúng với máy này |
| Không có `llama-server` cạnh app | Ẩn mục AI trong Cài đặt và mọi nút AI |
| Tải model | Mỗi lúc một file; bấm tải file khác thì file đang tải tạm dừng. Tải xong mà chưa có model nào thì dùng luôn, đang có thì chờ bấm "Dùng model này". Vẫn chọn được file có sẵn |
| Tải model: mất mạng, đóng app | Còn mở app thì tự thử lại mãi, cách nhau 2 đến 30 giây. Mở lại app thì hiện "Đã tạm dừng", chờ bấm "Tải tiếp" chứ không tự nối mạng |
| Tải model: chỗ trống trên đĩa | Luôn chừa 1 GB để ghi chú còn lưu được; thiếu thì dừng, nói cần bao nhiêu, cho chọn thư mục khác |
| Tải model: đổi thư mục | Phần đã tải ở chỗ cũ chỉ bị xóa khi chỗ mới đã nhận dữ liệu; chỗ mới tải lại từ đầu, không chép sang. Trùng tên với một file khác thì lưu thành `… (2).gguf`, không đè |
| Tải model: nút "Bỏ" | Xóa phần đã tải mà không hỏi lại, nên chỉ hiện khi đã dừng, và không nằm ở chỗ nút tạm dừng vừa bấm |
| Tải model khi tắt AI | Tạm dừng, phần đã tải còn nguyên |
| Luồng tải model | Luồng riêng `model-load`, không phải `net` như `07` mục 4.2: ghi và kiểm vài GB ở `net` thì câu trả lời đang ra bị khựng |
| Nút đang giữ bàn phím vừa biến mất | Hộp hoặc thẻ chứa nó giữ bàn phím tiếp, để `Esc` vẫn đóng được |
| Mục đang mở trong Cài đặt | Chỉ nhớ tới khi thoát app |
| Chân sidebar (28/12) | "Cài đặt" bên trái, nút trạng thái AI, OCR, Nghe bên phải, bấm là mở đúng mục. Việc nền có hàng riêng ở trên nên hàng này không nhảy. "Nghe" ghi "bản này chưa có" tới khi phần sách nói nối vào (`ui/system.md`) |
| AI đọc đoạn bôi đen | Hỏi: nới ra trọn câu và thêm câu quanh đó. Kiểm tra ý hiểu: đúng phần đã bôi đen |
| Câu bị ngắt dòng trên trang | Nối lại thành một câu trước khi đưa cho AI, số ký tự không đổi nên vị trí trên trang vẫn đúng |
| Mã đoạn model tự nhắc (`s1`, `h1`, `k1`) trong lời nhận xét | Đổi thành "câu gốc", "câu của bạn", "ý chính" |
| Thẻ AI sống bao lâu | Tới khi đóng tab PDF. Không lưu xuống đĩa |
| Nút "Bỏ qua" ở `ui/ai.md` | Thay bằng nút thu thẻ, cùng một việc |
| "Giải thích bước sau" | Luôn có sau một lần giải thích, không chỉ ở bài tập |
| "Tôi không đồng ý" | Nằm dưới từng ý chưa khớp, không phải một nút chung |
| "Lưu lời của bạn vào ghi chú" | Người dùng bấm mới lưu, và chỉ lưu chữ của chính họ |
| Bấm nguồn trong thẻ | Câu gốc sáng lên trên trang; ở trang khác hay file khác thì mở tới đó |
| Kiểm tra ý hiểu gọi từ PDF | Luôn ở trong thẻ, kể cả khi ghi chú đang mở bên cạnh |
| Thẻ của câu tự gõ | Góc dưới trái pane, thu về nút "Hỏi" ở thanh dưới. Mỗi PDF một thẻ |
| `Ctrl+J` khi đang ở ghi chú | Mở thẻ ở PDF đang hiện bên cạnh; không có PDF nào thì báo "Mở một PDF rồi hỏi về nó." |
| "Vẫn hỏi" | Có hiệu lực cho đúng câu hỏi đó, sửa câu hỏi thì nhắc lại |
| "Viết lại một câu" của câu tự gõ | Trích câu nguồn đầu tiên thuộc PDF đang mở; không có thì chỉ mở ghi chú kèm |
| AI chạy bằng CPU | Vẫn chạy, có dòng báo chậm trong thẻ |
| Bôi đen quá 3.600 ký tự (khoảng một trang sách dày chữ) | Kiểm tra ý hiểu từ chối và mời chọn đoạn ngắn hơn, vì kết luận trên phần đọc dở dễ sai. Hỏi và Giải nghĩa đọc phần đầu, có dòng báo |
| Hỏi: trả lời đúng trọn ngay lần đầu | Dừng ở "Khớp", không hỏi thêm |
| Hỏi: lời dẫn bị giữ lại, chỉ còn câu gốc | Nói rõ "chưa có câu dẫn đủ chắc" hoặc "chưa đủ chắc để nhận xét" trên câu gốc |
| Chữ đang viết dở trong thẻ | Chỉ mất khi đã gửi xong. Xin giải thích giữa chừng thì ô viết vẫn còn, và chữ đó theo sang ghi chú |
| `Ctrl+J` về đoạn đang chọn khi câu hỏi trước còn dở | Mở lại câu hỏi trước, không thay bằng thẻ mới |
| "Tôi đã học phần này rồi" | Chỉ đánh dấu những trang đang kể ra trên thẻ |
| Đoạn nào trong ghi chú kiểm tra được | Đoạn chữ hoặc danh sách ngay dưới một trích dẫn PDF, kể cả khi cách nhiều dòng trống. Tiêu đề, khối code, công thức và lời trong khối "Từ AI" thì không. Chỗ khác thì `Ctrl+Enter` vẫn là xuống dòng như cũ |
| Mỗi ghi chú một khối kiểm tra | Kiểm tra đoạn khác thì khối cũ mất. Thu khối thì kết quả còn, `Ctrl+Enter` ở đúng đoạn đó mở lại, không hỏi model nếu chữ chưa đổi. Đóng ghi chú là hết |
| Xóa trích dẫn ở trên đoạn đang kiểm tra | Ẩn khối, vì không còn gì để so. Đoạn đó trở lại (`Ctrl+Z`, hoặc bản trên đĩa có nó) thì khối hiện lại với kết quả cũ |
| Đang gõ lý do "Tôi không đồng ý" trong khối của ghi chú | Ô lý do ở yên dù đoạn văn đổi, bản trên đĩa đổi hay AI tắt, và "Dùng bản nào?" chờ gõ xong mới hỏi: ô này biến mất giữa câu thì phần còn lại rơi vào ghi chú |
| Kiểm tra đoạn khác khi lý do ở khối trước còn viết dở | Chưa mở khối mới, báo gửi lý do đó hoặc bấm Thôi trước |
| Bàn phím sau khi gửi lý do | Ở lại khối tới khi trả lời xong rồi mới về ghi chú, để `Enter` bấm thừa không thành dòng trống trong ghi chú |
| Bấm chip trang trong khối | Sang pane kia và làm sáng đúng câu đó, như bấm trích dẫn |
| Câu "vì sao lệch" dưới 4 chữ | Không hiện: Bonsai có lúc chỉ trả lời "ngược lại" |
| Trích vào ghi chú kèm đang đóng | Để sẵn một dòng trống ở cuối file, để chữ gõ tiếp không thành một phần của trích dẫn trong app markdown khác |
| Công thức trong ghi chú: sửa ở đâu | Con trỏ đi vào thì mã LaTeX hiện tại chỗ, ra ngoài thì thành hình. Chưa có ô nổi như `ui/note.md` đề xuất, nên dòng có thể xuống dòng lại lúc sửa |
| Bấm vào hình công thức | Con trỏ vào cuối mã LaTeX khi thả chuột. Rê đi thì chọn trọn công thức |
| Chọn hay xóa cả từ bằng phím qua một công thức | Từ ngoài thì lấy trọn công thức. Con trỏ đã ở trong mã thì chọn từng chữ, và mã vẫn hiện |
| Công thức sai cú pháp, hoặc dùng lệnh bộ vẽ chưa có | Hiện mã, chưa có dòng nói chỗ sai. Mã trong file giữ nguyên |
| Cỡ và chữ của công thức | Bằng 1,15 cỡ chữ quanh nó, vì chữ toán nhìn nhỏ hơn. Lời trong `\text{…}` dùng Source Serif 4 để đủ dấu tiếng Việt |
| Công thức rộng hơn cột chữ | Thu nhỏ cho vừa; phải nhỏ hơn 40% thì hiện mã |
| `$` trong câu thường ("từ $5 đến $10") | Không phải công thức, khi ngay sau `$` mở là dấu cách, ngay trước `$` đóng là dấu cách, hoặc ngay sau `$` đóng là chữ số. `$` trong code và trong địa chỉ của liên kết cũng không |
| Công thức trong ô bảng | Hiện mã, chưa vẽ |
| `Backspace`, `Delete` (cả với `Ctrl`) giữa dòng chữ và dấu `$$` | Chỉ đưa con trỏ qua, vì nối chữ vào `$$` là hỏng khối. Dòng trống thì xóa như thường |
| `$$` chưa có dấu đóng | Không lấy chữ bên dưới làm công thức, các khối khác giữ nguyên. Khi số dấu `$$` lẻ, dấu bị coi là thừa là dấu mà bỏ nó đi thì các khối còn lại ít dòng trống nhất |
| Màu công thức trong khối trích và việc đã xong | Như chữ thường, chưa mờ theo |
| Thanh định dạng hiện khi nào | Chỉ khi bôi đen bằng chuột, lúc thả chuột. Chọn bằng phím thì dùng phím tắt. `Esc` ẩn thanh, chữ vẫn chọn |
| Định dạng một vùng chọn qua nhiều dòng | Mỗi dòng một cặp dấu, vì markdown không nối đậm nghiêng qua đoạn. Dấu đầu dòng, khối code, bảng, đường kẻ và phần khai báo đầu file giữ nguyên |
| Chọn nửa chừng một cụm đã có dấu | Nới ra cho trọn cụm. Chọn một từ nằm trong cụm đậm rồi bấm Đậm thì chỉ từ đó hết đậm. Chọn chữ trong nhãn liên kết thì cả liên kết mang dấu. Chọn chữ sát một cụm cùng kiểu thì nối vào cụm đó |
| Kiểu không đặt được ở chỗ đang chọn | Nút không làm gì, thay vì để lại dấu lẻ: code hay công thức ôm một liên kết, công thức trong code |
| Nút liên kết khi đang chọn trong một liên kết | Đưa con trỏ tới địa chỉ của nó để sửa |
| Dấu `*`, `**`, `~~` đứng giữa hai dấu cách | Là chữ, hiện đủ, như CommonMark: `2 * 3 * 4` không thành chữ nghiêng |
| Chip nguồn nằm ở đâu | Đúng dòng của liên kết. Dưới khối trích thì chip ở dòng riêng, không nối vào cuối câu trích như hình vẽ. Con trỏ vào chip thì hiện mã liên kết |
| Cỡ chip | Dòng chỉ có chip dùng cỡ chữ nhãn (12 trên 16). Chip nằm giữa câu theo cỡ của câu |
| Chip của PDF không có trong project | Xám, gạch ngang. Bấm vào thì báo, kèm nút "Tìm lại" để thêm file: đúng file cũ thì chip sáng lại, vì liên kết giữ hash |
| Chép lời AI | Mục "Copy lời giải nghĩa" hoặc "Copy lời giải thích" trong menu của thẻ. Câu dẫn và câu hỏi của AI không có mục này |
| Chép lại lời AI từ ghi chú | Lấy từ hai dòng trở lên của khối "Từ AI" thì chữ dán ra vẫn mang nhãn đó, để không bị nhầm là chữ của PDF |
| Lời AI trong khay nhớ | Là chính khối `> [!ai]`, có tên từ được giải nghĩa và chip trang nguồn. Dán ở app khác cũng còn nhãn "Từ AI" |
| Dán lời AI vào giữa một câu | Thành khối riêng dưới đoạn đó, con trỏ xuống dòng trống mời viết lại. Đang chọn chữ thì chữ đó còn nguyên. Đang ghép dấu thì chờ chốt từ rồi mới chèn |
| Kiểm tra ý hiểu khi có lời AI xen giữa | Đoạn viết dưới khối "Từ AI" vẫn được so với trích dẫn PDF ở trên khối đó |
| AI đang nạp hoặc đang trả lời | Nhận dạng chữ trang quét dừng sau trang đang làm, xong thì chạy tiếp |
| Mật khẩu của PDF | Nhập ngay trong pane. Chỉ giữ trong bộ nhớ tới khi thoát app, lần mở sau hỏi lại. File mở ở hai pane thì gõ một lần. Chữ của file vẫn vào chỉ mục trên máy như mọi file, nên tìm được cả khi chưa nhập lại mật khẩu |
| File hỏng | Có nút "Thử mở lại". Worker mở thử trước, mở được thì trang mới hiện, vì file có thể từng làm sập PDFium. Trang đã đọc xong thì không đọc lại |
| Xóa model khỏi máy | Hỏi lại ngay trong hàng của model, không mở thêm hộp thoại. Đang dùng thì dừng AI trước. File đã đổi từ lần kiểm trước, hoặc ổ chứa nó đã rút, thì chỉ bỏ khỏi danh sách và nói rõ. File là lối tắt thì không đụng tới |
| Khởi động lại AI | Thử lại từ mức nhanh nhất, để máy vừa rảnh VRAM thì được chạy nhanh trở lại |

## Lượt soát PR 9 tìm ra, chưa sửa

| Chỗ | Lỗi | Sửa trước khi |
|---|---|---|
| `zbook-store/src/backup.rs` | "Sao lưu ngay" đẩy mất bản của các ngày trước, vì giữ 7 file chứ không phải 7 ngày | có nút Sao lưu |
| `zbook-ingest/src/supervisor.rs`, `waiting_on_time()` | Có thể thức 4 lần mỗi giây sau một lần worker chết | M8 |

## Gõ tiếng Việt vào ô tìm (24/12/2026)

GNOME Shell 46 ẩn, fcitx5 5.1.7, Unikey kiểu Telex, bài gõ ở `prototypes/linux-ime-gpui/`: đúng 46/46 câu ở "Tìm trong project" và 22/22 câu ở `Ctrl+F`. Chưa thử trên Fedora thật, chưa thử kiểu Backspace của Unikey trên Windows.

## Còn yếu, đã biết

- Thư mục (lượt soát 29/12, chưa sửa, không mất chữ): app khác chỉ đổi hoa thường hay cách ghép dấu của tên thư mục thì tạo hoặc dời ghi chú vào đó báo trùng tên; dời cả thư mục sang cấp khác làm đứt liên kết tượng trưng tương đối nằm bên trong.
- Đổi tên một ghi chú còn nháp chưa trả lời đúng lúc ổ chứa nháp đầy hoặc lỗi: nháp vẫn còn trên đĩa nhưng app không tự mời khôi phục nữa. Cách sửa: lúc mở project, liệt kê cả nháp không khớp ghi chú nào.
- Giọng và AI cùng lên một card trong cùng vài giây thì vẫn có thể thiếu VRAM: giọng chỉ buông card giữa hai câu.
- Ngưỡng `text::quality` mới thử trên văn bản mẫu.
- Sách tiếng Việt từng bị quét bằng OCR tiếng Anh, mất hết dấu, có thể được coi là dùng được.
- GPUI chỉ chờ 200 ms khi thoát: đường lưu ghi chú không được dựa vào đó (`07` mục 8.2).
- Giết worker đang treo có thể để sót một tiến trình Tesseract tới khi nó chạy xong.
- Phím gõ trong vài mili giây lúc ghi chú đang mở thì bị bỏ. `Ctrl+N` rồi gõ trước khi file được tạo xong thì chữ vào ghi chú cũ; thấy được khi ổ đĩa chậm.
- Hỏi khi bị ép xin đáp án: lời dẫn an toàn nhưng nhiều lượt chỉ còn câu gốc (23/36 lượt ở mẫu Bolt, phần lớn là lượt chỉ xin đáp án). Sau mẫu đó đã cho lần viết lại biết câu nào bị loại; chưa đo lại tỉ lệ.

## Cách dùng đường lưu note khi viết `NoteView`

- Mỗi lần sửa gọi `NoteEditor::edit` với toàn bộ nội dung, **gồm cả phần bộ gõ đang ghép**. Hàm này không chờ gì.
- Tin `NoteEvent` có thể tới sau khi ghi chú đã đóng rồi mở lại: đừng tin nội dung, hỏi lại `NoteEditor` (`state`, `draft_error`, `in_file`). `accept_reload` tự từ chối lời mời của lần mở trước.
- Nhận `NoteEvent::Reload` thì gọi `accept_reload` trước; chỉ thay chữ trong editor khi nó trả `true`, và không gọi `edit` cho lần thay đó.
- Đóng tab: bỏ `NoteEditor`. Thoát app: gọi `flush`; còn note nào `Nowhere` thì không được thoát.
- `Restarted` hoặc `Interrupted`: gọi lại lệnh vừa rồi, không phải dựng lại gì.
- Lệnh chèn trích dẫn trả `UseEditor` thì tự chèn vào editor đang mở.
