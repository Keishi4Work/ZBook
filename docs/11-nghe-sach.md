# Nghe sách

Đọc PDF thành tiếng ngay trong app, và xuất thành file để nghe ở chỗ khác. Mọi thứ chạy trên máy; app chỉ nối mạng khi người dùng bấm tải giọng.

Nghiên cứu đứng sau tài liệu này nằm ngoài repo, ở thư mục chung của project: `docs/nghe-sach-model.md` (chọn giọng), `docs/loc-noi-dung-pdf.md` (lọc nội dung), `docs/nghe-sach-trai-nghiem.md` (trải nghiệm). Keishi đã chọn giọng VieNeu v3 Turbo (28/12/2026). **Giao diện dưới đây Keishi chưa duyệt.**

## 1. Người dùng thấy gì

- Nút "Nghe" ở chân trang PDF, `Ctrl+Shift+L`, và lệnh trong bảng lệnh. Bắt đầu từ đoạn đang chọn, không chọn gì thì từ dòng đầu đang thấy. Chưa tải giọng thì nút mở Cài đặt > Giọng đọc.
- Thanh phát nằm ngay trên chân trang: lùi một câu, phát, tới một câu, tên mục và số trang, thanh thời gian của mục (đã nghe, đã tạo sẵn, cả mục), tốc độ 0,75 đến 2×, menu "…", đóng.
- Trên trang: câu đang đọc tô nhạt, từ đang đọc tô đậm và gạch chân. Phần sẽ không đọc thì phủ mờ. Bấm vào một câu là nghe từ câu đó.
- Trang cuộn theo giọng đọc. Người dùng tự cuộn đi thì trang đứng yên, có nút "Về chỗ đang đọc"; giọng đọc chạy tới đúng chỗ đang xem thì trang lại theo.
- Mở thẻ AI thì tạm dừng, đóng thẻ thì đọc tiếp.
- Nghe hết từ 80% chữ của một trang thì trang đó tính là đã đọc, nguồn `audio`.
- Xuất: một file `.m4b` có chương (chính là MP4 chỉ có tiếng), hoặc mỗi chương một file `.m4a`; cả sách hoặc chương đang xem.
- Cài đặt > Giọng đọc: hai gói tải, 25 giọng có nghe thử, cách tô, dung lượng tiếng đã tạo.

## 2. Đường đi của một câu

| Bước | Ở đâu | Việc |
|---|---|---|
| Chữ và hộp ký tự | `text.db`, qua `page::text_and_geom` | Có sẵn từ việc nền, gồm cả trang OCR |
| Cỡ chữ, độ đậm | tiến trình con "đọc" (`worker.rs`, `Ask::Look`) | Chỉ lần đầu mở sách, rồi giữ trong kệ |
| Lọc | `script/furniture.rs`, `layout.rs`, `script/regions.rs` | So các trang với nhau để bỏ số trang, đầu trang; PP-DocLayoutV4 cho hình, bảng, chú thích, thứ tự đọc |
| Tách câu, chương | `script/sentences.rs`, `script/chapters.rs` | Mỗi từ nhớ chỗ của nó trên trang, có thể ở hai chỗ khi bị ngắt dòng |
| Cách đọc | `voice/say.rs`, rồi sea-g2p | Viết tắt, hashtag, số, tiếng Anh xen tiếng Việt |
| Giọng | tiến trình con "nói" (`voice/`) | VieNeu v3 Turbo qua `libaudiocpp` |
| Nén | `voice/aac.rs` | AAC-LC 48 kHz một kênh 64 kbps, từng câu một, nên xuất file chỉ là ghép |
| Mốc từng từ | `voice/`, model Cohere | Chỉ khi đã tải gói "Tô sáng theo từng từ" |
| Kệ | `shelf.rs`, `<data>/audio/<hash>.db` | Khóa là nội dung câu, giọng và cách đọc |
| Phát | `narrator/`, `player/` | Một luồng tạo, một luồng phát |

Khoảng nghỉ app tự chèn sau mỗi câu, đoạn, mục, chương (`studio::gap`); không nằm trong kệ.

