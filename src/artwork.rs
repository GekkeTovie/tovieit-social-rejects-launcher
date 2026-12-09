use crate::model::ArtworkTheme;
use crate::theme::{
    draw_horizontal_gradient, draw_radial_glow, draw_rounded_rect, draw_rounded_rect_lines,
    draw_vertical_gradient, palette, with_alpha,
};
use macroquad::prelude::*;

const STILLBELL_KEY_ART: &[u8] = include_bytes!("../assets/stillbell-key-art.png");
const STILLBELL_PANORAMA: &[u8] = include_bytes!("../assets/stillbell-panorama.png");
const STILLBELL_ENVIRONMENT: &[u8] = include_bytes!("../assets/stillbell-environment.png");
const STILLBELL_EMBLEM: &[u8] = include_bytes!("../assets/stillbell-emblem.png");
const TONEBOX_ICON: &[u8] = include_bytes!("../assets/tonebox-icon.png");

pub struct StillBellAssets {
    pub key_art: Texture2D,
    pub panorama: Texture2D,
    pub environment: Texture2D,
    pub emblem: Texture2D,
    pub tonebox_icon: Texture2D,
}

impl StillBellAssets {
    pub fn load() -> Self {
        let load_png = |bytes: &[u8]| {
            let tex = Texture2D::from_file_with_format(bytes, Some(ImageFormat::Png));
            tex.set_filter(FilterMode::Linear);
            tex
        };
        Self {
            key_art: load_png(STILLBELL_KEY_ART),
            panorama: load_png(STILLBELL_PANORAMA),
            environment: load_png(STILLBELL_ENVIRONMENT),
            emblem: load_png(STILLBELL_EMBLEM),
            tonebox_icon: load_png(TONEBOX_ICON),
        }
    }

    pub fn hero_scene(&self, idx: usize) -> (&Texture2D, f32, f32, f32) {
        match idx % 3 {
            0 => (&self.key_art, 2.25, 0.72, 0.16),
            1 => (&self.panorama, 2.65, 0.50, 0.40),
            _ => (&self.environment, 2.35, 0.50, 0.54),
        }
    }
}

/// Draw a texture scaled cleanly to cover `(x, y, w, h)` without distortion, using focal point `(fx, fy)`.
pub fn draw_texture_cover(
    tex: &Texture2D,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fx: f32,
    fy: f32,
    tint: Color,
) {
    let tw = tex.width().max(1.0);
    let th = tex.height().max(1.0);
    let tex_aspect = tw / th;
    let dst_aspect = (w / h.max(1.0)).max(0.01);

    let (sx, sy, sw, sh) = if tex_aspect > dst_aspect {
        let sw = th * dst_aspect;
        let sx = ((tw - sw) * fx.clamp(0.0, 1.0)).clamp(0.0, (tw - sw).max(0.0));
        (sx, 0.0, sw, th)
    } else {
        let sh = tw / dst_aspect;
        let sy = ((th - sh) * fy.clamp(0.0, 1.0)).clamp(0.0, (th - sh).max(0.0));
        (0.0, sy, tw, sh)
    };

    draw_texture_ex(
        tex,
        x,
        y,
        tint,
        DrawTextureParams {
            dest_size: Some(vec2(w, h)),
            source: Some(Rect::new(sx, sy, sw, sh)),
            ..Default::default()
        },
    );
}

/// Draw the circular painted StillBell emblem with a warm obsidian backing & subtle amber rim.
pub fn draw_stillbell_emblem(assets: &StillBellAssets, x: f32, y: f32, size: f32, alpha: f32) {
    let cx = x + size * 0.5;
    let cy = y + size * 0.5;
    let r = size * 0.5;
    draw_circle(cx, cy, r + 1.0, with_alpha(palette::BG, 0.85 * alpha));
    draw_texture_ex(
        &assets.emblem,
        x,
        y,
        Color::new(1.0, 1.0, 1.0, alpha.clamp(0.0, 1.0)),
        DrawTextureParams {
            dest_size: Some(vec2(size, size)),
            ..Default::default()
        },
    );
    draw_circle_lines(cx, cy, r + 0.5, 1.3, with_alpha(palette::ACCENT, 0.72 * alpha));
}

