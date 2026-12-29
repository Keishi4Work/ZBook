//! Câu dài phải chia nhỏ mới vừa sức model. Tự chọn chỗ chia, vì `libaudiocpp` đếm byte rồi cắt ở dấu cách bất kỳ:
//! giọng nghỉ ngay giữa "đã dành | cho việc".

use std::ops::Range;

/// Ngưỡng của tác giả VieNeu, tính bằng ký tự phiên âm. Khoảng 45 âm tiết, 11 giây.
const MAX: usize = 256;
/// Dư chừng này thì thà đọc liền còn hơn để lẻ một hai từ.
const SLACK: usize = 15;
/// Phần ngắn hơn thế này nghe cụt, trừ khi có dấu câu.
const MIN: usize = MAX / 4;
const MIN_AFTER_MARK: usize = 24;

/// Mở đầu một mệnh đề: người đọc cũng hay lấy hơi trước những từ này.
const CLAUSE: &[&str] = &[
    "và", "nhưng", "hoặc", "song", "rồi", "nên", "vì", "nếu", "khi", "để", "do", "bởi", "mà",
    "thì", "nhằm", "tuy", "dù", "and", "but", "or", "because", "which", "who", "where", "when",
    "while", "if", "although", "so", "that",
];
/// Mở đầu một cụm nhỏ hơn. Chỉ dùng khi không có mệnh đề nào.
const PHRASE: &[&str] = &[
    "là", "của", "với", "trong", "trên", "cho", "như", "những", "các", "được", "bị", "đã", "sẽ",
    "đang", "cùng", "theo", "giữa", "of", "to", "in", "on", "for", "with", "from", "by", "as",
    "at", "is", "are", "was", "were", "the",
];
/// Hai từ này là một: chia trước cả cặp, không chia ở giữa.
const PAIR: &[(&str, &str)] = &[
    ("sau", "khi"),
    ("trước", "khi"),
    ("trong", "khi"),
    ("mỗi", "khi"),
    ("đến", "khi"),
    ("tới", "khi"),
    ("cho", "nên"),
    ("cho", "đến"),
    ("bởi", "vì"),
    ("nếu", "như"),
    ("tuy", "nhiên"),
    ("thế", "nhưng"),
    ("vì", "vậy"),
    ("vì", "thế"),
    ("do", "đó"),
    ("sau", "đó"),
    ("đối", "với"),
    ("so", "với"),
    ("cùng", "với"),
    ("hầu", "như"),
    ("gần", "như"),
    ("cũng", "như"),
    ("giống", "như"),
    ("chẳng", "như"),
    ("nghĩa", "là"),
    ("tức", "là"),
    ("gọi", "là"),
    ("hay", "là"),
    ("thà", "là"),
    ("rất", "là"),
    ("bao", "trong"),
    ("dựa", "trên"),
    ("tùy", "theo"),
    ("kèm", "theo"),
    ("trở", "nên"),
    ("dành", "cho"),
    ("làm", "cho"),
    ("khiến", "cho"),
    ("để", "cho"),
    ("vui", "được"),
    ("tự", "do"),
    ("lý", "do"),
    ("such", "as"),
    ("as", "well"),
    ("so", "that"),
    ("in", "order"),
];
/// Chữ đọc của số: chia ở giữa là xẻ đôi con số.
const NUMBER: &[&str] = &[
    "không", "một", "mốt", "hai", "ba", "bốn", "tư", "năm", "lăm", "sáu", "bảy", "tám", "chín",
    "mười", "mươi", "trăm", "nghìn", "ngàn", "triệu", "tỷ", "tỉ", "linh", "lẻ", "phẩy", "chấm",
];

/// Quãng nghỉ sau một phần, tính cả im lặng sẵn có ở hai mép.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rest {
    /// Có dấu câu.
    Mark,
    /// Chỉ lấy hơi.
    Breath,
}

impl Rest {
    pub fn ms(self) -> usize {
        match self {
            Self::Mark => 300,
            Self::Breath => 180,
        }
    }
}

fn bare(word: &str) -> &str {
    word.trim_matches(|c: char| !c.is_alphanumeric())
}

/// Chỗ chỉ dùng khi không còn chỗ nào khác: giữa hai số, hay giữa một cặp từ nối.
const LAST: u8 = 4;

/// Số nhỏ là chỗ tốt hơn để chia trước từ `at`.
fn rank(words: &[&str], at: usize) -> u8 {
    let (prev, next) = (bare(words[at - 1]), bare(words[at]));
    // Dấu câu kẹp trong ngoặc hay dấu nháy vẫn là dấu câu
    let mark = words[at - 1]
        .trim_end_matches(['"', '\'', '”', '’', ')', ']', '»'])
        .ends_with([',', ';', ':', '.', '!', '?', '…']);
    if mark {
        return 0;
    }
    let after = words.get(at + 1).map_or("", |w| bare(w));
    let number = |w: &str| NUMBER.contains(&w) || w.starts_with(|c: char| c.is_ascii_digit());
    if PAIR.contains(&(prev, next)) || (number(prev) && number(next)) {
        return LAST;
    }
    let hangs = CLAUSE.contains(&prev) || PHRASE.contains(&prev);
    let opens = |list: &[&str]| list.contains(&next);
    if hangs {
        // Từ nối bị bỏ lại cuối phần trước
        3
    } else if opens(CLAUSE) || PAIR.contains(&(next, after)) {
        1
    } else if opens(PHRASE) {
        2
    } else {
        3
    }
}

