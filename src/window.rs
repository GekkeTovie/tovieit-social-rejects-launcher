//! Launcher window handling.
//!
//! The launcher uses a normal OS window on every platform: caption style bits,
//! resize frame, maximize box and system menu. There is no borderless style, no
//! `WS_POPUP` and no fullscreen mode, so Windows (Auto HDR, Game Mode) and Linux
//! window managers keep seeing an ordinary desktop window.
//!
//! On Windows the native caption is hidden inside the normal frame and the
//! launcher draws its own title bar in the client area (`crate::titlebar`). The
//! window procedure below keeps the native caption hit-test zones and actions:
//! empty title bar space drags like a caption, the buttons report native
//! minimize/maximize/close hits, and edges stay resizable. This module also
//! restores the saved window placement, logs the window and DPI trace to the
//! launcher log and reports settled placement changes so they can be saved.

use crate::model::WindowGeometry;
use macroquad::prelude::*;

/// Default client size of the launcher window.
pub const DEFAULT_CLIENT_W: u32 = 1280;
pub const DEFAULT_CLIENT_H: u32 = 760;
/// Smallest client area the layout is made for.
pub const MIN_CLIENT_W: u32 = 1024;
pub const MIN_CLIENT_H: u32 = 640;
/// Upper bound for a size read from the config file, so a corrupt value cannot
/// ask for an enormous window.
const MAX_CLIENT_W: u32 = 8192;
const MAX_CLIENT_H: u32 = 8192;
/// How long the window must stay unchanged before its placement is saved.
const SAVE_DEBOUNCE_SECS: f64 = 0.4;

/// Client size to start with, from a saved placement when there is one.
pub fn initial_client_size(saved: Option<&WindowGeometry>) -> (u32, u32) {
    match saved {
        Some(saved) => (
            saved.width.clamp(MIN_CLIENT_W, MAX_CLIENT_W),
            saved.height.clamp(MIN_CLIENT_H, MAX_CLIENT_H),
        ),
        None => (DEFAULT_CLIENT_W, DEFAULT_CLIENT_H),
    }
}

/// Debounce state for placement changes: a move or resize is only reported
/// after the same placement has been seen for [`SAVE_DEBOUNCE_SECS`].
struct PlacementSettle {
    last: Option<WindowGeometry>,
    pending: Option<(WindowGeometry, f64)>,
}

impl PlacementSettle {
    fn new(saved: Option<WindowGeometry>) -> Self {
        Self {
            last: saved,
            pending: None,
        }
    }

    fn settle(&mut self, current: Option<WindowGeometry>, now: f64) -> Option<WindowGeometry> {
        let current = current?;
        if self.last.as_ref() == Some(&current) {
            self.pending = None;
            return None;
        }
        match &self.pending {
            Some((pending, since)) if *pending == current => {
                if now - *since >= SAVE_DEBOUNCE_SECS {
                    self.pending = None;
                    self.last = Some(current.clone());
                    return Some(current);
                }
                None
            }
            _ => {
                self.pending = Some((current, now));
                None
            }
        }
    }

    fn last(&self) -> Option<&WindowGeometry> {
        self.last.as_ref()
    }
}

/// Follows the window placement and reports it once a move, resize or
/// maximize has settled.
pub struct WindowTracker {
    settle: PlacementSettle,
}

impl WindowTracker {
    pub fn new(saved: Option<WindowGeometry>) -> Self {
        Self {
            settle: PlacementSettle::new(saved),
        }
    }

    /// Call once per frame. Returns the new placement when it stopped changing.
    pub fn poll(&mut self, now: f64) -> Option<WindowGeometry> {
        let current = current_geometry(self.settle.last());
        self.settle.settle(current, now)
    }

    /// Current placement, used when the window closes.
    pub fn current(&self) -> Option<WindowGeometry> {
        current_geometry(self.settle.last())
    }
}

/// A rectangle in screen pixels, with the width and height kept positive.
#[cfg(any(windows, test))]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct WindowRect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug)]
struct MonitorBox {
    bounds: WindowRect,
    work: WindowRect,
    primary: bool,
}

// Window style bits used by the placement check and the log trace.
#[cfg(any(windows, test))]
const WS_BORDER: u32 = 0x0080_0000;
#[cfg(any(windows, test))]
const WS_DLGFRAME: u32 = 0x0040_0000;
#[cfg(any(windows, test))]
const WS_CAPTION: u32 = WS_BORDER | WS_DLGFRAME;
#[cfg(any(windows, test))]
const WS_POPUP: u32 = 0x8000_0000;
#[cfg(any(windows, test))]
const WS_THICKFRAME: u32 = 0x0004_0000;
#[cfg(any(windows, test))]
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
#[cfg(any(windows, test))]
const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
#[cfg(any(windows, test))]
const WS_SYSMENU: u32 = 0x0008_0000;

/// COLORREF (`0x00BBGGRR`) for a theme colour over a base colour.
#[cfg(any(windows, test))]
fn colorref_over(ink: Color, base: Color) -> u32 {
    let alpha = ink.a.clamp(0.0, 1.0);
    let channel = |top: f32, under: f32| {
        ((under * (1.0 - alpha) + top * alpha) * 255.0)
            .round()
            .clamp(0.0, 255.0) as u32
    };
    (channel(ink.b, base.b) << 16) | (channel(ink.g, base.g) << 8) | channel(ink.r, base.r)
}

/// Screen area where two rectangles overlap.
#[cfg(any(windows, test))]
fn intersection_area(a: WindowRect, b: WindowRect) -> i64 {
    let x0 = a.x.max(b.x) as i64;
    let y0 = a.y.max(b.y) as i64;
    let x1 = (a.x + a.w).min(b.x + b.w) as i64;
    let y1 = (a.y + a.h).min(b.y + b.h) as i64;
    (x1 - x0).max(0) * (y1 - y0).max(0)
}

/// True when a normal window covers almost the whole monitor work area, which
/// is how Snap to the top edge can land on this system (a full work-area window
/// without `WS_MAXIMIZE`). Such a placement is a maximize, not a new normal size.
#[cfg(any(windows, test))]
fn fills_work_area(rect: WindowRect, work: WindowRect) -> bool {
    if rect.w < work.w - 2 || rect.h < work.h - 2 {
        return false;
    }
    // A maximized window's outer rectangle sticks out above and left of the
    // work area by the frame border. A normal Snap to the work area starts at
    // (or inside) the work area's top-left corner.
    if rect.x < work.x || rect.y < work.y {
        return false;
    }
    let area = work.w as i64 * work.h as i64;
    area > 0 && intersection_area(rect, work) * 100 >= area * 95
}

