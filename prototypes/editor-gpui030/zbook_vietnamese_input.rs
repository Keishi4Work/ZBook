    /// Zbook: replays what Unikey sends (Backspace x n, then Unicode text) and
    /// what a TSF/IMM Telex composition sends, painting between every step.
    #[gpui::test]
    fn zbook_vietnamese_input(cx: &mut gpui::TestAppContext) {
        fn base(c: char) -> char {
            for (b, set) in [
                ('a', "áàảãạăắằẳẵặâấầẩẫậ"), ('e', "éèẻẽẹêếềểễệ"), ('i', "íìỉĩị"),
                ('o', "óòỏõọôốồổỗộơớờởỡợ"), ('u', "úùủũụưứừửữự"), ('y', "ýỳỷỹỵ"), ('d', "đ"),
                ('D', "Đ"), ('A', "ÁÀẢÃẠĂÂẤẦẨẪẬ"), ('K', "K"),
            ] { if set.contains(c) { return b; } }
            c
        }
        let text = "Tiếng Việt đường nghiêng khuỷu tay, quyển sách Đại số: kỳ vọng có điều kiện hội tụ hầu chắc chắn.";
        let ctxs = [("", ""), ("trước ", " sau"), ("# ", ""), ("**đậm ", "**"), ("*", "*"), ("- [ ] ", ""),
            ("> ", ""), ("[", "](zbook://doc/3f?p=42)"), ("`", "`"), ("==", "=="), ("| a | ", " |\n|---|---|\n| b | c |"),
            ("một\n\n", "\n\n## hai"), ("$x$ ", " $y$")];
        let mut bad = vec![];
        for ime in [false, true] { for (pre, post) in ctxs {
            let window = cx.add_window(|window, cx| EditorState::new(window, cx).with_text(format!("{pre}{post}")));
            window.update(cx, |e, w, cx| {
                e.set_markdown_style(crate::markdown_syntax::tests::test_style(), cx);
                e.focus(w, cx);
                e.set_cursor(pre.len(), cx);
            }).unwrap();
            paint(window, cx);
            for word in text.split_inclusive(' ') {
                let w: Vec<char> = word.chars().collect();
                let plain: Vec<char> = w.iter().map(|c| base(*c)).collect();
                let first = w.iter().zip(&plain).position(|(a, b)| a != b).unwrap_or(w.len());
                let end = w.iter().rposition(|c| *c != ' ').map_or(0, |i| i + 1);
                if ime {
                    for n in 1..=end {
                        let s: String = plain[..n].iter().collect();
                        window.update(cx, |e, win, cx| e.replace_and_mark_text_in_range(None, &s, Some(n..n), win, cx)).unwrap();
                        paint(window, cx);
                    }
                    let s: String = w[..end].iter().collect();
                    window.update(cx, |e, win, cx| e.replace_text_in_range(None, &s, win, cx)).unwrap();
                } else {
                    for c in &plain[..end] {
                        window.update(cx, |e, win, cx| e.replace_text_in_range(None, &c.to_string(), win, cx)).unwrap();
                        paint(window, cx);
                    }
                    if first < end {
                        for _ in first..end { window.update(cx, |e, win, cx| e.backspace(&super::Backspace, win, cx)).unwrap(); }
                        for c in &w[first..end] {
                            window.update(cx, |e, win, cx| e.replace_text_in_range(None, &c.to_string(), win, cx)).unwrap();
                        }
                    }
                }
                paint(window, cx);
                if end < w.len() { window.update(cx, |e, win, cx| e.replace_text_in_range(None, " ", win, cx)).unwrap(); paint(window, cx); }
            }
            let want = format!("{pre}{text}{post}");
            window.update(cx, |e, _, _| if e.content != want { bad.push(format!("ime={ime} ctx={pre:?}: {:?}", e.content)); }).unwrap();
        }}
        assert!(bad.is_empty(), "{} hỏng:\n{}", bad.len(), bad.join("\n"));
    }

