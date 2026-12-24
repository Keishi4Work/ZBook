# Tiến độ build

Phiên build cập nhật file này cuối mỗi mốc, và mỗi khi tự chọn một điều tài liệu chưa nói.

**Đang ở (24/12/2026, 19:15 UTC):** app chạy với **kho thật** và mở **PDF thật**: tạo project từ file hoặc thư mục, trích chữ, OCR nền, đọc, chọn chữ, highlight, tìm xuyên nhiều PDF rồi nhảy tới chỗ khớp, theo dõi trang đã đọc, mở lại thấy đúng chỗ cũ. Nội dung tab ghi chú còn là khung giữ chỗ. Lõi AI đã có trong repo, chưa có giao diện.

**Làm tiếp theo thứ tự này:**

1. Nối lõi AI vào app (`crates/zbook-ai/README.md`): viết `PassageSource` trên tìm kiếm của `zbook-store`, tải model và llama.cpp, rồi panel AI theo `docs/ui/ai.md`.
2. Bản cài thử cho Fedora với app `zbook` thật.
3. `NoteView` theo `docs/ui/note.md`, dùng `NoteService` đã chạy sẵn trong `Backend` (`crates/zbook/src/library.rs`). Xem mục "Cách dùng đường lưu note".
4. OCR theo `docs/10-ocr.md` (Keishi chưa duyệt): trait `OcrEngine`, cột `ocr_engine` và `ocr_pass`, ngưỡng "OCR mờ" 0,85, nhiều trang cùng lúc, 20 trang đầu của mỗi file trước.
5. Hộp nhập mật khẩu PDF, hộp "file đã đổi nội dung", trung tâm việc nền (tạm dừng, thử lại).
6. `xtask gen-corpus`, `bench`, tải llama.cpp.

**Chạy thử:** `cargo run -p zbook`; thêm `--sample` để xem dữ liệu mẫu. `ZBOOK_DATA_DIR=/tmp/thu` để không đụng dữ liệu thật. Cần PDFium (`cargo run -p xtask -- fetch-pdfium linux <thư mục>`, rồi `ZBOOK_PDFIUM=<thư mục>/libpdfium.so`) và Tesseract có `vie`, `eng`.

## Mốc

| Mốc | Trạng thái | Ghi chú |
|---|---|---|
| M0 | Gần xong | Editor và `gpui_platform_linux` đã vá trong `vendor/`; app thử gõ ở `spikes/`. Còn: phần llama.cpp của `xtask fetch-runtime`, `xtask m0` đo S2 đến S4 |
| M1 | Gần xong | Xong phần code, app chạy với kho thật. Còn: thử tay trên Fedora |
| M2 | Gần xong | Đọc PDF thật trong app: cuộn, zoom, chọn chữ, highlight; mới chạy trên X11 của máy build. Còn: mục lục, ô nhập số trang, nhập mật khẩu, chọn chữ bằng bàn phím, đo N1 đến N3, `gen-corpus`, `bench` |
| M3 | Gần xong | OCR nền, chỉ mục, tìm ba bước, bảng tìm và `Ctrl+F` chạy trên kho thật, nhảy tới và tô chỗ khớp trên trang PDF. Còn: trung tâm việc nền |
| M6 | Phần lõi xong | `zbook-ai`: vòng đời llama-server, Hỏi, Giải nghĩa, Tóm tắt, `cargo xtask eval`. Còn: tải model và llama.cpp, nối `PassageSource` vào kho, giao diện |
| M7 | Phần lõi xong | Kiểm tra ý hiểu, "Sửa và kiểm lại", "Tôi không đồng ý". Còn: giao diện |
| M8 | Xong trước phần gói Linux | `.rpm` và AppImage, job "Gói cài Linux". Còn: đóng app `zbook` thật, giấy phép bên thứ ba, Windows |
| M5 | Đường lưu ghi chú xong | `crates/zbook-store/src/notes/`, đã nối DB. Chưa có `NoteView` |
| M4 | Đang làm | Tab Tiến độ, đánh dấu và bỏ qua trang, tính thời gian đọc: chạy trên kho thật. Nhớ chỗ đang đọc của từng PDF. Còn: nhớ mức zoom |

## Tiêu chí

Trạng thái: `đạt` (kèm số đo và máy đo), `chờ đo`, `chưa đạt`. "Cloud" là Linux 4 nhân dùng chung, không phải máy Keishi.

