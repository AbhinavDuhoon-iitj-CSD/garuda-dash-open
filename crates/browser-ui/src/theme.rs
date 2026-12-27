//! Garuda Linux Sweetified dark theme palette, clean light mode, and embedded logo loader.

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
            Self::Dark => ThemePalette::garuda_dark(),
            Self::Light => ThemePalette::clean_light(),
        }
    }
}

/// Complete color palette for the Rustium browser chrome and native surfaces.
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    /// Deepest view / New Tab canvas background (`#161925` dark).
    pub view_bg: Color32,
    /// Alternate view background (`#141A21` dark).
    pub view_bg_alt: Color32,
    /// Window / chrome / sidebar background (`#181B28` dark).
    pub chrome_bg: Color32,
    /// Alternate chrome / divider background (`#2F343F` dark).
    pub chrome_alt: Color32,
    /// Button / omnibox / card surface (`#1E2233` dark).
    pub surface: Color32,
    /// Elevated hover surface (`#404552` dark).
    pub surface_alt: Color32,
    /// Tooltip / popover background (`#353945` dark).
    pub tooltip_bg: Color32,
    /// Primary text on views/windows (`#D3DAE3` dark).
    pub text_primary: Color32,
    /// Primary text on buttons (`#C3C7D1` dark).
    pub text_button: Color32,
    /// Active / selected text (`#FEFEFE` dark).
    pub text_active: Color32,
    /// Inactive / muted text (`#666A73` dark).
    pub text_muted: Color32,
    /// Selection, focus, and hover accent (`#C50ED2`).
    pub accent_magenta: Color32,
    /// Active foreground for views/tabs (`#00C1E4`).
    pub accent_cyan: Color32,
    /// Active foreground for window/buttons (`#3DAEE9`).
    pub accent_blue: Color32,
    /// View links (`#5294E2`).
    pub link_view: Color32,
    /// Button links (`#2980B9`).
    pub link_button: Color32,
    /// Positive status (`#71F79F`).
    pub status_positive: Color32,
    /// Neutral status (`#FF6A00`).
    pub status_neutral: Color32,
    /// Negative status (`#ED254E`).
    pub status_negative: Color32,
    /// Hairline border color.
    pub border: Color32,
    pub is_dark: bool,
}

impl ThemePalette {
    pub const fn garuda_dark() -> Self {
        Self {
            view_bg: Color32::from_rgb(0x16, 0x19, 0x25),
            view_bg_alt: Color32::from_rgb(0x14, 0x1A, 0x21),
            chrome_bg: Color32::from_rgb(0x18, 0x1B, 0x28),
            chrome_alt: Color32::from_rgb(0x2F, 0x34, 0x3F),
            surface: Color32::from_rgb(0x1E, 0x22, 0x33),
            surface_alt: Color32::from_rgb(0x40, 0x45, 0x52),
            tooltip_bg: Color32::from_rgb(0x35, 0x39, 0x45),
            text_primary: Color32::from_rgb(0xD3, 0xDA, 0xE3),
            text_button: Color32::from_rgb(0xC3, 0xC7, 0xD1),
            text_active: Color32::from_rgb(0xFE, 0xFE, 0xFE),
            text_muted: Color32::from_rgb(0x66, 0x6A, 0x73),
            accent_magenta: Color32::from_rgb(0xC5, 0x0E, 0xD2),
            accent_cyan: Color32::from_rgb(0x00, 0xC1, 0xE4),
            accent_blue: Color32::from_rgb(0x3D, 0xAE, 0xE9),
            link_view: Color32::from_rgb(0x52, 0x94, 0xE2),
            link_button: Color32::from_rgb(0x29, 0x80, 0xB9),
            status_positive: Color32::from_rgb(0x71, 0xF7, 0x9F),
            status_neutral: Color32::from_rgb(0xFF, 0x6A, 0x00),
            status_negative: Color32::from_rgb(0xED, 0x25, 0x4E),
            border: Color32::from_rgb(0x2F, 0x34, 0x3F),
            is_dark: true,
        }
    }

