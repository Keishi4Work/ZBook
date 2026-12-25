//! Chạy Tesseract cho một trang và đổi kết quả sang chữ kèm tọa độ (07 mục 5.3).

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use unicode_normalization::UnicodeNormalization;
use zbook_pdf::runtime::{self, Found};
use zbook_pdf::{CharBox, GrayImage, to_unit};
use zbook_platform::proc::{self, Priority};

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum OcrError {
    /// Tesseract hoặc dữ liệu ngôn ngữ thiếu, hỏng: trang nào cũng sẽ lỗi.
    #[error("chưa chạy được Tesseract: {0}")]
    Unavailable(String),
    #[error("Tesseract báo lỗi: {0}")]
    Failed(String),
    #[error("quá thời gian nhận dạng")]
    TimedOut,
    #[error("đã bị rút")]
    Cancelled,
}

/// Hỏi trong lúc chờ Tesseract: có phải dừng không.
pub type Cancel<'a> = &'a dyn Fn() -> bool;

/// Một từ trong TSV, tọa độ theo pixel của ảnh đã đưa vào.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    /// (khối, đoạn, dòng).
    pub line: (u32, u32, u32),
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
    /// 0 đến 100.
    pub confidence: f32,
    pub text: String,
}

/// Dữ liệu ngôn ngữ phải có, theo mã của Tesseract.
pub const LANGS: [&str; 2] = ["vie", "eng"];

/// Hỏi danh sách ngôn ngữ lâu hơn mức này là treo.
const CHECK_LIMIT: Duration = Duration::from_secs(10);

/// Đọc đầu ra của `--list-langs`: một dòng tiêu đề rồi mỗi dòng một mã. Trống là bản cũ in ra chỗ khác: không biết
/// thì coi như đủ, lần nhận dạng đầu tiên sẽ nói.
fn missing(list: &str) -> Vec<&'static str> {
    if list.trim().is_empty() {
        return Vec::new();
    }
    let has = |lang: &&str| list.lines().skip(1).any(|line| line.trim() == *lang);
    LANGS.into_iter().filter(|lang| !has(lang)).collect()
}

#[derive(Clone, Debug)]
pub struct Tesseract {
    program: PathBuf,
    /// Bản đi kèm app có `tessdata` riêng; bản cài trong hệ thống tự biết chỗ.
    tessdata: Option<PathBuf>,
}

impl Tesseract {
    /// `ZBOOK_TESSERACT`, cạnh file exe, `runtime/tesseract/`, rồi `PATH`.
    pub fn locate() -> Result<Self, OcrError> {
        let name = if cfg!(windows) {
            "tesseract.exe"
        } else {
            "tesseract"
        };
        let program = match runtime::locate("ZBOOK_TESSERACT", "tesseract", name) {
            Found::At(p) => p,
            Found::BadOverride(p) => {
                return Err(OcrError::Unavailable(format!(
                    "ZBOOK_TESSERACT trỏ tới {} nhưng không có file",
                    p.display()
                )));
            }
            Found::Nowhere => {
                let path = std::env::var_os("PATH").unwrap_or_default();
                std::env::split_paths(&path)
                    .map(|dir| dir.join(name))
                    .find(|p| p.is_file())
                    .ok_or_else(|| OcrError::Unavailable("máy chưa có Tesseract".into()))?
            }
        };
        let tessdata = program
            .parent()
            .map(|d| d.join("tessdata"))
            .filter(|d| d.is_dir());
        Ok(Self { program, tessdata })
    }

    /// Các ngôn ngữ còn thiếu trong [`LANGS`].
    pub fn missing_langs(&self) -> Result<Vec<&'static str>, OcrError> {
        let mut cmd = Command::new(&self.program);
        cmd.arg("--list-langs");
        self.point_to_data(&mut cmd);
        let out = run(cmd, &[], CHECK_LIMIT, &|| false)?;
        Ok(missing(&out))
    }

    fn point_to_data(&self, cmd: &mut Command) {
        if let Some(dir) = &self.tessdata {
            cmd.env("TESSDATA_PREFIX", dir);
        }
    }

    fn command(&self, dpi: u32) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args([
            "stdin",
            "stdout",
            "-l",
            &LANGS.join("+"),
            "--psm",
            "3",
            "--dpi",
            &dpi.to_string(),
            "tsv",
        ]);
        cmd.env("OMP_THREAD_LIMIT", "1");
        self.point_to_data(&mut cmd);
        cmd
    }

    pub fn recognize(
        &self,
        image: &GrayImage,
        dpi: u32,
        limit: Duration,
        cancel: Cancel<'_>,
    ) -> Result<Vec<Word>, OcrError> {
        let out = run(self.command(dpi), &image.to_pgm(), limit, cancel)?;
        // Thiếu `tessdata/configs/tsv` thì Tesseract vẫn báo thành công nhưng ra chữ thường: đừng coi là trang trống.
        if !out.starts_with("level\t") {
            return Err(OcrError::Unavailable(
                "Tesseract không ra TSV, có thể thiếu tessdata/configs/tsv".into(),
            ));
        }
        Ok(parse_tsv(&out))
    }
}

