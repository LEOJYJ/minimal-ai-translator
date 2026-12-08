//! Core library for the AiTranslateTools desktop translator.
//!
//! All feature modules hang off this crate root; the binary is a thin shell.

use std::time::Instant;

/// Human-readable application name.
pub const APP_NAME: &str = "AiTranslateTools";

/// Release binary size budget, in megabytes.
pub const SIZE_BUDGET_MB: u64 = 15;

/// Print the elapsed time since `start` as `startup_ms=<n>` on stderr.
pub fn startup_log_ms(start: Instant) {
    eprintln!("startup_ms={}", start.elapsed().as_millis());
}
