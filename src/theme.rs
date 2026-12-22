use macroquad::prelude::*;

/// Saved theme setting that means "use the dark palette". Dark stays the default.
pub const DEFAULT_THEME: &str = "dark";
/// Saved theme setting that means "follow the operating system".
pub const SYSTEM_THEME: &str = "system";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeMode {
    Dark,
    Light,
}

/// Turns a saved setting (`dark`, `light` or `system`) into the palette to draw.
pub fn resolve_theme(setting: &str) -> ThemeMode {
    match setting.trim().to_ascii_lowercase().as_str() {
        "light" => ThemeMode::Light,
        SYSTEM_THEME => {
            if system_prefers_light() {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            }
        }
        _ => ThemeMode::Dark,
    }
}

#[cfg(windows)]
fn system_prefers_light() -> bool {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    };
    let sub: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let value: Vec<u16> = "AppsUseLightTheme"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ, &mut key) != 0 {
            return false;
        }
        let mut data: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let mut kind: u32 = 0;
        let rc = RegQueryValueExW(
            key,
            value.as_ptr(),
            std::ptr::null(),
            &mut kind,
            &mut data as *mut u32 as *mut u8,
            &mut size,
        );
        RegCloseKey(key);
        rc == 0 && data == 1
    }
}

#[cfg(not(windows))]
fn system_prefers_light() -> bool {
    for var in ["GTK_THEME", "COLOR_SCHEME"] {
        if let Ok(value) = std::env::var(var) {
            let lower = value.to_ascii_lowercase();
            if lower.contains("light") {
                return true;
            }
            if lower.contains("dark") {
                return false;
            }
        }
    }
    false
}

/// Colour tokens per role. `DARK` follows the original tovie.it.com night
/// palette; `LIGHT` follows the day palette of the same site, adjusted so every
/// text, accent and control border reaches WCAG AA on the launcher surfaces.
pub mod palette {
    use std::sync::atomic::{AtomicU8, Ordering};

    use macroquad::prelude::Color;

    use super::ThemeMode;

    pub const fn hex(rgb: u32, a: f32) -> Color {
        Color::new(
            ((rgb >> 16) & 0xFF) as f32 / 255.0,
            ((rgb >> 8) & 0xFF) as f32 / 255.0,
            (rgb & 0xFF) as f32 / 255.0,
            a,
        )
    }

    /// Every colour role the launcher draws with. Both themes fill the same fields.
    #[derive(Clone, Copy)]
    pub struct Palette {
        // Surfaces
        pub bg: Color,
        pub bg2: Color,
        pub surface: Color,
        pub surface2: Color,
        pub surface_elevated: Color,
        // Borders and hairlines
        pub line: Color,
        pub line2: Color,
        pub line_strong: Color,
        pub grid: Color,
        // Typography
        pub txt: Color,
        pub muted: Color,
        pub faint: Color,
        pub btn_ink: Color,
        // Brand accents
        pub accent: Color,
        pub accent2: Color,
        pub accent3: Color,
        pub glow: Color,
        pub glow2: Color,
        // States
        pub online: Color,
        pub online_bg: Color,
        pub update_bg: Color,
        pub destructive: Color,
        pub destructive_bg: Color,
        pub destructive_bg_hover: Color,
        pub scrim: Color,
        // Procedural artwork stops
        pub art_top: Color,
        pub art_bottom: Color,
        pub art_tile_a: Color,
        pub art_tile_b: Color,
    }

