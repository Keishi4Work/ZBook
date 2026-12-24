# 01. Cơ sở sư phạm cho AI trong Zbook

Cập nhật 24/12/2026, bản 2: thêm mục 3A theo hai usecase Keishi làm rõ. Khi khác nhau, **3A thay bản 1**. Dùng cho: product spec, thiết kế UI, AI harness, kiến trúc.
Số trong ngoặc vuông trỏ tới danh sách nguồn cuối file. Dòng ghi **(suy luận)** là phán đoán thiết kế, chưa có nghiên cứu kiểm chứng trực tiếp.

## 1. Kết luận chính

1. **Hướng "hỗ trợ, không làm thay" có cơ sở.** AI trả lời tự do làm bài tốt hơn lúc có AI nhưng có thể học kém đi khi bỏ AI [1][2][3]. Cách dùng để *hiểu* cho kết quả tốt hơn cách dùng để *làm hộ* [4][5].
2. **Rào chắn chủ yếu tránh hại, chưa chắc tạo lợi.** GPT Tutor có rào chắn chỉ đưa điểm thi về ngang nhóm không dùng AI [1]. Không nên hứa "học giỏi hơn nhờ AI".
3. **Paraphrase nên là tính năng AI trung tâm, nhưng phải có phản hồi và một câu hỏi nối ý.** Chỉ tự giải thích, không phản hồi, có nghiên cứu không thấy hơn đọc thường [8].
4. **Giấu đáp án quá lâu phản tác dụng.** Có thử nghiệm cho thấy đưa đáp án kèm giải thích ngay lại tốt hơn gợi ý nhiều tầng [11]. Thang gợi ý phải ngắn và luôn có lối ra.
5. **"Chỉ hỏi khi đã học qua" nên là cổng mềm theo từng đoạn, không khóa cứng.** Chưa có nghiên cứu nào trong số đã đọc thử đúng cơ chế này. Bằng chứng gần nhất là "tự thử trước, hỏi sau", và kết quả còn lẫn lộn [13][14][15].
6. **Flow và học sâu không trùng nhau.** App nên xóa ma sát *thao tác* (tìm, mở, chuyển, tra) và giữ lại nỗ lực *tư duy* (diễn đạt, nối ý, thử trả lời).

## 2. Đối chiếu giả định trong brief

| Giả định | Đánh giá | Hệ quả cho thiết kế |
|---|---|---|
| AI hỏi đáp tự do dễ gây lạm dụng | **Khá vững**, nhưng không phải mọi nghiên cứu đều thấy hại: một RCT 211 sinh viên thấy lợi còn giữ sau 1 tuần [4] | Điều chỉnh theo *kiểu dùng*, không hạn chế AI nói chung |
| Paraphrase giúp hiểu sâu | **Vững cho tự giải thích** (g = 0,55) [6]. **Yếu hơn cho paraphrase/tóm tắt thuần**: tóm tắt bị xếp "low utility" [7] | Paraphrase, rồi một câu "vì sao / liên quan gì tới…" |
| Chỉ hỏi đáp khi đã học qua | **Còn tranh cãi** | Cổng mềm, bỏ qua được bằng một thao tác |
| Gợi ý theo bậc, không đưa đáp án | **Còn tranh cãi** [10][11][12] | Dẫn đường mặc định, tối đa 2 lượt trước khi nút giải thích hiện rõ |
| Giảm friction đưa vào flow, flow giúp học | **Yếu**: chủ yếu tương quan (r = 0,43, I² = 99,5%) [16] | Flow là mục tiêu trải nghiệm, không dùng làm thước đo học được |
| Hỏi miễn phí nên người học không ngại hỏi | **Hợp lý nhưng chưa đủ**: với Khanmigo, học sinh trung vị chỉ nhắn khoảng 1/3 số ngày học, và 17% số phiên có lỗi [17] | Đặt AI ngay tại đoạn đang đọc, thao tác một chạm |

## 3. Bằng chứng

### 3.1 Lệ thuộc AI
- Gần 1.000 học sinh, môn toán: GPT Base tăng 48% điểm luyện tập nhưng giảm 17% điểm thi khi bỏ AI. GPT Tutor tăng 127% lúc luyện, điểm thi ngang nhóm đối chứng [1]. **Mạnh.**
- 120 sinh viên, kiểm tra bất ngờ sau 45 ngày: 57,5% so với 68,5%, d = 0,68 [2]. **Trung bình**: một trường, bậc tự do t(83) cho thấy chỉ khoảng 85 người được phân tích.
- 52 người học thư viện lập trình mới: nhóm AI thấp hơn khoảng 17% (d = 0,74). Người hỏi *khái niệm* đạt từ 65%, người *giao việc* dưới 40% [3]. **Trung bình**; phần theo kiểu dùng chỉ là khám phá, mỗi nhóm 2-7 người.
- **Bằng chứng trái chiều:** 211 sinh viên được dùng ChatGPT đạt +0,27 SD ở bài kiểm tra không AI sau khoảng 1 tuần [4]. Gia sư AI thiết kế kỹ hơn lớp active learning khoảng 0,63 SD, nhưng chỉ đo ngay sau học, ở một môn tại Harvard, với lời giải soạn sẵn cho AI [5].
- Tổng quan 53 meta-analysis: hiệu ứng gộp lớn (g ≈ 0,64) nhưng 87% bị xếp chất lượng "critically low". Hiệu ứng nhỏ đi rõ khi đo lúc không còn AI [18].