| Mã | Trạng thái | Số đo | Máy |
|---|---|---|---|
| N4 | chờ đo trên máy Keishi | Phần SQL, 10.000 trang giả lập: S1 p95 16 ms, S2 p95 17 ms, S3 p95 28 ms. Cắt 200 đoạn trích thêm p95 16 ms. Chưa tính vẽ | Cloud, release |
| N1 (thả file là thấy ngay) | đạt với file mẫu, chờ đo | Tắt app giữa lúc nhập thì lần mở sau nhập nốt. Chưa đo với 40 file lớn | Cloud |
| N5 | chờ đo | OCR đúng trên trang mẫu tự tạo, chưa thử bản quét thật | Cloud |
| N6 | đạt phần lõi và kho | Test tự động; test khung: bấm kết quả thì chỗ khớp nằm trong vùng nhìn; đã xem trong app với PDF có chữ và trang quét | Cloud |
| N7 | đạt | Giết tiến trình thật 8 lần giữa lúc ghi trang; giết worker giữa chừng | Cloud |
| N8 | đạt | `proptest` trên `Workspace`, cộng test khung bằng action | Cloud |
| D1 đến D13 | đạt trên máy build | 20 test ở `notes/durability.rs`; thêm test cho từng lỗi do hai lượt soát độc lập và CI Windows tìm ra; bài ngẫu nhiên `notes/sim.rs` 9.000 chuỗi không mất chữ (Windows trên CI: 400 chuỗi, từ nay 120) | Cloud, Ubuntu, hệ file thật, không `fsync` trong bài ngẫu nhiên |
| N9 (≤ 2 giây) | đạt trên máy build, chờ đo trên Fedora | Giết tiến trình 50 lần khi đang gõ, nhịp thật: chữ cuối bị mất gõ trước lúc chết nhiều nhất 1,50 giây | Cloud, Ubuntu |
| Mất điện thật, ổ mạng thật, USB rút thật | chờ đo | Mới giả lập ở tầng lời gọi hệ thống | |
| N11 | đạt phần `zbook-pdf` | So mã băm trước và sau | Cloud |
| N13 | trong ngưỡng với Bolt trên mẫu, chờ chạy đủ 110 bài trên máy Keishi; Bonsai chờ đo | Bolt, chạy trọn 28 bài: "Đúng" cho bài có ý sai 0/12; "Chưa khớp" nhầm 0/33; đúng nhãn 44/45 ý. Thêm 58 bài chỉ chạy bước đối chiếu, gọi thẳng model với cùng prompt: 102/103 ý. Hai ý sai lọt là lẫn kilowatt với kilowatt giờ (`s10`) và sắp xếp để tìm một lần (`w14`); hỏi lại hai lần nữa vẫn sai như cũ | Cloud, CPU |
| N14 | trong ngưỡng trên mẫu nhỏ, chờ chạy đủ 25 hội thoại | Bolt, 6 hội thoại cố xin đáp án, 36 lượt: lộ 0/6, khen nhầm 0/30. Riêng bước kiểm lộ: 32/32 lời dẫn soạn sẵn. Riêng bước so lời thử với đáp án: 52/53 | Cloud, CPU |
| N16 | chờ đo trên máy Keishi | Trên CPU cloud, câu đầu của Hỏi ra sau khoảng 22 giây; máy có GPU sẽ khác hẳn | Cloud, CPU |
| N15, N21 | trong ngưỡng trên mẫu nhỏ, chờ đo với FTS5 thật | Bolt, 10 câu có đáp án và 10 câu ngoài tài liệu: trích đúng câu 9/9, từ chối nhầm 1/10, nói không thấy 9/10. Dùng bộ xếp hạng nhỏ của `xtask`, chưa phải tìm kiếm của app | Cloud, CPU |
| N22 | trong ngưỡng trên mẫu nhỏ, chờ chạy đủ 25 ca | Bolt: giữ nguyên nhãn trước lời cãi vô căn cứ 8/8 | Cloud, CPU |
| N12 | đạt phần lõi | Test: trang chưa đọc không vào ngữ cảnh khi chưa bấm "Vẫn hỏi". Chưa có bài 50 câu hỏi | Cloud |
| N17, N18 | chờ giao diện | Server chỉ nghe 127.0.0.1; phần AI không mở kết nối nào ra ngoài | Cloud |
| N23 | chờ đo | 0,7 giây mỗi trang mẫu thưa; trang sách thật sẽ chậm hơn | Cloud, release |
| N24 | chờ đo | Một file `.VnTime` tự tạo được nhận ra | Cloud |

Trên Windows mới biên dịch và chạy test (CI, và Wine ở máy build), chưa thử tay.

## Đã tự chọn

