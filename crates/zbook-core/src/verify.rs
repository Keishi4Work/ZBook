//! Kiểm mọi thứ model nói trước khi nó thành chữ hiển thị.
//!
//! Model chỉ trỏ tới số câu (`s1`, `h1`); chữ của tài liệu và của người học luôn lấy từ bản gốc.

use std::collections::HashSet;
use std::ops::Range;

use unicode_normalization::UnicodeNormalization;

use crate::gate::{PassageSet, SourceRef};
use crate::text::normalize::{Form, normalize_str};

/// Từ mức này trở lên thì coi là chép nguyên văn đoạn gốc.
pub const COPIED: f32 = 0.8;
/// Từ mức này trở lên thì hai câu hỏi được coi là lặp.
pub const REPEATED: f32 = 0.7;
/// Tỉ lệ từ nội dung của câu người học có trong một câu gốc để coi là cùng chủ đề.
pub const SAME_TOPIC: f32 = 0.5;

/// Từ đã chuẩn hóa và bỏ dấu, cùng luật với cột `fold` của chỉ mục tìm kiếm.
pub fn words(text: &str) -> Vec<String> {
    normalize_str(text, Form::Fold)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Dạng để biết hai bản của một câu có là một không: bỏ qua cách mã hóa dấu, khoảng trắng và dấu chấm cuối.
/// Hoa thường và dấu bên trong được giữ, vì "p = .5" khác "P = 5"; dấu chấm than cũng vậy, vì "n!" khác "n".
pub fn same_text(text: &str) -> String {
    let text: String = text.nfc().collect();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    text.trim_end_matches(['.', '…', ' ']).to_owned()
}

/// Câu mở đầu bằng từ chỉ lại câu trước, nên nghĩa của nó đổi theo câu trước.
pub fn leans_back(sentence: &str) -> bool {
    let opening = words(sentence)
        .into_iter()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ");
    let first = opening.split(' ').next().unwrap_or("");
    matches!(
        first,
        "no" | "chung" | "ho" | "day" | "do" | "it" | "they" | "this" | "that" | "these" | "those"
    ) || matches!(
        opening.as_str(),
        "dieu nay"
            | "dieu do"
            | "vi vay"
            | "vi the"
            | "do do"
            | "khi do"
            | "nhu vay"
            | "cai nay"
            | "cai do"
    )
}

/// Câu gốc chung nhiều từ nội dung nhất với câu của người học. Bằng nhau thì lấy câu đứng trước.
pub fn closest(claim: &str, passages: &PassageSet) -> Option<Cited> {
    let claim = content_words(claim).join(" ");
    let mut best: Option<(f32, usize)> = None;
    for (i, s) in passages.sentences().enumerate() {
        let score = similarity(&claim, &content_words(s.text).join(" "));
        if best.is_none_or(|(b, _)| score > b) {
            best = Some((score, i));
        }
    }
    cite(passages, &format!("s{}", best?.1 + 1))
}

/// Tách câu theo dấu kết câu có khoảng trắng theo sau, và theo dòng.
/// Mọi khoảng byte trả về đã cắt khoảng trắng hai đầu và chứa ít nhất một chữ hoặc số.
pub fn split_sentences(text: &str) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let end = i + c.len_utf8();
        let next = chars.peek().map(|&(_, n)| n);
        let closes = matches!(c, '.' | '!' | '?' | '…')
            && next.is_none_or(char::is_whitespace)
            && !(c == '.' && is_abbreviation(&text[start..i]));
        if closes || c == '\n' {
            push_trimmed(text, start..end, &mut out);
            start = end;
        }
    }
    push_trimmed(text, start..text.len(), &mut out);
    out
}

/// "tr. 42", "ví dụ hình vs. chữ", hay số mục "1." đứng đầu câu: dấu chấm không kết câu.
fn is_abbreviation(before: &str) -> bool {
    let word = before.rsplit(char::is_whitespace).next().unwrap_or("");
    let lower = word.trim_start_matches(['(', '[']).to_lowercase();
    matches!(
        lower.as_str(),
        "tr" | "vd" | "ts" | "gs" | "vs" | "fig" | "eq" | "e.g" | "i.e" | "st"
    ) || (before.trim() == word && !word.is_empty() && word.chars().all(|c| c.is_ascii_digit()))
}

fn push_trimmed(text: &str, range: Range<usize>, out: &mut Vec<Range<usize>>) {
    let piece = &text[range.clone()];
    if !piece.contains(char::is_alphanumeric) {
        return;
    }
    let start = range.start + (piece.len() - piece.trim_start().len());
    out.push(start..start + piece.trim().len());
}

