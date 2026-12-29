# 09. Kế hoạch build theo mốc

Dành cho phiên Claude Code build app. Thứ tự và nội dung mốc theo `07-architecture.md` mục 13; file này thêm việc cần làm, mục cần đọc, tiêu chí để kết thúc và chỗ phải dừng.

**Trạng thái tiêu chí:** `đạt` (đã đo hoặc test xanh, ghi số), `chờ đo` (cần máy Keishi), `chưa đạt`. Ghi vào `STATUS.md`. Chỉ `chưa đạt` mới chặn mốc sau.

**Nền tảng.** Linux là môi trường chính của Keishi (Fedora, GNOME, fcitx5-unikey), Windows có dùng (Keishi, 24/12/2026). Fedora từ bản 43 bỏ phiên X11 của GNOME, nên **chỉ nhắm Wayland**. Gõ tiếng Việt qua X11 với GPUI đang hỏng, không hỗ trợ (`07` mục 11.4).
- Mỗi tiêu chí xong trên **Linux** trước. Đó là điều kiện để qua mốc.
- Windows: từ M0, CI phải build và chạy test lõi trên `windows-latest`. Phần giao diện, gõ thật và số đo trên Windows gom vào M8, không chặn mốc trước.
- Mã riêng từng hệ nằm trong crate `zbook-platform` (`07` mục 2.3), không rải `cfg` ở nơi khác.

**Ba cổng cần Keishi**

| Cổng | Khi nào | Keishi làm gì | Trong lúc chờ |
|---|---|---|---|
| **G1** | Cuối M0 | Gõ thử tiếng Việt trên Fedora khoảng 5 phút theo `m0-checklist.md`. Windows thử sau | Làm tiếp mọi mốc. Cổng này không chặn nữa, vì phần tự động của S1 đã đạt |
| **G2** | Cuối M4 | Dùng app với PDF thật vài ngày; đưa vài giáo trình cũ và bản scan để kiểm N5, N24 | Làm M5, rồi M6 nếu vẫn chờ |
| **G3** | Cuối M7 | Dùng Hỏi và Kiểm tra ý hiểu trên tài liệu đang học; xem các cặp bài mà bộ eval chấm sai | Làm M8 |

Dừng thêm khi: S1 hỏng ở cả hai ô sau 3 vòng sửa (hỏi về Tauri); cần bỏ hay hạ một tính năng MVP. Riêng N13 không đạt thì không dừng: làm đường lùi và báo Keishi ở G3.

---

## M0. Thử rủi ro

Đọc: `07` mục 13 (M0), 2.3, 8.1, 9.1 đến 9.3, 11.1, 11.4; `prototypes/linux-ime-gpui/README.md`; `prototypes/editor-gpui030/README.md`; `04` mục 7, 8.

- [ ] `rust-toolchain.toml`, workspace, CI: job chính `ubuntu-24.04` build, test và mở được một cửa sổ GPUI trống trong Xvfb; job `windows-latest` build và test lõi.
- [ ] Fork `zorite-editor`, `zorite-markdown`, `gpui-bidi` vào `vendor/`, rồi áp hai bản vá ở `prototypes/linux-ime-gpui/` (editor, và `gpui_platform_linux` qua `[patch.crates-io]`). 97/97 test của editor xanh.
- [ ] `xtask fetch-runtime` theo bảng dưới, kiểm SHA-256.
- [ ] `spikes`: hai ô nhập, câu mẫu, tự so kết quả, ghi nhật ký sự kiện bộ gõ. Có bản Linux chạy ngay; bản Windows cùng mã nguồn.
- [ ] **Phép thử gõ tự động chạy trong CI Ubuntu**, mỗi lần đổi editor hay nâng GPUI: GNOME Shell không màn hình, fcitx5-unikey thật, 200 câu, đổi cửa sổ khi đang ghép dấu, Undo. Script và bản đã chạy đạt: `prototypes/linux-ime-gpui/`. Đường dẫn trong đó là máy thử, cần chỉnh.
- [ ] Ô nhập của `gpui-kit` cũng chạy qua phép thử đó, vì ô tìm kiếm và ô Hỏi dùng nó.
- [ ] `xtask m0` đo S2, S3, S4 và ghi JSON.
- [ ] **G1.** Kết quả vào `docs/spikes.md`, kèm quyết định theo bảng S1 ở `07` mục 13.