/// Chạy lệnh, đẩy `input` vào stdin và lấy stdout. `limit` tính theo CPU mà lệnh đã dùng: máy đang bận việc khác thì
/// OCR chờ lâu, trang không vì thế mà hỏng. Lệnh đứng yên, không dùng thêm chút CPU nào suốt `limit`, thì là treo.
/// Ba ống đều có luồng riêng, nên chương trình con treo ở đâu thì ở đây
/// vẫn hết giờ và giết được.
fn run(
    mut cmd: Command,
    input: &[u8],
    limit: Duration,
    cancel: Cancel<'_>,
) -> Result<String, OcrError> {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let program = cmd.get_program().to_string_lossy().into_owned();
    let mut child = proc::spawn(cmd, Priority::Idle)
        .map_err(|e| OcrError::Unavailable(format!("{program}: {e}")))?;
    let mut stdin = child.stdin.take().expect("vừa mở ống");
    let mut stdout = child.stdout.take().expect("vừa mở ống");
    let mut stderr = child.stderr.take().expect("vừa mở ống");

    std::thread::scope(|scope| {
        scope.spawn(move || {
            // Chương trình con thoát sớm thì ghi hỏng; lý do thật nằm ở mã thoát.
            let _ = stdin.write_all(input);
        });
        let errors = scope.spawn(move || {
            let mut buf = Vec::new();
            let _ = stderr.read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).into_owned()
        });
        let (done, wait) = flume::bounded(1);
        scope.spawn(move || {
            let mut buf = Vec::new();
            let r = stdout.read_to_end(&mut buf).map(|_| buf);
            let _ = done.send(r);
        });
        let (mut used, mut moved) = (Duration::ZERO, Instant::now());
        let output = loop {
            match wait.recv_timeout(Duration::from_millis(50)) {
                Ok(r) => break r,
                Err(_) => {
                    if let Some(now) = proc::cpu_time(&child).filter(|now| *now > used) {
                        (used, moved) = (now, Instant::now());
                    }
                    let stop = if cancel() {
                        OcrError::Cancelled
                    } else if used >= limit || moved.elapsed() >= limit {
                        OcrError::TimedOut
                    } else {
                        continue;
                    };
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(stop);
                }
            }
        };
        let status = child.wait().map_err(|e| OcrError::Failed(e.to_string()))?;
        let errors = errors.join().unwrap_or_default();
        if !status.success() {
            let last = errors
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("không rõ lý do");
            let text = format!("{last} ({status})");
            return Err(
                if errors.contains("Could not initialize tesseract")
                    || errors.contains("read_params_file")
                {
                    OcrError::Unavailable(text)
                } else {
                    OcrError::Failed(text)
                },
            );
        }
        let output = output.map_err(|e| OcrError::Failed(e.to_string()))?;
        String::from_utf8(output).map_err(|_| OcrError::Failed("kết quả không phải UTF-8".into()))
    })
}

/// Lấy các dòng cấp từ trong TSV. Dòng lạ hoặc từ trống thì bỏ qua.
pub fn parse_tsv(tsv: &str) -> Vec<Word> {
    tsv.lines().filter_map(parse_row).collect()
}

fn parse_row(row: &str) -> Option<Word> {
    let mut cols = row.splitn(12, '\t');
    if cols.next()? != "5" {
        return None;
    }
    let mut num = || cols.next()?.parse::<u32>().ok();
    let _page = num()?;
    let line = (num()?, num()?, num()?);
    let _word = num()?;
    let (left, top, width, height) = (num()?, num()?, num()?, num()?);
    let confidence = cols.next()?.parse::<f32>().ok()?.clamp(0.0, 100.0);
    let text: String = cols
        .next()?
        .trim()
        .nfc()
        .filter(|c| !c.is_control())
        .collect();
    (!text.is_empty()).then_some(Word {
        line,
        left,
        top,
        width,
        height,
        confidence,
        text,
    })
}

