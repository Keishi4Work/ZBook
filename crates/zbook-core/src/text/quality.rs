//! Chấm lớp chữ của một trang: dùng được, trống, hay hỏng (07 mục 5.2).

use crate::text::normalize::{is_invisible, line_join};
use crate::tuning::{
    BROKEN_CHAR_RATIO, BROKEN_MIN_WORDS, BROKEN_VNI_RATIO, BROKEN_WORD_RATIO,
    NO_TEXT_IMAGE_COVERAGE, NO_TEXT_MAX_LETTERS, QUALITY_MIN_WORDS, SCAN_LAYER_MIN_VALID,
};
use std::collections::HashSet;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

/// Kết luận cho một trang có lớp chữ sẵn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextLayer {
    Usable,
    /// Quá ít chữ và trang chủ yếu là ảnh.
    NoText,
    /// TCVN3, VNI, ký tự rác, hoặc chữ nhúng của máy quét quá sai.
    Broken,
}

/// Điều PDFium cho biết về trang, ngoài chuỗi chữ.
#[derive(Clone, Debug, Default)]
pub struct PageFacts<'a> {
    pub text: &'a str,
    pub font_names: &'a [String],
    /// Tỉ lệ diện tích trang bị ảnh che, 0 đến 1.
    pub image_coverage: f32,
    /// Chữ tàng hình nằm trên ảnh (do phần mềm quét nhúng).
    pub invisible_text: bool,
}

/// Trang trắng hoặc gần như trắng, không có ảnh lớn, là `Usable`.
pub fn classify(facts: &PageFacts<'_>) -> TextLayer {
    let letters = facts.text.chars().filter(|c| c.is_alphabetic()).count();
    if letters < NO_TEXT_MAX_LETTERS && facts.image_coverage > NO_TEXT_IMAGE_COVERAGE {
        return TextLayer::NoText;
    }
    let broken = (letters > 0 && facts.font_names.iter().any(|f| is_legacy_font(f)))
        || has_junk_chars(facts.text)
        || has_legacy_words(facts.text)
        || (facts.invisible_text
            && valid_word_ratio(facts.text).is_some_and(|r| r < SCAN_LAYER_MIN_VALID));
    if broken {
        TextLayer::Broken
    } else {
        TextLayer::Usable
    }
}

/// Font TCVN3 (`.VnTime`) hoặc VNI (`VNI-Times`), có thể mang tiền tố tập con `ABCDEF+`.
fn is_legacy_font(name: &str) -> bool {
    let name = match name.split_once('+') {
        Some((tag, rest)) if tag.len() == 6 => rest,
        _ => name,
    };
    let starts = |p: &str| (name.get(..p.len())).is_some_and(|head| head.eq_ignore_ascii_case(p));
    starts(".Vn") || starts("VNI-")
}

