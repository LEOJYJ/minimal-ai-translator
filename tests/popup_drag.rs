use minimal_ai_translator::popup::drag_target;

#[test]
fn equal_cursor_keeps_anchor_window_position() {
    assert_eq!(drag_target((100, 200), (300, 400), (100, 200)), (300, 400));
}

#[test]
fn drag_result_is_independent_of_previous_window_moves() {
    // Same anchor and cursor must yield the same target no matter how many
    // times the window has already been moved.
    let first = drag_target((100, 200), (300, 400), (140, 230));
    let second = drag_target((100, 200), (300, 400), (140, 230));
    assert_eq!(first, (340, 430));
    assert_eq!(second, first);
}

#[test]
fn large_negative_delta_clamps_without_overflow() {
    assert_eq!(
        drag_target((i32::MAX, i32::MAX), (0, 0), (i32::MIN, i32::MIN)),
        (i32::MIN, i32::MIN)
    );
}
