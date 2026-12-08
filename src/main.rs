#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Thin desktop shell entry point.

slint::include_modules!();

fn main() {
    ait::init_diagnostics();
    if std::env::args().nth(1).as_deref() == Some("--capture") {
        capture_diagnostic();
        return;
    }
    std::env::set_var("SLINT_BACKEND", "winit-software");
    let start = std::time::Instant::now();
    let ui = MainWindow::new().expect("failed to create main window");
    ait::startup_log_ms(start);
    ui.run().expect("slint event loop failed");
}

/// One-shot capture probe for manual acceptance of the UIA and clipboard paths.
///
/// Prints `CAPTURE src=uia|clipboard|none chars=<n> ms=<n>` and exits.
fn capture_diagnostic() {
    use ait::capture::{clipboard::capture_via_clipboard, uia::UiaReader};

    let start = std::time::Instant::now();
    let uia = UiaReader::new().and_then(|reader| reader.read_selected_text());
    let (source, text) = match uia {
        Some(text) => ("uia", Some(text)),
        None => ("clipboard", capture_via_clipboard()),
    };
    let source = if text.is_some() { source } else { "none" };
    let chars = text.as_ref().map_or(0, |text| text.chars().count());
    let elapsed = start.elapsed().as_millis();
    ait::log_diagnostic(&format!("CAPTURE src={source} chars={chars} ms={elapsed}"));
}
