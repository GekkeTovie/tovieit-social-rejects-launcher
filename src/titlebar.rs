//! Custom window title bar.
//!
//! On Windows the OS caption is removed and this bar is drawn instead: app name
//! and icon on the left, minimize / maximize / close on the right. The bar has
//! the same height and colours as the app's top bar.
//!
//! The app draws in a world where y=0 is the top of the bar. `set_camera` moves
//! the whole scene down by `HEIGHT` so the bar has room, and `inset()` tells the
//! UI how far the mouse is shifted.

use macroquad::miniquad::{window::set_mouse_cursor, CursorIcon};
use macroquad::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(windows)]
use std::sync::atomic::AtomicU32;
use std::sync::Mutex;

use crate::display_guard::{self, DisplayState, RestoreReport};
use crate::theme::palette;

/// Height of the bar in pixels; same as the app's top bar.
pub const HEIGHT: f32 = 66.0;

/// Space between the three buttons.
const BTN_W: f32 = 46.0;
const BTN_H: f32 = 30.0;
const BTN_GAP: f32 = 6.0;

/// Space between the window name and the first button.
const NAME_GAP: f32 = 10.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Button {
    Minimize,
    Maximize,
    Close,
}

pub struct TitleBar {
    /// Hot (`true`) state per button, used for the orange/red hover.
    hovered: Option<Button>,
    /// Where the last press on the bar happened, for our own double click.
    last_press: Option<(f64, f32, f32)>,
    /// Press position waiting for a move; the drag starts only after a move, so
    /// a double click never enters the system move loop.
    armed: Option<(f32, f32)>,
    icon: Option<Texture2D>,
}

impl Default for TitleBar {
    fn default() -> Self {
        Self::new()
    }
}

impl TitleBar {
    pub fn new() -> Self {
        Self {
            hovered: None,
            last_press: None,
            armed: None,
            icon: None,
        }
    }

    /// Loads the app icon once; a missing icon only hides the small square.
    pub fn load_icon(&mut self) {
        if self.icon.is_none() {
            let bytes: &[u8] = include_bytes!("../assets/launcher-icon-256.png");
            self.icon = Some(Texture2D::from_file_with_format(
                bytes,
                Some(ImageFormat::Png),
            ));
        }
    }

    /// Draws the bar and handles its mouse input. Call this first in the frame,
    /// before the app draws itself, and only while `enabled()`.
    pub fn draw(&mut self, fonts: &crate::theme::Fonts) {
        let sw = screen_width();
        let (mx, my) = mouse_position();

        // Bar background, a touch darker than the app surface.
        draw_rectangle(0.0, 0.0, sw, HEIGHT, palette::BG2);
        draw_rectangle(0.0, HEIGHT - 1.0, sw, 1.0, palette::LINE);

        // App icon and name, left.
        let pad = 18.0;
        let icon_s = 30.0;
        if let Some(tex) = self.icon_png() {
            draw_texture_ex(
                tex,
                pad,
                (HEIGHT - icon_s) * 0.5,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(icon_s, icon_s)),
                    ..Default::default()
                },
            );
        } else {
            draw_rounded(
                pad,
                (HEIGHT - icon_s) * 0.5,
                icon_s,
                icon_s,
                9.0,
                palette::ACCENT,
            );
        }
        // Buttons, right to left: close, maximize, minimize.
        let y = (HEIGHT - BTN_H) * 0.5;
        let min_x = buttons_left(sw);
        let max_x = min_x + BTN_W + BTN_GAP;
        let close_x = max_x + BTN_W + BTN_GAP;

        // The name, cut short so it never runs under the buttons.
        let name = "TovieIT | Social Rejects Launcher";
        let name_x = pad + icon_s + 12.0;
        let room = min_x - NAME_GAP - name_x;
        if let Some(shown) = fit_name(name, room, |text| fonts.measure(text, 13.5, true).width) {
            fonts.draw(
                &shown,
                name_x,
                HEIGHT * 0.5 + 5.0,
                13.5,
                palette::MUTED,
                true,
            );
        }

        let maximized = is_maximized();
        let over_close = point_in(mx, my, close_x, y, BTN_W, BTN_H);
        let over_max = point_in(mx, my, max_x, y, BTN_W, BTN_H);
        let over_min = point_in(mx, my, min_x, y, BTN_W, BTN_H);

        self.hovered = if over_close {
            Some(Button::Close)
        } else if over_max {
            Some(Button::Maximize)
        } else if over_min {
            Some(Button::Minimize)
        } else {
            None
        };

        let hover_bg = |b: Button| match b {
            Button::Close => with_alpha(palette::DESTRUCTIVE, 0.92),
            _ => with_alpha(palette::ACCENT, 0.26),
        };
        let glyph = |b: Button| {
            if b == Button::Close && self.hovered == Some(b) {
                WHITE
            } else if self.hovered == Some(b) {
                palette::ACCENT
            } else {
                palette::TXT
            }
        };

        // Minimize: a short line.
        button_bg(min_x, y, over_min, Button::Minimize, hover_bg);
        let cy = y + BTN_H * 0.5;
        let cx_min = min_x + BTN_W * 0.5;
        draw_line(
            cx_min - 7.0,
            cy + 4.0,
            cx_min + 7.0,
            cy + 4.0,
            1.8,
            glyph(Button::Minimize),
        );

        // Maximize / restore: one square, or two overlapping squares.
        button_bg(max_x, y, over_max, Button::Maximize, hover_bg);
        let cx = max_x + BTN_W * 0.5;
        let g = glyph(Button::Maximize);
        if maximized {
            draw_rect_lines(cx - 6.0, cy - 4.0, 10.0, 9.0, 1.7, g);
            draw_rect_lines(cx - 3.0, cy - 7.0, 10.0, 9.0, 1.7, g);
        } else {
            draw_rect_lines(cx - 6.0, cy - 6.0, 12.0, 12.0, 1.7, g);
        }

        // Close: a cross.
        button_bg(close_x, y, over_close, Button::Close, hover_bg);
        let c_close = close_x + BTN_W * 0.5;
        let gc = glyph(Button::Close);
        draw_line(
            c_close - 6.0,
            cy - 6.0,
            c_close + 6.0,
            cy + 6.0,
            1.8,
            gc,
        );
        draw_line(
            c_close - 6.0,
            cy + 6.0,
            c_close + 6.0,
            cy - 6.0,
            1.8,
            gc,
        );

        // Cursor feedback: a hand over the buttons, the normal arrow elsewhere.
        set_mouse_cursor(if self.hovered.is_some() {
            CursorIcon::Pointer
        } else {
            CursorIcon::Default
        });

        // A press that turns into a move drags the window; a press without a
        // move stays a click, so double click keeps working.
        if let Some((ax, ay)) = self.armed {
            if !is_mouse_button_down(MouseButton::Left) {
                self.armed = None;
            } else if (mx - ax).abs() > 3.0 || (my - ay).abs() > 3.0 {
                self.armed = None;
                start_drag();
            }
        }

        if !is_mouse_button_pressed(MouseButton::Left) || my > HEIGHT {
            return;
        }

        if over_min {
            minimize();
            return;
        }
        if over_max {
            toggle_maximize();
            return;
        }
        if over_close {
            close_window();
            return;
        }

        // Empty part of the bar: drag, or maximize on a double click.
        let now = get_time();
        let double = self
            .last_press
            .map(|(t, px, py)| now - t < 0.45 && (px - mx).abs() < 6.0 && (py - my).abs() < 6.0)
            .unwrap_or(false);
        self.last_press = Some((now, mx, my));
        if double {
            self.last_press = None;
            self.armed = None;
            toggle_maximize();
        } else {
            self.armed = Some((mx, my));
        }
    }

    fn icon_png(&self) -> Option<&Texture2D> {
        self.icon.as_ref()
    }
}

