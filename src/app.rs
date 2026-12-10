//! Application assembly: single instance, tray, hotkeys, mouse hook and the
//! bridge between Win32 worker threads and the Slint UI thread.
//!
//! All Slint windows and timers live on the UI thread. Worker threads never
//! touch them: they post [`Event`] values through [`slint::invoke_from_event_loop`],
//! which marshals the callback onto the UI thread.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::core::w;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject, INFINITE,
};

use crate::cache::TranslationCache;
use crate::capture::{
    clipboard::capture_via_clipboard, filter, mouse_hook::MouseHook, uia::UiaReader,
};
use crate::glossary::GlossaryStore;
use crate::popup::Popup;
use crate::settings::{self, Settings};
use crate::settings_window::SettingsWindow;
use crate::translate::client::{system_proxy, ClientConfig};
use crate::translate::pipeline::{direction_label, Pipeline, Update};
use crate::tray::{Menu, Tray};

/// Which gesture requested the translation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Trigger {
    /// Global hotkey or tray menu: no length cap, no cooldown.
    Hotkey,
    /// Drag release: cooldown, dedupe and length window apply.
    Release,
}

/// One message from a worker thread to the UI thread.
enum Event {
    /// Explicit translate request: hotkey or tray menu.
    Translate,
    /// A drag release was detected outside our own windows.
    Release,
    /// Show the settings window.
    OpenSettings,
    /// Selection capture finished on a worker thread.
    Captured {
        trigger: Trigger,
        text: Option<String>,
    },
    /// One pipeline update for request `id`.
    Translation { id: u64, update: Update },
    /// Result line of a connection test.
    TestResult(String),
    /// Quit the event loop and the process.
    Quit,
}

impl Event {
    /// Marshal this event onto the Slint UI thread.
    ///
    /// Safe to call from any thread. Events posted after the UI state is gone
    /// are dropped silently.
    fn post(self) {
        let _ = slint::invoke_from_event_loop(move || {
            EVENT_SINK.with(|slot| {
                if let Some(sink) = slot.borrow().as_ref() {
                    sink(self);
                }
            });
        });
    }
}

thread_local! {
    static EVENT_SINK: RefCell<Option<Box<dyn Fn(Event)>>> = const { RefCell::new(None) };
}

/// Owns the UI-thread state for the whole event loop lifetime.
struct AppState {
    settings: RefCell<Settings>,
    api_key: RefCell<String>,
    popup: Popup,
    cache: Option<TranslationCache>,
    cancel: Arc<AtomicU64>,
    tray: RefCell<Option<Tray>>,
    mouse_hook: RefCell<Option<MouseHook>>,
    settings_window: RefCell<Option<SettingsWindow>>,
    last_text: RefCell<Option<String>>,
    last_at: Cell<Option<Instant>>,
    last_request: RefCell<Option<String>>,
    _instance: InstanceGuard,
}

/// Entry point called by the binary.
///
/// Creates the single-instance guard, assembles the application and runs the
/// Slint event loop until the tray Exit entry quits it.
pub fn run() -> Result<(), String> {
    std::env::set_var("SLINT_BACKEND", "winit-software");

    let Some(instance) = InstanceGuard::acquire() else {
        // Another instance is running and was asked to show its settings.
        return Ok(());
    };

    let state = build_state(instance)?;
    install_sink(Rc::downgrade(&state));
    state.start_services();

    slint::run_event_loop_until_quit().map_err(|error| error.to_string())
}

/// Build the UI-thread state from persisted settings.
fn build_state(instance: InstanceGuard) -> Result<Rc<AppState>, String> {
    let dir = settings::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let settings = settings::load(&dir);
    let api_key = settings::load_secret(&settings::secret_path()).unwrap_or_default();
    let (cache, cache_degraded) = TranslationCache::open_with_fallback(&settings::cache_path());
    if cache_degraded {
        crate::log_diagnostic("cache: degraded mode, cache.db could not be opened");
    }
    let popup = Popup::new().ok_or_else(|| "无法创建翻译浮窗".to_string())?;
    popup.set_auto_hide_seconds(settings.popup_seconds);

    let state = Rc::new(AppState {
        settings: RefCell::new(settings),
        api_key: RefCell::new(api_key),
        popup,
        cache: Some(cache),
        cancel: Arc::new(AtomicU64::new(0)),
        tray: RefCell::new(None),
        mouse_hook: RefCell::new(None),
        settings_window: RefCell::new(None),
        last_text: RefCell::new(None),
        last_at: Cell::new(None),
        last_request: RefCell::new(None),
        _instance: instance,
    });

    let weak = Rc::downgrade(&state);
    state.popup.set_retry_handler(move || {
        if let Some(state) = weak.upgrade() {
            let text = state.last_request.borrow().clone();
            if let Some(text) = text {
                state.start_translation(&text);
            }
        }
    });

    Ok(state)
}

