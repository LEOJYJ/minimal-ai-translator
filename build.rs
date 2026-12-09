use std::path::PathBuf;

fn main() {
    slint_build::compile("ui/main.slint").unwrap();

    // Window icon, tray icon and Explorer metadata come from one resource.
    let _ = embed_resource::compile("assets/app.rc", embed_resource::NONE);

    // `include_modules!()` can only point at one generated file, so the popup is
    // compiled separately and included from `src/popup.rs` by path.
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let inputs = slint_build::compile_with_output_path(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ui/popup.slint"),
        out.join("popup.rs"),
        slint_build::CompilerConfiguration::new(),
    )
    .unwrap();
    for input in inputs {
        println!("cargo:rerun-if-changed={}", input.display());
    }

    // The settings window is compiled to its own module and included from
    // `src/settings_window.rs`.
    let inputs = slint_build::compile_with_output_path(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ui/settings.slint"),
        out.join("settings.rs"),
        slint_build::CompilerConfiguration::new(),
    )
    .unwrap();
    for input in inputs {
        println!("cargo:rerun-if-changed={}", input.display());
    }
}
