//! Đổi giữa byte trên đĩa và chữ trong editor, giữ nguyên từng byte ở phần không sửa.

use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// BLAKE3 của byte thô trên đĩa.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Hash(pub [u8; 32]);

impl Hash {
    pub fn of(bytes: &[u8]) -> Self {
        Self(*blake3::hash(bytes).as_bytes())
    }
}

impl From<Hash> for String {
    fn from(h: Hash) -> String {
        blake3::Hash::from_bytes(h.0).to_hex().to_string()
    }
}

impl TryFrom<String> for Hash {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        blake3::Hash::from_hex(&s)
            .map(|h| Self(*h.as_bytes()))
            .map_err(|e| e.to_string())
    }
}

impl fmt::Debug for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", &String::from(*self)[..12])
    }
}

const BOM: &[u8] = b"\xEF\xBB\xBF";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Eol {
    #[default]
    Lf,
    Crlf,
    /// Một phần tử cho mỗi `\n`: `true` là CRLF.
    Mixed(Arc<[bool]>),
}

/// Kiểu file gốc: BOM và cách xuống dòng.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Format {
    bom: bool,
    eol: Eol,
}

/// Trả về chữ đã bỏ BOM, chỉ còn `\n`. `None` khi không phải UTF-8.
pub fn decode(bytes: &[u8]) -> Option<(String, Format)> {
    let (bom, body) = match bytes.strip_prefix(BOM) {
        Some(rest) => (true, rest),
        None => (false, bytes),
    };
    let body = std::str::from_utf8(body).ok()?;
    let flags: Vec<bool> = body
        .bytes()
        .enumerate()
        .filter(|&(_, b)| b == b'\n')
        .map(|(i, _)| i > 0 && body.as_bytes()[i - 1] == b'\r')
        .collect();
    let eol = if flags.iter().all(|f| !f) {
        Eol::Lf
    } else if flags.iter().all(|f| *f) {
        Eol::Crlf
    } else {
        Eol::Mixed(flags.into())
    };
    Some((body.replace("\r\n", "\n"), Format { bom, eol }))
}

impl Format {
    pub fn encode(&self, text: &str) -> Vec<u8> {
        let text = text.replace("\r\n", "\n");
        let mut out = Vec::with_capacity(text.len() + 3);
        if self.bom {
            out.extend_from_slice(BOM);
        }
        match &self.eol {
            Eol::Lf => out.extend_from_slice(text.as_bytes()),
            Eol::Crlf => out.extend_from_slice(text.replace('\n', "\r\n").as_bytes()),
            Eol::Mixed(flags) => {
                let mut line = 0;
                for &b in text.as_bytes() {
                    if b == b'\n' {
                        if flags.get(line).copied().unwrap_or(false) {
                            out.push(b'\r');
                        }
                        line += 1;
                    }
                    out.push(b);
                }
            }
        }
        out
    }

    /// Kiểu xuống dòng cho `new`, khi `self` đang ứng với `old`. Chỉ file lẫn hai kiểu mới cần:
    /// dòng ngoài vùng vừa sửa giữ kiểu cũ, dòng mới theo kiểu của dòng ngay trước.
    pub fn rebase(&self, old: &str, new: &str) -> Self {
        let Eol::Mixed(flags) = &self.eol else {
            return self.clone();
        };
        let (old, new) = (old.replace("\r\n", "\n"), new.replace("\r\n", "\n"));
        let (o, n) = (old.as_bytes(), new.as_bytes());
        let pre = o.iter().zip(n).take_while(|(a, b)| a == b).count();
        let room = o.len().min(n.len()) - pre;
        let suf = o
            .iter()
            .rev()
            .zip(n.iter().rev())
            .take(room)
            .take_while(|(a, b)| a == b)
            .count();
        let count = |s: &[u8]| s.iter().filter(|&&b| b == b'\n').count();
        let head = count(&o[..pre]);
        let tail = count(&o[o.len() - suf..]);
        let middle = count(&n[pre..n.len() - suf]);
        let near = head
            .checked_sub(1)
            .and_then(|i| flags.get(i))
            .or(flags.first())
            .copied()
            .unwrap_or(false);
        let mut next = Vec::with_capacity(head + middle + tail);
        next.extend_from_slice(&flags[..head]);
        next.extend(std::iter::repeat_n(near, middle));
        next.extend_from_slice(&flags[flags.len() - tail..]);
        Self {
            bom: self.bom,
            eol: Eol::Mixed(next.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nap_roi_ghi_giu_nguyen_byte() {
        for s in [
            "",
            "a",
            "a\n",
            "a\r\nb\r\n",
            "\u{feff}a\r\nb",
            "a\nb\r\nc\n\r\n",
            "$$\r\nx\n$$\r\n",
            "a\rb\n",
        ] {
            let (t, f) = decode(s.as_bytes()).unwrap();
            assert_eq!(f.encode(&t), s.as_bytes(), "{s:?}");
        }
        assert!(decode(&[0xff, 0xfe]).is_none());
    }

    #[test]
    fn file_lan_hai_kieu_chi_doi_dong_vua_sua() {
        let raw = "một\r\nhai\nba\r\nbốn\nnăm\r\n";
        let (t, f) = decode(raw.as_bytes()).unwrap();
        let one = t.replace("ba", "ba\nthêm");
        let f1 = f.rebase(&t, &one);
        assert_eq!(
            f1.encode(&one),
            "một\r\nhai\nba\r\nthêm\r\nbốn\nnăm\r\n".as_bytes()
        );
        let two = one.replace("hai\n", "");
        let f2 = f1.rebase(&one, &two);
        assert_eq!(
            f2.encode(&two),
            "một\r\nba\r\nthêm\r\nbốn\nnăm\r\n".as_bytes()
        );
    }
}
