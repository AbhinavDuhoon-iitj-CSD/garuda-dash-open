//! BeautyLine-inspired neon-outline vector icons and one-time cached smooth
//! dithered atmospheric backdrop textures for Garuda Dragonized Translucent UI.

use std::f32::consts::TAU;

use egui::{Align2, Color32, ColorImage, FontId, Painter, Pos2, Rect, Rounding, Stroke, TextureHandle, Vec2};

use crate::theme::{self, ThemeMode, ThemePalette};

/// Procedural backdrop texture dimensions (bilinear-filtered, cached once).
pub const BACKDROP_W: usize = 512;
pub const BACKDROP_H: usize = 320;

/// Compute a smooth, low-discrepancy deterministic hash in `[-1.0, 1.0]` for
/// subtle ±1 LSB dithering that eliminates 8-bit gradient banding.
fn dither_noise(x: usize, y: usize, channel: usize) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263))
        .wrapping_add((channel as u32).wrapping_mul(2_246_822_519));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    ((h & 0xFFFF) as f32 / 32_767.5) - 1.0
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn rgb_linear(r: u8, g: u8, b: u8) -> [f32; 3] {
    [
        srgb_to_linear(r as f32 / 255.0),
        srgb_to_linear(g as f32 / 255.0),
        srgb_to_linear(b as f32 / 255.0),
    ]
}

struct MeshStop {
    x: f32,
    y: f32,
    radius: f32,
    strength: f32,
    color: [f32; 3],
}

/// Generate a silky, dithered multi-point mesh gradient inspired by Garuda
/// Dragonized's blurred desktop wallpaper (cached once at startup — zero
/// per-frame CPU cost).
pub fn generate_backdrop_image(mode: ThemeMode) -> ColorImage {
    let (base, stops) = match mode {
        ThemeMode::Dark => (
            // Luminous midnight-indigo base `#1C1E30`
            rgb_linear(0x1C, 0x1E, 0x30),
            vec![
                // Subtle misty violet upper-left `#2E224A`
                MeshStop {
                    x: 0.16,
                    y: 0.18,
                    radius: 0.62,
                    strength: 0.88,
                    color: rgb_linear(0x2E, 0x22, 0x4A),
                },
                // Soft magenta warmth upper-center-right `#42214B`
                MeshStop {
                    x: 0.72,
                    y: 0.16,
                    radius: 0.56,
                    strength: 0.72,
                    color: rgb_linear(0x42, 0x21, 0x4B),
                },
                // Whisper of cool steel-cyan lower-right `#1B3147`
                MeshStop {
                    x: 0.82,
                    y: 0.82,
                    radius: 0.64,
                    strength: 0.84,
                    color: rgb_linear(0x1B, 0x31, 0x47),
                },
                // Gentle deep indigo-violet lift lower-left `#24213B`
                MeshStop {
                    x: 0.24,
                    y: 0.84,
                    radius: 0.58,
                    strength: 0.56,
                    color: rgb_linear(0x24, 0x21, 0x3B),
                },
            ],
        ),
        ThemeMode::Light => (
            // Airy frosted ice-lavender canvas `#ECEFF7`
            rgb_linear(0xEC, 0xEF, 0xF7),
            vec![
                // Whisper-soft pastel violet upper-left
                MeshStop {
                    x: 0.18,
                    y: 0.20,
                    radius: 0.64,
                    strength: 0.62,
                    color: rgb_linear(0xE6, 0xDF, 0xF6),
                },
                // Pastel rose-magenta warmth upper-right
                MeshStop {
                    x: 0.76,
                    y: 0.18,
                    radius: 0.58,
                    strength: 0.52,
                    color: rgb_linear(0xF3, 0xE0, 0xF1),
                },
                // Soft sky-blue atmospheric mist lower-right
                MeshStop {
                    x: 0.80,
                    y: 0.82,
                    radius: 0.65,
                    strength: 0.65,
                    color: rgb_linear(0xD8, 0xEC, 0xF8),
                },
                // Cool periwinkle breath lower-left
                MeshStop {
                    x: 0.22,
                    y: 0.80,
                    radius: 0.54,
                    strength: 0.44,
                    color: rgb_linear(0xE1, 0xE8, 0xF8),
                },
            ],
        ),
    };

    let mut pixels = Vec::with_capacity(BACKDROP_W * BACKDROP_H * 4);
    let aspect = BACKDROP_W as f32 / BACKDROP_H as f32;

    for y in 0..BACKDROP_H {
        let v = (y as f32 + 0.5) / BACKDROP_H as f32;
        for x in 0..BACKDROP_W {
            let u = (x as f32 + 0.5) / BACKDROP_W as f32;
            let mut acc = base;

            for stop in &stops {
                let dx = (u - stop.x) * aspect;
                let dy = v - stop.y;
                let dist_sq = dx * dx + dy * dy;
                let inv_sigma_sq = 1.0 / (stop.radius * stop.radius * 0.65);
                let w = (-dist_sq * inv_sigma_sq).exp() * stop.strength;
                let w = w.clamp(0.0, 1.0);
                acc[0] = acc[0] * (1.0 - w) + stop.color[0] * w;
                acc[1] = acc[1] * (1.0 - w) + stop.color[1] * w;
                acc[2] = acc[2] * (1.0 - w) + stop.color[2] * w;
            }

            let d0 = dither_noise(x, y, 0) / 255.0;
            let d1 = dither_noise(x, y, 1) / 255.0;
            let d2 = dither_noise(x, y, 2) / 255.0;
            let r = ((linear_to_srgb(acc[0]) + d0).clamp(0.0, 1.0) * 255.0).round() as u8;
            let g = ((linear_to_srgb(acc[1]) + d1).clamp(0.0, 1.0) * 255.0).round() as u8;
            let b = ((linear_to_srgb(acc[2]) + d2).clamp(0.0, 1.0) * 255.0).round() as u8;
            pixels.extend_from_slice(&[r, g, b, 255]);
        }
    }

    ColorImage::from_rgba_unmultiplied([BACKDROP_W, BACKDROP_H], &pixels)
}