**Xong khi:** hai bản vá đã áp và phép thử gõ xanh trong CI; S2 đến S4 có số đo trên Linux của Keishi (hoặc `chờ đo`). Gõ tay trên Fedora và S1 trên Windows ghi `chờ đo`. Tốc độ đọc prompt dưới 340 token/giây với Bolt (model mặc định) hoặc 280 với Bonsai thì áp các bước giảm ở `07` mục 9.9 trước M6.

| Gói | Nguồn đã kiểm là tải được ngày 24/12/2026 | SHA-256 |
|---|---|---|
| **Linux:** llama.cpp b12939, Vulkan | `github.com/ggml-org/llama.cpp/releases/download/b12939/llama-b12939-bin-ubuntu-vulkan-x64.tar.gz` (36 MB) | `059d59e6debfc0888d2784d99413688fc5d7f2cbf1f51077b2523f9264d8a447` |
| **Linux:** llama.cpp b12939, CUDA 12.8 | `…/llama-b12939-bin-ubuntu-cuda-12.8-x64.tar.gz` (230 MB) và `…/cudart-llama-b12939-bin-ubuntu-cuda-12.8-x64.tar.gz` (594 MB) | Tính lúc tải lần đầu rồi ghim |
| **Linux:** PDFium 8230 | `github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8230/pdfium-linux-x64.tgz` | `c6574db9540041abed514ec5ab51a764a281b9c36bee764b81397ac39ead63a8` |
| **Linux:** Tesseract | Gói của bản phân phối. Fedora: `tesseract`, `tesseract-langpack-vie`. Ubuntu 24.04: `tesseract-ocr` 5.3.4, đúng bản đã đo ở `04`; bản trên Fedora mới hơn nên đo lại N5 | Theo trình quản lý gói |
| **Windows:** llama.cpp b12939, Vulkan | `github.com/ggml-org/llama.cpp/releases/download/b12939/llama-b12939-bin-win-vulkan-x64.zip` (38 MB) | `c12b1deb323c3ec7158d6c16184fcd701b7da2ec5ad1c7d929c50931d3c14edf` |
| **Windows:** llama.cpp b12939, CUDA 12.4 | `…/llama-b12939-bin-win-cuda-12.4-x64.zip` (375 MB) và `…/cudart-llama-bin-win-cuda-12.4-x64.zip` (391 MB) | Tính lúc tải lần đầu rồi ghim |
| **Windows:** PDFium 8230 | `github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8230/pdfium-win-x64.tgz` | `87e9e231c61305fb571cd18e2fa19f9d95a2f3604bd2214a82153da9bfaebdfa` |
| **Windows:** Tesseract 5.5.6 | `github.com/tesseract-ocr/tesseract/releases/download/5.5.6/tesseract-ocr-w64-setup-5.5.6.20261219.exe` | `094084a2c183be3b2d834ae5e15a942ebb85695ea164b1364e50d650c931d7e8` |
| Cả hai: dữ liệu `vie`, `eng` | `raw.githubusercontent.com/tesseract-ocr/tessdata_fast/main/{vie,eng}.traineddata` | `vie` `79df64caf7bcfb2a27df5042ecb6121e196eada34da774956995747636d5bfa1`<br>`eng` `7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2` |

Trên Linux: bản Vulkan của llama.cpp cần glibc từ 2.34 và `libssl3`; đã chạy `llama-server --version` trên Ubuntu 24.04, chưa chạy với GPU. Máy thiếu Tesseract hoặc gói `vie` thì app nói rõ lệnh cần cài, đọc và ghi chú vẫn chạy.

Trên Windows, `packaging/windows/package.sh` giải nén bộ cài Tesseract bằng 7-Zip, lấy `tesseract.exe` cùng các DLL nó cần và đặt vào `runtime/tesseract/`. Số đo OCR ở `04` là của bản 5.3.4, nên đo lại N5 với bản này khi làm M8. Kiểm `pdfium-render` 0.9.8 nhận PDFium 8230; không được thì lùi về bản mà crate đó ghi hỗ trợ.

