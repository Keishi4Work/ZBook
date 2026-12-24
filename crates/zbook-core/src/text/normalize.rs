//! Chuẩn hóa chữ để đánh chỉ mục, tìm, và kiểm trích dẫn. Cả ba dùng **cùng** một hàm (07 mục 3.4).
//!
//! FTS5 không đổi `đ` thành `d`, nên việc bỏ dấu nằm ở đây.

use std::ops::Range;
use std::sync::LazyLock;
use unicode_normalization::char::{
    canonical_combining_class, compose, decompose_canonical, decompose_compatible,
    is_combining_mark,
};
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

/// Giữ dấu (cột `body`) hay bỏ dấu (cột `fold`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// NFC, chữ thường, nối từ gạch cuối dòng, mỗi dãy khoảng trắng (gồm `\n`) thành một dấu cách,
    /// chữ ghép (`ﬁ`) và chữ toán (`𝐸`) thành chữ thường gặp.
    Body,
    /// Như `Body`, rồi bỏ dấu và `đ` thành `d`.
    Fold,
}

/// Chuỗi đã chuẩn hóa kèm ánh xạ về chuỗi gốc. Mọi vị trí đếm theo **ký tự Unicode**, không phải byte.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Normalized {
    pub text: String,
    /// `map[i]` là vị trí trong chuỗi gốc của ký tự thứ `i` trong `text`. Không giảm.
    /// Phần tử cuối là độ dài (ký tự) của chuỗi gốc, nên `map.len() == số ký tự + 1`.
    pub map: Vec<u32>,
    /// Chỗ có ký tự gốc bị bỏ, như gạch nối cuối dòng: (vị trí trong `text`, điểm cuối trong chuỗi gốc
    /// của ký tự đứng ngay trước). Tăng dần theo cả hai.
    cuts: Vec<(u32, u32)>,
}

impl Normalized {
    /// Đổi một khoảng ký tự của `text` về khoảng ký tự của chuỗi gốc. Không kéo theo gạch nối hay
    /// ký tự ẩn nằm ngay sau khoảng.
    pub fn to_source(&self, range: Range<u32>) -> Range<u32> {
        let Some(last) = self.map.len().checked_sub(1) else {
            return 0..0;
        };
        let from = (range.start as usize).min(last);
        let mut to = (range.end as usize).min(last);
        let start = self.map[from];
        if to <= from {
            return start..start;
        }
        // Khoảng dừng giữa một ký tự gốc đã tách thành nhiều (`ﬁ`) thì lấy trọn ký tự đó.
        while to < last && self.map[to] == self.map[to - 1] {
            to += 1;
        }
        let end = match self.cuts.binary_search_by_key(&(to as u32), |c| c.0) {
            Ok(at) => self.cuts[at].1,
            Err(_) => self.map[to],
        };
        start..end.max(start)
    }
}

/// Chuẩn hóa kèm ánh xạ.
pub fn normalize(src: &str, form: Form) -> Normalized {
    let mut out = Sink::<true>::with_capacity(src.len());
    let len = run(src, form, &mut out);
    out.map.push(len);
    Normalized {
        text: out.text,
        map: out.map,
        cuts: out.cuts,
    }
}

/// Như [`normalize`] nhưng chỉ lấy chuỗi; dùng cho cột FTS và so tên file.
pub fn normalize_str(src: &str, form: Form) -> String {
    let mut out = Sink::<false>::with_capacity(src.len());
    run(src, form, &mut out);
    out.text
}

/// Có dấu tiếng Việt hoặc chữ `đ` không. Từ có dấu tìm ở `body` trước (07 mục 6.2).
pub fn has_diacritics(s: &str) -> bool {
    s.chars().any(|c| {
        if c.is_ascii() {
            return false;
        }
        if is_accent(c) {
            return true;
        }
        let (body, fold) = (BODY.get(c), FOLD.get(c));
        match (body, fold) {
            (Some(b), Some(f)) => b != f,
            _ => {
                let mut accented = false;
                decompose_canonical(c, |d| accented |= is_accent(d));
                accented
            }
        }
    })
}

/// Tách từ đúng luật của tokenizer `unicode61`: dãy chữ và số. Trả về khoảng ký tự.
pub fn tokens(normalized: &str) -> Vec<Range<u32>> {
    token_slices(normalized).map(|t| t.range).collect()
}

/// Một từ kèm vị trí ký tự của nó.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Token<'a> {
    pub range: Range<u32>,
    pub text: &'a str,
}