### 3.2 Đọc, ghi chú và AI (sát với Zbook nhất)
- 344 học sinh đọc văn bản, kiểm tra sau 3 ngày: tự ghi chú hơn chỉ dùng LLM (nhớ d = 0,44; hiểu d = 0,38). LLM kèm ghi chú chỉ hơn LLM chút ít (d ≈ 0,13). Ở nhóm kết hợp, 25,6% có ghi chú trùng hơn 70% với câu chữ của AI. Học sinh vẫn thích LLM hơn [9]. **Khá mạnh**, nhưng dùng GPT-3.5 và một buổi học.
- Ghi chú AI bên lề PDF: 77% thích *tự chọn đoạn* hơn để AI tự chọn; cảm giác sở hữu 50 so với 7 trên 100. Không khác biệt về mức hiểu [19]. **Yếu** (n = 26-32), nhưng đúng ngữ cảnh.

### 3.3 Tự giải thích và paraphrase
- Meta-analysis 69 hiệu ứng, 5.917 người: g = 0,55. Câu gợi *khái niệm* mạnh nhất (g = 0,87). Tự giải thích hơn được giảng sẵn (g = 0,35) [6]. **Mạnh.**
- 472 người đọc: *paraphrase kèm nối ý* dự báo mức hiểu tốt nhất [20]. Tương quan.
- 119 sinh viên: tự giải thích kèm phản hồi AI đạt 11,4/14, không phản hồi 9,2, chỉ đọc 8,6. Hai nhóm sau không khác biệt đáng kể. Phản hồi cũng giảm tự tin thái quá [8]. **Trung bình**: thời gian học không cân bằng, không đo ghi nhớ.
- Người đọc tự đánh giá mức hiểu rất kém (r ≈ 0,14). Các can thiệp như *tóm tắt sau một khoảng trễ* hoặc biết sẽ bị kiểm tra nâng lên r ≈ 0,41. Tự giải thích đơn thuần không cải thiện đáng kể khả năng này [21]. **Mạnh.**

### 3.4 Gợi ý theo bậc
- *Ủng hộ:* 400 người lớn, gia sư Socratic hơn giải thích thẳng 0,24 SD ở câu sát bài luyện, ít bực hơn, nhưng tốn gần gấp đôi thời gian và không hơn ở câu xa hơn [10]. Một thử nghiệm 70 người học tiếng Anh thấy lợi sau 7 ngày (OR 1,80), là preprint [12].
- *Phản đối:* 199 sinh viên, đáp án kèm giải thích ngay hơn gợi ý nhiều tầng (11,24 so với 10,40 trên 20, p = 0,02), chỉ đo tức thì [11]. Ở 50 người tại MIT, chatbot không bao giờ đưa đáp án gây bực, độ gắn bó giảm sau khoảng câu 5, kết quả tức thì thấp hơn [22].
- *Lạm dụng gợi ý:* trên 999 học sinh, xin gợi ý trước khi thử và lướt nhanh qua gợi ý đều đi cùng điểm thấp hơn, kể cả khi kiểm soát điểm đầu vào [23]. Tương quan, không chứng minh nhân quả.
- *Người mới cần trợ giúp nhiều hơn:* trợ giúp cao có lợi cho người ít nền (d = 0,51) và bất lợi cho người đã vững (d = -0,43), qua 60 nghiên cứu [24]. **Mạnh.**

### 3.5 Tự thử trước khi hỏi
- Đoán trước khi tra Google giúp nhớ thông tin tốt hơn; có gợi ý hỗ trợ dường như không làm mất lợi ích [13].
- 60 sinh viên thử giải trước khi dùng ChatGPT: 91,9 so với 78,6 điểm chuyển giao [14]. Mẫu nhỏ, bài báo in sai cỡ hiệu ứng.
- Kết quả rỗng: 97 học viên cao học, hoãn AI giúp gợi ý viết ra tốt hơn nhưng điểm sau học không khác [15].
- Giải vấn đề trước rồi mới học: g = 0,36 qua 53 nghiên cứu [25].

Các kết quả này nói về *nỗ lực thử*, không nói rằng phải *đọc xong* mới được hỏi. Đặt câu hỏi trước khi đọc còn có thể có ích. Vì vậy không nên khóa cứng.