/// Render entry cover art (uses the real StillBell photos for StillBell, procedural art for other titles).
pub fn draw_entry_artwork(
    assets: &StillBellAssets,
    theme: ArtworkTheme,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    time: f32,
    seed: u32,
    is_hero: bool,
    stillbell_scene: usize,
) {
    match theme {
        ArtworkTheme::StillBell => {
            draw_stillbell_photo(assets, x, y, w, h, is_hero, stillbell_scene);
        }
        ArtworkTheme::SocialRejects => draw_social_rejects(x, y, w, h, time, is_hero),
        ArtworkTheme::Tonebox => draw_tonebox_art(assets, x, y, w, h, time, is_hero),
        ArtworkTheme::TovieToolbox => draw_tovie_toolbox(x, y, w, h, time, is_hero),
        ArtworkTheme::TovieSync => draw_tovie_sync(x, y, w, h, time, is_hero),
        ArtworkTheme::SocialCompanion => draw_social_companion(x, y, w, h, time, is_hero),
        ArtworkTheme::Custom => draw_custom_art(x, y, w, h, time, seed, is_hero),
    }

    // Subtle dark vignette at bottom for text legibility
    draw_vertical_gradient(
        x,
        y + h * 0.48,
        w,
        h * 0.52,
        with_alpha(palette::BG, 0.0),
        with_alpha(palette::BG, if is_hero { 0.62 } else { 0.58 }),
    );
}

fn draw_stillbell_photo(
    assets: &StillBellAssets,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    is_hero: bool,
    scene: usize,
) {
    if is_hero {
        // Fill base with warm obsidian surface, frame the StillBell key art cleanly on the right
        draw_rectangle(x, y, w, h, palette::SURFACE);
        let (tex, aspect_mult, fx, fy) = assets.hero_scene(scene);
        let art_w = (h * aspect_mult).min(w * 0.66).max(w * 0.48);
        let art_x = x + w - art_w;
        draw_texture_cover(tex, art_x, y, art_w, h, fx, fy, WHITE);

        // Warm obsidian seamless horizontal blend from left panel into the StillBell scene
        let fade_w = (art_w * 0.36).clamp(90.0, 170.0);
        draw_horizontal_gradient(
            art_x - 2.0,
            y,
            fade_w,
            h,
            palette::SURFACE,
            with_alpha(palette::SURFACE, 0.0),
        );
        // Subtle warm amber atmosphere tint tying photo to tovie.it.com palette
        draw_radial_glow(
            x + w * 0.80,
            y + h * 0.45,
            art_w * 0.42,
            h * 0.55,
            with_alpha(palette::ACCENT, 0.09),
        );
    } else {
        // Library card banner uses the ultra-wide torchlit Bell Tower panorama
        draw_texture_cover(&assets.panorama, x, y, w, h, 0.50, 0.38, WHITE);
        // Gentle warm dark top/side polish so badges stay super legible
        draw_vertical_gradient(
            x,
            y,
            w,
            h * 0.42,
            with_alpha(palette::BG, 0.38),
            with_alpha(palette::BG, 0.0),
        );
    }
}

