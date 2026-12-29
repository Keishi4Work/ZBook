//! Model bố cục PP-DocLayoutV4 (ONNX, CPU): thân bài, tiêu đề, chú thích, bảng, công thức và thứ tự đọc.

use crate::script::{Found, Label, Layout};
use anyhow::{Context as _, Result, bail, ensure};
use ort::session::Session;
use ort::value::Tensor;
use std::path::Path;
use zbook_pdf::Bitmap;

/// Cạnh ảnh vào của model.
const SIDE: usize = 800;
/// Giữ cả vùng điểm thấp: bước chỉnh bằng chữ dùng chúng để nhận chú thích hình.
const KEEP: f32 = 0.1;
/// Bề rộng ảnh trang đưa vào, khoảng 150 dpi với khổ A4.
pub const PAGE_WIDTH: u32 = 1240;

pub struct LayoutModel {
    session: Session,
}

impl LayoutModel {
    /// `library`: `libonnxruntime`. Chỉ lần gọi đầu trong tiến trình mới nạp thư viện.
    pub fn load(library: &Path, model: &Path, threads: usize) -> Result<Self> {
        let env = ort::init_from(library)
            .with_context(|| format!("không nạp được {}", library.display()))?
            .build()?;
        let builder = Session::builder(&env)?;
        let session = builder
            .with_intra_threads(threads)
            .map_err(|e| anyhow::anyhow!("số luồng: {e}"))?
            .commit_from_file(model)
            .with_context(|| format!("không nạp được {}", model.display()))?;
        Ok(Self { session })
    }

    pub fn find(&mut self, page: &Bitmap) -> Result<Layout> {
        ensure!(page.width > 0 && page.height > 0, "ảnh trang rỗng");
        let image = Tensor::from_array(([1, 3, SIDE, SIDE], input(page)))?;
        let shape = Tensor::from_array(([1, 2], vec![SIDE as f32; 2]))?;
        // Tọa độ trả về nằm trong khung 800 × 800
        let scale = Tensor::from_array(([1, 2], vec![1.0f32; 2]))?;
        let out = self.session.run(ort::inputs! {
            "im_shape" => shape,
            "image" => image,
            "scale_factor" => scale,
        })?;
        let (dims, boxes) = out[0].try_extract_tensor::<f32>()?;
        let columns = usize::try_from(dims[1])?;
        ensure!(
            columns >= 6 && columns % 2 == 0,
            "model trả về {columns} cột"
        );
        let queries: Vec<usize> = match out[2].try_extract_tensor::<i64>() {
            Ok((_, q)) => q.iter().map(|&q| q as usize).collect(),
            Err(_) => out[2]
                .try_extract_tensor::<i32>()?
                .1
                .iter()
                .map(|&q| q as usize)
                .collect(),
        };
        let (dims, relation) = out[3].try_extract_tensor::<f32>()?;
        let side = usize::try_from(*dims.last().context("thiếu bảng thứ tự")?)?;
        let rows: Vec<(usize, &[f32])> = queries
            .iter()
            .copied()
            .zip(boxes.chunks_exact(columns))
            .filter(|(_, r)| r[1] > KEEP)
            .collect();
        let mut found = Vec::with_capacity(rows.len());
        for &(q, row) in &rows {
            let Some(&label) = Label::ALL.get(row[0] as usize) else {
                bail!("model trả về lớp {}", row[0]);
            };
            let ends = |from: usize| {
                let values = row[from..].iter().step_by(2).map(|v| v / SIDE as f32);
                values.fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| {
                    (a.min(v), b.max(v))
                })
            };
            let ((x0, x1), (y0, y1)) = (ends(2), ends(3));
            let before = rows.iter().map(|&(other, _)| {
                let logit = relation.get(q * side + other).copied().unwrap_or(0.0);
                (255.0 / (1.0 + (-logit).exp())).round() as u8
            });
            found.push(Found {
                label,
                score: row[1],
                rect: [x0, y0, x1, y1],
                before: before.collect(),
            });
        }
        Ok(Layout(found))
    }
}

/// Ảnh RGB 800 × 800, từng kênh một, giá trị 0 đến 1.
fn input(page: &Bitmap) -> Vec<f32> {
    let (w, h) = (page.width as usize, page.height as usize);
    let (across, down) = (cubic(w), cubic(h));
    // Thu ngang trước rồi thu dọc
    let mut rows = vec![0f32; h * SIDE * 3];
    for (line, out) in page
        .data
        .chunks_exact(w * 4)
        .zip(rows.as_chunks_mut::<{ SIDE * 3 }>().0)
    {
        for (taps, px) in across.iter().zip(out.as_chunks_mut::<3>().0) {
            for &(at, weight) in taps {
                let bgra = &line[at * 4..];
                for (c, v) in px.iter_mut().enumerate() {
                    *v += weight * f32::from(bgra[2 - c]);
                }
            }
        }
    }
    let mut image = vec![0f32; 3 * SIDE * SIDE];
    for (y, taps) in down.iter().enumerate() {
        for &(at, weight) in taps {
            for (x, px) in rows[at * SIDE * 3..][..SIDE * 3]
                .as_chunks::<3>()
                .0
                .iter()
                .enumerate()
            {
                for (c, v) in px.iter().enumerate() {
                    image[c * SIDE * SIDE + y * SIDE + x] += weight * v / 255.0;
                }
            }
        }
    }
    for v in &mut image {
        *v = v.clamp(0.0, 1.0);
    }
    image
}

/// Bốn điểm lấy mẫu và trọng số cho mỗi điểm ra, cùng công thức với `INTER_CUBIC` của OpenCV mà model được học.
fn cubic(from: usize) -> Vec<[(usize, f32); 4]> {
    const A: f32 = -0.75;
    let weight = |d: f32| {
        let d = d.abs();
        if d <= 1.0 {
            ((A + 2.0) * d - (A + 3.0)) * d * d + 1.0
        } else {
            ((A * d - 5.0 * A) * d + 8.0 * A) * d - 4.0 * A
        }
    };
    (0..SIDE)
        .map(|i| {
            let at = (i as f32 + 0.5) * from as f32 / SIDE as f32 - 0.5;
            let base = at.floor();
            std::array::from_fn(|k| {
                let p = base + k as f32 - 1.0;
                (p.clamp(0.0, from as f32 - 1.0) as usize, weight(at - p))
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_page_stays_flat_and_channels_are_rgb() {
        let data = [30u8, 60, 90, 255].repeat(37 * 1100);
        let image = input(&Bitmap {
            width: 37,
            height: 1100,
            data,
        });
        for (c, want) in [90.0, 60.0, 30.0].into_iter().enumerate() {
            let channel = &image[c * SIDE * SIDE..][..SIDE * SIDE];
            assert!(channel.iter().all(|v| (v - want / 255.0).abs() < 1e-3));
        }
    }
}
