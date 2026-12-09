//! Popup placement relative to the cursor, constrained to a monitor work area.

/// Distance between the cursor and the popup, in pixels.
pub const GAP: i32 = 12;

/// Monitor work area in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// Place a popup of `size` next to `cursor`, preferring below-right.
///
/// The popup flips to the left or above the cursor when it would overflow the
/// work area, then clamps into it. A work area smaller than the popup pins the
/// popup to the area's top-left corner.
pub fn place(cursor: (i32, i32), size: (i32, i32), area: Rect) -> (i32, i32) {
    let right = area.left + area.width;
    let bottom = area.top + area.height;

    let mut left = cursor.0 + GAP;
    let mut top = cursor.1 + GAP;

    if left + size.0 > right {
        left = cursor.0 - size.0 - GAP;
    }
    if top + size.1 > bottom {
        top = cursor.1 - size.1 - GAP;
    }

    let max_left = (right - size.0).max(area.left);
    let max_top = (bottom - size.1).max(area.top);

    (left.clamp(area.left, max_left), top.clamp(area.top, max_top))
}