    pub const DARK: Palette = Palette {
        bg: hex(0x0e0b08, 1.0),
        bg2: hex(0x13100c, 1.0),
        surface: hex(0x1a140e, 1.0),
        surface2: hex(0x221a12, 1.0),
        surface_elevated: hex(0x281f16, 1.0),
        line: hex(0xf5e8da, 0.09),
        line2: hex(0xf5e8da, 0.42),
        line_strong: hex(0xf5e8da, 0.55),
        grid: hex(0xf5e8da, 0.045),
        txt: hex(0xf2e9dd, 1.0),
        muted: hex(0xb6a896, 1.0),
        faint: hex(0x968878, 1.0),
        btn_ink: hex(0x1c1206, 1.0),
        accent: hex(0xe6a96b, 1.0),
        accent2: hex(0xd9824f, 1.0),
        accent3: hex(0xf3c98b, 1.0),
        glow: hex(0xe6a96b, 0.20),
        glow2: hex(0xd9824f, 0.15),
        online: hex(0x6bd498, 1.0),
        online_bg: hex(0x6bd498, 0.14),
        update_bg: hex(0xf3c98b, 0.15),
        destructive: hex(0xe5604d, 1.0),
        destructive_bg: hex(0x2b1511, 1.0),
        destructive_bg_hover: hex(0x2f1714, 1.0),
        scrim: hex(0x0e0b08, 0.82),
        art_top: hex(0x1b1511, 1.0),
        art_bottom: hex(0x0f0c09, 1.0),
        art_tile_a: hex(0x241b13, 1.0),
        art_tile_b: hex(0x1d1610, 1.0),
    };

    pub const LIGHT: Palette = Palette {
        bg: hex(0xf7f3ec, 1.0),
        bg2: hex(0xfbf9f3, 1.0),
        surface: hex(0xffffff, 1.0),
        surface2: hex(0xf1ebe0, 1.0),
        surface_elevated: hex(0xfffdf8, 1.0),
        line: hex(0x2d2012, 0.12),
        line2: hex(0x8c8173, 1.0),
        line_strong: hex(0x6b6052, 1.0),
        grid: hex(0x2d2012, 0.05),
        txt: hex(0x231d15, 1.0),
        muted: hex(0x6a6153, 1.0),
        faint: hex(0x6f6455, 1.0),
        btn_ink: hex(0xfffdf9, 1.0),
        accent: hex(0x8f4213, 1.0),
        accent2: hex(0x75340e, 1.0),
        accent3: hex(0xa24d15, 1.0),
        glow: hex(0xc1762f, 0.10),
        glow2: hex(0xa85a26, 0.07),
        online: hex(0x17603f, 1.0),
        online_bg: hex(0x17603f, 0.12),
        update_bg: hex(0xf7ead8, 1.0),
        destructive: hex(0x9c1f14, 1.0),
        destructive_bg: hex(0xf8e4e0, 1.0),
        destructive_bg_hover: hex(0xf3d8d1, 1.0),
        scrim: hex(0x241a10, 0.45),
        art_top: hex(0xf3e9db, 1.0),
        art_bottom: hex(0xe7dccb, 1.0),
        art_tile_a: hex(0xeadbc4, 1.0),
        art_tile_b: hex(0xe3d3bc, 1.0),
    };

    static ACTIVE: AtomicU8 = AtomicU8::new(0);