/// Paint the exact UV slice of the cached atmospheric backdrop texture behind a
/// panel rect so translucent smoky-glass surfaces float seamlessly over one
/// continuous wallpaper mesh.
pub fn paint_backdrop_slice(
    painter: &Painter,
    texture: Option<&TextureHandle>,
    panel_rect: Rect,
    window_rect: Rect,
    fallback_fill: Color32,
) {
    let Some(tex) = texture else {
        painter.rect_filled(panel_rect, Rounding::ZERO, fallback_fill);
        return;
    };
    let ww = window_rect.width().max(1.0);
    let wh = window_rect.height().max(1.0);
    let u0 = ((panel_rect.left() - window_rect.left()) / ww).clamp(0.0, 1.0);
    let v0 = ((panel_rect.top() - window_rect.top()) / wh).clamp(0.0, 1.0);
    let u1 = ((panel_rect.right() - window_rect.left()) / ww).clamp(0.0, 1.0);
    let v1 = ((panel_rect.bottom() - window_rect.top()) / wh).clamp(0.0, 1.0);
    painter.image(
        tex.id(),
        panel_rect,
        Rect::from_min_max(Pos2::new(u0, v0), Pos2::new(u1, v1)),
        Color32::WHITE,
    );
}

#[derive(Clone, Copy)]
enum KnownSite {
    Google,
    GitHub,
    RustDocs,
    Wikipedia,
}

fn classify_pin(url: &str) -> Option<KnownSite> {
    let lower = url.to_ascii_lowercase();
    if lower.contains("google.") {
        Some(KnownSite::Google)
    } else if lower.contains("github.") {
        Some(KnownSite::GitHub)
    } else if lower.contains("rust-lang.") || lower.contains("docs.rs") {
        Some(KnownSite::RustDocs)
    } else if lower.contains("wikipedia.") {
        Some(KnownSite::Wikipedia)
    } else {
        None
    }
}

/// Accent color for a pin's BeautyLine neon-outline glyph.
pub fn pin_accent(url: &str, palette: ThemePalette) -> Color32 {
    match classify_pin(url) {
        Some(KnownSite::Google) => palette.cyan,
        Some(KnownSite::GitHub) => {
            if palette.is_dark {
                Color32::from_rgb(0xE0, 0x40, 0xFB)
            } else {
                Color32::from_rgb(0xA2, 0x1C, 0xAF)
            }
        }
        Some(KnownSite::RustDocs) => palette.status_warning,
        Some(KnownSite::Wikipedia) => palette.status_positive,
        None => {
            let swatches_dark = [
                Color32::from_rgb(0x00, 0xD4, 0xFF),
                Color32::from_rgb(0xC5, 0x0E, 0xD2),
                Color32::from_rgb(0x8B, 0x5C, 0xF6),
                Color32::from_rgb(0x38, 0xEF, 0x7D),
                Color32::from_rgb(0xFF, 0x8A, 0x2B),
                Color32::from_rgb(0xFF, 0x38, 0x64),
            ];
            let swatches_light = [
                Color32::from_rgb(0x00, 0x99, 0xCC),
                Color32::from_rgb(0xB8, 0x0E, 0xC4),
                Color32::from_rgb(0x7C, 0x3A, 0xED),
                Color32::from_rgb(0x05, 0x96, 0x69),
                Color32::from_rgb(0xEA, 0x58, 0x0C),
                Color32::from_rgb(0xE1, 0x1D, 0x48),
            ];
            let hash = url
                .bytes()
                .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
            if palette.is_dark {
                swatches_dark[hash % swatches_dark.len()]
            } else {
                swatches_light[hash % swatches_light.len()]
            }
        }
    }
}