/// Install the UI-thread event sink.
fn install_sink(state: Weak<AppState>) {
    EVENT_SINK.with(|slot| {
        *slot.borrow_mut() = Some(Box::new(move |event| {
            if let Some(state) = state.upgrade() {
                state.handle(event);
            }
        }));
    });
}

impl AppState {
    /// Handle one event on the UI thread.
    fn handle(self: &Rc<Self>, event: Event) {
        match event {
            Event::Translate => self.on_trigger(Trigger::Hotkey),
            Event::Release => self.on_trigger(Trigger::Release),
            Event::OpenSettings => self.open_settings(),
            Event::Captured { trigger, text } => self.on_captured(trigger, text),
            Event::Translation { id, update } => self.apply_update(id, update),
            Event::TestResult(message) => {
                if let Some(window) = self.settings_window.borrow().as_ref() {
                    window.set_testing(false);
                    window.set_status(&message);
                }
            }
            Event::Quit => {
                let _ = slint::quit_event_loop();
            }
        }
    }

    /// Start the tray icon, hotkey and optional mouse hook.
    fn start_services(self: &Rc<Self>) {
        match Tray::start(|menu| match menu {
            Menu::Translate => Event::Translate.post(),
            Menu::Settings => Event::OpenSettings.post(),
            Menu::Exit => Event::Quit.post(),
        }) {
            Some(tray) => {
                let spec = self.settings.borrow().hotkey.clone();
                if !spec.is_empty() && !tray.set_hotkey(&spec) {
                    tray.balloon("热键注册失败");
                    self.settings.borrow_mut().hotkey.clear();
                }
                *self.tray.borrow_mut() = Some(tray);
            }
            None => crate::log_diagnostic("tray: unavailable, continuing without tray and hotkey"),
        }

        self.sync_release_hook();
        sync_run_entry(self.settings.borrow().launch_at_login);

        if self.api_key.borrow().is_empty() {
            self.open_settings();
        }
    }

    /// Install or remove the low-level mouse hook per settings.
    fn sync_release_hook(self: &Rc<Self>) {
        let enabled = self.settings.borrow().release_to_translate;
        let mut hook = self.mouse_hook.borrow_mut();
        if enabled && hook.is_none() {
            *hook = MouseHook::start(|| Event::Release.post());
        } else if !enabled {
            *hook = None;
        }
    }

    /// Capture the selection in the background, then post the text back.
    fn on_trigger(self: &Rc<Self>, trigger: Trigger) {
        if trigger == Trigger::Release && !self.settings.borrow().release_to_translate {
            return;
        }

        if trigger == Trigger::Hotkey && self.api_key.borrow().trim().is_empty() {
            if let Some(tray) = self.tray.borrow().as_ref() {
                tray.balloon("先配置 API Key");
            }
            self.open_settings();
            return;
        }

        std::thread::spawn(move || {
            let text = capture_selection();
            Event::Captured { trigger, text }.post();
        });
    }

    /// Apply the trigger filter, show the popup and start the pipeline.
    fn on_captured(self: &Rc<Self>, trigger: Trigger, text: Option<String>) {
        let now = Instant::now();
        let settings = self.settings.borrow();
        let accepted = match trigger {
            Trigger::Hotkey => {
                filter::should_translate_hotkey(text.as_deref(), settings.min_selection_length)
            }
            Trigger::Release => filter::should_translate_release(
                text.as_deref(),
                self.last_text.borrow().as_deref(),
                self.last_at
                    .get()
                    .map_or(filter::COOLDOWN, |last| now.saturating_duration_since(last)),
                settings.min_selection_length,
                settings.max_selection_length,
            ),
        };
        drop(settings);

        let Some(text) = text.filter(|_| accepted) else {
            return;
        };
        *self.last_text.borrow_mut() = Some(text.clone());
        self.last_at.set(Some(now));
        self.popup.show(&text);
        self.start_translation(&text);
    }

