use minimal_ai_translator::capture::filter::{should_translate_hotkey, should_translate_release};
use std::time::Duration;
const OK: Duration = Duration::from_millis(1000);
#[test]
fn release_rejects_short_blank_and_symbol_only() {
    assert!(!should_translate_release(Some("a"), None, OK, 2, 500));
    assert!(!should_translate_release(Some("   "), None, OK, 2, 500));
    assert!(!should_translate_release(Some("!!! ???"), None, OK, 2, 500));
    assert!(!should_translate_release(None, None, OK, 2, 500));
}
#[test]
fn release_rejects_cooldown_and_duplicates() {
    assert!(!should_translate_release(Some("hello"), None, Duration::from_millis(399), 2, 500));
    assert!(should_translate_release(Some("hello"), Some("other"), Duration::from_millis(400), 2, 500));
    assert!(!should_translate_release(Some("hello"), Some("hello"), OK, 2, 500));
}
#[test]
fn release_caps_length_but_hotkey_does_not() {
    let long = "a".repeat(5000);
    assert!(!should_translate_release(Some(&long), None, OK, 2, 500));
    assert!(should_translate_hotkey(Some(&long), 2));
}
#[test]
fn hotkey_ignores_dedup_and_cooldown() {
    assert!(should_translate_hotkey(Some("hello"), 2));
    assert!(!should_translate_hotkey(Some("a"), 2));
    assert!(!should_translate_hotkey(Some("  "), 2));
}