fn draw_social_rejects(x: f32, y: f32, w: f32, h: f32, time: f32, is_hero: bool) {
    draw_vertical_gradient(
        x,
        y,
        w,
        h,
        palette::hex(0x1b1511, 1.0),
        palette::hex(0x0f0c09, 1.0),
    );

    let gx = x + w * if is_hero { 0.74 } else { 0.55 };
    let gy = y + h * 0.36;
    draw_radial_glow(gx, gy, w * 0.40, h * 0.55, with_alpha(palette::ACCENT2, 0.26));

    let cols = if is_hero { 16 } else { 11 };
    let bw = (w * if is_hero { 0.52 } else { 0.86 }) / cols as f32;
    let start_x = x + w * if is_hero { 0.46 } else { 0.07 };
    let heights = [
        0.24, 0.42, 0.35, 0.58, 0.48, 0.30, 0.64, 0.52, 0.38, 0.46, 0.28, 0.55, 0.40, 0.32, 0.48,
        0.25,
    ];
    for i in 0..cols {
        let bh = h * heights[i % heights.len()];
        let bx = start_x + i as f32 * bw;
        let by = y + h - bh;
        let shade = if i % 2 == 0 {
            palette::hex(0x241b13, 1.0)
        } else {
            palette::hex(0x1d1610, 1.0)
        };
        draw_rectangle(bx + 1.0, by, bw - 2.0, bh, shade);
        draw_rectangle(bx + 1.0, by, bw - 2.0, 3.0, with_alpha(palette::ACCENT, 0.35));

        if i % 2 == 1 && bh > h * 0.34 {
            let win_s = (bw * 0.28).clamp(3.0, 7.0);
            let glow = 0.7 + 0.25 * (time * 2.2 + i as f32).sin();
            draw_rectangle(
                bx + bw * 0.36,
                by + 12.0,
                win_s,
                win_s,
                with_alpha(palette::ACCENT3, glow),
            );
            if bh > h * 0.50 {
                draw_rectangle(
                    bx + bw * 0.36,
                    by + 26.0,
                    win_s,
                    win_s,
                    with_alpha(palette::ACCENT, glow * 0.8),
                );
            }
        }
    }

    for i in 0..8 {
        let phase = (time * 0.25 + i as f32 * 0.19) % 1.0;
        let ex = start_x + ((i * 53) % 100) as f32 / 100.0 * (w * 0.5);
        let ey = y + h * (0.92 - phase * 0.72);
        let alpha = (1.0 - phase) * 0.7;
        draw_rectangle(ex, ey, 3.0, 3.0, with_alpha(palette::ACCENT3, alpha));
    }
}

fn draw_tonebox_art(
    assets: &StillBellAssets,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    time: f32,
    is_hero: bool,
) {
    draw_vertical_gradient(
        x,
        y,
        w,
        h,
        palette::hex(0x16120e, 1.0),
        palette::hex(0x0c0907, 1.0),
    );
    let cx = x + w * if is_hero { 0.76 } else { 0.56 };
    let cy = y + h * 0.48;
    draw_radial_glow(cx, cy, w * 0.34, h * 0.56, with_alpha(palette::ACCENT, 0.24));
    draw_radial_glow(cx, cy, w * 0.18, h * 0.32, with_alpha(palette::ACCENT3, 0.18));

    // Animated equalizer bars behind the Tonebox icon
    let bar_count = if is_hero { 18 } else { 11 };
    let span_w = w * if is_hero { 0.44 } else { 0.76 };
    let bx0 = cx - span_w * 0.5;
    let bw = (span_w / bar_count as f32) * 0.58;
    for i in 0..bar_count {
        let phase = time * 2.4 + i as f32 * 0.55;
        let amp = 0.18 + 0.24 * (phase.sin() * 0.5 + 0.5);
        let bh = h * amp;
        let bx = bx0 + i as f32 * (span_w / bar_count as f32);
        let by = cy - bh * 0.5;
        draw_rounded_rect(bx, by, bw, bh, 3.0, with_alpha(palette::ACCENT, 0.22));
    }

    // Concentric acoustic rings (sized strictly inside banner height)
    let pulse = (time * 1.6).sin() * 2.0;
    let icon_size = if is_hero {
        (h * 0.52).clamp(86.0, 140.0)
    } else {
        (h * 0.52).clamp(48.0, 62.0)
    };
    let max_ring_r = (h * 0.44).max(icon_size * 0.54);
    draw_circle_lines(
        cx,
        cy,
        (icon_size * 0.60 + pulse).min(max_ring_r * 0.82),
        1.2,
        with_alpha(palette::ACCENT3, 0.34),
    );
    draw_circle_lines(
        cx,
        cy,
        (icon_size * 0.74 - pulse * 0.5).min(max_ring_r),
        1.0,
        with_alpha(palette::ACCENT, 0.20),
    );

    // Real Tonebox emblem icon
    let ix = cx - icon_size * 0.5;
    let iy = cy - icon_size * 0.5;
    draw_rounded_rect(
        ix - 4.0,
        iy - 4.0,
        icon_size + 8.0,
        icon_size + 8.0,
        18.0,
        with_alpha(palette::BG, 0.78),
    );
    draw_texture_ex(
        &assets.tonebox_icon,
        ix,
        iy,
        WHITE,
        DrawTextureParams {
            dest_size: Some(vec2(icon_size, icon_size)),
            ..Default::default()
        },
    );
    draw_rounded_rect_lines(
        ix - 4.0,
        iy - 4.0,
        icon_size + 8.0,
        icon_size + 8.0,
        18.0,
        1.4,
        with_alpha(palette::ACCENT3, 0.72),
    );
}

