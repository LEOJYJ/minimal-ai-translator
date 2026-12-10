use minimal_ai_translator::capture::clipboard::{accept_after_copy, fallback_allowed, text_from_utf16_bytes};
use minimal_ai_translator::capture::uia::{is_full_value_selection, normalize_selected};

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
fn text_only_clipboard_allows_fallback() {
    assert!(fallback_allowed(&[], false));
    assert!(fallback_allowed(&[13], false));
    assert!(fallback_allowed(&[13, 16, 7], false));
}

#[test]
fn image_and_handle_formats_block_fallback() {
    for format in [2u32, 3, 9, 14, 8, 17, 15] {
        assert!(
            !fallback_allowed(&[13, format], false),
            "format {format} must block the clipboard fallback"
        );
    }
}

#[test]
fn html_format_blocks_fallback() {
    assert!(!fallback_allowed(&[13], true));
}

#[test]
fn decodes_utf16le_text() {
    let bytes: Vec<u8> = "hi".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    assert_eq!(text_from_utf16_bytes(&bytes).as_deref(), Some("hi"));
    assert_eq!(text_from_utf16_bytes(&[]), None);
}
