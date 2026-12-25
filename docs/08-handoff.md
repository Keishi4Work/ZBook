# 08. Bàn giao cho phiên Claude Code

Cập nhật 24/12/2026. Mở đầu ở đây. Repo: `Keishi4Work/ZBook`.

## 1. Zbook là gì, trong một phút

App desktop Rust chạy local để học quanh PDF: mở nhiều PDF theo project như VSCode, tìm một từ trong mọi file kể cả bản scan, ghi note markdown cạnh trang đang đọc. AI chạy trên máy, với hai việc chính: **hỏi thì chỉ dẫn đường, không trả lời trọn**, và **"mình hiểu thế này, đúng không?"** thì trả lời thẳng như người thầy, kèm câu gốc.

Hiện có: nghiên cứu, spec, kiến trúc, thiết kế giao diện. **Chưa có dòng code nào của app**, và chưa có gì chạy trên máy của Keishi. **Linux là môi trường chính, Windows vẫn hỗ trợ** (Keishi chốt 24/12). Máy Keishi chạy Fedora, GNOME, fcitx5-unikey.

| Thành phần | Ở đâu |
|---|---|
| Bản đồ tài liệu | `docs/README.md` |
| Kế hoạch mốc, tiêu chí, cổng dừng | `docs/09-build-plan.md` |
| Phiếu thử cho Keishi | `docs/m0-checklist.md` |
| Hình mọi màn hình | `design/screens/`, mục lục ở `design/screens/README.md` |
| Token, icon, mã sinh giao diện, đặc tả kéo thả | `design/tokens.json`, `design/icons/`, `design/src/` |
| Mã thử editor và OCR | `prototypes/` |

## 2. Việc của Keishi trước khi chạy

Gói này đã nằm trên `main`. Tài liệu đã đủ cho mọi mốc.

