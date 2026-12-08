//! Server-sent event (SSE) line parsing for OpenAI-compatible streams.

/// Extract the `choices[0].delta.content` text from one SSE line.
///
/// Blank lines, comments, the `[DONE]` sentinel, malformed JSON and empty
/// deltas all yield `None`. A repeated `data:` prefix (some proxies add one) is
/// stripped before parsing.
pub fn parse_sse_line(line: &str) -> Option<String> {
    let mut payload = line.trim();

    while let Some(rest) = payload.strip_prefix("data:") {
        payload = rest.strip_prefix(' ').unwrap_or(rest);
    }

    if payload.is_empty() || payload.starts_with(':') || payload == "[DONE]" {
        return None;
    }

    let value: serde_json::Value = serde_json::from_str(payload).ok()?;
    let content = value
        .get("choices")?
        .get(0)?
        .get("delta")?
        .get("content")?
        .as_str()?;

    if content.is_empty() {
        None
    } else {
        Some(content.to_string())
    }
}