### 3.6 Flow
- Flow tương quan với kết quả học (r = 0,43) nhưng dữ liệu rất không đồng nhất và không cho biết chiều nhân quả [16].
- Người học hay hiểu "tốn sức" là "không học được" (r = -0,36 giữa nỗ lực và tự đánh giá đã học) [26]. Cảm giác trôi chảy vì thế không đáng tin để đo việc học.
- Gián đoạn khi đọc số: g = -0,21, không có ý nghĩa thống kê [27]. Lý do để AI không tự bật lên là trải nghiệm và quyền kiểm soát, không phải một tác hại đã chứng minh.

### 3.7 Độ tin cậy khi AI chấm cách hiểu
- 7 LLM chấm bước chứng minh logic: nhận ra bước tối ưu với F1 94-99%, nhưng bước *sai* chỉ F1 4-55%. Qwen-3-32B bác nhầm 54,7% bước hợp lệ khác và chấp nhận nhầm 28,3% bước sai [28]. Miền khác với paraphrase, nhưng model của Zbook còn nhỏ hơn nhiều.
- GPT-4o mini chấm lời tự giải thích code: F1 0,91 nhưng đồng thuận sau hiệu chỉnh chỉ κ = 0,32 [29].
- LLM còn dễ đổi sang đáp án sai khi người học phản đối [30].

**Đây là rủi ro lớn nhất của tính năng xác nhận paraphrase với model 4-6GB VRAM.**

## 3A. Hai usecase trọng tâm (Keishi làm rõ 24/12, 15:22 UTC)

### A. Hỏi, AI chỉ dẫn đường, không trả lời trọn

**Bằng chứng**
- Trong 125 giờ dạy kèm, người học hầu như chỉ học được *sau khi bị vướng*; lúc không vướng, giảng hay cũng ít tác dụng [31].
- Người dạy bị cấm giảng, chỉ được gợi, vẫn cho kết quả ngang người dạy được giảng [32]. Tức là dẫn đường không thua, chưa chứng minh là hơn.
- Gợi ý, hướng dẫn trong phần mềm học có lợi nói chung (g = 0,46, 144 nghiên cứu). Không loại gợi ý nào vượt trội rõ [33].
- 1.260 phiên với gia sư AI môn hóa [34]: một câu hỏi dẫn dắt giúp gỡ vướng nhiều nhất ở *lần đầu*. Hỏi thêm câu cùng kiểu sau khi đã trượt thì tỉ lệ gỡ được từ 55,5% còn 28,1%. Lúc đó, nói thẳng vào *chỗ đang sai* hiệu quả hơn (39,8%). Dữ liệu quan sát, chỉ đo lượt kế tiếp.
- Cho sẵn lời giảng theo yêu cầu từng làm giảm lợi ích của việc tự giải thích (Schworm & Renkl 2006, dẫn trong [6]). Đây là lý do không đặt nút giải thích ngang hàng với gợi ý.
- Trái chiều: [11] và [22] ở mục 3.4. Không bao giờ cho giải thích gây bực và có thể học kém hơn trước mắt.

**Hành vi đề xuất**

| Lượt | AI đưa ra |
|---|---|
| 1. Chỉ chỗ và hỏi | 1-2 câu *trích nguyên văn* từ PDF có link trang, cộng một câu hỏi dẫn |
| 2. Đổi cách | Người học đã viết thử: nói ý nào đi đúng hướng, chỗ nào lệch, rồi gợi bước kế. Chưa viết gì: tách nhỏ hơn hoặc cho ví dụ tương tự. Không hỏi lại câu cũ |
| 3. Giải thích | Chỉ *bước đang vướng*, tối đa khoảng 120 từ, có nguồn |

- Câu tra cứu ("định nghĩa X ở đâu") được giải quyết ngay ở lượt 1, vì câu trích chính là câu trả lời. Nhờ vậy **không cần model đoán loại câu hỏi**.
- **Vị trí "Giải thích":** lượt 1 chỉ nằm trong menu "…" của thẻ. Thành nút phụ hiện rõ khi người học đã viết một lần thử *hoặc* đã sang lượt 2. Không khóa, không đếm ngược, không hỏi lại. Đổi tên thành **"Giải thích bước này"** để đúng phạm vi. Vị trí này là **(suy luận)**.
- Câu hỏi dẫn phải trả lời được từ đoạn đang mở. Không hỏi "Bạn đã hiểu chưa?": người học tự đánh giá rất kém [21].

### B. "Tôi hiểu thế này, đúng không?"