    /// Run one translation request on a worker thread.
    fn start_translation(self: &Rc<Self>, text: &str) {
        let id = self.cancel.fetch_add(1, Ordering::SeqCst) + 1;
        let cfg = client_config(&self.settings.borrow(), &self.api_key.borrow());
        let forced = self.settings.borrow().forced_direction;
        *self.last_request.borrow_mut() = Some(text.to_string());

        let cancel = Arc::clone(&self.cancel);
        let text = text.to_string();
        std::thread::spawn(move || {
            let mut sink = |update: Update| Event::Translation { id, update }.post();
            let (cache, degraded) = TranslationCache::open_with_fallback(&settings::cache_path());
            if degraded {
                crate::log_diagnostic(
                    "cache: degraded mode, translation continues without persistence",
                );
            }
            let glossary = GlossaryStore::load(&settings::glossary_path());
            Pipeline::new(cache, glossary, cfg).translate(&text, forced, &cancel, id, &mut sink);
        });
    }

    /// Apply one pipeline update, ignoring superseded requests.
    fn apply_update(self: &Rc<Self>, id: u64, update: Update) {
        if self.cancel.load(Ordering::SeqCst) != id {
            return;
        }
        match update {
            Update::Meta {
                direction,
                truncated,
            } => {
                self.popup.set_status(direction_label(direction));
                if truncated {
                    self.popup.set_truncated();
                }
            }
            Update::Delta(text) => self.popup.append(&text),
            Update::Cached(text) => {
                self.popup.set_cached();
                self.popup.append(&text);
            }
            Update::Error(message) => self.popup.set_error(&message),
            Update::Final => self.popup.finish(),
        }
    }

    /// Create the settings window on first use and show it with current values.
    fn open_settings(self: &Rc<Self>) {
        if self.settings_window.borrow().is_none() {
            let Some(window) = SettingsWindow::new() else {
                return;
            };

            let weak = Rc::downgrade(self);
            window.set_on_saved(move |settings, key| {
                if let Some(state) = weak.upgrade() {
                    state.save_settings(settings, key);
                }
            });

            let weak = Rc::downgrade(self);
            window.set_on_test(move |cfg| {
                if let Some(state) = weak.upgrade() {
                    state.test_connection(cfg);
                }
            });

            let weak = Rc::downgrade(self);
            window.set_on_clear_cache(move || {
                let Some(state) = weak.upgrade() else {
                    return "清空失败：程序状态不可用".to_string();
                };
                match state.cache.as_ref() {
                    Some(cache) => match cache.clear() {
                        Ok(()) => "缓存已清空".to_string(),
                        Err(error) => format!("清空失败：{error}"),
                    },
                    None => "清空失败：缓存未打开".to_string(),
                }
            });

            *self.settings_window.borrow_mut() = Some(window);
        }

        if let Some(window) = self.settings_window.borrow().as_ref() {
            window.show_with(&self.settings.borrow(), &self.api_key.borrow());
        }
    }

    /// Persist settings, rebuild derived state and re-register side effects.
    fn save_settings(self: &Rc<Self>, settings: Settings, api_key: String) {
        let dir = settings::data_dir();
        if let Err(error) = settings.save(&dir) {
            self.settings_status(&format!("保存失败：{error}"));
            return;
        }
        if !api_key.is_empty() {
            if let Err(error) = settings::save_secret(&settings::secret_path(), &api_key) {
                self.settings_status(&format!("Key 保存失败：{error}"));
                return;
            }
        } else if let Err(error) = settings::clear_secret(&settings::secret_path()) {
            // An emptied field must clear the stored key, otherwise the next
            // launch silently reloads the old one.
            self.settings_status(&format!("Key 清除失败：{error}"));
            return;
        }

        *self.settings.borrow_mut() = settings;
        *self.api_key.borrow_mut() = api_key;
        self.popup
            .set_auto_hide_seconds(self.settings.borrow().popup_seconds);

        let spec = self.settings.borrow().hotkey.clone();
        let mut failed = false;
        if let Some(tray) = self.tray.borrow().as_ref() {
            if !spec.is_empty() && !tray.set_hotkey(&spec) {
                tray.balloon("热键注册失败，已清空");
                failed = true;
            }
        }
        if failed {
            self.settings.borrow_mut().hotkey.clear();
            let _ = self.settings.borrow().save(&dir);
        }

        sync_run_entry(self.settings.borrow().launch_at_login);
        self.sync_release_hook();

        if let Some(window) = self.settings_window.borrow().as_ref() {
            window.hide();
        }
    }