/// Như [`tokens`], kèm chữ của từng từ.
pub(crate) fn token_slices(s: &str) -> impl Iterator<Item = Token<'_>> {
    let mut chars = s.char_indices();
    let mut at = 0u32;
    std::iter::from_fn(move || {
        let (from_byte, from) = loop {
            let (b, c) = chars.next()?;
            at += 1;
            if is_token_char(c) {
                break (b, at - 1);
            }
        };
        let to_byte = loop {
            match chars.next() {
                None => break s.len(),
                Some((_, c)) if is_token_char(c) || is_token_mark(c) => at += 1,
                Some((b, _)) => {
                    at += 1;
                    return Some(Token {
                        range: from..at - 1,
                        text: &s[from_byte..b],
                    });
                }
            }
        };
        Some(Token {
            range: from..at,
            text: &s[from_byte..to_byte],
        })
    })
}

/// Loại `L*`, `N*`, `Co` như mặc định của `unicode61`.
pub(crate) fn is_token_char(c: char) -> bool {
    match c {
        '\0'..='\x7f' => c.is_ascii_alphanumeric(),
        '\u{80}'..='\u{2ff}' | '\u{1e00}'..='\u{1fff}' => c.is_alphanumeric(),
        // `is_alphanumeric` nhận cả dấu nguyên âm và chữ trong vòng tròn; `unicode61` thì không.
        '\u{24b6}'..='\u{24e9}' | '\u{1f130}'..='\u{1f189}' => false,
        '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{ffffd}' => true,
        _ => c.is_alphanumeric() && !is_combining_mark(c),
    }
}

/// Dấu rời được phép nằm trong từ, chép từ `sqlite3Fts5UnicodeIsdiacritic`.
fn is_token_mark(c: char) -> bool {
    match c as u32 {
        u @ 768..800 => 0x0802_9FDF_u32 >> (u - 768) & 1 == 1,
        u @ 800..=817 => 0x0003_61F8_u32 >> (u - 800) & 1 == 1,
        _ => false,
    }
}

/// Dấu bị bỏ ở `Form::Fold`. Dấu nguyên âm của các hệ chữ khác không nằm trong nhóm này.
fn is_accent(c: char) -> bool {
    matches!(c,
        '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}'
        | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}')
}

/// Gạch nối mềm. PDFium trả U+0002 hoặc U+FFFE ở chỗ nó đã nối dòng.
fn is_soft_hyphen(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{2}' | '\u{fffe}')
}

/// Ký tự không nhìn thấy, bỏ hẳn khi chuẩn hóa.
pub(crate) fn is_invisible(c: char) -> bool {
    is_soft_hyphen(c) || matches!(c, '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}')
}

/// Vùng riêng và ký hiệu mới hơn bảng Unicode của SQLite. `unicode61` coi chúng là chữ, nên dấu đầu
/// dòng của Word (`U+F0B7`) dính vào từ đứng sau và làm từ đó không tìm được. Đổi thành dấu cách.
fn is_unindexable(c: char) -> bool {
    matches!(c,
        '\u{20ba}'..='\u{20cf}' | '\u{23f4}'..='\u{23ff}' | '\u{2427}'..='\u{243f}' | '\u{2700}'
        | '\u{2b4d}'..='\u{2bff}' | '\u{2e3c}'..='\u{2e7f}' | '\u{e000}'..='\u{f8ff}'
        | '\u{1f000}'..='\u{1fbff}' | '\u{f0000}'..)
}

/// Nếu `chars[i]` là gạch nối cuối dòng thì trả về vị trí từ được viết tiếp.
/// "Việt-\nNam" giữ gạch nối; gạch nối mềm thì luôn nối.
pub(crate) fn line_join(chars: &[char], i: usize) -> Option<usize> {
    let soft = is_soft_hyphen(chars[i]);
    if !soft && !matches!(chars[i], '-' | '\u{2010}') {
        return None;
    }
    let prev = chars[..i].iter().rev().find(|c| !is_combining_mark(**c))?;
    let mut newline = false;
    let mut j = i + 1;
    while let Some(&c) = chars.get(j) {
        match c {
            '\n' if newline => return None,
            '\n' => newline = true,
            c if c.is_whitespace() || is_invisible(c) => {}
            _ => break,
        }
        j += 1;
    }
    let next = chars.get(j)?;
    let word = prev.is_alphabetic() && next.is_alphabetic();
    (newline && word && (soft || !next.is_uppercase() || prev.is_uppercase())).then_some(j)
}

