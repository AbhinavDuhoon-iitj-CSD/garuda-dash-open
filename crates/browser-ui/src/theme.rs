//! Garuda Glass Dark (default) and Clean Light theme palettes, 3-tier glass material helper,
//! cross-OS chrome metrics, and embedded logo loader.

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
            Self::Dark => ThemePalette::garuda_glass_dark(),
            Self::Light => ThemePalette::clean_light(),
        }
    }

    pub fn to_session(self) -> SessionTheme {
        match self {
            SessionTheme::Dark => SessionTheme::Dark,
            SessionTheme::Light => SessionTheme::Light,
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

/// 3-tier frosted glass surface elevation rendered purely in `egui` (zero extra FBO).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassTier {
    /// Quiet shell/chrome layer (`#181B28` dark).
    Chrome,
    /// Elevated cards, active tab pill, omnibox, active segmented control thumb.
    Surface,
    /// Spotlight-style New Tab search pill and floating popovers/editors.
    Floating,
}

/// Strict 95/5 color palette:
/// - Quiet dark slate chrome and deep canvas
/// - Dragon Ember (`#FF6A00`) reserved strictly for the New Tab Search CTA and tiny active dots
/// - Cyan (`#00C1E4`) reserved strictly for links, keyboard focus rings, and quiet section labels
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub canvas_bg: Color32,
    pub chrome_bg: Color32,
    pub surface: Color32,
    pub surface_floating: Color32,
    pub surface_hover: Color32,
    pub track_bg: Color32,
    pub popover_bg: Color32,
    pub text_primary: Color32,
    pub text_active: Color32,
    pub text_muted: Color32,
    /// Dragon Ember `#FF6A00` — New Tab Search pill CTA and tiny active dots only.
    pub ember: Color32,
    /// Cyan `#00C1E4` — links, focus rings, and quiet uppercase section labels.
    pub cyan: Color32,
    pub status_positive: Color32,
    pub status_negative: Color32,
    pub border: Color32,
    pub border_hover: Color32,
    pub hairline_top: Color32,
    pub shadow_soft: Color32,
    pub shadow_deep: Color32,
    pub glow_cyan: Color32,
    pub glow_ember: Color32,
    pub is_dark: bool,
}

impl ThemePalette {
    pub const fn garuda_glass_dark() -> Self {
        Self {
            canvas_bg: Color32::from_rgb(0x16, 0x19, 0x25),
            chrome_bg: Color32::from_rgb(0x18, 0x1B, 0x28),
            surface: Color32::from_rgb(0x1E, 0x22, 0x33),
            surface_floating: Color32::from_rgb(0x22, 0x26, 0x39),
            surface_hover: Color32::from_rgb(0x29, 0x2E, 0x44),
            track_bg: Color32::from_rgb(0x12, 0x15, 0x20),
            popover_bg: Color32::from_rgb(0x35, 0x39, 0x45),
            text_primary: Color32::from_rgb(0xD3, 0xDA, 0xE3),
            text_active: Color32::from_rgb(0xFE, 0xFE, 0xFE),
            text_muted: Color32::from_rgb(0x6C, 0x71, 0x7D),
            ember: Color32::from_rgb(0xFF, 0x6A, 0x00),
            cyan: Color32::from_rgb(0x00, 0xC1, 0xE4),
            status_positive: Color32::from_rgb(0x71, 0xF7, 0x9F),
            status_negative: Color32::from_rgb(0xED, 0x25, 0x4E),
            border: Color32::from_rgba_premultiplied(255, 255, 255, 20),
            border_hover: Color32::from_rgba_premultiplied(255, 255, 255, 42),
            hairline_top: Color32::from_rgba_premultiplied(255, 255, 255, 31),
            shadow_soft: Color32::from_rgba_premultiplied(0, 0, 0, 48),
            shadow_deep: Color32::from_rgba_premultiplied(0, 0, 0, 74),
            glow_cyan: Color32::from_rgba_premultiplied(0, 14, 17, 18),
            glow_ember: Color32::from_rgba_premultiplied(12, 5, 0, 12),
            is_dark: true,
        }
    }

