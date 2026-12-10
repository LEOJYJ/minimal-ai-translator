use minimal_ai_translator::capture::mouse_hook::is_drag;
#[test]
fn requires_four_pixel_movement() {
    assert!(!is_drag((10, 10), (13, 11)));
    assert!(is_drag((10, 10), (14, 10)));
}