struct Sink<const MAP: bool> {
    text: String,
    map: Vec<u32>,
    cuts: Vec<(u32, u32)>,
    last: char,
}

impl<const MAP: bool> Sink<MAP> {
    fn with_capacity(bytes: usize) -> Self {
        Self {
            text: String::with_capacity(bytes),
            map: Vec::with_capacity(if MAP { bytes + 1 } else { 0 }),
            cuts: Vec::new(),
            last: '\0',
        }
    }

    #[inline]
    fn push(&mut self, c: char, at: usize) {
        self.text.push(c);
        self.last = c;
        if MAP {
            self.map.push(at as u32);
        }
    }

    /// Ghi nhận ký tự gốc bị bỏ, bắt đầu từ `at`.
    fn cut(&mut self, at: usize) {
        if MAP {
            let here = self.map.len() as u32;
            if here > 0 && self.cuts.last().is_none_or(|c| c.0 != here) {
                self.cuts.push((here, at as u32));
            }
        }
    }
}

/// Trả về số ký tự của `src`.
fn run<const MAP: bool>(src: &str, form: Form, out: &mut Sink<MAP>) -> u32 {
    let chars: Vec<char> = src.chars().collect();
    let table: &Table = match form {
        Form::Body => &BODY,
        Form::Fold => &FOLD,
    };
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        // Đường nhanh cho hầu hết chữ Latin và tiếng Việt dạng NFC.
        if let Some(one) = table.get(c)
            && c != '-'
            && chars.get(i + 1).is_none_or(|n| ends_cluster(*n))
        {
            out.push(one, i);
            i += 1;
            continue;
        }
        if c.is_whitespace() || is_unindexable(c) {
            if out.last != ' ' {
                out.push(' ', i);
            }
            i += 1;
            continue;
        }
        if matches!(c, '-' | '\u{2010}') || is_invisible(c) {
            if let Some(j) = line_join(&chars, i) {
                out.cut(i);
                i = j;
                continue;
            }
            if is_invisible(c) {
                out.cut(i);
                i += 1;
                continue;
            }
        }
        let mut j = i + 1;
        while let Some(&n) = chars.get(j) {
            if joins_previous(n) {
                j += 1;
            } else if is_invisible(n)
                && let Some(k) = chars[j..].iter().position(|&c| !is_invisible(c))
                && joins_previous(chars[j + k])
            {
                j += k + 1;
            } else {
                break;
            }
        }
        match table.get(c) {
            Some(one) if j == i + 1 => out.push(one, i),
            Some(one) => match fast_cluster(one, &chars[i + 1..j], form) {
                Some(one) => out.push(one, i),
                None => cluster(&chars[i..j], form, |x| out.push(x, i)),
            },
            None => cluster(&chars[i..j], form, |x| out.push(x, i)),
        }
        i = j;
    }
    chars.len() as u32
}

/// Ký tự chắc chắn không gộp với ký tự đứng trước; `false` là chưa biết.
fn ends_cluster(c: char) -> bool {
    match c {
        '\u{2}' | '\u{ad}' => false,
        '\0'..='\u{2ff}' | '\u{1e00}'..='\u{1fff}' => true,
        _ => false,
    }
}

/// Ký tự có thể gộp với ký tự đứng trước khi sang NFC.
fn joins_previous(c: char) -> bool {
    match c {
        '\0'..='\u{2ff}' | '\u{1e00}'..='\u{20cf}' => false,
        '\u{300}'..='\u{36f}' => true,
        _ => {
            canonical_combining_class(c) != 0
                || is_nfc_quick(std::iter::once(c)) == IsNormalized::Maybe
        }
    }
}

/// Chữ cái kèm dấu rời (NFD) hay gặp nhất, không cần cấp phát.
fn fast_cluster(base: char, marks: &[char], form: Form) -> Option<char> {
    match form {
        Form::Body => marks.iter().try_fold(base, |b, &m| compose(b, m)),
        Form::Fold => marks.iter().all(|&m| is_accent(m)).then_some(base),
    }
}