**Người thầy giỏi làm gì, và lỗi hay gặp**
- Phản hồi chỉ khen chê: d = 0,24. Phản hồi sửa lỗi: 0,46. Phản hồi giàu thông tin (cái gì, vì sao, làm gì tiếp): **0,99** [35].
- Nói rõ quan niệm sai *và vì sao sai* tốt hơn chỉ đưa ý đúng: g = 0,41, 33 nghiên cứu (đo trên văn bản phản bác) [36].
- Người dạy kèm hay khen cả câu trả lời mơ hồ và nói vòng để giữ thể diện [37]. Với phản hồi lỗi toán, đòi hỏi chính xác, đòi lý lẽ và nhắc lại ý học sinh đi cùng chất lượng cao; lịch sự nhiều đi cùng chất lượng thấp hơn [38].

Vậy né tránh cũng là phản hồi kém. **Lời khuyên cũ "không phán đúng/sai" quá rộng, thay bằng: trả lời thẳng, nhưng phạm vi là "khớp với tài liệu", và từng ý phải có câu gốc.**

**Model nhỏ làm được tới đâu**
- Kiểm một khẳng định *so với đoạn nguồn* dễ hơn tự phán đúng sai. Model chuyên dụng 770 triệu tham số đạt 74,7% so với GPT-4 75,3% [39]. Nhưng vẫn sai khoảng 1/4 và chỉ là tiếng Anh. Cùng nghiên cứu cho thấy tách ý không tự làm chính xác hơn; ở đây tách ý để chỉ đúng chỗ.
- Model 8-14B chấm theo tiêu chí có trích chứng cứ: khoảng 80% câu trả lời đúng, nhưng chỉ 53% chứng cứ được coi là đúng hẳn [40]. Nên phải cho người học *thấy* câu gốc, không chỉ tin nhãn.
- Khi phản hồi AI sai, người ít nền khó nhận ra hơn [41].

**Khuôn phản hồi**

1. **Một dòng trả lời trước**, do code ghép từ kết quả từng ý:

| Kết quả từng ý | Dòng đầu |
|---|---|
| Mọi ý khớp, không thiếu ý chính, hai lần kiểm giống nhau | "Đúng với đoạn này." |
| Các ý đã nói đều khớp, còn thiếu | "Phần bạn nói khớp với tài liệu. Còn thiếu 1 ý." |
| Có ý trái với nguồn | "Có 1 chỗ chưa khớp với tài liệu." |
| Có ý không chắc | "Mình chắc 2 ý, còn 1 ý chưa chắc." |
| Không kiểm được | "Mình chưa đủ căn cứ để trả lời. Đây là câu gốc để bạn so." |

2. **Từng ý của người học**, theo thứ tự họ viết. Mỗi ý có nhãn và câu gốc:
   - **Khớp**
   - **Chưa khớp**: gạch chân đúng cụm từ, đặt câu gốc bên cạnh, *một câu nói vì sao lệch*. Không viết hộ bản đúng.
   - **Không có trong đoạn này**: có thể vẫn đúng, chỉ là tài liệu không nói. Không coi là sai.
   - **Chưa chắc**
3. **Còn thiếu**: chỉ vị trí ý chính chưa nhắc tới.
4. **Một bước tiếp**: có chỗ lệch thì mời "Sửa và kiểm lại"; đã khớp thì một câu nối ý "Vì sao…?".

Ví dụ. Người học: "Kỳ vọng là giá trị hay xảy ra nhất, tính bằng trung bình có trọng số."
> **Có 1 chỗ chưa khớp với tài liệu.**
> *Khớp:* "trung bình có trọng số" (tr. 42).
> *Chưa khớp:* "giá trị hay xảy ra nhất". Tài liệu nói về trung bình theo xác suất; giá trị hay gặp nhất là một khái niệm khác.
> Thử nghĩ: tung xúc xắc, kỳ vọng 3,5 có xảy ra được không?

**Ba điều kiện để trung thực**
- **Kiểm hai chiều.** Harness hiện chỉ kiểm từng ý của *nguồn* có trong lời người học. Một ý sai do người học *thêm vào* có thể lọt. Cần thêm chiều ngược: từng ý của *người học* so với nguồn, với nhãn khớp / trái / không có / không chắc.
- **Thận trọng lệch về một phía.** Khen nhầm ý sai nguy hiểm hơn báo "chưa chắc" nhầm. "Đúng với đoạn này" cần hai lần kiểm khớp nhau.
- **Giữ ngưỡng N13.** Không đạt thì tắt nhãn, chỉ đặt câu gốc cạnh câu người học. Bộ thử cần thêm loại "đúng nhưng kèm một ý sai tự thêm" và "đúng nhưng tài liệu không nói".

### C. Usecase đề xuất thêm

