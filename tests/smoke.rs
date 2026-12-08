#[test]
fn crate_identity_is_stable() {
    assert_eq!(ait::APP_NAME, "AiTranslateTools");
    assert_eq!(ait::SIZE_BUDGET_MB, 15);
}
