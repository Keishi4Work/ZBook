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
| Chỗ lấy hơi | `voice/cut.rs` | Câu quá 256 ký tự phiên âm (khoảng 45 âm tiết) thì chia: sau dấu câu, không có thì trước từ nối, chỉ khi hết cách mới chia giữa cặp từ nối hay giữa hai số. Model ra tối đa 24 giây mỗi hơi rồi bỏ phần sau mà không báo, nên hơi chạm trần tính là lỗi |
| Giọng | tiến trình con "nói" (`voice/`) | VieNeu v3 Turbo qua `libaudiocpp` |
| Nén | `voice/aac.rs` | AAC-LC 48 kHz một kênh 64 kbps, từng câu một, nên xuất file chỉ là ghép |
| Mốc từng từ | `voice/`, model Cohere | Chỉ khi đã tải gói "Tô sáng theo từng từ", và chỉ lúc nghe trong app. Xuất file bỏ qua bước này, sau đó nghe tới câu nào thì căn thêm câu đó |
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

### Tốc độ xuất và card đồ họa

Xuất file bỏ bước căn từng từ. Giọng chạy trên card đồ họa rời khi có chỗ, không thì bằng CPU; căn chữ luôn bằng CPU. Đo trên máy Keishi (`--voice-bench`, 29/12/2026), tính bằng lần thời gian thực:

| Cách chạy | Tốc độ | VRAM thêm |
|---|---|---|
| CPU, 1 × 6 / 2 × 3 / 3 × 2 (tiến trình × luồng) | 4,46 / 4,72 / 5,06 | |
| GPU tích hợp của Ryzen 4600H, một mình / kèm CPU | 4,13 / 4,47 | |
| GTX 1650 Ti, một mình / kèm CPU | 6,72 / **7,74** | 310 / 270 MB |

App tự chọn (`listen/card.rs`, `RemoteMouth` trong `worker.rs`):

- Chỉ dùng card rời, chế độ "kèm CPU" (`gpuN+cpu`: phần giải mã nhỏ ở lại CPU). Danh sách card lấy từ `llama-server --list-devices`; tiến trình làm giọng soát lại đúng tên card.
- Phải còn trống 450 MiB, **cộng phần AI sắp chiếm** nếu model dạy học chưa nạp (`LlamaServer::vram_to_come`). Thiếu bước này thì AI không đủ VRAM, tụt bậc và nhớ bậc chậm cho các lần sau.
- Hết chỗ thì chạy CPU và mỗi phút hỏi lại một lần. Đang ở trên card mà AI cần thêm chỗ so với lúc chọn (vừa bật lại, vừa đổi model) thì buông card trước câu kế tiếp rồi đo lại.
- Card làm hỏng một câu thì mở lại tiến trình và thử lại một lần, vẫn hỏng thì câu đó làm bằng CPU và sách tiếp tục bằng CPU. CPU cũng hỏng thì là lỗi của câu. Bỏ card ba lần thì thôi tới lần mở sách sau.
- Cài đặt > Giọng đọc ghi đang tạo giọng bằng gì, và vì sao không dùng card.

```
zbook --voice-bench                # đóng app trước; đo CPU 1, 2, 3 tiến trình và từng card, ghi logs/voice-bench.txt
ZBOOK_VOICE_DEVICE=cpu zbook       # không dùng card. Hoặc chỉ định: gpu0, gpu1+cpu
```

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
- Bộ căn chữ hỏng ở quãng nghỉ dài, nên căn từng câu. Nó báo hơi sớm: từ đầu câu sớm trung vị 10 ms, tối đa 40 ms (đo trên 1.016 câu của VieNeu). Mắt không nhận ra nên không bù.
- Thứ tự đọc có thể khác thứ tự chữ trong file. Nối dãy câu theo vị trí trong dãy, đừng so số ký tự.
- Việc xuất ghim giọng từ lúc bắt đầu. Khóa của tiếng tính theo giọng, nên đổi giọng giữa chừng mà không ghim thì cuối cùng không tìm lại được tiếng đã tạo.
- Bộ nén AAC (Fraunhofer FDK) nằm trong binary: gói cài phải kèm `packaging/licenses/fdk-aac.txt`.
- `libaudiocpp` tự cắt chữ dài quá `text_chunk_size` rồi chèn 0,3 giây im lặng. Nó ghi là 200 ký tự nhưng đếm byte, và cắt ở dấu cách bất kỳ, nên giọng nghỉ giữa từ ghép ("đã dành | cho việc"), lần nào cũng đúng chỗ đó. App tự chia trước (`voice/cut.rs`) và đặt ngưỡng của thư viện thật lớn. Nâng `audio.cpp` thì kiểm lại tùy chọn này.
- Bản int8 ONNX của VieNeu cần VNNI, Ryzen 4600H không có: dùng GGUF q8.
- Một số PDF Việt lưu "ư" thành "ƣ". Đổi lại ở `script/page.rs`, không đổi chữ trong kho.
- Sách còn trang chờ OCR thì nghe được phần đã có chữ, nhưng không cho xuất: file sẽ thiếu trang mà không ai biết.