    pub fn active() -> &'static Palette {
        if ACTIVE.load(Ordering::Relaxed) == 1 {
            &LIGHT
        } else {
            &DARK
        }
    }

    pub fn set_mode(mode: ThemeMode) {
        ACTIVE.store(
            match mode {
                ThemeMode::Dark => 0,
                ThemeMode::Light => 1,
            },
            Ordering::Relaxed,
        );
    }

    pub fn mode() -> ThemeMode {
        if ACTIVE.load(Ordering::Relaxed) == 1 {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        }
    }

    /// Base colour as `#rrggbb`, for the palette swatches in Settings.
    pub fn hex_code(c: Color) -> String {
        format!(
            "#{:02x}{:02x}{:02x}",
            (c.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (c.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (c.b.clamp(0.0, 1.0) * 255.0).round() as u8
        )
    }
}

pub struct Fonts {
    pub regular: Option<Font>,
    pub bold: Option<Font>,
    pub mono: Option<Font>,
}

impl Fonts {
    pub fn load() -> Self {
        let regular = load_system_font(&[
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        ])
        .or_else(|| {
            find_font(&[
                "dejavusans",
                "notosans",
                "liberationsans",
                "freesans",
                "cantarell",
            ])
        });
        let bold = load_system_font(&[
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\arialbd.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        ])
        .or_else(|| {
            find_font(&[
                "dejavusans-bold",
                "notosans-bold",
                "liberationsans-bold",
                "freesansbold",
            ])
        });
        let mono = load_system_font(&[
            r"C:\Windows\Fonts\consola.ttf",
            r"C:\Windows\Fonts\lucon.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
            "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
        ])
        .or_else(|| {
            find_font(&["dejavusansmono", "notosansmono", "liberationmono"])
        });
        let fonts = Self {
            regular,
            bold,
            mono,
        };
        fonts.warm_glyph_cache();
        fonts
    }

    /// Point sizes the UI draws with, after `draw_crisp_text` rounds them.
    const USED_SIZES: [u16; 14] = [10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 24, 27];

    /// Fills every glyph the UI can ask for before the first frame. macroquad
    /// rebuilds a font texture when its atlas runs out of room, and miniquad
    /// keeps the old texture bound after deleting it: if the rebuilt texture
    /// gets the old name back, its upload goes to a deleted texture and every
    /// bold glyph samples black for the rest of the run. Caching all used sizes
    /// up front keeps the atlas from growing for the launcher's own text while
    /// the window is on screen.
    fn warm_glyph_cache(&self) {
        // Printable ASCII plus the two marks the bundled texts use.
        let mut chars: Vec<char> = (0x20u8..=0x7e).map(char::from).collect();
        chars.push('—');
        chars.push('•');
        for font in [&self.regular, &self.bold, &self.mono].into_iter().flatten() {
            for size in Self::USED_SIZES {
                font.populate_font_cache(&chars, size);
            }
        }
    }

    pub fn draw(&self, text: &str, x: f32, y: f32, size: f32, color: Color, bold: bool) {
        let font = if bold {
            self.bold.as_ref().or(self.regular.as_ref())
        } else {
            self.regular.as_ref()
        };
        draw_crisp_text(text, x, y, size, color, font);
    }

    pub fn draw_mono(&self, text: &str, x: f32, y: f32, size: f32, color: Color) {
        let font = self.mono.as_ref().or(self.regular.as_ref());
        draw_crisp_text(text, x, y, size, color, font);
    }

    pub fn measure(&self, text: &str, size: f32, bold: bool) -> TextDimensions {
        let font = if bold {
            self.bold.as_ref().or(self.regular.as_ref())
        } else {
            self.regular.as_ref()
        };
        measure_crisp_text(text, size, font)
    }

    pub fn measure_mono(&self, text: &str, size: f32) -> TextDimensions {
        let font = self.mono.as_ref().or(self.regular.as_ref());
        measure_crisp_text(text, size, font)
    }
}

/// Walks the Linux font folders for the first file whose name matches one of
/// `names`. Distros put fonts in different places, so the launcher does not
/// depend on one hardcoded path.
#[cfg(unix)]
fn find_font(names: &[&str]) -> Option<Font> {
    let mut roots: Vec<std::path::PathBuf> = vec![
        "/usr/share/fonts".into(),
        "/usr/local/share/fonts".into(),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(std::path::PathBuf::from(home).join(".local/share/fonts"));
    }
    for root in roots {
        if let Some(path) = find_font_file(&root, names, 4) {
            if let Some(font) = load_system_font(&[path.to_string_lossy().as_ref()]) {
                return Some(font);
            }
        }
    }
    None
}

#[cfg(unix)]
fn find_font_file(
    dir: &std::path::Path,
    names: &[&str],
    depth: usize,
) -> Option<std::path::PathBuf> {
    if depth == 0 {
        return None;
    }
    let mut subdirs: Vec<std::path::PathBuf> = Vec::new();
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            subdirs.push(path);
            continue;
        }
        let Some(file) = path.file_name().map(|n| n.to_string_lossy().to_lowercase()) else {
            continue;
        };
        if !(file.ends_with(".ttf") || file.ends_with(".otf")) {
            continue;
        }
        let stem: String = file
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        if names.iter().any(|name| stem.contains(name)) {
            return Some(path);
        }
    }
    for dir in subdirs {
        if let Some(found) = find_font_file(&dir, names, depth - 1) {
            return Some(found);
        }
    }
    None
}