/// Fits a saved placement onto the monitors that are attached now.
///
/// A placement on a monitor that is still there keeps its position. A size
/// larger than the work area is cut down to that work area, and a window that
/// would sit (partly) off-screen is moved back inside it. When the saved
/// monitor is gone the window goes to the primary monitor, so it never opens
/// somewhere the user cannot reach it.
#[cfg(any(windows, test))]
fn fit_placement(saved: &WindowGeometry, monitors: &[MonitorBox]) -> WindowGeometry {
    let (width, height) = initial_client_size(Some(saved));
    let fallback = monitors
        .iter()
        .find(|m| m.primary)
        .or_else(|| monitors.first());
    let Some(fallback) = fallback else {
        return WindowGeometry {
            x: saved.x,
            y: saved.y,
            width,
            height,
            maximized: saved.maximized,
        };
    };
    let (sx, sy) = match (saved.x, saved.y) {
        (Some(x), Some(y)) => (x, y),
        _ => (fallback.work.x, fallback.work.y),
    };
    let wanted = WindowRect {
        x: sx,
        y: sy,
        w: width as i32,
        h: height as i32,
    };
    let best = monitors
        .iter()
        .max_by_key(|m| intersection_area(wanted, m.bounds))
        .copied();
    let target = match best {
        Some(m) if intersection_area(wanted, m.bounds) > 0 => m,
        _ => *fallback,
    };
    let width = (width as i32)
        .min(target.work.w.max(MIN_CLIENT_W as i32))
        .max(MIN_CLIENT_W as i32);
    let height = (height as i32)
        .min(target.work.h.max(MIN_CLIENT_H as i32))
        .max(MIN_CLIENT_H as i32);
    let max_x = (target.work.x + target.work.w - width).max(target.work.x);
    let max_y = (target.work.y + target.work.h - height).max(target.work.y);
    let x = sx.clamp(target.work.x, max_x);
    let y = sy.clamp(target.work.y, max_y);
    WindowGeometry {
        x: Some(x),
        y: Some(y),
        width: width as u32,
        height: height as u32,
        maximized: saved.maximized,
    }
}

/// One log line with the window style, rectangles, DPI and placement.
#[cfg(any(windows, test))]
struct WindowTrace {
    style: u32,
    ex_style: u32,
    outer: WindowRect,
    client: WindowRect,
    monitor: WindowRect,
    work: WindowRect,
    dpi_window: u32,
    dpi_monitor: u32,
    dpi_scale: f32,
    placement: &'static str,
    maximized: bool,
}

#[cfg(any(windows, test))]
fn dpi_label(dpi: u32) -> String {
    if dpi == 0 {
        "unknown".to_string()
    } else {
        format!("{}({}%)", dpi, ((dpi as f64) * 100.0 / 96.0).round() as u32)
    }
}

#[cfg(any(windows, test))]
fn format_window_trace(t: &WindowTrace) -> String {
    let caption = (t.style & WS_CAPTION) == WS_CAPTION;
    let client_matches_monitor = t.client.w == t.monitor.w && t.client.h == t.monitor.h;
    let fullscreen_like = t.style & WS_POPUP != 0
        && !caption
        && client_matches_monitor
        && t.outer.w >= t.monitor.w
        && t.outer.h >= t.monitor.h;
    format!(
        "style=0x{:08X} ex=0x{:08X} popup={} caption={} thickframe={} maximizebox={} minimizebox={} sysmenu={} outer=({}, {}) {}x{} client={}x{} monitor=({}, {}) {}x{} work=({}, {}) {}x{} exact_monitor_rect={} client_matches_monitor={} dpi_window={} dpi_monitor={} dpi_scale={:.2} placement={} maximized={} fullscreen_like={}",
        t.style,
        t.ex_style,
        t.style & WS_POPUP != 0,
        caption,
        t.style & WS_THICKFRAME != 0,
        t.style & WS_MAXIMIZEBOX != 0,
        t.style & WS_MINIMIZEBOX != 0,
        t.style & WS_SYSMENU != 0,
        t.outer.x,
        t.outer.y,
        t.outer.w,
        t.outer.h,
        t.client.w,
        t.client.h,
        t.monitor.x,
        t.monitor.y,
        t.monitor.w,
        t.monitor.h,
        t.work.x,
        t.work.y,
        t.work.w,
        t.work.h,
        t.outer.x == t.monitor.x
            && t.outer.y == t.monitor.y
            && t.outer.w == t.monitor.w
            && t.outer.h == t.monitor.h,
        client_matches_monitor,
        dpi_label(t.dpi_window),
        dpi_label(t.dpi_monitor),
        t.dpi_scale,
        t.placement,
        t.maximized,
        fullscreen_like
    )
}

