//! UIA text-pattern reader for the focused element's selection.

use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationValuePattern, UIA_ComboBoxControlTypeId, UIA_EditControlTypeId,
    UIA_TextPattern2Id, UIA_TextPatternId, UIA_ValuePatternId, UIA_PATTERN_ID,
};

/// Trim a captured selection, rejecting blank results.
pub fn normalize_selected(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Report whether the selection equals the control's full value.
///
/// A focused edit control that has no real selection can report its whole value
/// as the selection. Callers use this to reject such stale values.
pub fn is_full_value_selection(selected: &str, value: Option<&str>) -> bool {
    let Some(value) = value else {
        return false;
    };
    let selected = selected.trim();
    !selected.is_empty() && selected == value.trim()
}

/// UIA automation client bound to the calling thread.
pub struct UiaReader {
    automation: IUIAutomation,
}

impl UiaReader {
    /// Initialize COM on the calling thread and create the automation client.
    ///
    /// `RPC_E_CHANGED_MODE` is ignored: the thread is already initialized with
    /// another apartment model, which still supports UIA calls.
    pub fn new() -> Option<Self> {
        unsafe {
            match CoInitializeEx(None, COINIT_MULTITHREADED).ok() {
                Ok(()) => {}
                Err(error) if error.code() == RPC_E_CHANGED_MODE => {}
                Err(_) => return None,
            }
            let automation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            Some(Self { automation })
        }
    }

    /// Read the focused element's selected text.
    ///
    /// Returns `None` when the element exposes no text pattern, the selection is
    /// blank, or an edit/combo box reports its full value as the selection.
    pub fn read_selected_text(&self) -> Option<String> {
        unsafe {
            let element = self.automation.GetFocusedElement().ok()?;
            let control_type = element.CurrentControlType().map(|id| id.0).unwrap_or(0);

            for pattern_id in [UIA_TextPatternId, UIA_TextPattern2Id] {
                let Some(text) = selection_text(&element, pattern_id) else {
                    continue;
                };
                if is_text_input(control_type)
                    && is_full_value_selection(&text, value_text(&element).as_deref())
                {
                    return None;
                }
                return Some(text);
            }
            None
        }
    }
}

/// Report whether a UIA control type is a text input that can hold stale values.
fn is_text_input(control_type: i32) -> bool {
    control_type == UIA_EditControlTypeId.0 || control_type == UIA_ComboBoxControlTypeId.0
}

/// Join the element's selected ranges for one text pattern.
unsafe fn selection_text(
    element: &IUIAutomationElement,
    pattern_id: UIA_PATTERN_ID,
) -> Option<String> {
    let pattern = element
        .GetCurrentPatternAs::<IUIAutomationTextPattern>(pattern_id)
        .ok()?;
    let selection = pattern.GetSelection().ok()?;
    let count = selection.Length().unwrap_or(0);

    let mut text = String::new();
    for index in 0..count {
        let Ok(range) = selection.GetElement(index) else {
            continue;
        };
        if let Ok(chunk) = range.GetText(-1) {
            text.push_str(&chunk.to_string());
        }
    }
    normalize_selected(&text)
}

/// Read the element's value pattern text, when supported.
unsafe fn value_text(element: &IUIAutomationElement) -> Option<String> {
    let pattern = element
        .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
        .ok()?;
    pattern.CurrentValue().ok().map(|value| value.to_string())
}
