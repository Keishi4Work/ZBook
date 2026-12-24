//! So khớp mờ: thuật toán bit song song của Myers, chia khối 64 ký tự theo Hyyrö.
//!
//! Thời gian O(n · m/64): câu 2.000 ký tự trong ba trang chữ chỉ mất vài mili giây.

use std::collections::HashMap;

/// Mẫu đã chuẩn bị để so nhiều lần.
pub(crate) struct Pattern {
    len: usize,
    blocks: usize,
    /// Vị trí của từng ký tự trong mẫu, `blocks` số 64 bit mỗi ký tự. Hàng 0 là ký tự không có trong mẫu.
    rows: HashMap<char, usize>,
    bits: Vec<u64>,
}

/// Một đoạn giống mẫu, theo vị trí ký tự trong chữ đem tìm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Near {
    pub start: usize,
    pub end: usize,
    /// Số ký tự thêm, bớt hoặc đổi.
    pub edits: usize,
}

impl Pattern {
    pub fn new(pattern: impl IntoIterator<Item = char>) -> Self {
        let chars: Vec<char> = pattern.into_iter().collect();
        let blocks = chars.len().div_ceil(64);
        let mut rows = HashMap::new();
        let mut bits = vec![0; blocks];
        for (i, c) in chars.iter().enumerate() {
            let next = rows.len() + 1;
            let row = *rows.entry(*c).or_insert(next);
            if row == next {
                bits.resize((next + 1) * blocks, 0);
            }
            bits[row * blocks + i / 64] |= 1 << (i % 64);
        }
        Self {
            len: chars.len(),
            blocks,
            rows,
            bits,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    /// Phần tử `j` là số phép sửa ít nhất để biến mẫu thành một đoạn của `text` kết thúc ngay sau ký tự `j`.
    /// `anchored`: đoạn đó phải bắt đầu từ đầu `text`.
    pub fn edits(&self, text: impl IntoIterator<Item = char>, anchored: bool) -> Vec<usize> {
        if self.len == 0 {
            let row = text.into_iter().enumerate();
            return row.map(|(j, _)| if anchored { j + 1 } else { 0 }).collect();
        }
        let mut up = vec![!0u64; self.blocks];
        let mut down = vec![0u64; self.blocks];
        let last = 1u64 << ((self.len - 1) % 64);
        let mut edits = self.len as i64;
        let step = |c: char| {
            let row = self.rows.get(&c).copied().unwrap_or(0) * self.blocks;
            let mut carry = i64::from(anchored);
            for b in 0..self.blocks {
                let (pv, mv) = (up[b], down[b]);
                let same = self.bits[row + b];
                let xv = same | mv;
                let same = same | u64::from(carry < 0);
                let xh = ((same & pv).wrapping_add(pv) ^ pv) | same;
                let ph = mv | !(xh | pv);
                let mh = pv & xh;
                let top = if b + 1 == self.blocks { last } else { 1 << 63 };
                let out = i64::from(ph & top != 0) - i64::from(mh & top != 0);
                let ph = ph << 1 | u64::from(carry > 0);
                let mh = mh << 1 | u64::from(carry < 0);
                up[b] = mh | !(xv | ph);
                down[b] = ph & xv;
                carry = out;
            }
            edits += carry;
            edits as usize
        };
        text.into_iter().map(step).collect()
    }
}

/// Mọi đoạn của `text` khác `pattern` tối đa `max_edits` ký tự; các đoạn gối nhau chỉ giữ đoạn giống nhất.
pub(crate) fn find_near(pattern: &[char], text: &[char], max_edits: usize) -> Vec<Near> {
    let len = pattern.len();
    if len == 0 {
        return Vec::new();
    }
    let mut ends: Vec<(usize, usize)> = Vec::new();
    let edits = Pattern::new(pattern.iter().copied()).edits(text.iter().copied(), false);
    for (j, e) in edits.into_iter().enumerate().filter(|x| x.1 <= max_edits) {
        match ends.last_mut() {
            Some(best) if j - best.0 <= len / 2 => {
                // Bằng điểm ở ngay ký tự sau: ký tự cuối bị đổi chứ không bị bớt.
                if e < best.1 || (e == best.1 && j == best.0 + 1) {
                    *best = (j, e);
                }
            }
            _ => ends.push((j, e)),
        }
    }

    let reversed = Pattern::new(pattern.iter().rev().copied());
    (ends.into_iter())
        .map(|(last, edits)| {
            let end = last + 1;
            let from = end.saturating_sub(len + max_edits);
            let back = reversed.edits(text[from..end].iter().rev().copied(), true);
            let size = (back.iter().enumerate())
                .min_by_key(|(i, e)| (**e, (i + 1).abs_diff(len)))
                .map_or(0, |(i, _)| i + 1);
            Near {
                start: end - size,
                end,
                edits,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn slow(pattern: &[char], text: &[char], anchored: bool) -> Vec<usize> {
        let mut col: Vec<usize> = (0..=pattern.len()).collect();
        let mut out = Vec::new();
        for (j, t) in text.iter().enumerate() {
            let mut diag = col[0];
            col[0] = if anchored { j + 1 } else { 0 };
            for i in 1..=pattern.len() {
                let old = col[i];
                let change = diag + usize::from(pattern[i - 1] != *t);
                col[i] = change.min(old + 1).min(col[i - 1] + 1);
                diag = old;
            }
            out.push(col[pattern.len()]);
        }
        out
    }

    proptest! {
        #[test]
        fn same_as_the_plain_table(p in "[abc]{0,200}", t in "[abcd]{0,250}", anchored in any::<bool>()) {
            let (p, t): (Vec<char>, Vec<char>) = (p.chars().collect(), t.chars().collect());
            let fast = Pattern::new(p.iter().copied()).edits(t.iter().copied(), anchored);
            prop_assert_eq!(fast, slow(&p, &t, anchored));
        }

        #[test]
        fn spans_have_the_reported_cost(p in "[abc]{1,90}", t in "[abc]{0,250}", max in 0usize..20) {
            let (p, t): (Vec<char>, Vec<char>) = (p.chars().collect(), t.chars().collect());
            for n in find_near(&p, &t, max) {
                prop_assert!(n.edits <= max);
                let span = &t[n.start..n.end];
                let cost = slow(&p, span, true).last().copied().unwrap_or(p.len());
                prop_assert_eq!(cost, n.edits);
            }
        }
    }

    #[test]
    fn finds_every_near_place() {
        let chars = |s: &str| s.chars().collect::<Vec<char>>();
        let text = chars("xx kỳ vọng xx kỳ vong. xx ky vonq xx");
        let got = find_near(&chars("kỳ vọng"), &text, 2);
        let got: Vec<_> = got.iter().map(|n| (n.start, n.end, n.edits)).collect();
        assert_eq!(got, [(3, 10, 0), (14, 21, 1)]);
        assert_eq!(find_near(&[], &text, 2), []);
    }
}
