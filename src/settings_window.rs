//! Settings window: fields, validation and cache/glossary actions.
//!
//! The window owns no application state. Saving, connection testing and cache
//! clearing are delegated to callbacks installed by [`crate::app`], which runs
//! on the Slint UI thread. The window itself only reads its own fields.

use std::cell::RefCell;
use std::rc::Rc;

use slint::ComponentHandle;

use crate::capture::hotkey::is_valid_hotkey;
use crate::settings::{glossary_path, parse_popup_seconds, Settings};
use crate::translate::client::ClientConfig;
use crate::translate::detect::Direction;

mod ui {
    include!(concat!(env!("OUT_DIR"), "/settings.rs"));
}

use ui::SettingsWindow as SettingsWindowUi;

/// Put the application icon on the window's title bar and taskbar button.
fn apply_window_icon(ui: &SettingsWindowUi) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, ICON_BIG, ICON_SMALL, WM_SETICON};

    let Some(raw) = crate::popup::hwnd_of(ui.window()) else {
        return;
    };
    let icon = crate::tray::app_icon();
    if icon.is_invalid() {
        return;
    }
    let hwnd = HWND(raw as *mut core::ffi::c_void);
    unsafe {
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_BIG as usize)),
            Some(LPARAM(icon.0 as isize)),
        );
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_SMALL as usize)),
            Some(LPARAM(icon.0 as isize)),
        );
    }
}

/// Callbacks and last-loaded values shared by the UI handlers.
struct Shared {
    ui: SettingsWindowUi,
    base: RefCell<Settings>,
    on_saved: RefCell<Option<Box<dyn Fn(Settings, String)>>>,
    on_test: RefCell<Option<Box<dyn Fn(ClientConfig)>>>,
    on_clear_cache: RefCell<Option<Box<dyn Fn() -> String>>>,
}

/// Settings window handle. Every method must be called on the UI thread.
pub struct SettingsWindow {
    shared: Rc<Shared>,
}

impl SettingsWindow {
    /// Build the window hidden. Returns `None` when Slint cannot create it.
    pub fn new() -> Option<Self> {
        let ui = SettingsWindowUi::new().ok()?;
        ui.set_dark(crate::settings::system_uses_dark_theme());
        let shared = Rc::new(Shared {
            ui,
            base: RefCell::new(Settings::default()),
            on_saved: RefCell::new(None),
            on_test: RefCell::new(None),
            on_clear_cache: RefCell::new(None),
        });
        wire(&shared);
        Some(Self { shared })
    }

    /// Install the save handler.
    pub fn set_on_saved(&self, handler: impl Fn(Settings, String) + 'static) {
        *self.shared.on_saved.borrow_mut() = Some(Box::new(handler));
    }

    /// Install the connection-test handler.
    pub fn set_on_test(&self, handler: impl Fn(ClientConfig) + 'static) {
        *self.shared.on_test.borrow_mut() = Some(Box::new(handler));
    }

    /// Install the cache-clear handler; the returned string is the status line.
    pub fn set_on_clear_cache(&self, handler: impl Fn() -> String + 'static) {
        *self.shared.on_clear_cache.borrow_mut() = Some(Box::new(handler));
    }

    /// Fill the fields from `settings` and `api_key`, then show the window.
    pub fn show_with(&self, settings: &Settings, api_key: &str) {
        let ui = &self.shared.ui;
        *self.shared.base.borrow_mut() = settings.clone();
        ui.set_base_url(settings.base_url.as_str().into());
        ui.set_api_key(api_key.into());
        ui.set_model(settings.model.as_str().into());
        ui.set_temperature(settings.temperature.to_string().into());
        ui.set_hotkey(settings.hotkey.as_str().into());
        ui.set_direction_index(match settings.forced_direction {
            Some(Direction::EnToZh) => 1,
            Some(Direction::ZhToEn) => 2,
            None => 0,
        });
        ui.set_release_to_translate(settings.release_to_translate);
        ui.set_launch_at_login(settings.launch_at_login);
        ui.set_proxy(settings.proxy.as_str().into());
        ui.set_popup_seconds(settings.popup_seconds.to_string().as_str().into());
        ui.set_status_text("".into());
        ui.set_testing(false);
        let _ = ui.show();
        apply_window_icon(ui);
    }

    /// Hide the window without destroying it.
    pub fn hide(&self) {
        let _ = self.shared.ui.hide();
    }

    /// Replace the status line.
    pub fn set_status(&self, message: &str) {
        self.shared.ui.set_status_text(message.into());
    }

