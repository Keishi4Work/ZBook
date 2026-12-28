//! Định danh dùng chung giữa các crate.

use serde::{Deserialize, Serialize};
use std::fmt;

macro_rules! row_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub i64);
    };
}

row_id!(
    /// Khóa của bảng `doc`. Có thể bị cấp lại sau khi khôi phục sao lưu (07 mục 3.6): danh tính thật là [`DocHash`].
    DocId
);
row_id!(ProjectId);
row_id!(NoteId);
row_id!(
    /// Thư mục người dùng xếp trong một project.
    FolderId
);

/// Số trang đếm từ 0. Giao diện và link `zbook://` đếm từ 1: đổi bằng [`PageIx::display`] và
/// [`PageIx::from_display`], không cộng trừ tay.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PageIx(pub u32);

impl PageIx {
    pub fn display(self) -> u32 {
        self.0 + 1
    }

    pub fn from_display(n: u32) -> Option<Self> {
        n.checked_sub(1).map(Self)
    }
}

/// BLAKE3 của toàn bộ nội dung file PDF.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DocHash(pub [u8; 32]);

impl DocHash {
    /// 8 byte đầu, là phần nằm trong link `zbook://doc/<16 hex>`.
    pub fn prefix(&self) -> [u8; 8] {
        let mut p = [0; 8];
        p.copy_from_slice(&self.0[..8]);
        p
    }

    pub fn to_hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn from_hex(s: &str) -> Option<Self> {
        let mut out = [0u8; 32];
        if s.len() != 64 || !s.is_ascii() {
            return None;
        }
        for (i, b) in out.iter_mut().enumerate() {
            *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
        }
        Some(Self(out))
    }
}

impl fmt::Debug for DocHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DocHash({}…)", &self.to_hex()[..16])
    }
}

impl Serialize for DocHash {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for DocHash {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::from_hex(&s).ok_or_else(|| serde::de::Error::custom("hash phải là 64 ký tự hex"))
    }
}
