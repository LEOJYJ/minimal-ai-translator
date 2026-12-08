//! Global hotkey parsing and registration.
//!
//! [`parse_hotkey`] turns a user-facing spec such as `Ctrl+Alt+T` into the
//! modifier mask and virtual-key code expected by `RegisterHotKey`. The actual
//! registration runs on the tray control thread's window (see [`crate::tray`]),
//! because `RegisterHotKey` needs a message queue and must not block the Slint
//! UI thread.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS,
};

/// `MOD_ALT` modifier bit.
pub const MOD_ALT: u32 = 0x0001;
/// `MOD_CONTROL` modifier bit.
pub const MOD_CONTROL: u32 = 0x0002;
/// `MOD_SHIFT` modifier bit.
pub const MOD_SHIFT: u32 = 0x0004;
/// `MOD_WIN` modifier bit.
pub const MOD_WIN: u32 = 0x0008;
/// `MOD_NOREPEAT` registration flag, kept out of parsed results.
pub const MOD_NOREPEAT: u32 = 0x4000;

/// Identifier used for the single application hotkey.
pub const HOTKEY_ID: i32 = 1;

/// Parse a hotkey spec into `(modifier mask, virtual-key code)`.
///
/// Modifiers are case-insensitive and accept `Ctrl`/`Control`, `Alt`, `Shift`
/// and `Win`/`Windows`; the last segment is one letter, one digit or `F1` to
/// `F24`. A spec without a letter/digit key, with an empty segment, with an
/// unknown modifier or without any modifier returns `None`.
pub fn parse_hotkey(spec: &str) -> Option<(u32, u32)> {
    let parts: Vec<&str> = spec.split('+').map(str::trim).collect();
    if parts.len() < 2 || parts.iter().any(|part| part.is_empty()) {
        return None;
    }

    let mut modifiers = 0u32;
    for part in &parts[..parts.len() - 1] {
        modifiers |= match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => MOD_CONTROL,
            "alt" => MOD_ALT,
            "shift" => MOD_SHIFT,
            "win" | "windows" => MOD_WIN,
            _ => return None,
        };
    }

    Some((modifiers, key_code(parts[parts.len() - 1])?))
}

/// Report whether `spec` parses to a usable hotkey.
pub fn is_valid_hotkey(spec: &str) -> bool {
    parse_hotkey(spec).is_some()
}

/// Resolve a single key segment to a virtual-key code.
fn key_code(key: &str) -> Option<u32> {
    let bytes = key.as_bytes();
    if bytes.len() == 1 {
        let byte = bytes[0].to_ascii_uppercase();
        return if byte.is_ascii_alphanumeric() {
            Some(byte as u32)
        } else {
            None
        };
    }

    if bytes.len() <= 3 && (bytes[0] == b'f' || bytes[0] == b'F') {
        let number: u32 = std::str::from_utf8(&bytes[1..]).ok()?.parse().ok()?;
        if (1..=24).contains(&number) {
            return Some(0x70 + number - 1);
        }
    }

    None
}

/// Register `spec` on `hwnd`; returns `false` for invalid or taken hotkeys.
///
/// The window must belong to the calling thread; call this from the tray
/// control thread only.
pub fn register_on(hwnd: HWND, spec: &str) -> bool {
    let Some((modifiers, virtual_key)) = parse_hotkey(spec) else {
        return false;
    };
    unsafe {
        RegisterHotKey(
            Some(hwnd),
            HOTKEY_ID,
            HOT_KEY_MODIFIERS(modifiers | MOD_NOREPEAT),
            virtual_key,
        )
        .is_ok()
    }
}

/// Release the hotkey previously registered on `hwnd`, if any.
pub fn unregister_from(hwnd: HWND) {
    unsafe {
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
    }
}