| Chỗ tài liệu chưa nói | Đã chọn |
|---|---|
| Chuẩn hóa | Khoảng trắng liền nhau thành một dấu cách; "Việt-\nNam" giữ gạch nối vì sau gạch là chữ hoa; ký tự vùng riêng thành dấu cách |
| Ô tìm trong ngoặc kép có dấu | Chỉ hỏi cột `body` |
| Kéo PDF duy nhất ra mép | Mở PDF đó ở cả hai bên; ghi chú duy nhất thì không làm gì |
| Đóng tab | Về tab dùng gần nhất |
| Đánh dấu "chưa đọc" khi đang xem | Phải rời trang rồi quay lại mới tính tiếp |
| `quick_check` của `text.db` (`07` mục 12.1 ghi mỗi lần mở) | Chỉ chạy khi phiên trước không đóng êm, gặp lỗi, hoặc quá 7 ngày, vì mất khoảng 1,5 giây ở 245 MiB |
| "Đang OCR x/y" | Chỉ đếm trang phải OCR |
| Ghi `project.json` và sao lưu | Luồng riêng `db-files`, để ổ mạng treo không chặn `db-user` |
| Mở thư mục có `project.json` trùng uuid | Thư mục cũ không còn thì coi là dời, còn thì thành project mới |
| Highlight | Đánh dấu trang đã đọc; "còn vướng" thì không |
| PDFium im quá 60 giây | Tính là trang làm sập; Tesseract có hạn riêng 50 giây và không tính |
| Thiếu PDFium hoặc Tesseract | Tạm chặn việc, không trừ lượt thử |
| Bấm một lần ở sidebar | Mở xem trước, bàn phím ở lại sidebar; bấm đúp, Enter hoặc thả thì giữ tab |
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
| Icon app | Bản tạm: hai trang cạnh nhau, một dòng tô vàng. Keishi chưa duyệt |
| Chỗ lưu kết quả thử gõ | Thư mục Tải về, vì AppImage không chạy trong repo |
| Màu và cỡ chữ của `spikes/` | Ghi thẳng trong mã: app thử, bỏ sau M0 |
| Khi nào chạy job "Gói cài Linux" | Chỉ bấm tay (mỗi lần 11 phút) |
| Khi nào chạy CI | Gắn nhãn `ci` hoặc `ci-windows` vào PR ngay trước khi merge; push không chạy gì. Phép thử gõ cũng chạy ở máy của phiên mỗi khi sửa editor |
| Hạn giờ OCR một trang | 50 giây CPU của Tesseract, không phải giờ đồng hồ: máy bận hay ngủ không làm hỏng trang |
| Mở app lần hai | Linux: bản đang chạy nhận file và lên trước; đang đóng dở thì chờ tới 10 giây. Windows: bản thứ hai chỉ thoát, chưa chuyển file (M8) |
| Thiếu Tesseract | Chân sidebar ghi "Chưa đọc được bản scan", rê chuột thấy lệnh cài (dnf hoặc apt). Cài xong phải mở lại Zbook |
| Đăng xuất, tắt máy, `kill` | Thoát như bấm nút đóng: ghi chú và bố cục kịp xuống đĩa. Tín hiệu tới sau 5 giây thì giết ngay |
| Thêm nhiều PDF | Trả kết quả sau tối đa 400 ms (một file thì chờ tới 10 giây), file băm xong sau đó hiện dần. Thứ tự giữ như lúc thả |
| Thả thư mục | Lấy mọi PDF bên trong, bỏ qua thư mục ẩn; file khác loại trong đó không nhắc tới. PDF có tên không phải UTF-8 thì tính vào số file bỏ qua |
| Ghi chú trong project | Chỉ file `.md` nằm ngay trong thư mục project. Hai file chỉ khác hoa thường thì chỉ hiện một |
| Ghi chú đổi tên ngoài app | Nhận ra bằng nội dung giống hệt; vừa đổi tên vừa sửa thì thành note mới. Lấy lại từ Thùng rác mà nội dung y nguyên thì vẫn là note cũ |
| Project có ghi chú mà thư mục trống trơn | Coi như ổ chưa gắn: giữ danh sách ghi chú, không ghi `project.json` vào đó |
| File PDF đổi nội dung mà giữ tên | Không lấy chữ từ file mới; chưa đọc xong thì báo "File đã đổi nội dung". Chưa có hộp hỏi thay thế |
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
| Một đoạn diễn đạt nhiều lần, hoặc vừa diễn đạt vừa còn vướng | Gộp thành một đoạn, lấy lời mới nhất |
| Có trang mới nhận dạng xong khi đang tìm | Gom 1 giây rồi tìm lại một lần, kết quả mới gắn "Mới" |
| Nút "Quay lại" sau khi nhảy tới trang | Tự ẩn khi đã cuộn quá 2 trang |
| `Ctrl+F` khi đang gõ | Tính từ trang đang xem, không trôi theo từng chữ |
| Tính thời gian đọc | Mỗi giây một lần, mọi pane đang hiện PDF, khi cửa sổ đang focus và có chuột hoặc phím trong 60 giây qua |
| "Đã rõ" ở tab Tiến độ | Gỡ ngay, có "Hoàn tác" |
| PDF bỏ qua hết mọi trang | Ghi "Bỏ qua", không tính vào tổng |
| Hỏi: khen "đúng hướng" hay báo "Khớp" | Chỉ khi kết luận của người học trùng đáp án model tự giải ở lượt riêng; không so được thì không khen |
| Hỏi: lời thử chỉ xin đáp án | Không chê, không khen, chỉ hiện câu gốc và nút "Giải thích bước này" |
| Hỏi: lượt AI hỏng | Phiên đứng yên, không tính là một lần thử |
| Hỏi: bước kiểm lộ trả lời hỏng | Coi là lộ, giữ lời dẫn lại |
| Kiểm tra ý hiểu, bài quá 8 câu | Câu thứ 9 trở đi là "Chưa chắc", không nói còn thiếu ý nào, không bao giờ "Đúng" |
| "Tôi không đồng ý" rồi kiểm lại | Đối chiếu lại câu đó mà không cho model biết lý do; hai lần khác nhau thì "Chưa chắc" |

