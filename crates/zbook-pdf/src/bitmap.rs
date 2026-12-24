//! Ảnh trang đã vẽ và các phép đổi thuần CPU trên nó, để chạy ở pool nền.

/// Ảnh BGRA 8 bit, xếp khít từng dòng.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Ảnh xám 8 bit cho OCR.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrayImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Màu trang (PDF-11). Màu do bên gọi đưa vào, lấy từ `paper` trong `design/tokens.json`; mỗi màu là `[r, g, b]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaperTone {
    Original,
    /// Nhân ảnh với màu giấy.
    Soft {
        paper: [u8; 3],
    },
    /// Đảo độ sáng, giữ sắc màu; trắng thành `paper`, đen thành `ink`.
    Dark {
        paper: [u8; 3],
        ink: [u8; 3],
    },
}

impl Bitmap {
    /// Đổi màu tại chỗ. Alpha giữ nguyên.
    pub fn recolor(&mut self, tone: PaperTone) {
        match tone {
            PaperTone::Original => {}
            PaperTone::Soft { paper: [r, g, b] } => {
                let lut = [b, g, r].map(|m| scale_table(0, m));
                for px in self.data.as_chunks_mut::<4>().0 {
                    for c in 0..3 {
                        px[c] = lut[c][usize::from(px[c])];
                    }
                }
            }
            PaperTone::Dark { paper, ink } => {
                let lut = [2, 1, 0].map(|c| scale_table(paper[c], ink[c]));
                for px in self.data.as_chunks_mut::<4>().0 {
                    let max = px[0].max(px[1]).max(px[2]);
                    let min = px[0].min(px[1]).min(px[2]);
                    // Đảo độ sáng HSL mà không đổi sắc: cộng cùng một lượng vào cả ba kênh.
                    let shift = 255 - i16::from(max) - i16::from(min);
                    for c in 0..3 {
                        px[c] = lut[c][(i16::from(px[c]) + shift) as usize];
                    }
                }
            }
        }
    }

    /// Cắt thành các dải ngang cao tối đa `height`, từ trên xuống.
    pub fn split(&self, height: u32) -> Vec<Bitmap> {
        let stride = self.width as usize * 4;
        self.data
            .chunks(stride * height.max(1) as usize)
            .map(|part| Bitmap {
                width: self.width,
                height: (part.len() / stride) as u32,
                data: part.to_vec(),
            })
            .collect()
    }

    pub fn to_gray(&self) -> GrayImage {
        let data = self
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&[b, g, r, _]| luma(r, g, b))
            .collect();
        GrayImage {
            width: self.width,
            height: self.height,
            data,
        }
    }
}

impl GrayImage {
    /// PGM nhị phân (P5), dạng Tesseract đọc được từ stdin.
    pub fn to_pgm(&self) -> Vec<u8> {
        let mut out = format!("P5\n{} {}\n255\n", self.width, self.height).into_bytes();
        out.extend_from_slice(&self.data);
        out
    }
}

fn luma(r: u8, g: u8, b: u8) -> u8 {
    ((u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 + 500) / 1000) as u8
}

/// Bảng đưa 0..=255 về đoạn từ `at_zero` tới `at_max`.
fn scale_table(at_zero: u8, at_max: u8) -> [u8; 256] {
    let (a, b) = (i32::from(at_zero), i32::from(at_max));
    std::array::from_fn(|i| (a + ((b - a) * i as i32 + (b - a).signum() * 127) / 255) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: PaperTone = PaperTone::Dark {
        paper: [0x1B, 0x1C, 0x1F],
        ink: [0xD0, 0xD1, 0xD4],
    };

    fn one(rgb: [u8; 3], tone: PaperTone) -> [u8; 3] {
        let [r, g, b] = rgb;
        let mut bmp = Bitmap {
            width: 1,
            height: 1,
            data: vec![b, g, r, 255],
        };
        bmp.recolor(tone);
        assert_eq!(bmp.data[3], 255);
        [bmp.data[2], bmp.data[1], bmp.data[0]]
    }

    #[test]
    fn soft_multiplies_by_paper() {
        let soft = PaperTone::Soft {
            paper: [0xF6, 0xEE, 0xDD],
        };
        assert_eq!(one([255; 3], soft), [0xF6, 0xEE, 0xDD]);
        assert_eq!(one([0; 3], soft), [0; 3]);
        assert_eq!(one([12, 200, 99], PaperTone::Original), [12, 200, 99]);
    }

    #[test]
    fn dark_swaps_paper_and_ink_and_keeps_hue() {
        assert_eq!(one([255; 3], DARK), [0x1B, 0x1C, 0x1F]);
        assert_eq!(one([0; 3], DARK), [0xD0, 0xD1, 0xD4]);
        // Đỏ đậm vẫn là đỏ, chỉ sáng lên.
        let [r, g, b] = one([120, 0, 0], DARK);
        assert!(r > g && r > b && r > 120, "{r} {g} {b}");
    }

    #[test]
    fn split_keeps_every_row() {
        let bmp = Bitmap {
            width: 2,
            height: 5,
            data: (0..40).collect(),
        };
        let parts = bmp.split(2);
        assert_eq!(
            parts.iter().map(|p| p.height).collect::<Vec<_>>(),
            [2, 2, 1]
        );
        assert_eq!(
            parts
                .iter()
                .flat_map(|p| p.data.clone())
                .collect::<Vec<_>>(),
            bmp.data
        );
    }

    #[test]
    fn pgm_has_size_and_pixels() {
        let bmp = Bitmap {
            width: 2,
            height: 1,
            data: vec![255, 255, 255, 255, 0, 0, 0, 255],
        };
        assert_eq!(bmp.to_gray().to_pgm(), b"P5\n2 1\n255\n\xff\x00");
    }
}