/// Left edge of the minimize button, the first button the name may not touch.
pub fn buttons_left(w: f32) -> f32 {
    w - 14.0 - BTN_W * 3.0 - BTN_GAP * 2.0
}

/// Text to draw for the window name in `room` pixels.
///
/// The whole name goes in when it fits. Otherwise it is cut short and closed
/// with three dots, so it stops before the buttons. With no room at all the name
/// is left out and only the icon stays.
fn fit_name(name: &str, room: f32, width_of: impl Fn(&str) -> f32) -> Option<String> {
    if room <= 0.0 {
        return None;
    }
    if width_of(name) <= room {
        return Some(name.to_string());
    }
    let mut cut = String::new();
    for ch in name.chars() {
        let mut next = cut.clone();
        next.push(ch);
        if width_of(&with_dots(&next)) > room {
            break;
        }
        cut = next;
    }
    let trimmed = trim_separators(&cut);
    if trimmed.is_empty() {
        return None;
    }
    Some(format!("{trimmed}..."))
}

/// The cut text with three dots, without a space or bar left at the edge.
fn with_dots(text: &str) -> String {
    format!("{}...", trim_separators(text))
}

/// Drops spaces and bars at the end, so a cut never ends on one.
fn trim_separators(text: &str) -> &str {
    text.trim_end_matches([' ', '|'])
}

fn button_bg(x: f32, y: f32, hot: bool, which: Button, hover_bg: impl Fn(Button) -> Color) {
    if hot {
        draw_rounded(x, y, BTN_W, BTN_H, 9.0, hover_bg(which));
    }
}

fn point_in(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32) -> bool {
    px >= x && px <= x + w && py >= y && py <= y + h
}

fn with_alpha(color: Color, alpha: f32) -> Color {
    Color::new(color.r, color.g, color.b, alpha)
}

fn draw_rounded(x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
    let r = r.min(w * 0.5).min(h * 0.5);
    draw_rectangle(x + r, y, w - r * 2.0, h, color);
    draw_rectangle(x, y + r, r, h - r * 2.0, color);
    draw_rectangle(x + w - r, y + r, r, h - r * 2.0, color);
    draw_circle(x + r, y + r, r, color);
    draw_circle(x + w - r, y + r, r, color);
    draw_circle(x + r, y + h - r, r, color);
    draw_circle(x + w - r, y + h - r, r, color);
}

fn draw_rect_lines(x: f32, y: f32, w: f32, h: f32, t: f32, color: Color) {
    draw_rectangle(x, y, w, t, color);
    draw_rectangle(x, y + h - t, w, t, color);
    draw_rectangle(x, y, t, h, color);
    draw_rectangle(x + w - t, y, t, h, color);
}

/// How far the app content is pushed down. Zero when the bar is not drawn.
pub fn inset() -> f32 {
    if enabled() {
        HEIGHT
    } else {
        0.0
    }
}

/// The bar only replaces the OS caption where we control the window chrome.
pub fn enabled() -> bool {
    cfg!(windows)
}

/// Marks the whole window as damaged, so Windows copies all pixels again.
///
/// Windows keeps the pixels of a window in its own surface and copies a frame
/// only where it thinks the window changed. After the caption was removed the
/// strip at the top could keep old pixels, so our bar stayed invisible until
/// something else repainted that strip. Marking the whole window as damaged
/// makes the next frames cover it.
pub fn repaint() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Graphics::Gdi::{InvalidateRect, UpdateWindow};
        let handle = hwnd();
        if handle.is_null() {
            return;
        }
        unsafe {
            InvalidateRect(handle, std::ptr::null(), 0);
            UpdateWindow(handle);
        }
        // A move can make Windows put its frame layer back over the top strip,
        // so take the whole window again after every move or size change.
        own_the_whole_window(handle);
    }
}