/// `words`: chữ sẽ đọc, đã chuẩn hóa. `sizes`: số ký tự phiên âm của từng từ, kể cả dấu cách sau nó.
/// Quãng nghỉ của phần cuối không có nghĩa.
pub fn cut(words: &[&str], sizes: &[usize]) -> Vec<(Range<usize>, Rest)> {
    let mut sums = vec![0];
    let mut inside = vec![false];
    let mut open = false;
    for (word, size) in words.iter().zip(sizes) {
        sums.push(sums[sums.len() - 1] + size);
        // "<en>o t p</en>" phải nguyên một cụm thì mới đọc ra tiếng Anh
        if let Some(tag) = word.rfind("<en>") {
            open = !word[tag..].contains("</en>");
        } else if word.contains("</en>") {
            open = false;
        }
        inside.push(open);
    }
    let n = sums.len() - 1;
    let mut out = Vec::new();
    let mut from = 0;
    while sums[n] - sums[from] > MAX + SLACK {
        let left = sums[n] - sums[from];
        let target = left / left.div_ceil(MAX);
        let best = (from + 1..n)
            .take_while(|&at| sums[at] - sums[from] <= MAX || at == from + 1)
            .filter(|&at| !inside[at])
            .filter_map(|at| {
                let size = sums[at] - sums[from];
                let short = size.min(sums[n] - sums[at]);
                let rank = rank(words, at);
                let least = if rank == 0 { MIN_AFTER_MARK } else { MIN };
                (short >= least).then_some((rank, size.abs_diff(target), at))
            })
            .min();
        // Model chỉ ra tối đa 24 giây mỗi lượt: để dài hơn là mất chữ, nên thà cắt chỗ xấu
        let Some((rank, _, at)) = best else {
            // Còn một cụm tiếng Anh, chỉ chia được sau khi nó hết
            match (from + 1..n).find(|&at| !inside[at] && sums[at] - sums[from] >= MIN) {
                Some(at) => {
                    out.push((from..at, Rest::Breath));
                    from = at;
                    continue;
                }
                None => break,
            }
        };
        let rest = if rank == 0 { Rest::Mark } else { Rest::Breath };
        out.push((from..at, rest));
        from = at;
    }
    out.push((from..n, Rest::Mark));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(text: &str) -> Vec<String> {
        let words: Vec<&str> = text.split(' ').collect();
        // Gần đúng: phiên âm dài hơn chữ chừng 1,5 lần
        let sizes: Vec<usize> = words
            .iter()
            .map(|w| w.chars().count() * 3 / 2 + 1)
            .collect();
        let got = cut(&words, &sizes);
        assert_eq!(got[0].0.start, 0);
        assert_eq!(got.last().unwrap().0.end, words.len());
        assert!(got.windows(2).all(|w| w[0].0.end == w[1].0.start));
        got.into_iter().map(|(r, _)| words[r].join(" ")).collect()
    }

    #[test]
    fn a_sentence_that_fits_is_read_in_one_breath() {
        let text = "cũng như các đồng nghiệp và gia đình vì đã kiên nhẫn với khoảng thời gian khổng lồ mà chúng tôi \
                    đã dành cho việc viết lách.";
        assert_eq!(parts(text), [text]);
    }

    #[test]
    fn marks_come_first() {
        let got = parts(
            "chúng tôi muốn gửi lời cảm ơn tới đội ngũ tại o'reilly đã giúp hiện thực hóa cuốn sách này, cũng như các \
             đồng nghiệp và gia đình vì đã kiên nhẫn với khoảng thời gian khổng lồ mà chúng tôi đã dành cho việc \
             viết lách.",
        );
        assert_eq!(got.len(), 2);
        assert!(got[0].ends_with("cuốn sách này,"));
    }

    #[test]
    fn without_marks_it_breathes_before_a_connective() {
        let got = parts(
            "người quản lý cần nắm được những yếu tố ảnh hưởng tới tinh thần làm việc của từng nhân viên trong nhóm \
             và xác định rõ những nguồn lực còn thiếu của phòng ban sau khi trao đổi với từng người phụ trách ở các \
             chi nhánh khác nhau",
        );
        assert!(got.len() > 1);
        for part in &got[1..] {
            let first = part.split(' ').next().unwrap();
            assert!(["và", "sau"].contains(&first), "{got:?}");
        }
    }

    #[test]
    fn numbers_and_english_runs_stay_whole() {
        let got = parts(&format!("tổng số là {} đồng", "hai trăm ".repeat(12)));
        assert_eq!(got.len(), 1);
        // Bảng số lọt vào thân bài: không có chỗ đẹp, nhưng để nguyên thì model đọc cụt
        let got = parts("không trăm hai mươi mốt ".repeat(40).trim());
        assert!(got.len() > 2);
        assert!(got.iter().all(|p| p.chars().count() < MAX));
        let english = format!("<en>{}</en>", "a b c d ".repeat(60).trim());
        assert_eq!(parts(&english).len(), 1);
        assert_eq!(parts("dài").len(), 1);
    }

    #[test]
    fn plain_words_are_still_cut_when_nothing_better_exists() {
        let got = parts("hoa lá ".repeat(80).trim());
        assert!(got.len() > 1);
        assert!(got.iter().all(|p| p.split(' ').count() > 8));
    }
}
