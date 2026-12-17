//! Custom-drawn launcher title bar.
//!
//! The window keeps the normal overlapped styles (caption, resize frame,
//! minimize/maximize box, system menu), so Windows and the window manager still
//! see a normal desktop window: no `WS_POPUP`, no borderless style and no
//! monitor-filling fullscreen mode. The native caption is hidden by the window
//! procedure and this bar is drawn in its place: app icon and name on the left,
//! launcher-styled minimize / maximize / close buttons on the right.
//!
//! The title bar only replaces the pixels. Empty space and the buttons report
//! native caption hit-test codes (`HTCAPTION`, `HTMINBUTTON`, `HTMAXBUTTON`,
//! `HTCLOSE`), so dragging, double-click, the system menu, edge snapping and
//! Windows 11 Snap Layouts stay with the OS.

use macroquad::prelude::*;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::theme::palette;

/// Height of the bar in pixels; same as the app's top bar.
pub const HEIGHT: f32 = 66.0;

/// Space between the three buttons.
const BTN_W: f32 = 46.0;
const BTN_H: f32 = 30.0;
const BTN_GAP: f32 = 6.0;
/// Distance from the right window edge to the close button.
const SIDE_PAD: f32 = 14.0;
/// Space between the window name and the first button.
const NAME_GAP: f32 = 10.0;
/// Width of the resize grip inside the window edge.
const RESIZE_EDGE: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Minimize,
    Maximize,
    Close,
}

/// Where a point in the window belongs, before it is mapped to a `WM_NCHITTEST`
/// code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HitZone {
    Client,
    Caption,
    Minimize,
    Maximize,
    Close,
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

static HOVERED: AtomicU8 = AtomicU8::new(0);
static PRESSED: AtomicU8 = AtomicU8::new(0);

fn encode(button: Option<Button>) -> u8 {
    match button {
        None => 0,
        Some(Button::Minimize) => 1,
        Some(Button::Maximize) => 2,
        Some(Button::Close) => 3,
    }
}

fn decode(value: u8) -> Option<Button> {
    match value {
        1 => Some(Button::Minimize),
        2 => Some(Button::Maximize),
        3 => Some(Button::Close),
        _ => None,
    }
}

pub fn hovered() -> Option<Button> {
    decode(HOVERED.load(Ordering::Relaxed))
}

pub fn set_hovered(button: Option<Button>) {
    HOVERED.store(encode(button), Ordering::Relaxed);
}

pub fn pressed() -> Option<Button> {
    decode(PRESSED.load(Ordering::Relaxed))
}

pub fn set_pressed(button: Option<Button>) {
    PRESSED.store(encode(button), Ordering::Relaxed);
}

pub fn clear_pointer() {
    set_hovered(None);
    set_pressed(None);
}

/// Left edge of the minimize button, the first button the name may not touch.
pub fn buttons_left(w: f32) -> f32 {
    w - SIDE_PAD - BTN_W * 3.0 - BTN_GAP * 2.0
}

/// Rectangle of every button: `(button, x, y, width, height)` in window pixels.
/// The drawing and the hit test use the same rectangles.
pub fn button_rects(w: f32) -> [(Button, f32, f32, f32, f32); 3] {
    let x = buttons_left(w);
    let y = (HEIGHT - BTN_H) * 0.5;
    [
        (Button::Minimize, x, y, BTN_W, BTN_H),
        (Button::Maximize, x + BTN_W + BTN_GAP, y, BTN_W, BTN_H),
        (Button::Close, x + (BTN_W + BTN_GAP) * 2.0, y, BTN_W, BTN_H),
    ]
}