/// Keeps the top strip inside the launcher's own drawing.
///
/// Windows keeps a strip of 66 pixels at the top of the window for its own frame
/// layer, in the place the caption used to be, and draws that strip over the
/// title bar. With the frame layer off every pixel of the window comes from the
/// launcher, so the bar cannot be covered by old pixels after a move.
#[cfg(windows)]
fn own_the_whole_window(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    /// DWMNCRP_DISABLED: the desktop draws no non-client frame for this window.
    const DWMWA_NCRENDERING_POLICY: u32 = 2;
    const DWMNCRP_DISABLED: i32 = 1;
    if hwnd.is_null() {
        return;
    }
    let policy = DWMNCRP_DISABLED;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            &policy as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

/// True when the window moved or changed size since the last frame.
///
/// After such a change the whole window must be drawn again, the top strip with
/// the bar included, or the bar stays hidden behind old pixels.
pub fn moved_since(
    seen: &mut Option<(i32, i32, i32, i32)>,
    now: Option<(i32, i32, i32, i32)>,
) -> bool {
    if now.is_some() && *seen != now {
        *seen = now;
        true
    } else {
        false
    }
}

/// The window box in screen pixels: left, top, width and height.
pub fn window_box() -> Option<(i32, i32, i32, i32)> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
        let handle = hwnd();
        if handle.is_null() {
            return None;
        }
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        unsafe {
            if GetWindowRect(handle, &mut rect) == 0 {
                return None;
            }
        }
        Some((
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
        ))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Camera that puts the app scene below the bar.
///
/// macroquad flips `zoom.y` for the screen (not for render targets), so the
/// values here are the opposite sign of `Camera2D::from_display_rect`.
pub fn apply_camera() {
    let sw = screen_width();
    let sh = screen_height();
    let cam = Camera2D {
        zoom: vec2(2.0 / sw, 2.0 / sh),
        // World y = 0 lands on screen y = HEIGHT.
        target: vec2(sw * 0.5, sh * 0.5 - HEIGHT),
        ..Default::default()
    };
    set_camera(&cam);
}

/// Hides the window while the first frame is drawn.
///
/// Windows shows a new window the moment it exists. Until the first frame is
/// drawn that window is white, and the frames after it are still missing parts,
/// which is the flash people see when the launcher starts.
#[cfg(windows)]
pub fn hide_until_first_frame(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    if hwnd.is_null() {
        return;
    }
    unsafe {
        ShowWindow(hwnd, SW_HIDE);
    }
}

/// Removes the OS caption so only our bar shows.
///
/// Dropping `WS_CAPTION` makes the client area grow by the caption height. The
/// app renders into the client area, so the window is shrunk by that height to
/// keep the client area as it was. Without this the client grew from 1280x760
/// to 1282x785 while the render target stayed 1280x760: the picture was drawn
/// stretched, the top of the title bar fell outside the window and the band
/// above it showed the desktop.
#[cfg(windows)]
pub fn install(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AdjustWindowRectEx, GetClientRect, GetWindowLongW, GetWindowRect, SetWindowLongW,
        SetWindowPos, GWL_EXSTYLE, GWL_STYLE, SWP_FRAMECHANGED, SWP_NOZORDER,
    };
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;

        // The client area the app is already rendering into.
        let mut client = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        GetClientRect(hwnd, &mut client);

        // Drop the caption and the OS maximize box: this bar handles double
        // click itself, so the system must not maximize on its own.
        let new_style = custom_frame_style(style);
        SetWindowLongW(hwnd, GWL_STYLE, new_style as i32);

        // Keep the client area exactly as it is, with the frame of the new style.
        let mut frame = RECT {
            left: 0,
            top: 0,
            right: client.right - client.left,
            bottom: client.bottom - client.top,
        };
        AdjustWindowRectEx(&mut frame, new_style, 0, ex_style);
        let mut window = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        GetWindowRect(hwnd, &mut window);
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            window.left,
            window.top,
            frame.right - frame.left,
            frame.bottom - frame.top,
            SWP_NOZORDER | SWP_FRAMECHANGED,
        );

        // The desktop paints the 7 px frame around the window. Windows 11 uses a
        // white border by default, which showed as a white band above the bar;
        // paint it in the launcher colours instead. Older Windows ignores it.
        use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
        const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
        const DWMWA_BORDER_COLOR: u32 = 34;
        const DWMWA_CAPTION_COLOR: u32 = 35;
        const DWMWA_VISIBLE_FRAME_BORDER_THICKNESS: u32 = 37;
        const DWMWCP_ROUND: i32 = 2;
        // COLORREF: 0x00BBGGRR, so this is #13100c (palette BG2).
        const FRAME_COLOR: u32 = 0x000c_1013;
        let preference = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &preference as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
        own_the_whole_window(hwnd);
        frame::install(hwnd);

        for attribute in [DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR] {
            let _ = DwmSetWindowAttribute(
                hwnd,
                attribute,
                &FRAME_COLOR as *const u32 as *const core::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
        // A soft edge around the window, so it sits on the desktop instead of
        // lying flat on it.
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetClassLongPtrW, CS_DROPSHADOW, GCL_STYLE,
        };
        let class_style = GetWindowLongPtrW(hwnd, GCL_STYLE) as u32;
        SetClassLongPtrW(hwnd, GCL_STYLE, (class_style | CS_DROPSHADOW) as isize);
        // Without a caption the desktop shows through the resize border on the
        // sides and the bottom. A border thickness of zero closes that gap.
        let thickness: u32 = 0;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_VISIBLE_FRAME_BORDER_THICKNESS,
            &thickness as *const u32 as *const core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );

        // Below this size the cards no longer fit, so the drag stops there.
        use windows_sys::Win32::UI::Shell::SetWindowSubclass;
        let _ = SetWindowSubclass(hwnd, Some(min_size), 1, 0);
    }
}

/// Smallest client area the launcher is laid out for, in pixels.
#[cfg(windows)]
const MIN_CLIENT_W: i32 = 1024;
#[cfg(windows)]
const MIN_CLIENT_H: i32 = 640;

#[cfg(windows)]
unsafe extern "system" fn min_size(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
    _id: usize,
    _data: usize,
) -> isize {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::UI::Shell::DefSubclassProc;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AdjustWindowRectEx, GetWindowLongW, MINMAXINFO, GWL_EXSTYLE, GWL_STYLE, WM_GETMINMAXINFO,
    };
    if msg == WM_GETMINMAXINFO {
        // The message asks for the window size, so the frame of the current style is added.
        let mut frame = RECT {
            left: 0,
            top: 0,
            right: MIN_CLIENT_W,
            bottom: MIN_CLIENT_H,
        };
        AdjustWindowRectEx(
            &mut frame,
            GetWindowLongW(hwnd, GWL_STYLE) as u32,
            0,
            GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
        );
        let info = &mut *(lparam as *mut MINMAXINFO);
        info.ptMinTrackSize = POINT {
            x: frame.right - frame.left,
            y: frame.bottom - frame.top,
        };
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

#[cfg(windows)]
fn hwnd() -> windows_sys::Win32::Foundation::HWND {
    crate::find_miniquad_hwnd()
}

#[cfg(windows)]
fn start_drag() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        PostMessageW, HTCAPTION, SC_MOVE, WM_SYSCOMMAND,
    };
    let handle = hwnd();
    if handle.is_null() {
        return;
    }
    // Post, do not send. The system move loop must not start inside this frame:
    // the loop pumps its own timer, that timer makes miniquad draw a frame, and
    // drawing a frame while this one is still open panicked with "Only one
    // active query is allowed by OpenGL" and closed the launcher.
    unsafe {
        ReleaseCapture();
        let command = SC_MOVE | HTCAPTION as u32;
        PostMessageW(handle, WM_SYSCOMMAND, command as usize, 0);
    }
}

