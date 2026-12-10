//! Tray icon, context menu and hotkey host on a dedicated Win32 thread.
//!
//! `RegisterHotKey` and `Shell_NotifyIconW` both need a window owned by a
//! thread with a message loop, and neither may run on the Slint UI thread. The
//! control thread creates one hidden tool window, adds the notification icon,
//! registers the hotkey, and pumps `GetMessageW` until the tray is dropped.
//! Menu and hotkey events leave the thread through the `on_menu` callback, which
//! posts plain events to the UI thread.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Once;
use std::thread::JoinHandle;
use std::time::Duration;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetMessageW, LoadIconW, PostMessageW, PostQuitMessage,
    PostThreadMessageW, RegisterClassW, SetForegroundWindow, TrackPopupMenu, TranslateMessage,
    HICON, IDI_APPLICATION, MF_SEPARATOR, MF_STRING, MSG, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE, WM_DESTROY, WM_HOTKEY,
    WM_LBUTTONDBLCLK, WM_NULL, WM_QUIT, WM_RBUTTONUP, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::capture::hotkey;

/// Notification-icon callback message.
const WM_APP_TRAY: u32 = WM_APP + 2;
/// Wake-up message used when a command is queued.
const WM_APP_COMMAND: u32 = WM_APP + 1;
/// Identifier of the single tray icon.
const TRAY_ID: u32 = 1;

/// Entries of the tray context menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    /// Run a translation on the current selection.
    Translate,
    /// Open the settings window.
    Settings,
    /// Quit the application.
    Exit,
}

/// Request sent to the control thread.
enum Command {
    /// Replace the registered hotkey; the reply reports success.
    SetHotkey { spec: String, reply: Sender<bool> },
    /// Show a balloon notification.
    Balloon(String),
}

/// State owned by the control thread.
struct Control {
    commands: Receiver<Command>,
    on_menu: Box<dyn Fn(Menu) + Send>,
    icon_added: Cell<bool>,
}

thread_local! {
    static CONTROL: RefCell<Option<Rc<Control>>> = const { RefCell::new(None) };
}

/// Handle to the running tray control thread.
pub struct Tray {
    hwnd: HWND,
    commands: Sender<Command>,
    thread: Option<JoinHandle<()>>,
}

impl Tray {
    /// Start the control thread, add the tray icon and install the menu
    /// callback. Returns `None` when the window or the icon cannot be created.
    pub fn start(on_menu: impl Fn(Menu) + Send + 'static) -> Option<Self> {
        let (ready_tx, ready_rx) = mpsc::channel();
        let (command_tx, command_rx) = mpsc::channel();
        let thread = std::thread::spawn(move || run(ready_tx, command_rx, Box::new(on_menu)));

        let (raw_hwnd, thread_id, installed) =
            ready_rx.recv_timeout(Duration::from_secs(3)).ok()?;
        if !installed || raw_hwnd == 0 {
            if raw_hwnd == 0 {
                crate::log_diagnostic("tray: failed to create the control window");
            } else {
                crate::log_diagnostic("tray: Shell_NotifyIconW failed");
                // The control thread is already pumping messages. Close its
                // window so `join` cannot block startup forever; fall back to a
                // thread quit message if the window is already gone.
                let hwnd = HWND(raw_hwnd as *mut c_void);
                let closed =
                    unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok();
                if !closed {
                    unsafe {
                        let _ = PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
                    }
                }
            }
            let _ = thread.join();
            return None;
        }

        Some(Self {
            hwnd: HWND(raw_hwnd as *mut c_void),
            commands: command_tx,
            thread: Some(thread),
        })
    }

    /// Register `spec`, replacing any previous hotkey. Returns whether the
    /// registration succeeded; invalid or taken hotkeys return `false`.
    pub fn set_hotkey(&self, spec: &str) -> bool {
        let (reply_tx, reply_rx) = mpsc::channel();
        let command = Command::SetHotkey {
            spec: spec.to_string(),
            reply: reply_tx,
        };
        if self.send(command).is_err() {
            return false;
        }
        reply_rx
            .recv_timeout(Duration::from_secs(1))
            .unwrap_or(false)
    }

    /// Show `text` as a tray balloon.
    pub fn balloon(&self, text: &str) {
        let _ = self.send(Command::Balloon(text.to_string()));
    }

    fn send(&self, command: Command) -> Result<(), ()> {
        self.commands.send(command).map_err(|_| ())?;
        unsafe { PostMessageW(Some(self.hwnd), WM_APP_COMMAND, WPARAM(0), LPARAM(0)) }
            .map_err(|_| ())
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Control-thread body.
fn run(
    ready: Sender<(isize, u32, bool)>,
    commands: Receiver<Command>,
    on_menu: Box<dyn Fn(Menu) + Send>,
) {
    let thread_id = unsafe { GetCurrentThreadId() };
    let control = Rc::new(Control {
        commands,
        on_menu,
        icon_added: Cell::new(false),
    });

    let Some(hwnd) = create_window() else {
        let _ = ready.send((0, thread_id, false));
        return;
    };

    let icon_added = unsafe { add_icon(hwnd) };
    control.icon_added.set(icon_added);
    CONTROL.with(|slot| *slot.borrow_mut() = Some(control));
    let _ = ready.send((hwnd.0 as isize, thread_id, icon_added));

    let mut message = MSG::default();
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    CONTROL.with(|slot| *slot.borrow_mut() = None);
}

/// Register the window class once per process and create the hidden window.
fn create_window() -> Option<HWND> {
    static REGISTER: Once = Once::new();
    let instance = unsafe {
        GetModuleHandleW(None)
            .ok()
            .map(|module| HINSTANCE(module.0))
    };

    REGISTER.call_once(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.unwrap_or_default(),
            lpszClassName: w!("MinimalAITranslatorControl"),
            ..Default::default()
        };
        unsafe {
            RegisterClassW(&class);
        }
    });

    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0),
            w!("MinimalAITranslatorControl"),
            w!("MinimalAITranslator"),
            WINDOW_STYLE(WS_POPUP.0),
            0,
            0,
            0,
            0,
            None,
            None,
            instance,
            None,
        )
        .ok()
    }
}