/// Chuẩn hóa một chữ cái cùng các dấu đi sau nó.
fn cluster(src: &[char], form: Form, mut emit: impl FnMut(char)) {
    let mut lower = Vec::with_capacity(src.len() + 2);
    for &c in src.iter().filter(|c| !is_invisible(**c)) {
        let mut add = |c: char| lower.extend(c.to_lowercase().map(plain_variant));
        if has_plain_letters(c) {
            decompose_compatible(c, add);
        } else {
            add(c);
        }
    }
    for c in lower.into_iter().nfc() {
        match form {
            // Dấu mà `unicode61` coi là chỗ ngắt từ thì bỏ, để hai cột luôn cùng số từ.
            Form::Body if is_accent(c) && !is_token_mark(c) => {}
            Form::Body => emit(c),
            Form::Fold => {
                let mut accented = false;
                decompose_canonical(c, |d| accented |= is_accent(d));
                if accented {
                    decompose_canonical(c, |d| {
                        if !is_accent(d) {
                            emit(plain_letter(d));
                        }
                    });
                } else {
                    emit(plain_letter(c));
                }
            }
        }
    }
}

/// Chữ ghép (`ﬁ`) và chữ toán (`𝐸`, `ℝ`): thay bằng chữ thường gặp ở cả hai dạng.
fn has_plain_letters(c: char) -> bool {
    matches!(c,
        '\u{fb00}'..='\u{fb06}' | '\u{1d400}'..='\u{1d7ff}'
        | 'ℂ' | 'ℊ'..='ℎ' | 'ℐ'..='ℓ' | 'ℕ' | 'ℙ'..='ℝ' | 'ℤ' | 'ℨ' | 'ℬ' | 'ℭ'
        | 'ℯ'..='ℱ' | 'ℳ' | 'ℴ' | 'ⅅ'..='ⅉ')
}

/// Biến thể mà `unicode61` gộp nhưng `to_lowercase` thì không, như `ϕ` và `φ`.
fn plain_variant(c: char) -> char {
    match c {
        'µ' => 'μ',
        'ſ' => 's',
        'ẛ' => 'ṡ',
        'ς' => 'σ',
        'ϐ' => 'β',
        'ϑ' => 'θ',
        'ϕ' => 'φ',
        'ϖ' => 'π',
        'ϰ' => 'κ',
        'ϱ' => 'ρ',
        'ϵ' => 'ε',
        _ => c,
    }
}

/// Chữ cái có nét gạch: Unicode không coi là chữ kèm dấu.
fn plain_letter(c: char) -> char {
    match c {
        // `ð` hay bị dùng nhầm cho `đ` trong tài liệu tiếng Việt cũ.
        'đ' | 'ð' => 'd',
        'ł' => 'l',
        'ø' => 'o',
        'ı' => 'i',
        _ => c,
    }
}

const LATIN: usize = 0x250;
const LATIN_MORE: usize = 0x1e00;

static BODY: LazyLock<Table> = LazyLock::new(|| Table::new(Form::Body));
static FOLD: LazyLock<Table> = LazyLock::new(|| Table::new(Form::Fold));

/// Kết quả tính sẵn cho chữ Latin, đủ mọi chữ tiếng Việt dạng NFC. Không có khoảng trắng và ký tự ẩn.
struct Table([char; LATIN + 0x100]);

impl Table {
    fn new(form: Form) -> Self {
        let mut out = ['\0'; LATIN + 0x100];
        for (i, slot) in out.iter_mut().enumerate() {
            let code = if i < LATIN { i } else { i - LATIN + LATIN_MORE };
            let Some(c) = char::from_u32(code as u32).filter(|c| !c.is_whitespace()) else {
                continue;
            };
            let mut got = Vec::new();
            cluster(&[c], form, |x| got.push(x));
            if let [one] = got[..] {
                *slot = one;
            }
        }
        Self(out)
    }

