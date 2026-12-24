//! Hộp của từng ký tự, nén zstd (07 mục 3.4).

use crate::error::{Error, Result};

/// `[x0, y0, x1, y1]` chuẩn hóa về `0..=65535` mỗi chiều; gốc trên trái, trang đã xoay và cắt theo CropBox.
pub type CharBox = [u16; 4];

const BYTES: usize = 8;
const LEVEL: i32 = 3;

pub fn encode(boxes: &[CharBox]) -> Result<Vec<u8>> {
    let raw: Vec<u8> = boxes
        .iter()
        .flatten()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    zstd::bulk::compress(&raw, LEVEL).map_err(|e| Error::Invalid(format!("nén tọa độ: {e}")))
}

/// `chars` là số ký tự của trang: kích thước đã biết trước nên dữ liệu hỏng không làm cấp phát quá tay.
pub fn decode(blob: &[u8], chars: usize) -> Result<Vec<CharBox>> {
    let raw = zstd::bulk::decompress(blob, chars * BYTES)
        .map_err(|e| Error::Corrupt(format!("tọa độ: {e}")))?;
    if raw.len() != chars * BYTES {
        return Err(Error::Corrupt(format!(
            "tọa độ có {} byte, cần {}",
            raw.len(),
            chars * BYTES
        )));
    }
    Ok(raw
        .as_chunks::<BYTES>()
        .0
        .iter()
        .map(|c| std::array::from_fn(|i| u16::from_le_bytes([c[i * 2], c[i * 2 + 1]])))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn round_trip(boxes in proptest::collection::vec(any::<CharBox>(), 0..600)) {
            let blob = encode(&boxes).unwrap();
            prop_assert_eq!(decode(&blob, boxes.len()).unwrap(), boxes);
        }
    }

    #[test]
    fn wrong_length_or_garbage_is_an_error() {
        let blob = encode(&[[1, 2, 3, 4]; 10]).unwrap();
        assert!(decode(&blob, 9).is_err());
        assert!(decode(&blob, 11).is_err());
        assert!(decode(b"khong phai zstd", 10).is_err());
    }
}