fn has_junk_chars(text: &str) -> bool {
    let (mut all, mut junk) = (0usize, 0usize);
    for c in text.chars().filter(|c| !c.is_whitespace()) {
        all += 1;
        junk += usize::from(matches!(c, '\u{fffd}' | '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..));
    }
    junk as f32 > all as f32 * BROKEN_CHAR_RATIO
}

fn has_legacy_words(text: &str) -> bool {
    let (mut all, mut tcvn3, mut vni) = (0usize, 0usize, 0usize);
    for word in text.split_whitespace() {
        let chars: Vec<char> = word.nfc().collect();
        if chars.iter().any(|c| c.is_alphabetic()) {
            all += 1;
            tcvn3 += usize::from(has_tcvn3_mark(&chars));
            vni += usize::from(has_vni_mark(&chars));
        }
    }
    let over = |bad: usize, ratio: f32| bad >= BROKEN_MIN_WORDS && bad as f32 > all as f32 * ratio;
    over(tcvn3, BROKEN_WORD_RATIO) || over(vni, BROKEN_VNI_RATIO)
}

/// TCVN3 đọc theo Latin-1: `®iÒu kiÖn`, `v¸c`, `lµ`, `v«`. Chữ bình thường không có các ký hiệu này dính
/// vào chữ cái theo kiểu đó (`Windows®`, `«từ»`, `5µm` thì có).
fn has_tcvn3_mark(word: &[char]) -> bool {
    word.iter().enumerate().any(|(i, &c)| {
        let before = i > 0 && word[i - 1].is_alphabetic();
        let after = word.get(i + 1).is_some_and(|c| c.is_alphabetic());
        match c {
            '®' => after,
            '¨' | '©' | 'ª' | '«' | '¬' | 'µ' | '¶' | '¸' => before,
            '§' | '¹' | '»' | '¼' | '½' | '¾' => before && after,
            _ => false,
        }
    })
}

/// VNI đọc theo Latin-1: dấu là một chữ riêng sau nguyên âm, như `voïng`, `ñieàu`, `vieät`.
/// `toán`, `loài` có cùng hình dạng nên âm tiết đúng thì không tính.
fn has_vni_mark(word: &[char]) -> bool {
    let lower: Vec<char> = word.iter().flat_map(|c| c.to_lowercase()).collect();
    let after_vowel = |w: &[char]| {
        matches!(w[0], 'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'ô' | 'ö')
            && matches!(w[1], 'à'..='å' | 'è'..='ë' | 'ï' | 'õ' | 'ø'..='ü')
    };
    (lower.first() == Some(&'ñ') || lower.windows(2).any(after_vowel)) && {
        let letters: String = lower.iter().filter(|c| c.is_alphabetic()).collect();
        !is_vietnamese_syllable(&letters)
    }
}

/// Tỉ lệ từ là âm tiết tiếng Việt hoặc từ tiếng Anh hợp lệ, 0 đến 1. `None` khi có quá ít từ để chấm.
///
/// Chữ cái đơn lẻ, từ viết tắt (`GDP`) và số không được chấm; chữ lẫn số giữa từ (`t6i`) là hỏng.
pub fn valid_word_ratio(text: &str) -> Option<f32> {
    let (mut all, mut good) = (0usize, 0usize);
    for word in words(text) {
        if let Some(ok) = judge(&word) {
            all += 1;
            good += usize::from(ok);
        }
    }
    (all >= QUALITY_MIN_WORDS).then_some(good as f32 / all as f32)
}

/// Dãy chữ và số, dạng NFC, đã nối từ gạch cuối dòng. Giữ chữ hoa để nhận ra từ viết tắt.
fn words(text: &str) -> Vec<String> {
    let text: String = text.nfc().collect();
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut word = String::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let mut next = i + 1;
        if c.is_alphanumeric() {
            word.push(c);
        } else if let Some(j) = line_join(&chars, i) {
            next = j;
        } else if !is_invisible(c) && !word.is_empty() {
            out.push(std::mem::take(&mut word));
        }
        i = next;
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

/// `None`: không đủ căn cứ để chấm.
fn judge(word: &str) -> Option<bool> {
    let chars: Vec<char> = word.chars().collect();
    let letters = chars.iter().filter(|c| c.is_alphabetic()).count();
    if letters < 2 {
        return None;
    }
    let lower = word.to_lowercase();
    if letters < chars.len() {
        // `t6i` hỏng; `COVID19`, `x86`, `2024a` thì không biết.
        let inside = (chars.windows(3))
            .any(|w| w[0].is_alphabetic() && w[1].is_numeric() && w[2].is_alphabetic());
        return inside.then_some(false);
    }
    if is_vietnamese_syllable(&lower) || is_english_word(&lower) {
        return Some(true);
    }
    let acronym = letters <= 5 && chars.iter().all(|c| c.is_uppercase());
    (!acronym).then_some(false)
}

/// Độ tin cậy OCR của trang, 0 đến 1: trung bình theo từ, trọng số là độ dài. `words` là (chữ, tin cậy 0..100).
///
/// Dòng không phải từ của Tesseract (tin cậy âm, chữ rỗng) bị bỏ. Không có từ nào thì 1: trang trắng không
/// phải là trang mờ.
pub fn ocr_quality(words: &[(String, f32)]) -> f32 {
    let (mut sum, mut weight) = (0f64, 0f64);
    for (word, confidence) in words {
        let len = word.trim().chars().count() as f64;
        if len > 0.0 && *confidence >= 0.0 {
            sum += f64::from(confidence.min(100.0)) * len;
            weight += len;
        }
    }
    if weight == 0.0 {
        1.0
    } else {
        (sum / weight / 100.0) as f32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Vi,
    En,
    Mixed,
}

/// Đoán ngôn ngữ từ chữ đã trích, cho `doc_ref.lang`.
///
/// Đếm hai dấu hiệu khó nhầm: âm tiết có dấu tiếng Việt, và từ chức năng tiếng Anh không trùng âm tiết Việt.
/// `None` khi quá ít từ hoặc là thứ tiếng khác.
pub fn guess_lang(text: &str) -> Option<Lang> {
    let (mut all, mut vi, mut en) = (0usize, 0usize, 0usize);
    for word in words(text) {
        let word = word.to_lowercase();
        if word.chars().count() < 2 || !word.chars().all(char::is_alphabetic) {
            continue;
        }
        all += 1;
        if is_english_marker(&word) {
            en += 1;
        } else if !word.is_ascii() && is_vietnamese_syllable(&word) {
            vi += 1;
        }
    }
    if all < QUALITY_MIN_WORDS {
        return None;
    }
    // Trong văn bản thuần: khoảng 75% âm tiết Việt có dấu, khoảng 30% từ Anh là từ chức năng.
    let vi = vi as f32 / all as f32 / 0.75;
    let en = en as f32 / all as f32 / 0.30;
    if vi + en < 0.25 {
        return None;
    }
    match vi / (vi + en) {
        r if r > 0.85 => Some(Lang::Vi),
        r if r < 0.15 => Some(Lang::En),
        _ => Some(Lang::Mixed),
    }
}

/// Phụ âm đầu, dài trước ngắn sau. `gi` và `qu` xử lý riêng.
const ONSETS: [&str; 25] = [
    "ngh", "ch", "gh", "kh", "ng", "nh", "ph", "th", "tr", "b", "c", "d", "đ", "g", "h", "k", "l",
    "m", "n", "r", "s", "t", "v", "x", "p",
];

/// Vần viết không có dấu thanh.
static RIMES: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    "a ac ach ai am an ang anh ao ap at au ay ăc ăm ăn ăng ăp ăt âc âm ân âng âp ât âu ây \
     e ec em en eng eo ep et ê êch êm ên ênh êp êt êu \
     i ia ich iêc iêm iên iêng iêp iêt iêu im in inh ip it iu \
     o oa oac oach oai oam oan oang oanh oao oap oat oay oăc oăm oăn oăng oăt oc oe oen oeo oet oi om on \
     ong ooc oong op ot ô ôc ôi ôm ôn ông ôp ôt ơ ơi ơm ơn ơp ơt \
     u ua uân uâng uât uây uc uê uêch uên uênh uêt ui um un ung uôc uôi uôm uôn uông uôt uơ up ut \
     uy uya uych uyên uyêt uynh uyn uyt uyp uyu ư ưa ưc ưi ưm ưn ưng ươc ươi ươm ươn ương ươp ươt ươu ưt ưu \
     y yêm yên yêng yêt yêu ych yn ynh yp yt"
        .split_whitespace()
        .collect()
});

/// Âm tiết viết đúng luật: phụ âm đầu, vần, tối đa một dấu thanh; vần đóng bằng c, ch, p, t chỉ đi với
/// sắc và nặng. `word` ở dạng NFC, chữ thường.
fn is_vietnamese_syllable(word: &str) -> bool {
    // Âm tiết dài nhất là "nghiêng"
    if word.chars().nth(7).is_some() {
        return false;
    }
    let mut tone = None;
    let mut plain = String::with_capacity(word.len());
    for c in word.nfd() {
        match c {
            '\u{300}' | '\u{301}' | '\u{303}' | '\u{309}' | '\u{323}' => {
                if tone.replace(c).is_some() {
                    return false;
                }
            }
            _ => plain.push(c),
        }
    }
    let plain: String = plain.nfc().collect();
    let sharp = matches!(tone, Some('\u{301}' | '\u{323}'));
    let rime = |rime: &str| {
        let closed = rime.ends_with(['c', 'p', 't']) || rime.ends_with("ch");
        RIMES.contains(rime) && (sharp || !closed)
    };
    if let Some(rest) = plain.strip_prefix("qu") {
        return rime(rest);
    }
    if let Some(rest) = plain.strip_prefix("gi")
        && (rest.is_empty() || rime(rest))
    {
        return true;
    }
    let onset = ONSETS.iter().find(|o| plain.starts_with(**o));
    rime(onset.map_or(plain.as_str(), |o| &plain[o.len()..]))
}

/// `word` viết thường.
pub fn is_english_marker(word: &str) -> bool {
    ENGLISH_MARKERS.contains(&word)
}

/// Từ chức năng tiếng Anh không trùng với âm tiết tiếng Việt viết không dấu.
const ENGLISH_MARKERS: [&str; 62] = [
    "and", "are", "as", "at", "be", "been", "between", "both", "but", "by", "can", "could", "does",
    "each", "every", "for", "from", "given", "has", "have", "her", "his", "how", "if", "into",
    "is", "it", "its", "may", "more", "most", "must", "not", "of", "on", "one", "only", "or",
    "other", "our", "over", "she", "should", "such", "than", "that", "the", "their", "then",
    "there", "these", "they", "this", "through", "was", "we", "were", "when", "which", "will",
    "with", "would",
];

/// Từ hai chữ cái: luật cấu tạo không đủ để phân biệt với chữ rác.
const ENGLISH_SHORT: &str = "ad ah al am an as at ax be by co de do ed eg el em en eq et ex go he hi id ie if ii in is it iv \
     la le lo ma me mr ms mu my no nu of oh ok on op or os ox pa pi pp re so th ti to up us ut vi vs we xi ye";

/// Phụ âm được đứng đầu từ, ngoài một phụ âm đơn.
const ENGLISH_HEADS: &str = "bl br ch chl chr cl cr cz dr dw fl fr gh gl gn gr kh kl kn kr mn ph phr pl pn pr ps rh sc sch scl \
     scr sh shr sk sl sm sn sp sph spl spr sq st str sv sw th thr thw tr ts tw vl wh wr";

/// Cặp chữ hầu như không có trong từ tiếng Anh.
const ENGLISH_NEVER: &str = "bq bx cf cg cj cp cv cw cx dx fb fc fd fg fh fj fq fv fx fz gc gj gk gq gv gx \
     hj hx hz jb jc jd jf jg jh jj jk jl jm jn jp jq jr js jt jv jw jx jy jz kq kv kx kz lq lx mj mq mx mz pq pv pz \
     qa qb qc qd qe qf qg qh qi qj qk ql qm qn qo qp qq qr qs qt qv qw qx qy qz sx sz tj tq tx vb vc vd vf vg vh vj vk \
     vm vn vp vq vt vw vx vz wj wq wv wx wz xb xd xg xj xk xn xq xr xv xw xz yq yy zb zc zd zf zg zj zk zn zp zq \
     zr zs zv zw zx ii aa";

static SHORT: LazyLock<HashSet<&str>> =
    LazyLock::new(|| ENGLISH_SHORT.split_whitespace().collect());
static HEADS: LazyLock<HashSet<&str>> =
    LazyLock::new(|| ENGLISH_HEADS.split_whitespace().collect());
static NEVER: LazyLock<HashSet<&[u8]>> = LazyLock::new(|| {
    ENGLISH_NEVER
        .split_whitespace()
        .map(str::as_bytes)
        .collect()
});

/// Từ viết được trong tiếng Anh, theo luật nguyên âm và cách ghép phụ âm; không tra từ điển.
fn is_english_word(word: &str) -> bool {
    let bytes = word.as_bytes();
    if !bytes.iter().all(u8::is_ascii_lowercase) || bytes.len() > 24 {
        return false;
    }
    if bytes.len() < 3 {
        return SHORT.contains(word);
    }
    let vowel = |c: &u8| b"aeiouy".contains(c);
    let Some(head) = bytes.iter().position(vowel) else {
        return false;
    };
    let tail = bytes.iter().rev().position(vowel).unwrap_or(0);
    let run = |same: &dyn Fn(&u8) -> bool| bytes.split(|c| !same(c)).map(<[u8]>::len).max();
    (head < 2 || HEADS.contains(&word[..head]))
        && tail <= 4
        && !word.ends_with(['q', 'j'])
        && run(&|c| !vowel(c)).unwrap_or(0) <= 5
        && run(&vowel).unwrap_or(0) <= 4
        && bytes.windows(2).all(|w| !NEVER.contains(w))
        && bytes.windows(3).all(|w| w[0] != w[1] || w[1] != w[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    const VI: &str = "Kỳ vọng có điều kiện là phép chiếu trực giao lên không gian con các hàm đo được. \
        Nguyễn Huy Quỳnh giảng: nếu X và Y độc lập thì E[X | Y] = E[X], ngược lại chưa chắc đúng. \
        Hãy nghĩ kỹ về ý nghĩa của khái niệm này trước khi giở sang chương kế tiếp; những chỗ khuất khúc \
        thường nằm ở điều kiện khả tích, ví dụ như xoong nồi, quả quýt, thuở xưa, nghiêng ngả, tuýp thuốc.";
    const EN: &str = "The conditional expectation is an orthogonal projection onto the subspace of measurable \
        functions. We say that a sequence converges almost surely if the set of points where it fails to con-\n\
        verge has probability zero. Strength, rhythm and stiffness of the schedule matter; see Chapter 3 for \
        background, workflow, acquisition, development and textbook examples in PDF or HTML.";

    fn facts(text: &str) -> PageFacts<'_> {
        PageFacts {
            text,
            ..PageFacts::default()
        }
    }

    /// Chữ Việt viết bằng bảng mã TCVN3 mà đọc theo Latin-1.
    fn tcvn3(text: &str) -> String {
        const MAP: &str = "àµả¶ã·á¸ạ¹ă¨ằ»ẳ¼ẵ½ắ¾ặÆâ©ầÇẩÈẫÉấÊậËèÌẻÎẽÏéÐẹÑêªềÒểÓễÔếÕệÖì×ỉØĩÜíÝịÞòßỏáõâóãọäô«\
            ồåổæỗçốèộéơ¬ờêởëỡìớíợîùïủñũòúóụôư\u{ad}ừõửöữ÷ứøựùỳúỷûỹüýýỵþđ®Đ§";
        let map: Vec<char> = MAP.chars().collect();
        let swap = |c: char| map.chunks(2).find(|p| p[0] == c).map_or(c, |p| p[1]);
        text.chars().map(swap).collect()
    }

    #[test]
    fn normal_text_is_usable() {
        for text in [
            VI,
            EN,
            "",
            "  \n",
            "42",
            "Chương 3",
            "E[X] = ∑ xᵢ pᵢ, µ ≥ 0 ⇒ ½ ± 2×3",
        ] {
            assert_eq!(classify(&facts(text)), TextLayer::Usable, "{text}");
            // Trang có ảnh nền lớn và chữ quét tàng hình vẫn dùng được nếu chữ đúng
            let scan = PageFacts {
                image_coverage: 0.4,
                invisible_text: true,
                ..facts(text)
            };
            assert_eq!(classify(&scan), TextLayer::Usable, "{text}");
        }
        // Ký hiệu hợp lệ nằm cạnh chữ, và tiếng khác không dùng bảng mã cũ
        for text in [
            "Windows® và Office™ «từ này» dài 5µm, x² + y², §3, 1ª, C©",
            "Où est le théâtre de Noël ? Il a été créé en août, déjà près du château où naïf et poète.",
            "Der Bär über den Häusern träumt von süßen Äpfeln, größeren Flüssen und schönen Gärten.",
        ] {
            assert_eq!(classify(&facts(text)), TextLayer::Usable, "{text}");
        }
        // Dạng NFD do PDFium trả về
        let nfd: String = VI.nfd().collect();
        assert_eq!(
            classify(&PageFacts {
                invisible_text: true,
                ..facts(&nfd)
            }),
            TextLayer::Usable
        );
    }

    #[test]
    fn scans_without_text() {
        let page = |text, image_coverage| {
            classify(&PageFacts {
                image_coverage,
                ..facts(text)
            })
        };
        assert_eq!(page("", 1.0), TextLayer::NoText);
        assert_eq!(page("Trang 12", 0.51), TextLayer::NoText);
        assert_eq!(page("Trang 12", 0.5), TextLayer::Usable);
        assert_eq!(page(VI, 1.0), TextLayer::Usable);
        // 20 chữ cái là đủ
        assert_eq!(page("abcde abcde abcde abcd", 1.0), TextLayer::NoText);
        assert_eq!(page("abcde abcde abcde abcde", 1.0), TextLayer::Usable);
    }

    #[test]
    fn legacy_encodings() {
        for font in [
            ".VnTime",
            "ABCDEF+.VnTimeH",
            "VNI-Times",
            "XYZABC+vni-helve",
        ] {
            let fonts = ["Arial".to_owned(), font.to_owned()];
            let page = PageFacts {
                font_names: &fonts,
                ..facts("Ky vong")
            };
            assert_eq!(classify(&page), TextLayer::Broken, "{font}");
            // Trang trắng dùng font cũ thì không có gì để nhận dạng lại
            let blank = PageFacts { text: " ", ..page };
            assert_eq!(classify(&blank), TextLayer::Usable, "{font}");
        }
        let fonts = [
            "TimesNewRoman".to_owned(),
            "Vnu-Book".to_owned(),
            "é".to_owned(),
        ];
        let page = PageFacts {
            font_names: &fonts,
            ..facts(VI)
        };
        assert_eq!(classify(&page), TextLayer::Usable);

        // Tên font không còn: nhận ra từ chữ
        let vni = "Kyø voïng coù ñieàu kieän laø pheùp chieáu tröïc giao leân khoâng gian con caùc haøm ño ñöôïc";
        for text in [tcvn3(VI).as_str(), vni, &vni.to_uppercase()] {
            assert_eq!(classify(&facts(text)), TextLayer::Broken, "{text}");
        }
    }

    #[test]
    fn junk_characters() {
        let junk = |bad: usize| format!("{}{}", "\u{fffd}".repeat(bad), "a".repeat(100 - bad));
        assert_eq!(classify(&facts(&junk(5))), TextLayer::Usable);
        assert_eq!(classify(&facts(&junk(6))), TextLayer::Broken);
        assert_eq!(
            classify(&facts("\u{e001}\u{e002}\u{f0b7} a")),
            TextLayer::Broken
        );
    }

    #[test]
    fn embedded_scan_text() {
        let garbage = "Kj vqng c6 di6u ki§n lh phdp chi6u trgc giao l6n kh6ng gian con c6c hhm tlo dugc \
            nfiu X vh Y dQc lfp thi ngugc l?i chua chic tl0ng hfly nghi ki v6 f nghla cria kh6i niQm";
        let page = PageFacts {
            invisible_text: true,
            image_coverage: 1.0,
            ..facts(garbage)
        };
        assert_eq!(
            classify(&page),
            TextLayer::Broken,
            "{:?}",
            valid_word_ratio(garbage)
        );
        // Cùng chữ đó nhưng không phải lớp chữ quét thì mục 3 không áp dụng
        assert_eq!(classify(&facts(garbage)), TextLayer::Usable);
        // Quá ít từ thì không kết luận
        let few = PageFacts {
            text: "xqz tbw qqj vvk hjk zxc bnm",
            ..page
        };
        assert_eq!(classify(&few), TextLayer::Usable);
    }

    #[test]
    fn ratio_separates_text_from_noise() {
        for text in [VI, EN] {
            let ratio = valid_word_ratio(text).unwrap();
            assert!(ratio > 0.95, "{ratio} {text}");
        }
        assert_eq!(
            valid_word_ratio("một hai ba bốn năm sáu bảy tám chín"),
            None
        );
        assert_eq!(
            valid_word_ratio("x y z a b c 1 2 3 = + 4 5 6 GDP HTML"),
            None
        );
        let bad = "kỵỳ tbnq họng̀c vrq bơgz xiêr đuợcc ngk thưaz pqờ rtw zzqk";
        assert!(valid_word_ratio(bad).unwrap() < 0.3);
        // Bỏ dấu thanh ở vần đóng là sai chính tả tiếng Việt
        assert!(!is_vietnamese_syllable("viêt") && is_vietnamese_syllable("việt"));
    }

    #[test]
    fn syllables() {
        let good = "a ở ý uể oải nghiêng quyển quốc quý quỳnh gì gìn giếng giữ gia giặt khuya khuỷu xoong tuýp \
            thuở huýt đường ươm yêu yếm kỹ lý hoà hòa thuý thúy loét choắt tuần tuất ngoằn chuếnh bướu rượu nghỉ \
            ngoéo toong ếch ềnh kệch phịch xuyên tuyết hoắc quạc quành quẫy quen quét quê quở quăng quắt quân";
        for w in good.split_whitespace() {
            assert!(is_vietnamese_syllable(w), "{w}");
        }
        for w in [
            "đuợc",
            "nghiêngg",
            "ngh",
            "bcá",
            "kiếń",
            "sách-vở",
            "việc̀",
            "füh",
            "",
            "thưong",
            "cat",
        ] {
            assert!(!is_vietnamese_syllable(w), "{w}");
        }
    }

    #[test]
    fn ocr_quality_weights_by_length() {
        let w = |s: &str, c: f32| (s.to_owned(), c);
        assert_eq!(ocr_quality(&[]), 1.0);
        assert_eq!(ocr_quality(&[w("", 95.0), w("ab", -1.0)]), 1.0);
        assert_eq!(ocr_quality(&[w("vọng", 90.0)]), 0.9);
        let q = ocr_quality(&[w("a", 0.0), w("nghiêng ", 80.0), w("x", 250.0)]);
        assert!((q - (7.0 * 0.8 + 1.0) / 9.0).abs() < 1e-6, "{q}");
    }

    #[test]
    fn languages() {
        assert_eq!(guess_lang(VI), Some(Lang::Vi));
        assert_eq!(guess_lang(EN), Some(Lang::En));
        assert_eq!(guess_lang(&format!("{VI}\n{EN}")), Some(Lang::Mixed));
        assert_eq!(guess_lang(&VI.to_uppercase()), Some(Lang::Vi));
        assert_eq!(guess_lang("kỳ vọng"), None);
        assert_eq!(
            guess_lang(
                "Der Bär über den Häusern träumt von süßen Äpfeln, größeren Flüssen und Gärten"
            ),
            None
        );
        // Sách Việt có vài thuật ngữ Anh vẫn là tiếng Việt
        assert_eq!(
            guess_lang(&format!("{VI} (conditional expectation, almost surely)")),
            Some(Lang::Vi)
        );
    }
}
