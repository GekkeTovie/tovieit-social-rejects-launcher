use macroquad::prelude::*;

/// Exact color tokens extracted from tovie.it.com `html[data-theme=night]` CSS.
pub mod palette {
    use macroquad::prelude::Color;

    pub const fn hex(rgb: u32, a: f32) -> Color {
        Color::new(
            ((rgb >> 16) & 0xFF) as f32 / 255.0,
            ((rgb >> 8) & 0xFF) as f32 / 255.0,
            (rgb & 0xFF) as f32 / 255.0,
            a,
        )
    }

    // Core surfaces (--bg, --bg2, --surface, --surface2)
    pub const BG: Color = hex(0x0e0b08, 1.0);
    pub const BG2: Color = hex(0x13100c, 1.0);
    pub const SURFACE: Color = hex(0x1a140e, 1.0);
    pub const SURFACE2: Color = hex(0x221a12, 1.0);
    pub const SURFACE_ELEVATED: Color = hex(0x281f16, 1.0);

    // Borders & hairlines (--line, --line2, --gridc)
    pub const LINE: Color = hex(0xf5e8da, 0.09);
    pub const LINE2: Color = hex(0xf5e8da, 0.17);
    pub const LINE_STRONG: Color = hex(0xf5e8da, 0.28);
    pub const GRID: Color = hex(0xf5e8da, 0.045);

    // Typography (--txt, --muted, --faint, --btn-ink)
    pub const TXT: Color = hex(0xf2e9dd, 1.0);
    pub const MUTED: Color = hex(0xb6a896, 1.0);
    pub const FAINT: Color = hex(0x968878, 1.0);
    pub const BTN_INK: Color = hex(0x1c1206, 1.0);

    // Accents (--accent, --accent2, --accent3, --glow, --glow2)
    pub const ACCENT: Color = hex(0xe6a96b, 1.0);
    pub const ACCENT2: Color = hex(0xd9824f, 1.0);
    pub const ACCENT3: Color = hex(0xf3c98b, 1.0);
    pub const GLOW: Color = hex(0xe6a96b, 0.20);
    pub const GLOW2: Color = hex(0xd9824f, 0.15);

    // Semantic status colors tuned to warm dark theme
    pub const ONLINE: Color = hex(0x6bd498, 1.0);
    pub const ONLINE_BG: Color = hex(0x6bd498, 0.14);
    pub const UPDATE_BG: Color = hex(0xf3c98b, 0.15);
    pub const DESTRUCTIVE: Color = hex(0xe5604d, 1.0);
    pub const SCRIM: Color = hex(0x0e0b08, 0.82);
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
    clear_background(palette::BG);

    // Subtle ambient glows drifting very slowly
    let drift = (time * 0.22).sin() * 14.0;
    draw_radial_glow(w * 0.80 + drift, h * 0.02, w * 0.52, h * 0.45, palette::GLOW);
    draw_radial_glow(w * 0.14 - drift * 0.5, h * 0.08, w * 0.42, h * 0.36, palette::GLOW2);
    draw_radial_glow(w * 0.55, h * 0.96, w * 0.45, h * 0.25, with_alpha(palette::ACCENT2, 0.05));

    // Subtle faint architectural grid lines (--gridc)
    let step = 48.0;
    let mut gx = 244.0;
    while gx < w {
        draw_line(gx, 0.0, gx, h, 1.0, palette::GRID);
        gx += step;
    }
    let mut gy = 64.0;
    while gy < h {
        draw_line(244.0, gy, w, gy, 1.0, palette::GRID);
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
