# 10. OCR local và OCR nền khi tạo project

Cập nhật 24/12/2026. Đề xuất của Claude, Keishi chưa duyệt. Bổ sung `04` mục 4 và `07` mục 5; chỗ khác nhau ở mục 6.
Ký hiệu: **[Đo]** tự đo trên máy cloud (4 nhân Xeon 2,1 GHz, không GPU); **[Hãng]** nhóm làm model công bố; **[Ước]** suy ra, chưa đo.

## 1. Kết luận

- **Lượt nhanh: giữ Tesseract `vie+eng` trên CPU cho mọi trang quét.** Trang in rõ sai dưới 0,5% ký tự với tiếng Việt, 0,3 đến 1,2% với tiếng Anh, và có sẵn hộp từng từ để tô sáng.
- **Lượt kỹ: thêm PaddleOCR-VL-1.8 (0,9B, Apache-2.0) chỉ cho trang quét kém.** Trên hai trang tiếng Việt giả lập quét xấu, tỉ lệ sai giảm từ 20,5% và 8,3% xuống dưới 0,7%; trên một trang báo quét thật từ 6,7% xuống 4,3%. Quá chậm để chạy cho mọi trang, nên không thay Tesseract.
- **Không dùng PP-OCRv6 cho tiếng Việt**: từ điển của nó thiếu 88 chữ có dấu ([issue 18254](https://github.com/PaddlePaddle/PaddleOCR/issues/18254)).
- **Cơ chế nền hiện có đúng hướng nhưng cần sửa 5 chỗ** (mục 4), đáng kể nhất là ngưỡng "OCR mờ" không bao giờ kích hoạt và 1 worker không kịp chỉ tiêu N23.

## 2. Đo trên trang thật và trang giả lập

CER là tỉ lệ sai ký tự. "Từ đúng" là phần từ của trang được đọc đúng cả dấu; "bỏ dấu" là phần tìm được khi search không dấu.

| Trang **[Đo]** | Tesseract: CER, từ đúng / bỏ dấu | PaddleOCR-VL-1.8 | LightOnOCR-3 0,8B | PP-OCRv6 small |
|---|---|---|---|---|
| Sách Việt, rõ hoặc quét khá (6 trang) | 0,2 đến 0,5%; 98-99 / 99-100 | 0,1%; 99,6 / 100 (1 trang) | chưa chạy | 9,5%; 57 / 62-69 (2 trang) |
| Sách Việt, quét xấu, phông Liberation Serif | **20,5%**; 70 / 76 | **0,6%**; 97 / 100 | 1,4%; 96 / 99 | 13,8%; 49 / 81 |
| Sách Việt, quét xấu, phông DejaVu Sans | **8,3%**; 94 / 99 | **0,7%**; 97 / 100 | chưa chạy | 14,1%; 44 / 84 |
| Anh, rõ hoặc quét khá (4 trang) | 0,3 đến 1,2%; 97-99 | chưa chạy | chưa chạy | 0,8%; 97-98 (2 trang) |
| Anh, quét xấu (2 trang) | 1,4 và 3,2%; 99 và 95 | 2,6%; 97 (trang 3,2%) | chưa chạy | 2,8%; 95 (trang 3,2%) |
| Báo Việt 1932, quét thật | 6,7%; 82 / 92 | **4,3%**; 88 / 97 | 5,2%; 86 / 95 | 73%, sai cả thứ tự cột; 36 / 79 |
| 4 trang báo quét thật khác | 8 đến 15%, một trang 69% do sai thứ tự cột; 64-80 / 86-91 | chưa chạy | chưa chạy | |
| Thời gian mỗi trang, CPU | 2 đến 4 giây, báo khổ lớn 10 đến 20 giây | 1,5 đến 2,5 phút | 1,7 đến 3 phút | 5 đến 11 giây |

Với tiếng Anh, Tesseract gần bằng model lớn kể cả khi quét xấu. Lợi ích của lượt kỹ nằm ở tiếng Việt.

Giới hạn của phép đo:
- Trang sách là giả lập (chữ in, nghiêng nhẹ, bóng gáy, hằn mặt sau, khoảng 120 dpi ở mức xấu). Trang báo là bản quét thật của [Phong Hóa và Phụ Nữ Tân Văn, 1929 đến 1936](https://huggingface.co/datasets/GiangLuu/historical-vietnamese-newspaper-ocr), khó hơn sách hiện đại. **Chưa có trang quét thật từ sách của Keishi.**
- Model lớn chỉ chạy được vài trang vì mỗi trang mất 1,5 đến 3 phút trên CPU, nên số của chúng là dấu hiệu, chưa phải thống kê.
- Thời gian của model lớn có lúc bị việc khác tranh CPU.

Hai điều cần nhớ khi dùng model lớn:
- **Nó sai theo kiểu khó thấy.** Tesseract sai ra chữ vô nghĩa; model lớn sai ra chữ có nghĩa. LightOnOCR-3 đọc "Không vẽ lại PDF" thành "Không về lại PDF"; PaddleOCR-VL đọc "cần thử thực tế" thành "căn thứ thực tế" **[Đo]**. [Nghiên cứu của Amazon](https://arxiv.org/pdf/2607.21617) cũng ghi nhận các model này đôi khi viết lại thay vì chép.
- Vì vậy chữ từ lượt kỹ dùng để **tìm và chọn**; ảnh trang gốc vẫn là thứ người dùng đọc.

## 3. Vì sao là PaddleOCR-VL-1.8

| Model | Tiếng Việt | Vị trí chữ | Ghi chú |
|---|---|---|---|
| **PaddleOCR-VL-1.8**, 0,9B, 12/2026 | **88,15** trên MDPBench **[Hãng]**; hãng ghi hỗ trợ | Theo dòng, lệnh `Spotting:` | Có GGUF chính thức (1,8 GB cả phần ảnh) |
| OvisOCR3 | 90,54 (số do nhóm PaddleOCR đo) | Chưa kiểm | Chưa thử; chưa kiểm có GGUF không |
| GLM-OCR, 0,9B | 71,20 (như trên) | Chưa kiểm | |
| LightOnOCR-3, 0,8B, 10/2026 | Thẻ model chỉ ghi tiếng Anh; đo được 1,4% sai trên trang xấu **[Đo]** | Theo khối | Nhẹ nhất (0,75 GB), GGUF do cộng đồng làm |
| Surya 2.5 | 63,6 **[Hãng]**, thang đo khác | Chưa kiểm | Trọng số không phải giấy phép mở hoàn toàn |

Nguồn MDPBench: [báo cáo PaddleOCR-VL-1.8](https://arxiv.org/pdf/2612.04209), bảng 17. Đây là điểm cả trang (chữ, bảng, công thức, thứ tự đọc), không phải tỉ lệ đúng ký tự. [Surya](https://www.datalab.to/blog/surya-2-5).

**Trên máy Keishi.** Một người dùng đo bản GGUF chính thức: [2 đến 15 giây mỗi trang trên GPU, 2,3 GB VRAM](https://github.com/moliri-app/transcribe/pull/40), không rõ loại GPU. Với GTX 4 GB mình ước 10 đến 20 giây mỗi trang **[Ước]**. Nó khó nằm chung 4 GB VRAM với Bolt E4B (Keishi đo khoảng 3,3 GB), nên phải thay phiên.

**Bù tọa độ [Đo].** Lấy chữ từ model lớn, lấy hộp từ Tesseract, khớp hai chuỗi từ theo thứ tự (bỏ dấu khi so):

| Trang | Từ có hộp khớp | Phải nội suy |
|---|---|---|
| Rõ | 100% | 0% |
| Quét xấu (Tesseract sai 20%) | 79% | 21% |

Phần phải nội suy: chia đều trong dòng do `Spotting:` trả về. Chạy qua llama.cpp, tọa độ dọc của dòng khớp trong 0,8% chiều cao trang, nhưng **mép trái lệch tới 8% bề ngang**, nên lấy mép ngang theo Tesseract hoặc theo mực trên ảnh. `llama-server` phải có cờ `--special`, nếu không các mã tọa độ bị nuốt mất.

## 4. OCR nền khi tạo project nhiều PDF

### 4.1 Bốn chặng

| Chặng | Việc | Người dùng được gì |
|---|---|---|
| 0 | Hiện tên file, vẽ trang đầu | Mở đọc ngay |
| 1 | **Trích chữ có sẵn của mọi file**, đồng thời đánh dấu trang cần OCR | Sách PDF có chữ tìm được trước, không phải đợi sách quét |
| 2 | Tesseract cho trang quét | Tìm được dần, xem thứ tự dưới |
| 3 | PaddleOCR-VL cho trang kém, khi máy rảnh | Trang mờ tìm đúng hơn |

**Thứ tự ở chặng 2:** trang đang xem và 5 trang kế chạy ngay, không đợi chặng 1; phần còn lại của file đang mở; **20 trang đầu của từng file khác** (thường có mục lục); rồi phần còn lại. Bước in đậm là mới: tìm một thuật ngữ sẽ sớm chỉ ra cuốn nào có nó.

### 4.2 Số trang chạy cùng lúc

Tesseract, trang sách kín chữ **[Đo]**:

| Cùng lúc | Giây mỗi trang | 300 trang | 1.800 trang (6 sách quét) |
|---|---|---|---|
| 1 | 2,46 | 12 phút | 74 phút |
| 2 | 1,13 | 6 phút | 34 phút |
| 4 | 0,66 | 3 phút | 20 phút |

Với 1 worker, N23 (300 trang trong 10 phút) không đạt trên máy cloud. Đề xuất cho Ryzen 5 4600H (6 nhân):

| Lúc | Số trang cùng lúc |
|---|---|
| Cắm điện, AI không chạy | 3; lên 4 khi 30 giây không thao tác |
| Dùng pin | 1 |
| AI đang trả lời | 0, chạy tiếp sau 2 giây |
| Người dùng tạm dừng | 0 |

Trên Linux chạy với `SCHED_IDLE` để nhường CPU cho giao diện; cuộn trang vẫn phải đạt N3, chưa đo. Giữ `OMP_THREAD_LIMIT=1`: khi quên cờ này lúc máy đang bận, một trang chạy quá 2 phút **[Đo]**.

### 4.3 Trang nào cần OCR

Thêm vào `07` mục 5.2:
1. **Trang chữ đã chuyển thành nét vẽ** không có chữ, không có ảnh, nên luật hiện tại coi là trang trắng và bỏ qua mãi mãi. Vẽ trang ở 50 dpi; có mực trên 0,5% diện tích thì cần OCR.
2. **Trang quét có dấu tên phần mềm hoặc số trang** vượt mức 20 ký tự và bị coi là có chữ. Ảnh phủ trên 50% trang và dưới 200 ký tự thì vẫn OCR.
3. Kiểm tỉ lệ âm tiết Việt hoặc từ Anh hợp lệ cho **mọi** trang có chữ, không chỉ trang chữ tàng hình. Trang toàn công thức hay bảng số có thể bị nhận nhầm, nên cần mẫu thử riêng.
4. Vẽ theo độ phân giải thật của ảnh nhúng, từ 200 đến 300 dpi. Phóng to 1,5 lần ảnh vốn thấp không giúp ở 5 trang đã thử **[Đo]**, nên bỏ hẳn lượt chạy lại ở 300 dpi.

Ba ngưỡng 0,5%, 50% và 200 ký tự là điểm khởi đầu, cần chỉnh trên sách thật. Giữ `vie+eng` cho mọi file: tách riêng từng ngôn ngữ chỉ nhanh hơn khoảng 12% và không chính xác hơn đáng kể **[Đo]**.

### 4.4 Ngưỡng chất lượng

Độ tin cậy trung bình của Tesseract trên 20 trang **[Đo]**:

| Sai ký tự | Độ tin cậy |
|---|---|
| dưới 1,5% | 92 đến 96 |
| 3 đến 9% | 88 đến 92 |
| 14 đến 15% | 86 đến 87 |
| trên 20% | 81 |

Ngưỡng 70 trong `07` không bắt được trang nào. Đề xuất: **dưới 91 thì vào hàng đợi lượt kỹ, dưới 85 thì hiện "OCR mờ"**. Để thành cấu hình và chỉnh lại trên sách thật.

### 4.5 Lượt kỹ dùng GPU

- Chạy khi: cắm điện, AI không dùng 10 phút, còn ít nhất 2,5 GB VRAM. Hoặc khi người dùng bấm "Nhận dạng kỹ lại" ở một trang.
- Người dùng mở AI thì tắt tiến trình OCR ngay để trả VRAM. Mất tối đa một trang đang làm dở.
- Bỏ kết quả và giữ bản Tesseract nếu: đụng trần số token, có cụm lặp lại nhiều lần, hoặc thiếu quá nửa số từ mà Tesseract chắc chắn (từ 90 trở lên).
- Model tải riêng, do người dùng bấm, đúng luật không tự kết nối mạng.

### 4.6 Tắt app giữa chừng

Cơ chế ở `07` đã đủ: mỗi trang ghi một lần, mở lại thì làm tiếp trang chưa xong. Chỉ cần ghi thêm trang đó do bộ đọc nào làm và ở lượt nào, để lượt kỹ cũng nối lại được và không chạy lại trang tốt.

## 5. Giao diện cho tầng OCR

```rust
pub trait OcrEngine: Send {
    fn id(&self) -> &'static str;                 // "tesseract-5", "paddleocr-vl-1.8"
    fn recognize(&mut self, img: &GrayPage) -> Result<OcrPage, OcrError>;
}
pub struct OcrPage { pub lines: Vec<OcrLine>, pub quality: Option<f32> }
pub struct OcrLine { pub text: String, pub bbox: Option<Rect>, pub words: Vec<OcrWord> } // words rỗng nếu engine không có
pub struct OcrWord { pub text: String, pub bbox: Rect, pub conf: Option<f32> }
```

`text.db`, bảng `page`: thêm `ocr_engine TEXT` và `ocr_pass INTEGER NOT NULL DEFAULT 0` (0 chưa, 1 nhanh, 2 kỹ). Hàm ghép chữ và hộp (mục 3) là hàm thuần, test được không cần model.

**Chia mốc:** M3 làm trait, Tesseract, mục 4.1 đến 4.4. Lượt kỹ là bước sau M3, chỉ làm khi đo trên máy Keishi đạt dưới 20 giây mỗi trang.

## 6. Khác với tài liệu cũ

| Chỗ | Cũ | Đề xuất |
|---|---|---|
| `07` 5.3 | Ngưỡng 70 | 91 cho lượt kỹ, 85 cho nhãn |
| `05` 4.2, `07` 5.3 | 1 trang mỗi lúc, 2 khi rảnh | Bảng 4.2 |
| `07` 5.3 | File khác theo thứ tự trong project | 20 trang đầu mỗi file trước |
| `07` 5.2 | Không chữ, không ảnh là trang trắng | Kiểm mực |
| `07` 5.3 | Chạy lại ở 300 dpi khi điểm thấp | Bỏ lượt chạy lại; vẽ thẳng theo ảnh nhúng, 200 đến 300 dpi |

## 7. Cần đo trên máy Keishi

1. 5 đến 10 trang quét thật từ sách Việt và Anh của Keishi: chạy lại bảng mục 2.
2. PaddleOCR-VL-1.8 trên GTX: giây mỗi trang, VRAM, thời gian đổi qua lại với Bolt.
3. Cuộn PDF khi 3 và 4 worker đang chạy (N3), và N23.

Script và kết quả thô: `ocr-eval/`.