#[cfg(not(unix))]
fn find_font(_names: &[&str]) -> Option<Font> {
    None
}

fn load_system_font(paths: &[&str]) -> Option<Font> {
    for path in paths {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(mut font) = load_ttf_font_from_bytes(&bytes) {
                font.set_filter(FilterMode::Nearest);
                return Some(font);
            }
        }
    }
    None
}

/// Text is rasterised at its own pixel size and drawn 1:1. The earlier 2x
/// supersample drew every glyph at half scale, which turned each 1 pixel stem
/// into two half-lit pixels: 11 pixel text ended up mostly grey.
fn draw_crisp_text(text: &str, x: f32, y: f32, size: f32, color: Color, font: Option<&Font>) {
    draw_text_ex(
        text,
        x.round(),
        y.round(),
        TextParams {
            font,
            font_size: size.round().clamp(1.0, 255.0) as u16,
            font_scale: 1.0,
            color,
            ..Default::default()
        },
    );
}

fn measure_crisp_text(text: &str, size: f32, font: Option<&Font>) -> TextDimensions {
    measure_text(text, font, size.round().clamp(1.0, 255.0) as u16, 1.0)
}

/// True when the point (px, py) is inside the box at (x, y) with size w x h.
pub fn point_in(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32) -> bool {
    px >= x && px <= x + w && py >= y && py <= y + h
}

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a.clamp(0.0, 1.0))
}

pub fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

/// Draw a smooth horizontal linear gradient rectangle (zero banding).
pub fn draw_horizontal_gradient(x: f32, y: f32, w: f32, h: f32, left: Color, right: Color) {
    let cl: [u8; 4] = left.into();
    let cr: [u8; 4] = right.into();
    let vertices = vec![
        Vertex {
            position: vec3(x, y, 0.0),
            uv: vec2(0.0, 0.0),
            color: cl,
            normal: vec4(0.0, 0.0, 1.0, 0.0),
        },
        Vertex {
            position: vec3(x + w, y, 0.0),
            uv: vec2(1.0, 0.0),
            color: cr,
            normal: vec4(0.0, 0.0, 1.0, 0.0),
        },
        Vertex {
            position: vec3(x + w, y + h, 0.0),
            uv: vec2(1.0, 1.0),
            color: cr,
            normal: vec4(0.0, 0.0, 1.0, 0.0),
        },
        Vertex {
            position: vec3(x, y + h, 0.0),
            uv: vec2(0.0, 1.0),
            color: cl,
            normal: vec4(0.0, 0.0, 1.0, 0.0),
        },
    ];
    let indices = vec![0, 1, 2, 0, 2, 3];
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });
}

/// Mask the outer square corners of a box so inner artwork conforms cleanly to a rounded card.
pub fn mask_rounded_corners(x: f32, y: f32, w: f32, h: f32, r: f32, bg: Color, bottom_corners: bool) {
    let segs: usize = 8;
    let c_bytes: [u8; 4] = bg.into();
    let corners: &[(f32, f32, f32, f32, f32, f32)] = if bottom_corners {
        &[
            (x, y, x + r, y + r, std::f32::consts::PI, std::f32::consts::PI * 1.5),
            (x + w, y, x + w - r, y + r, -std::f32::consts::FRAC_PI_2, 0.0),
            (x + w, y + h, x + w - r, y + h - r, 0.0, std::f32::consts::FRAC_PI_2),
            (x, y + h, x + r, y + h - r, std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
        ]
    } else {
        &[
            (x, y, x + r, y + r, std::f32::consts::PI, std::f32::consts::PI * 1.5),
            (x + w, y, x + w - r, y + r, -std::f32::consts::FRAC_PI_2, 0.0),
        ]
    };
    for &(ox, oy, cx, cy, a0, a1) in corners {
        let mut vertices = Vec::with_capacity(segs + 2);
        let mut indices = Vec::with_capacity(segs * 3);
        vertices.push(Vertex {
            position: vec3(ox, oy, 0.0),
            uv: vec2(0.0, 0.0),
            color: c_bytes,
            normal: vec4(0.0, 0.0, 1.0, 0.0),
        });
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let a = a0 + (a1 - a0) * t;
            vertices.push(Vertex {
                position: vec3(cx + a.cos() * r, cy + a.sin() * r, 0.0),
                uv: vec2(0.0, 0.0),
                color: c_bytes,
                normal: vec4(0.0, 0.0, 1.0, 0.0),
            });
        }
        for i in 0..(segs as u16) {
            indices.push(0);
            indices.push(1 + i);
            indices.push(2 + i);
        }
        draw_mesh(&Mesh {
            vertices,
            indices,
            texture: None,
        });
    }
}

