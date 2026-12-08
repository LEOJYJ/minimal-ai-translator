//! Thin desktop shell entry point.

slint::include_modules!();

fn main() {
    std::env::set_var("SLINT_BACKEND", "winit-software");
    let start = std::time::Instant::now();
    let ui = MainWindow::new().expect("failed to create main window");
    ait::startup_log_ms(start);
    ui.run().expect("slint event loop failed");
}
