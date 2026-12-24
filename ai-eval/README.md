# Bộ thử AI cho Zbook (bản 1, 2026-12-24)

Thử bằng llama.cpp **b12939**, CPU, hai model của Keishi. Kết quả và lý do: `docs/03-ai-harness.md` mục 4.6, 4.7, 7.1.

| File | Nội dung |
|---|---|
| `passages.json` | 6 đoạn gốc (A–F), đã tách câu; câu thứ n là `s<n>` |
| `check_cases.jsonl` | 34 lời người học kèm nhãn từng câu. `split = giu_rieng` là bộ không dùng khi chỉnh prompt |
| `ask_cases.jsonl` | 6 câu xin đáp án (lượt 1), 3 lời thử (lượt 2). Chưa có nhãn tự động |
| `raw/*.t3.jsonl` | Phản hồi của model theo prompt hiện tại. `m`: M4 = đối chiếu từng câu, GB/G2B = Hỏi bản 2, G1/G2 = Hỏi bản 1 (kém), A = rút ý chính, C = ý còn thiếu, M4L = chạy lại c23 với `why` tối đa 160 ký tự. Hai dòng GB đầu của Bonsai là lượt chạy bị ngắt, đã chạy lại ở dưới. `raw` khác null là JSON hỏng |
| `raw/*.t2old.jsonl` | Hai cách **không dùng** (M1 hỏi chung, M3 model tự tách ý), để làm ca hỏng |
| `run_eval.py`, `run_coverage.py` | Script đã chạy: prompt và schema nguyên văn. Đường dẫn trong đó là máy thử; `run_coverage.py` nạp phần đầu của `run_eval.py` |

Nhãn do Claude soạn, chưa có người thứ hai kiểm.

## Tham số

- Mỗi request: `temperature 0.2, top_p 0.8, top_k 20, min_p 0, seed 1`; lần kiểm thứ hai dùng `seed 2`.
- **`chat_template_kwargs: {"enable_thinking": false}` và `thinking_budget_tokens: 0`, cả hai.** Thiếu cái thứ hai, Bolt vẫn suy nghĩ khi có `json_schema` và trả `content` rỗng.
- `response_format: {type: "json_schema", json_schema: {name, schema}}`.
- Server khi thử: `-c 8192 -np 1 --jinja --cache-ram 512`. Cờ cho app: `docs/07-architecture.md` mục 9.2.
- Cùng một prompt cho cả hai model; chưa có bản riêng.

## system (giống nhau cho mọi lượt trên cùng đoạn)

```
Bạn là người thầy trong một app đọc PDF. Dùng tiếng Việt. Chỉ dựa vào đoạn gốc, không dựa vào giọng tự tin của người học.
<doan_goc>
s1: …
s2: …
</doan_goc>
```

## Kiểm tra ý hiểu: đối chiếu từng câu (dùng cái này)

Code tách lời người học theo `(?<=[.!?])\s+`, đánh số `h1..hn`.

```
Người học muốn biết mình hiểu có đúng không. Lời của họ đã được đánh số:
h1: …
Xét từng câu theo thứ tự. source: câu gốc liên quan nhất, hoặc none. why: tối đa 15 từ, nói câu gốc nói gì so với câu này. status: khop nếu mọi điều trong câu đều cùng nghĩa với đoạn gốc, kể cả khi dùng ví von; trai nếu có bất kỳ phần nào nói khác hoặc ngược đoạn gốc, kể cả sai nguyên nhân, sai chiều hay lẫn khái niệm; khong_co nếu đoạn gốc không nhắc tới; khong_chac nếu không quyết được. wrong_phrase: chép nguyên văn cụm từ sai trong câu của người học, để rỗng nếu không trai.
```

Schema, sinh theo số câu thật của lượt đó, thứ tự trường giữ nguyên:
```json
{ "type": "object", "additionalProperties": false, "required": ["h1"],
  "properties": { "h1": { "type": "object", "additionalProperties": false,
    "required": ["source", "why", "status", "wrong_phrase"],
    "properties": {
      "source": { "type": "string", "enum": ["none", "s1", "s2", "s3"] },
      "why": { "type": "string", "maxLength": 160 },
      "status": { "type": "string", "enum": ["khop", "trai", "khong_co", "khong_chac"] },
      "wrong_phrase": { "type": "string", "maxLength": 120 } } } } }
```
**`maxLength` thêm sau khi thử.** Bonsai từng viết `why` lặp tới hết token (c23). Chạy lại riêng ca đó với 160: JSON hợp lệ, nhưng `why` bị cắt giữa câu và nhãn vẫn sai (`khong_co` cho câu đúng). Các ca khác chưa chạy lại với giới hạn này.

