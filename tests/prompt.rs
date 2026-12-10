use minimal_ai_translator::translate::detect::Direction;
use minimal_ai_translator::translate::prompt::{build_system_prompt, truncate, MAX_INPUT_CHARS, PROMPT_VERSION};
#[test] fn version_is_one() { assert_eq!(PROMPT_VERSION, 1); }
#[test] fn prompt_forbids_explanation_and_keeps_markdown() {
    let p = build_system_prompt(Direction::EnToZh, &[]);
    assert!(p.contains("不要解释")); assert!(p.contains("代码块")); assert!(p.contains("Markdown"));
}
#[test] fn prompt_includes_terms_in_order() {
    let p = build_system_prompt(Direction::EnToZh, &[("token".into(), "令牌".into()), ("prompt".into(), "提示词".into())]);
    let i = p.find("token => 令牌").unwrap(); let j = p.find("prompt => 提示词").unwrap();
    assert!(i < j);
}
#[test] fn prompt_has_no_glossary_section_when_empty() {
    assert!(!build_system_prompt(Direction::ZhToEn, &[]).contains("=>"));
}
#[test] fn truncate_keeps_short_text() { assert_eq!(truncate("abc"), ("abc".to_string(), false)); }
#[test] fn truncate_counts_chars_not_bytes() {
    let long = "中".repeat(MAX_INPUT_CHARS + 1);
    let (t, cut) = truncate(&long);
    assert!(cut); assert_eq!(t.chars().count(), MAX_INPUT_CHARS);
}