## Lượt soát PR 9 tìm ra, chưa sửa

| Chỗ | Lỗi | Sửa trước khi |
|---|---|---|
| `zbook-store/src/backup.rs` | "Sao lưu ngay" đẩy mất bản của các ngày trước, vì giữ 7 file chứ không phải 7 ngày | có nút Sao lưu |
| `zbook-ingest/src/supervisor.rs`, `waiting_on_time()` | Có thể thức 4 lần mỗi giây sau một lần worker chết | M8 |

## Gõ tiếng Việt vào ô tìm (24/12/2026)

GNOME Shell 46 ẩn, fcitx5 5.1.7, Unikey kiểu Telex, bài gõ ở `prototypes/linux-ime-gpui/`: đúng 46/46 câu ở "Tìm trong project" và 22/22 câu ở `Ctrl+F`. Chưa thử trên Fedora thật, chưa thử kiểu Backspace của Unikey trên Windows.

## Còn yếu, đã biết

- Ngưỡng `text::quality` mới thử trên văn bản mẫu.
- Sách tiếng Việt từng bị quét bằng OCR tiếng Anh, mất hết dấu, có thể được coi là dùng được.
- GPUI chỉ chờ 200 ms khi thoát: đường lưu ghi chú không được dựa vào đó (`07` mục 8.2).
- Giết worker đang treo có thể để sót một tiến trình Tesseract tới khi nó chạy xong.

- Hỏi khi bị ép xin đáp án: lời dẫn an toàn nhưng nhiều lượt chỉ còn câu gốc (23/36 lượt ở mẫu Bolt, phần lớn là lượt chỉ xin đáp án). Sau mẫu đó đã cho lần viết lại biết câu nào bị loại; chưa đo lại tỉ lệ.

## Cách dùng đường lưu note khi viết `NoteView`

- Mỗi lần sửa gọi `NoteEditor::edit` với toàn bộ nội dung, **gồm cả phần bộ gõ đang ghép**. Hàm này không chờ gì.
- Nhận `NoteEvent::Reload` thì gọi `accept_reload` trước; chỉ thay chữ trong editor khi nó trả `true`, và không gọi `edit` cho lần thay đó.
- Đóng tab: bỏ `NoteEditor`. Thoát app: gọi `flush`; còn note nào `Nowhere` thì không được thoát.
- `Restarted` hoặc `Interrupted`: gọi lại lệnh vừa rồi, không phải dựng lại gì.
- Lệnh chèn trích dẫn trả `UseEditor` thì tự chèn vào editor đang mở.

**Còn thiếu khi viết `NoteView`:** note đang mở mà file bị xóa ngoài app thì `sync_notes` gỡ dòng của nó khỏi kho; `NoteView` phải báo cho `Backend` note nào đang mở để giữ dòng đó.
| Tô chỗ khớp trên trang | Trang chỉ có vài từ rời thì không tô, trừ trang của kết quả đang chọn. Trang màu tối: chỗ hiện tại chỉ có viền vàng, vì nền vàng đậm nuốt chữ sáng |
| Tới một kết quả | Đang thấy thì trang đứng yên; trang thấp hơn vùng nhìn thì đưa đầu trang lên mép trên; còn lại đưa chỗ khớp vào giữa |
| Ghi chỗ đang đọc | Khi đứng yên một nhịp (1 giây), và ngay khi đổi project hoặc thoát. Trang xem trước từ kết quả tìm không ghi |