/// Paint a BeautyLine-inspired neon-outline icon inside a sleek translucent
/// rounded-square glass container (`radius 12px`, subtle colored hairline on hover).
#[allow(clippy::too_many_arguments)]
pub fn paint_beauty_pin_icon(
    painter: &Painter,
    center: Pos2,
    box_size: f32,
    url: &str,
    title: &str,
    hovered: bool,
    palette: ThemePalette,
) {
    let rect = Rect::from_center_size(center, Vec2::splat(box_size));
    let radius = (box_size * 0.31).min(12.0);
    let accent = pin_accent(url, palette);
    let fill_base = if hovered {
        palette.glass_hover
    } else {
        palette.glass_rest
    };
    let tint_mix = if hovered {
        if palette.is_dark { 0.16 } else { 0.10 }
    } else if palette.is_dark {
        0.07
    } else {
        0.05
    };
    let fill = theme::lerp_color(fill_base, accent, tint_mix);
    let border_color = if hovered {
        accent.linear_multiply(if palette.is_dark { 0.72 } else { 0.58 })
    } else {
        theme::lerp_color(palette.hairline, accent, if palette.is_dark { 0.24 } else { 0.18 })
    };

    theme::paint_glass_surface(
        painter,
        rect,
        radius,
        fill,
        Stroke::new(1.0_f32, border_color),
        palette.top_catchlight,
        if hovered { 0.45 } else { 0.18 },
    );

    let r = box_size * 0.24;
    let stroke = Stroke::new(1.5_f32, accent);
    match classify_pin(url) {
        Some(KnownSite::Google) => draw_globe_glyph(painter, center, r, stroke),
        Some(KnownSite::GitHub) => draw_code_brackets_glyph(painter, center, r, stroke),
        Some(KnownSite::RustDocs) => draw_gear_spark_glyph(painter, center, r, stroke),
        Some(KnownSite::Wikipedia) => draw_book_glyph(painter, center, r, stroke),
        None => draw_monogram_badge(painter, center, title, accent, box_size),
    }
}

/// Paint the matching BeautyLine-inspired `+` Add icon container.
pub fn paint_beauty_add_icon(
    painter: &Painter,
    center: Pos2,
    box_size: f32,
    hovered: bool,
    palette: ThemePalette,
) {
    let rect = Rect::from_center_size(center, Vec2::splat(box_size));
    let radius = (box_size * 0.31).min(12.0);
    let fg = if hovered {
        palette.cyan
    } else {
        palette.text_secondary
    };
    let border = if hovered {
        Stroke::new(1.0_f32, palette.cyan.linear_multiply(0.65))
    } else {
        Stroke::new(1.0_f32, palette.hairline)
    };
    theme::paint_glass_surface(
        painter,
        rect,
        radius,
        if hovered {
            palette.glass_hover
        } else {
            palette.glass_rest.linear_multiply(0.75)
        },
        border,
        palette.top_catchlight,
        if hovered { 0.35 } else { 0.12 },
    );

    let r = box_size * 0.18;
    let s = Stroke::new(1.6_f32, fg);
    painter.line_segment([Pos2::new(center.x - r, center.y), Pos2::new(center.x + r, center.y)], s);
    painter.line_segment([Pos2::new(center.x, center.y - r), Pos2::new(center.x, center.y + r)], s);
}

fn draw_globe_glyph(painter: &Painter, c: Pos2, r: f32, stroke: Stroke) {
    painter.circle_stroke(c, r, stroke);
    // Equator
    painter.line_segment(
        [Pos2::new(c.x - r, c.y), Pos2::new(c.x + r, c.y)],
        stroke,
    );
    // Left and right meridian arcs
    for sign in [-1.0_f32, 1.0_f32] {
        let pts: Vec<Pos2> = (0..=10)
            .map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * (i as f32 / 10.0);
                Pos2::new(c.x + sign * a.cos() * r * 0.48, c.y + a.sin() * r)
            })
            .collect();
        painter.add(egui::Shape::line(pts, stroke));
    }
}