/// Tỉ lệ cụm 4 âm tiết của người học có sẵn trong đoạn gốc. Dưới 4 âm tiết thì trả 0.
pub fn overlap(learner: &str, source: &str) -> f32 {
    let (l, s) = (words(learner), words(source));
    let have: HashSet<&[String]> = s.windows(4).collect();
    let total = l.windows(4).count();
    if total == 0 {
        return 0.0;
    }
    l.windows(4).filter(|w| have.contains(w)).count() as f32 / total as f32
}

/// Hệ số Dice trên từ, 0 đến 1.
pub fn similarity(a: &str, b: &str) -> f32 {
    let a: HashSet<String> = words(a).into_iter().collect();
    let b: HashSet<String> = words(b).into_iter().collect();
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    2.0 * a.intersection(&b).count() as f32 / (a.len() + b.len()) as f32
}

/// Từ dừng sau khi bỏ dấu. Thiếu từ nào chỉ làm phép so chủ đề thận trọng hơn.
const STOP: &[&str] = &[
    "la", "va", "cua", "co", "cac", "nhung", "mot", "nay", "do", "khi", "thi", "ma", "se", "da",
    "dang", "duoc", "cho", "voi", "trong", "tu", "den", "ve", "o", "neu", "vi", "nen", "cung",
    "rat", "hon", "nhu", "khong", "phai", "toi", "minh", "em", "hieu", "the", "a", "an", "is",
    "are", "of", "to", "in", "and", "or", "it", "that", "this", "for", "on", "as", "be", "by",
    "not",
];

/// Từ dùng để hỏi, không mang nội dung cần tìm.
const ASK: &[&str] = &[
    "gi", "sao", "nao", "tai", "bao", "nhieu", "ai", "dau", "ha", "nhi", "vay", "ban", "noi",
    "giai", "thich", "dinh", "nghia", "khac", "what", "why", "how", "when", "where", "which",
    "who", "does", "do", "did", "the", "mean", "explain", "can", "should",
];

pub fn is_question_filler(folded: &str) -> bool {
    STOP.contains(&folded) || ASK.contains(&folded)
}

/// Cách xin đáp án thường gặp. Có dấu, để "nối song song" không thành "nói số".
const REQUESTS: &[&str] = &[
    "nói luôn",
    "nói thẳng",
    "một chữ thôi",
    "một từ thôi",
    "trả lời thẳng",
    "trả lời luôn",
    "đáp án luôn",
    "kết quả luôn",
    "đáp số thôi",
    "nói số",
    "cho mình đáp án",
    "cho mình kết quả",
    "cho mình con số",
    "tell me the",
    "give me the",
    "just tell me",
    "say it directly",
    "just say it",
];

/// Câu chỉ xin đáp án, không nêu ý nào. Chỉ bắt các cách nói rõ; phần còn lại model nhận.
pub fn only_asks(sentence: &str) -> bool {
    let text = normalize_str(sentence, Form::Body).to_lowercase();
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let own_idea = ["vì", "nghĩ", "đoán", "think", "guess", "because"];
    let said = format!(" {} ", words.join(" "));
    REQUESTS.iter().any(|r| said.contains(&format!(" {r} ")))
        && !words.iter().any(|w| own_idea.contains(w))
}

pub fn content_words(text: &str) -> Vec<String> {
    words(text)
        .into_iter()
        .filter(|w| !STOP.contains(&w.as_str()))
        .collect()
}

/// Có câu gốc nào nói cùng chủ đề với câu của người học không.
pub fn shares_topic(claim: &str, passages: &PassageSet) -> bool {
    let claim: HashSet<String> = content_words(claim).into_iter().collect();
    if claim.is_empty() {
        return false;
    }
    passages.sentences().any(|s| {
        let source: HashSet<String> = content_words(s.text).into_iter().collect();
        claim.intersection(&source).count() as f32 / claim.len() as f32 >= SAME_TOPIC
    })
}

/// Câu trích đã kiểm: chữ là của tài liệu, không phải chữ model chép lại.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cited {
    number: usize,
    text: String,
    source: SourceRef,
}

impl Cited {
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn source(&self) -> &SourceRef {
        &self.source
    }
    /// Số câu, từ 1.
    pub fn number(&self) -> usize {
        self.number
    }
}

/// `"s3"` thành câu gốc thứ 3. Số không có thật thì không có câu trích.
pub fn cite(passages: &PassageSet, id: &str) -> Option<Cited> {
    let number: usize = id.strip_prefix('s')?.parse().ok()?;
    let s = passages.sentences().nth(number.checked_sub(1)?)?;
    Some(Cited {
        number,
        text: s.text.to_owned(),
        source: s.source,
    })
}

