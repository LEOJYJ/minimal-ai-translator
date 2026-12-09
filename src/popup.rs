//! Non-activating translation popup window.
//!
//! The popup is a frameless topmost Slint window. Its native window is created
//! hidden, gets `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`, and is shown with
//! `SetWindowPos(HWND_TOPMOST, SWP_NOACTIVATE)` so focus stays in the app the
//! user was typing in. Clicking the popup deliberately activates it, which is
//! what enables the Slint key bindings for Esc and Ctrl+C.
//!
//! No global keyboard hook is installed.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use slint::{ComponentHandle, Timer, TimerMode};
use windows::Win32::Foundation::{HANDLE, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

use crate::capture::clipboard::CF_UNICODETEXT;
use crate::capture::position::{place, Rect};

mod ui {
    include!(concat!(env!("OUT_DIR"), "/popup.rs"));
}

use ui::PopupWindow;

/// Delay before the popup hides itself after the last update.
const DEFAULT_AUTO_HIDE: Duration = Duration::from_secs(8);

/// Foreground-window poll interval.
const FOREGROUND_POLL: Duration = Duration::from_millis(600);

/// Native-window discovery retry interval.
const ATTACH_POLL: Duration = Duration::from_millis(16);

/// Native-window discovery attempt cap (about two seconds).
const ATTACH_ATTEMPTS: u32 = 120;

/// Popup width in logical pixels.
const LOGICAL_WIDTH: f32 = 440.0;

/// Popup height in logical pixels.
const LOGICAL_HEIGHT: f32 = 300.0;

/// Shared popup state. Timers and Slint callbacks hold only weak references, so
/// dropping [`Popup`] tears the window down instead of leaking a cycle.
struct Shared {
    ui: PopupWindow,
    hwnd: Cell<isize>,
    owner: Cell<isize>,
    locked: Cell<bool>,
    pending_show: Cell<bool>,
    attach_attempts: Cell<u32>,
    drag_active: Cell<bool>,
    drag_cursor: Cell<(i32, i32)>,
    drag_window: Cell<(i32, i32)>,
    auto_hide: Cell<Option<Duration>>,
    buffer: RefCell<String>,
    retry: RefCell<Option<Box<dyn Fn()>>>,
    attach_timer: Timer,
    hide_timer: Timer,
    poll_timer: Timer,
}

/// Non-activating translation popup.
pub struct Popup {
    shared: Rc<Shared>,
}

impl Popup {
    /// Create the popup UI. Returns `None` when Slint cannot build the window.
    ///
    /// The native window is created hidden by the backend on the next event
    /// loop iteration, which lets the host apply the no-activate styles before
    /// the first show.
    pub fn new() -> Option<Self> {
        let ui = PopupWindow::new().ok()?;
        let shared = Rc::new(Shared {
            ui,
            hwnd: Cell::new(0),
            owner: Cell::new(0),
            locked: Cell::new(false),
            pending_show: Cell::new(false),
            attach_attempts: Cell::new(0),
            drag_active: Cell::new(false),
            drag_cursor: Cell::new((0, 0)),
            drag_window: Cell::new((0, 0)),
            auto_hide: Cell::new(Some(DEFAULT_AUTO_HIDE)),
            buffer: RefCell::new(String::new()),
            retry: RefCell::new(None),
            attach_timer: Timer::default(),
            hide_timer: Timer::default(),
            poll_timer: Timer::default(),
        });
        wire(&shared);
        shared.start_attach();
        Some(Self { shared })
    }

    /// Show the popup for `source`, resetting all per-run state.
    pub fn show(&self, source: &str) {
        self.shared.show(source);
    }

    /// Clear the result and mark a new stream as running.
    pub fn begin_stream(&self) {
        self.shared.begin_stream();
    }

    /// Append one streamed chunk to the result.
    pub fn append(&self, delta: &str) {
        self.shared.append(delta);
    }

    /// Show the cache badge.
    pub fn set_cached(&self) {
        self.shared.ui.set_cached_visible(true);
        self.shared.arm_hide();
    }

    /// Show the truncation badge.
    pub fn set_truncated(&self) {
        self.shared.ui.set_truncated_visible(true);
        self.shared.arm_hide();
    }

    /// Show an error message in place of the status line.
    pub fn set_error(&self, message: &str) {
        self.shared.ui.set_error_text(message.into());
        self.shared.ui.set_status_text("".into());
        self.shared.arm_hide();
    }

    /// Replace the status line and clear any error message.
    pub fn set_status(&self, message: &str) {
        self.shared.ui.set_error_text("".into());
        self.shared.ui.set_status_text(message.into());
        self.shared.arm_hide();
    }

    /// Hide the popup and stop its timers.
    pub fn hide(&self) {
        self.shared.hide();
    }

    /// Enable or disable auto close. Locked popups survive lost focus and the
    /// 8 second auto-hide.
    pub fn set_locked(&self, locked: bool) {
        self.shared.set_locked_state(locked);
    }

    /// Whether the popup is currently visible.
    pub fn is_visible(&self) -> bool {
        self.shared.ui.window().is_visible()
    }

    /// Set how long the popup stays visible after the last update.
    ///
    /// `0` keeps it open until the user closes it.
    pub fn set_auto_hide_seconds(&self, seconds: u32) {
        self.shared.auto_hide.set(if seconds == 0 {
            None
        } else {
            Some(Duration::from_secs(u64::from(seconds)))
        });
        if self.is_visible() {
            self.shared.arm_hide();
        }
    }

    /// Register the action run by the 重试 button. The result is cleared before
    /// the handler runs, so retries never duplicate text.
    pub fn set_retry_handler(&self, handler: impl Fn() + 'static) {
        *self.shared.retry.borrow_mut() = Some(Box::new(handler));
    }

    /// Restart the auto-hide countdown, for example after a stream finished.
    pub fn finish(&self) {
        self.shared.arm_hide();
    }

    /// Current translated text, for diagnostics and tests.
    pub fn result_text(&self) -> String {
        self.shared.buffer.borrow().clone()
    }
}

impl Shared {
    fn show(self: &Rc<Self>, source: &str) {
        let display = clean_source(source);
        self.locked.set(false);
        self.ui.set_locked(false);
        self.ui.set_source_text(display.as_str().into());
        self.ui.set_source_expanded(false);
        self.ui.set_result_text("".into());
        self.ui.set_status_text("翻译中…".into());
        self.ui.set_error_text("".into());
        self.ui.set_cached_visible(false);
        self.ui.set_truncated_visible(false);
        self.buffer.borrow_mut().clear();
        self.owner.set(foreground_hwnd());
        self.pending_show.set(true);
        if self.hwnd.get() == 0 {
            self.start_attach();
        } else {
            self.present();
        }
    }

    fn begin_stream(self: &Rc<Self>) {
        self.buffer.borrow_mut().clear();
        self.ui.set_result_text("".into());
        self.ui.set_status_text("翻译中…".into());
        self.ui.set_error_text("".into());
        self.ui.set_cached_visible(false);
        self.ui.set_truncated_visible(false);
        self.arm_hide();
    }

    fn append(self: &Rc<Self>, delta: &str) {
        let mut buffer = self.buffer.borrow_mut();
        buffer.push_str(delta);
        let text = buffer.clone();
        drop(buffer);
        self.ui.set_result_text(text.as_str().into());
        self.arm_hide();
    }

    fn hide(self: &Rc<Self>) {
        self.attach_timer.stop();
        self.hide_timer.stop();
        self.poll_timer.stop();
        self.pending_show.set(false);
        let _ = self.ui.window().hide();
        let raw = self.hwnd.get();
        if raw != 0 {
            apply_styles(HWND(raw as *mut core::ffi::c_void));
        }
    }

    fn set_locked_state(self: &Rc<Self>, locked: bool) {
        self.locked.set(locked);
        self.ui.set_locked(locked);
        if locked {
            self.hide_timer.stop();
        } else {
            self.arm_hide();
        }
    }

    fn arm_hide(self: &Rc<Self>) {
        if !self.ui.window().is_visible() || self.locked.get() {
            self.hide_timer.stop();
            return;
        }
        let Some(delay) = self.auto_hide.get() else {
            self.hide_timer.stop();
            return;
        };
        let weak = Rc::downgrade(self);
        self.hide_timer.start(TimerMode::SingleShot, delay, move || {
            if let Some(shared) = weak.upgrade() {
                if !shared.locked.get() {
                    shared.hide();
                }
            }
        });
    }

    fn start_poll(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.poll_timer
            .start(TimerMode::Repeated, FOREGROUND_POLL, move || {
                if let Some(shared) = weak.upgrade() {
                    shared.poll_foreground();
                }
            });
    }

    fn poll_foreground(self: &Rc<Self>) {
        if !self.ui.window().is_visible() {
            self.poll_timer.stop();
            return;
        }
        let foreground = foreground_hwnd();
        if foreground == self.owner.get() {
            return;
        }
        if foreground == self.hwnd.get() {
            self.owner.set(foreground);
            return;
        }
        if !self.locked.get() {
            self.hide();
        }
    }

    fn start_attach(self: &Rc<Self>) {
        if self.hwnd.get() != 0 {
            return;
        }
        self.attach_attempts.set(0);
        let weak = Rc::downgrade(self);
        self.attach_timer
            .start(TimerMode::Repeated, ATTACH_POLL, move || {
                if let Some(shared) = weak.upgrade() {
                    shared.try_attach();
                }
            });
    }

    fn try_attach(self: &Rc<Self>) {
        if self.hwnd.get() != 0 {
            self.attach_timer.stop();
            return;
        }
        let Some(raw) = native_hwnd(&self.ui) else {
            let attempts = self.attach_attempts.get() + 1;
            self.attach_attempts.set(attempts);
            if attempts >= ATTACH_ATTEMPTS {
                self.attach_timer.stop();
            }
            return;
        };

        self.hwnd.set(raw);
        self.attach_timer.stop();
        let hwnd = HWND(raw as *mut core::ffi::c_void);
        apply_styles(hwnd);
        if self.pending_show.get() {
            self.present();
        }
    }

    fn present(self: &Rc<Self>) {
        let raw = self.hwnd.get();
        if raw == 0 {
            return;
        }
        let hwnd = HWND(raw as *mut core::ffi::c_void);
        self.place(hwnd, true);
        // Re-assert the no-activate bits before mapping: winit shows the window
        // with SW_SHOW on later shows, which would activate it otherwise.
        apply_styles(hwnd);
        if self.ui.window().show().is_err() {
            return;
        }
        // winit rewrites the extended style while it applies its window flags
        // (show / always-on-top / hide), so the no-activate bits must be set
        // after the window becomes visible.
        apply_styles(hwnd);
        self.place(hwnd, false);
        self.pending_show.set(false);
        self.owner.set(foreground_hwnd());
        self.arm_hide();
        self.start_poll();
    }

    fn place(&self, hwnd: HWND, resize: bool) {
        let Some((left, top, width, height)) = placement(hwnd) else {
            return;
        };
        let flags = if resize {
            SWP_NOACTIVATE
        } else {
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE
        };
        let (x, y, width, height) = if resize {
            (left, top, width, height)
        } else {
            (0, 0, 0, 0)
        };
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, width, height, flags);
        }
    }

    /// Record the screen-space drag anchor for a locked popup.
    ///
    /// Both the cursor and the window top-left are physical screen pixels, so
    /// moving the window during the drag does not change the reference frame.
    fn drag_start(self: &Rc<Self>) {
        self.drag_active.set(false);
        if !self.locked.get() {
            return;
        }
        let raw = self.hwnd.get();
        if raw == 0 {
            return;
        }
        let hwnd = HWND(raw as *mut core::ffi::c_void);
        let mut cursor = POINT::default();
        let mut rect = RECT::default();
        unsafe {
            if GetCursorPos(&mut cursor).is_err() || GetWindowRect(hwnd, &mut rect).is_err() {
                return;
            }
        }
        self.drag_cursor.set((cursor.x, cursor.y));
        self.drag_window.set((rect.left, rect.top));
        self.drag_active.set(true);
    }

    /// Place the window at the screen-anchored drag position.
    ///
    /// `SWP_NOACTIVATE` keeps focus in the previous app and `SWP_NOZORDER`
    /// keeps the popup topmost. No DPI scaling is needed: both the anchor and
    /// the live cursor are physical pixels.
    fn drag_move(self: &Rc<Self>) {
        if !self.locked.get() || !self.drag_active.get() {
            return;
        }
        let raw = self.hwnd.get();
        if raw == 0 {
            return;
        }
        let mut cursor = POINT::default();
        if unsafe { GetCursorPos(&mut cursor) }.is_err() {
            return;
        }
        let (x, y) = drag_target(
            self.drag_cursor.get(),
            self.drag_window.get(),
            (cursor.x, cursor.y),
        );
        let hwnd = HWND(raw as *mut core::ffi::c_void);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    /// End a drag and drop the anchor.
    fn drag_end(self: &Rc<Self>) {
        self.drag_active.set(false);
    }

    fn activate(self: &Rc<Self>) {
        let raw = self.hwnd.get();
        if raw == 0 {
            return;
        }
        let hwnd = HWND(raw as *mut core::ffi::c_void);
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_NOACTIVATE.0 as isize));
            let _ = SetForegroundWindow(hwnd);
        }
        self.owner.set(raw);
    }

    fn copy_result(self: &Rc<Self>) {
        self.activate();
        let text = self.buffer.borrow().clone();
        if text.is_empty() {
            return;
        }
        let copied = set_clipboard_text(&text);
        self.ui.set_error_text("".into());
        self.ui
            .set_status_text(if copied { "已复制" } else { "复制失败" }.into());
        self.arm_hide();
    }

    fn retry(self: &Rc<Self>) {
        self.activate();
        self.begin_stream();
        let handler = self.retry.borrow_mut().take();
        match handler {
            Some(handler) => {
                handler();
                *self.retry.borrow_mut() = Some(handler);
            }
            None => self.set_status_state("没有可重试的内容"),
        }
    }

    fn set_status_state(self: &Rc<Self>, message: &str) {
        self.ui.set_error_text("".into());
        self.ui.set_status_text(message.into());
        self.arm_hide();
    }

    fn toggle_lock(self: &Rc<Self>) {
        self.activate();
        let locked = !self.locked.get();
        self.set_locked_state(locked);
        if locked {
            self.ui.set_error_text("".into());
            self.ui.set_status_text("已锁定".into());
        } else {
            self.arm_hide();
        }
    }
}

