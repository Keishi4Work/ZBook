//! Thêm file: danh sách hiện ngay từ tên, băm nội dung chạy sau (N1).

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;
use unicode_normalization::UnicodeNormalization;
use zbook_core::DocHash;

const PARALLEL: usize = 2;
const CHUNK: usize = 1 << 20;

/// Một hàng hiện ở sidebar trước khi biết nội dung file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picked {
    pub path: PathBuf,
    /// Tên file, bỏ đuôi `.pdf`.
    pub title: String,
}

/// Lọc các PDF trong những gì người dùng vừa thả, giữ thứ tự, bỏ đường dẫn lặp. Không đọc đĩa.
pub fn pick(paths: impl IntoIterator<Item = PathBuf>) -> Vec<Picked> {
    let mut out: Vec<Picked> = Vec::new();
    for path in paths {
        let is_pdf = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
        let Some(stem) = path.file_stem().filter(|_| is_pdf) else {
            continue;
        };
        let title = stem.to_string_lossy().nfc().collect();
        if !out.iter().any(|p| p.path == path) {
            out.push(Picked { path, title });
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStamp {
    pub hash: DocHash,
    pub size: u64,
    /// Giờ sửa, mili giây Unix.
    pub mtime: i64,
}

/// BLAKE3 của cả file. `stop` bật lên thì trả lỗi `Interrupted`.
pub fn hash_file(path: &Path, stop: &AtomicBool) -> io::Result<FileStamp> {
    let mut file = File::open(path)?;
    let meta = file.metadata()?;
    let mtime = match meta.modified()?.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i64,
        Err(before) => -(before.duration().as_millis() as i64),
    };
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0; CHUNK];
    let mut size = 0;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "đã thôi băm"));
        }
        // `Interrupted` ở đây là của hệ điều hành, đọc lại là được.
        let n = match file.read(&mut buf) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            r => r?,
        };
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        size += n as u64;
    }
    Ok(FileStamp {
        hash: DocHash(*hasher.finalize().as_bytes()),
        size,
        mtime,
    })
}

#[derive(Debug)]
pub struct Hashed {
    /// Vị trí trong danh sách đã đưa vào [`HashRun::start`].
    pub index: usize,
    pub stamp: io::Result<FileStamp>,
}

/// Lượt băm chạy nền, hai file một lúc. Bỏ đối tượng này là thôi băm.
pub struct HashRun {
    results: flume::Receiver<Hashed>,
    stop: Arc<AtomicBool>,
}

impl HashRun {
    pub fn start(files: Vec<PathBuf>) -> io::Result<Self> {
        let (tx, results) = flume::unbounded();
        let run = Self {
            results,
            stop: Arc::default(),
        };
        let files = Arc::new(files);
        let next = Arc::new(AtomicUsize::new(0));
        for _ in 0..PARALLEL.min(files.len()) {
            let (files, next, stop, tx) =
                (files.clone(), next.clone(), run.stop.clone(), tx.clone());
            std::thread::Builder::new()
                .name("import-hash".into())
                .spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(path) = files.get(index) else { return };
                        if tx
                            .send(Hashed {
                                index,
                                stamp: hash_file(path, &stop),
                            })
                            .is_err()
                        {
                            return;
                        }
                    }
                })?;
        }
        Ok(run)
    }

    /// Kết quả theo thứ tự xong trước. Kênh đóng là đã xong hết.
    pub fn results(&self) -> &flume::Receiver<Hashed> {
        &self.results
    }
}

impl Drop for HashRun {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_keeps_only_pdfs_once() {
        let names = [
            "a/Giáo trình.PDF",
            "a/anh.png",
            "b/ky vong.pdf",
            "a/Giáo trình.PDF",
            "pdf",
        ];
        let got: Vec<_> = pick(names.map(PathBuf::from))
            .into_iter()
            .map(|p| p.title)
            .collect();
        assert_eq!(got, ["Giáo trình", "ky vong"]);
    }

    #[test]
    fn hashes_every_file_and_reports_missing_ones() {
        let dir = tempfile::tempdir().unwrap();
        let mut files: Vec<PathBuf> = (0..9u8)
            .map(|i| {
                let p = dir.path().join(format!("{i}.pdf"));
                std::fs::write(&p, vec![i; 3_000_000]).unwrap();
                p
            })
            .collect();
        files.push(dir.path().join("mat.pdf"));
        let run = HashRun::start(files).unwrap();
        let mut got: Vec<Hashed> = run.results().iter().collect();
        got.sort_by_key(|h| h.index);
        assert_eq!(got.len(), 10);
        for (i, h) in got[..9].iter().enumerate() {
            let stamp = h.stamp.as_ref().unwrap();
            assert_eq!(
                stamp.hash.0,
                *blake3::hash(&vec![i as u8; 3_000_000]).as_bytes()
            );
            assert_eq!(stamp.size, 3_000_000);
            assert!(stamp.mtime > 1_600_000_000_000);
        }
        assert_eq!(
            got[9].stamp.as_ref().unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }

    #[test]
    fn stop_flag_ends_hashing() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.pdf");
        std::fs::write(&p, "x").unwrap();
        assert_eq!(
            hash_file(&p, &AtomicBool::new(true)).unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        assert!(
            HashRun::start(Vec::new())
                .unwrap()
                .results()
                .recv()
                .is_err()
        );
    }
}
