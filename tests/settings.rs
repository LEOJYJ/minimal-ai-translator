use minimal_ai_translator::settings::{load, save, load_secret, save_secret, parse_popup_seconds, Settings};
use minimal_ai_translator::translate::detect::Direction;
fn dir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("mat-set-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir_all(&d).unwrap(); d
}
#[test] fn defaults_match_spec() {
    let s = Settings::default();
    assert_eq!(s.base_url, "https://api.openai.com/v1");
    assert_eq!(s.model, "gpt-4o-mini");
    assert_eq!(s.temperature, 0.2);
    assert_eq!(s.hotkey, "Ctrl+Alt+T");
    assert!(!s.release_to_translate);
    assert_eq!(s.forced_direction, None);
    assert_eq!((s.min_selection_length, s.max_selection_length), (2, 500));
    assert_eq!(s.proxy, "");
    assert_eq!(s.popup_seconds, 8);
}
#[test] fn popup_seconds_defaults_for_older_files_and_roundtrips() {
    let d = dir();
    std::fs::write(d.join("settings.json"), r#"{"Model":"m"}"#).unwrap();
    assert_eq!(load(&d).popup_seconds, 8);
    let s = Settings { popup_seconds: 30, ..Settings::default() };
    save(&s, &d).unwrap();
    assert!(std::fs::read_to_string(d.join("settings.json")).unwrap().contains("\"PopupSeconds\""));
    assert_eq!(load(&d).popup_seconds, 30);
}
#[test] fn popup_seconds_parsing() {
    assert_eq!(parse_popup_seconds("0").unwrap(), 0);
    assert_eq!(parse_popup_seconds(" 15 ").unwrap(), 15);
    assert_eq!(parse_popup_seconds("600").unwrap(), 600);
    assert!(parse_popup_seconds("601").is_err());
    assert!(parse_popup_seconds("-1").is_err());
    assert!(parse_popup_seconds("abc").is_err());
    assert!(parse_popup_seconds("").is_err());
}
#[test] fn save_writes_pascal_case_and_roundtrips() {
    let d = dir();
    let s = Settings { model: "m2".into(), release_to_translate: true, forced_direction: Some(Direction::ZhToEn), ..Settings::default() };
    save(&s, &d).unwrap();
    let json = std::fs::read_to_string(d.join("settings.json")).unwrap();
    assert!(json.contains("\"Model\"") && json.contains("\"ForcedDirection\""));
    let back = load(&d);
    assert_eq!(back.model, "m2"); assert!(back.release_to_translate);
    assert_eq!(back.forced_direction, Some(Direction::ZhToEn));
}
#[test] fn reads_v1_file_without_proxy_field() {
    let d = dir();
    std::fs::write(d.join("settings.json"), r#"{"BaseUrl":"https://x/v1","Model":"m","Temperature":0.2,"Hotkey":"Ctrl+Alt+T","ReleaseToTranslate":false,"LaunchAtLogin":false,"ForcedDirection":null,"MinSelectionLength":2,"MaxSelectionLength":500}"#).unwrap();
    let s = load(&d); assert_eq!(s.base_url, "https://x/v1"); assert_eq!(s.proxy, "");
}
#[test] fn missing_or_corrupt_file_yields_defaults() {
    assert_eq!(load(&dir()).model, "gpt-4o-mini");
    let d = dir(); std::fs::write(d.join("settings.json"), "{ nope").unwrap();
    assert_eq!(load(&d).model, "gpt-4o-mini");
}
#[test] fn secret_roundtrips_and_is_not_plaintext() {
    let d = dir(); let p = d.join("secret.bin");
    save_secret(&p, "sk-test-1234").unwrap();
    assert_eq!(load_secret(&p).as_deref(), Some("sk-test-1234"));
    assert!(!std::fs::read(&p).unwrap().windows(7).any(|w| w == b"sk-test"));
    assert_eq!(load_secret(&d.join("absent.bin")), None);
}
