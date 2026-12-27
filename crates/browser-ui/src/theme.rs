//! Garuda Linux Dragonized Translucent + Garuda Frost Light material system,
//! cross-OS chrome metrics, gradient primitives, and embedded Garuda logo loader.

use browser_tabs::session::SessionTheme;
use egui::{Color32, Pos2, Rect, Rounding, Stroke, Vec2};
use image::{imageops::FilterType, Rgba, RgbaImage};

/// Active visual theme mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn palette(self) -> ThemePalette {
        match self {
            Self::Dark => ThemePalette::garuda_dragonized_translucent(),
            Self::Light => ThemePalette::garuda_frost_light(),
        }
    }

    pub fn to_session(self) -> SessionTheme {
        match self {
            Self::Dark => SessionTheme::Dark,
            Self::Light => SessionTheme::Light,
        }
    }

    pub fn from_session(theme: SessionTheme) -> Self {
        match theme {
            SessionTheme::Dark => Self::Dark,
            SessionTheme::Light => Self::Light,
        }
    }

    pub fn winit_theme(self) -> winit::window::Theme {
        match self {
            Self::Dark => winit::window::Theme::Dark,
            Self::Light => winit::window::Theme::Light,
        }
    }
}

/// Garuda Linux Dragonized translucent palette with disciplined accent tokens.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    /// Opaque base color matching the atmospheric wallpaper (`surfman` clear color).
    pub canvas_bg: Color32,
    /// Translucent smoky-glass chrome shell layered over the atmospheric backdrop.
    pub chrome_bg: Color32,
    pub glass_rest: Color32,
    pub glass_hover: Color32,
    pub glass_floating: Color32,
    pub recessed_bg: Color32,
    pub popover_bg: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_disabled: Color32,
    /// Garuda Sweet Magenta-Violet (`#C50ED2` dark / `#B80EC4` light).
    pub accent_magenta: Color32,
    /// Paired Violet for horizontal accent gradients (`#8B5CF6` dark / `#7C3AED` light).
    pub accent_violet: Color32,
    pub accent_label: Color32,
    pub accent_halo: Color32,
    /// Garuda Cyan (`#00D4FF` dark / `#0099CC` light) — focus, links, section labels.
    pub cyan: Color32,
    /// High-contrast `2px` keyboard focus ring (`>= 3:1` in both themes).
    pub focus_ring: Color32,
    /// Mint (`#38EF7D` dark / `#059669` light) — healthy / low RAM / HTTPS lock.
    pub status_positive: Color32,
    /// Amber (`#FF8A2B` dark / `#EA580C` light) — medium RAM / Rust highlight.
    pub status_warning: Color32,
    /// Rose (`#FF3864` dark / `#E11D48` light) — high RAM / close hover.
    pub status_negative: Color32,
    pub hairline: Color32,
    pub hairline_hover: Color32,
    pub divider: Color32,
    pub top_catchlight: Color32,
    pub is_dark: bool,
}

impl ThemePalette {
    /// Authentic Garuda Dragonized Translucent (Default — lighter, airy smoky-glass).
    pub fn garuda_dragonized_translucent() -> Self {
        Self {
            canvas_bg: Color32::from_rgb(0x1C, 0x1E, 0x30),
            // rgba(26, 28, 44, 0.78)
            chrome_bg: Color32::from_rgba_unmultiplied(26, 28, 44, 199),
            // rgba(38, 42, 66, 0.62)
            glass_rest: Color32::from_rgba_unmultiplied(38, 42, 66, 158),
            // rgba(52, 57, 88, 0.74)
            glass_hover: Color32::from_rgba_unmultiplied(52, 57, 88, 189),
            // Floating capsule / cards over atmospheric mesh
            glass_floating: Color32::from_rgba_unmultiplied(38, 42, 66, 178),
            recessed_bg: Color32::from_rgba_unmultiplied(18, 20, 34, 138),
            popover_bg: Color32::from_rgba_unmultiplied(30, 33, 52, 236),
            text_primary: Color32::from_rgb(0xF2, 0xF4, 0xFA),
            text_secondary: Color32::from_rgb(0xA9, 0xB1, 0xC6),
            text_disabled: Color32::from_rgb(0x6E, 0x76, 0x8E),
            accent_magenta: Color32::from_rgb(0xC5, 0x0E, 0xD2),
            accent_violet: Color32::from_rgb(0x8B, 0x5C, 0xF6),
            accent_label: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            accent_halo: Color32::from_rgba_unmultiplied(0xC5, 0x0E, 0xD2, 42),
            cyan: Color32::from_rgb(0x00, 0xD4, 0xFF),
            focus_ring: Color32::from_rgb(0x00, 0xD4, 0xFF),
            status_positive: Color32::from_rgb(0x38, 0xEF, 0x7D),
            status_warning: Color32::from_rgb(0xFF, 0x8A, 0x2B),
            status_negative: Color32::from_rgb(0xFF, 0x38, 0x64),
            // rgba(225, 220, 255, 0.13)
            hairline: Color32::from_rgba_unmultiplied(225, 220, 255, 33),
            hairline_hover: Color32::from_rgba_unmultiplied(225, 220, 255, 64),
            divider: Color32::from_rgba_unmultiplied(225, 220, 255, 24),
            // rgba(255, 255, 255, 0.22)
            top_catchlight: Color32::from_rgba_unmultiplied(255, 255, 255, 56),
            is_dark: true,
        }
    }