#[cfg(not(windows))]
fn start_drag() {}

#[cfg(windows)]
fn minimize() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_MINIMIZE};
    let handle = hwnd();
    if !handle.is_null() {
        unsafe {
            ShowWindow(handle, SW_MINIMIZE);
        }
    }
}

#[cfg(not(windows))]
fn minimize() {}

#[cfg(windows)]
fn toggle_maximize() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsZoomed, ShowWindow, SW_MAXIMIZE, SW_RESTORE,
    };
    let handle = hwnd();
    if handle.is_null() {
        return;
    }
    unsafe {
        if IsZoomed(handle) != 0 {
            ShowWindow(handle, SW_RESTORE);
        } else {
            ShowWindow(handle, SW_MAXIMIZE);
        }
    }
}

#[cfg(not(windows))]
fn toggle_maximize() {}

#[cfg(windows)]
fn is_maximized() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::IsZoomed;
    let handle = hwnd();
    !handle.is_null() && unsafe { IsZoomed(handle) != 0 }
}

#[cfg(not(windows))]
fn is_maximized() -> bool {
    false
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

// Window style bits used by the fullscreen guard and the log trace.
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
const WS_VISIBLE: u32 = 0x1000_0000;
#[cfg(any(windows, test))]
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
#[cfg(any(windows, test))]
const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
#[cfg(any(windows, test))]
const WS_SYSMENU: u32 = 0x0008_0000;

/// Outer rectangle for the fullscreen guard.
///
/// A borderless window that covers the monitor rectangle exactly matches the
/// WGL/OpenGL fullscreen condition that has been reported to leave Windows 11
/// Advanced Color (HDR) desktops and taskbars tinted, especially on NVIDIA
/// systems. One pixel of border on each side puts the outer rectangle around
/// the monitor instead of on it and gives the window a border; the client area
/// stays exactly monitor-sized, so the launcher draws at the same resolution.
#[cfg(any(windows, test))]
fn composited_fullscreen_rect(monitor: WindowRect) -> WindowRect {
    WindowRect {
        x: monitor.x - 1,
        y: monitor.y - 1,
        w: monitor.w + 2,
        h: monitor.h + 2,
    }
}

/// Fullscreen window style with a border and no caption.
#[cfg(any(windows, test))]
fn composited_fullscreen_style(style: u32) -> u32 {
    (style | WS_POPUP | WS_VISIBLE | WS_BORDER) & !(WS_DLGFRAME | WS_THICKFRAME)
}

/// Window style the launcher uses when it is not fullscreen.
#[cfg(any(windows, test))]
fn custom_frame_style(style: u32) -> u32 {
    (style & !(WS_CAPTION | WS_MAXIMIZEBOX))
        | WS_POPUP
        | WS_THICKFRAME
        | WS_MINIMIZEBOX
        | WS_SYSMENU
}

/// True while the OS frame (thick frame or caption) is still there, which means
/// miniquad has not applied its queued fullscreen request yet.
#[cfg(any(windows, test))]
fn waiting_for_fullscreen_request(style: u32) -> bool {
    style & (WS_THICKFRAME | WS_DLGFRAME) != 0
}

/// True when the fullscreen window needs the border/overscan guard.
#[cfg(any(windows, test))]
fn needs_fullscreen_guard(style: u32, outer: WindowRect, expected: WindowRect) -> bool {
    let bordered = style & WS_BORDER != 0 && style & WS_DLGFRAME == 0;
    !bordered || outer != expected
}

/// True when miniquad's queued windowed requests are applied and the saved
/// client size is back.
#[cfg(any(windows, test))]
fn restore_ready(style: u32, client: WindowRect, saved_w: u32, saved_h: u32) -> bool {
    let windowed = (style & WS_CAPTION) == WS_CAPTION;
    windowed && client.w == saved_w as i32 && client.h == saved_h as i32
}

/// Frames to wait for miniquad's queued window restore before forcing it.
#[cfg(any(windows, test))]
const RESTORE_WAIT_FRAMES: u32 = 30;

#[cfg(any(windows, test))]
fn restore_timed_out(waits: u32) -> bool {
    waits >= RESTORE_WAIT_FRAMES
}

/// One log line with the window style and rectangles.
#[cfg(any(windows, test))]
fn format_window_trace(
    style: u32,
    outer: WindowRect,
    client: WindowRect,
    monitor: WindowRect,
) -> String {
    let border = style & WS_BORDER != 0;
    let caption = (style & WS_CAPTION) == WS_CAPTION;
    format!(
        "style=0x{:08X} popup={} border={} caption={} outer=({}, {}) {}x{} client={}x{} monitor=({}, {}) {}x{} exact_monitor_rect={} client_matches_monitor={}",
        style,
        style & WS_POPUP != 0,
        border,
        caption,
        outer.x,
        outer.y,
        outer.w,
        outer.h,
        client.w,
        client.h,
        monitor.x,
        monitor.y,
        monitor.w,
        monitor.h,
        outer == monitor,
        client.w == monitor.w && client.h == monitor.h
    )
}

/// True while the launcher is in its own fullscreen mode.
static IS_FULLSCREEN: AtomicBool = AtomicBool::new(false);
/// The display state from before fullscreen started, while it is on.
static FULLSCREEN_DISPLAY_STATE: Mutex<Option<DisplayState>> = Mutex::new(None);

#[derive(Clone, Copy)]
struct FullscreenReturn {
    client_w: u32,
    client_h: u32,
    position: Option<(i32, i32)>,
    #[cfg(windows)]
    monitor: Option<WindowRect>,
}

/// Client size, window position and monitor from before fullscreen started.
static FULLSCREEN_WINDOW: Mutex<Option<FullscreenReturn>> = Mutex::new(None);
/// Window to put back once miniquad applied the queued windowed requests.
#[cfg(windows)]
static FULLSCREEN_RESTORE: Mutex<Option<FullscreenReturn>> = Mutex::new(None);
#[cfg(windows)]
static FULLSCREEN_RESTORE_WAITS: AtomicU32 = AtomicU32::new(0);
/// Last fullscreen guard trace written to the log.
#[cfg(windows)]
static LAST_FULLSCREEN_TRACE: Mutex<Option<String>> = Mutex::new(None);

pub fn is_fullscreen() -> bool {
    IS_FULLSCREEN.load(Ordering::Relaxed)
}

/// F11 switches between the window and fullscreen.
pub fn handle_fullscreen_shortcut() {
    if is_key_pressed(KeyCode::F11) {
        #[cfg(windows)]
        if FULLSCREEN_RESTORE
            .lock()
            .map(|slot| slot.is_some())
            .unwrap_or(false)
        {
            // Wait until the window from before fullscreen is back before a
            // new switch can record the intermediate caption window.
            return;
        }
        let _ = toggle_fullscreen();
    }
}

/// Switches fullscreen on or off and guards the display state around it.
///
/// The state is recorded before Windows changes the window and restored after
/// the window is back. The restore returns `None` when fullscreen was entered.
pub fn toggle_fullscreen() -> Option<RestoreReport> {
    let on = !IS_FULLSCREEN.load(Ordering::Relaxed);
    if on {
        let display = display_guard::capture();
        display_guard::log_trace("fullscreen enter display", &display);
        if let Ok(mut slot) = FULLSCREEN_DISPLAY_STATE.lock() {
            *slot = Some(display);
        }
        let info = FullscreenReturn {
            client_w: screen_width() as u32,
            client_h: screen_height() as u32,
            position: window_box().map(|(x, y, _, _)| (x, y)),
            #[cfg(windows)]
            monitor: current_monitor(),
        };
        if let Ok(mut slot) = FULLSCREEN_WINDOW.lock() {
            *slot = Some(info);
        }
        #[cfg(windows)]
        {
            if let Ok(mut slot) = FULLSCREEN_RESTORE.lock() {
                *slot = None;
            }
            FULLSCREEN_RESTORE_WAITS.store(0, Ordering::Relaxed);
            if let Ok(mut slot) = LAST_FULLSCREEN_TRACE.lock() {
                *slot = None;
            }
        }
        // Miniquad queues this request and applies it on the next frame; the
        // border guard runs from `maintain_fullscreen_window` after that.
        macroquad::miniquad::window::set_fullscreen(true);
        IS_FULLSCREEN.store(true, Ordering::Relaxed);
        return None;
    }
    macroquad::miniquad::window::set_fullscreen(false);
    IS_FULLSCREEN.store(false, Ordering::Relaxed);
    // Miniquad leaves the window at the monitor size after fullscreen, with the
    // OS caption back. Queue the old client size; the next frame puts the
    // launcher's own frame and saved position back once miniquad has applied it.
    let saved = FULLSCREEN_WINDOW.lock().ok().and_then(|mut slot| slot.take());
    if let Some(saved) = saved {
        macroquad::miniquad::window::set_window_size(saved.client_w, saved.client_h);
        #[cfg(windows)]
        {
            if let Ok(mut slot) = FULLSCREEN_RESTORE.lock() {
                *slot = Some(saved);
            }
            FULLSCREEN_RESTORE_WAITS.store(0, Ordering::Relaxed);
        }
        #[cfg(not(windows))]
        if let Some((x, y)) = saved.position {
            place_window(x, y);
        }
    }
    let state = FULLSCREEN_DISPLAY_STATE
        .lock()
        .ok()
        .and_then(|mut slot| slot.take());
    let state = state?;
    let before = display_guard::capture();
    display_guard::log_trace("fullscreen exit before restore display", &before);
    let mut report = display_guard::restore(&state);
    if !report.changed() {
        let reset = display_guard::reset_colours();
        if reset > 0 {
            report.colours_reset = reset;
        }
    }
    let _ = crate::report::log_event(&format!("fullscreen exit: {}", report.summary()));
    let after = display_guard::capture();
    display_guard::log_trace("fullscreen exit display", &after);
    Some(report)
}

/// Runs once per frame after miniquad applied its queued window requests.
///
/// `set_fullscreen` and `set_window_size` are queued by miniquad and run on the
/// next frame. A style change right after the call would be overwritten, so the
/// border guard and the windowed chrome are applied here instead.
pub fn maintain_fullscreen_window() {
    #[cfg(windows)]
    {
        if IS_FULLSCREEN.load(Ordering::Relaxed) {
            let target = FULLSCREEN_WINDOW
                .lock()
                .ok()
                .and_then(|slot| *slot)
                .and_then(|info| info.monitor);
            guard_fullscreen_window(target);
        } else {
            let pending = FULLSCREEN_RESTORE.lock().ok().and_then(|slot| *slot);
            if let Some(saved) = pending {
                let waits = FULLSCREEN_RESTORE_WAITS
                    .fetch_add(1, Ordering::Relaxed)
                    .saturating_add(1);
                if restore_windowed_chrome(saved, restore_timed_out(waits)) {
                    if let Ok(mut slot) = FULLSCREEN_RESTORE.lock() {
                        *slot = None;
                    }
                    FULLSCREEN_RESTORE_WAITS.store(0, Ordering::Relaxed);
                    if let Ok(mut slot) = LAST_FULLSCREEN_TRACE.lock() {
                        *slot = None;
                    }
                }
            }
        }
    }
}

/// Puts a border around the fullscreen window and moves its outer rectangle
/// one pixel past the monitor on every side. The client area is then exactly
/// the monitor rectangle, while the window itself is not. Runs again when
/// something resets the style or rectangle.
#[cfg(windows)]
fn guard_fullscreen_window(target_monitor: Option<WindowRect>) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, GetWindowRect, IsIconic, SetWindowLongW, SetWindowPos, GWL_STYLE,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER,
    };
    let handle = hwnd();
    if handle.is_null() || unsafe { IsIconic(handle) } != 0 {
        return;
    }
    // Use the monitor from before fullscreen while it still exists; after an
    // unplug or layout change fall back to the monitor that holds the window.
    let Some(monitor) = target_monitor
        .filter(|rect| monitor_exists(*rect))
        .or_else(|| monitor_bounds(handle))
    else {
        return;
    };
    let expected = composited_fullscreen_rect(monitor);
    unsafe {
        let style = GetWindowLongW(handle, GWL_STYLE) as u32;
        // Miniquad's queued fullscreen request has not run yet while the
        // windowed frame is still there. Wait one frame so the guard starts
        // from the real fullscreen style.
        if waiting_for_fullscreen_request(style) {
            return;
        }
        let mut outer = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(handle, &mut outer) == 0 {
            return;
        }
        let current = WindowRect {
            x: outer.left,
            y: outer.top,
            w: outer.right - outer.left,
            h: outer.bottom - outer.top,
        };
        if needs_fullscreen_guard(style, current, expected) {
            let new_style = composited_fullscreen_style(style);
            if new_style != style {
                SetWindowLongW(handle, GWL_STYLE, new_style as i32);
            }
            SetWindowPos(
                handle,
                std::ptr::null_mut(),
                expected.x,
                expected.y,
                expected.w,
                expected.h,
                SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
    if let Some(trace) = window_trace() {
        if let Ok(mut last) = LAST_FULLSCREEN_TRACE.lock() {
            if last.as_deref() != Some(trace.as_str()) {
                let _ = crate::report::log_event(&format!("fullscreen enter window: {}", trace));
                *last = Some(trace);
            }
        }
    }
}

/// Puts the launcher frame and saved position back after the queued windowed
/// requests are done. Returns false while miniquad has not applied them yet.
#[cfg(windows)]
fn restore_windowed_chrome(saved: FullscreenReturn, force: bool) -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AdjustWindowRectEx, GetClientRect, GetWindowLongW, SetWindowLongW, SetWindowPos,
        GWL_EXSTYLE, GWL_STYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER,
    };
    let handle = hwnd();
    if handle.is_null() {
        return true;
    }
    unsafe {
        let style = GetWindowLongW(handle, GWL_STYLE) as u32;
        let mut client = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetClientRect(handle, &mut client) == 0 {
            return false;
        }
        let client_size = WindowRect {
            x: 0,
            y: 0,
            w: client.right - client.left,
            h: client.bottom - client.top,
        };
        let ready = restore_ready(style, client_size, saved.client_w, saved.client_h);
        if !ready && !force {
            return false;
        }
        if !ready {
            // Windows did not give miniquad's size request the saved size (for
            // example after a monitor change). Set the launcher frame and size
            // here so the window cannot stay behind with the OS caption.
            let ex_style = GetWindowLongW(handle, GWL_EXSTYLE) as u32;
            let new_style = custom_frame_style(style);
            let mut frame = RECT {
                left: 0,
                top: 0,
                right: saved.client_w as i32,
                bottom: saved.client_h as i32,
            };
            AdjustWindowRectEx(&mut frame, new_style, 0, ex_style);
            SetWindowLongW(handle, GWL_STYLE, new_style as i32);
            let (x, y) = saved.position.unwrap_or((0, 0));
            SetWindowPos(
                handle,
                std::ptr::null_mut(),
                x,
                y,
                frame.right - frame.left,
                frame.bottom - frame.top,
                SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
    install(handle);
    if let Some((x, y)) = saved.position {
        place_window(x, y);
    }
    log_window_trace("fullscreen exit window");
    true
}

/// Monitor that holds the launcher window right now.
#[cfg(windows)]
fn current_monitor() -> Option<WindowRect> {
    let handle = hwnd();
    if handle.is_null() {
        None
    } else {
        monitor_bounds(handle)
    }
}

/// True when at least one active monitor still occupies `rect`.
#[cfg(windows)]
fn monitor_exists(rect: WindowRect) -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{MonitorFromRect, MONITOR_DEFAULTTONULL};
    unsafe {
        let r = RECT {
            left: rect.x,
            top: rect.y,
            right: rect.x + rect.w,
            bottom: rect.y + rect.h,
        };
        !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_null()
    }
}

#[cfg(windows)]
fn monitor_bounds(handle: windows_sys::Win32::Foundation::HWND) -> Option<WindowRect> {
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    unsafe {
        let monitor = MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        Some(WindowRect {
            x: info.rcMonitor.left,
            y: info.rcMonitor.top,
            w: info.rcMonitor.right - info.rcMonitor.left,
            h: info.rcMonitor.bottom - info.rcMonitor.top,
        })
    }
}

/// Writes one window trace line to the launcher log when there is a window.
#[cfg(windows)]
fn log_window_trace(label: &str) {
    if let Some(trace) = window_trace() {
        let _ = crate::report::log_event(&format!("{}: {}", label, trace));
    }
}

#[cfg(windows)]
fn window_trace() -> Option<String> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetWindowLongW, GetWindowRect, GWL_STYLE,
    };
    let handle = hwnd();
    if handle.is_null() {
        return None;
    }
    let monitor = monitor_bounds(handle)?;
    unsafe {
        let style = GetWindowLongW(handle, GWL_STYLE) as u32;
        let mut outer = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let mut client = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetWindowRect(handle, &mut outer) == 0 || GetClientRect(handle, &mut client) == 0 {
            return None;
        }
        Some(format_window_trace(
            style,
            WindowRect {
                x: outer.left,
                y: outer.top,
                w: outer.right - outer.left,
                h: outer.bottom - outer.top,
            },
            WindowRect {
                x: 0,
                y: 0,
                w: client.right - client.left,
                h: client.bottom - client.top,
            },
            monitor,
        ))
    }
}

