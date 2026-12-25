//! Kết luận của Kiểm tra ý hiểu. Model chỉ gắn nhãn từng câu; hạ nhãn và dòng đầu do code làm.

use std::fmt;

/// Số câu của người học được kiểm trong một lần; phần dư là "Chưa chắc".
pub const MAX_CLAIMS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Label {
    Match,
    Conflict,
    NotInSource,
    Unsure,
}

impl Label {
    /// Tên lưu trong kho, không đổi theo giao diện.
    pub fn code(self) -> &'static str {
        match self {
            Self::Match => "match",
            Self::Conflict => "conflict",
            Self::NotInSource => "not_in_source",
            Self::Unsure => "unsure",
        }
    }
}

/// Hạ nhãn thiếu căn cứ. `has_source`: câu gốc model trỏ tới có thật.
/// `on_topic`: có câu gốc nào nói cùng chủ đề (`verify::shares_topic`).
pub fn ground(label: Label, has_source: bool, has_why: bool, on_topic: bool) -> Label {
    match label {
        Label::Match if has_source => Label::Match,
        Label::Conflict if has_source && has_why => Label::Conflict,
        Label::Conflict if !has_source && !on_topic => Label::NotInSource,
        Label::NotInSource if !has_source => Label::NotInSource,
        _ => Label::Unsure,
    }
}

/// Hai lần kiểm khác nhau thì không khẳng định gì.
pub fn agree(first: Label, second: Label) -> Label {
    if first == second {
        first
    } else {
        Label::Unsure
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coverage {
    /// Số ý chính chưa nhắc tới.
    Known(usize),
    Unknown,
}

/// Dòng trả lời đầu tiên. Trường ẩn: chỉ [`headline`] tạo được.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Headline(Line);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    CannotTell,
    Conflicts(usize),
    SomeUnsure { sure: usize, unsure: usize },
    AllElsewhere,
    SomeElsewhere(usize),
    Missing(usize),
    MaybeMissing,
    Correct,
}

impl Headline {
    pub fn is_correct(self) -> bool {
        self.0 == Line::Correct
    }

    /// Tên lưu trong kho (`attempt.headline`).
    pub fn code(self) -> &'static str {
        match self.0 {
            Line::CannotTell => "unverifiable",
            Line::Conflicts(_) => "conflict",
            Line::SomeUnsure { .. } => "unsure",
            Line::AllElsewhere | Line::SomeElsewhere(_) => "extra",
            Line::Missing(_) => "missing",
            Line::MaybeMissing => "coverage_unknown",
            Line::Correct => "match",
        }
    }
}

pub fn headline(claims: &[Label], coverage: Coverage, agreed: bool) -> Headline {
    let count = |l| claims.iter().filter(|&&c| c == l).count();
    let (conflict, unsure, elsewhere) = (
        count(Label::Conflict),
        count(Label::Unsure),
        count(Label::NotInSource),
    );
    Headline(if unsure == claims.len() {
        Line::CannotTell
    } else if conflict > 0 {
        Line::Conflicts(conflict)
    } else if unsure > 0 {
        Line::SomeUnsure {
            sure: claims.len() - unsure,
            unsure,
        }
    } else if elsewhere == claims.len() {
        Line::AllElsewhere
    } else if elsewhere > 0 {
        Line::SomeElsewhere(elsewhere)
    } else {
        match coverage {
            Coverage::Known(n @ 1..) => Line::Missing(n),
            Coverage::Unknown => Line::MaybeMissing,
            Coverage::Known(0) if agreed => Line::Correct,
            Coverage::Known(0) => Line::CannotTell,
        }
    })
}

impl fmt::Display for Headline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Line::CannotTell => {
                f.write_str("Mình chưa đủ căn cứ để trả lời. Đây là câu gốc để bạn so.")
            }
            Line::Conflicts(n) => write!(f, "Có {n} chỗ chưa khớp với tài liệu."),
            Line::SomeUnsure { sure, unsure } => {
                write!(f, "Mình chắc {sure} ý, còn {unsure} ý chưa chắc.")
            }
            Line::AllElsewhere => f.write_str("Đoạn này không nói về các ý của bạn."),
            Line::SomeElsewhere(n) => write!(
                f,
                "Phần tài liệu có nói thì khớp. {n} ý không có trong đoạn này."
            ),
            Line::Missing(n) => write!(f, "Phần bạn nói khớp với tài liệu. Còn thiếu {n} ý."),
            Line::MaybeMissing => {
                f.write_str("Phần bạn nói khớp với tài liệu. Mình chưa chắc có thiếu ý nào không.")
            }
            Line::Correct => f.write_str("Đúng với đoạn này."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Label::*;

    const ALL: [Label; 4] = [Match, Conflict, NotInSource, Unsure];

    /// Mọi tổ hợp nhãn tới 5 câu: "Đúng" chỉ khi mọi câu khớp, đủ ý, hai lần giống nhau.
    #[test]
    fn correct_only_when_everything_holds() {
        for n in 0..=5u32 {
            for code in 0..4usize.pow(n) {
                let claims: Vec<Label> = (0..n).map(|i| ALL[code / 4usize.pow(i) % 4]).collect();
                for coverage in [Coverage::Known(0), Coverage::Known(2), Coverage::Unknown] {
                    for agreed in [true, false] {
                        let h = headline(&claims, coverage, agreed);
                        let expect = !claims.is_empty()
                            && claims.iter().all(|&c| c == Match)
                            && coverage == Coverage::Known(0)
                            && agreed;
                        assert_eq!(h.is_correct(), expect, "{claims:?} {coverage:?} {agreed}");
                        if claims.contains(&Conflict) {
                            assert!(h.to_string().contains("chưa khớp"));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn lines_match_the_spec() {
        let line = |c: &[Label], v| headline(c, v, true).to_string();
        let none = Coverage::Known(0);
        assert_eq!(
            line(&[Unsure], none),
            "Mình chưa đủ căn cứ để trả lời. Đây là câu gốc để bạn so."
        );
        assert_eq!(
            line(&[Match, Conflict, Unsure], none),
            "Có 1 chỗ chưa khớp với tài liệu."
        );
        assert_eq!(
            line(&[Match, NotInSource, Unsure], none),
            "Mình chắc 2 ý, còn 1 ý chưa chắc."
        );
        assert_eq!(
            line(&[NotInSource, NotInSource], none),
            "Đoạn này không nói về các ý của bạn."
        );
        assert_eq!(
            line(&[Match, NotInSource], none),
            "Phần tài liệu có nói thì khớp. 1 ý không có trong đoạn này."
        );
        assert_eq!(
            line(&[Match], Coverage::Known(1)),
            "Phần bạn nói khớp với tài liệu. Còn thiếu 1 ý."
        );
    }

    #[test]
    fn ungrounded_labels_are_lowered() {
        assert_eq!(ground(Match, false, true, true), Unsure);
        assert_eq!(ground(Conflict, false, true, false), NotInSource);
        assert_eq!(ground(Conflict, false, true, true), Unsure);
        assert_eq!(ground(Conflict, true, false, true), Unsure);
        assert_eq!(ground(NotInSource, true, true, true), Unsure);
        assert_eq!(ground(NotInSource, false, false, true), NotInSource);
    }
}