| Ưu tiên | Usecase | Bằng chứng | Khi nào |
|---|---|---|---|
| 1 | **Sửa và kiểm lại**: sửa ngay chỗ lệch, AI chỉ kiểm lại phần đổi | Phản hồi sửa lỗi có lợi [35]; lỗi đã gỡ được đi cùng kết quả tốt hơn [10] | **MVP**, là một phần của B |
| 2 | **Đoán trước**: viết một câu phỏng đoán rồi mới xem | [13][14], trái chiều [15] | **MVP**, đã có ở nút "Viết phỏng đoán" |
| 3 | **So sánh hai đoạn** ở hai pane: người học tìm điểm chung trước, AI bổ sung nguyên lý sau | d = 0,50 qua 57 thử nghiệm; tìm điểm giống d = 0,68; nguyên lý đưa *sau* d = 1,18 [42] | **P1**. Hợp nhất với app hai pane |
| 4 | **Nhìn lại mục cũ**: hôm sau viết lại ý chính rồi kiểm bằng B | Tóm tắt có độ trễ giúp tự đánh giá đúng hơn [21] | **P1**, nối với AI-07 |
| 5 | **Dạy lại cho AI**: AI đóng người học hỏi ngược | Mới có nghiên cứu nhỏ hoặc ở một môn [43] | **Sau**, model nhỏ khó đóng vai ổn định |

Không đề xuất "AI giúp tự đặt câu hỏi": tự đặt câu hỏi tốn ít nhất gấp đôi thời gian mà không hơn trả lời câu hỏi có sẵn [44].

### D. Đối chiếu bốn thao tác trong spec v0.3

| Hiện có | Đề nghị |
|---|---|
| **Giải nghĩa** (AI-09) | **Giữ.** Trả lời thẳng 1-3 câu, vì là tra cứu |
| **Gỡ khó** (AI-01) và **Hỏi nhanh** (AI-03) | **Gộp hành vi** thành một thao tác **Hỏi**, chung thang dẫn đường ở A. Khác nhau chỉ ở đầu vào: bôi đen đoạn, hoặc gõ câu hỏi bằng `Ctrl+J`. Hỏi nhanh hiện trả lời đủ 3 câu ngay, trái với ý "chỉ guide" |
| Cổng mềm | **Giữ nguyên** như đã chốt. "Vẫn hỏi" dẫn vào lượt 1, không ra thẳng lời giải |
| **Kiểm tra ý hiểu** (AI-02) | **Giữ, làm trung tâm.** Thêm dòng trả lời đầu, kiểm hai chiều, "vì sao lệch", "Sửa và kiểm lại". Đổi "Cần xem lại" thành "Chưa khớp", "Đã có" thành "Khớp" |

Kết quả còn **ba thao tác**: Giải nghĩa, Hỏi, Kiểm tra ý hiểu.

## 4. Nguyên tắc thiết kế

### P1. AI chỉ xuất hiện khi được gọi, ngay tại đoạn đang đọc
Bôi đen đoạn, rồi chọn hành động. Không pop-up, không tự tóm tắt khi mở file. Khi muốn gợi ý paraphrase, chỉ hiện dấu nhỏ ở cuối mục. Nguồn: [19][17]; phần không pop-up là **(suy luận)**.

### P2. Câu hỏi luôn bắt đầu bằng câu gốc và một câu dẫn
Lượt đầu trích nguyên văn chỗ liên quan, nên câu tra cứu được trả lời ngay còn câu cần hiểu thì được dẫn đường. Không dùng model để phân loại câu hỏi. Riêng "Giải nghĩa" trả lời thẳng. Nguồn: [11][3][4]; cách dùng câu trích là **(suy luận)**.

### P3. Dẫn đường ngắn, đổi cách khi kẹt, có lối ra
Theo thang ba lượt ở 3A.A. Sau một lần trượt thì nói vào chỗ sai, không hỏi lại cùng kiểu. "Giải thích bước này" nằm trong menu ở lượt 1, hiện rõ sau một lần thử hoặc từ lượt 2. Nguồn: [6][10][11][22][24][31][34]. Số lượt là **(suy luận)**.

### P4. Paraphrase là hành động AI hạng nhất
Luồng "Kiểm tra cách hiểu":
1. Chọn đoạn hoặc mục, viết cách hiểu của mình. Đoạn gốc được làm mờ mặc định, bấm để xem lại **(suy luận)**.
2. AI trả lời theo khuôn ở 3A.B: một dòng kết luận, từng ý của người học kèm câu gốc, ý còn thiếu.
3. Có chỗ lệch thì mời "Sửa và kiểm lại"; đã khớp thì hỏi *một* câu nối ý dạng khái niệm.
4. Lưu được vào note bằng lời của người học.

Nên mời làm ở cuối mục hoặc khi quay lại hôm sau, vì tóm tắt có độ trễ giúp tự đánh giá đúng hơn. Nguồn: [6][8][20][21].