fn draw_code_brackets_glyph(painter: &Painter, c: Pos2, r: f32, stroke: Stroke) {
    // `<`
    painter.line_segment(
        [Pos2::new(c.x - r * 0.46, c.y - r * 0.56), Pos2::new(c.x - r * 1.02, c.y)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(c.x - r * 1.02, c.y), Pos2::new(c.x - r * 0.46, c.y + r * 0.56)],
        stroke,
    );
    // `>`
    painter.line_segment(
        [Pos2::new(c.x + r * 0.46, c.y - r * 0.56), Pos2::new(c.x + r * 1.02, c.y)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(c.x + r * 1.02, c.y), Pos2::new(c.x + r * 0.46, c.y + r * 0.56)],
        stroke,
    );
    // `/`
    painter.line_segment(
        [Pos2::new(c.x - r * 0.22, c.y + r * 0.72), Pos2::new(c.x + r * 0.22, c.y - r * 0.72)],
        stroke,
    );
}

fn draw_gear_spark_glyph(painter: &Painter, c: Pos2, r: f32, stroke: Stroke) {
    let inner_r = r * 0.58;
    let outer_r = r * 1.02;
    painter.circle_stroke(c, inner_r, stroke);
    let teeth = 8usize;
    for i in 0..teeth {
        let a = (i as f32 / teeth as f32) * TAU;
        let p0 = Pos2::new(c.x + a.cos() * (inner_r + 0.4), c.y + a.sin() * (inner_r + 0.4));
        let p1 = Pos2::new(c.x + a.cos() * outer_r, c.y + a.sin() * outer_r);
        painter.line_segment([p0, p1], stroke);
    }
    painter.circle_filled(c, (r * 0.20).max(1.4), stroke.color);
}

fn draw_book_glyph(painter: &Painter, c: Pos2, r: f32, stroke: Stroke) {
    let h = r * 0.74;
    let w = r * 0.98;
    // Center spine
    painter.line_segment([Pos2::new(c.x, c.y - h * 0.75), Pos2::new(c.x, c.y + h * 0.95)], stroke);
    // Left page contour
    let left_pts = vec![
        Pos2::new(c.x, c.y - h * 0.75),
        Pos2::new(c.x - w * 0.55, c.y - h * 0.95),
        Pos2::new(c.x - w, c.y - h * 0.65),
        Pos2::new(c.x - w, c.y + h * 0.75),
        Pos2::new(c.x - w * 0.48, c.y + h * 0.58),
        Pos2::new(c.x, c.y + h * 0.95),
    ];
    painter.add(egui::Shape::line(left_pts, stroke));
    // Right page contour
    let right_pts = vec![
        Pos2::new(c.x, c.y - h * 0.75),
        Pos2::new(c.x + w * 0.55, c.y - h * 0.95),
        Pos2::new(c.x + w, c.y - h * 0.65),
        Pos2::new(c.x + w, c.y + h * 0.75),
        Pos2::new(c.x + w * 0.48, c.y + h * 0.58),
        Pos2::new(c.x, c.y + h * 0.95),
    ];
    painter.add(egui::Shape::line(right_pts, stroke));
}

fn draw_monogram_badge(painter: &Painter, c: Pos2, title: &str, accent: Color32, box_size: f32) {
    let chars: Vec<char> = title
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect();
    let label = if chars.len() >= 2 {
        chars.into_iter().collect::<String>().to_ascii_uppercase()
    } else {
        title
            .chars()
            .filter(|ch| ch.is_alphanumeric())
            .take(2)
            .collect::<String>()
            .to_ascii_uppercase()
    };
    let font_sz = (box_size * 0.34).clamp(10.0, 14.0);
    painter.text(c, Align2::CENTER_CENTER, label, FontId::proportional(font_sz), accent);
}

#[cfg(test)]
mod tests {
    use super::{generate_backdrop_image, BACKDROP_H, BACKDROP_W};
    use crate::theme::ThemeMode;

    #[test]
    fn test_backdrop_texture_dimensions_and_opaque_dither() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let img = generate_backdrop_image(mode);
            assert_eq!(img.size, [BACKDROP_W, BACKDROP_H]);
            assert!(img.pixels.iter().all(|c| c.a() == 255));
            let first = img.pixels[0];
            let mid = img.pixels[(BACKDROP_H / 2) * BACKDROP_W + BACKDROP_W / 2];
            assert_ne!(first, mid);
        }
    }
}
