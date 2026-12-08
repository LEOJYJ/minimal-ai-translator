use ait::capture::clipboard::{accept_after_copy, text_from_utf16_bytes};
use ait::capture::uia::{is_full_value_selection, normalize_selected};

#[test]
fn normalize_trims_and_rejects_blank() {
    assert_eq!(normalize_selected("  hi \r\n"), Some("hi".into()));
    assert_eq!(normalize_selected("   \n"), None);
}

#[test]
fn full_value_selection_detected_only_when_equal() {
    assert!(is_full_value_selection("abc", Some("abc")));
    assert!(!is_full_value_selection("ab", Some("abc")));
    assert!(!is_full_value_selection("abc", None));
}

#[test]
fn unchanged_sequence_rejects_stale_clipboard() {
    assert!(!accept_after_copy(7, 7));
    assert!(accept_after_copy(7, 8));
}

#[test]
fn decodes_utf16le_text() {
    let bytes: Vec<u8> = "hi".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    assert_eq!(text_from_utf16_bytes(&bytes).as_deref(), Some("hi"));
    assert_eq!(text_from_utf16_bytes(&[]), None);
}
