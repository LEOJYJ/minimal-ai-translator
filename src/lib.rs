//! Core library for the MinimalAITranslator desktop translator.
//!
//! All feature modules hang off this crate root; the binary is a thin shell.

use std::time::Instant;

pub mod app;
pub mod cache;
pub mod capture;
pub mod glossary;
pub mod popup;
pub mod settings;
pub mod settings_window;
pub mod translate;
pub mod tray;
pub mod win;

/// Human-readable application name.
pub const APP_NAME: &str = "MinimalAITranslator";

/// Release binary size budget, in megabytes.
pub const SIZE_BUDGET_MB: u64 = 15;

/// Attach to the parent console when available.
///
/// Release builds use the Windows GUI subsystem, so a process launched from a
/// terminal starts without console handles. Attaching lets `startup_log_ms`
/// write to the terminal without a log file; failures (no parent console) are
/// ignored.
pub fn init_diagnostics() {
    #[cfg(all(windows, not(debug_assertions)))]
    {
        use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
}

/// Print the elapsed time since `start` as `startup_ms=<n>`.
///
/// Debug builds write to stderr. Release builds write to the attached console
/// (`CONOUT$`) and stay silent when no console is available.
pub fn startup_log_ms(start: Instant) {
    let line = format!("startup_ms={}", start.elapsed().as_millis());
    emit_diagnostic(&line);
}

/// Print one diagnostic line to stderr (debug) or the attached console (release).
pub fn log_diagnostic(line: &str) {
    emit_diagnostic(line);
}

#[cfg(all(windows, not(debug_assertions)))]
fn emit_diagnostic(line: &str) {
    use std::io::Write;

    if let Ok(mut console) = std::fs::OpenOptions::new().write(true).open("CONOUT$") {
        let _ = writeln!(console, "{line}");
    }
}

#[cfg(not(all(windows, not(debug_assertions))))]
fn emit_diagnostic(line: &str) {
    eprintln!("{line}");
}