/// Draw a smooth GPU-rasterized rounded rectangle using a triangle fan mesh.
pub fn draw_rounded_rect(x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
    if w <= 0.5 || h <= 0.5 {
        return;
    }
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    if r <= 0.5 {
        draw_rectangle(x, y, w, h, color);
        return;
    }
    let pts = rounded_rect_points(x, y, w, h, r, 8);
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;

    let mut vertices = Vec::with_capacity(pts.len() + 1);
    let mut indices = Vec::with_capacity(pts.len() * 3);
    let c_bytes: [u8; 4] = color.into();
    vertices.push(Vertex::new(cx, cy, 0.0, 0.0, 0.0, color));
    for (px, py) in &pts {
        vertices.push(Vertex {
            position: vec3(*px, *py, 0.0),
            uv: vec2(0.0, 0.0),
            color: c_bytes,
            normal: vec4(0.0, 0.0, 1.0, 0.0),
        });
    }
    let n = pts.len() as u16;
    for i in 0..n {
        let next = (i + 1) % n;
        indices.push(0);
        indices.push(1 + i);
        indices.push(1 + next);
    }
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });
}

/// Draw a rounded rectangle filled with a smooth horizontal/angled gradient.
pub fn draw_rounded_rect_gradient(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    c_left: Color,
    c_mid: Color,
    c_right: Color,
) {
    if w <= 0.5 || h <= 0.5 {
        return;
    }
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    let pts = rounded_rect_points(x, y, w, h, r, 8);
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;

    let sample = |px: f32, py: f32| -> Color {
        let tx = ((px - x) / w.max(1.0)).clamp(0.0, 1.0);
        let ty = ((py - y) / h.max(1.0)).clamp(0.0, 1.0);
        let t = (tx * 0.88 + ty * 0.12).clamp(0.0, 1.0);
        if t < 0.48 {
            lerp_color(c_left, c_mid, t / 0.48)
        } else {
            lerp_color(c_mid, c_right, (t - 0.48) / 0.52)
        }
    };

    let mut vertices = Vec::with_capacity(pts.len() + 1);
    let mut indices = Vec::with_capacity(pts.len() * 3);
    vertices.push(Vertex::new(cx, cy, 0.0, 0.0, 0.0, sample(cx, cy)));
    for (px, py) in &pts {
        let col = sample(*px, *py);
        let c_bytes: [u8; 4] = col.into();
        vertices.push(Vertex {
            position: vec3(*px, *py, 0.0),
            uv: vec2(0.0, 0.0),
            color: c_bytes,
            normal: vec4(0.0, 0.0, 1.0, 0.0),
        });
    }
    let n = pts.len() as u16;
    for i in 0..n {
        let next = (i + 1) % n;
        indices.push(0);
        indices.push(1 + i);
        indices.push(1 + next);
    }
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });
}

