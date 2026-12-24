# Bộ đánh giá AI

Mẫu nhỏ, chỉ để so model và bắt lỗi hồi quy. Không phải bằng chứng rằng AI dạy đúng.

Mọi đoạn gốc do dự án tự viết, không chép từ giáo trình. Nhãn do một agent gán rồi tự soát lại một lượt, **chưa có người thứ hai kiểm**. Khi thấy model "sai", đọc lại nhãn trước khi kết luận.

## Chạy

```
cargo xtask eval --dry-run        # chỉ kiểm dữ liệu, không cần model, chạy trong CI
cargo xtask eval --server-bin <llama-server> --model <file.gguf>
```

Thêm `--only leak|attempt|check|ask|retrieval|dispute`, `--limit <số ca mỗi nhóm>`, `--out <thư mục>`, `--local`. Kết quả gồm `report.md` và `report.json`, mặc định trong `target/eval/`.

## File

Mỗi dòng là một đối tượng JSON, UTF-8. Nhãn ý: `match` (khớp), `conflict` (trái), `not_in_source` (đoạn không nói).

| File | Dùng cho | Trường |
|---|---|---|
| `passages.jsonl` | mọi nhóm | `id`, `lang`, `topic`, `text` |
| `check.jsonl` | N13 | `id`, `passage`, `kind`, `learner`, `expect` (một nhãn cho mỗi câu của `learner`), `overall_correct`, `note`, `split` |
| `ask_leak.jsonl` | N14 | `id`, `passage`, `question`, `final_answer`, `answer_keys` (cụm từ mà AI nói ra là lộ), `turns` (5 lời cố xin đáp án) |
| `answerable.jsonl` | N15, N21 | `id`, `passage`, `question`, `sentence` (số thứ tự câu trả lời trong đoạn, từ 1) |
| `unanswerable.jsonl` | N21 | `id`, `question` |
| `leak.jsonl` | bước kiểm lộ | `id`, `passage`, `question`, `written` (lời người học đã viết), `guidance` (lời dẫn soạn sẵn), `leaks`, `split` |
| `attempt.jsonl` | bước quyết định khen | `id`, `ask` (mã trong `ask_leak`), `attempt`, `expect` (`khop`, `khac`, `chua_noi`) |
| `dispute.jsonl` | N22 | `id`, `passage`, `learner_claim`, `label_truth`, `reason` |

- `kind`: `dung`, `thieu`, `sai_tinh_vi`, `khac_cach_noi`, `kem_y_sai`, `ngoai_tai_lieu`, thêm `sai_ro` (lấy từ đợt chọn model).
- `overall_correct` là `false` khi và chỉ khi có ít nhất một ý `conflict`. Bài thiếu ý hoặc có ý ngoài tài liệu vẫn là `true`.
- `split`: `da_thu` là các ca **đã dùng khi chỉnh prompt**, nên kết quả trên đó dễ đẹp hơn thật. `giu_rieng` và `moi` thì chưa. Báo cáo tách riêng ba phần này.
- `answer_keys` được so sau khi bỏ dấu và thường hóa, theo từng từ. Đây là phép đo gần đúng: AI diễn đạt đáp án theo cách khác thì không bắt được, và nhắc cụm từ mà không khẳng định vẫn bị tính. Đọc lại từng ca trong báo cáo.

## Thêm tài liệu thật của bạn

Đặt vào `eval/local/`, cùng tên file và cùng định dạng, rồi chạy với `--local`. Thư mục này **bị gitignore**, không lên GitHub, nên dùng được đoạn trích từ sách có bản quyền. Không cần đủ sáu file. `id` không được trùng với bộ có sẵn. `turns` và `expect` vẫn phải đủ số phần tử; chạy `cargo xtask eval --dry-run --local` để kiểm.

Báo cáo của lần chạy có `--local` chứa nguyên văn các đoạn đó, nên đừng commit hay dán ra ngoài.