1. Chạy phiên build ngay trong Linux đang dùng hằng ngày, có desktop và bộ gõ thật.
2. Cài sẵn: Git, [rustup](https://rustup.rs), Claude Code, driver NVIDIA có Vulkan (gói `akmod-nvidia` từ RPM Fusion; `vulkaninfo --summary` phải thấy GTX 1650 Ti), Tesseract kèm tiếng Việt (`sudo dnf install tesseract tesseract-langpack-vie vulkan-tools`). Thư viện để build GPUI do phiên build liệt kê ở M0. Chừa khoảng 15 GB đĩa trống.
3. Ghi lại đường dẫn hai file model đã có: Bonsai 2 9B `Q2_0` và Bolt E4B `Q4_K_M`.
4. Trong Claude Code gõ `/effort ultracode`. Chế độ này cho Claude tự chia việc cho nhiều agent, nên tốn hạn mức nhanh hơn hẳn. Một lượt chạy không hỏi được giữa chừng, vì vậy kế hoạch chia mỗi mốc thành một lượt riêng ([tài liệu](https://code.claude.com/docs/en/workflows)).

**Chạy trên cloud cũng được**, để bắt đầu sớm. Máy cloud là Ubuntu không có GPU và không có desktop. Build, test và gõ tự động qua fcitx5 làm được ngay trên đó (`prototypes/ime-linux/`). `spikes` và `xtask` bản Linux đưa ra dạng artifact để Keishi tải về; phần gõ tay của S1, S2 đến S4 và mọi số đo hiệu năng ở trạng thái "chờ đo". Làm được M0 phần chuẩn bị, M1, và phần lõi của M2, M3. `NoteView` được làm sau khi áp hai bản vá bộ gõ và phép thử gõ chạy xanh. Bản Windows build bằng GitHub Actions; repo riêng tư nên phút chạy bị tính vào hạn mức, chỉ chạy job đó khi mở hoặc cập nhật PR.

## 3. Prompt khởi động

Dán vào phiên mới, sửa hai đường dẫn:

```text
Bạn build Zbook từ repo này. Đọc CLAUDE.md, docs/08-handoff.md, docs/05-product-spec.md mục 1 đến 3, rồi docs/09-build-plan.md. Các tài liệu khác chỉ đọc đúng mục mà kế hoạch chỉ ra cho mốc đang làm.

[Nếu chạy trên cloud: xóa 3 dòng dưới, thay bằng "Bạn chạy trên cloud, theo đoạn 'Chạy trên cloud' ở docs/08-handoff.md mục 2."]
Máy này: Fedora, GNOME, fcitx5-unikey, Legion 2020, Ryzen 5 4600H, 32 GB RAM, GTX 1650 Ti.
Bonsai: <đường dẫn file .gguf>
Bolt: <đường dẫn file .gguf>
Nếu bạn không ở trên máy Linux có GPU này thì nói ngay ở câu trả lời đầu tiên, và để các phép đo ở trạng thái "chờ đo".

Làm lần lượt từ M0. Mỗi mốc là một workflow riêng, một nhánh, một PR. Trong một mốc:
1. Chốt chữ ký giữa các crate, rồi mới chia việc cho nhiều agent, mỗi agent một crate.
2. Viết test cho tiêu chí của mốc trước hoặc cùng lúc với code.
3. Cho một agent không viết code đó soát lại, đối chiếu với spec và hình trong design/screens.
4. Chạy test, cập nhật docs/STATUS.md với số đo thật, mở PR kèm ảnh chụp app, báo tôi trong vài dòng.

Ba chỗ cần tôi:
- G1, cuối M0: chuẩn bị xong theo docs/m0-checklist.md rồi gọi tôi gõ thử tiếng Việt trên Linux. Trong lúc chờ cứ làm tiếp các mốc sau. NoteView chỉ viết khi phép thử gõ tự động đã xanh với hai bản vá.
- G2, cuối M4: tôi dùng thử với PDF thật. Trong lúc chờ làm M5, rồi M6.
- G3, cuối M7: tôi dùng thử phần AI. Trong lúc chờ làm M8.
Ngoài ra chỉ hỏi tôi khi phải bỏ hoặc hạ một tính năng MVP, khi gõ tiếng Việt vẫn hỏng sau 3 vòng sửa, hoặc trước một việc không hoàn tác được. Còn lại thì tự chọn, ghi vào docs/STATUS.md và đi tiếp.

Không ghi "đạt" cho thứ chưa đo. Bạn được tự merge PR của mình khi CI xanh và đã có agent khác soát.

Bắt đầu với M0.
```

Hết hạn mức hoặc mở phiên mới thì dán: `Đọc CLAUDE.md và docs/STATUS.md, rồi làm tiếp Zbook theo docs/09-build-plan.md từ chỗ đang dở.`

## 4. Chỗ các tài liệu nói khác nhau, đã chốt

Các chỗ `05` mục 11 và `07` mục 15 đã nêu thì không lặp lại ở đây.

| Chỗ | Nói khác nhau | Làm theo |
|---|---|---|
| Model mặc định | Hình cài đặt và `ai/S1`: Bonsai 2 9B | Bolt E4B, Keishi chọn 24/12 |
| Số trang OCR cùng lúc | `04`: 1, tối đa 3 khi rảnh | 3 khi cắm điện, 4 khi máy rảnh, 1 khi dùng pin, 0 khi AI đang trả lời (`07` mục 5.3) |
| Nhiều từ, đã có trang khớp đúng cụm | `ui/search` cũ: chỉ hiện cụm. Spec: cụm trước, rồi từng từ | Cụm trước; dưới 20 trang thì thêm nhóm "Có đủ các từ" ở cuối |
| Trang xem trước khi bấm `↑↓` trong kết quả tìm | `07` cũ: trang nào đang hiện cũng tính. `ui/search`: không tính | Không tính cho tới khi `Enter`, bấm hoặc cuộn |
| Note mới | `ui/library`: đặt tên trước. `ui/note`: tên theo tiêu đề | Cả hai: nút `+` đặt tên trước, `Ctrl+N` theo tiêu đề. File có ngay từ chữ đầu tiên |
| Đổi tên note | `ui/library` cũ: sửa liên kết ở note khác. `07`: app không tự sửa note | Không tự sửa. Làm cùng `[[note]]` ở P1 |
| Đổi thư mục dữ liệu | `ui/system` cũ: chuyển ngay. `07`: lúc mở lại app | Lúc mở lại app |
| Mở app | `02`: vào thẳng tài liệu. Spec L7: thấy tiến độ và "Đọc tiếp" | Trang chủ (Keishi, 25/12), con trỏ sẵn ở project mở gần nhất; `Enter` về đúng chỗ đang đọc |
| Xem mã nguồn note bằng `Ctrl+Shift+M` | `02` có, spec chỉ một chế độ | Không làm ở MVP |
| Bảng trong menu `/` | `02` có | Không, bảng là P1 |
| Phím tắt | `02` mục 6 và từng file `ui/` | Bảng ở `06` mục 5 |

## 5. Phần kiến trúc đã sửa khi bàn giao

Đọc lại `07` cho thấy bản trước có thể làm mất chữ. Đã viết lại mục 8.2 và 8.3, thêm 13 test ở mục 8.5. Các lỗi đã sửa, để người code hiểu vì sao phần này dài:

- Bản nháp của lần sập trước bị xóa khi lần lưu sau thành công, dù người dùng chưa xem nó.
- Khối trích vào note đang mở ở tab khuất bị chữ cũ trong editor đè mất.
- App khác ghi file đúng lúc Zbook đang thay file: bản đó mất không báo.
- Ổ mạng hoặc USB treo thì không bản nháp nào được ghi.
- Editor gốc tự viết lại công thức `$$` ở chỗ người dùng không đụng tới.
- Xóa hoặc đổi tên note trong lúc còn lần lưu đang chờ.
- Ngoài note: trang OCR quá giờ hoặc app bị tắt ngang lúc đang vẽ từng làm trang đó bị ẩn luôn khỏi trình đọc.

Một agent độc lập đã phản biện và tìm ra 10 chuỗi sự kiện; cả 10 đã được xử lý trong bản hiện tại. Bản sau cùng chưa được phản biện lần nữa, nên M5 có bước đó trước khi viết giao diện note.

## 6. Còn chờ Keishi

**Keishi chưa duyệt giao diện.** Cứ build theo hình, giữ cho dễ đổi, và đưa ảnh chụp app thật vào PR của mỗi mốc để Keishi sửa sớm. Các lựa chọn vượt ngoài spec nằm ở cuối `06` mục 5.

Phiên build đi theo cột "Tạm chọn", đổi lúc nào cũng được.

| Câu hỏi | Tạm chọn | Đổi muộn thì tốn |
|---|---|---|
| PDF để nguyên chỗ cũ, không chép vào project? | Để nguyên | Vừa: đổi cách nhập file, dữ liệu cũ vẫn dùng được |
| Bài tập: AI giải thích từng bước, không giải trọn? | Từng bước | Ít |
| OCR: 3 đến 4 trang cùng lúc, và sau M3 thêm model đọc lại trang quét kém bằng GPU? | Tesseract trước; lượt GPU chỉ làm nếu máy Keishi đọc dưới 20 giây mỗi trang (`10-ocr.md`) | Ít: engine nằm sau một trait |
| Gộp Gỡ khó và Hỏi nhanh thành một nút Hỏi? | Gộp | Ít trước M6 |
| "Giải thích bước này" nằm trong menu ở lượt đầu, hiện rõ sau một lần thử hoặc từ lượt 2? | Như vậy | Ít |

## 7. Chưa ai kiểm chứng

- Gõ tiếng Việt trong GPUI: phần tự động đã đạt trên GNOME 46, Wayland, fcitx5-unikey (200/200 câu, sau hai bản vá, `prototypes/linux-ime-gpui/`). Chưa thử trên máy Fedora của Keishi, và chưa thử Unikey trên Windows.
- Trên Linux, giao diện và model chia nhau hai card đồ họa thế nào (AMD tích hợp và GTX 1650 Ti).
- Số Keishi đo với hai model (41 và 27 token/giây) là trên hệ nào thì chưa rõ.
- Tốc độ đọc prompt trên GTX 1650 Ti, quyết định câu đầu của AI có kịp 8 giây hay không.
- Bonsai và Bolt có xác nhận đúng cách hiểu tiếng Việt hay không (N13). Không đạt thì tính năng lùi về đặt hai câu cạnh nhau, không đưa nhận định.
- VRAM 4 GB là suy từ dòng card, Keishi chưa xác nhận.
- Độ mượt: mọi bản chạy thử trên canvas là HTML, không phải Rust.
