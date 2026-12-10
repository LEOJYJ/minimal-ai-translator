use minimal_ai_translator::capture::position::{place, Rect};
const AREA: Rect = Rect { left: 0, top: 0, width: 1920, height: 1040 };
#[test]
fn places_below_right_of_cursor_with_gap() {
    assert_eq!(place((400, 300), (440, 300), AREA), (412, 312));
}
#[test]
fn flips_left_and_up_near_edges() {
    assert_eq!(place((1800, 900), (440, 300), AREA), (1348, 588));
}
#[test]
fn clamps_into_work_area() {
    assert_eq!(place((0, 0), (440, 300), Rect { left: -1920, top: -200, width: 1920, height: 1040 }), (-452, 12));
}