## 7. Đã kiểm và chưa kiểm

| Việc | Tình trạng |
|---|---|
| Lọc và tách câu bằng Rust so với bản nghiên cứu | Đạt trên máy build: khớp 159 đến 160 trên 160 câu |
| Chương 1 của một giáo trình 46 trang, 1.016 câu, 95 phút tiếng | Đạt trên máy build: không câu nào hỏng, file `.m4b` giải nén không lỗi |
| Đọc đúng chữ | Nhận dạng ngược 170 câu của chương đó bằng máy: lệch 3,0% số từ, gần hết là số mục ("1.1.3" thành "một chấm một chấm ba"). Chưa có người nghe hết |
| Nghỉ giữa từ ghép (29/12) | Đạt trên máy build: tạo lại 101 câu dài hay từng lỗi, chỗ lặng giữa từ ghép từ 10 còn 1 (0,14 giây, do model). Cả chương chỉ 4 chỗ lấy hơi không có dấu câu, đều trước từ nối. Máy nghe lại 31 câu: không rơi chữ. Chờ Keishi nghe |
| Tốc độ | Trên 4 nhân Xeon, máy cho thuê nên dao động: 1,6 đến 2,65 lần thời gian thực khi có căn chữ, 2,3 đến 2,5 lần khi xuất. Cùng một lượt đo, bỏ căn chữ nhanh thêm khoảng 40%. Chờ đo trên Ryzen 4600H |
| Card đồ họa | Tốc độ và VRAM đo trên máy Keishi, bảng ở mục 3. Tự chọn card, lùi về CPU: test với card giả và chạy thật qua Vulkan giả lập. Chờ Keishi: nghe tiếng do GTX 1650 Ti tạo, và xuất lúc AI đang nạp |
| Nghe, tô từ, hết sách, xuất, đọc thử, cài đặt trong app thật | Đạt trên máy build (Xvfb, loa giả). Chờ Keishi thử trên Fedora |
| Tai nghe Bluetooth, rút loa lúc đang nghe, sách tiếng Anh dài, trang quét thật | Chưa kiểm |
| Windows | Thư viện dựng bằng MinGW, chạy được model bằng CPU trong Wine trên máy build (2,9 lần thời gian thực với 4 luồng), kể cả khi thư mục dữ liệu có dấu. Chờ Keishi: nghe thử, card đồ họa và loa trên Windows thật |

## 8. Chưa làm

Hẹn giờ tắt, phím media và MPRIS, dòng "đang nghe" ở sidebar, bù trễ tai nghe Bluetooth, tốc độ riêng cho từng sách, "Nghe từ đây" ở menu chuột phải, "Đọc phần này" cho phần bị bỏ qua, kéo trên thanh thời gian, chọn chỗ lưu model.

Đã biết và để lại: trang OCR không ra chữ nào thì bị bỏ khỏi file xuất mà chỉ thấy ở danh sách trang lỗi của OCR; tải gói tô từ lúc đang mở trình nghe thì phải đóng mở lại mới có tác dụng; thoát app ngay lúc đang xóa gói giọng có thể chờ vài giây.