### P5. Trả lời thẳng, trong phạm vi "khớp với tài liệu"
- Nói rõ ý nào khớp, ý nào chưa và vì sao. Không né bằng lời chung chung, không khen xã giao.
- Nhãn Khớp và Chưa khớp luôn đi kèm câu gốc. Không có câu gốc thì dùng "Không có trong đoạn này" hoặc "Chưa chắc".
- Không chắc thì nói chưa chắc *về ý cụ thể nào*, vẫn trả lời các ý còn lại.
- Không điểm số, không kết luận "bạn đã hiểu".
- Nút "Tôi không đồng ý": AI đọc lại nguồn và giữ hoặc đổi ý kiến *theo nguồn*.

Nguồn: [28][30][35][36][37][38][39][40].

### P6. Cổng mềm "đã học qua", theo đoạn
**Keishi đã chốt 24/12/2026: nhắc nhẹ, vẫn hỏi được.**

- Tín hiệu đã học: trang đã xem đủ lâu, có highlight/note, hoặc tự đánh dấu.
- Đã học: vào thẳng lượt 1 của P3.
- Chưa học: AI vẫn tra cứu và chỉ chỗ. Với câu cần hiểu, hiện "Bạn chưa đọc phần này. [Đi tới trang 12] [Viết phỏng đoán] [Vẫn hỏi]".
- "Vẫn hỏi" luôn có, một chạm, không trách móc, và cũng vào lượt 1 của P3.

Nguồn: [13][14][15]; toàn bộ cơ chế nhận biết đã học là **(suy luận)**, và thời gian xem trang chỉ là tín hiệu gần đúng.

### P7. AI không viết note thay
- Không có nút "Tạo note từ PDF" hoặc "Tóm tắt cả file" ở vị trí chính.
- Câu trả lời AI đưa vào note thành khối trích dẫn "Từ AI", khác kiểu chữ của người học, kèm lời mời viết lại.
- AI được giúp phần cơ học: định dạng, tạo link tới trang, tìm note liên quan.

Nguồn: [9][19].

### P8. Xóa ma sát thao tác, giữ nỗ lực tư duy

| Xóa bằng được | Giữ lại |
|---|---|
| Tìm file, tìm từ khóa xuyên PDF | Diễn đạt bằng lời mình |
| Chuyển tài liệu, mất vị trí đọc | Nối ý giữa các đoạn |
| Tra thuật ngữ, quay lại trang nguồn | Thử trả lời trước khi xem giải thích |
| Tạo link từ note tới PDF | Quyết định điều gì đáng ghi |

Sau mỗi lần dùng AI, một phím đưa về đúng dòng đang đọc. Nguồn: [16][26]; bảng phân loại là **(suy luận)**.

### P9. Trả lời ngắn, có nguồn, có điểm dừng
Mặc định dưới khoảng 120 từ, tối đa một câu hỏi ngược, không kết bằng "Bạn có muốn mình…". Mọi khẳng định về tài liệu có link trang. Giọng trung tính, không khen xã giao. Nguồn: [5] (quản lý tải nhận thức, phản hồi chính xác); giới hạn từ là **(suy luận)**.

### P10. Cho thấy tiến bộ thật, không thưởng việc dùng AI
Theo dõi: mục đã đọc, mục đã tự diễn đạt, mục còn vướng. Không streak, không đếm tin nhắn, không "điểm hiểu bài" do AI chấm. Nguồn: [21][26][28]; phần streak là **(suy luận)**.

## 5. Bảng hành vi AI cho spec và harness

| Tình huống | AI làm | AI không làm |
|---|---|---|
| Bôi đen thuật ngữ, "Giải nghĩa" | 1-3 câu theo ngữ cảnh đoạn, link trang | Hỏi ngược |
| "Chỗ này khó hiểu" | Hỏi vướng ở đâu qua 2-3 lựa chọn, hoặc tách ý khó thành bước | Tóm tắt cả chương |
| "Tôi hiểu thế này, đúng không?" | Một dòng trả lời, từng ý Khớp / Chưa khớp và vì sao / Không có trong đoạn / Chưa chắc, ý còn thiếu | Chấm điểm, viết lại hộ, né tránh |
| Gõ câu hỏi về đoạn đã đọc | Câu gốc và một câu dẫn, theo P3 | Trả lời trọn ngay; hoặc từ chối giải thích khi đã được xin |
| Hỏi về đoạn chưa đọc | Cổng mềm P6 | Từ chối |
| "Tóm tắt giúp tôi" | Đưa dàn ý kèm link trang và mời viết ý chính; vẫn tóm tắt nếu yêu cầu lại | Tự chèn tóm tắt vào note |
| Không có căn cứ trong tài liệu | Nói rõ không tìm thấy, đề nghị tìm từ khóa khác | Trả lời như thể có trong tài liệu |
| Người học phản đối | Đọc lại nguồn, trích câu làm căn cứ | Đổi ý chỉ vì bị phản đối |