/// Ghép từ thành `text` và `geom`, cùng dạng với chữ có sẵn trong PDF: mỗi dòng kết thúc bằng `\n`.
///
/// Tesseract chỉ cho hộp của cả từ, nên chia đều theo số ký tự.
pub fn place_words(words: &[Word], width: u32, height: u32) -> (String, Vec<CharBox>) {
    let x = |v: f32| to_unit(v / width.max(1) as f32);
    let y = |v: u32| to_unit(v as f32 / height.max(1) as f32);
    let mut text = String::new();
    let mut geom: Vec<CharBox> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let (top, bottom) = (y(w.top), y(w.top + w.height));
        let n = w.text.chars().count() as f32;
        let edge = |k: usize| x(w.left as f32 + w.width as f32 * k as f32 / n);
        for (k, ch) in w.text.chars().enumerate() {
            text.push(ch);
            geom.push([edge(k), top, edge(k + 1), bottom]);
        }
        let end = x((w.left + w.width) as f32);
        match words.get(i + 1).filter(|next| next.line == w.line) {
            Some(next) => {
                text.push(' ');
                let (next_top, next_bottom) = (y(next.top), y(next.top + next.height));
                geom.push([
                    end,
                    top.min(next_top),
                    x(next.left as f32).max(end),
                    bottom.max(next_bottom),
                ]);
            }
            None => {
                text.push('\n');
                geom.push([end, top, end, bottom]);
            }
        }
    }
    (text, geom)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TSV: &str = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
        1\t1\t0\t0\t0\t0\t0\t0\t1000\t500\t-1\t\n\
        4\t1\t1\t1\t1\t0\t100\t50\t300\t20\t-1\t\n\
        5\t1\t1\t1\t1\t1\t100\t50\t80\t20\t96.5\tDao\u{300}\n\
        5\t1\t1\t1\t1\t2\t200\t55\t40\t10\t91\tđi\n\
        5\t1\t1\t1\t1\t3\t300\t55\t40\t10\t95\t \n\
        5\t1\t1\t1\t2\t1\t100\t90\t50\t20\t12.5\ta\tb\n\
        rác\n";

    #[test]
    fn missing_languages_are_named() {
        let list = |langs: &str| format!("List of available languages (3):\n{langs}");
        assert!(missing(&list("eng\nosd\nvie\n")).is_empty());
        assert_eq!(missing(&list("eng\r\nosd\r\n")), ["vie"]);
        assert_eq!(missing(&list("")), ["vie", "eng"]);
        assert!(missing("").is_empty());
    }

    #[test]
    fn tsv_rows_become_words() {
        let words = parse_tsv(TSV);
        assert_eq!(
            words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(),
            ["Daò", "đi", "ab"]
        );
        assert_eq!(words[0].confidence, 96.5);
        assert_eq!(words[2].line, (1, 1, 2));
    }

    #[test]
    fn word_box_is_split_evenly() {
        let (text, geom) = place_words(&parse_tsv(TSV), 1000, 500);
        assert_eq!(text, "Daò đi\nab\n");
        assert_eq!(geom.len(), text.chars().count());
        let u = |v: f32| to_unit(v);
        assert_eq!(geom[0], [u(0.1), u(0.1), u(0.1 + 0.08 / 3.0), u(0.14)]);
        assert_eq!(geom[2][2], u(0.18));
        // Dấu cách lấp khoảng giữa hai từ, cao bằng cả hai.
        assert_eq!(geom[3], [u(0.18), u(0.1), u(0.2), u(0.14)]);
        assert_eq!(geom[6], [u(0.24), u(0.11), u(0.24), u(0.13)]);
        assert_eq!(place_words(&[], 10, 10), (String::new(), vec![]));
    }

    #[cfg(unix)]
    mod child {
        use super::*;

        fn sh(script: &str) -> Command {
            let mut c = Command::new("/bin/sh");
            c.args(["-c", script]);
            c
        }

        #[test]
        fn hung_child_is_killed_even_with_unread_input() {
            let input = vec![0; 4 << 20];
            let started = Instant::now();
            let r = run(
                sh("exec sleep 30"),
                &input,
                Duration::from_millis(200),
                &|| false,
            );
            assert_eq!(r, Err(OcrError::TimedOut));
            let r = run(
                sh("while :; do :; done"),
                &input,
                Duration::from_millis(200),
                &|| false,
            );
            assert_eq!(r, Err(OcrError::TimedOut), "chạy mãi không xong");
            let r = run(
                sh("exec sleep 30"),
                &input,
                Duration::from_secs(30),
                &|| true,
            );
            assert_eq!(r, Err(OcrError::Cancelled));
            assert!(started.elapsed() < Duration::from_secs(5));
        }

        /// Nghỉ nhiều hơn làm, tổng thời gian vượt hạn vài lần: vẫn không phải là treo.
        #[test]
        fn a_starved_program_is_not_a_hung_one() {
            let slow = "for i in 1 2 3 4 5 6; do sleep 0.2; n=0; \
                        while [ $n -lt 20000 ]; do n=$((n+1)); done; done; echo xong";
            let started = Instant::now();
            let limit = Duration::from_millis(900);
            assert_eq!(run(sh(slow), b"", limit, &|| false).unwrap(), "xong\n");
            assert!(started.elapsed() > limit);
        }

        #[test]
        fn failures_are_told_apart() {
            let go = |s: &str| run(sh(s), b"", Duration::from_secs(9), &|| false);
            assert_eq!(go("cat; echo xong").unwrap(), "xong\n");
            assert!(
                matches!(go("echo ảnh lỗi >&2; exit 3"), Err(OcrError::Failed(m)) if m.starts_with("ảnh lỗi"))
            );
            let missing = go("echo 'Could not initialize tesseract.' >&2; exit 1");
            assert!(matches!(missing, Err(OcrError::Unavailable(_))));
            let gone = run(
                Command::new("/khong/co"),
                b"",
                Duration::from_secs(1),
                &|| false,
            );
            assert!(matches!(gone, Err(OcrError::Unavailable(_))));
        }
    }
}