    /// Show a status line in the settings window when it exists.
    fn settings_status(self: &Rc<Self>, message: &str) {
        if let Some(window) = self.settings_window.borrow().as_ref() {
            window.set_status(message);
        }
    }

    /// Probe the configured endpoint on a worker thread.
    fn test_connection(self: &Rc<Self>, cfg: ClientConfig) {
        std::thread::spawn(move || {
            let message = probe_connection(&cfg);
            Event::TestResult(message).post();
        });
    }
}

/// Capture the focused selection with UIA, falling back to the clipboard.
fn capture_selection() -> Option<String> {
    let via_uia = UiaReader::new().and_then(|reader| reader.read_selected_text());
    via_uia.or_else(capture_via_clipboard)
}

/// Build a [`ClientConfig`] from persisted settings.
///
/// An empty proxy field means "use the system proxy", resolved from the current
/// user's WinINET settings.
pub(crate) fn client_config(settings: &Settings, api_key: &str) -> ClientConfig {
    let proxy = if settings.proxy.trim().is_empty() {
        system_proxy()
    } else {
        Some(settings.proxy.trim().to_string())
    };

    ClientConfig {
        base_url: settings.base_url.clone(),
        api_key: api_key.to_string(),
        model: settings.model.clone(),
        temperature: settings.temperature,
        proxy,
    }
}

/// Send one short non-streaming completion and report the outcome.
fn probe_connection(cfg: &ClientConfig) -> String {
    let url = format!("{}/chat/completions", cfg.base_url.trim_end_matches('/'));
    let mut builder = reqwest::blocking::Client::builder().timeout(Duration::from_secs(20));
    if let Some(proxy) = &cfg.proxy {
        if let Ok(proxy) = reqwest::Proxy::all(proxy) {
            builder = builder.proxy(proxy);
        }
    }
    let client = match builder.build() {
        Ok(client) => client,
        Err(error) => return format!("连接失败：{error}"),
    };

    let body = serde_json::json!({
        "model": cfg.model,
        "max_tokens": 8,
        "stream": false,
        "messages": [{"role": "user", "content": "ping"}],
    });

    match client
        .post(&url)
        .bearer_auth(&cfg.api_key)
        .json(&body)
        .send()
    {
        Ok(response) if response.status().is_success() => "连接成功".to_string(),
        Ok(response) => match response.status().as_u16() {
            401 | 403 => "连接失败：Key 或地址无效".to_string(),
            429 => "连接失败：限流".to_string(),
            code => format!("连接失败：HTTP {code}"),
        },
        Err(error) if error.is_timeout() => "连接失败：超时".to_string(),
        Err(error) => {
            let text = error.to_string();
            let line = text.lines().next().unwrap_or("网络错误");
            format!("连接失败：{line}")
        }
    }
}

/// Keep the HKCU Run entry in sync with the login setting.
fn sync_run_entry(enabled: bool) {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    use winreg::RegKey;

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_VALUE: &str = "MinimalAITranslator";

    let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)
    else {
        return;
    };

    if enabled {
        if let Ok(exe) = std::env::current_exe() {
            let command = format!("\"{}\"", exe.to_string_lossy());
            let _ = key.set_value(RUN_VALUE, &command);
        }
    } else {
        let _ = key.delete_value(RUN_VALUE);
    }
}

/// Named mutex plus named event used to keep one instance and to wake it.
struct InstanceGuard {
    _mutex: HANDLE,
    _event: HANDLE,
    _listener: JoinHandle<()>,
}

impl InstanceGuard {
    /// Acquire the single-instance mutex.
    ///
    /// The second instance signals the named event and returns `None`, which
    /// makes [`run`] exit immediately.
    fn acquire() -> Option<Self> {
        unsafe {
            let mutex = CreateMutexW(None, false, w!("MinimalAITranslator.SingleInstance")).ok()?;
            let already_running = GetLastError() == ERROR_ALREADY_EXISTS;
            let event =
                CreateEventW(None, false, false, w!("MinimalAITranslator.ShowSettings")).ok()?;

            if already_running {
                let _ = SetEvent(event);
                return None;
            }

            let listener_raw = event.0 as isize;
            let listener = std::thread::spawn(move || {
                let handle = HANDLE(listener_raw as *mut core::ffi::c_void);
                loop {
                    let result = WaitForSingleObject(handle, INFINITE);
                    if result != WAIT_OBJECT_0 {
                        break;
                    }
                    Event::OpenSettings.post();
                }
            });

            Some(Self {
                _mutex: mutex,
                _event: event,
                _listener: listener,
            })
        }
    }
}
