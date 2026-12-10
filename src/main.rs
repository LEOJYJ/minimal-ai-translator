#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Thin desktop shell entry point.

fn main() {
    minimal_ai_translator::init_diagnostics();
    if std::env::args().nth(1).as_deref() == Some("--capture") {
        capture_diagnostic();
        return;
    }
    if let Err(error) = minimal_ai_translator::app::run() {
        minimal_ai_translator::log_diagnostic(&format!("startup failed: {error}"));
    }
}

/// One-shot capture probe for manual acceptance of the UIA and clipboard paths.
///
/// Prints `CAPTURE src=uia|clipboard|none chars=<n> ms=<n>` and exits.
fn capture_diagnostic() {
    use minimal_ai_translator::capture::{clipboard::capture_via_clipboard, uia::UiaReader};

    let start = std::time::Instant::now();
    let uia = UiaReader::new().and_then(|reader| reader.read_selected_text());
    let (source, text) = match uia {
        Some(text) => ("uia", Some(text)),
        None => ("clipboard", capture_via_clipboard()),
    };
    let source = if text.is_some() { source } else { "none" };
    let chars = text.as_ref().map_or(0, |text| text.chars().count());
    let elapsed = start.elapsed().as_millis();
    minimal_ai_translator::log_diagnostic(&format!("CAPTURE src={source} chars={chars} ms={elapsed}"));
}
