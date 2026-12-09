//! Source-language direction detection.

use serde::{Deserialize, Serialize};

/// Translation direction.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Direction {
    /// Non-CJK input translated to Chinese.
    EnToZh,
    /// CJK input translated to English.
    ZhToEn,
}

/// Return `true` when `s` contains at least one CJK character.
///
/// CJK means the ideograph blocks `U+4E00..=U+9FFF` and `U+3400..=U+4DBF`,
/// plus the CJK symbols and punctuation block `U+3000..=U+303F` (which holds
/// the ideographic space). Fullwidth Latin letters and digits (`U+FF00` block)
/// do not count.
pub fn contains_cjk(s: &str) -> bool {
    s.chars().any(is_cjk)
}

fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3000..=0x303F
    )
}

/// Detect the translation direction of `s`.
///
/// Any CJK character selects [`Direction::ZhToEn`]; otherwise the result is
/// [`Direction::EnToZh`]. An empty string is not CJK, so it maps to
/// [`Direction::EnToZh`].
pub fn detect(s: &str) -> Direction {
    if contains_cjk(s) {
        Direction::ZhToEn
    } else {
        Direction::EnToZh
    }
}