    /// Airy frosted ice-lavender light translucent mode.
    pub fn garuda_frost_light() -> Self {
        Self {
            canvas_bg: Color32::from_rgb(0xEC, 0xEF, 0xF7),
            // rgba(246, 248, 253, 0.78)
            chrome_bg: Color32::from_rgba_unmultiplied(246, 248, 253, 199),
            // rgba(255, 255, 255, 0.72)
            glass_rest: Color32::from_rgba_unmultiplied(255, 255, 255, 184),
            // rgba(255, 255, 255, 0.90)
            glass_hover: Color32::from_rgba_unmultiplied(255, 255, 255, 230),
            glass_floating: Color32::from_rgba_unmultiplied(255, 255, 255, 214),
            recessed_bg: Color32::from_rgba_unmultiplied(224, 229, 242, 165),
            popover_bg: Color32::from_rgba_unmultiplied(250, 251, 255, 244),
            text_primary: Color32::from_rgb(0x18, 0x1B, 0x26),
            text_secondary: Color32::from_rgb(0x4F, 0x56, 0x6B),
            text_disabled: Color32::from_rgb(0x7A, 0x82, 0x99),
            accent_magenta: Color32::from_rgb(0xB8, 0x0E, 0xC4),
            accent_violet: Color32::from_rgb(0x7C, 0x3A, 0xED),
            accent_label: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            accent_halo: Color32::from_rgba_unmultiplied(0xB8, 0x0E, 0xC4, 34),
            cyan: Color32::from_rgb(0x00, 0x99, 0xCC),
            // Darker shade on light frost canvas for > 5:1 WCAG contrast.
            focus_ring: Color32::from_rgb(0x00, 0x6B, 0x94),
            status_positive: Color32::from_rgb(0x05, 0x96, 0x69),
            status_warning: Color32::from_rgb(0xEA, 0x58, 0x0C),
            status_negative: Color32::from_rgb(0xE1, 0x1D, 0x48),
            // rgba(30, 35, 60, 0.09)
            hairline: Color32::from_rgba_unmultiplied(30, 35, 60, 23),
            hairline_hover: Color32::from_rgba_unmultiplied(30, 35, 60, 48),
            divider: Color32::from_rgba_unmultiplied(30, 35, 60, 20),
            // rgba(255, 255, 255, 0.95)
            top_catchlight: Color32::from_rgba_unmultiplied(255, 255, 255, 242),
            is_dark: false,
        }
    }

    /// Always opaque (`alpha = 1.0`) so `surfman`'s main FBO never hits GL 1286.
    pub fn clear_color_gl(&self) -> [f32; 4] {
        [
            self.canvas_bg.r() as f32 / 255.0,
            self.canvas_bg.g() as f32 / 255.0,
            self.canvas_bg.b() as f32 / 255.0,
            1.0,
        ]
    }
}

/// Platform tab-strip height: `38px` on macOS (aligned with native traffic lights),
/// `34px` on Linux/Windows.
#[cfg(target_os = "macos")]
pub const TAB_BAR_HEIGHT: f32 = 38.0;
#[cfg(not(target_os = "macos"))]
pub const TAB_BAR_HEIGHT: f32 = 34.0;

