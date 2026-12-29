//! Link tương đối trong note, tới file khác trong thư mục project. Dùng để biết dời một file có làm hỏng link không.
//!
//! Ở đây thà nhận nhầm còn hơn bỏ sót: nhận nhầm chỉ khiến một note ở lại chỗ cũ.

use std::collections::BTreeSet;

/// Đường dẫn tới các file mà note nhắc tới, tính từ thư mục project. `dir` là thư mục của note, rỗng khi note nằm
/// ngay trong thư mục project. Link ra ngoài project, link web, `zbook://` và `[[tên]]` không tính.
pub fn local_links(markdown: &str, dir: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (mark, _) in markdown.match_indices("](") {
        found.extend(target(&markdown[mark + 2..], |c| c == ')'));
    }
    for line in markdown.lines() {
        // [nhãn]: đường-dẫn
        let line = line.trim_start_matches(['>', ' ', '\t']);
        if line.starts_with('[')
            && let Some((_, rest)) = line.split_once("]:")
        {
            found.extend(target(rest.trim_start(), char::is_whitespace));
        }
    }
    for name in ["src=", "href="] {
        for (at, _) in markdown.match_indices(name) {
            let rest = &markdown[at + name.len()..];
            let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''));
            found.extend(match quote {
                Some(q) => target(&rest[1..], |c| c == q),
                None => target(rest, |c| c.is_whitespace() || c == '>'),
            });
        }
    }
    found.iter().filter_map(|t| resolve(dir, t)).collect()
}

/// Các cách hiểu một địa chỉ: tới hết chỗ đóng, và tới khoảng trắng đầu (phần sau là tiêu đề của link). Tên có
/// ngoặc tròn cân nhau thì ngoặc đó thuộc về tên.
fn target(text: &str, ends: impl Fn(char) -> bool) -> Vec<String> {
    let line = text.lines().next().unwrap_or_default();
    if let Some(inner) = line.trim_start().strip_prefix('<') {
        return (inner.split_once('>').map(|(t, _)| t.to_owned()))
            .into_iter()
            .collect();
    }
    let mut depth = 0;
    let end = line.find(|c| {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => {
                depth -= 1;
                return false;
            }
            _ => {}
        }
        ends(c)
    });
    let whole = line[..end.unwrap_or(line.len())].trim();
    let first = whole.split_whitespace().next().unwrap_or_default();
    let title = [" \"", " '", " ("]
        .iter()
        .filter_map(|m| whole.find(m))
        .min();
    let title = title.map(|at| whole[..at].trim());
    let mut out = vec![whole.to_owned()];
    for other in [Some(first), title].into_iter().flatten() {
        if !out.iter().any(|t| t == other) {
            out.push(other.to_owned());
        }
    }
    out
}

/// Đường dẫn tính từ thư mục project. `None`: không phải file trong project.
fn resolve(dir: &str, target: &str) -> Option<String> {
    let path = target.split(['#', '?']).next().unwrap_or_default();
    let head = path.split('/').next().unwrap_or_default();
    // `C:\…`, `https:…`, `zbook:…`
    if path.is_empty() || path.starts_with(['/', '\\']) || head.contains(':') {
        return None;
    }
    let path = decode(path).replace('\\', "/");
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()?),
            name => parts.push(name),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// `%20` thành dấu cách. Chuỗi lạ thì giữ nguyên.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = || {
            let two = bytes.get(i + 1..i + 3)?;
            u8::from_str_radix(std::str::from_utf8(two).ok()?, 16).ok()
        };
        match (bytes[i], hex()) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// Dời cả nhóm `moving` tới cùng một chỗ thì những file nào phải ở lại để không link nào hỏng. Link là cặp (file có
/// link, file được nhắc tới); link hỏng khi đúng một đầu đi.
pub fn must_stay<T: Ord + Clone>(moving: &[T], links: &[(T, T)]) -> BTreeSet<T> {
    let mut stay = BTreeSet::new();
    loop {
        let goes = |x: &T| moving.contains(x) && !stay.contains(x);
        let held = |(a, b): &(T, T)| match (goes(a), goes(b)) {
            (true, false) => Some(a.clone()),
            (false, true) => Some(b.clone()),
            _ => None,
        };
        let more: Vec<T> = links.iter().filter_map(held).collect();
        if more.is_empty() {
            return stay;
        }
        stay.extend(more);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(markdown: &str, dir: &str, want: &str) -> bool {
        local_links(markdown, dir).iter().any(|l| l == want)
    }

    #[test]
    fn finds_every_way_to_name_a_file() {
        assert!(has("xem [bài](Bài%202.md#đầu)", "", "Bài 2.md"));
        assert!(has("xem [bài](Bài 2.md)", "", "Bài 2.md"));
        assert!(has("![](<ảnh (1).png>)", "", "ảnh (1).png"));
        assert!(has("![](ảnh(1).png)", "", "ảnh(1).png"));
        assert!(has("![](anh.png \"Tên hình\")", "", "anh.png"));
        assert!(has("![](hai chữ.png \"Tên hình\")", "", "hai chữ.png"));
        assert!(has("> [a]: ../b.md", "Chương 1", "b.md"));
        assert!(has("<img src=\"hinh/a.png\">", "x", "x/hinh/a.png"));
        assert!(has("<img src=a.png>", "", "a.png"));
        assert!(has(r"[a](hinh\a.png)", "", "hinh/a.png"));
    }

    #[test]
    fn leaves_the_rest_alone() {
        for text in [
            "[a](https://a.b/c.md)",
            "[a](zbook://pdf/12)",
            "[a](#đầu)",
            "[a](/etc/passwd)",
            "[a](C:/x.md)",
            "[a](../ngoài.md)",
            "[[Bài 2]]",
            "chữ thường (có ngoặc) và [ngoặc vuông]",
        ] {
            assert_eq!(local_links(text, ""), [] as [String; 0], "{text}");
        }
    }

    #[test]
    fn files_stay_only_when_a_link_would_break() {
        let stay = |moving: &[&'static str], links: &[(&'static str, &'static str)]| {
            Vec::from_iter(must_stay(moving, links))
        };
        assert!(stay(&["a", "b"], &[("a", "b")]).is_empty(), "đi cùng nhau");
        assert_eq!(stay(&["a", "b"], &[("a", "hình")]), ["a"]);
        assert_eq!(stay(&["a", "b"], &[("trong/c", "a")]), ["a"]);
        // c giữ b, b giữ a
        assert_eq!(
            stay(&["a", "b", "c", "d"], &[("a", "b"), ("b", "c"), ("c", "x")]),
            ["a", "b", "c"]
        );
    }
}
