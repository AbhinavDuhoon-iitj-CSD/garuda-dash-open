//! Native Garuda New Tab Page (`rustium://newtab`) rendered instantly in `egui`.

use egui::{
    Align2, Color32, CursorIcon, FontId, Frame, Margin, Pos2, Rect, Rounding, Sense, Stroke,
    TextureHandle, Vec2,
};

use crate::chrome::ChromeAction;
use crate::theme::{self, ThemePalette};

/// Internal URL scheme for Rustium's instant native New Tab Page.
pub const NEWTAB_URL: &str = "rustium://newtab";

/// Configurable default search engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchEngine {
    #[default]
    DuckDuckGo,
    Google,
}

impl SearchEngine {
    pub fn label(self) -> &'static str {
        match self {
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Google => "Google",
        }
    }

    pub fn base_url(self) -> &'static str {
        match self {
            Self::DuckDuckGo => "https://duckduckgo.com/",
            Self::Google => "https://www.google.com/search",
        }
    }
}

/// Speed Dial shortcut item displayed in the 2×4 grid.
struct SpeedDialItem {
    title: &'static str,
    badge: &'static str,
    url: &'static str,
    accent: Color32,
}

const SPEED_DIAL_ITEMS: [SpeedDialItem; 8] = [
    SpeedDialItem {
        title: "Google",
        badge: "G",
        url: "https://www.google.com",
        accent: Color32::from_rgb(0x00, 0xC1, 0xE4),
    },
    SpeedDialItem {
        title: "GitHub",
        badge: "GH",
        url: "https://github.com",
        accent: Color32::from_rgb(0xC5, 0x0E, 0xD2),
    },
    SpeedDialItem {
        title: "YouTube",
        badge: "YT",
        url: "https://www.youtube.com",
        accent: Color32::from_rgb(0xED, 0x25, 0x4E),
    },
    SpeedDialItem {
        title: "Rust Docs",
        badge: "RS",
        url: "https://doc.rust-lang.org",
        accent: Color32::from_rgb(0xFF, 0x6A, 0x00),
    },
    SpeedDialItem {
        title: "Wikipedia",
        badge: "W",
        url: "https://www.wikipedia.org",
        accent: Color32::from_rgb(0x3D, 0xAE, 0xE9),
    },
    SpeedDialItem {
        title: "DuckDuckGo",
        badge: "DD",
        url: "https://duckduckgo.com",
        accent: Color32::from_rgb(0xFF, 0x6A, 0x00),
    },
    SpeedDialItem {
        title: "Hacker News",
        badge: "HN",
        url: "https://news.ycombinator.com",
        accent: Color32::from_rgb(0xFF, 0x6A, 0x00),
    },
    SpeedDialItem {
        title: "MDN Docs",
        badge: "MD",
        url: "https://developer.mozilla.org",
        accent: Color32::from_rgb(0x52, 0x94, 0xE2),
    },
];

