#[test]
fn crate_identity_is_stable() {
    assert_eq!(minimal_ai_translator::APP_NAME, "MinimalAITranslator");
    assert_eq!(minimal_ai_translator::SIZE_BUDGET_MB, 15);
}
