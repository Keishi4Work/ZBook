//! Trích dẫn hai chiều ở tầng dữ liệu (`docs/07` mục 3.5, 8.4): dựng khối trích dẫn, và quét note
//! ra các dòng cho bảng `note_link` để vẽ dấu ở lề PDF.
//!
//! Trong link, trang đếm từ 1 như người đọc thấy; ngoài link, trang đếm từ 0.

use std::fmt::Write;

/// Đích của một link `zbook://doc/…`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocLink {
    /// 8 byte đầu của hash file PDF.
    pub doc_prefix: [u8; 8],
    pub page: u32,
    /// Trang cuối, khác `page` khi đoạn vắt trang.
    pub end_page: u32,
    pub start: u32,
    pub end: u32,
    pub text_rev: u32,
}

/// Một link tìm thấy trong note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteLink {
    /// Dòng trong note, từ 0.
    pub line: u32,
    /// Thứ tự link trong dòng, từ 0.
    pub link_no: u32,
    pub target: DocLink,
    /// Nguyên văn trong khối `>` ngay trên link; rỗng khi link không nằm trong khối trích dẫn.
    pub quote: String,
}

impl DocLink {
    pub fn to_url(&self) -> String {
        let mut s = String::from("zbook://doc/");
        for b in self.doc_prefix {
            let _ = write!(s, "{b:02x}");
        }
        let _ = write!(s, "?p={}", self.page + 1);
        if self.end_page != self.page {
            let _ = write!(s, "&p2={}", self.end_page + 1);
        }
        let _ = write!(s, "&s={}&e={}&r={}", self.start, self.end, self.text_rev);
        s
    }

    /// `None` khi link hỏng. Người dùng sửa tay được note, nên không được panic với bất kì chuỗi nào.
    pub fn parse(url: &str) -> Option<Self> {
        let (hash, query) = url.strip_prefix("zbook://doc/")?.split_once('?')?;
        if hash.len() != 16 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let doc_prefix = u64::from_str_radix(hash, 16).ok()?.to_be_bytes();
        let get = |key: &str| {
            query
                .split('&')
                .filter_map(|kv| kv.split_once('='))
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.parse::<u32>())
        };
        let page = get("p")?.ok()?.checked_sub(1)?;
        let end_page = match get("p2") {
            Some(v) => v.ok()?.checked_sub(1)?,
            None => page,
        };
        let or_zero = |key| get(key).map_or(Some(0), |v| v.ok());
        let link = Self {
            doc_prefix,
            page,
            end_page,
            start: or_zero("s")?,
            end: or_zero("e")?,
            text_rev: or_zero("r")?,
        };
        (end_page >= page).then_some(link)
    }
}

/// Khối markdown cho một đoạn trích. Mở bằng app khác vẫn đọc được.
pub fn excerpt_block(quote: &str, doc_title: &str, target: &DocLink) -> String {
    let mut out = String::new();
    for line in quote.trim().lines() {
        let line = line.trim_end();
        out.push_str(if line.is_empty() { ">" } else { "> " });
        out.push_str(line);
        out.push('\n');
    }
    // Tên file có thể chứa ngoặc vuông, sẽ làm vỡ link.
    let title: String = doc_title
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .flat_map(|c| {
            matches!(c, '[' | ']' | '\\')
                .then_some('\\')
                .into_iter()
                .chain([c])
        })
        .collect();
    let pages = if target.end_page == target.page {
        format!("tr. {}", target.page + 1)
    } else {
        format!("tr. {}-{}", target.page + 1, target.end_page + 1)
    };
    let _ = writeln!(out, "> [{title}, {pages}]({})", target.to_url());
    out
}