    pub const fn clean_light() -> Self {
        Self {
            canvas_bg: Color32::from_rgb(0xF4, 0xF6, 0xFA),
            chrome_bg: Color32::from_rgb(0xED, 0xF0, 0xF5),
            surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            surface_floating: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            surface_hover: Color32::from_rgb(0xE8, 0xEC, 0xF4),
            track_bg: Color32::from_rgb(0xDF, 0xE4, 0xEE),
            popover_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            text_primary: Color32::from_rgb(0x25, 0x29, 0x36),
            text_active: Color32::from_rgb(0x0F, 0x12, 0x1B),
            text_muted: Color32::from_rgb(0x66, 0x6A, 0x73),
            ember: Color32::from_rgb(0xFF, 0x6A, 0x00),
            cyan: Color32::from_rgb(0x00, 0x99, 0xB8),
            status_positive: Color32::from_rgb(0x16, 0xA3, 0x4A),
            status_negative: Color32::from_rgb(0xDC, 0x26, 0x26),
            border: Color32::from_rgba_premultiplied(15, 18, 27, 22),
            border_hover: Color32::from_rgba_premultiplied(15, 18, 27, 46),
            hairline_top: Color32::from_rgba_premultiplied(255, 255, 255, 200),
            shadow_soft: Color32::from_rgba_premultiplied(15, 18, 27, 16),
            shadow_deep: Color32::from_rgba_premultiplied(15, 18, 27, 28),
            glow_cyan: Color32::from_rgba_premultiplied(0, 12, 16, 12),
            glow_ember: Color32::from_rgba_premultiplied(14, 6, 0, 10),
            is_dark: false,
        }
    }

    pub fn clear_color_gl(&self) -> [f32; 4] {
        [
            self.chrome_bg.r() as f32 / 255.0,
            self.chrome_bg.g() as f32 / 255.0,
            self.chrome_bg.b() as f32 / 255.0,
            1.0,
        ]
    }
}

/// Logical height of row 1 (tab strip): `38px` on macOS (aligned with native traffic lights),
/// `34px` on Linux/Windows.
#[cfg(target_os = "macos")]
pub const TAB_BAR_HEIGHT: f32 = 38.0;
#[cfg(not(target_os = "macos"))]
pub const TAB_BAR_HEIGHT: f32 = 34.0;

/// Left padding reserved for native macOS traffic-light window controls.
#[cfg(target_os = "macos")]
pub const MACOS_TRAFFIC_LIGHT_PAD: f32 = 76.0;
#[cfg(not(target_os = "macos"))]
pub const MACOS_TRAFFIC_LIGHT_PAD: f32 = 0.0;

/// Logical height of row 2 (navigation + centered omnibox bar).
pub const NAV_BAR_HEIGHT: f32 = 40.0;
/// Total logical height of the top browser chrome bar (`78px` macOS, `74px` Linux/Windows).
pub const TOP_CHROME_HEIGHT: f32 = TAB_BAR_HEIGHT + NAV_BAR_HEIGHT;
/// Logical width of the collapsible left quick-access dock rail.
pub const SIDEBAR_WIDTH: f32 = 48.0;
/// Logical width of the non-blocking right-side settings drawer.
pub const SETTINGS_WIDTH: f32 = 280.0;

const GARUDA_LOGO_BYTES: &[u8] = include_bytes!("../../../assets/garuda-logo.png");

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
    visuals.faint_bg_color = p.surface;
    visuals.extreme_bg_color = p.canvas_bg;
    visuals.override_text_color = Some(p.text_primary);
    visuals.hyperlink_color = p.cyan;
    visuals.selection.bg_fill = p.cyan.linear_multiply(0.30);
    visuals.selection.stroke = Stroke::new(1.0_f32, p.text_active);
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.window_rounding = Rounding::same(12.0);

    let rounding = Rounding::same(10.0);
    visuals.widgets.noninteractive.bg_fill = p.chrome_bg;
    visuals.widgets.noninteractive.weak_bg_fill = p.chrome_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_muted);
    visuals.widgets.noninteractive.rounding = rounding;

    visuals.widgets.inactive.bg_fill = p.surface;
    visuals.widgets.inactive.weak_bg_fill = p.surface;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.rounding = rounding;

    visuals.widgets.hovered.bg_fill = p.surface_hover;
    visuals.widgets.hovered.weak_bg_fill = p.surface_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_hover);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_active);
    visuals.widgets.hovered.rounding = rounding;

    visuals.widgets.active.bg_fill = p.surface;
    visuals.widgets.active.weak_bg_fill = p.surface;
    visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, p.cyan);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_active);
    visuals.widgets.active.rounding = rounding;

    visuals.widgets.open.bg_fill = p.surface;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.cyan);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text_active);
    visuals.widgets.open.rounding = rounding;

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 4.0);
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    style.spacing.window_margin = egui::Margin::same(8.0);
    style.interaction.tooltip_delay = 0.3;
    ctx.set_style(style);
}

