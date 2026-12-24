# Bộ thử OCR (2026-12-24)
gen.py tạo trang thử, bench.py chấm điểm (CER, từ đúng, từ bỏ dấu), q.py gọi PaddleOCR-VL và LightOnOCR-3 qua llama-server, al.py ghép chữ với hộp Tesseract, loc.py kiểm tọa độ của `Spotting:`.
res.jsonl: kết quả thô. Đường dẫn trong script là của máy thử. Bỏ qua các dòng `tess_norm*` (bước làm sạch ảnh viết sai) và `ppv6m_vi` (cắt dòng chưa xoay thẳng, không công bằng cho model).