/// Mọi link `zbook://` hợp lệ trong note.
pub fn scan(text: &str) -> Vec<NoteLink> {
    let mut out = vec![];
    let mut quote: Vec<&str> = vec![];
    let mut fence: Option<&str> = None;
    for (line_no, raw) in text.lines().enumerate() {
        let line = raw.trim_start();
        let mark = ["```", "~~~"].into_iter().find(|m| line.starts_with(m));
        match (fence, mark) {
            (None, Some(m)) => {
                fence = Some(m);
                quote.clear();
                continue;
            }
            (Some(open), Some(m)) if open == m => {
                fence = None;
                continue;
            }
            (Some(_), _) => continue,
            _ => {}
        }
        let quoted = line
            .strip_prefix('>')
            .map(|l| l.strip_prefix(' ').unwrap_or(l));
        if quoted.is_none() {
            quote.clear();
        }
        let mut rest = line;
        let mut link_no = 0;
        while let Some(at) = rest.find("](zbook://") {
            let url = &rest[at + 2..];
            let Some(end) = url.find(')') else { break };
            if let Some(target) = DocLink::parse(&url[..end]) {
                out.push(NoteLink {
                    line: line_no as u32,
                    link_no,
                    target,
                    quote: quote.join("\n").trim().to_owned(),
                });
                link_no += 1;
            }
            rest = &url[end..];
        }
        match quoted {
            // Dòng nguồn khép đoạn trích lại; đoạn sau trong cùng khối `>` là đoạn khác.
            Some(_) if link_no > 0 => quote.clear(),
            Some(q) => quote.push(q),
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link() -> DocLink {
        DocLink {
            doc_prefix: [0x3f, 0x9a, 0x1c, 0x0b, 0xe2, 0x7d, 0x44, 0x18],
            page: 41,
            end_page: 41,
            start: 1203,
            end: 1388,
            text_rev: 1,
        }
    }

    #[test]
    fn link_dung_dang_trong_tai_lieu() {
        let url = "zbook://doc/3f9a1c0be27d4418?p=42&s=1203&e=1388&r=1";
        assert_eq!(link().to_url(), url);
        assert_eq!(DocLink::parse(url), Some(link()));
        let wide = DocLink {
            end_page: 42,
            ..link()
        };
        assert_eq!(DocLink::parse(&wide.to_url()), Some(wide));
    }

    #[test]
    fn link_hong_thi_bo_qua() {
        for bad in [
            "",
            "zbook://doc/",
            "zbook://doc/3f9a1c0be27d4418",
            "zbook://doc/3f9a1c0be27d4418?p=0",
            "zbook://doc/3f9a1c0be27d4418?p=9&p2=2",
            "zbook://doc/3f9a1c0be27d4418?p=99999999999",
            "zbook://doc/+f9a1c0be27d4418?p=1",
            "zbook://doc/ếế?p=1",
            "https://a.b/?p=1",
        ] {
            assert_eq!(DocLink::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn dung_khoi_roi_quet_lai_ra_dung_doan() {
        let quote = "Kỳ vọng có điều kiện\n\nlà phép chiếu trực giao";
        let block = excerpt_block(quote, "Giáo trình [tập 1]", &link());
        assert_eq!(
            block,
            "> Kỳ vọng có điều kiện\n>\n> là phép chiếu trực giao\n> [Giáo trình \\[tập 1\\], \
             tr. 42](zbook://doc/3f9a1c0be27d4418?p=42&s=1203&e=1388&r=1)\n"
        );
        let note = format!("# Tiêu đề\n\n{block}\nLời của tôi\n");
        let found = scan(&note);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line, 5);
        assert_eq!(found[0].target, link());
        assert_eq!(found[0].quote, quote);
    }

    #[test]
    fn hai_doan_lien_nhau_link_trong_cau_va_khoi_ma() {
        let u = link().to_url();
        let note = format!(
            "> một\n> [a]({u})\n> hai\n> [b]({u})\n\nxem [c]({u}) và [d]({u}), [e](zbook://doc/x?p=1)\n```\n[f]({u})\n```\n[g]({u}"
        );
        let got: Vec<_> = scan(&note)
            .into_iter()
            .map(|l| (l.line, l.link_no, l.quote))
            .collect();
        assert_eq!(
            got,
            [
                (1, 0, "một".to_owned()),
                (3, 0, "hai".to_owned()),
                (5, 0, String::new()),
                (5, 1, String::new())
            ]
        );
    }
}