/// Puts the window back at a signed screen position.
///
/// Miniquad's `set_window_position` takes unsigned numbers, so a monitor left of
/// the primary (negative x) cannot use it. On Windows the window is moved with
/// `SetWindowPos`, which keeps the sign.
#[cfg(windows)]
fn place_window(x: i32, y: i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    };
    let handle = hwnd();
    if handle.is_null() {
        return;
    }
    unsafe {
        SetWindowPos(
            handle,
            std::ptr::null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

#[cfg(not(windows))]
fn place_window(x: i32, y: i32) {
    if x >= 0 && y >= 0 {
        macroquad::miniquad::window::set_window_position(x as u32, y as u32);
    }
}

/// Puts the display state back when the window closes while fullscreen.
pub fn restore_display_before_exit() {
    if is_fullscreen() {
        let _ = toggle_fullscreen();
    }
}

#[cfg(windows)]
fn close_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    let handle = hwnd();
    if !handle.is_null() {
        unsafe {
            PostMessageW(handle, WM_CLOSE, 0, 0);
        }
    }
}

#[cfg(not(windows))]
fn close_window() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_matches_the_top_bar_height() {
        // The app draws its own top bar at 66 px; the title bar uses the same.
        assert_eq!(HEIGHT, 66.0);
    }

    #[test]
    fn inset_follows_the_bar() {
        assert_eq!(inset(), if enabled() { HEIGHT } else { 0.0 });
    }

    #[test]
    fn repainting_without_a_window_is_harmless() {
        // The test process has no launcher window; both calls must do nothing.
        assert!(window_box().is_none());
        repaint();
    }

    #[test]
    fn the_window_name_never_reaches_the_buttons() {
        // Fixed widths, so the test needs no font: 7.7 pixels per character.
        let width_of = |text: &str| text.chars().count() as f32 * 7.7;
        let name = "TovieIT | Social Rejects Launcher";
        let name_x = 18.0 + 30.0 + 12.0;
        for w in [1280.0_f32, 900.0, 600.0, 480.0, 360.0] {
            let min_x = buttons_left(w);
            let room = min_x - NAME_GAP - name_x;
            let shown = fit_name(name, room, width_of);
            let Some(shown) = shown else {
                // No name is fine; a name over the buttons is not.
                continue;
            };
            let end = name_x + width_of(&shown);
            assert!(
                end <= min_x,
                "name ends at {end}, buttons start at {min_x} (window {w} wide)"
            );
            assert!(end <= w, "name falls outside a window {w} wide");
            assert!(shown.chars().count() <= name.chars().count());
        }

        // The whole name fits at 1280; at 360 it is shortened with dots.
        let wide = buttons_left(1280.0) - NAME_GAP - name_x;
        assert_eq!(fit_name(name, wide, width_of).as_deref(), Some(name));
        let narrow = buttons_left(360.0) - NAME_GAP - name_x;
        let short = fit_name(name, narrow, width_of).expect("a short name fits at 360");
        assert!(short.ends_with("..."), "{short}");
        assert!(width_of(&short) <= narrow);
        assert!(!short.contains(" | ..."), "no bar left before the dots: {short}");

        // With no room the name is left out; the icon and buttons stay.
        assert!(fit_name(name, 0.0, width_of).is_none());
        assert!(fit_name(name, 12.0, width_of).is_none());
        // The three buttons keep their place and the bar its height.
        assert_eq!(buttons_left(360.0), 360.0 - 14.0 - 46.0 * 3.0 - 6.0 * 2.0);
        assert_eq!(HEIGHT, 66.0);
    }

    #[test]
    fn a_move_or_resize_asks_for_a_whole_new_frame() {
        let mut seen: Option<(i32, i32, i32, i32)> = None;
        // The first box is new, so the bar must be drawn on a fresh copy.
        assert!(moved_since(&mut seen, Some((100, 100, 1294, 774))));
        // The same box on the next frame asks for nothing.
        assert!(!moved_since(&mut seen, Some((100, 100, 1294, 774))));
        // A move to the right: the top strip moved with it.
        assert!(moved_since(&mut seen, Some((420, 260, 1294, 774))));
        assert!(!moved_since(&mut seen, Some((420, 260, 1294, 774))));
        // A resize, both narrower and lower.
        assert!(moved_since(&mut seen, Some((420, 260, 374, 774))));
        assert!(moved_since(&mut seen, Some((420, 260, 374, 314))));
        // No window at all asks for nothing.
        assert!(!moved_since(&mut seen, None));
        // A move never changes the height the bar is drawn in.
        assert_eq!(HEIGHT, 66.0);
    }

    #[test]
    fn hit_testing_is_inclusive_at_the_edges() {
        assert!(point_in(10.0, 10.0, 10.0, 10.0, 20.0, 20.0));
        assert!(point_in(30.0, 30.0, 10.0, 10.0, 20.0, 20.0));
        assert!(!point_in(9.9, 10.0, 10.0, 10.0, 20.0, 20.0));
    }

    #[test]
    fn the_fullscreen_window_is_not_an_exact_monitor_rectangle() {
        let monitor = WindowRect {
            x: 0,
            y: 0,
            w: 3440,
            h: 1440,
        };
        let outer = composited_fullscreen_rect(monitor);
        assert_eq!(
            outer,
            WindowRect {
                x: -1,
                y: -1,
                w: 3442,
                h: 1442,
            }
        );
        assert_ne!(outer, monitor);
        // With a 1 px border on both sides, the client area is the monitor.
        assert_eq!((outer.w - 2, outer.h - 2), (monitor.w, monitor.h));
        // Negative monitor coordinates on a multi-monitor desk keep their sign.
        let left = WindowRect {
            x: -1920,
            y: 414,
            w: 1920,
            h: 1080,
        };
        assert_eq!(
            composited_fullscreen_rect(left),
            WindowRect {
                x: -1921,
                y: 413,
                w: 1922,
                h: 1082,
            }
        );
    }

    #[test]
    fn the_fullscreen_style_has_a_border_and_no_caption() {
        let style = composited_fullscreen_style(0x9408_0000);
        assert_eq!(style, 0x9488_0000);
        assert_ne!(style & WS_BORDER, 0);
        assert_eq!(style & WS_DLGFRAME, 0);
        assert_ne!(style & WS_POPUP, 0);
        assert_eq!(style & WS_THICKFRAME, 0);
    }

    #[test]
    fn the_window_trace_shows_the_border_guard() {
        let monitor = WindowRect {
            x: 0,
            y: 0,
            w: 3440,
            h: 1440,
        };
        let trace = format_window_trace(
            composited_fullscreen_style(0x9408_0000),
            composited_fullscreen_rect(monitor),
            WindowRect {
                x: 0,
                y: 0,
                w: 3440,
                h: 1440,
            },
            monitor,
        );
        assert_eq!(
            trace,
            "style=0x94880000 popup=true border=true caption=false outer=(-1, -1) 3442x1442 client=3440x1440 monitor=(0, 0) 3440x1440 exact_monitor_rect=false client_matches_monitor=true"
        );
        let old = format_window_trace(0x9408_0000, monitor, monitor, monitor);
        assert!(old.contains("border=false"));
        assert!(old.contains("exact_monitor_rect=true"));
        assert!(old.contains("client_matches_monitor=true"));
    }

    #[test]
    fn the_guard_waits_for_miniquad_and_catches_resets() {
        let monitor = WindowRect {
            x: 0,
            y: 0,
            w: 3440,
            h: 1440,
        };
        let expected = composited_fullscreen_rect(monitor);
        // Before miniquad's queued fullscreen request runs, the custom windowed
        // frame still has a thick frame.
        assert!(waiting_for_fullscreen_request(0x960E_0000));
        // Miniquad's fullscreen style is borderless at the exact monitor rect.
        let miniquad_fullscreen = 0x9408_0000;
        assert!(!waiting_for_fullscreen_request(miniquad_fullscreen));
        assert!(needs_fullscreen_guard(
            miniquad_fullscreen,
            monitor,
            expected
        ));
        // After the guard it has a border and overscan, so nothing is needed.
        let guarded = composited_fullscreen_style(miniquad_fullscreen);
        assert!(!needs_fullscreen_guard(guarded, expected, expected));
        // After a reset to the old exact rectangle the guard is needed again.
        assert!(needs_fullscreen_guard(
            miniquad_fullscreen,
            monitor,
            expected
        ));
    }

    #[test]
    fn the_restore_waits_for_the_windowed_style_and_size() {
        let client = |w, h| WindowRect {
            x: 0,
            y: 0,
            w,
            h,
        };
        // Still fullscreen: no caption.
        assert!(!restore_ready(0x9488_0000, client(1280, 760), 1280, 760));
        // Miniquad's windowed style, but the old size is not back yet.
        assert!(!restore_ready(0x16CF_0000, client(3440, 1440), 1280, 760));
        // Windowed style and saved client size are both back.
        assert!(restore_ready(0x16CF_0000, client(1280, 760), 1280, 760));
        assert!(!restore_timed_out(RESTORE_WAIT_FRAMES - 1));
        assert!(restore_timed_out(RESTORE_WAIT_FRAMES));
        assert_eq!(custom_frame_style(0x16CF_0000), 0x960E_0000);
        assert_eq!(custom_frame_style(0x16CF_0000) & WS_CAPTION, 0);
    }
}