    /// `None`: phải đi đường chậm.
    #[inline]
    fn get(&self, c: char) -> Option<char> {
        let u = c as usize;
        let i = match u {
            0..LATIN => u,
            LATIN_MORE..0x1f00 => u - LATIN_MORE + LATIN,
            _ => return None,
        };
        Some(self.0[i]).filter(|c| *c != '\0')
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn body(s: &str) -> String {
        normalize_str(s, Form::Body)
    }

    fn fold(s: &str) -> String {
        normalize_str(s, Form::Fold)
    }

    fn slice(s: &str, r: Range<u32>) -> String {
        s.chars().skip(r.start as usize).take(r.len()).collect()
    }

    /// Tìm `needle` (đã chuẩn hóa) trong `src` rồi trả về chữ gốc tương ứng.
    fn found(src: &str, needle: &str, form: Form) -> Option<String> {
        let n = normalize(src, form);
        let at = n.text.find(needle)?;
        let from = n.text[..at].chars().count() as u32;
        let len = needle.chars().count() as u32;
        Some(slice(src, n.to_source(from..from + len)))
    }

    #[test]
    fn forms() {
        // (gốc, Body, Fold)
        let cases = [
            ("Kỳ Vọng", "kỳ vọng", "ky vong"),
            ("ĐƯỜNG đi", "đường đi", "duong di"),
            (
                "d\u{31b}\u{309} E\u{302}\u{301}",
                "d\u{31b}\u{309} ế",
                "d e",
            ),
            ("E\u{323}\u{302} e\u{302}\u{323}", "ệ ệ", "e e"),
            ("chuyển-\nđổi", "chuyểnđổi", "chuyendoi"),
            ("infor- \r\n  mation", "information", "information"),
            ("INFOR-\nMATION", "information", "information"),
            ("Việt-\nNam", "việt- nam", "viet- nam"),
            ("Việt\u{ad}\nNam", "việtnam", "vietnam"),
            ("đa\u{ad}thức", "đathức", "dathuc"),
            ("chuyển\u{fffe}đổi", "chuyểnđổi", "chuyendoi"),
            ("2010-\n2020", "2010- 2020", "2010- 2020"),
            ("hết-\n\nmở", "hết- mở", "het- mo"),
            ("- a\n- b", "- a - b", "- a - b"),
            ("a \n\t b\u{a0}c", "a b c", "a b c"),
            (
                "ﬁnite eﬀect oﬃce",
                "finite effect office",
                "finite effect office",
            ),
            ("İstanbul", "i\u{307}stanbul", "istanbul"),
            ("𝐸[𝑋] ∈ ℝ, ℓ", "e[x] ∈ r, l", "e[x] ∈ r, l"),
            ("Erdős Łoś Ðại", "erdős łoś ðại", "erdos los dai"),
            ("ΟΔΟΣ ὁδός ϕ µ", "οδοσ ὁδόσ φ μ", "οδοσ οδοσ φ μ"),
            ("\u{f0b7}Kỳ", " kỳ", " ky"),
            ("x\u{305}y", "xy", "xy"),
            ("한국 か\u{3099}", "한국 が", "한국 が"),
            ("\u{1112}\u{1161}\u{11ab}", "한", "한"),
            ("", "", ""),
        ];
        for (src, b, f) in cases {
            assert_eq!(body(src), b, "body của {src:?}");
            assert_eq!(fold(src), f, "fold của {src:?}");
        }
    }

    #[test]
    fn maps_back_to_the_exact_source() {
        let cases = [
            ("Về kỳ vọng.", "ky vong", "kỳ vọng"),
            ("Con đường dài", "duong", "đường"),
            (
                "ve\u{302}\u{300} E\u{302}\u{301}m",
                "em",
                "E\u{302}\u{301}m",
            ),
            ("sự chuyển-\nđổi này", "chuyendoi", "chuyển-\nđổi"),
            // Không tô lây sang gạch nối đứng sau
            ("sự chuyển-\nđổi này", "chuyen", "chuyển"),
            ("sự chuyển-\nđổi này", "doi", "đổi"),
            ("đa\u{ad}", "da", "đa"),
            ("deﬁne", "f", "ﬁ"),
            ("deﬁne", "ine", "ﬁne"),
            ("deﬁne", "def", "deﬁ"),
            ("a  \n b", "a b", "a  \n b"),
            ("a  \n b", "a", "a"),
        ];
        for (src, needle, want) in cases {
            assert_eq!(
                found(src, needle, Form::Fold).as_deref(),
                Some(want),
                "{src:?}"
            );
        }
    }

    #[test]
    fn to_source_never_panics() {
        assert_eq!(Normalized::default().to_source(0..5), 0..0);
        let n = normalize("ab", Form::Body);
        assert_eq!(n.map, [0, 1, 2]);
        assert_eq!(n.to_source(1..1), 1..1);
        assert_eq!(n.to_source(1..99), 1..2);
        assert_eq!(n.to_source(50..99), 2..2);
    }

    #[test]
    fn diacritics() {
        for s in ["đ", "Đ", "ề", "e\u{302}", "ky vọng", "ǖ"] {
            assert!(has_diacritics(s), "{s}");
        }
        for s in ["", "ky vong", "E[X] = 1", "σ", "字", "“”…"] {
            assert!(!has_diacritics(s), "{s}");
        }
    }

    #[test]
    fn splits_like_unicode61() {
        let cases: [(&str, &[&str]); 8] = [
            ("kỳ vọng, có-điều", &["kỳ", "vọng", "có", "điều"]),
            ("e[x|y]=0,5", &["e", "x", "y", "0", "5"]),
            ("x² a_b", &["x²", "a", "b"]),
            ("n\u{308}a \u{301}b", &["n\u{308}a", "b"]),
            ("ⓐb ½", &["b", "½"]),
            ("\u{fffd}a\u{0}b", &["a", "b"]),
            ("", &[]),
            (" .,! ", &[]),
        ];
        for (src, want) in cases {
            let got: Vec<_> = token_slices(src).collect();
            assert_eq!(
                got.iter().map(|t| t.text).collect::<Vec<_>>(),
                want,
                "{src:?}"
            );
            for t in got {
                assert_eq!(slice(src, t.range), t.text);
            }
        }
    }

    /// Hai cột FTS phải cùng số từ, nếu không cụm từ khớp ở cột này mà trượt ở cột kia.
    #[test]
    fn body_and_fold_align_for_every_char() {
        for c in '\0'..=char::MAX {
            let s = format!("{c}a{c}b");
            let (b, f) = (body(&s), fold(&s));
            assert_eq!(tokens(&b).len(), tokens(&f).len(), "{c:?} {b:?} {f:?}");
        }
    }

    #[test]
    fn nfd_and_nfc_agree() {
        let text = "Đường thẳng Ệ ở giữa, nghiễm nhiên; ƯỚC lượng tuyệt đối";
        let nfd: String = text.nfd().collect();
        for form in [Form::Body, Form::Fold] {
            assert_eq!(normalize_str(text, form), normalize_str(&nfd, form));
        }
        assert_eq!(body(text), text.to_lowercase());
    }

    fn messy() -> impl Strategy<Value = String> {
        prop_oneof![
            3 => "[a-zđàảãáạăằẳẵắặâầẩẫấậêềểễếệôồổỗốộơờởỡớợưừửữứự A-ZĐẾỆ.,\n-]{0,60}",
            1 => proptest::collection::vec(
                proptest::sample::select(
                    "aAđĐeE êƠ\u{300}\u{301}\u{302}\u{323}\u{305}-\n\u{ad}\u{200b}ﬁİ𝐸ϕΣ1²_\"か\u{3099}\u{e000}"
                        .chars().collect::<Vec<_>>()),
                0..40).prop_map(|v| v.into_iter().collect()),
            1 => any::<String>(),
        ]
    }

    proptest! {
        #[test]
        fn map_is_well_formed(src in messy()) {
            let len = src.chars().count() as u32;
            for form in [Form::Body, Form::Fold] {
                let n = normalize(&src, form);
                prop_assert_eq!(&n.text, &normalize_str(&src, form));
                prop_assert_eq!(n.map.len(), n.text.chars().count() + 1);
                prop_assert_eq!(*n.map.last().unwrap(), len);
                prop_assert!(n.map.is_sorted());
                prop_assert!(n.text.chars().all(|c| c.to_lowercase().eq([c])));
            }
        }

        /// Mỗi từ tìm được trên bản đã chuẩn hóa trỏ về đúng chữ gốc: chuẩn hóa lại đoạn gốc ra đúng từ đó.
        #[test]
        fn words_map_back(src in messy()) {
            for form in [Form::Body, Form::Fold] {
                let n = normalize(&src, form);
                for t in token_slices(&n.text) {
                    let back = slice(&src, n.to_source(t.range.clone()));
                    let again = normalize_str(&back, form);
                    let word = token_slices(&again).find(|w| w.text.contains(t.text));
                    prop_assert!(word.is_some(), "{:?} -> {:?}", t.text, &back);
                    // Chỉ được dư khi từ dừng giữa một ký tự gốc bị tách (`ﬃ`).
                    prop_assert!(word.unwrap().range.len() <= t.range.len() + 2, "{:?} {:?}", t.text, &back);
                }
            }
        }

        #[test]
        fn body_then_fold_is_fold(src in "[a-zA-ZđĐàáảãạêếệôốộơớợưứự .,\n-]{0,60}") {
            prop_assert_eq!(fold(&body(&src)), fold(&src));
            prop_assert_eq!(body(&body(&src)), body(&src));
        }

        #[test]
        fn body_and_fold_have_the_same_words(src in messy()) {
            let (b, f) = (body(&src), fold(&src));
            let folded: Vec<String> = token_slices(&b).map(|t| fold(t.text)).collect();
            let direct: Vec<&str> = token_slices(&f).map(|t| t.text).collect();
            prop_assert_eq!(folded, direct);
        }
    }
}