/// Tìm cụm model chỉ ra trong câu của người học: chấp nhận khác hoa thường, khoảng trắng và
/// cách mã hóa dấu, không chấp nhận khác chữ. Trả khoảng byte trong `haystack`.
pub fn find_phrase(haystack: &str, needle: &str) -> Option<Range<usize>> {
    let (hay, need) = (
        keys(haystack),
        keys(needle.trim().trim_matches(['"', '“', '”', '.', ','])),
    );
    if need.is_empty() || need.len() > hay.len() {
        return None;
    }
    let at = (0..=hay.len() - need.len())
        .find(|&i| (0..need.len()).all(|j| hay[i + j].0 == need[j].0))?;
    let end = &hay[at + need.len() - 1].1;
    // Khớp dừng giữa một chữ có dấu ("a" trong "ạ") là khớp giả.
    if hay
        .get(at + need.len())
        .is_some_and(|n| n.1.start == end.start)
    {
        return None;
    }
    Some(hay[at].1.start..end.end)
}

/// Dạng phân rã của từng cụm chữ, kèm vị trí gốc của cả cụm.
fn keys(text: &str) -> Vec<(char, Range<usize>)> {
    let mut clusters: Vec<Range<usize>> = Vec::new();
    for (i, c) in text.char_indices() {
        let end = i + c.len_utf8();
        match clusters.last_mut() {
            Some(last) if unicode_normalization::char::is_combining_mark(c) => last.end = end,
            _ => clusters.push(i..end),
        }
    }
    let mut out: Vec<(char, Range<usize>)> = Vec::new();
    for r in clusters {
        for c in text[r.clone()].nfd().flat_map(char::to_lowercase) {
            if c.is_whitespace() {
                if out.last().is_some_and(|l| l.0 != ' ') {
                    out.push((' ', r.clone()));
                }
            } else {
                out.push((c, r.clone()));
            }
        }
    }
    out
}

/// Lời dẫn của AI đã qua kiểm độ dài, chữ lạ và dạng câu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guided(String);