/// Connect Slint callbacks to the shared state.
fn wire(shared: &Rc<Shared>) {
    let weak = Rc::downgrade(shared);
    shared.ui.on_copy_clicked(move || {
        if let Some(shared) = weak.upgrade() {
            shared.copy_result();
        }
    });

    let weak = Rc::downgrade(shared);
    shared.ui.on_retry_clicked(move || {
        if let Some(shared) = weak.upgrade() {
            shared.retry();
        }
    });

    let weak = Rc::downgrade(shared);
    shared.ui.on_lock_clicked(move || {
        if let Some(shared) = weak.upgrade() {
            shared.toggle_lock();
        }
    });

    let weak = Rc::downgrade(shared);
    shared.ui.on_activate_clicked(move || {
        if let Some(shared) = weak.upgrade() {
            shared.activate();
        }
    });

    let weak = Rc::downgrade(shared);
    shared.ui.on_close_clicked(move || {
        if let Some(shared) = weak.upgrade() {
            shared.hide();
        }
    });

    let weak = Rc::downgrade(shared);
    shared.ui.on_drag_started(move || {
        if let Some(shared) = weak.upgrade() {
            shared.drag_start();
        }
    });

    let weak = Rc::downgrade(shared);
    shared.ui.on_drag_moved(move || {
        if let Some(shared) = weak.upgrade() {
            shared.drag_move();
        }
    });

    let weak = Rc::downgrade(shared);
    shared.ui.on_drag_ended(move || {
        if let Some(shared) = weak.upgrade() {
            shared.drag_end();
        }
    });
}