/// The band between the window edge and the drawing.
///
/// Windows keeps a band of about 7 pixels around a window for its own frame and
/// paints it with its frame brush, which is a light grey. With the frame layer
/// off that band is the only part of the window the launcher does not draw, so
/// it showed as a pale edge around a dark window. This module paints the band in
/// the bar colour and closes it with a thin line in a warmer shade.
#[cfg(windows)]
mod frame {
    use std::sync::atomic::{AtomicIsize, Ordering};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateSolidBrush, DeleteObject, FillRect, GetWindowDC, ReleaseDC, HGDIOBJ,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, DefWindowProcW, GetClientRect, GetWindowRect,
        SetWindowLongPtrW, GWLP_WNDPROC, WM_NCACTIVATE, WM_NCPAINT,
    };

    /// COLORREF is 0x00BBGGRR: #13100C, the bar colour.
    const FILL: u32 = 0x000c_1013;
    /// COLORREF: #2A1E12, one step warmer than the bar.
    const LINE: u32 = 0x0012_1e2a;

    /// The window procedure that was there before this one, kept as a number
    /// because a function pointer cannot live in a static.
    static PREVIOUS: AtomicIsize = AtomicIsize::new(0);

    /// Takes the window over, once.
    pub fn install(hwnd: HWND) {
        if hwnd.is_null() || PREVIOUS.load(Ordering::Relaxed) != 0 {
            return;
        }
        unsafe {
            let procedure: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
                window_proc;
            let previous = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, procedure as isize);
            PREVIOUS.store(previous, Ordering::Relaxed);
        }
    }

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let previous = PREVIOUS.load(Ordering::Relaxed);
        let result = if previous == 0 {
            DefWindowProcW(hwnd, msg, wparam, lparam)
        } else {
            let previous: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
                std::mem::transmute(previous);
            CallWindowProcW(Some(previous), hwnd, msg, wparam, lparam)
        };

        if msg == WM_NCPAINT || msg == WM_NCACTIVATE {
            paint_band(hwnd);
        }
        result
    }

    /// Paints the band between the window edge and the drawing.
    ///
    /// Only the four strips of the band are painted, never the drawing area
    /// itself: a window DC covers the whole window, and painting over the
    /// picture would put a flat strip over the bar.
    fn paint_band(hwnd: HWND) {
        let mut window = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let mut client = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        unsafe {
            if GetWindowRect(hwnd, &mut window) == 0 || GetClientRect(hwnd, &mut client) == 0 {
                return;
            }
        }
        let width = window.right - window.left;
        let height = window.bottom - window.top;
        let band_x = ((width - (client.right - client.left)) / 2).max(0);
        let band_y = ((height - (client.bottom - client.top)) / 2).max(0);
        if width <= 0 || height <= 0 || (band_x == 0 && band_y == 0) {
            return;
        }
        unsafe {
            let dc = GetWindowDC(hwnd);
            if dc.is_null() {
                return;
            }
            let fill = CreateSolidBrush(FILL);
            let line = CreateSolidBrush(LINE);
            let strips = [
                RECT { left: 0, top: 0, right: width, bottom: band_y },
                RECT { left: 0, top: height - band_y, right: width, bottom: height },
                RECT { left: 0, top: 0, right: band_x, bottom: height },
                RECT { left: width - band_x, top: 0, right: width, bottom: height },
            ];
            for strip in strips {
                FillRect(dc, &strip, fill);
            }
            // One pixel of warmer colour on the outer edge.
            let edges = [
                RECT { left: 0, top: 0, right: width, bottom: 1 },
                RECT { left: 0, top: height - 1, right: width, bottom: height },
                RECT { left: 0, top: 0, right: 1, bottom: height },
                RECT { left: width - 1, top: 0, right: width, bottom: height },
            ];
            for edge in edges {
                FillRect(dc, &edge, line);
            }
            DeleteObject(fill as HGDIOBJ);
            DeleteObject(line as HGDIOBJ);
            ReleaseDC(hwnd, dc);
        }
    }
}