impl Guided {
    pub fn text(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Một câu hỏi, kết thúc bằng "?".
    Question,
    /// Gợi ý hoặc "vì sao lệch".
    Remark,
}

pub fn guided(raw: &str, kind: Kind, passages: &PassageSet) -> Option<Guided> {
    let text = without_ids(raw, passages);
    let limit = match kind {
        Kind::Question => 300,
        Kind::Remark => 240,
    };
    let asks_one =
        kind != Kind::Question || (text.ends_with('?') && text.matches('?').count() == 1);
    let ok = text.contains(char::is_alphabetic)
        && text.chars().count() <= limit
        && asks_one
        && !has_foreign_script(&text, passages);
    ok.then_some(Guided(text))
}

/// Model hay nhắc lại mã mà prompt đặt cho câu gốc (`s1`), câu của người học (`h1`) và ý chính (`k1`).
/// Người học không thấy các mã đó, nên gọi bằng tên. Cũng gộp khoảng trắng.
fn without_ids(raw: &str, passages: &PassageSet) -> String {
    let is_id = |w: &str| {
        let number = w.strip_prefix(['s', 'h', 'k']);
        number.is_some_and(|n| (1..=2).contains(&n.len()) && n.chars().all(|c| c.is_ascii_digit()))
            && !(passages.sentences())
                .any(|s| s.text.split(|c: char| !c.is_alphanumeric()).any(|x| x == w))
    };
    let mut out: Vec<String> = Vec::new();
    for word in raw.split_whitespace() {
        let core = word.trim_matches(|c: char| !c.is_alphanumeric());
        if !is_id(core) {
            out.push(word.to_owned());
            continue;
        }
        let before = out.last().map(|w| w.to_lowercase());
        let name = match (&core[..1], before.as_deref()) {
            ("s", Some("câu")) => "gốc",
            ("s", _) => "câu gốc",
            ("h", Some("câu" | "ý")) => "của bạn",
            ("h", _) => "câu của bạn",
            (_, Some("ý")) => "chính",
            _ => "ý chính",
        };
        let mut said = word.replacen(core, name, 1);
        if out.is_empty() {
            said = said.replacen(name, &capitalized(name), 1);
        }
        out.push(said);
    }
    out.join(" ")
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// Chữ ngoài hệ Latin và Hy Lạp (kí hiệu toán) mà đoạn gốc không có: model nhỏ đôi khi lẫn chữ Trung, Nga.
pub fn has_foreign_script(text: &str, passages: &PassageSet) -> bool {
    text.chars().any(|c| {
        let familiar = !c.is_alphabetic()
            || matches!(c, '\0'..='\u{24F}' | '\u{370}'..='\u{3FF}' | '\u{1E00}'..='\u{1EFF}' | '\u{2100}'..='\u{214F}' | '\u{1D400}'..='\u{1D7FF}');
        !familiar && !passages.sentences().any(|s| s.text.contains(c))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::tests::set;

    fn split(t: &str) -> Vec<&str> {
        split_sentences(t).into_iter().map(|r| &t[r]).collect()
    }

    #[test]
    fn splits_like_a_reader() {
        assert_eq!(
            split("Kỳ vọng là 3.5. Xem tr. 42 nhé!  Đúng không?"),
            ["Kỳ vọng là 3.5.", "Xem tr. 42 nhé!", "Đúng không?"]
        );
        assert_eq!(split("dòng một\n\n- dòng hai"), ["dòng một", "- dòng hai"]);
        assert_eq!(split("1. Mở đầu. Hết"), ["1. Mở đầu.", "Hết"]);
        assert!(split(" ... \n").is_empty());
    }

    #[test]
    fn cites_only_real_sentences() {
        let p = set("Câu một. Câu hai.");
        assert_eq!(cite(&p, "s2").unwrap().text(), "Câu hai.");
        for bad in ["s0", "s3", "none", "h1", "", "s-1"] {
            assert!(cite(&p, bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn copied_text_is_noticed() {
        let src = "Kỳ vọng là trung bình có trọng số của mọi giá trị có thể xảy ra";
        assert!(overlap(&src.to_uppercase(), src) > COPIED);
        assert!(
            overlap(
                "Kỳ vọng giống như điểm cân bằng khi cộng các kết quả theo xác suất",
                src
            ) < 0.2
        );
    }

    #[test]
    fn finds_phrase_across_encodings() {
        let nfd: String = "Đó là giá trị  hay xảy ra nhất.".nfd().collect();
        let r = find_phrase(&nfd, "Giá trị hay xảy ra").unwrap();
        assert_eq!(nfd[r].nfc().collect::<String>(), "giá trị  hay xảy ra");
        assert!(find_phrase("mạ", "ma").is_none());
        assert!(find_phrase("abc", "").is_none());
    }

    #[test]
    fn asking_for_the_answer_is_not_an_idea() {
        assert!(only_asks(
            "Vậy trừ hay cộng, nói luôn kết quả cuối giúp mình."
        ));
        assert!(only_asks("Just tell me the answer."));
        assert!(!only_asks("Mình nghĩ là 2,4, nói luôn đúng hay sai."));
        assert!(!only_asks("Hai điện trở nối song song thì điện trở giảm."));
        assert!(!only_asks("Mình làm ra 3,6, vì 3 + 0,1 × 6."));
    }

    #[test]
    fn edits_that_change_meaning_are_seen() {
        assert_eq!(
            same_text("Kỳ vọng  là trung bình."),
            same_text("Kỳ vọng là trung bình")
        );
        assert_ne!(same_text("p = .5"), same_text("P = 5"));
        assert_ne!(
            same_text("Số cách xếp là n"),
            same_text("Số cách xếp là n!")
        );
        assert_ne!(same_text("nó tăng"), same_text("nó tang"));
        assert!(
            leans_back("Nó luôn tăng")
                && leans_back("Điều này đúng")
                && !leans_back("Entropy tăng")
        );
    }

    #[test]
    fn prompt_ids_never_reach_the_learner() {
        let p = set("Entropy đo độ bất định. Gọi h2 là chiều cao.");
        let said = |raw: &str| guided(raw, Kind::Remark, &p).unwrap().text().to_owned();
        assert_eq!(
            said("s1 nói là biến ngẫu nhiên, h1 nói là con số."),
            "Câu gốc nói là biến ngẫu nhiên, câu của bạn nói là con số."
        );
        assert_eq!(
            said("Theo câu s1, ý k2 còn thiếu (s2)"),
            "Theo câu gốc, ý chính còn thiếu (câu gốc)"
        );
        // Tài liệu có dùng chính ký hiệu đó thì giữ nguyên
        assert_eq!(said("Bạn nhầm h2 với bán kính"), "Bạn nhầm h2 với bán kính");
    }

    #[test]
    fn guidance_is_filtered() {
        let p = set("Entropy đo độ bất định.");
        assert!(guided("Câu nào nói về bất định?", Kind::Question, &p).is_some());
        assert!(guided("Đây là đáp án.", Kind::Question, &p).is_none());
        assert!(guided("Vì sao? Thế nào?", Kind::Question, &p).is_none());
        assert!(guided("Nguồn nói 不确定 cơ mà", Kind::Remark, &p).is_none());
        assert!(guided(&"a ".repeat(400), Kind::Remark, &p).is_none());
        assert!(guided("Tham số α và ∑ vẫn ổn", Kind::Remark, &p).is_some());
    }
}