    /// Toggle the test-button busy state.
    pub fn set_testing(&self, testing: bool) {
        self.shared.ui.set_testing(testing);
    }

    /// Whether the window is currently visible.
    pub fn is_visible(&self) -> bool {
        self.shared.ui.window().is_visible()
    }
}

/// Connect Slint callbacks to the shared state.
fn wire(shared: &Rc<Shared>) {
    let weak = Rc::downgrade(shared);
    shared.ui.on_save(move || {
        if let Some(shared) = weak.upgrade() {
            shared.save();
        }
    });

    let weak = Rc::downgrade(shared);
    shared.ui.on_cancel(move || {
        if let Some(shared) = weak.upgrade() {
            let _ = shared.ui.hide();
        }
    });

    let weak = Rc::downgrade(shared);
    shared.ui.on_glossary(move || {
        if let Some(shared) = weak.upgrade() {
            shared.open_glossary();
        }
    });

    let weak = Rc::downgrade(shared);
    shared.ui.on_clear_cache(move || {
        if let Some(shared) = weak.upgrade() {
            shared.clear_cache();
        }
    });

    let weak = Rc::downgrade(shared);
    shared.ui.on_test(move || {
        if let Some(shared) = weak.upgrade() {
            shared.test();
        }
    });

    shared
        .ui
        .window()
        .on_close_requested(|| slint::CloseRequestResponse::HideWindow);
}

impl Shared {
    /// Validate the fields and hand a complete `Settings` to the save handler.
    fn save(&self) {
        match read_settings(&self.ui, &self.base.borrow()) {
            Ok(settings) => {
                let key = self.ui.get_api_key().to_string();
                if let Some(handler) = self.on_saved.borrow().as_ref() {
                    handler(settings, key);
                }
            }
            Err(message) => self.ui.set_status_text(message.into()),
        }
    }

    /// Create the glossary file when missing and open it in notepad.
    fn open_glossary(&self) {
        let path = glossary_path();
        if !path.exists() {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&path, "\u{feff}source,target\r\n");
        }
        match std::process::Command::new("notepad").arg(&path).spawn() {
            Ok(_) => self.ui.set_status_text("术语表已打开".into()),
            Err(error) => self.ui.set_status_text(format!("打开失败：{error}").into()),
        }
    }

    /// Ask the host to clear the cache and show its answer.
    fn clear_cache(&self) {
        let message = self
            .on_clear_cache
            .borrow()
            .as_ref()
            .map(|handler| handler())
            .unwrap_or_else(|| "清空失败：未初始化".to_string());
        self.ui.set_status_text(message.into());
    }

    /// Validate the fields and start a connection test.
    fn test(&self) {
        if self.ui.get_api_key().trim().is_empty() {
            self.ui.set_status_text("请先填写 API Key".into());
            return;
        }
        let settings = match read_settings(&self.ui, &self.base.borrow()) {
            Ok(settings) => settings,
            Err(message) => {
                self.ui.set_status_text(message.into());
                return;
            }
        };
        let key = self.ui.get_api_key().to_string();
        self.ui.set_status_text("连接中…".into());
        self.ui.set_testing(true);
        if let Some(handler) = self.on_test.borrow().as_ref() {
            handler(crate::app::client_config(&settings, &key));
        }
    }
}

/// Read and validate the UI fields into a complete [`Settings`].
fn read_settings(ui: &SettingsWindowUi, base: &Settings) -> Result<Settings, String> {
    let temperature: f64 = ui
        .get_temperature()
        .trim()
        .parse()
        .map_err(|_| "温度必须是数字".to_string())?;

    let hotkey = ui.get_hotkey().trim().to_string();
    if !is_valid_hotkey(&hotkey) {
        return Err("热键无效，示例：Ctrl+Alt+T".to_string());
    }

    let base_url = ui.get_base_url().trim().to_string();
    let model = ui.get_model().trim().to_string();
    if base_url.is_empty() || model.is_empty() {
        return Err("接口地址和模型不能为空".to_string());
    }

    let forced_direction = match ui.get_direction_index() {
        1 => Some(Direction::EnToZh),
        2 => Some(Direction::ZhToEn),
        _ => None,
    };

    Ok(Settings {
        base_url,
        model,
        temperature,
        hotkey,
        release_to_translate: ui.get_release_to_translate(),
        launch_at_login: ui.get_launch_at_login(),
        forced_direction,
        min_selection_length: base.min_selection_length,
        max_selection_length: base.max_selection_length,
        proxy: ui.get_proxy().trim().to_string(),
        popup_seconds: parse_popup_seconds(&ui.get_popup_seconds())?,
    })
}
