//! Đọc file theo khối 64 KB. PDFium xin từng mẩu vài trăm byte, và `BufReader` bỏ bộ đệm mỗi lần `seek`.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};

const BLOCK: usize = 64 * 1024;

pub(crate) struct BlockReader {
    file: File,
    pos: u64,
    block: Vec<u8>,
    block_at: u64,
}

impl BlockReader {
    pub(crate) fn new(file: File) -> Self {
        Self {
            file,
            pos: 0,
            block: Vec::new(),
            block_at: 0,
        }
    }

    fn fill(&mut self) -> io::Result<()> {
        self.block_at = self.pos - self.pos % BLOCK as u64;
        self.block.clear();
        self.file.seek(SeekFrom::Start(self.block_at))?;
        (&self.file)
            .take(BLOCK as u64)
            .read_to_end(&mut self.block)?;
        Ok(())
    }

    fn cached(&self) -> &[u8] {
        let offset = self.pos.checked_sub(self.block_at).unwrap_or(u64::MAX);
        usize::try_from(offset)
            .ok()
            .and_then(|o| self.block.get(o..))
            .unwrap_or(&[])
    }
}

impl Read for BlockReader {
    /// Đọc đủ `buf` trừ khi hết file: PDFium coi đọc thiếu là lỗi.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut done = 0;
        while done < buf.len() {
            if self.cached().is_empty() {
                if buf.len() - done >= BLOCK {
                    self.file.seek(SeekFrom::Start(self.pos))?;
                    let n = self.file.read(&mut buf[done..])?;
                    if n == 0 {
                        break;
                    }
                    done += n;
                    self.pos += n as u64;
                    continue;
                }
                self.fill()?;
                if self.cached().is_empty() {
                    break;
                }
            }
            let part = self.cached();
            let n = part.len().min(buf.len() - done);
            buf[done..done + n].copy_from_slice(&part[..n]);
            done += n;
            self.pos += n as u64;
        }
        Ok(done)
    }
}

impl Seek for BlockReader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.pos = match to {
            SeekFrom::Start(p) => p,
            SeekFrom::End(d) => self.file.metadata()?.len().saturating_add_signed(d),
            SeekFrom::Current(d) => self.pos.saturating_add_signed(d),
        };
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn matches_plain_reads_at_any_offset() {
        let data: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(&data).unwrap();
        let mut r = BlockReader::new(f);
        assert_eq!(r.seek(SeekFrom::End(0)).unwrap(), data.len() as u64);
        for (at, len) in [
            (0, 10),
            (65_530, 20),
            (5, 200_000),
            (131_072, 512),
            (299_990, 50),
            (400_000, 8),
            (3, 3),
        ] {
            r.seek(SeekFrom::Start(at as u64)).unwrap();
            let mut buf = vec![0; len];
            let n = r.read(&mut buf).unwrap();
            let want = data.get(at..(at + len).min(data.len())).unwrap_or(&[]);
            assert_eq!(&buf[..n], want, "tại {at}, dài {len}");
        }
    }
}