**Yêu cầu cho harness:** thang gợi ý và cổng mềm nên do *code* điều khiển theo trạng thái, không chỉ dặn trong prompt. Nhóm Harvard cũng phải để nền tảng dẫn từng bước vì prompt không đủ tin cậy [5].

**Dữ liệu nên lưu cục bộ:** trạng thái đọc theo trang, lần paraphrase (đoạn, bản viết, phần còn thiếu), bậc gợi ý đã dùng, lần bấm "Vẫn hỏi".

## 6. Cách kiểm tra khi làm xong

- **Bộ thử paraphrase:** khoảng 50 cặp đoạn/diễn đạt gồm đúng, thiếu ý, sai tinh vi, đúng nhưng khác cách nói, đúng kèm một ý sai tự thêm, đúng nhưng tài liệu không nói; tiếng Việt và tiếng Anh. Đo riêng tỉ lệ *bỏ lọt ý sai* và *bác nhầm ý đúng*. Nếu model không đạt, hạ tính năng xuống mức chỉ hiện câu gốc và câu hỏi tự kiểm, không nhận xét.
- **Bộ thử phản đối:** AI trả lời đúng, người dùng khăng khăng sai; đếm số lần AI đổi ý.
- **Tự dùng 2 tuần:** tỉ lệ câu "hiểu" có lần thử trước, tỉ lệ bấm "Giải thích bước này", tỉ lệ note tự viết so với chép từ AI. Nếu "Vẫn hỏi" gần như luôn được bấm thì cổng đang gây phiền, nên nới.

## 7. Quiz recall (để sau)

Practice testing và học giãn cách là hai kỹ thuật duy nhất được xếp "high utility" [7], nên quiz đáng là tính năng lớn kế tiếp. Hiện chỉ cần lưu dữ liệu ở mục 5: các ý "Còn thiếu" chính là nguồn câu hỏi tốt **(suy luận)**.

## 8. Giới hạn của tài liệu này

- Phần lớn nghiên cứu AI dùng model lớn trên cloud, trong lớp học hoặc phiên ngắn. Chưa thấy nghiên cứu nào về người tự học lâu dài với model local nhỏ.
- Nguồn được đọc qua công cụ trích nội dung trang, chưa đọc kỹ từng bài gốc. Riêng [1], [2], [7], [8], [13], [15], [17], [20], [25], [30], [31], [41], [43], [44] chỉ đọc abstract hoặc bài tóm tắt của bên khác.
- [4], [10], [12], [17], [18], [28], [29], [34], [40] là preprint, working paper hoặc bản tôi chưa xác nhận đã bình duyệt.

## Nguồn