/// Compute the popup top-left for a screen-anchored drag.
///
/// `anchor_cursor` and `cursor` are cursor screen positions, `anchor_window`
/// the window top-left at drag start. All values are physical pixels; the
/// result is clamped so extreme cursor positions cannot overflow.
pub fn drag_target(
    anchor_cursor: (i32, i32),
    anchor_window: (i32, i32),
    cursor: (i32, i32),
) -> (i32, i32) {
    let x = anchor_window.0 as i64 + (cursor.0 as i64 - anchor_cursor.0 as i64);
    let y = anchor_window.1 as i64 + (cursor.1 as i64 - anchor_cursor.1 as i64);
    (
        x.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        y.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
    )
}

/// Replace line breaks so the single-line source row stays one line.
fn clean_source(source: &str) -> String {
    source.replace('\r', " ").replace('\n', " ")
}

/// Read the Win32 handle from a Slint window.
pub(crate) fn hwnd_of(window: &slint::Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let handle = window.window_handle();
    match handle.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
        _ => None,
    }
}

/// Read the Win32 handle from the Slint window.
fn native_hwnd(window: &PopupWindow) -> Option<isize> {
    hwnd_of(window.window())
}

/// Foreground window as a raw handle value.
fn foreground_hwnd() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// Compute the popup rectangle in physical pixels for the monitor under the
/// cursor, scaling the logical size with the window's DPI.
fn placement(hwnd: HWND) -> Option<(i32, i32, i32, i32)> {
    let (cursor, area) = cursor_and_area()?;
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
    let size = (
        (LOGICAL_WIDTH * scale).round() as i32,
        (LOGICAL_HEIGHT * scale).round() as i32,
    );
    let (left, top) = place(cursor, size, area);
    Some((left, top, size.0, size.1))
}

