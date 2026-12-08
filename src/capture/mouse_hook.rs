//! Low-level mouse hook for release-to-translate.
//!
//! A `WH_MOUSE_LL` hook runs on a dedicated thread with its own message loop.
//! It records left-button down coordinates and fires the callback only when the
//! button-up point is at least [`is_drag`] pixels away. Clicks that end inside
//! one of our own windows are ignored, because the foreground window belongs to
//! this process.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::core::BOOL;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, EnumWindows, GetForegroundWindow, GetMessageW, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, PeekMessageW, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, WindowFromPoint, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE,
    WH_MOUSE_LL, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_QUIT,
};

/// Minimum squared distance between button-down and button-up for a drag.
const DRAG_THRESHOLD_SQUARED: i64 = 16;

/// Callback invoked on the hook thread for an accepted drag release.
type ReleaseCallback = Arc<dyn Fn() + Send + Sync>;

static CALLBACK: Mutex<Option<ReleaseCallback>> = Mutex::new(None);
static DOWN_X: AtomicI32 = AtomicI32::new(0);
static DOWN_Y: AtomicI32 = AtomicI32::new(0);
static DOWN_SEEN: AtomicBool = AtomicBool::new(false);

/// Report whether a left-button gesture from `down` to `up` moved at least four
/// pixels (squared distance `>= 16`).
pub fn is_drag(down: (i32, i32), up: (i32, i32)) -> bool {
    let dx = up.0 as i64 - down.0 as i64;
    let dy = up.1 as i64 - down.1 as i64;
    dx * dx + dy * dy >= DRAG_THRESHOLD_SQUARED
}

/// Running `WH_MOUSE_LL` hook bound to a dedicated thread.
pub struct MouseHook {
    thread_id: u32,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl MouseHook {
    /// Install the hook and call `on_release` after an accepted drag release.
    ///
    /// Returns `None` when the hook cannot be installed.
    pub fn start(on_release: impl Fn() + Send + Sync + 'static) -> Option<Self> {
        let mut slot = CALLBACK.lock().ok()?;
        *slot = Some(Arc::new(on_release));
        drop(slot);

        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = std::thread::spawn(move || run(ready_tx));
        let (thread_id, installed) = ready_rx.recv_timeout(Duration::from_secs(2)).ok()?;
        if !installed {
            let _ = thread.join();
            clear_callback();
            return None;
        }
        Some(Self {
            thread_id,
            thread: Some(thread),
        })
    }
}

impl Drop for MouseHook {
    fn drop(&mut self) {
        let posted =
            unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)).is_ok() };
        if posted {
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }
}

/// Hook-thread body: install the hook, pump messages until `WM_QUIT`.
fn run(ready: Sender<(u32, bool)>) {
    unsafe {
        // Force the thread message queue into existence before reporting ready,
        // so a later PostThreadMessageW(WM_QUIT) can never be lost.
        let mut message = MSG::default();
        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);

        let thread_id = windows::Win32::System::Threading::GetCurrentThreadId();
        let module = GetModuleHandleW(None)
            .ok()
            .map(|module| HINSTANCE(module.0));
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_proc), module, 0);

        let Ok(hook) = hook else {
            let _ = ready.send((thread_id, false));
            clear_callback();
            return;
        };

        let _ = ready.send((thread_id, true));
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let _ = UnhookWindowsHookEx(hook);
    }
    clear_callback();
}

/// Low-level hook procedure.
unsafe extern "system" fn low_level_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let message = wparam.0 as u32;
        if message == WM_LBUTTONDOWN {
            if let Some((x, y)) = point_of(lparam) {
                DOWN_X.store(x, Ordering::Relaxed);
                DOWN_Y.store(y, Ordering::Relaxed);
                DOWN_SEEN.store(true, Ordering::Relaxed);
            }
        } else if message == WM_LBUTTONUP {
            if let Some(up) = point_of(lparam) {
                let down = if DOWN_SEEN.swap(false, Ordering::Relaxed) {
                    (
                        DOWN_X.load(Ordering::Relaxed),
                        DOWN_Y.load(Ordering::Relaxed),
                    )
                } else {
                    up
                };
                // The foreground check alone misses the no-activate popup: a
                // drag inside it (or ending on it) keeps the foreground in the
                // other app. Ignore releases over any visible window of ours.
                if is_drag(down, up)
                    && !foreground_is_self()
                    && !point_over_own_window(POINT { x: up.0, y: up.1 })
                {
                    let callback = CALLBACK.lock().ok().and_then(|slot| slot.clone());
                    if let Some(callback) = callback {
                        callback();
                    }
                }
            }
        }
    }

    CallNextHookEx(None, code, wparam, lparam)
}

/// Read the hook event's screen point.
unsafe fn point_of(lparam: LPARAM) -> Option<(i32, i32)> {
    if lparam.0 == 0 {
        return None;
    }
    let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
    Some((info.pt.x, info.pt.y))
}

/// Report whether the foreground window belongs to this process.
fn foreground_is_self() -> bool {
    unsafe {
        let hwnd: HWND = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        window_belongs_to_self(hwnd)
    }
}

/// Report whether the screen point lies over a visible window of this process.
///
/// `WindowFromPoint` finds the popup and the settings window even while they
/// are not foreground. If it returns no window (for example while a window is
/// being destroyed), fall back to a rectangle scan of our visible top-level
/// windows.
fn point_over_own_window(point: POINT) -> bool {
    unsafe {
        let hwnd = WindowFromPoint(point);
        if !hwnd.0.is_null() {
            return window_belongs_to_self(hwnd);
        }
        point_in_own_rect(point)
    }
}

/// Report whether `hwnd` belongs to this process.
fn window_belongs_to_self(hwnd: HWND) -> bool {
    let mut process_id = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process_id)) };
    process_id == std::process::id()
}

/// Context for [`rect_probe_proc`].
struct RectProbe {
    point: POINT,
    process_id: u32,
    hit: bool,
}

/// `EnumWindows` callback used by [`point_in_own_rect`].
unsafe extern "system" fn rect_probe_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let probe = &mut *(lparam.0 as *mut RectProbe);
    let mut process_id = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut process_id));
    if process_id == probe.process_id && IsWindowVisible(hwnd).as_bool() {
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_ok()
            && probe.point.x >= rect.left
            && probe.point.x < rect.right
            && probe.point.y >= rect.top
            && probe.point.y < rect.bottom
        {
            probe.hit = true;
            return BOOL(0);
        }
    }
    BOOL(1)
}

/// Rectangle fallback used when `WindowFromPoint` returns no window.
fn point_in_own_rect(point: POINT) -> bool {
    let mut probe = RectProbe {
        point,
        process_id: std::process::id(),
        hit: false,
    };
    unsafe {
        let _ = EnumWindows(
            Some(rect_probe_proc),
            LPARAM(&mut probe as *mut RectProbe as isize),
        );
    }
    probe.hit
}

/// Drop the callback so a stale hook cannot fire after a stop.
fn clear_callback() {
    if let Ok(mut slot) = CALLBACK.lock() {
        *slot = None;
    }
}
