//! `cargo ship` helper: build the release binary and enforce the size budget.
//!
//! Cargo aliases cannot run arbitrary shell commands, so the alias runs this
//! binary, which invokes `scripts/build-release.ps1` and forwards its exit code.

use std::path::Path;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/build-release.ps1");

    match Command::new("powershell")
        .args(["-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .status()
    {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(status) => ExitCode::from(status.code().unwrap_or(1) as u8),
        Err(error) => {
            eprintln!("failed to run {}: {error}", script.display());
            ExitCode::FAILURE
        }
    }
}