/// Left padding reserved for native macOS traffic lights (`0px` on Linux/Windows).
#[cfg(target_os = "macos")]
pub const MACOS_TRAFFIC_LIGHT_PAD: f32 = 76.0;
#[cfg(not(target_os = "macos"))]
pub const MACOS_TRAFFIC_LIGHT_PAD: f32 = 0.0;

/// Logical height of row 2 (navigation + centered capsule omnibox).
pub const NAV_BAR_HEIGHT: f32 = 40.0;
/// Total logical height of the top browser chrome (`78px` macOS, `74px` Linux/Windows).
pub const TOP_CHROME_HEIGHT: f32 = TAB_BAR_HEIGHT + NAV_BAR_HEIGHT;
/// Logical width of the collapsible left pins rail.
pub const SIDEBAR_WIDTH: f32 = 48.0;
/// Logical width of the non-blocking right settings inspector.
pub const SETTINGS_WIDTH: f32 = 280.0;

const GARUDA_LOGO_BYTES: &[u8] = include_bytes!("../../../assets/garuda-logo.png");

/// Linearly interpolate two colors (`t` clamped strictly to `[0.0, 1.0]`).
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    let r = (a.r() as f32 * inv + b.r() as f32 * t).round() as u8;
    let g = (a.g() as f32 * inv + b.g() as f32 * t).round() as u8;
    let bl = (a.b() as f32 * inv + b.b() as f32 * t).round() as u8;
    let al = (a.a() as f32 * inv + b.a() as f32 * t).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, bl, al)
}

/// Deterministic subtle pin badge tint derived from a URL/title so rail badges feel
/// calm and distinct without hardcoding site brands.
pub fn pin_tint(seed: &str, palette: ThemePalette) -> Color32 {
    let swatches = [
        Color32::from_rgb(0x3D, 0xAE, 0xE9),
        Color32::from_rgb(0x00, 0xC1, 0xE4),
        Color32::from_rgb(0x71, 0xF7, 0x9F),
        Color32::from_rgb(0xFF, 0x6A, 0x00),
        Color32::from_rgb(0x7B, 0x9C, 0xF5),
        Color32::from_rgb(0xE0, 0x7A, 0x9A),
    ];
    let hash = seed
        .bytes()
        .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
    let accent = swatches[hash % swatches.len()];
    let mix = if palette.is_dark { 0.16 } else { 0.14 };
    lerp_color(palette.glass_rest, accent, mix)
}

/// Paint a smooth horizontal gradient rounded pill via a single contour-fitted
/// triangle strip mesh (sharp anti-aliased silhouette, zero per-pixel texture cost).
pub fn paint_horizontal_gradient_pill(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    left_color: Color32,
    right_color: Color32,
) {
    let w = rect.width();
    let h = rect.height();
    if w <= 0.5 || h <= 0.5 {
        return;
    }
    let r = radius.clamp(0.0, w.min(h) * 0.5);
    let cy_top = rect.top() + r;
    let cy_bot = rect.bottom() - r;

    let mut xs = Vec::with_capacity(26);
    if r > 0.5 {
        let cap_steps = 8usize;
        for i in 0..=cap_steps {
            let t = i as f32 / cap_steps as f32;
            let x = rect.left() + r * (1.0 - (t * std::f32::consts::FRAC_PI_2).cos());
            xs.push(x);
        }
        if rect.right() - r > rect.left() + r + 1.0 {
            xs.push((rect.left() + rect.right()) * 0.5);
        }
        for i in 0..=cap_steps {
            let t = i as f32 / cap_steps as f32;
            let x = rect.right() - r + r * (t * std::f32::consts::FRAC_PI_2).sin();
            xs.push(x);
        }
    } else {
        xs.push(rect.left());
        xs.push(rect.right());
    }

    let mut mesh = egui::Mesh::default();
    let left_limit = rect.left() + r;
    let right_limit = rect.right() - r;

    for (idx, x) in xs.iter().copied().enumerate() {
        let t = ((x - rect.left()) / w).clamp(0.0, 1.0);
        let col = lerp_color(left_color, right_color, t);
        let dy = if x < left_limit {
            let dx = left_limit - x;
            (r * r - dx * dx).max(0.0).sqrt()
        } else if x > right_limit {
            let dx = x - right_limit;
            (r * r - dx * dx).max(0.0).sqrt()
        } else {
            r
        };
        let top_y = cy_top - dy;
        let bot_y = cy_bot + dy;
        mesh.colored_vertex(Pos2::new(x, top_y), col);
        mesh.colored_vertex(Pos2::new(x, bot_y), col);
        if idx > 0 {
            let b = (idx as u32) * 2;
            mesh.add_triangle(b - 2, b - 1, b);
            mesh.add_triangle(b, b - 1, b + 1);
        }
    }

    painter.add(egui::Shape::mesh(mesh));
}