/// Draw the centered native Garuda New Tab Page and return any triggered navigation action.
pub fn draw_newtab_page(
    ctx: &egui::Context,
    palette: ThemePalette,
    garuda_texture: Option<&TextureHandle>,
    search_text: &mut String,
    search_has_focus: &mut bool,
    search_engine: SearchEngine,
) -> Option<ChromeAction> {
    let mut action = None;

    egui::CentralPanel::default()
        .frame(Frame::none().fill(palette.view_bg))
        .show(ctx, |ui| {
            let avail = ui.available_size();
            let top_pad = ((avail.y - 430.0) * 0.36).max(28.0);
            let content_w = avail.x.clamp(320.0, 620.0);

            ui.vertical_centered(|ui| {
                ui.add_space(top_pad);

                // Garuda logo (64×64 logical)
                let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
                if let Some(tex) = garuda_texture {
                    ui.painter().image(
                        tex.id(),
                        logo_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    theme::paint_fallback_garuda_icon(ui.painter(), logo_rect, palette);
                }

                ui.add_space(10.0);

                ui.label(
                    egui::RichText::new("RUSTIUM")
                        .font(FontId::proportional(28.0))
                        .color(palette.text_active)
                        .strong(),
                );

                ui.add_space(6.0);

                // Subtle feature strip with status dots
                ui.horizontal(|ui| {
                    let strip_w = 340.0;
                    let pad = ((ui.available_width() - strip_w) * 0.5).max(0.0);
                    ui.add_space(pad);
                    feature_chip(ui, "Pure Rust Engine", palette.accent_cyan, palette);
                    ui.label(egui::RichText::new("•").color(palette.text_muted));
                    feature_chip(ui, "Low RAM", palette.status_positive, palette);
                    ui.label(egui::RichText::new("•").color(palette.text_muted));
                    feature_chip(ui, "Zero Telemetry", palette.accent_blue, palette);
                });

                ui.add_space(22.0);

                // Centered search pill (`max_width 560px`, `height 42px`) + Search button
                let search_bar_w = (content_w - 16.0).clamp(280.0, 560.0);
                let btn_w = 88.0;
                let input_outer_w = (search_bar_w - btn_w - 8.0).max(160.0);

                ui.allocate_ui_with_layout(
                    Vec2::new(search_bar_w, 42.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;

                        let border_stroke = if *search_has_focus {
                            Stroke::new(1.5_f32, palette.accent_magenta)
                        } else {
                            Stroke::new(1.0_f32, palette.border)
                        };

                        let mut submit_search = false;
                        Frame::none()
                            .fill(palette.surface)
                            .stroke(border_stroke)
                            .rounding(Rounding::same(21.0))
                            .inner_margin(Margin::symmetric(16.0, 9.0))
                            .show(ui, |ui| {
                                let inner_w = (input_outer_w - 32.0).max(100.0);
                                ui.set_min_width(inner_w);
                                ui.set_max_width(inner_w);
                                ui.set_min_height(22.0);

                                let id = ui.make_persistent_id("newtab_search_input");
                                let edit = egui::TextEdit::singleline(search_text)
                                    .id(id)
                                    .frame(false)
                                    .hint_text(
                                        egui::RichText::new(format!(
                                            "What are you looking for today? ({})",
                                            search_engine.label()
                                        ))
                                        .color(palette.text_muted),
                                    )
                                    .text_color(palette.text_active)
                                    .desired_width(inner_w)
                                    .font(FontId::proportional(14.0));

                                let resp = edit.show(ui).response;
                                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if enter && (resp.lost_focus() || resp.has_focus()) {
                                    ui.memory_mut(|m| m.stop_text_input());
                                    *search_has_focus = false;
                                    submit_search = true;
                                } else {
                                    *search_has_focus = resp.has_focus();
                                }
                            });

                        let (btn_rect, btn_resp) =
                            ui.allocate_exact_size(Vec2::new(btn_w, 42.0), Sense::click());
                        let btn_hovered = btn_resp.hovered();
                        if btn_hovered {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        let btn_fill = if btn_hovered {
                            palette.accent_cyan
                        } else {
                            palette.accent_magenta
                        };
                        ui.painter().rect_filled(btn_rect, Rounding::same(21.0), btn_fill);
                        ui.painter().text(
                            btn_rect.center(),
                            Align2::CENTER_CENTER,
                            "Search",
                            FontId::proportional(13.5),
                            Color32::WHITE,
                        );

                        if (submit_search || btn_resp.clicked()) && !search_text.trim().is_empty() {
                            action = Some(ChromeAction::Navigate(search_text.trim().to_string()));
                        }
                    },
                );

                ui.add_space(28.0);

                // 2×4 Speed Dial Cards Grid
                let cols = 4usize;
                let gap = 12.0_f32;
                let grid_w = search_bar_w;
                let card_w = ((grid_w - gap * (cols as f32 - 1.0)) / cols as f32).max(96.0);
                let card_h = 84.0_f32;

                for row in 0..2 {
                    ui.allocate_ui_with_layout(
                        Vec2::new(grid_w, card_h),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for col in 0..cols {
                                let item = &SPEED_DIAL_ITEMS[row * cols + col];
                                let (rect, resp) =
                                    ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                                let hovered = resp.hovered();
                                if hovered {
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                                let fill = if hovered {
                                    if palette.is_dark {
                                        Color32::from_rgb(0x25, 0x2A, 0x3E)
                                    } else {
                                        palette.surface_alt
                                    }
                                } else {
                                    palette.surface
                                };
                                let border = if hovered {
                                    Stroke::new(1.4_f32, palette.accent_magenta)
                                } else {
                                    Stroke::new(1.0_f32, palette.border)
                                };

                                let painter = ui.painter();
                                painter.rect(rect, Rounding::same(12.0), fill, border);

                                let badge_center = Pos2::new(rect.center().x, rect.top() + 30.0);
                                painter.circle_filled(
                                    badge_center,
                                    16.0,
                                    item.accent.linear_multiply(0.22),
                                );
                                painter.circle_stroke(
                                    badge_center,
                                    16.0,
                                    Stroke::new(1.2_f32, item.accent),
                                );
                                painter.text(
                                    badge_center,
                                    Align2::CENTER_CENTER,
                                    item.badge,
                                    FontId::proportional(11.5),
                                    if palette.is_dark {
                                        palette.text_active
                                    } else {
                                        palette.text_primary
                                    },
                                );
                                painter.text(
                                    Pos2::new(rect.center().x, rect.bottom() - 20.0),
                                    Align2::CENTER_CENTER,
                                    item.title,
                                    FontId::proportional(12.0),
                                    if hovered {
                                        palette.text_active
                                    } else {
                                        palette.text_primary
                                    },
                                );

                                if resp.clicked() {
                                    action = Some(ChromeAction::Navigate(item.url.to_string()));
                                }
                            }
                        },
                    );
                    if row == 0 {
                        ui.add_space(gap);
                    }
                }
            });
        });

    action
}

fn feature_chip(ui: &mut egui::Ui, label: &str, dot_color: Color32, palette: ThemePalette) {
    let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
    ui.painter().circle_filled(dot_rect.center(), 3.0, dot_color);
    ui.label(
        egui::RichText::new(label)
            .font(FontId::proportional(12.0))
            .color(palette.text_muted),
    );
}