## M1. Nền và khung app

Đọc: `07` mục 2, 3, 4, 10; `06` mục 4 đến 6; `ui/library.md`; `02` mục 3, 5. Hình: `design/screens/frame/`, `library/`, `kit/`.

- [ ] `zbook-core`: `ids`, `text::normalize`, `workspace`, `anchor`, `tuning`. Chốt chữ ký công khai của mọi crate rồi mới tách nhánh song song.
- [ ] `zbook-store`: hai DB, migration, `reconcile`, sao lưu, `project.json`.
- [ ] Khung: thanh tiêu đề, sidebar 2 nhóm, dải tab, 2 pane, vạch chia, kéo thả theo `design/src/prototype.py`.
- [ ] Trang tổng quan, tạo và gỡ project, `Ctrl+P`, bảng lệnh, cài đặt giao diện, theme sáng và tối.

**Xong khi:** N8 bằng `proptest`; khung khớp `design/screens/frame/` ở 1440×900 và 1100×700; mọi thao tác kéo thả có lệnh bàn phím; CI kiểm lõi không dính `gpui`.

## M2. Nhập và đọc PDF

Đọc: `07` mục 5.1, 7; `05` mục 4.2; `ui/pdf.md`. Hình: `pdf/`.

- [ ] Worker, băm, thêm nhiều file, trạng thái thiếu file, mật khẩu, hỏng.
- [ ] `PdfView`: cuộn, zoom, mảnh ảnh, cache, màu trang, mục lục, lịch sử vị trí, chip "Quay lại".
- [ ] Chọn chữ bằng chuột và bàn phím, thanh bôi đen (nút AI ẩn cho tới M6), highlight 4 màu.
- [ ] `xtask gen-corpus` và `xtask bench` cho N1 đến N3.

**Xong khi:** N1, N2, N3 đo được trên máy build và chờ đo trên Linux của Keishi; N11; giết worker giữa chừng không ảnh hưởng app; trang bị OCR quá giờ vẫn đọc được.

## M3. OCR và tìm kiếm

Đọc: `07` mục 5.2 đến 5.4, 6; `05` mục 4.3; `ui/search.md`; `ui/system.md` mục 3. Hình: `search/`, `system/Job*`.

- [ ] Engine OCR nằm sau một trait trả chữ kèm tọa độ từng từ. M3 chỉ làm Tesseract. Lượt đọc lại bằng GPU (`10-ocr.md` mục 4.5) là sau M3, không thuộc mốc này.
- [ ] Phát hiện trang cần OCR và lớp chữ hỏng, hàng đợi ưu tiên, số trang cùng lúc theo nguồn điện và AI (`07` mục 5.2, 5.3), tạm dừng nhớ qua lần mở sau.
- [ ] Chỉ mục, ba bước tìm, đoạn trích, tô sáng, `Ctrl+F`, tìm mọi project.
- [ ] Trung tâm việc nền, dựng lại chỉ mục khi hỏng.

**Xong khi:** N4, N6, N7 xanh; N5, N23, N24 có số trên bộ tự tạo và chờ đo trên tài liệu thật.

## M4. Tiến độ, hoàn thiện lát 1

Đọc: `05` mục 4.6; `07` mục 7.4; `ui/system.md` mục 2. Hình: `system/Progress*`, `Mark*`.

- [ ] `ReadTracker`, sidebar, dải cạnh thanh cuộn, tab Tiến độ, đánh dấu tay, "Đọc tiếp".
- [ ] Mọi trạng thái rỗng và lỗi ở bảng `05` mục 4.1, 4.2, 4.3.

**Xong khi:** chạy hết L1, L2, L7 chỉ bằng bàn phím; trang xem trước từ kết quả tìm không bị tính là đã đọc. **G2.**

## M5. Note

Bắt đầu được khi hai bản vá bộ gõ đã áp và phép thử gõ xanh trong CI. Đọc: `07` mục 3.5, 8; `05` mục 4.4; `ui/note.md`. Hình: `note/`.

