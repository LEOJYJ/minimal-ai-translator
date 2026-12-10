use minimal_ai_translator::settings::{clear_secret, load_secret, save_secret};

#[test]
fn clearing_removes_the_stored_secret() {
    let dir = std::env::temp_dir().join(format!("mat-secret-clear-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("secret.bin");

    save_secret(&path, "sk-test").unwrap();
    assert_eq!(load_secret(&path).as_deref(), Some("sk-test"));

    clear_secret(&path).unwrap();
    assert!(load_secret(&path).is_none());
    assert!(!path.exists());

    // Clearing a secret that is already gone is not an error.
    clear_secret(&path).unwrap();

    let _ = std::fs::remove_dir_all(&dir);
}
