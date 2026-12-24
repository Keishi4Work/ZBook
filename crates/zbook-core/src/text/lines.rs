//! Nối các dòng bị ngắt vì hết chiều ngang trang giấy, để một câu là một câu.

/// Chữ mỗi dòng ít hơn mức này thì dòng ngắn không nói lên gì: bảng, tiêu đề, bài thơ.
const NARROW: usize = 32;
/// Số dòng mỗi bên để đoán bề rộng cột chữ.
const NEAR: usize = 3;
/// Font có chân rộng hẹp khác nhau nên số chữ mỗi dòng dao động chừng này.
const FULL: f32 = 0.85;

/// Đổi dấu xuống dòng giữa câu thành dấu cách. Số ký tự giữ nguyên, nên vị trí trong trang vẫn đúng.
pub fn join_lines(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let long: Vec<usize> = lines.iter().map(|l| l.chars().count()).collect();
    let mut out = String::with_capacity(text.len());
    for (i, line) in lines.iter().enumerate() {
        out.push_str(line);
        let Some(next) = lines.get(i + 1) else {
            break;
        };
        let near = &long[i.saturating_sub(NEAR)..(i + 2 + NEAR).min(long.len())];
        let width = near.iter().copied().max().unwrap_or(0);
        out.push(if wraps(line, long[i], next, width) {
            ' '
        } else {
            '\n'
        });
    }
    out
}

/// `line` hết chỗ nên câu chạy tiếp sang `next`.
fn wraps(line: &str, long: usize, next: &str, width: usize) -> bool {
    let Some(first) = next.split_whitespace().next() else {
        return false;
    };
    if line.trim().is_empty() || starts_item(first) {
        return false;
    }
    if first.starts_with(char::is_lowercase) {
        return true;
    }
    // Từ đầu của dòng sau vẫn còn vừa ở dòng trước thì người viết cố ý xuống dòng
    let needed = long + 1 + first.chars().count();
    width >= NARROW && needed as f32 >= width as f32 * FULL
}

/// Gạch đầu dòng, `1.`, `2)`, `a)`.
fn starts_item(first: &str) -> bool {
    if matches!(
        first,
        "-" | "–" | "—" | "*" | "+" | "•" | "◦" | "▪" | "‣" | "●"
    ) {
        return true;
    }
    let Some(mark) = first.strip_suffix(['.', ')']) else {
        return false;
    };
    let mark = mark.trim_start_matches('(');
    let letter = first.ends_with(')') && mark.chars().count() == 1;
    letter || (!mark.is_empty() && mark.len() <= 3 && mark.chars().all(|c| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verify::split_sentences;

    fn sentences(text: &str) -> Vec<String> {
        let joined = join_lines(text);
        assert_eq!(joined.chars().count(), text.chars().count());
        let spans = split_sentences(&joined);
        spans.into_iter().map(|r| joined[r].to_owned()).collect()
    }

    #[test]
    fn a_wrapped_sentence_is_one_sentence() {
        let page = "Chương 4. Kỳ vọng có điều kiện\n4.1 Định nghĩa\n\
            Cho hai biến ngẫu nhiên X và Y. Khi biết Y = y, phân phối của X có thể thay\n\
            đổi. Kỳ vọng có điều kiện là trung bình của X.\n\
            Đây là chỗ người mới học hay nhầm, ở hầu hết sách: E[X] là hằng số, còn\n\
            E[X | Y] thì không.\n4.2 Luật kỳ vọng lặp\nLấy trung bình.\n";
        assert_eq!(
            sentences(page),
            [
                "Chương 4.",
                "Kỳ vọng có điều kiện",
                "4.1 Định nghĩa",
                "Cho hai biến ngẫu nhiên X và Y.",
                "Khi biết Y = y, phân phối của X có thể thay đổi.",
                "Kỳ vọng có điều kiện là trung bình của X.",
                "Đây là chỗ người mới học hay nhầm, ở hầu hết sách: E[X] là hằng số, còn E[X | Y] thì không.",
                "4.2 Luật kỳ vọng lặp",
                "Lấy trung bình.",
            ]
        );
    }

    #[test]
    fn lists_tables_and_short_lines_stay_apart() {
        let list = "Kỳ vọng có các tính chất sau, dùng nhiều trong các chương tiếp theo\n\
            1. Tuyến tính với mọi biến ngẫu nhiên, kể cả khi chúng phụ thuộc nhau\n\
            b) Không đổi khi cộng thêm một hằng số vào biến, rồi trừ đi hằng số đó\n\
            • Đơn điệu";
        assert_eq!(join_lines(list), list);
        let table = "X Y\n1 0\nA B";
        assert_eq!(join_lines(table), table);
        assert_eq!(join_lines(""), "");
        assert_eq!(join_lines("một\n\nhai\n"), "một\n\nhai\n");
    }
}