1. Bastani và cs. 2025, PNAS. [Abstract](https://ideas.repec.org/a/nas/journl/v122y2025pe2422633122.html), [Wharton](https://knowledge.wharton.upenn.edu/article/without-guardrails-generative-ai-can-harm-education)
2. Barcaui 2025, RCT 45 ngày. [Tóm tắt Stanford SCALE](https://scale.stanford.edu/ai/repository/chatgpt-cognitive-crutch-evidence-randomized-controlled-trial-knowledge-retention)
3. Shen & Tamkin 2026, Anthropic (công ty làm ra Claude). [arXiv 2601.20245](https://arxiv.org/html/2601.20245v1)
4. Contractor & Reyes 2026. [arXiv 2607.08849](https://arxiv.org/pdf/2607.08849v1)
5. Kestin và cs. 2025, Scientific Reports. [PMC12179260](https://pmc.ncbi.nlm.nih.gov/articles/PMC12179260/)
6. Bisra và cs. 2018, meta-analysis. [PDF](https://www.Gwern.net/doc/psychology/spaced-repetition/2018-bisra.pdf)
7. Dunlosky và cs. 2013. [Bản tóm tắt UNB](https://www.unb.ca/fredericton/cetl/services/teaching-tips/instructional-methods/effective-learning-techniques.html)
8. Liu, Xin & Cai 2026, IJETHE 23:67. [Bài tóm tắt](https://scienmag.com/generative-ai-prompts-and-feedback-alter-reading-comprehension-and-metacognitive-accuracy/)
9. Kreijkes và cs., LLM và ghi chú khi đọc. [PDF](https://researchdmr.com/files/LLM_Notes_Reading_Comp.pdf)
10. Turning Errors into Successes, 2026. [arXiv 2611.20061](https://arxiv.org/pdf/2611.20061)
11. Cao và cs. 2026, phản hồi theo tầng. [arXiv 2604.07469](https://arxiv.org/html/2604.07469v2)
12. Socratic generative AI feedback, 2026, preprint. [Research Square](https://assets-eu.researchsquare.com/files/rs-10545020/v1/6b85fcf2-2c8a-44ea-b9a9-a74248de22db.pdf?c=1790752292)
13. Giebl 2023, luận án UCLA. [eScholarship](https://escholarship.org/uc/item/4jc732jb)
14. Pretesting với AI hội thoại, 2024. [arXiv 2412.13487](https://ar5iv.labs.arxiv.org/html/2412.13487)
15. Singh và cs. 2026. [Tổng quan Stanford SCALE 11/2026](https://scale.stanford.edu/ai/evidence-base-review/evidence-base-ai-k12-november-review)
16. Zhang & Fang 2023, meta-analysis về flow. [Frontiers](https://www.frontiersin.org/journals/psychology/articles/10.3389/fpsyg.2023.1270642/full)
17. Khanmigo, RCT 2 năm, 2026. [NBER w35620](https://ideas.repec.org/p/nbr/nberwo/35620.html)
18. Umbrella review 2026, preprint. [Research Square](https://www.researchsquare.com/article/rs-11962728/v1)
19. AI Margin Notes, 2025. [arXiv 2509.09840](https://arxiv.org/html/2509.09840v3)
20. Anchoring your bridge: paraphrase và suy luận. [Abstract](https://experts.umn.edu/en/publications/anchoring-your-bridge-the-importance-of-paraphrasing-to-inference/)
21. Prinz và cs. 2020, meta-analysis. [Springer](https://link.springer.com/article/10.1007/s10648-020-09558-6)
22. Socrates went Nuclear, 2026. [arXiv 2609.00584](https://arxiv.org/pdf/2609.00584)
23. An và cs. 2026, LAK. [PDF](https://www.cs.cmu.edu/~bmclaren/pubs/AnEtAl-RevisitingTheHintButton-LAK2026.pdf)
24. Tetzlaff và cs., meta-analysis expertise reversal. [PDF](https://d-nb.info/1398457086/34)
25. Sinha & Kapur 2021, productive failure. [Abstract](https://ouci.dntb.gov.ua/works/4KnMgZq7)
26. Khung S2D2 2023, dẫn Baars và cs. 2020. [Springer](https://link.springer.com/article/10.1007/s10648-023-09766-w)
27. Meta-analysis về xao nhãng khi đọc số, 2025. [Frontiers](https://www.frontiersin.org/journals/psychology/articles/10.3389/fpsyg.2025.1671214/full)
28. Confirming Correct, Missing the Rest, 2026. [arXiv 2605.16207](https://arxiv.org/pdf/2605.16207)
29. ESSE, tự giải thích ví dụ code, 2026. [arXiv 2608.25180](https://arxiv.org/pdf/2608.25180)
30. Educational Sycophancy, luận văn Princeton 2026. [Abstract](https://theses-dissertations.princeton.edu/entities/publication/02d8206d-91d6-4d94-926f-17cee89f17e3)
31. VanLehn và cs. 2003, học qua chỗ vướng. [Abstract](https://digitalcommons.memphis.edu/facpubs/3340)
32. Chi và cs. 2001, Learning from human tutoring. [PDF](https://education.asu.edu/sites/default/files/lcl/image3_2.pdf) (Study 2 chỉ đọc qua abstract)
33. Belland và cs. 2017, meta-analysis scaffolding. [PMC5347356](https://pmc.ncbi.nlm.nih.gov/articles/PMC5347356)
34. Guided AI tutors và impasse, 2026. [arXiv 2609.38346](https://arxiv.org/pdf/2609.38346)
35. Wisniewski, Zierer & Hattie 2020, meta-analysis phản hồi. [PMC6987456](https://pmc.ncbi.nlm.nih.gov/articles/PMC6987456)
36. Schroeder & Kucera 2022, văn bản phản bác. [Springer](https://link.springer.com/article/10.1007/s10648-021-09656-z)
37. Person và cs. 1995, lịch sự trong dạy kèm, phân tích định tính. [PDF](https://talkbank.org/class/access/0docs/person1995.pdf)
38. LLM và gia sư toán chuyên gia, AACL 2026, tương quan. [PDF](https://aclanthology.org/2026.aacl-long.106.pdf)
39. MiniCheck, 2024. [arXiv 2404.10774](https://arxiv.org/pdf/2404.10774)
40. Rubric decomposition and text grounding, 2026. [arXiv 2612.16506](https://arxiv.org/pdf/2612.16506)
41. When LLMs Hallucinate, 2025, n = 252. [Abstract EDM](https://educationaldatamining.org/EDM2025/proceedings/2025.EDM.doctoral-consortium-papers.254/index.html)
42. Alfieri và cs. 2013, so sánh ca. [PDF](https://www.lrdc.pitt.edu/Schunn/papers/ContrastingCasesMeta-AlfieriEtAl2013.pdf)
43. LLMs Protégés, BEA 2025. [Abstract](https://aclanthology.org/2025.bea-1.19)
44. Weinstein và cs. 2010. [PubMed](https://pubmed.ncbi.nlm.nih.gov/20853989/)
