//! Selection filters: decide whether a captured selection should be translated.

use std::time::Duration;

/// Minimum gap between two selection-triggered translations.
pub const COOLDOWN: Duration = Duration::from_millis(400);

/// Gate for explicit triggers (hotkey, tray menu).
///
/// No length cap, no cooldown and no duplicate suppression: long text is
/// truncated later by the translation pipeline.
pub fn should_translate_hotkey(text: Option<&str>, min: usize) -> bool {
    let Some(text) = text else {
        return false;
    };
    let trimmed = text.trim();
    trimmed.chars().count() >= min && trimmed.chars().any(char::is_alphabetic)
}

/// Gate for selection-release triggers.
///
/// Accepts trimmed text whose length is within `[min, max]`, that contains at
/// least one letter, arrives at least [`COOLDOWN`] after the previous trigger
/// and differs from `last`.
pub fn should_translate_release(
    text: Option<&str>,
    last: Option<&str>,
    since_last: Duration,
    min: usize,
    max: usize,
) -> bool {
    let Some(text) = text else {
        return false;
    };
    let trimmed = text.trim();
    let length = trimmed.chars().count();
    if length < min || length > max {
        return false;
    }
    if !trimmed.chars().any(char::is_alphabetic) {
        return false;
    }
    if since_last < COOLDOWN {
        return false;
    }
    if last == Some(text) {
        return false;
    }
    true
}