#[cfg(windows)]
mod native {
    use super::*;
    use crate::titlebar::{Button, HitZone};
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT, TRUE};
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, ScreenToClient, HDC, HMONITOR,
        MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetWindowLongW, GetWindowPlacement, GetWindowRect, IsIconic, IsZoomed,
        PostMessageW, SetWindowPlacement, SetWindowPos, ShowWindow, GWL_EXSTYLE, GWL_STYLE, HTBOTTOM,
        HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTCLOSE, HTLEFT, HTMAXBUTTON,
        HTMINBUTTON, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, MINMAXINFO, NCCALCSIZE_PARAMS,
        SWP_FRAMECHANGED, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SW_SHOW, SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED, SW_MAXIMIZE, SW_RESTORE, WA_INACTIVE,
        WINDOWPLACEMENT, WINDOWPOS, WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED, WM_ENTERSIZEMOVE,
        WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_GETMINMAXINFO, WM_MOUSEMOVE, WM_NCCALCSIZE,
        WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE,
        WM_NCMOUSEMOVE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, WS_MAXIMIZE, WS_MINIMIZE,
    };

    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    /// Startup placement that was asked for, plus the creation rectangle of the
    /// window. A third-party window manager can push a newly shown window that
    /// started below the taskbar back to its creation size; the guard detects
    /// that exact shape and re-applies the wanted placement once it settles.
    #[derive(Clone, Copy)]
    struct StartupPlacement {
        desired: WindowRect,
        maximized: bool,
        creation_w: i32,
        creation_h: i32,
        creation_x: i32,
        revealed_at: Option<Instant>,
        last_seen: Option<(WindowRect, bool)>,
        last_change: Instant,
    }

    static STARTUP_PLACEMENT: Mutex<Option<StartupPlacement>> = Mutex::new(None);
    /// Last real normal (not maximized) outer rectangle. A Snap to the top edge
    /// can land as a full work-area normal window; this keeps the restore size.
    static RESTORE_BOUNDS: Mutex<Option<WindowRect>> = Mutex::new(None);
    static STARTUP_GUARD_ACTIVE: AtomicBool = AtomicBool::new(false);
    static ENFORCING_PLACEMENT: AtomicBool = AtomicBool::new(false);
    static SYNC_POSTED: AtomicBool = AtomicBool::new(false);
    static MOVE_ACTIVE: AtomicBool = AtomicBool::new(false);
    static PRE_MOVE_BOUNDS: Mutex<Option<WindowRect>> = Mutex::new(None);
    static MOVE_ENDED: Mutex<Option<Instant>> = Mutex::new(None);
    const WM_SYNC_PLACEMENT: u32 = WM_APP + 1;
    const MOVE_SNAP_GRACE: Duration = Duration::from_secs(2);
    const STARTUP_STABLE: Duration = Duration::from_millis(250);
    const STARTUP_TIMEOUT: Duration = Duration::from_secs(8);

    pub fn hwnd() -> HWND {
        crate::find_miniquad_hwnd()
    }

    fn zero_rect() -> RECT {
        RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        }
    }

    fn rect_box(rect: RECT) -> WindowRect {
        WindowRect {
            x: rect.left,
            y: rect.top,
            w: rect.right - rect.left,
            h: rect.bottom - rect.top,
        }
    }

    fn rect_from_box(rect: WindowRect) -> RECT {
        RECT {
            left: rect.x,
            top: rect.y,
            right: rect.x + rect.w,
            bottom: rect.y + rect.h,
        }
    }

    unsafe fn monitor_work(handle: HWND) -> Option<WindowRect> {
        let monitor = MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() {
            return None;
        }
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        Some(rect_box(info.rcWork))
    }

    fn tracked_normal() -> Option<WindowRect> {
        RESTORE_BOUNDS.lock().ok().and_then(|slot| *slot)
    }

    fn log_normal_rect(prefix: &str, rect: WindowRect) {
        let _ = crate::report::log_event(&format!(
            "{}: normal=({}, {}) {}x{}",
            prefix, rect.x, rect.y, rect.w, rect.h
        ));
    }

    /// Keeps the restore bounds and treats a normal window that fills the work
    /// area (Snap to the top edge) as a maximize. Windows normally sets
    /// `WS_MAXIMIZE`, but Snap here can resize the window in the normal state;
    /// without this the work-area size replaces the restore bounds and is saved
    /// as the next startup size.
    /// Queues a placement sync after the current window operation completes.
    /// A restore sends `WM_WINDOWPOSCHANGED` while the window still has its
    /// maximized rectangle; syncing there would see a normal window that fills
    /// the work area and promote it straight back to maximized.
    fn queue_sync_placement(handle: HWND) {
        if !SYNC_POSTED.swap(true, Ordering::SeqCst) {
            unsafe {
                PostMessageW(handle, WM_SYNC_PLACEMENT, 0, 0);
            }
        }
    }

    unsafe fn sync_placement(handle: HWND) {
        if STARTUP_GUARD_ACTIVE.load(Ordering::Relaxed) || IsIconic(handle) != 0 {
            return;
        }
        if ENFORCING_PLACEMENT.swap(true, Ordering::SeqCst) {
            return;
        }
        let mut outer = zero_rect();
        if GetWindowRect(handle, &mut outer) != 0 {
            let current = rect_box(outer);
            if let Some(work) = monitor_work(handle) {
                if IsZoomed(handle) != 0 {
                    let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
                    wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
                    if GetWindowPlacement(handle, &mut wp) != 0 {
                        let normal = rect_box(wp.rcNormalPosition);
                        let valid = normal.w >= MIN_CLIENT_W as i32
                            && normal.h >= MIN_CLIENT_H as i32
                            && !fills_work_area(normal, work);
                        if valid {
                            if let Ok(mut slot) = RESTORE_BOUNDS.lock() {
                                *slot = Some(normal);
                            }
                        } else if let Some(tracked) = tracked_normal() {
                            if normal != tracked {
                                wp.rcNormalPosition = rect_from_box(tracked);
                                if SetWindowPlacement(handle, &wp) != 0 {
                                    log_normal_rect("window restore bounds repaired", tracked);
                                }
                            }
                        }
                    }
                } else if fills_work_area(current, work) {
                    if let Some(mut tracked) = tracked_normal() {
                        // A desktop drag to the top edge can end in a normal
                        // work-area window just after the mouse is released.
                        // Restore must go back to where that drag began.
                        if let Ok(mut ended) = MOVE_ENDED.lock() {
                            if ended.map_or(false, |at| at.elapsed() <= MOVE_SNAP_GRACE) {
                                if let Ok(pre) = PRE_MOVE_BOUNDS.lock() {
                                    if let Some(pre) = *pre {
                                        tracked = pre;
                                    }
                                }
                                *ended = None;
                            }
                        }
                        if let Ok(mut slot) = RESTORE_BOUNDS.lock() {
                            *slot = Some(tracked);
                        }
                        let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
                        wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
                        if GetWindowPlacement(handle, &mut wp) != 0 {
                            wp.rcNormalPosition = rect_from_box(tracked);
                            wp.showCmd = SW_SHOWMAXIMIZED as u32;
                            if SetWindowPlacement(handle, &wp) != 0 {
                                log_normal_rect("window snap promoted to maximized", tracked);
                            }
                        }
                    }
                } else if !MOVE_ACTIVE.load(Ordering::Relaxed) {
                    if let Ok(mut slot) = RESTORE_BOUNDS.lock() {
                        *slot = Some(current);
                    }
                }
            }
        }
        ENFORCING_PLACEMENT.store(false, Ordering::SeqCst);
    }

    fn collect_monitors() -> Vec<MonitorBox> {
        struct Data {
            list: Vec<MonitorBox>,
        }
        unsafe extern "system" fn each(
            monitor: HMONITOR,
            _hdc: HDC,
            _clip: *mut RECT,
            lparam: LPARAM,
        ) -> BOOL {
            let data = &mut *(lparam as *mut Data);
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(monitor, &mut info) != 0 {
                data.list.push(MonitorBox {
                    bounds: rect_box(info.rcMonitor),
                    work: rect_box(info.rcWork),
                    primary: (info.dwFlags & 1) != 0,
                });
            }
            TRUE
        }
        let mut data = Data { list: Vec::new() };
        unsafe {
            EnumDisplayMonitors(
                std::ptr::null_mut(),
                std::ptr::null(),
                Some(each),
                &mut data as *mut Data as LPARAM,
            );
        }
        data.list
    }

    fn caption_button(wparam: usize) -> Option<Button> {
        if wparam == HTMINBUTTON as usize {
            Some(Button::Minimize)
        } else if wparam == HTMAXBUTTON as usize {
            Some(Button::Maximize)
        } else if wparam == HTCLOSE as usize {
            Some(Button::Close)
        } else {
            None
        }
    }

    fn hit_code(zone: HitZone) -> isize {
        let code = match zone {
            HitZone::Client => HTCLIENT,
            HitZone::Caption => HTCAPTION,
            HitZone::Minimize => HTMINBUTTON,
            HitZone::Maximize => HTMAXBUTTON,
            HitZone::Close => HTCLOSE,
            HitZone::Left => HTLEFT,
            HitZone::Right => HTRIGHT,
            HitZone::Top => HTTOP,
            HitZone::Bottom => HTBOTTOM,
            HitZone::TopLeft => HTTOPLEFT,
            HitZone::TopRight => HTTOPRIGHT,
            HitZone::BottomLeft => HTBOTTOMLEFT,
            HitZone::BottomRight => HTBOTTOMRIGHT,
        };
        code as isize
    }

    /// Window procedure for the normal overlapped launcher window.
    ///
    /// The native caption is removed from the client calculation so the launcher
    /// can draw its own bar, but the style bits stay untouched. Caption hit-test
    /// codes are returned for the bar and its buttons, so the OS keeps handling
    /// dragging, double-click, the system menu, edge snapping and the resize
    /// borders.
    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        msg: u32,
        wparam: usize,
        lparam: isize,
        _id: usize,
        _data: usize,
    ) -> isize {
        use crate::titlebar::{activate, clear_pointer, pressed, set_hovered, set_pressed};
        match msg {
            WM_GETMINMAXINFO => {
                // Let the default fill the tracking limits first, then enforce the
                // layout floor so resizing and Snap cannot go under it.
                let result = DefSubclassProc(hwnd, msg, wparam, lparam);
                let info = &mut *(lparam as *mut MINMAXINFO);
                info.ptMinTrackSize = POINT {
                    x: MIN_CLIENT_W as i32,
                    y: MIN_CLIENT_H as i32,
                };
                result
            }
            WM_WINDOWPOSCHANGING => {
                let result = DefSubclassProc(hwnd, msg, wparam, lparam);
                let pos = &mut *(lparam as *mut WINDOWPOS);
                let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                let sizing = pos.flags & SWP_NOSIZE == 0;
                let excluded = pos.flags & SWP_HIDEWINDOW != 0
                    || style & (WS_MINIMIZE | WS_MAXIMIZE) != 0
                    || IsIconic(hwnd) != 0;
                if sizing && !excluded {
                    if pos.cx < MIN_CLIENT_W as i32 {
                        pos.cx = MIN_CLIENT_W as i32;
                    }
                    if pos.cy < MIN_CLIENT_H as i32 {
                        pos.cy = MIN_CLIENT_H as i32;
                    }
                }
                result
            }
            WM_WINDOWPOSCHANGED => {
                let result = DefSubclassProc(hwnd, msg, wparam, lparam);
                queue_sync_placement(hwnd);
                result
            }
            WM_SYNC_PLACEMENT => {
                SYNC_POSTED.store(false, Ordering::SeqCst);
                sync_placement(hwnd);
                0
            }
            WM_ENTERSIZEMOVE => {
                // Do not adopt the intermediate positions of a drag as the
                // restore bounds: a drag to the top edge ends in a Snap, and
                // Restore must bring the window back to where the drag began.
                MOVE_ACTIVE.store(true, Ordering::SeqCst);
                if let Ok(mut slot) = PRE_MOVE_BOUNDS.lock() {
                    *slot = tracked_normal();
                }
                if let Ok(mut ended) = MOVE_ENDED.lock() {
                    *ended = None;
                }
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            WM_EXITSIZEMOVE => {
                MOVE_ACTIVE.store(false, Ordering::SeqCst);
                if let Ok(mut ended) = MOVE_ENDED.lock() {
                    *ended = Some(Instant::now());
                }
                queue_sync_placement(hwnd);
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            WM_NCCALCSIZE if wparam != 0 => {
                // A restored window uses the full outer rectangle as its client;
                // a maximized window stops at the monitor work area so the taskbar
                // stays visible and no part of the bar falls off-screen.
                if IsZoomed(hwnd) != 0 {
                    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                    let mut info: MONITORINFO = std::mem::zeroed();
                    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                    if !monitor.is_null() && GetMonitorInfoW(monitor, &mut info) != 0 {
                        let params = &mut *(lparam as *mut NCCALCSIZE_PARAMS);
                        params.rgrc[0] = info.rcWork;
                    }
                }
                0
            }
            WM_ERASEBKGND => 1,
            WM_NCHITTEST => {
                if IsIconic(hwnd) != 0 {
                    return DefSubclassProc(hwnd, msg, wparam, lparam);
                }
                let mut client = zero_rect();
                if GetClientRect(hwnd, &mut client) == 0 {
                    return DefSubclassProc(hwnd, msg, wparam, lparam);
                }
                let screen_x = (lparam & 0xffff) as i16 as i32;
                let screen_y = ((lparam >> 16) & 0xffff) as i16 as i32;
                let mut point = POINT {
                    x: screen_x,
                    y: screen_y,
                };
                ScreenToClient(hwnd, &mut point);
                let zone = crate::titlebar::hit_zone(
                    (client.right - client.left) as f32,
                    (client.bottom - client.top) as f32,
                    IsZoomed(hwnd) != 0,
                    point.x as f32,
                    point.y as f32,
                );
                hit_code(zone)
            }
            WM_NCMOUSEMOVE => {
                let button = caption_button(wparam);
                set_hovered(button);
                if let Some(p) = pressed() {
                    if button != Some(p) {
                        set_pressed(None);
                    }
                }
                // Pass the move on to keep the native non-client path intact.
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            WM_NCMOUSELEAVE | WM_MOUSEMOVE => {
                clear_pointer();
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            WM_NCLBUTTONDOWN => {
                if let Some(button) = caption_button(wparam) {
                    set_hovered(Some(button));
                    set_pressed(Some(button));
                    // Keep DefWindowProc from starting its own caption button
                    // loop and drawing classic buttons over the launcher bar.
                    return 0;
                }
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            WM_NCLBUTTONDBLCLK => {
                if let Some(button) = caption_button(wparam) {
                    set_hovered(Some(button));
                    set_pressed(None);
                    return 0;
                }
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            WM_NCLBUTTONUP => {
                if let Some(button) = caption_button(wparam) {
                    let was_pressed = pressed();
                    set_pressed(None);
                    if was_pressed == Some(button) {
                        activate(button);
                    }
                    return 0;
                }
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            WM_CAPTURECHANGED => {
                set_pressed(None);
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            WM_ACTIVATE => {
                if (wparam & 0xffff) == WA_INACTIVE as usize {
                    clear_pointer();
                }
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            _ => DefSubclassProc(hwnd, msg, wparam, lparam),
        }
    }

    /// Dresses the window frame in the launcher's dark colours. The native
    /// caption is hidden, so this mainly colours the DWM border and keeps the
    /// rounded frame; older Windows ignores the colour attributes.
    fn style_window_frame(handle: HWND) {
        use crate::theme::{palette, ThemeMode};
        use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
        const DWMWA_USE_IMMERSIVE_DARK_MODE_OLD: u32 = 19;
        const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
        const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
        const DWMWA_BORDER_COLOR: u32 = 34;
        const DWMWA_CAPTION_COLOR: u32 = 35;
        const DWMWA_TEXT_COLOR: u32 = 36;
        const DWMWCP_ROUND: i32 = 2;
        let dark: i32 = if palette::mode() == ThemeMode::Dark { 1 } else { 0 };
        let corner = DWMWCP_ROUND;
        unsafe {
            let result = DwmSetWindowAttribute(
                handle,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const i32 as *const core::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            );
            if result < 0 {
                // Windows 10 1809-1909 uses the older attribute number.
                let _ = DwmSetWindowAttribute(
                    handle,
                    DWMWA_USE_IMMERSIVE_DARK_MODE_OLD,
                    &dark as *const i32 as *const core::ffi::c_void,
                    std::mem::size_of::<i32>() as u32,
                );
            }
            let _ = DwmSetWindowAttribute(
                handle,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const i32 as *const core::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            );
            // Windows 11 honours the colour attributes; Windows 10 keeps the
            // dark frame from the attribute above and ignores unknown ones.
            for (attr, value) in [
                (DWMWA_BORDER_COLOR, colorref_over(palette::active().line, palette::active().bg2)),
                (DWMWA_CAPTION_COLOR, colorref_over(palette::active().bg2, palette::active().bg2)),
                (DWMWA_TEXT_COLOR, colorref_over(palette::active().txt, palette::active().bg2)),
            ] {
                let _ = DwmSetWindowAttribute(
                    handle,
                    attr,
                    &value as *const u32 as *const core::ffi::c_void,
                    std::mem::size_of::<u32>() as u32,
                );
            }
        }
    }

    /// Re-applies the DWM frame colours after a theme switch.
    pub fn apply_theme_frame() {
        let handle = hwnd();
        if !handle.is_null() {
            style_window_frame(handle);
        }
    }

    pub fn hide_until_first_frame(handle: HWND) {
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;
        if !handle.is_null() {
            unsafe {
                ShowWindow(handle, SW_HIDE);
            }
        }
    }

    pub fn apply_startup_geometry(saved: Option<&WindowGeometry>) {
        let handle = hwnd();
        if handle.is_null() {
            return;
        }
        unsafe {
            let mut old_outer = zero_rect();
            let mut old_client = zero_rect();
            GetWindowRect(handle, &mut old_outer);
            GetClientRect(handle, &mut old_client);

            let _ = SetWindowSubclass(handle, Some(window_proc), 1, 0);
            style_window_frame(handle);
            // Let WM_NCCALCSIZE run once so the client covers the whole window
            // and the native caption disappears before the first frame.
            SetWindowPos(
                handle,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            let creation = rect_box(old_outer);
            let (x, y, w, h) = if let Some(saved) = saved {
                // The client is the window, so the saved placement is the outer
                // rectangle directly; fit it onto the monitors attached now.
                let fitted = fit_placement(saved, &collect_monitors());
                (
                    fitted.x.unwrap_or(0),
                    fitted.y.unwrap_or(0),
                    fitted.width as i32,
                    fitted.height as i32,
                )
            } else {
                // Keep the client size miniquad asked for and centre it where
                // the old framed window was.
                let w = (old_client.right - old_client.left).max(MIN_CLIENT_W as i32);
                let h = (old_client.bottom - old_client.top).max(MIN_CLIENT_H as i32);
                (
                    old_outer.left + (old_outer.right - old_outer.left - w) / 2,
                    old_outer.top + (old_outer.bottom - old_outer.top - h) / 2,
                    w,
                    h,
                )
            };
            STARTUP_GUARD_ACTIVE.store(true, Ordering::Relaxed);
            ENFORCING_PLACEMENT.store(false, Ordering::SeqCst);
            SYNC_POSTED.store(false, Ordering::SeqCst);
            MOVE_ACTIVE.store(false, Ordering::SeqCst);
            if let Ok(mut slot) = PRE_MOVE_BOUNDS.lock() {
                *slot = None;
            }
            if let Ok(mut ended) = MOVE_ENDED.lock() {
                *ended = None;
            }
            if let Ok(mut slot) = RESTORE_BOUNDS.lock() {
                *slot = Some(WindowRect { x, y, w, h });
            }
            SetWindowPos(
                handle,
                std::ptr::null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            if let Ok(mut slot) = STARTUP_PLACEMENT.lock() {
                *slot = Some(StartupPlacement {
                    desired: WindowRect { x, y, w, h },
                    maximized: saved.map(|s| s.maximized).unwrap_or(false),
                    creation_w: creation.w,
                    creation_h: creation.h,
                    creation_x: creation.x,
                    revealed_at: None,
                    last_seen: None,
                    last_change: Instant::now(),
                });
            }
        }
    }

    pub fn reveal_window(maximized: bool) {
        let handle = hwnd();
        if handle.is_null() {
            return;
        }
        unsafe {
            ShowWindow(
                handle,
                if maximized {
                    SW_SHOWMAXIMIZED
                } else {
                    SW_SHOW
                },
            );
        }
        if let Ok(mut slot) = STARTUP_PLACEMENT.lock() {
            if let Some(guard) = slot.as_mut() {
                guard.revealed_at = Some(Instant::now());
                guard.last_seen = None;
                guard.last_change = Instant::now();
            }
        }
    }

    unsafe fn maximized_covers_work(handle: HWND, outer: WindowRect) -> bool {
        let monitor = MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
            return true;
        }
        let work = rect_box(info.rcWork);
        outer.x <= work.x
            && outer.y <= work.y
            && outer.x + outer.w >= work.x + work.w
            && outer.y + outer.h >= work.y + work.h
    }

    /// Watches the window for a short while after it is revealed. Returns true
    /// only while a transient placement is being corrected, so the tracker does
    /// not save that geometry. A window manager that reacts to the hidden
    /// window's creation rectangle gets corrected once its move has settled;
    /// a user move, maximize or restore ends the guard at once.
    pub fn maintain_startup_placement() -> bool {
        let handle = hwnd();
        let mut slot = match STARTUP_PLACEMENT.lock() {
            Ok(slot) => slot,
            Err(_) => {
                STARTUP_GUARD_ACTIVE.store(false, Ordering::Relaxed);
                return false;
            }
        };
        let Some(guard) = slot.as_mut() else {
            STARTUP_GUARD_ACTIVE.store(false, Ordering::Relaxed);
            return false;
        };
        let Some(revealed) = guard.revealed_at else {
            return true;
        };
        let now = Instant::now();
        if now.duration_since(revealed) > STARTUP_TIMEOUT {
            *slot = None;
            STARTUP_GUARD_ACTIVE.store(false, Ordering::Relaxed);
            return false;
        }
        unsafe {
            if IsIconic(handle) != 0 {
                *slot = None;
                STARTUP_GUARD_ACTIVE.store(false, Ordering::Relaxed);
                return false;
            }
            let mut outer = zero_rect();
            if GetWindowRect(handle, &mut outer) == 0 {
                return true;
            }
            let current = rect_box(outer);
            let zoomed = IsZoomed(handle) != 0;
            if guard.maximized {
                if !zoomed {
                    // Back to a normal window: the user restored it.
                    *slot = None;
                    STARTUP_GUARD_ACTIVE.store(false, Ordering::Relaxed);
                    sync_placement(handle);
                    return false;
                }
                if maximized_covers_work(handle, current) {
                    guard.last_seen = None;
                    STARTUP_GUARD_ACTIVE.store(false, Ordering::Relaxed);
                    sync_placement(handle);
                    return false;
                }
                if guard.last_seen != Some((current, zoomed)) {
                    guard.last_seen = Some((current, zoomed));
                    guard.last_change = now;
                    return true;
                }
                if now.duration_since(guard.last_change) >= STARTUP_STABLE {
                    let _ = crate::report::log_event("window startup maximize restored");
                    ShowWindow(handle, SW_RESTORE);
                    ShowWindow(handle, SW_MAXIMIZE);
                    guard.last_seen = None;
                }
                return true;
            }
            if zoomed {
                // Maximized by the user: keep it and let the tracker save it.
                *slot = None;
                STARTUP_GUARD_ACTIVE.store(false, Ordering::Relaxed);
                sync_placement(handle);
                return false;
            }
            if current == guard.desired {
                guard.last_seen = None;
                STARTUP_GUARD_ACTIVE.store(false, Ordering::Relaxed);
                sync_placement(handle);
                return false;
            }
            let creation_like = current.w == guard.creation_w
                && current.h == guard.creation_h
                && current.x == guard.creation_x;
            if !creation_like {
                // Moved by the user: stop guarding and let the tracker save it.
                *slot = None;
                STARTUP_GUARD_ACTIVE.store(false, Ordering::Relaxed);
                sync_placement(handle);
                return false;
            }
            if guard.last_seen != Some((current, zoomed)) {
                guard.last_seen = Some((current, zoomed));
                guard.last_change = now;
                return true;
            }
            if now.duration_since(guard.last_change) >= STARTUP_STABLE {
                let d = guard.desired;
                let _ = crate::report::log_event(&format!(
                    "window startup placement restored: outer=({}, {}) {}x{}",
                    d.x, d.y, d.w, d.h
                ));
                SetWindowPos(
                    handle,
                    std::ptr::null_mut(),
                    d.x,
                    d.y,
                    d.w,
                    d.h,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                guard.last_seen = None;
            }
            true
        }
    }

    fn placement_name(handle: HWND) -> &'static str {
        unsafe {
            if IsIconic(handle) != 0 {
                "minimized"
            } else if IsZoomed(handle) != 0 {
                "maximized"
            } else {
                "normal"
            }
        }
    }

    pub fn current_geometry(fallback: Option<&WindowGeometry>) -> Option<WindowGeometry> {
        let _ = fallback;
        let handle = hwnd();
        if handle.is_null() {
            return None;
        }
        unsafe {
            let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
            wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            if GetWindowPlacement(handle, &mut wp) == 0 {
                return None;
            }
            let normal = tracked_normal().unwrap_or_else(|| rect_box(wp.rcNormalPosition));
            // The client covers the whole restored window, so the normal
            // rectangle is the size and position to remember directly.
            let width = normal.w.max(MIN_CLIENT_W as i32) as u32;
            let height = normal.h.max(MIN_CLIENT_H as i32) as u32;
            // WPF_RESTORETOMAXIMIZED: the window was maximized before it was
            // minimized, so it must come back maximized.
            let restore_to_max = wp.flags & 0x0002 != 0;
            let maximized = wp.showCmd == SW_SHOWMAXIMIZED as u32
                || (wp.showCmd == SW_SHOWMINIMIZED as u32 && restore_to_max);
            Some(WindowGeometry {
                x: Some(normal.x),
                y: Some(normal.y),
                width,
                height,
                maximized,
            })
        }
    }

    pub fn window_trace() -> Option<WindowTrace> {
        let handle = hwnd();
        if handle.is_null() {
            return None;
        }
        unsafe {
            let mut client = zero_rect();
            let mut outer = zero_rect();
            if GetClientRect(handle, &mut client) == 0 || GetWindowRect(handle, &mut outer) == 0 {
                return None;
            }
            let monitor = MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST);
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return None;
            }
            let mut dx = 0u32;
            let mut dy = 0u32;
            let dpi_monitor =
                if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) >= 0 {
                    dx
                } else {
                    0
                };
            let mut client_box = rect_box(client);
            client_box.x = 0;
            client_box.y = 0;
            Some(WindowTrace {
                style: GetWindowLongW(handle, GWL_STYLE) as u32,
                ex_style: GetWindowLongW(handle, GWL_EXSTYLE) as u32,
                outer: rect_box(outer),
                client: client_box,
                monitor: rect_box(info.rcMonitor),
                work: rect_box(info.rcWork),
                dpi_window: GetDpiForWindow(handle),
                dpi_monitor,
                dpi_scale: screen_dpi_scale(),
                placement: placement_name(handle),
                maximized: IsZoomed(handle) != 0,
            })
        }
    }
}

/// X11 minimum-size hint so the window manager keeps the layout floor when the
/// user drags an edge or a corner. Loaded through libX11 at runtime, because
/// miniquad also loads X11 lazily and exposes no hint API. Wayland has no
/// public xdg_toplevel handle in miniquad; there the per-frame clamp below
/// keeps the window at or above the floor.
#[cfg(target_os = "linux")]
mod linux_hints {
    use super::{MIN_CLIENT_H, MIN_CLIENT_W};
    use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void, CStr, CString};
    use std::mem::zeroed;
    use std::ptr::{null, null_mut};
    use std::sync::OnceLock;

    type Display = c_void;
    type Window = c_ulong;

    #[repr(C)]
    struct XSizeHints {
        flags: c_long,
        x: c_int,
        y: c_int,
        width: c_int,
        height: c_int,
        min_width: c_int,
        min_height: c_int,
        max_width: c_int,
        max_height: c_int,
        width_inc: c_int,
        height_inc: c_int,
        min_aspect_x: c_int,
        min_aspect_y: c_int,
        max_aspect_x: c_int,
        max_aspect_y: c_int,
        base_width: c_int,
        base_height: c_int,
        win_gravity: c_int,
    }
    const PMIN_SIZE: c_long = 1 << 4;
    const RTLD_LAZY: c_int = 1;

    #[link(name = "dl")]
    extern "C" {
        fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }

    struct Xlib {
        open_display: unsafe extern "C" fn(*const c_char) -> *mut Display,
        close_display: unsafe extern "C" fn(*mut Display) -> c_int,
        default_root_window: unsafe extern "C" fn(*mut Display) -> Window,
        query_tree: unsafe extern "C" fn(
            *mut Display,
            Window,
            *mut Window,
            *mut Window,
            *mut *mut Window,
            *mut c_uint,
        ) -> c_int,
        fetch_name: unsafe extern "C" fn(*mut Display, Window, *mut *mut c_char) -> c_int,
        free: unsafe extern "C" fn(*mut c_void) -> c_int,
        get_wm_normal_hints:
            unsafe extern "C" fn(*mut Display, Window, *mut XSizeHints, *mut c_long) -> c_int,
        set_wm_normal_hints: unsafe extern "C" fn(*mut Display, Window, *mut XSizeHints),
        flush: unsafe extern "C" fn(*mut Display) -> c_int,
    }

    fn load_xlib() -> Option<Xlib> {
        unsafe {
            let handle = ["libX11.so.6", "libX11.so"]
                .iter()
                .find_map(|name| {
                    let c_name = CString::new(*name).ok()?;
                    let handle = dlopen(c_name.as_ptr(), RTLD_LAZY);
                    (!handle.is_null()).then_some(handle)
                })?;
            let sym = |name: &str| -> Option<*mut c_void> {
                let c_name = CString::new(name).ok()?;
                let ptr = dlsym(handle, c_name.as_ptr());
                (!ptr.is_null()).then_some(ptr)
            };
            macro_rules! load {
                ($name:literal, $ty:ty) => {{
                    let ptr = sym($name)?;
                    std::mem::transmute::<*mut c_void, $ty>(ptr)
                }};
            }
            Some(Xlib {
                open_display: load!("XOpenDisplay", unsafe extern "C" fn(*const c_char) -> *mut Display),
                close_display: load!("XCloseDisplay", unsafe extern "C" fn(*mut Display) -> c_int),
                default_root_window:
                    load!("XDefaultRootWindow", unsafe extern "C" fn(*mut Display) -> Window),
                query_tree: load!("XQueryTree", unsafe extern "C" fn(*mut Display, Window, *mut Window, *mut Window, *mut *mut Window, *mut c_uint) -> c_int),
                fetch_name: load!("XFetchName", unsafe extern "C" fn(*mut Display, Window, *mut *mut c_char) -> c_int),
                free: load!("XFree", unsafe extern "C" fn(*mut c_void) -> c_int),
                get_wm_normal_hints: load!("XGetWMNormalHints", unsafe extern "C" fn(*mut Display, Window, *mut XSizeHints, *mut c_long) -> c_int),
                set_wm_normal_hints: load!("XSetWMNormalHints", unsafe extern "C" fn(*mut Display, Window, *mut XSizeHints)),
                flush: load!("XFlush", unsafe extern "C" fn(*mut Display) -> c_int),
            })
        }
    }

    unsafe fn find_window(
        x: &Xlib,
        display: *mut Display,
        window: Window,
        title: &[u8],
        depth: u32,
    ) -> Option<Window> {
        if depth > 5 {
            return None;
        }
        let mut name: *mut c_char = null_mut();
        if (x.fetch_name)(display, window, &mut name) != 0 && !name.is_null() {
            let same = CStr::from_ptr(name).to_bytes() == title;
            (x.free)(name as *mut c_void);
            if same {
                return Some(window);
            }
        }
        let mut root: Window = 0;
        let mut parent: Window = 0;
        let mut children: *mut Window = null_mut();
        let mut count: c_uint = 0;
        if (x.query_tree)(display, window, &mut root, &mut parent, &mut children, &mut count) == 0 {
            return None;
        }
        let mut found = None;
        if !children.is_null() {
            for index in 0..count as usize {
                let child = *children.add(index);
                if let Some(hit) = find_window(x, display, child, title, depth + 1) {
                    found = Some(hit);
                    break;
                }
            }
            (x.free)(children as *mut c_void);
        }
        found
    }

    pub fn apply_min_size_hints() {
        static XLIB: OnceLock<Option<Xlib>> = OnceLock::new();
        let Some(x) = XLIB.get_or_init(load_xlib).as_ref() else {
            return;
        };
        unsafe {
            let display = (x.open_display)(null());
            if display.is_null() {
                return;
            }
            let root = (x.default_root_window)(display);
            let title = crate::WINDOW_TITLE.as_bytes();
            if let Some(window) = find_window(x, display, root, title, 0) {
                let mut hints: XSizeHints = zeroed();
                let mut supplied: c_long = 0;
                let _ = (x.get_wm_normal_hints)(display, window, &mut hints, &mut supplied);
                hints.flags |= PMIN_SIZE;
                hints.min_width = MIN_CLIENT_W as c_int;
                hints.min_height = MIN_CLIENT_H as c_int;
                (x.set_wm_normal_hints)(display, window, &mut hints);
                let _ = (x.flush)(display);
            }
            let _ = (x.close_display)(display);
        }
    }
}

/// Re-applies the native frame colours after the user switches theme.
pub fn apply_theme_frame() {
    #[cfg(windows)]
    {
        native::apply_theme_frame();
    }
}

/// Hides the window while the first frame is drawn, so no white flash shows.
#[cfg(windows)]
pub fn hide_until_first_frame(hwnd: windows_sys::Win32::Foundation::HWND) {
    native::hide_until_first_frame(hwnd);
}

/// Puts the window at its saved position and size before it is shown.
///
/// On Windows the placement is checked against the monitors attached now. On
/// other systems the size is already applied by the window config and the
/// position is requested when it is non-negative and the window manager allows
/// it (Wayland compositors decide placement themselves).
pub fn apply_startup_geometry(saved: Option<&WindowGeometry>) {
    #[cfg(windows)]
    {
        native::apply_startup_geometry(saved);
    }
    #[cfg(not(windows))]
    {
        if let Some(saved) = saved {
            if let (Some(x), Some(y)) = (saved.x, saved.y) {
                if x >= 0 && y >= 0 {
                    macroquad::miniquad::window::set_window_position(x as u32, y as u32);
                }
            }
        }
        #[cfg(target_os = "linux")]
        linux_hints::apply_min_size_hints();
    }
}

/// Shows the window after the first frame; a saved maximized window comes back
/// maximized without ever passing through a borderless or fullscreen state.
pub fn reveal_window(maximized: bool) {
    #[cfg(windows)]
    {
        native::reveal_window(maximized);
    }
    #[cfg(not(windows))]
    {
        let _ = maximized;
    }
}

/// Returns true while the startup placement guard is still settling. On other
/// systems there is nothing to guard.
pub fn maintain_startup_placement() -> bool {
    #[cfg(windows)]
    {
        native::maintain_startup_placement()
    }
    #[cfg(not(windows))]
    {
        // Window managers that ignore minimum-size hints (some Wayland
        // compositors) still must not shrink the layout below its floor.
        let width = screen_width() as u32;
        let height = screen_height() as u32;
        if width > 0 && height > 0 && (width < MIN_CLIENT_W || height < MIN_CLIENT_H) {
            macroquad::miniquad::window::set_window_size(
                width.max(MIN_CLIENT_W),
                height.max(MIN_CLIENT_H),
            );
        }
        false
    }
}

/// Current window placement. On Windows this uses the normal placement, also
/// while minimized or maximized, so the restored size and position stay
/// available. On Linux the X11 backend reports the window position and the
/// client size; Wayland compositors leave the position to the compositor, so
/// the last known position (if any) is kept.
fn current_geometry(fallback: Option<&WindowGeometry>) -> Option<WindowGeometry> {
    #[cfg(windows)]
    {
        native::current_geometry(fallback)
    }
    #[cfg(not(windows))]
    {
        let width = screen_width().round();
        let height = screen_height().round();
        if !(width.is_finite() && height.is_finite()) || width < 1.0 || height < 1.0 {
            return None;
        }
        let mut x = fallback.and_then(|g| g.x);
        let mut y = fallback.and_then(|g| g.y);
        #[cfg(target_os = "linux")]
        {
            let (px, py) = macroquad::miniquad::window::get_window_position();
            // Wayland has no client-side position and leaves this at (0, 0).
            if px > 0 || py > 0 {
                x = Some(px.min(i32::MAX as u32) as i32);
                y = Some(py.min(i32::MAX as u32) as i32);
            }
        }
        Some(WindowGeometry {
            x,
            y,
            width: width as u32,
            height: height as u32,
            // miniquad does not expose the window-manager maximized state.
            maximized: fallback.map(|g| g.maximized).unwrap_or(false),
        })
    }
}

/// Writes one window trace line to the launcher log on Windows.
pub fn log_window_trace(label: &str) {
    #[cfg(windows)]
    {
        if let Some(trace) = native::window_trace() {
            let _ =
                crate::report::log_event(&format!("{}: {}", label, format_window_trace(&trace)));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = label;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry(x: i32, y: i32, width: u32, height: u32, maximized: bool) -> WindowGeometry {
        WindowGeometry {
            x: Some(x),
            y: Some(y),
            width,
            height,
            maximized,
        }
    }

    fn monitor(x: i32, y: i32, w: i32, h: i32, taskbar: i32, primary: bool) -> MonitorBox {
        MonitorBox {
            bounds: WindowRect { x, y, w, h },
            work: WindowRect {
                x,
                y,
                w,
                h: h - taskbar,
            },
            primary,
        }
    }

    #[test]
    fn initial_size_defaults_and_clamps() {
        assert_eq!(initial_client_size(None), (1280, 760));
        let small = geometry(0, 0, 300, 200, false);
        assert_eq!(initial_client_size(Some(&small)), (1024, 640));
        let huge = geometry(0, 0, 50000, 50000, false);
        assert_eq!(initial_client_size(Some(&huge)), (8192, 8192));
        let normal = geometry(0, 0, 1600, 900, false);
        assert_eq!(initial_client_size(Some(&normal)), (1600, 900));
    }

    #[test]
    fn a_placement_on_an_existing_monitor_keeps_its_position() {
        let monitors = [
            monitor(0, 0, 3440, 1440, 48, true),
            monitor(-1920, 0, 1920, 1080, 40, false),
        ];
        let saved = geometry(400, 250, 1400, 860, false);
        let fitted = fit_placement(&saved, &monitors);
        assert_eq!(fitted, saved);
    }

    #[test]
    fn a_window_off_screen_comes_back_onto_its_monitor() {
        let monitors = [monitor(0, 0, 3440, 1440, 48, true)];
        let saved = geometry(5000, 4000, 1280, 760, false);
        let fitted = fit_placement(&saved, &monitors);
        let x = fitted.x.unwrap();
        let y = fitted.y.unwrap();
        assert!(x >= 0 && x + fitted.width as i32 <= 3440, "x={x}");
        assert!(y >= 0 && y + fitted.height as i32 <= 1392, "y={y}");
    }

    #[test]
    fn a_window_from_a_missing_monitor_moves_to_primary() {
        let monitors = [monitor(0, 0, 3440, 1440, 48, true)];
        // Saved on a monitor that was to the left and is no longer attached.
        let saved = geometry(-1500, 200, 1280, 760, false);
        let fitted = fit_placement(&saved, &monitors);
        assert_eq!(fitted.x, Some(0));
        assert_eq!(fitted.y, Some(200));
    }

    #[test]
    fn a_size_larger_than_the_work_area_is_cut_down() {
        let monitors = [monitor(0, 0, 1920, 1080, 40, true)];
        let saved = geometry(0, 0, 2400, 1300, false);
        let fitted = fit_placement(&saved, &monitors);
        assert_eq!(fitted.width, 1920);
        assert_eq!(fitted.height, 1040);
    }

    #[test]
    fn maximized_state_is_kept_when_fitting() {
        let monitors = [monitor(0, 0, 3440, 1440, 48, true)];
        let saved = geometry(100, 100, 1600, 900, true);
        let fitted = fit_placement(&saved, &monitors);
        assert!(fitted.maximized);
        assert_eq!(fitted.width, 1600);
        assert_eq!(fitted.height, 900);
    }

    #[test]
    fn a_missing_position_starts_at_the_primary_work_area() {
        let monitors = [monitor(0, 0, 3440, 1440, 48, true)];
        let saved = WindowGeometry {
            x: None,
            y: None,
            width: 1280,
            height: 760,
            maximized: false,
        };
        let fitted = fit_placement(&saved, &monitors);
        assert_eq!(fitted.x, Some(0));
        assert_eq!(fitted.y, Some(0));
    }

    #[test]
    fn a_snap_to_the_work_area_counts_as_maximized_like() {
        let work = WindowRect {
            x: 0,
            y: 0,
            w: 3440,
            h: 1410,
        };
        assert!(fills_work_area(
            WindowRect {
                x: 0,
                y: 0,
                w: 3440,
                h: 1410,
            },
            work
        ));
        // The Snap animation on this PC can land slightly shifted.
        assert!(fills_work_area(
            WindowRect {
                x: 75,
                y: 0,
                w: 3440,
                h: 1410,
            },
            work
        ));
        assert!(!fills_work_area(
            WindowRect {
                x: 400,
                y: 250,
                w: 1280,
                h: 760,
            },
            work
        ));
        // The maximized outer rectangle includes the frame border and must not
        // count as a Snap while a restore is still moving the window.
        assert!(!fills_work_area(
            WindowRect {
                x: -8,
                y: -8,
                w: 3456,
                h: 1426,
            },
            work
        ));
        assert!(!fills_work_area(
            WindowRect {
                x: 0,
                y: 0,
                w: 1720,
                h: 1410,
            },
            work
        ));
    }

    #[test]
    fn a_placement_is_reported_only_after_it_stays_put() {
        let mut settle = PlacementSettle::new(None);
        let first = geometry(100, 100, 1280, 760, false);
        let moved = geometry(300, 180, 1500, 880, false);
        // First sighting starts the timer, nothing is reported yet.
        assert_eq!(settle.settle(Some(first.clone()), 10.0), None);
        assert_eq!(settle.settle(Some(first.clone()), 10.2), None);
        // Still moving: the timer restarts.
        assert_eq!(settle.settle(Some(moved.clone()), 10.3), None);
        assert_eq!(settle.settle(Some(moved.clone()), 10.5), None);
        // Stable for the debounce window: report it once.
        assert_eq!(settle.settle(Some(moved.clone()), 10.75), Some(moved.clone()));
        assert_eq!(settle.settle(Some(moved.clone()), 11.0), None);
        // No window (minimized without geometry) reports nothing.
        assert_eq!(settle.settle(None, 12.0), None);
        assert_eq!(settle.last(), Some(&moved));
    }

    #[test]
    fn caption_colours_follow_the_theme_palette() {
        use crate::theme::palette;
        let dark = palette::DARK;
        assert_eq!(colorref_over(dark.bg2, dark.bg2), 0x000c_1013);
        assert_eq!(colorref_over(dark.txt, dark.bg2), 0x00dd_e9f2);
        assert_eq!(colorref_over(dark.line, dark.bg2), 0x001f_2327);
        let light = palette::LIGHT;
        assert_eq!(colorref_over(light.bg2, light.bg2), 0x00f3_f9fb);
        assert_eq!(colorref_over(light.txt, light.bg2), 0x0015_1d23);
        assert_eq!(colorref_over(light.line, light.bg2), 0x00d8_dfe2);
    }

    #[test]
    fn the_trace_shows_a_native_window_and_no_fullscreen() {
        let native = WindowTrace {
            style: 0x16CF_0000,
            ex_style: 0x0004_0110,
            outer: WindowRect {
                x: 100,
                y: 100,
                w: 1312,
                h: 799,
            },
            client: WindowRect {
                x: 0,
                y: 0,
                w: 1280,
                h: 760,
            },
            monitor: WindowRect {
                x: 0,
                y: 0,
                w: 3440,
                h: 1440,
            },
            work: WindowRect {
                x: 0,
                y: 0,
                w: 3440,
                h: 1392,
            },
            dpi_window: 96,
            dpi_monitor: 144,
            dpi_scale: 1.0,
            placement: "normal",
            maximized: false,
        };
        let line = format_window_trace(&native);
        assert!(line.contains("popup=false"), "{line}");
        assert!(line.contains("caption=true"), "{line}");
        assert!(line.contains("thickframe=true"), "{line}");
        assert!(line.contains("maximizebox=true"), "{line}");
        assert!(line.contains("minimizebox=true"), "{line}");
        assert!(line.contains("sysmenu=true"), "{line}");
        assert!(line.contains("dpi_window=96(100%)"), "{line}");
        assert!(line.contains("dpi_monitor=144(150%)"), "{line}");
        assert!(line.contains("placement=normal"), "{line}");
        assert!(line.contains("maximized=false"), "{line}");
        assert!(line.contains("fullscreen_like=false"), "{line}");
        assert!(line.contains("exact_monitor_rect=false"), "{line}");
    }

    #[test]
    fn the_trace_flags_a_borderless_monitor_sized_window() {
        let borderless = WindowTrace {
            style: 0x9408_0000,
            ex_style: 0x0004_0110,
            outer: WindowRect {
                x: 0,
                y: 0,
                w: 3440,
                h: 1440,
            },
            client: WindowRect {
                x: 0,
                y: 0,
                w: 3440,
                h: 1440,
            },
            monitor: WindowRect {
                x: 0,
                y: 0,
                w: 3440,
                h: 1440,
            },
            work: WindowRect {
                x: 0,
                y: 0,
                w: 3440,
                h: 1440,
            },
            dpi_window: 96,
            dpi_monitor: 96,
            dpi_scale: 1.0,
            placement: "normal",
            maximized: false,
        };
        let line = format_window_trace(&borderless);
        assert!(line.contains("popup=true"), "{line}");
        assert!(line.contains("caption=false"), "{line}");
        assert!(line.contains("fullscreen_like=true"), "{line}");
    }
}
