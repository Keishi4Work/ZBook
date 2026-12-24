//! Máy trạng thái của thao tác Hỏi. Model không tự chuyển lượt: chỉ hàm [`next`] làm việc đó.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// Chưa bắt đầu.
    New,
    /// Lượt 1: câu gốc và một câu dẫn.
    Point,
    /// Lượt 2: đổi cách.
    Respond,
    /// Điểm dừng sau lần thử ở lượt 2.
    Stop(Stop),
    /// Lượt 3, chỉ do người học mở.
    Explain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Match,
    NotYet,
    /// Không có nhận xét nào đủ căn cứ: chỉ hiện câu gốc, không ghi "chưa khớp".
    Unjudged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Start,
    /// "Viết phỏng đoán" ở cổng: vào thẳng lượt 2.
    Guess,
    Attempt,
    MoreHint,
    ExplainStep,
    NextStep,
    /// "Thử lại" ở `chua_khop`: về ô viết của lượt 2, không gọi model.
    Retry,
}

/// Việc giao cho model ở lượt này.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    PointAndAsk,
    Smaller,
    Respond,
    /// Đối chiếu lần thử cuối, không hỏi tiếp.
    Judge,
    Explain {
        next: bool,
    },
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub turn: Turn,
    pub attempts: u32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            turn: Turn::New,
            attempts: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExplainButton {
    InMenu,
    Visible,
}

/// Lượt kế tiếp, hoặc `None` nếu nút đó không có ở trạng thái này.
/// Sau [`Action::Judge`], gọi [`stop`] với kết quả đã kiểm để biết điểm dừng.
pub fn next(s: State, e: Event) -> Option<(State, Action)> {
    let tried = State {
        turn: Turn::Respond,
        attempts: s.attempts + 1,
    };
    Some(match (s.turn, e) {
        (Turn::New, Event::Start) => (
            State {
                turn: Turn::Point,
                ..s
            },
            Action::PointAndAsk,
        ),
        (Turn::New, Event::Guess) | (Turn::Point, Event::Attempt) => (tried, Action::Respond),
        (Turn::Point, Event::MoreHint) => (
            State {
                turn: Turn::Respond,
                ..s
            },
            Action::Smaller,
        ),
        (Turn::Respond, Event::Attempt) => (
            State {
                turn: Turn::Stop(Stop::Unjudged),
                ..tried
            },
            Action::Judge,
        ),
        (Turn::Stop(Stop::NotYet | Stop::Unjudged), Event::Retry) => (
            State {
                turn: Turn::Respond,
                ..s
            },
            Action::Nothing,
        ),
        (Turn::Point | Turn::Respond | Turn::Stop(_), Event::ExplainStep) => (
            State {
                turn: Turn::Explain,
                ..s
            },
            Action::Explain { next: false },
        ),
        (Turn::Explain, Event::NextStep) => (s, Action::Explain { next: true }),
        _ => return None,
    })
}

/// Điểm dừng do code chọn từ các nhận xét còn lại sau khi kiểm câu gốc.
pub fn stop(right: usize, off: usize) -> Stop {
    match (right, off) {
        (_, 1..) => Stop::NotYet,
        (1.., 0) => Stop::Match,
        (0, 0) => Stop::Unjudged,
    }
}

pub fn explain_button(s: State) -> ExplainButton {
    if s.attempts > 0 || !matches!(s.turn, Turn::New | Turn::Point) {
        ExplainButton::Visible
    } else {
        ExplainButton::InMenu
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn event() -> impl Strategy<Value = Event> {
        prop::sample::select(vec![
            Event::Start,
            Event::Guess,
            Event::Attempt,
            Event::MoreHint,
            Event::ExplainStep,
            Event::NextStep,
            Event::Retry,
        ])
    }

    proptest! {
        #[test]
        fn only_the_learner_opens_the_explanation(events in prop::collection::vec(event(), 0..20)) {
            let mut s = State::default();
            let mut hints = 0;
            for e in events {
                let Some((after, action)) = next(s, e) else { continue };
                if after.turn == Turn::Explain {
                    prop_assert!(matches!(e, Event::ExplainStep | Event::NextStep));
                }
                hints += u32::from(action == Action::Smaller);
                prop_assert!(after.attempts >= s.attempts);
                if after.attempts > 0 || after.turn != Turn::Point {
                    prop_assert_eq!(explain_button(after), ExplainButton::Visible);
                }
                // Đã bắt đầu thì lúc nào cũng tới được phần giải thích.
                let reach = if after.turn == Turn::Explain { Event::NextStep } else { Event::ExplainStep };
                prop_assert!(next(after, reach).is_some());
                s = after;
            }
            prop_assert!(hints <= 1);
        }
    }

    #[test]
    fn walks_the_three_turns() {
        let (s, a) = next(State::default(), Event::Start).unwrap();
        assert_eq!(
            (s.turn, a, explain_button(s)),
            (Turn::Point, Action::PointAndAsk, ExplainButton::InMenu)
        );
        let (s, a) = next(s, Event::Attempt).unwrap();
        assert_eq!((s.turn, a), (Turn::Respond, Action::Respond));
        let (_, a) = next(s, Event::Attempt).unwrap();
        assert_eq!(a, Action::Judge);
        assert_eq!(
            (stop(1, 0), stop(3, 1), stop(0, 0)),
            (Stop::Match, Stop::NotYet, Stop::Unjudged)
        );
    }
}
