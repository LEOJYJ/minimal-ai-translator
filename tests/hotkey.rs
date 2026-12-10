use minimal_ai_translator::capture::hotkey::{is_valid_hotkey, parse_hotkey};
#[test]
fn parses_ctrl_alt_t() {
    assert_eq!(parse_hotkey("Ctrl+Alt+T"), Some((0x0002 | 0x0001, 0x54)));
}
#[test]
fn parses_win_shift_f5() {
    assert_eq!(parse_hotkey("Win+Shift+F5"), Some((0x0008 | 0x0004, 0x74)));
}
#[test]
fn rejects_no_modifier_or_unknown_key() {
    assert!(!is_valid_hotkey("T"));
    assert!(!is_valid_hotkey("Ctrl+Alt+"));
    assert!(!is_valid_hotkey("Ctrl+Alt+F25"));
    assert!(is_valid_hotkey("Ctrl+Alt+T"));
}