/// Draw a smooth vertical linear gradient rectangle.
pub fn draw_vertical_gradient(x: f32, y: f32, w: f32, h: f32, top: Color, bottom: Color) {
    let ct: [u8; 4] = top.into();
    let cb: [u8; 4] = bottom.into();
    let vertices = vec![
        Vertex {
            position: vec3(x, y, 0.0),
            uv: vec2(0.0, 0.0),
            color: ct,
            normal: vec4(0.0, 0.0, 1.0, 0.0),
        },
        Vertex {
            position: vec3(x + w, y, 0.0),
            uv: vec2(1.0, 0.0),
            color: ct,
            normal: vec4(0.0, 0.0, 1.0, 0.0),
        },
        Vertex {
            position: vec3(x + w, y + h, 0.0),
            uv: vec2(1.0, 1.0),
            color: cb,
            normal: vec4(0.0, 0.0, 1.0, 0.0),
        },
        Vertex {
            position: vec3(x, y + h, 0.0),
            uv: vec2(0.0, 1.0),
            color: cb,
            normal: vec4(0.0, 0.0, 1.0, 0.0),
        },
    ];
    let indices = vec![0, 1, 2, 0, 2, 3];
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });
}

/// Draw a rounded rectangle border stroke.
pub fn draw_rounded_rect_lines(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    thickness: f32,
    color: Color,
) {
    if w <= 1.0 || h <= 1.0 {
        return;
    }
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    let pts = rounded_rect_points(x, y, w, h, r, 8);
    let n = pts.len();
    for i in 0..n {
        let (x1, y1) = pts[i];
        let (x2, y2) = pts[(i + 1) % n];
        draw_line(x1, y1, x2, y2, thickness, color);
    }
}

/// Draw a soft radial glow (matches tovie.it.com ambient warm radial glows).
pub fn draw_radial_glow(cx: f32, cy: f32, rx: f32, ry: f32, center_color: Color) {
    let segs: usize = 36;
    let outer_color = Color::new(center_color.r, center_color.g, center_color.b, 0.0);
    let c_center: [u8; 4] = center_color.into();
    let c_outer: [u8; 4] = outer_color.into();

    let mut vertices = Vec::with_capacity(segs + 1);
    let mut indices = Vec::with_capacity(segs * 3);
    vertices.push(Vertex {
        position: vec3(cx, cy, 0.0),
        uv: vec2(0.0, 0.0),
        color: c_center,
        normal: vec4(0.0, 0.0, 1.0, 0.0),
    });
    for i in 0..segs {
        let ang = (i as f32 / segs as f32) * std::f32::consts::TAU;
        vertices.push(Vertex {
            position: vec3(cx + ang.cos() * rx, cy + ang.sin() * ry, 0.0),
            uv: vec2(0.0, 0.0),
            color: c_outer,
            normal: vec4(0.0, 0.0, 1.0, 0.0),
        });
    }
    let n = segs as u16;
    for i in 0..n {
        let next = (i + 1) % n;
        indices.push(0);
        indices.push(1 + i);
        indices.push(1 + next);
    }
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });
}

/// Draw a subtle warm ambient background matching tovie.it.com's `body:after` & subtle grid.
pub fn draw_tovie_background(w: f32, h: f32, time: f32) {
    clear_background(palette::active().bg);

    // Subtle ambient glows drifting very slowly
    let drift = (time * 0.22).sin() * 14.0;
    draw_radial_glow(w * 0.80 + drift, h * 0.02, w * 0.52, h * 0.45, palette::active().glow);
    draw_radial_glow(w * 0.14 - drift * 0.5, h * 0.08, w * 0.42, h * 0.36, palette::active().glow2);
    draw_radial_glow(w * 0.55, h * 0.96, w * 0.45, h * 0.25, with_alpha(palette::active().accent2, 0.05));

    // Subtle faint architectural grid lines (--gridc)
    let step = 48.0;
    let mut gx = 244.0;
    while gx < w {
        draw_line(gx, 0.0, gx, h, 1.0, palette::active().grid);
        gx += step;
    }
    let mut gy = 64.0;
    while gy < h {
        draw_line(244.0, gy, w, gy, 1.0, palette::active().grid);
        gy += step;
    }
}