/// Linearly interpolate two opaque RGB colors (`t` clamped to `[0.0, 1.0]`).
pub fn blend_rgb(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    let r = (a.r() as f32 * inv + b.r() as f32 * t).round() as u8;
    let g = (a.g() as f32 * inv + b.g() as f32 * t).round() as u8;
    let bl = (a.b() as f32 * inv + b.b() as f32 * t).round() as u8;
    Color32::from_rgb(r, g, bl)
}

/// Paint a 3-tier frosted glass card/pill using soft painted shadows, a subtle top
/// specular hairline, and crisp rim contrast — no framebuffer blur or extra FBO.
pub fn paint_glass_card(
    painter: &egui::Painter,
    rect: Rect,
    rounding: f32,
    tier: GlassTier,
    focused: bool,
    hovered: bool,
    palette: ThemePalette,
) {
    let (fill, default_border) = match tier {
        GlassTier::Chrome => (palette.chrome_bg, Stroke::new(1.0_f32, palette.border)),
        GlassTier::Surface => (
            if hovered {
                palette.surface_hover
            } else {
                palette.surface
            },
            Stroke::new(
                1.0_f32,
                if hovered {
                    palette.border_hover
                } else {
                    palette.border
                },
            ),
        ),
        GlassTier::Floating => (
            if hovered {
                palette.surface_hover
            } else {
                palette.surface_floating
            },
            Stroke::new(
                1.0_f32,
                if hovered {
                    palette.border_hover
                } else {
                    palette.border
                },
            ),
        ),
    };

    let border = if focused {
        Stroke::new(1.3_f32, palette.cyan)
    } else {
        default_border
    };

    match tier {
        GlassTier::Chrome => {}
        GlassTier::Surface => {
            painter.rect_filled(
                rect.translate(Vec2::new(0.0, 2.0)),
                Rounding::same(rounding),
                palette.shadow_soft,
            );
        }
        GlassTier::Floating => {
            painter.rect_filled(
                rect.expand(1.5).translate(Vec2::new(0.0, 6.0)),
                Rounding::same(rounding + 1.5),
                palette.shadow_soft,
            );
            painter.rect_filled(
                rect.translate(Vec2::new(0.0, 2.5)),
                Rounding::same(rounding),
                palette.shadow_deep,
            );
        }
    }

    painter.rect(rect, Rounding::same(rounding), fill, border);

    if tier != GlassTier::Chrome {
        let hl_inset = rounding * 0.65;
        if rect.width() > hl_inset * 2.0 + 4.0 {
            painter.line_segment(
                [
                    Pos2::new(rect.left() + hl_inset, rect.top() + 0.75),
                    Pos2::new(rect.right() - hl_inset, rect.top() + 0.75),
                ],
                Stroke::new(1.0_f32, palette.hairline_top),
            );
        }
    }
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
    painter.circle_filled(center, r, palette.surface);
    painter.circle_stroke(center, r, Stroke::new(1.5_f32, palette.cyan));

    let beak = [
        Pos2::new(center.x - r * 0.55, center.y + r * 0.35),
        Pos2::new(center.x - r * 0.1, center.y - r * 0.52),
        Pos2::new(center.x + r * 0.58, center.y - r * 0.12),
        Pos2::new(center.x + r * 0.22, center.y + r * 0.42),
    ];
    painter.add(egui::Shape::convex_polygon(
        beak.to_vec(),
        palette.ember,
        Stroke::new(1.0_f32, palette.cyan),
    ));
    painter.circle_filled(
        Pos2::new(center.x + r * 0.12, center.y - r * 0.12),
        r * 0.12,
        palette.text_active,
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