fn draw_tovie_toolbox(x: f32, y: f32, w: f32, h: f32, time: f32, is_hero: bool) {
    draw_vertical_gradient(
        x,
        y,
        w,
        h,
        palette::hex(0x1c150f, 1.0),
        palette::hex(0x110d0a, 1.0),
    );
    let cx = x + w * if is_hero { 0.75 } else { 0.62 };
    let cy = y + h * 0.48;
    draw_radial_glow(cx, cy, w * 0.32, h * 0.48, with_alpha(palette::ACCENT, 0.22));

    let step = 18.0;
    let mut gx = x + 12.0;
    while gx < x + w - 8.0 {
        draw_line(gx, y, gx, y + h, 1.0, with_alpha(palette::TXT, 0.04));
        gx += step;
    }
    let mut gy = y + 12.0;
    while gy < y + h - 8.0 {
        draw_line(x, gy, x + w, gy, 1.0, with_alpha(palette::TXT, 0.04));
        gy += step;
    }

    let unit = h * 0.22;
    let pulse = (time * 1.4).sin() * 2.0;
    draw_rounded_rect(
        cx - unit * 1.4,
        cy - unit * 0.8 + pulse * 0.5,
        unit * 1.35,
        unit * 1.35,
        8.0,
        palette::SURFACE2,
    );
    draw_rounded_rect_lines(
        cx - unit * 1.4,
        cy - unit * 0.8 + pulse * 0.5,
        unit * 1.35,
        unit * 1.35,
        8.0,
        1.5,
        with_alpha(palette::ACCENT, 0.75),
    );

    draw_rounded_rect(
        cx + unit * 0.15,
        cy - unit * 0.45 - pulse * 0.5,
        unit * 1.2,
        unit * 1.2,
        8.0,
        with_alpha(palette::ACCENT2, 0.24),
    );
    draw_rounded_rect_lines(
        cx + unit * 0.15,
        cy - unit * 0.45 - pulse * 0.5,
        unit * 1.2,
        unit * 1.2,
        8.0,
        1.5,
        with_alpha(palette::ACCENT3, 0.85),
    );

    draw_line(
        cx - unit * 0.05,
        cy,
        cx + unit * 0.15,
        cy,
        2.0,
        palette::ACCENT3,
    );
    draw_circle(cx - unit * 0.72, cy - unit * 0.12 + pulse * 0.5, 4.5, palette::ACCENT3);
    draw_circle(cx + unit * 0.75, cy + unit * 0.15 - pulse * 0.5, 4.5, palette::ACCENT);
}

fn draw_tovie_sync(x: f32, y: f32, w: f32, h: f32, time: f32, is_hero: bool) {
    draw_vertical_gradient(
        x,
        y,
        w,
        h,
        palette::hex(0x1a140f, 1.0),
        palette::hex(0x0f0b08, 1.0),
    );
    let cx = x + w * if is_hero { 0.74 } else { 0.56 };
    let cy = y + h * 0.48;
    draw_radial_glow(cx, cy, w * 0.34, h * 0.52, with_alpha(palette::ACCENT3, 0.20));

    let r1 = h * 0.20;
    let r2 = h * 0.34;
    let r3 = h * 0.47;
    draw_circle_lines(cx, cy, r1, 1.6, with_alpha(palette::ACCENT3, 0.65));
    draw_circle_lines(cx, cy, r2, 1.2, with_alpha(palette::ACCENT, 0.40));
    draw_circle_lines(cx, cy, r3, 1.0, with_alpha(palette::ACCENT2, 0.24));

    for i in 0..3 {
        let r = [r1, r2, r3][i];
        let speed = [0.9, -0.6, 0.45][i];
        let ang = time * speed + i as f32 * 2.1;
        let nx = cx + ang.cos() * r;
        let ny = cy + ang.sin() * r;
        draw_circle(nx, ny, 4.2 - i as f32 * 0.6, palette::ACCENT3);
    }
    draw_circle(cx, cy, 6.0, palette::ACCENT);
}

