//! Đọc từng thành phần của một đối tượng JSON ngay khi thành phần đó đóng lại, không chờ hết.

use serde_json::Value;

#[derive(Default)]
pub struct Members {
    text: String,
    /// Vị trí byte đã quét tới.
    at: usize,
    depth: usize,
    in_string: bool,
    escaped: bool,
    /// Chỗ bắt đầu thành phần đang đọc, khi đã vào trong `{` ngoài cùng.
    start: Option<usize>,
    closed: bool,
}

impl Members {
    /// Nạp thêm chữ, trả các cặp khóa, giá trị vừa đóng. Phần không phân tích được bị bỏ qua.
    pub fn push(&mut self, more: &str) -> Vec<(String, Value)> {
        self.text.push_str(more);
        let mut out = Vec::new();
        // Mọi dấu cấu trúc của JSON là ASCII, nên quét byte không cắt nhầm chữ có dấu.
        while !self.closed && self.at < self.text.len() {
            let (i, b) = (self.at, self.text.as_bytes()[self.at]);
            self.at += 1;
            if self.in_string {
                match b {
                    _ if self.escaped => self.escaped = false,
                    b'\\' => self.escaped = true,
                    b'"' => self.in_string = false,
                    _ => {}
                }
                continue;
            }
            match b {
                b'"' => self.in_string = true,
                b'{' | b'[' => {
                    self.depth += 1;
                    if self.depth == 1 {
                        self.start = Some(i + 1);
                    }
                }
                b'}' | b']' => {
                    self.depth = self.depth.saturating_sub(1);
                    if self.depth == 0 {
                        out.extend(self.member(i));
                        self.closed = true;
                    }
                }
                b',' if self.depth == 1 => {
                    out.extend(self.member(i));
                    self.start = Some(i + 1);
                }
                _ => {}
            }
        }
        out
    }

    fn member(&mut self, end: usize) -> Option<(String, Value)> {
        let piece = &self.text[self.start.take()?..end];
        let Ok(Value::Object(one)) = serde_json::from_str(&format!("{{{piece}}}")) else {
            return None;
        };
        one.into_iter().next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::json;

    #[test]
    fn a_member_arrives_as_soon_as_it_closes() {
        let mut m = Members::default();
        assert!(
            m.push(r#"{"h1": {"why": "có , } và \" bên trong""#)
                .is_empty()
        );
        assert_eq!(m.push(r#"}, "h2": {"#).len(), 1);
        // Bị cắt ở đây: h1 vẫn dùng được, h2 không bao giờ ra.
        assert!(m.push(r#""why": "lặp lặp"#).is_empty());
    }

    proptest! {
        #[test]
        fn same_as_parsing_the_whole(texts in prop::collection::vec("[ -~àđệữ\n]{0,8}", 0..5), cut in 1usize..7) {
            let whole: Value = texts.iter().enumerate()
                .map(|(i, t)| (format!("k{i}"), json!({"a": [t, i], "b": t}))).collect::<serde_json::Map<_, _>>().into();
            let chars: Vec<char> = whole.to_string().chars().collect();
            let mut m = Members::default();
            let got: serde_json::Map<_, _> = chars.chunks(cut).flat_map(|c| m.push(&c.iter().collect::<String>())).collect();
            prop_assert_eq!(Value::Object(got), whole);
        }
    }
}