/// Cursor position and the work area of its monitor, in physical pixels.
fn cursor_and_area() -> Option<((i32, i32), Rect)> {
    unsafe {
        let mut point = POINT::default();
        GetCursorPos(&mut point).ok()?;
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        if monitor.is_invalid() {
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let work = info.rcWork;
        Some((
            (point.x, point.y),
            Rect {
                left: work.left,
                top: work.top,
                width: work.right - work.left,
                height: work.bottom - work.top,
            },
        ))
    }
}

/// Mark the window as a non-activating tool window.
///
/// winit recomputes the extended style from its own flags whenever a window
/// flag changes, so this must be re-applied after every show or hide.
fn apply_styles(hwnd: HWND) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            ex | WS_EX_NOACTIVATE.0 as isize | WS_EX_TOOLWINDOW.0 as isize,
        );
    }
}

/// Put `text` on the clipboard as UTF-16, retrying briefly while it is locked.
fn set_clipboard_text(text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if !open_clipboard() {
            return false;
        }
        let copied = (|| {
            EmptyClipboard().ok()?;
            let global = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).ok()?;
            let ptr = GlobalLock(global) as *mut u16;
            if ptr.is_null() {
                return None;
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(global);
            SetClipboardData(CF_UNICODETEXT, Some(HANDLE(global.0))).ok()?;
            Some(())
        })()
        .is_some();
        let _ = CloseClipboard();
        copied
    }
}

/// Open the clipboard, retrying briefly while another process holds it.
unsafe fn open_clipboard() -> bool {
    for _ in 0..5 {
        if OpenClipboard(None).is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}