    pub const fn clean_light() -> Self {
        Self {
            view_bg: Color32::from_rgb(0xF4, 0xF6, 0xFA),
            view_bg_alt: Color32::from_rgb(0xEC, 0xEF, 0xF4),
            chrome_bg: Color32::from_rgb(0xEB, 0xEE, 0xF5),
            chrome_alt: Color32::from_rgb(0xE0, 0xE5, 0xEE),
            surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            surface_alt: Color32::from_rgb(0xE5, 0xE9, 0xF0),
            tooltip_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            text_primary: Color32::from_rgb(0x16, 0x19, 0x25),
            text_button: Color32::from_rgb(0x2E, 0x34, 0x40),
            text_active: Color32::from_rgb(0x0F, 0x12, 0x1B),
            text_muted: Color32::from_rgb(0x66, 0x6A, 0x73),
            accent_magenta: Color32::from_rgb(0xC5, 0x0E, 0xD2),
            accent_cyan: Color32::from_rgb(0x00, 0xA3, 0xC4),
            accent_blue: Color32::from_rgb(0x2B, 0x8F, 0xC7),
            link_view: Color32::from_rgb(0x29, 0x80, 0xB9),
            link_button: Color32::from_rgb(0x21, 0x6B, 0x9C),
            status_positive: Color32::from_rgb(0x16, 0xA3, 0x4A),
            status_neutral: Color32::from_rgb(0xEA, 0x58, 0x0C),
            status_negative: Color32::from_rgb(0xED, 0x25, 0x4E),
            border: Color32::from_rgb(0xD8, 0xDE, 0xE9),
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

/// Logical height of row 1 (tab strip).
pub const TAB_BAR_HEIGHT: f32 = 34.0;
/// Logical height of row 2 (navigation + omnibox bar).
pub const NAV_BAR_HEIGHT: f32 = 40.0;
/// Total logical height of the top browser chrome bar.
pub const TOP_CHROME_HEIGHT: f32 = TAB_BAR_HEIGHT + NAV_BAR_HEIGHT;
/// Logical width of the collapsible left quick-access sidebar rail.
pub const SIDEBAR_WIDTH: f32 = 48.0;
/// Logical width of the non-blocking right-side settings drawer.
pub const SETTINGS_WIDTH: f32 = 280.0;

/// Embedded Garuda logo PNG bytes from `assets/garuda-logo.png`.
const GARUDA_LOGO_BYTES: &[u8] = include_bytes!("../../../assets/garuda-logo.png");

/// Apply the selected [`ThemeMode`] to an [`egui::Context`].
pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let p = mode.palette();
    let mut visuals = if p.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.window_fill = p.tooltip_bg;
    visuals.panel_fill = p.chrome_bg;
    visuals.faint_bg_color = p.surface;
    visuals.extreme_bg_color = p.view_bg;
    visuals.override_text_color = Some(p.text_primary);
    visuals.hyperlink_color = p.link_view;
    visuals.selection.bg_fill = p.accent_magenta.linear_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0_f32, p.text_active);
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.window_rounding = Rounding::same(8.0);

    let rounding = Rounding::same(8.0);
    visuals.widgets.noninteractive.bg_fill = p.chrome_bg;
    visuals.widgets.noninteractive.weak_bg_fill = p.chrome_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_muted);
    visuals.widgets.noninteractive.rounding = rounding;

    visuals.widgets.inactive.bg_fill = p.surface;
    visuals.widgets.inactive.weak_bg_fill = p.surface;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_button);
    visuals.widgets.inactive.rounding = rounding;

    visuals.widgets.hovered.bg_fill = if p.is_dark {
        p.surface_alt.linear_multiply(0.65)
    } else {
        p.surface_alt
    };
    visuals.widgets.hovered.weak_bg_fill = visuals.widgets.hovered.bg_fill;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent_magenta);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_active);
    visuals.widgets.hovered.rounding = rounding;

    visuals.widgets.active.bg_fill = p.surface;
    visuals.widgets.active.weak_bg_fill = p.surface;
    visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, p.accent_cyan);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text_active);
    visuals.widgets.active.rounding = rounding;

    visuals.widgets.open.bg_fill = p.surface;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.accent_magenta);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text_active);
    visuals.widgets.open.rounding = rounding;

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(6.0, 4.0);
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    style.spacing.window_margin = egui::Margin::same(8.0);
    style.interaction.tooltip_delay = 0.25;
    ctx.set_style(style);
}

/// Decoded, square-cropped Garuda logo prepared for UI texture and window icon.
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

/// Build a fallback square `winit::window::Icon` using Garuda Sweetified colors.
pub fn fallback_window_icon() -> Option<winit::window::Icon> {
    let size = 32u32;
    let mut img = RgbaImage::from_pixel(size, size, Rgba([0x16, 0x19, 0x25, 0xFF]));
    for y in 0..size {
        for x in 0..size {
            let nx = (x as f32 / size as f32) * 2.0 - 1.0;
            let ny = (y as f32 / size as f32) * 2.0 - 1.0;
            let dist = (nx * nx + ny * ny).sqrt();
            if dist < 0.72 && (nx + ny) < 0.45 && ny > -0.65 {
                let t = ((nx + 1.0) * 0.5).clamp(0.0, 1.0);
                let r = (0x00 as f32 * t + 0xC5 as f32 * (1.0 - t)) as u8;
                let g = (0xC1 as f32 * t + 0x0E as f32 * (1.0 - t)) as u8;
                let b = (0xE4 as f32 * t + 0xD2 as f32 * (1.0 - t)) as u8;
                img.put_pixel(x, y, Rgba([r, g, b, 0xFF]));
            }
        }
    }
    winit::window::Icon::from_rgba(img.into_raw(), size, size).ok()
}

/// Paint a crisp vector fallback Garuda icon when no PNG texture is loaded.
pub fn paint_fallback_garuda_icon(painter: &egui::Painter, rect: Rect, palette: ThemePalette) {
    let center = rect.center();
    let r = rect.width().min(rect.height()) * 0.46;
    painter.circle_filled(center, r, palette.surface);
    painter.circle_stroke(center, r, Stroke::new(1.5_f32, palette.accent_cyan));

    let beak = [
        Pos2::new(center.x - r * 0.55, center.y + r * 0.35),
        Pos2::new(center.x - r * 0.1, center.y - r * 0.52),
        Pos2::new(center.x + r * 0.58, center.y - r * 0.12),
        Pos2::new(center.x + r * 0.22, center.y + r * 0.42),
    ];
    painter.add(egui::Shape::convex_polygon(
        beak.to_vec(),
        palette.accent_magenta,
        Stroke::new(1.0_f32, palette.accent_cyan),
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