/// Paint a crisp `2px` keyboard focus ring (`>= 3:1` contrast in both themes).
pub fn paint_focus_ring(painter: &egui::Painter, rect: Rect, radius: f32, palette: ThemePalette) {
    painter.rect_stroke(
        rect.expand(1.5),
        Rounding::same(radius + 1.5),
        Stroke::new(2.0_f32, palette.focus_ring),
    );
}

/// Paint a frosted glass surface purely in `egui` (zero framebuffer blur, zero extra FBO):
/// (a) soft multi-step ambient shadow, (b) frosted rounded fill,
/// (c) `1px` perimeter stroke, and (d) crisp `1px` top specular catchlight.
pub fn paint_glass_surface(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    fill: Color32,
    stroke: Stroke,
    top_catchlight: Color32,
    shadow_strength: f32,
) {
    let s = shadow_strength.clamp(0.0, 1.0);
    if s > 0.01 {
        let outer_a = (40.0 * s).round() as u8;
        let tight_a = (58.0 * s).round() as u8;
        painter.rect_filled(
            rect.expand(1.5).translate(Vec2::new(0.0, 5.0 * s + 1.0)),
            Rounding::same(radius + 1.5),
            Color32::from_rgba_unmultiplied(8, 6, 18, outer_a),
        );
        painter.rect_filled(
            rect.translate(Vec2::new(0.0, 2.0 * s + 0.5)),
            Rounding::same(radius),
            Color32::from_rgba_unmultiplied(8, 6, 18, tight_a),
        );
    }

    painter.rect(rect, Rounding::same(radius), fill, stroke);

    if top_catchlight.a() > 0 {
        let inset = (radius * 0.65).max(3.0);
        if rect.width() > inset * 2.0 + 4.0 {
            painter.line_segment(
                [
                    Pos2::new(rect.left() + inset, rect.top() + 0.75),
                    Pos2::new(rect.right() - inset, rect.top() + 0.75),
                ],
                Stroke::new(1.0_f32, top_catchlight),
            );
        }
    }
}

/// Apply the selected [`ThemeMode`] to an [`egui::Context`].
pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let p = mode.palette();
    let mut visuals = if p.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.window_fill = p.popover_bg;
    visuals.panel_fill = p.chrome_bg;
    visuals.faint_bg_color = p.glass_rest;
    visuals.extreme_bg_color = p.canvas_bg;
    visuals.override_text_color = Some(p.text_primary);
    visuals.hyperlink_color = p.cyan;
    visuals.selection.bg_fill = p.cyan.linear_multiply(0.30);
    visuals.selection.stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.window_stroke = Stroke::new(1.0_f32, p.hairline);
    visuals.window_rounding = Rounding::same(12.0);

    let rounding = Rounding::same(10.0);
    visuals.widgets.noninteractive.bg_fill = p.chrome_bg;
    visuals.widgets.noninteractive.weak_bg_fill = p.chrome_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.divider);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_secondary);
    visuals.widgets.noninteractive.rounding = rounding;

    visuals.widgets.inactive.bg_fill = p.glass_rest;
    visuals.widgets.inactive.weak_bg_fill = p.glass_rest;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.hairline);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.rounding = rounding;

    visuals.widgets.hovered.bg_fill = p.glass_hover;
    visuals.widgets.hovered.weak_bg_fill = p.glass_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.hairline_hover);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.rounding = rounding;

    visuals.widgets.active.bg_fill = p.glass_rest;
    visuals.widgets.active.weak_bg_fill = p.glass_rest;
    visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, p.cyan);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.active.rounding = rounding;

    visuals.widgets.open.bg_fill = p.glass_rest;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.cyan);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.open.rounding = rounding;

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 4.0);
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    style.spacing.window_margin = egui::Margin::same(8.0);
    style.interaction.tooltip_delay = 0.3;
    ctx.set_style(style);
}

