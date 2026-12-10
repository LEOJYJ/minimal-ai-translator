//! Persisted user settings (v1-compatible JSON) and well-known data paths.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::translate::detect::Direction;
use crate::APP_NAME;

/// Settings file name inside the data directory.
const SETTINGS_FILE: &str = "settings.json";
/// DPAPI-protected API key file name.
const SECRET_FILE: &str = "secret.bin";
/// Glossary file name.
const GLOSSARY_FILE: &str = "glossary.csv";
/// Cache file name.
const CACHE_FILE: &str = "cache.db";

/// User settings persisted as `settings.json`.
///
/// Field names match the v1 .NET serializer: PascalCase JSON keys, enum values
/// written as `"EnToZh"` / `"ZhToEn"` (or `null`). Missing fields fall back to
/// [`Settings::default`], and unknown fields are ignored, so files written by
/// v1 keep loading.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Settings {
    /// Chat-completions base URL.
    pub base_url: String,
    /// Model name.
    pub model: String,
    /// Sampling temperature.
    pub temperature: f64,
    /// Global hotkey description.
    pub hotkey: String,
    /// Translate when the mouse button is released.
    pub release_to_translate: bool,
    /// Start the app at login.
    pub launch_at_login: bool,
    /// Forced translation direction; `None` detects per selection.
    pub forced_direction: Option<Direction>,
    /// Shortest selection to translate, in characters.
    pub min_selection_length: usize,
    /// Longest selection to translate, in characters.
    pub max_selection_length: usize,
    /// HTTP proxy URL; empty means no proxy.
    pub proxy: String,
    /// Seconds the popup stays visible after a result finishes; 0 keeps it open
    /// until the user closes it.
    pub popup_seconds: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            base_url: "https://api.openai.com/v1".to_string(),
            model: "gpt-4o-mini".to_string(),
            temperature: 0.2,
            hotkey: "Ctrl+Alt+T".to_string(),
            release_to_translate: false,
            launch_at_login: false,
            forced_direction: None,
            min_selection_length: 2,
            max_selection_length: 500,
            proxy: String::new(),
            popup_seconds: DEFAULT_POPUP_SECONDS,
        }
    }
}

/// Default popup auto-hide delay, matching the previous fixed behaviour.
pub const DEFAULT_POPUP_SECONDS: u32 = 8;
/// Upper bound accepted by [`parse_popup_seconds`].
pub const MAX_POPUP_SECONDS: u32 = 600;

/// Parse the settings-window text for the popup auto-hide delay.
///
/// `0` keeps the popup open until the user closes it.
pub fn parse_popup_seconds(raw: &str) -> Result<u32, String> {
    let value: u32 = raw
        .trim()
        .parse()
        .map_err(|_| "停留时间必须是 0-600 的整数（0 表示不自动关闭）".to_string())?;
    if value > MAX_POPUP_SECONDS {
        return Err("停留时间必须是 0-600 的整数（0 表示不自动关闭）".to_string());
    }
    Ok(value)
}

impl Settings {
    /// Write these settings to `dir/settings.json`, creating `dir` if needed.
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        save(self, dir)
    }
}

/// Load settings from `dir/settings.json`.
///
/// A missing file, unreadable file, invalid JSON or invalid field values all
/// yield [`Settings::default`]; this function never panics.
pub fn load(dir: &Path) -> Settings {
    std::fs::read_to_string(dir.join(SETTINGS_FILE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Write `settings` to `dir/settings.json`, creating `dir` if needed.
pub fn save(settings: &Settings, dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let json = serde_json::to_string_pretty(settings).map_err(std::io::Error::other)?;
    std::fs::write(dir.join(SETTINGS_FILE), json)
}

/// Application data directory, `%APPDATA%\MinimalAITranslator`.
///
/// When `APPDATA` is unset the system temporary directory is used instead.
pub fn data_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(APP_NAME)
}

/// Path of the DPAPI-protected API key file.
pub fn secret_path() -> PathBuf {
    data_dir().join(SECRET_FILE)
}

/// Whether Windows is set to dark mode for applications.
///
/// Slint's built-in widgets follow the system palette; the settings window
/// switches its own background and text colours to match.
pub fn system_uses_dark_theme() -> bool {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    use winreg::RegKey;

    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            KEY_READ,
        )
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|light| light == 0)
        .unwrap_or(false)
}

/// Path of the glossary CSV file.
pub fn glossary_path() -> PathBuf {
    data_dir().join(GLOSSARY_FILE)
}

/// Path of the translation cache database.
pub fn cache_path() -> PathBuf {
    data_dir().join(CACHE_FILE)
}

/// Protect `api_key` with DPAPI (current user) and write it to `path`.
pub fn save_secret(path: &Path, api_key: &str) -> std::io::Result<()> {
    let protected = crate::win::dpapi::protect(api_key.as_bytes())?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, protected)
}

/// Remove the stored API key.
///
/// A missing file counts as success, so clearing an already-absent secret is
/// not an error.
pub fn clear_secret(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Read and unprotect the API key stored at `path`.
///
/// Returns `None` when the file is missing, unreadable, cannot be unprotected
/// or does not decode as UTF-8.
pub fn load_secret(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let plain = crate::win::dpapi::unprotect(&bytes)?;
    String::from_utf8(plain).ok()
}