/// Hit zone of a point in window (client) pixels. Resize edges stay available
/// around a normal window; a maximized window keeps its top bar draggable.
pub fn hit_zone(w: f32, h: f32, maximized: bool, x: f32, y: f32) -> HitZone {
    if x < 0.0 || y < 0.0 || x >= w || y >= h {
        return HitZone::Client;
    }
    let edge = RESIZE_EDGE.min(w * 0.25).min(h * 0.25);
    if !maximized {
        let left = x < edge;
        let right = x >= w - edge;
        let top = y < edge;
        let bottom = y >= h - edge;
        match (left, right, top, bottom) {
            (true, _, true, _) => return HitZone::TopLeft,
            (_, true, true, _) => return HitZone::TopRight,
            (true, _, _, true) => return HitZone::BottomLeft,
            (_, true, _, true) => return HitZone::BottomRight,
            (true, _, _, _) => return HitZone::Left,
            (_, true, _, _) => return HitZone::Right,
            (_, _, true, _) => return HitZone::Top,
            (_, _, _, true) => return HitZone::Bottom,
            _ => {}
        }
    }
    if y < HEIGHT {
        for (button, bx, by, bw, bh) in button_rects(w) {
            if point_in(x, y, bx, by, bw, bh) {
                return match button {
                    Button::Minimize => HitZone::Minimize,
                    Button::Maximize => HitZone::Maximize,
                    Button::Close => HitZone::Close,
                };
            }
        }
        return HitZone::Caption;
    }
    HitZone::Client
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

/// The bar only replaces the OS caption on Windows, where the window procedure
/// hides the native caption and returns custom hit-test codes.
pub fn enabled() -> bool {
    cfg!(windows)
}

/// How far the app content is pushed down. Zero when the bar is not drawn.
pub fn inset() -> f32 {
    if enabled() {
        HEIGHT
    } else {
        0.0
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

#[cfg(windows)]
fn cursor_on_button(button: Button, sw: f32) -> bool {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let handle = crate::find_miniquad_hwnd();
    if handle.is_null() {
        return false;
    }
    let mut point = POINT { x: 0, y: 0 };
    unsafe {
        if GetCursorPos(&mut point) == 0 {
            return false;
        }
        ScreenToClient(handle, &mut point);
    }
    button_rects(sw).iter().any(|&(which, x, y, w, h)| {
        which == button && point_in(point.x as f32, point.y as f32, x, y, w, h)
    })
}

#[cfg(not(windows))]
fn cursor_on_button(_button: Button, _sw: f32) -> bool {
    false
}

pub struct TitleBar {
    icon: Option<Texture2D>,
}

impl Default for TitleBar {
    fn default() -> Self {
        Self::new()
    }
}

impl TitleBar {
    pub fn new() -> Self {
        Self { icon: None }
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

    /// Draws the bar and its hover states. Mouse input arrives through the
    /// window procedure's caption hit tests and non-client mouse messages.
    pub fn draw(&mut self, fonts: &crate::theme::Fonts) {
        let sw = screen_width();

        // A hover set from a non-client move is dropped when the pointer has
        // already left the button, so no highlight can stay behind.
        if let Some(button) = hovered() {
            if !cursor_on_button(button, sw) {
                set_hovered(None);
            }
        }
        let hot = hovered();
        let down = pressed();

        // Bar background, a touch darker than the app surface.
        draw_rectangle(0.0, 0.0, sw, HEIGHT, palette::BG2);
        draw_rectangle(0.0, HEIGHT - 1.0, sw, 1.0, palette::LINE);

        // App icon and name, left.
        let pad = 18.0;
        let icon_s = 30.0;
        if let Some(tex) = self.icon.as_ref() {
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

        let (_, min_x, _, _, _) = button_rects(sw)[0];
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
        let hover_bg = |b: Button| match b {
            Button::Close => with_alpha(palette::DESTRUCTIVE, 0.92),
            _ => with_alpha(palette::ACCENT, 0.26),
        };
        let glyph = |b: Button| {
            if b == Button::Close && hot == Some(b) {
                WHITE
            } else if hot == Some(b) {
                palette::ACCENT
            } else {
                palette::TXT
            }
        };
        for (button, x, y, w, h) in button_rects(sw) {
            let lit = hot == Some(button) || down == Some(button);
            if lit {
                let bg = hover_bg(button);
                draw_rounded(x, y, w, h, 9.0, bg);
            }
            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            let ink = glyph(button);
            match button {
                Button::Minimize => {
                    draw_line(cx - 7.0, cy + 4.0, cx + 7.0, cy + 4.0, 1.8, ink);
                }
                Button::Maximize => {
                    if maximized {
                        draw_rect_lines(cx - 6.0, cy - 4.0, 10.0, 9.0, 1.7, ink);
                        draw_rect_lines(cx - 3.0, cy - 7.0, 10.0, 9.0, 1.7, ink);
                    } else {
                        draw_rect_lines(cx - 6.0, cy - 6.0, 12.0, 12.0, 1.7, ink);
                    }
                }
                Button::Close => {
                    draw_line(cx - 6.0, cy - 6.0, cx + 6.0, cy + 6.0, 1.8, ink);
                    draw_line(cx - 6.0, cy + 6.0, cx + 6.0, cy - 6.0, 1.8, ink);
                }
            }
        }
    }
}

/// Runs the window action behind a title bar button.
pub fn activate(button: Button) {
    match button {
        Button::Minimize => minimize(),
        Button::Maximize => toggle_maximize(),
        Button::Close => close_window(),
    }
}

#[cfg(windows)]
fn minimize() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_MINIMIZE};
    let handle = crate::find_miniquad_hwnd();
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
    let handle = crate::find_miniquad_hwnd();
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
    let handle = crate::find_miniquad_hwnd();
    !handle.is_null() && unsafe { IsZoomed(handle) != 0 }
}

#[cfg(not(windows))]
fn is_maximized() -> bool {
    false
}

#[cfg(windows)]
fn close_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    let handle = crate::find_miniquad_hwnd();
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
        assert_eq!(HEIGHT, 66.0);
    }

    #[test]
    fn inset_follows_the_bar() {
        let expected = if enabled() { HEIGHT } else { 0.0 };
        assert_eq!(inset(), expected);
    }

    #[test]
    fn the_window_name_never_reaches_the_buttons() {
        let room = 120.0;
        let width_of = |text: &str| text.chars().count() as f32 * 7.5;
        let name = "TovieIT | Social Rejects Launcher";
        let shown = fit_name(name, room, width_of).expect("a shortened name fits");
        assert!(shown.ends_with("..."), "{shown}");
        assert_ne!(shown, name);
        assert!(width_of(&shown) <= room, "{shown}");
        assert!(!shown.contains(" | ..."), "{shown}");
        assert_eq!(fit_name(name, 400.0, width_of), Some(name.to_string()));
        assert_eq!(fit_name(name, 0.0, width_of), None);
    }

    #[test]
    fn hit_zones_cover_buttons_caption_and_resize_edges() {
        let (w, h) = (1280.0, 760.0);
        let rects = button_rects(w);
        for (button, x, y, bw, bh) in rects {
            let expected = match button {
                Button::Minimize => HitZone::Minimize,
                Button::Maximize => HitZone::Maximize,
                Button::Close => HitZone::Close,
            };
            assert_eq!(hit_zone(w, h, false, x + 1.0, y + 1.0), expected);
            assert_eq!(hit_zone(w, h, false, x + bw - 1.0, y + bh - 1.0), expected);
        }
        assert_eq!(hit_zone(w, h, false, 400.0, 33.0), HitZone::Caption);
        assert_eq!(hit_zone(w, h, false, 400.0, 100.0), HitZone::Client);
        assert_eq!(hit_zone(w, h, false, 3.0, 3.0), HitZone::TopLeft);
        assert_eq!(hit_zone(w, h, false, w - 3.0, 3.0), HitZone::TopRight);
        assert_eq!(hit_zone(w, h, false, 3.0, h - 3.0), HitZone::BottomLeft);
        assert_eq!(
            hit_zone(w, h, false, w - 3.0, h - 3.0),
            HitZone::BottomRight
        );
        assert_eq!(hit_zone(w, h, false, 3.0, 300.0), HitZone::Left);
        assert_eq!(hit_zone(w, h, false, w - 3.0, 300.0), HitZone::Right);
        assert_eq!(hit_zone(w, h, false, 640.0, 3.0), HitZone::Top);
        assert_eq!(hit_zone(w, h, false, 640.0, h - 3.0), HitZone::Bottom);
        // The resize grip wins over the top bar at the very edge.
        let (max_button, bx, _, _, _) = rects[1];
        assert_eq!(max_button, Button::Maximize);
        assert_eq!(hit_zone(w, h, false, bx + 10.0, 3.0), HitZone::Top);
        // A maximized window cannot grow past its edges; its top bar can drag.
        assert_eq!(hit_zone(w, h, true, 640.0, 3.0), HitZone::Caption);
        assert_eq!(hit_zone(w, h, true, bx + 10.0, 33.0), HitZone::Maximize);
        assert_eq!(hit_zone(w, h, true, 400.0, 100.0), HitZone::Client);
        assert_eq!(hit_zone(w, h, false, 1300.0, 10.0), HitZone::Client);
    }

    #[test]
    fn buttons_stay_inside_the_right_padding() {
        let rects = button_rects(1280.0);
        assert_eq!(rects[0].0, Button::Minimize);
        assert_eq!(rects[1].0, Button::Maximize);
        assert_eq!(rects[2].0, Button::Close);
        assert!(rects[0].1 >= 1000.0);
        assert_eq!(rects[2].1 + BTN_W + SIDE_PAD, 1280.0);
        assert!(rects.iter().all(|r| r.2 > 0.0 && r.2 + r.4 < HEIGHT));
    }
}
