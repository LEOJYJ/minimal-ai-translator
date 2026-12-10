use minimal_ai_translator::translate::sse::parse_sse_line;
#[test] fn extracts_content_delta() {
    assert_eq!(parse_sse_line(r#"data: {"choices":[{"delta":{"content":"你"}}]}"#).as_deref(), Some("你"));
}
#[test] fn ignores_done_blank_and_comments() {
    assert!(parse_sse_line("data: [DONE]").is_none());
    assert!(parse_sse_line("").is_none());
    assert!(parse_sse_line(": keep-alive").is_none());
}
#[test] fn ignores_empty_and_malformed_payloads() {
    assert!(parse_sse_line(r#"data: {"choices":[{"delta":{}}]}"#).is_none());
    assert!(parse_sse_line(r#"data: {"choices":[{"delta":{"cont"#).is_none());
}
#[test] fn handles_double_data_prefix() {
    assert_eq!(parse_sse_line(r#"data: data: {"choices":[{"delta":{"content":"x"}}]}"#).as_deref(), Some("x"));
}