/// Window procedure for the control window.
unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_APP_COMMAND => {
            handle_commands(hwnd);
            LRESULT(0)
        }
        WM_APP_TRAY => {
            handle_tray(hwnd, lparam);
            LRESULT(0)
        }
        WM_HOTKEY => {
            if wparam.0 as i32 == hotkey::HOTKEY_ID {
                dispatch(Menu::Translate);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            remove_icon(hwnd);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

/// Drain queued commands on the control thread.
unsafe fn handle_commands(hwnd: HWND) {
    CONTROL.with(|slot| {
        let Some(control) = slot.borrow().clone() else {
            return;
        };
        while let Ok(command) = control.commands.try_recv() {
            match command {
                Command::SetHotkey { spec, reply } => {
                    hotkey::unregister_from(hwnd);
                    let ok = !spec.is_empty() && hotkey::register_on(hwnd, &spec);
                    let _ = reply.send(ok);
                }
                Command::Balloon(text) => show_balloon(hwnd, &text),
            }
        }
    });
}

/// Handle a notification-icon callback.
unsafe fn handle_tray(hwnd: HWND, lparam: LPARAM) {
    match (lparam.0 as u32) & 0xffff {
        WM_RBUTTONUP => show_menu(hwnd),
        WM_LBUTTONDBLCLK => dispatch(Menu::Settings),
        _ => {}
    }
}

/// Show the context menu and dispatch the chosen entry.
unsafe fn show_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };
    let _ = AppendMenuW(menu, MF_STRING, 1, w!("翻译"));
    let _ = AppendMenuW(menu, MF_STRING, 2, w!("设置"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, 3, w!("退出"));

    let mut point = POINT::default();
    let _ = GetCursorPos(&mut point);
    let _ = SetForegroundWindow(hwnd);
    let selected = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
        point.x,
        point.y,
        None,
        hwnd,
        None,
    );
    let _ = DestroyMenu(menu);
    let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));

    match selected.0 {
        1 => dispatch(Menu::Translate),
        2 => dispatch(Menu::Settings),
        3 => dispatch(Menu::Exit),
        _ => {}
    }
}

/// Call the menu callback installed by the host.
fn dispatch(menu: Menu) {
    CONTROL.with(|slot| {
        if let Some(control) = slot.borrow().as_ref() {
            (control.on_menu)(menu);
        }
    });
}

/// Load the application icon embedded from `assets/icon.ico` (resource id 1),
/// falling back to the generic application icon.
pub fn app_icon() -> HICON {
    unsafe {
        if let Ok(module) = GetModuleHandleW(None) {
            if let Ok(icon) = LoadIconW(Some(HINSTANCE(module.0)), PCWSTR(1 as *const u16)) {
                return icon;
            }
        }
        LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
    }
}

/// Add the notification icon.
unsafe fn add_icon(hwnd: HWND) -> bool {
    let icon = app_icon();
    if icon.is_invalid() {
        return false;
    }
    let mut data = icon_data(hwnd, icon);
    copy_wide(&mut data.szTip, "Minimal AI Translator");
    Shell_NotifyIconW(NIM_ADD, &data).as_bool()
}

/// Remove the notification icon.
unsafe fn remove_icon(hwnd: HWND) {
    CONTROL.with(|slot| {
        if let Some(control) = slot.borrow().as_ref() {
            if control.icon_added.get() {
                let data = icon_data(hwnd, HICON::default());
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            }
        }
    });
}

/// Build the base notification-icon structure.
fn icon_data(hwnd: HWND, icon: HICON) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        hIcon: icon,
        ..Default::default()
    }
}

/// Show a balloon attached to the tray icon.
unsafe fn show_balloon(hwnd: HWND, text: &str) {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ID,
        uFlags: NIF_INFO,
        ..Default::default()
    };
    copy_wide(&mut data.szInfoTitle, "Minimal AI Translator");
    copy_wide(&mut data.szInfo, text);
    data.dwInfoFlags = NIIF_INFO;
    let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
}

/// Copy `text` into a fixed-size wide buffer, always NUL-terminating.
fn copy_wide(buffer: &mut [u16], text: &str) {
    if buffer.is_empty() {
        return;
    }
    let mut units: Vec<u16> = text.encode_utf16().collect();
    units.truncate(buffer.len() - 1);
    buffer[..units.len()].copy_from_slice(&units);
    buffer[units.len()] = 0;
}
