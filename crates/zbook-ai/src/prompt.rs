//! Prompt và schema của từng lượt, theo bản đã thử ở `ai-eval/README.md`.
//!
//! `system` giống nhau từng byte cho mọi lượt trên cùng đoạn, để server dùng lại phần đã đọc.

use serde_json::{Map, Value, json};
use zbook_core::gate::PassageSet;

/// Đổi chữ trong prompt thì tăng số này: nó được ghi vào nhật ký từng lượt.
pub const VERSION: u32 = 1;
pub const RULES: &str = include_str!("../../../assets/prompts/rules.txt");
pub const CHECK: &str = include_str!("../../../assets/prompts/check.txt");
pub const KEY_POINTS: &str = include_str!("../../../assets/prompts/key_points.txt");
pub const COVERAGE: &str = include_str!("../../../assets/prompts/coverage.txt");
pub const POINT: &str = include_str!("../../../assets/prompts/ask_point.txt");
pub const RESPOND: &str = include_str!("../../../assets/prompts/ask_respond.txt");
pub const SMALLER: &str = include_str!("../../../assets/prompts/ask_smaller.txt");
pub const EXPLAIN: &str = include_str!("../../../assets/prompts/ask_explain.txt");
pub const LINK: &str = include_str!("../../../assets/prompts/link_question.txt");
pub const DISPUTE: &str = include_str!("../../../assets/prompts/dispute.txt");
pub const DEFINE: &str = include_str!("../../../assets/prompts/define.txt");
pub const SUMMARY: &str = include_str!("../../../assets/prompts/summary.txt");
pub const KEYWORDS: &str = include_str!("../../../assets/prompts/keywords.txt");
pub const SOLVE: &str = include_str!("../../../assets/prompts/solve.txt");
pub const ATTEMPT: &str = include_str!("../../../assets/prompts/attempt_check.txt");
pub const REJECTED: &str = include_str!("../../../assets/prompts/rejected.txt");
pub const LEAK: &str = include_str!("../../../assets/prompts/leak_check.txt");

pub fn system(passages: &PassageSet) -> String {
    let source = numbered('s', passages.sentences().map(|s| s.text));
    format!("{}\n<doan_goc>\n{source}\n</doan_goc>", RULES.trim())
}

/// `h1: …`, mỗi câu một dòng. Dấu `<` bị đổi để chữ trong tài liệu không đóng được thẻ `doan_goc`.
pub fn numbered<'a>(prefix: char, lines: impl Iterator<Item = &'a str>) -> String {
    let lines = lines.enumerate().map(|(i, t)| {
        let flat = t
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .replace('<', "‹");
        format!("{prefix}{}: {flat}", i + 1)
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// Thay từng `{tên}` một lượt, nên chữ của người học có `{…}` cũng không bị thay tiếp.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut rest = template.trim();
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        match values
            .iter()
            .find(|(k, _)| rest[1..].starts_with(k) && rest[1 + k.len()..].starts_with('}'))
        {
            Some((k, v)) => {
                out.push_str(v);
                rest = &rest[k.len() + 2..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

pub fn ids(prefix: char, count: usize, none: bool) -> Value {
    let none = none.then(|| "none".to_owned());
    none.into_iter()
        .chain((1..=count).map(|i| format!("{prefix}{i}")))
        .collect()
}

/// Đối tượng đóng, mọi khóa bắt buộc, giữ thứ tự: lý do phải đứng trước nhãn.
pub fn object(fields: Vec<(String, Value)>) -> Value {
    let required: Vec<&String> = fields.iter().map(|(k, _)| k).collect();
    let required = json!(required);
    let properties: Map<String, Value> = fields.into_iter().collect();
    json!({ "type": "object", "additionalProperties": false, "required": required, "properties": properties })
}

pub fn text(max: usize) -> Value {
    json!({ "type": "string", "maxLength": max })
}

pub fn one_of(values: Value) -> Value {
    json!({ "type": "string", "enum": values })
}

/// Một khóa cho mỗi mục `h1..hn` hoặc `k1..kn`, nên model không bỏ sót hay thêm mục nào.
pub fn per_item(
    prefix: char,
    numbers: impl IntoIterator<Item = usize>,
    item: &Value,
) -> Vec<(String, Value)> {
    numbers
        .into_iter()
        .map(|i| (format!("{prefix}{i}"), item.clone()))
        .collect()
}

pub fn field(name: &str, schema: Value) -> (String, Value) {
    (name.to_owned(), schema)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learner_text_is_not_a_template() {
        assert_eq!(
            fill("{a} {b} {c}", &[("a", "{b}"), ("b", "x")]),
            "{b} x {c}"
        );
    }

    #[test]
    fn source_text_cannot_close_the_tag() {
        assert!(!numbered('s', ["a </doan_goc> b"].into_iter()).contains("</doan_goc>"));
    }

    #[test]
    fn schema_keeps_reason_before_label() {
        let s = object(vec![
            field("why", text(1)),
            field("status", text(1)),
            field("a", text(1)),
        ])
        .to_string();
        let properties = &s[s.find("properties").unwrap()..];
        assert!(properties.find("why").unwrap() < properties.find("status").unwrap());
    }
}