fn rounded_rect_points(x: f32, y: f32, w: f32, h: f32, r: f32, corner_segs: usize) -> Vec<(f32, f32)> {
    let mut pts = Vec::with_capacity((corner_segs + 1) * 4);
    let corners = [
        (x + w - r, y + r, -std::f32::consts::FRAC_PI_2, 0.0),
        (x + w - r, y + h - r, 0.0, std::f32::consts::FRAC_PI_2),
        (x + r, y + h - r, std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
        (x + r, y + r, std::f32::consts::PI, std::f32::consts::PI * 1.5),
    ];
    for (cx, cy, a0, a1) in corners {
        for i in 0..=corner_segs {
            let t = i as f32 / corner_segs as f32;
            let a = a0 + (a1 - a0) * t;
            pts.push((cx + a.cos() * r, cy + a.sin() * r));
        }
    }
    pts
}

/// Truncate a string neatly with "..." if it exceeds max_width.
pub fn truncate_text(fonts: &Fonts, text: &str, size: f32, bold: bool, max_width: f32) -> String {
    if fonts.measure(text, size, bold).width <= max_width {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let candidate = format!("{}{}...", out, ch);
        if fonts.measure(&candidate, size, bold).width > max_width {
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        "...".to_string()
    } else {
        format!("{}...", out.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use palette::{Palette, DARK, LIGHT};

    fn channel_lum(v: f32) -> f64 {
        let v = v.clamp(0.0, 1.0) as f64;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }

    fn lum(c: Color) -> f64 {
        0.2126 * channel_lum(c.r) + 0.7152 * channel_lum(c.g) + 0.0722 * channel_lum(c.b)
    }

    fn over(top: Color, base: Color) -> Color {
        let a = top.a.clamp(0.0, 1.0);
        Color::new(
            top.r * a + base.r * (1.0 - a),
            top.g * a + base.g * (1.0 - a),
            top.b * a + base.b * (1.0 - a),
            1.0,
        )
    }

    fn contrast(top: Color, base: Color) -> f64 {
        let fg = over(top, base);
        let (a, b) = (lum(fg), lum(base));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn themes() -> [(&'static str, Palette); 2] {
        [("dark", DARK), ("light", LIGHT)]
    }

    fn surfaces(p: &Palette) -> [(&'static str, Color); 5] {
        [
            ("bg", p.bg),
            ("bg2", p.bg2),
            ("surface", p.surface),
            ("surface2", p.surface2),
            ("elevated", p.surface_elevated),
        ]
    }

    #[test]
    fn theme_setting_resolves_and_switches_active_palette() {
        assert_eq!(DEFAULT_THEME, "dark");
        assert_eq!(resolve_theme(DEFAULT_THEME), ThemeMode::Dark);
        assert_eq!(resolve_theme("light"), ThemeMode::Light);
        assert_eq!(resolve_theme(" Light "), ThemeMode::Light);
        assert_eq!(resolve_theme("unknown"), ThemeMode::Dark);
        assert_eq!(resolve_theme(SYSTEM_THEME), resolve_theme(SYSTEM_THEME));
        let before = palette::mode();
        palette::set_mode(ThemeMode::Light);
        assert_eq!(palette::mode(), ThemeMode::Light);
        assert_eq!(palette::active().bg, LIGHT.bg);
        palette::set_mode(ThemeMode::Dark);
        assert_eq!(palette::mode(), ThemeMode::Dark);
        assert_eq!(palette::active().bg, DARK.bg);
        palette::set_mode(before);
    }

    #[test]
    fn text_and_accent_ink_reach_wcag_aa_on_every_surface() {
        for (name, p) in themes() {
            let inks = [
                ("txt", p.txt),
                ("muted", p.muted),
                ("faint", p.faint),
                ("accent", p.accent),
                ("accent2", p.accent2),
                ("accent3", p.accent3),
                ("online", p.online),
                ("destructive", p.destructive),
            ];
            for (ink_name, ink) in inks {
                for (surface_name, surface) in surfaces(&p) {
                    let ratio = contrast(ink, surface);
                    assert!(
                        ratio >= 4.5,
                        "{name}: {ink_name} on {surface_name} is {ratio:.2}:1, below 4.5:1"
                    );
                }
            }
            for (stop_name, stop) in [
                ("accent3", p.accent3),
                ("accent", p.accent),
                ("accent2", p.accent2),
            ] {
                let ratio = contrast(p.btn_ink, stop);
                assert!(
                    ratio >= 4.5,
                    "{name}: btn_ink on {stop_name} is {ratio:.2}:1, below 4.5:1"
                );
            }
        }
    }

    #[test]
    fn state_pills_reach_wcag_aa_on_every_surface() {
        for (name, p) in themes() {
            for (surface_name, surface) in surfaces(&p) {
                let online_bg = over(p.online_bg, surface);
                let ratio = contrast(p.online, online_bg);
                assert!(
                    ratio >= 4.5,
                    "{name}: online on online_bg over {surface_name} is {ratio:.2}:1"
                );
                let update_bg = over(p.update_bg, surface);
                let ratio = contrast(p.accent3, update_bg);
                assert!(
                    ratio >= 4.5,
                    "{name}: accent3 on update_bg over {surface_name} is {ratio:.2}:1"
                );
            }
            for (bg_name, bg) in [
                ("destructive_bg", p.destructive_bg),
                ("destructive_bg_hover", p.destructive_bg_hover),
            ] {
                let ratio = contrast(p.destructive, bg);
                assert!(
                    ratio >= 4.5,
                    "{name}: destructive on {bg_name} is {ratio:.2}:1"
                );
            }
        }
    }

    #[test]
    fn control_borders_reach_three_to_one() {
        for (name, p) in themes() {
            for (surface_name, surface) in surfaces(&p) {
                for (border_name, border) in
                    [("line2", p.line2), ("line_strong", p.line_strong)]
                {
                    let ratio = contrast(border, surface);
                    assert!(
                        ratio >= 3.0,
                        "{name}: {border_name} on {surface_name} is {ratio:.2}:1, below 3:1"
                    );
                }
            }
        }
    }

    #[test]
    fn titlebar_hover_icons_keep_contrast() {
        for (name, p) in themes() {
            let regular_hover = over(with_alpha(p.accent, 0.26), p.bg2);
            let ratio = contrast(p.accent, regular_hover);
            assert!(ratio >= 3.0, "{name}: hover icon is {ratio:.2}:1");
            let close_hover = over(with_alpha(p.destructive, 0.92), p.bg2);
            let ratio = contrast(Color::new(1.0, 1.0, 1.0, 1.0), close_hover);
            assert!(ratio >= 3.0, "{name}: close icon is {ratio:.2}:1");
        }
    }

    #[test]
    fn print_contrast_report() {
        for (name, p) in themes() {
            println!("== {name} ==");
            for (ink_name, ink) in [
                ("txt", p.txt),
                ("muted", p.muted),
                ("faint", p.faint),
                ("accent", p.accent),
                ("accent2", p.accent2),
                ("accent3", p.accent3),
                ("online", p.online),
                ("destructive", p.destructive),
                ("btn_ink", p.btn_ink),
            ] {
                print!("{ink_name}:");
                for (surface_name, surface) in surfaces(&p) {
                    print!(" {surface_name}={:.2}", contrast(ink, surface));
                }
                for (stop_name, stop) in [
                    ("accent3", p.accent3),
                    ("accent", p.accent),
                    ("accent2", p.accent2),
                ] {
                    print!(" on_{stop_name}={:.2}", contrast(ink, stop));
                }
                println!();
            }
            for (border_name, border) in
                [("line", p.line), ("line2", p.line2), ("line_strong", p.line_strong)]
            {
                print!("{border_name}:");
                for (surface_name, surface) in surfaces(&p) {
                    print!(" {surface_name}={:.2}", contrast(border, surface));
                }
                println!();
            }
            for (surface_name, surface) in surfaces(&p) {
                let online_bg = over(p.online_bg, surface);
                let update_bg = over(p.update_bg, surface);
                println!(
                    "pills on {surface_name}: online={:.2} accent3={:.2}",
                    contrast(p.online, online_bg),
                    contrast(p.accent3, update_bg)
                );
            }
        }
    }
}