fn draw_social_companion(x: f32, y: f32, w: f32, h: f32, time: f32, is_hero: bool) {
    draw_vertical_gradient(
        x,
        y,
        w,
        h,
        palette::hex(0x1e1610, 1.0),
        palette::hex(0x100c08, 1.0),
    );
    let cx = x + w * if is_hero { 0.74 } else { 0.52 };
    let cy = y + h * 0.52;
    draw_radial_glow(cx, cy, w * 0.36, h * 0.5, with_alpha(palette::ACCENT2, 0.22));

    for layer in 0..3 {
        let amp = (8.0 + layer as f32 * 5.0).min(h * 0.14);
        let base_y = y + h * (0.48 + layer as f32 * 0.14);
        let col = match layer {
            0 => with_alpha(palette::ACCENT3, 0.58),
            1 => with_alpha(palette::ACCENT, 0.40),
            _ => with_alpha(palette::ACCENT2, 0.28),
        };
        let steps = 28;
        for s in 0..steps {
            let t0 = s as f32 / steps as f32;
            let t1 = (s + 1) as f32 / steps as f32;
            let x0 = x + w * t0;
            let x1 = x + w * t1;
            let y0 = base_y + (t0 * 6.0 + time * 1.1 + layer as f32 * 1.3).sin() * amp;
            let y1 = base_y + (t1 * 6.0 + time * 1.1 + layer as f32 * 1.3).sin() * amp;
            draw_line(x0, y0, x1, y1, 2.0, col);
        }
    }

    let pulse = 0.6 + 0.4 * (time * 2.0).sin();
    draw_circle_lines(
        cx,
        cy - h * 0.12,
        12.0 + pulse * 6.0,
        1.5,
        with_alpha(palette::ACCENT3, 0.35 * (1.0 - pulse * 0.4)),
    );
    draw_circle(cx, cy - h * 0.12, 5.5, palette::ACCENT3);
}

fn draw_custom_art(x: f32, y: f32, w: f32, h: f32, time: f32, seed: u32, is_hero: bool) {
    draw_vertical_gradient(
        x,
        y,
        w,
        h,
        palette::hex(0x1b1510, 1.0),
        palette::hex(0x0f0b08, 1.0),
    );
    let cx = x + w * if is_hero { 0.74 } else { 0.55 };
    let cy = y + h * 0.48;
    draw_radial_glow(cx, cy, w * 0.34, h * 0.52, with_alpha(palette::ACCENT, 0.22));

    let sides = 5 + (seed % 3) as usize;
    let r = h * 0.30;
    let rot = time * 0.25 + seed as f32;
    for i in 0..sides {
        let a0 = rot + (i as f32 / sides as f32) * std::f32::consts::TAU;
        let a1 = rot + ((i + 1) as f32 / sides as f32) * std::f32::consts::TAU;
        draw_line(
            cx + a0.cos() * r,
            cy + a0.sin() * r,
            cx + a1.cos() * r,
            cy + a1.sin() * r,
            2.0,
            with_alpha(palette::ACCENT3, 0.65),
        );
    }
    draw_circle(cx, cy, 5.0, palette::ACCENT);
}

/// Clean procedural brand mark for the sidebar header (geometric warm monogram).
pub fn draw_brand_mark(x: f32, y: f32, size: f32) {
    draw_rounded_rect(x, y, size, size, 9.0, palette::SURFACE2);
    draw_rounded_rect_lines(x, y, size, size, 9.0, 1.4, with_alpha(palette::ACCENT, 0.75));
    let cx = x + size * 0.5;
    let cy = y + size * 0.5;
    let r = size * 0.26;
    draw_triangle(
        vec2(cx - r * 0.75, cy - r * 0.85),
        vec2(cx + r * 0.95, cy),
        vec2(cx - r * 0.75, cy + r * 0.85),
        palette::ACCENT3,
    );
    draw_circle(cx - r * 0.75, cy, 2.2, palette::ACCENT2);
}
