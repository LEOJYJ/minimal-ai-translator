//! Clipboard fallback for selections that UIA cannot expose.
//!
//! The fallback forces Ctrl+C, but it only trusts the result when the clipboard
//! sequence number changed. It snapshots the clipboard first and restores that
//! snapshot only when nobody else touched the clipboard after the copy. Any
//! format that cannot be snapshotted (or that carries a GDI handle) aborts the
//! fallback before Ctrl+C, so the original clipboard is left untouched.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_C, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};

/// Clipboard format for UTF-16 text.
pub const CF_UNICODETEXT: u32 = 13;

/// Formats that carry GDI handles instead of global memory blocks.
const GDI_FORMATS: [u32; 4] = [
    2,  // CF_BITMAP
    3,  // CF_METAFILEPICT
    9,  // CF_PALETTE
    14, // CF_ENHMETAFILE
];

/// Modifier keys that must be released before synthesizing Ctrl+C.
const MODIFIER_KEYS: [VIRTUAL_KEY; 5] = [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN];

/// Maximum time to wait for the user to release the hotkey modifiers.
const MODIFIER_WAIT: Duration = Duration::from_millis(150);

/// Maximum time to wait for the clipboard sequence number to change.
const COPY_WAIT: Duration = Duration::from_millis(150);

/// Poll interval while waiting for the copy.
const COPY_POLL: Duration = Duration::from_millis(10);

/// A captured clipboard format and its raw bytes.
struct ClipboardEntry {
    format: u32,
    bytes: Vec<u8>,
}

/// All clipboard formats captured before the synthesized copy.
struct ClipboardSnapshot {
    entries: Vec<ClipboardEntry>,
}

/// Accept a copy only when the clipboard sequence number changed.
///
/// `seq_after == 0` means the sequence number could not be read, so it is
/// treated as no copy.
pub fn accept_after_copy(seq_before: u32, seq_after: u32) -> bool {
    seq_after != 0 && seq_after != seq_before
}

/// Decode a NUL-terminated UTF-16LE byte buffer, trimming the trailing bytes.
///
/// Returns `None` for an empty buffer, an empty string or invalid UTF-16.
pub fn text_from_utf16_bytes(bytes: &[u8]) -> Option<String> {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    if units.is_empty() {
        return None;
    }
    String::from_utf16(&units)
        .ok()
        .filter(|text| !text.is_empty())
}

/// Capture the current selection through the clipboard.
///
/// Returns the copied text, or `None` when the clipboard cannot be safely
/// snapshotted, the copy did not change the clipboard, or no UTF-16 text was
/// written.
pub fn capture_via_clipboard() -> Option<String> {
    unsafe {
        let snapshot = snapshot_clipboard()?;
        let seq_before = GetClipboardSequenceNumber();

        wait_for_modifiers();
        if !send_copy() {
            return None;
        }

        let seq_after = wait_for_sequence_change(seq_before);
        if !accept_after_copy(seq_before, seq_after) {
            return None;
        }

        let text = read_unicode_text();

        if GetClipboardSequenceNumber() == seq_after {
            restore_clipboard(&snapshot);
        }

        text.map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty())
    }
}

/// Wait up to [`MODIFIER_WAIT`] for the hotkey modifiers to be released.
fn wait_for_modifiers() {
    let start = Instant::now();
    while !modifiers_released() && start.elapsed() < MODIFIER_WAIT {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Report whether no modifier key is currently held down.
fn modifiers_released() -> bool {
    MODIFIER_KEYS
        .iter()
        .all(|key| unsafe { (GetAsyncKeyState(key.0 as i32) as u16 & 0x8000) == 0 })
}

/// Synthesize Ctrl+C, with small gaps so the target sees Ctrl held for the C
/// key. One batched inject can leave the modifier already released by the time
/// the target drains its message queue.
fn send_copy() -> bool {
    send_key(VK_CONTROL, false)
        && pause()
        && send_key(VK_C, false)
        && pause()
        && send_key(VK_C, true)
        && pause()
        && send_key(VK_CONTROL, true)
}

/// Build one keyboard input event.
fn key_input(key: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Inject one keyboard event.
fn send_key(key: VIRTUAL_KEY, up: bool) -> bool {
    let input = key_input(key, up);
    unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) == 1 }
}

/// Short pause between injected key events.
fn pause() -> bool {
    std::thread::sleep(Duration::from_millis(10));
    true
}

/// Poll the clipboard sequence number until it changes or [`COPY_WAIT`] elapses.
fn wait_for_sequence_change(seq_before: u32) -> u32 {
    let start = Instant::now();
    let mut current = unsafe { GetClipboardSequenceNumber() };
    while current == seq_before && start.elapsed() < COPY_WAIT {
        std::thread::sleep(COPY_POLL);
        current = unsafe { GetClipboardSequenceNumber() };
    }
    current
}

/// Snapshot every clipboard format, aborting on GDI formats or read failures.
unsafe fn snapshot_clipboard() -> Option<ClipboardSnapshot> {
    if !open_clipboard() {
        return None;
    }
    let snapshot = (|| {
        let mut entries = Vec::new();
        let mut format = 0u32;
        loop {
            format = EnumClipboardFormats(format);
            if format == 0 {
                break;
            }
            if GDI_FORMATS.contains(&format) {
                return None;
            }
            let handle = GetClipboardData(format).ok()?;
            let global = HGLOBAL(handle.0);
            let size = GlobalSize(global);
            if size == 0 {
                return None;
            }
            let ptr = GlobalLock(global) as *const u8;
            if ptr.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
            let _ = GlobalUnlock(global);
            entries.push(ClipboardEntry { format, bytes });
        }
        Some(ClipboardSnapshot { entries })
    })();
    let _ = CloseClipboard();
    snapshot
}

/// Read `CF_UNICODETEXT` from the current clipboard.
unsafe fn read_unicode_text() -> Option<String> {
    if IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() {
        return None;
    }
    if !open_clipboard() {
        return None;
    }
    let text = (|| {
        let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
        let global = HGLOBAL(handle.0);
        let size = GlobalSize(global);
        if size == 0 {
            return None;
        }
        let ptr = GlobalLock(global) as *const u8;
        if ptr.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(ptr, size);
        let text = text_from_utf16_bytes(bytes);
        let _ = GlobalUnlock(global);
        text
    })();
    let _ = CloseClipboard();
    text
}

/// Put a previously captured snapshot back on the clipboard.
unsafe fn restore_clipboard(snapshot: &ClipboardSnapshot) {
    if !open_clipboard() {
        return;
    }
    let restored = (|| {
        EmptyClipboard().ok()?;
        for entry in &snapshot.entries {
            let size = entry.bytes.len().max(1);
            let global = GlobalAlloc(GMEM_MOVEABLE, size).ok()?;
            let ptr = GlobalLock(global) as *mut u8;
            if ptr.is_null() {
                return None;
            }
            std::ptr::copy_nonoverlapping(entry.bytes.as_ptr(), ptr, entry.bytes.len());
            let _ = GlobalUnlock(global);
            SetClipboardData(entry.format, Some(HANDLE(global.0))).ok()?;
        }
        Some(())
    })();
    let _ = restored;
    let _ = CloseClipboard();
}

/// Open the clipboard, retrying briefly while another process holds it.
unsafe fn open_clipboard() -> bool {
    for _ in 0..5 {
        if OpenClipboard(None).is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}
