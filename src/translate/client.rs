//! Streaming HTTP client for OpenAI-compatible chat completions.
//!
//! The client posts a chat completion request, reads the SSE response line by
//! line and forwards each content delta to a callback. Failures are mapped to
//! the small [`TranslateError`] set so the UI can show fixed, human-readable
//! copy.

use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use super::sse::parse_sse_line;

/// Connection settings for one translation request.
pub struct ClientConfig {
    /// API base URL; `/chat/completions` is appended.
    pub base_url: String,
    /// Bearer API key.
    pub api_key: String,
    /// Model name sent with the request.
    pub model: String,
    /// Sampling temperature.
    pub temperature: f64,
    /// Optional proxy URL, for example `http://127.0.0.1:7890`.
    pub proxy: Option<String>,
}

/// Reasons a translation request can fail.
#[derive(Debug)]
pub enum TranslateError {
    /// The request or the response read exceeded the client timeout.
    Timeout,
    /// Missing or rejected credentials (HTTP 401/403).
    Unauthorized,
    /// Rate limited (HTTP 429).
    RateLimited,
    /// Any other non-success HTTP status, with the first body line.
    Http(u16, String),
    /// Transport or configuration failure, with details.
    Network(String),
}

impl TranslateError {
    /// Fixed, user-facing copy for this error.
    ///
    /// Timeout and transport failures share the fixed `网络超时` copy. Other
    /// non-success HTTP statuses show the first body line when the server sent
    /// one, otherwise `HTTP {code}`.
    pub fn user_message(&self) -> String {
        match self {
            TranslateError::Timeout => "网络超时".to_string(),
            TranslateError::Unauthorized => "Key 或地址无效".to_string(),
            TranslateError::RateLimited => "限流".to_string(),
            TranslateError::Http(_, line) if !line.is_empty() => line.clone(),
            TranslateError::Http(code, _) => format!("HTTP {code}"),
            TranslateError::Network(_) => "网络超时".to_string(),
        }
    }
}

/// Stream a chat completion and forward each content delta to `on_delta`.
///
/// Stops early with `Ok(())` when `cancel` no longer equals `my_id`, so a
/// superseded request does not keep feeding the UI.
pub fn stream_chat(
    cfg: &ClientConfig,
    system: &str,
    user: &str,
    cancel: &AtomicU64,
    my_id: u64,
    on_delta: &mut dyn FnMut(&str),
) -> Result<(), TranslateError> {
    let url = format!(
        "{}/chat/completions",
        cfg.base_url.trim_end_matches('/')
    );

    let body = serde_json::json!({
        "model": cfg.model,
        "temperature": cfg.temperature,
        "stream": true,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user},
        ],
    });

    let mut builder = reqwest::blocking::Client::builder().timeout(Duration::from_secs(60));
    if let Some(proxy) = &cfg.proxy {
        let proxy =
            reqwest::Proxy::all(proxy).map_err(|e| TranslateError::Network(e.to_string()))?;
        builder = builder.proxy(proxy);
    }
    let client = builder
        .build()
        .map_err(|e| TranslateError::Network(e.to_string()))?;

    let response = client
        .post(&url)
        .header("Authorization", format!("Bearer {}", cfg.api_key))
        .json(&body)
        .send()
        .map_err(map_reqwest_error)?;

    let status = response.status();
    if !status.is_success() {
        let code = status.as_u16();
        return Err(match code {
            401 | 403 => TranslateError::Unauthorized,
            429 => TranslateError::RateLimited,
            _ => {
                let text = response.text().unwrap_or_default();
                let first = text.lines().next().unwrap_or_default().to_string();
                TranslateError::Http(code, first)
            }
        });
    }

    let reader = BufReader::new(response);
    for line in reader.lines() {
        let line = line.map_err(map_io_error)?;
        if let Some(delta) = parse_sse_line(&line) {
            if cancel.load(Ordering::SeqCst) != my_id {
                return Ok(());
            }
            on_delta(&delta);
        }
    }

    Ok(())
}

/// Map a `reqwest` error to [`TranslateError`], preserving timeout detection.
fn map_reqwest_error(error: reqwest::Error) -> TranslateError {
    if error.is_timeout() {
        TranslateError::Timeout
    } else {
        TranslateError::Network(error.to_string())
    }
}

/// Map an I/O error raised while reading the response body.
fn map_io_error(error: std::io::Error) -> TranslateError {
    if error.kind() == std::io::ErrorKind::TimedOut {
        TranslateError::Timeout
    } else {
        TranslateError::Network(error.to_string())
    }
}

/// Choose a proxy URL from a WinINET registry value.
///
/// Accepts a bare `host:port` or a `http=..;https=..` list; `https` wins, then
/// `http`, then the first bare entry. Each result is prefixed with `http://`.
pub fn pick_proxy(registry_value: &str) -> Option<String> {
    let mut https = None;
    let mut http = None;
    let mut bare = None;

    for entry in registry_value.split(';') {
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        if let Some((scheme, address)) = entry.split_once('=') {
            let address = address.trim();
            if address.is_empty() {
                continue;
            }
            match scheme.trim().to_ascii_lowercase().as_str() {
                "https" if https.is_none() => https = Some(address.to_string()),
                "http" if http.is_none() => http = Some(address.to_string()),
                _ => {}
            }
        } else if bare.is_none() {
            bare = Some(entry.to_string());
        }
    }

    https
        .or(http)
        .or(bare)
        .map(|address| format!("http://{address}"))
}

/// Read the system proxy from the current user's WinINET settings.
///
/// Returns `None` when the proxy is disabled or a PAC/auto-config URL is set.
pub fn system_proxy() -> Option<String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let settings = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings")
        .ok()?;

    if settings.get_value::<String, _>("AutoConfigURL").is_ok() {
        return None;
    }

    let enabled: u32 = settings.get_value("ProxyEnable").ok()?;
    if enabled != 1 {
        return None;
    }

    let server: String = settings.get_value("ProxyServer").ok()?;
    pick_proxy(&server)
}