- [ ] **Đường lưu trước, giao diện sau:** `NoteBuffer`, `io-drafts`, xung đột, và D1 đến D13 xanh trước khi viết `NoteView`.
- [ ] `NoteView` trên editor đã fork: ẩn cú pháp, menu `/`, công thức, callout "Từ AI", chip nguồn.
- [ ] Trích dẫn hai chiều, note kèm, dấu ở lề PDF, tìm trong note.
- [ ] Một agent không viết phần này đọc lại toàn bộ đường lưu và cố dựng chuỗi sự kiện làm mất chữ.

**Xong khi:** D1 đến D13, N9, N10; L3; 200 câu gõ tự động của N20 xanh trên Linux qua fcitx5. Phần gõ tay của N20 chờ Keishi, gộp vào G2 hoặc G3.

## M6. AI nền và Hỏi

Đọc: `05` mục 4.5; `07` mục 9.1 đến 9.7, 9.9; `03`; `ui/ai.md`. Hình: `ai/`, `system/Set*`, `Model*`.

- [ ] Vòng đời `llama-server`, chọn file có sẵn trước rồi mới tới tải, bậc thang VRAM, mọi trạng thái model.
- [ ] `verify`, `gate`, `guide` là hàm thuần có test, viết trước khi nối model. Luồng chạy với `Scripted`.
- [ ] **Thử bước kiểm lộ đáp án sớm**, trước khi dựng giao diện Hỏi. Đây là chỗ yếu nhất đã biết: chưa có bước này thì Bolt để lộ 2 trong 6 câu (`03` mục 7.1). Bắt đầu từ prompt và bộ câu thử ở `ai-eval/`.
- [ ] Giải nghĩa, rồi Hỏi đủ 3 lượt, cổng mềm, Tóm tắt.
- [ ] `xtask eval`: soạn bộ câu theo `03` mục 7.2 bằng tài liệu tự viết hoặc đã hết bản quyền; để chỗ cho Keishi thêm tài liệu thật.
- [ ] **Đo N13 sớm** (`07` mục 13): chạy ba bước kiểm trên bộ 60 cặp với cả hai model, chưa cần giao diện.

**Xong khi:** N12, N17, N18 xanh; N14, N15, N16, N21 có bảng số cho cả hai model; tắt AI thì L1, L2, L3, L7 vẫn chạy.

## M7. Kiểm tra ý hiểu

Đọc: `05` mục AI-02; `07` mục 9.8; `01` mục 3A; `ui/ai.md`. Hình: `ai/Check*`, `K*`.

- [ ] Kiểm hai chiều, `verdict::headline` phủ mọi tổ hợp nhãn, hiện dần, "Sửa và kiểm lại", "Tôi không đồng ý".
- [ ] Bộ eval N13, N22 theo 6 loại bài. Báo cáo kèm từng cặp chấm sai, không chỉ tỉ lệ.
- [ ] Quyết định `paraphrase_judge` bằng số cho từng model. Model mặc định đã chốt là Bolt.

**Xong khi:** N13, N22 có số; L4, L5 chạy từ đầu tới cuối. Không đạt N13 thì phát hành ở đường lùi và nói rõ với Keishi. **G3.**

## M8. Đóng gói và Windows

- [ ] **Linux:** `.rpm` cho Fedora trước, rồi AppImage. Có file `.desktop` (`io.github.keishi4work.Zbook`) và đăng ký `zbook://`. Danh sách phụ thuộc ở `07` mục 13 (M8). Cài thử trên Fedora.
- [ ] **Windows:** chạy lại S1 bằng `SendInput` và gõ tay với Unikey; D1 đến D13 với cách ghi file của Windows; N1 đến N7, N16, N20, N23.
- [x] Bộ cài Windows theo người dùng, không cần admin, đăng ký `zbook://`. Dựng trên Linux: `packaging/windows/README.md`.
- [ ] Danh sách giấy phép bên thứ ba (đọc lại bản gốc của Bolt, Bonsai, font, Tesseract).
- [ ] Chạy lại N1 đến N24, ghi bảng cuối vào `STATUS.md`.

**Xong khi:** cài và gỡ sạch trên một tài khoản mới, Linux và Windows, dữ liệu người dùng còn nguyên sau khi gỡ.