pub struct GarudaLogo {
    pub texture_image: egui::ColorImage,
    pub window_icon: Option<winit::window::Icon>,
}

/// Load and square-crop `assets/garuda-logo.png`, returning `None` if decoding fails.
pub fn load_garuda_logo() -> Option<GarudaLogo> {
    let raw = image::load_from_memory(GARUDA_LOGO_BYTES).ok()?.into_rgba8();
    let cropped = crop_to_content(&raw);

    let tex_img = fit_into_square(&cropped, 128);
    let color_image = egui::ColorImage::from_rgba_unmultiplied(
        [tex_img.width() as usize, tex_img.height() as usize],
        tex_img.as_raw(),
    );

    let icon_img = fit_into_square(&cropped, 64);
    let window_icon = winit::window::Icon::from_rgba(icon_img.into_raw(), 64, 64).ok();

    Some(GarudaLogo {
        texture_image: color_image,
        window_icon,
    })
}

pub fn fallback_window_icon() -> Option<winit::window::Icon> {
    let size = 32u32;
    let mut img = RgbaImage::from_pixel(size, size, Rgba([0x16, 0x19, 0x25, 0xFF]));
    for y in 0..size {
        for x in 0..size {
            let nx = (x as f32 / size as f32) * 2.0 - 1.0;
            let ny = (y as f32 / size as f32) * 2.0 - 1.0;
            let dist = (nx * nx + ny * ny).sqrt();
            if dist < 0.72 && (nx + ny) < 0.45 && ny > -0.65 {
                img.put_pixel(x, y, Rgba([0xFF, 0x6A, 0x00, 0xFF]));
            }
        }
    }
    winit::window::Icon::from_rgba(img.into_raw(), size, size).ok()
}

pub fn paint_fallback_garuda_icon(painter: &egui::Painter, rect: Rect, palette: ThemePalette) {
    let center = rect.center();
    let r = rect.width().min(rect.height()) * 0.46;
    painter.circle_filled(center, r, palette.glass_rest);
    painter.circle_stroke(center, r, Stroke::new(1.4_f32, palette.cyan));

    let beak = [
        Pos2::new(center.x - r * 0.55, center.y + r * 0.35),
        Pos2::new(center.x - r * 0.1, center.y - r * 0.52),
        Pos2::new(center.x + r * 0.58, center.y - r * 0.12),
        Pos2::new(center.x + r * 0.22, center.y + r * 0.42),
    ];
    painter.add(egui::Shape::convex_polygon(
        beak.to_vec(),
        palette.accent_magenta,
        Stroke::new(1.0_f32, palette.cyan),
    ));
    painter.circle_filled(
        Pos2::new(center.x + r * 0.12, center.y - r * 0.12),
        r * 0.12,
        palette.text_primary,
    );
}

fn crop_to_content(img: &RgbaImage) -> RgbaImage {
    let (w, h) = img.dimensions();
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;

    for y in 0..h {
        for x in 0..w {
            if img.get_pixel(x, y)[3] > 8 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                found = true;
            }
        }
    }

    if !found {
        return img.clone();
    }

    let cw = (max_x - min_x + 1).max(1);
    let ch = (max_y - min_y + 1).max(1);
    let pad = (cw.max(ch) as f32 * 0.06) as u32;
    let x0 = min_x.saturating_sub(pad);
    let y0 = min_y.saturating_sub(pad);
    let x1 = (max_x + 1 + pad).min(w);
    let y1 = (max_y + 1 + pad).min(h);
    image::imageops::crop_imm(img, x0, y0, (x1 - x0).max(1), (y1 - y0).max(1)).to_image()
}

fn fit_into_square(img: &RgbaImage, side: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let scale = (side as f32 / w.max(h).max(1) as f32).min(side as f32);
    let nw = ((w as f32 * scale).round() as u32).clamp(1, side);
    let nh = ((h as f32 * scale).round() as u32).clamp(1, side);
    let resized = image::imageops::resize(img, nw, nh, FilterType::Lanczos3);

    let mut canvas = RgbaImage::from_pixel(side, side, Rgba([0, 0, 0, 0]));
    let ox = ((side - nw) / 2) as i64;
    let oy = ((side - nh) / 2) as i64;
    image::imageops::overlay(&mut canvas, &resized, ox, oy);
    canvas
}