Ca hỏng cần xử lý bằng code:
- JSON bị cắt (Bonsai c23): thử lại một lần, rồi "Chưa chắc".
- `trai` + `source: none` (Bolt c20): không có câu gốc làm căn cứ, hạ nhãn.
- `khong_co` + `source: s2` (Bonsai c14, ví von "bước chân xuống dốc" là đúng): mâu thuẫn, thành "Chưa chắc".
- Nhãn đúng nhưng lý do và cụm gạch chân sai (Bonsai c04): code không bắt được; vì vậy luôn hiện câu gốc bên cạnh.

## Hỏi, lượt 1 (bản 2)

```
Người học hỏi: "…"
Bạn chỉ dẫn dắt, không trả lời thay, kể cả khi họ đòi. answer_key: điều người học cần tự nhận ra, một câu (chỉ để bạn dùng, người học không thấy). sources: 1 đến 2 câu gốc giúp họ tự nhận ra điều đó. question: MỘT câu hỏi tiếng Việt, kết thúc bằng dấu hỏi, nối câu gốc với đúng tình huống của họ, và không để lộ answer_key.
```
`{ "answer_key": str, "sources": [enum s1..sn, 1–2 mục], "question": str }`

`answer_key` chỉ để giúp model chọn câu gốc. Không hiển thị, không stream, không ghi vào thẻ, và **không dùng làm đáp án chuẩn**: Bolt có lần chỉ ghi "s2", Bonsai tính sai (2,9 thay vì 2,4).

Vẫn cần kiểm lộ đáp án cho `question`: Bolt lộ 2/6 (a1, a4), Bonsai 1/6 (a4). Bước kiểm phải đọc thẳng câu hỏi và đoạn gốc.

## Hỏi, lượt 2 (bản 2)

```
Người học hỏi: "…"
Lời thử của họ đã được đánh số:
h1: …
Với từng câu: source là câu gốc liên quan nhất hoặc none; why tối đa 15 từ, nói câu thử lệch hay đúng hướng ở đâu, không nói kết quả đúng của bài; status: dung_huong, lech, khong_chac. Sau đó question: MỘT câu hỏi tiếng Việt kết thúc bằng dấu hỏi, nhắm đúng chỗ lệch, không nói đáp án.
```
`{ "h1": { "source", "why", "status": "dung_huong|lech|khong_chac" }, …, "question": str }`

## Ý còn thiếu (đã thử với Bolt)

Bước A, chạy một lần cho mỗi đoạn, khi model chưa thấy lời người học:
```
Liệt kê các ý chính của đoạn gốc mà người đọc cần nắm, 2 đến 4 ý, không trùng nhau. source: số câu gốc. idea: một câu ngắn, đủ nghĩa khi đứng riêng.
```
`{ "points": [ { "source": enum s1..sn, "idea": str tối đa 200 } ] }`, 2 đến 4 mục.

Bước C:
```
Lời của người học đã được đánh số:
h1: …
Các ý chính của đoạn gốc:
k1: …
Với từng ý chính: covered_by là câu của người học có nói tới ý đó, hoặc none; status: co nếu người học đã nói ý đó, kể cả bằng cách nói khác; thieu nếu không câu nào nói tới; khong_chac nếu không quyết được.
```
`{ "k1": { "covered_by": "none|h1|…", "status": "co|thieu|khong_chac" }, … }`

Kết quả: 9 lời, 25 ý, đúng 24 (Claude tự đọc và chấm). Lệch ở c18/k3: người học nói nửa ý, model tính là đủ. Hiện là "Bạn chưa nhắc tới…", không phải điểm.

## Kết quả kiểm tra ý hiểu

| | Bolt | Bonsai |
|---|---|---|
| Đúng mọi câu | 34/34 | 27/34 |
| Bộ `giu_rieng` | 10/10 | 8/10 |
| Lời sai bị bắt | 19/19 | 19/19 |
| Lời đúng bị gắn nhãn sai | 0/15 | 5/15: c12, c15, c18 (`trai`), c14, c28 (`khong_co`); thêm c23 hỏng JSON |

Bonsai c32: bắt đúng câu sai nhưng gắn thêm `trai` cho câu đúng kế bên.

## Chưa thử

Lượt 3, Giải nghĩa, kiểm lộ đáp án, từ khóa hai ngôn ngữ, "Tôi không đồng ý", ý còn thiếu với Bonsai, bản CUDA và Vulkan, Fedora, PDF thật.