**Đọc:** thân bài, tiêu đề, danh sách. **Không đọc:** số trang, đầu và chân trang lặp lại, hình, bảng, chú thích hình và bảng, ghi chú lề và chân trang, code, mục lục, tài liệu tham khảo. Công thức đứng riêng đọc là "công thức", kèm số nếu có.

## 3. Khi máy chậm

`q` là tốc độ tạo chia cho tốc độ nghe.

| q | Làm gì |
|---|---|
| Từ 1,5 | Nghe gần như ngay |
| 1,1 đến 1,5 | Đợi đủ 60 giây tiếng |
| Dưới 1,1 | Tạo trước cả mục, có nút "Nghe ngay" |

Chờ quá 15 giây thì không tự phát, chỉ báo "Nghe được rồi". Phần sẵn có dưới 60 giây thì OCR nhường máy (`Backend::set_voice_busy`). AI đang trả lời thì chỉ tạo tiếng cho chỗ sắp phát.

## 4. File

| Gì | Ở đâu |
|---|---|
| Model đã tải | `<data>/models/voice/`. Danh sách, cỡ và SHA-256 ở `zbook-audio/src/kit.rs` |
| Tiếng đã tạo, bố cục trang | `<data>/audio/<hash PDF>.db`, chừng 29 MB mỗi giờ. Xóa được bất cứ lúc nào, cùng lắm phải tạo lại |
| Giọng, tốc độ, cách tô | `listen.json` cạnh `config.json` |
| Nhật ký tiến trình con | `<data>/logs/audio-worker.log`, chỉ của lần chạy gần nhất |
| Thư viện | `runtime/audiocpp/`, `runtime/onnxruntime/` cạnh binary. Thiếu thì phần nghe ẩn đi, app vẫn đủ các phần khác |

Hai gói tải: "Giọng đọc" 388 MB (VieNeu, từ điển phát âm, model bố cục), "Tô sáng theo từng từ" 544 MB.

## 5. Chạy khi phát triển

```
packaging/linux/audiocpp.sh runtime/audiocpp      # cần git, cmake, g++
# giải nén onnxruntime-linux-x64-1.32.0.tgz vào runtime/onnxruntime/
cargo run -p zbook
```

Trỏ thẳng tới file khác: `ZBOOK_AUDIOCPP`, `ZBOOK_ONNXRUNTIME`, `ZBOOK_VOICE_MODEL`, `ZBOOK_SEA_G2P`, `ZBOOK_LAYOUT_MODEL`, `ZBOOK_ALIGNER`. Không qua giao diện: `cargo run --release -p zbook-audio --example book -- sach.pdf 11-30 <thư mục giọng> kho.db ra.m4b`.

## 6. Cạm bẫy

- Hai thư viện chạy trong tiến trình con (`zbook --audio-worker`), không bao giờ trong app: sập thì mở lại và làm tiếp câu đó.
- `GOMP_SPINCOUNT=10000` cho tiến trình con. Để mặc định thì khi máy bận tốc độ tụt nhiều lần.
- Vị trí chữ trong `Span` tính bằng ký tự của chữ trang, cùng đơn vị với `TextPos.ch`.
- Bộ căn chữ báo sớm đều khoảng 45 ms và hỏng ở quãng nghỉ dài, nên căn từng câu và bù trong code.
- Bản int8 ONNX của VieNeu cần VNNI, Ryzen 4600H không có: dùng GGUF q8.
- Một số PDF Việt lưu "ư" thành "ƣ". Đổi lại ở `script/page.rs`, không đổi chữ trong kho.
- Sách còn trang chờ OCR thì nghe được phần đã có chữ, nhưng không cho xuất: file sẽ thiếu trang mà không ai biết.

## 7. Chưa làm

Hẹn giờ tắt, phím media và MPRIS, dòng "đang nghe" ở sidebar, bù trễ tai nghe Bluetooth, tốc độ riêng cho từng sách, "Nghe từ đây" ở menu chuột phải, "Đọc phần này" cho phần bị bỏ qua, kéo trên thanh thời gian, chọn chỗ lưu model, Windows (chưa dựng `audiocpp.dll`).
