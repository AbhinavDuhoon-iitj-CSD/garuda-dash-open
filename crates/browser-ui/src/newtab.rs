//! Minimal Garuda Dragonized Translucent New Tab Page (`rustium://newtab`).

use browser_tabs::session::{SessionPin, SessionSearchEngine};
pub use browser_tabs::session::NEWTAB_URL;
use egui::{
    Align2, Color32, CursorIcon, FontId, Frame, Margin, Pos2, Rect, Rounding, Sense, Stroke,
    TextureHandle, Vec2,
};

use crate::chrome::ChromeAction;
use crate::icons;
use crate::theme::{self, ThemePalette};

/// Default search engine wrapper mirroring the persisted session enum.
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

    pub fn to_session(self) -> SessionSearchEngine {
        match self {
            Self::DuckDuckGo => SessionSearchEngine::DuckDuckGo,
            Self::Google => SessionSearchEngine::Google,
        }
    }

    pub fn from_session(engine: SessionSearchEngine) -> Self {
        match engine {
            SessionSearchEngine::DuckDuckGo => Self::DuckDuckGo,
            SessionSearchEngine::Google => Self::Google,
        }
    }
}

/// Inline editor state for adding a Speed Dial / pinned site.
#[derive(Debug, Clone, Default)]
pub struct PinEditorState {
    pub open: bool,
    pub title: String,
    pub url: String,
}

impl PinEditorState {
    pub fn open_empty(&mut self) {
        self.open = true;
        self.title.clear();
        self.url.clear();
    }

    pub fn close(&mut self) {
        self.open = false;
        self.title.clear();
        self.url.clear();
    }
}

/// Draw the clean Garuda Dragonized Translucent New Tab Page:
/// - Cached smooth dithered mesh gradient backdrop (zero `circle_filled` bullseyes)
/// - Garuda emblem
/// - Minimal frosted translucent Search capsule (`height 46`, `radius 23`, `pad 5`)
///   with embedded Garuda magenta-violet gradient Search button (`height 36`, `radius 18`)
/// - Symmetrical translucent Speed Dial cards (`112×92`, `radius 16`, `14px` gap)
///   featuring BeautyLine-inspired neon-outline vector icons
#[allow(clippy::too_many_arguments)]
pub fn draw_newtab_page(
    ctx: &egui::Context,
    palette: ThemePalette,
    garuda_texture: Option<&TextureHandle>,
    backdrop_texture: Option<&TextureHandle>,
    search_text: &mut String,
    search_has_focus: &mut bool,
    request_focus_search: &mut bool,
    search_engine: SearchEngine,
    pins: &[SessionPin],
    pin_editor: &mut PinEditorState,
) -> Option<ChromeAction> {
    let mut action = None;
    let screen_rect = ctx.screen_rect();

    egui::CentralPanel::default()
        .frame(Frame::none().fill(Color32::TRANSPARENT))
        .show(ctx, |ui| {
            let panel_rect = ui.max_rect();
            icons::paint_backdrop_slice(
                ui.painter(),
                backdrop_texture,
                panel_rect,
                screen_rect,
                palette.canvas_bg,
            );

            let avail = ui.available_size();
            let top_pad = ((avail.y - 350.0) * 0.34).max(36.0);
            let search_bar_w = (avail.x - 48.0).clamp(280.0, 560.0);

            ui.vertical_centered(|ui| {
                ui.add_space(top_pad);

                // Garuda emblem (64×64 logical) — silent, clean, no generic tagline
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

                ui.add_space(28.0);

                // Concentric translucent Search capsule: outer r=23 (h=46), pad=5, inner CTA r=18 (h=36)
                let pill_h = 46.0_f32;
                let outer_r = 23.0_f32;
                let pad = 5.0_f32;
                let btn_h = pill_h - pad * 2.0;
                let btn_r = btn_h * 0.5;
                let btn_w = 90.0_f32;

                let (pill_rect, pill_bg_resp) =
                    ui.allocate_exact_size(Vec2::new(search_bar_w, pill_h), Sense::hover());

                if *search_has_focus {
                    ui.painter().rect_filled(
                        pill_rect.expand(2.5),
                        Rounding::same(outer_r + 2.5),
                        palette.accent_halo,
                    );
                }

                let border = if *search_has_focus {
                    Stroke::new(1.2_f32, palette.cyan)
                } else if pill_bg_resp.hovered() {
                    Stroke::new(1.0_f32, palette.hairline_hover)
                } else {
                    Stroke::new(1.0_f32, palette.hairline)
                };
                theme::paint_glass_surface(
                    ui.painter(),
                    pill_rect,
                    outer_r,
                    palette.glass_floating,
                    border,
                    palette.top_catchlight,
                    0.75,
                );

                // Crisp vector magnifying glass on the left
                let ico_center = Pos2::new(pill_rect.left() + 23.0, pill_rect.center().y);
                let ico_stroke = Stroke::new(
                    1.5_f32,
                    if *search_has_focus {
                        palette.cyan
                    } else {
                        palette.text_secondary
                    },
                );
                ui.painter().circle_stroke(
                    Pos2::new(ico_center.x - 1.2, ico_center.y - 1.2),
                    4.4,
                    ico_stroke,
                );
                ui.painter().line_segment(
                    [
                        Pos2::new(ico_center.x + 2.0, ico_center.y + 2.0),
                        Pos2::new(ico_center.x + 5.5, ico_center.y + 5.5),
                    ],
                    ico_stroke,
                );

                // Embedded Garuda magenta-violet gradient Search button (`r=18`)
                let btn_rect = Rect::from_min_size(
                    Pos2::new(pill_rect.right() - btn_w - pad, pill_rect.top() + pad),
                    Vec2::new(btn_w, btn_h),
                );
                let btn_resp = ui.interact(
                    btn_rect,
                    ui.make_persistent_id("newtab_search_cta"),
                    Sense::click(),
                );
                let btn_hovered = btn_resp.hovered();
                if btn_hovered {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let (grad_l, grad_r) = if btn_hovered {
                    (
                        theme::lerp_color(palette.accent_magenta, Color32::WHITE, 0.14),
                        theme::lerp_color(palette.accent_violet, Color32::WHITE, 0.14),
                    )
                } else {
                    (palette.accent_magenta, palette.accent_violet)
                };
                theme::paint_horizontal_gradient_pill(ui.painter(), btn_rect, btn_r, grad_l, grad_r);
                ui.painter().line_segment(
                    [
                        Pos2::new(btn_rect.left() + btn_r * 0.8, btn_rect.top() + 0.8),
                        Pos2::new(btn_rect.right() - btn_r * 0.8, btn_rect.top() + 0.8),
                    ],
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 68)),
                );
                ui.painter().text(
                    btn_rect.center(),
                    Align2::CENTER_CENTER,
                    "Search",
                    FontId::proportional(13.0),
                    palette.accent_label,
                );
                if btn_resp.has_focus() {
                    theme::paint_focus_ring(ui.painter(), btn_rect, btn_r, palette);
                }

                // Borderless text input between search icon and CTA
                let input_rect = Rect::from_min_max(
                    Pos2::new(pill_rect.left() + 40.0, pill_rect.top() + 10.0),
                    Pos2::new(btn_rect.left() - 10.0, pill_rect.bottom() - 10.0),
                );
                let mut submit_search = false;
                ui.allocate_ui_at_rect(input_rect, |ui| {
                    let id = ui.make_persistent_id("newtab_search_input");
                    let edit = egui::TextEdit::singleline(search_text)
                        .id(id)
                        .frame(false)
                        .hint_text(
                            egui::RichText::new("Search the web or enter URL")
                                .color(palette.text_secondary),
                        )
                        .text_color(palette.text_primary)
                        .desired_width(input_rect.width())
                        .font(FontId::proportional(13.5));

                    let resp = edit.show(ui).response;
                    if *request_focus_search && !pin_editor.open {
                        resp.request_focus();
                        *request_focus_search = false;
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::Text);
                    }

                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if enter && (resp.lost_focus() || resp.has_focus()) && !pin_editor.open {
                        ui.memory_mut(|m| m.stop_text_input());
                        *search_has_focus = false;
                        submit_search = true;
                    } else {
                        *search_has_focus = resp.has_focus();
                    }
                });

                if (submit_search || btn_resp.clicked()) && !search_text.trim().is_empty() {
                    let _ = search_engine;
                    action = Some(ChromeAction::Navigate(search_text.trim().to_string()));
                }

                ui.add_space(34.0);

                // Symmetrical translucent Speed Dial grid (`112×92`, `radius 16`, `gap 14`).
                let total_items = pins.len() + 1;
                let card_w = 112.0_f32;
                let card_h = 92.0_f32;
                let card_gap = 14.0_f32;
                let max_fit_cols =
                    (((avail.x - 40.0 + card_gap) / (card_w + card_gap)).floor() as usize)
                        .clamp(1, 5);
                let cols = match total_items {
                    0 | 1 => 1,
                    2..=5 => total_items.min(max_fit_cols),
                    6 => 3.min(max_fit_cols),
                    7..=8 => 4.min(max_fit_cols),
                    _ => max_fit_cols,
                };
                let rows = total_items.div_ceil(cols);

                for row in 0..rows {
                    let row_items = (total_items - row * cols).min(cols);
                    let row_w =
                        row_items as f32 * card_w + row_items.saturating_sub(1) as f32 * card_gap;
                    ui.allocate_ui_with_layout(
                        Vec2::new(row_w, card_h),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = card_gap;
                            for col in 0..row_items {
                                let idx = row * cols + col;
                                if idx < pins.len() {
                                    let pin = &pins[idx];
                                    if let Some(pin_action) =
                                        draw_speed_dial_card(ui, pin, idx, card_w, card_h, palette)
                                    {
                                        action = Some(pin_action);
                                    }
                                } else if draw_add_card(ui, card_w, card_h, palette) {
                                    pin_editor.open_empty();
                                }
                            }
                        },
                    );
                    if row + 1 < rows {
                        ui.add_space(card_gap);
                    }
                }

                if pin_editor.open {
                    ui.add_space(20.0);
                    if let Some(save_action) =
                        draw_pin_editor(ui, search_bar_w.min(400.0), pin_editor, palette)
                    {
                        action = Some(save_action);
                    }
                }
            });
        });

    action
}

fn draw_speed_dial_card(
    ui: &mut egui::Ui,
    pin: &SessionPin,
    idx: usize,
    width: f32,
    height: f32,
    palette: ThemePalette,
) -> Option<ChromeAction> {
    let (slot_rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let remove_rect = Rect::from_center_size(
        Pos2::new(slot_rect.right() - 13.0, slot_rect.top() + 13.0),
        Vec2::splat(16.0),
    );
    let remove_resp = ui.interact(
        remove_rect,
        ui.make_persistent_id(("sd_remove", idx)),
        Sense::click(),
    );
    let card_resp = ui.interact(
        slot_rect,
        ui.make_persistent_id(("sd_card", idx)),
        Sense::click(),
    );

    let hovered = card_resp.hovered() || remove_resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let rect = if hovered {
        slot_rect.translate(Vec2::new(0.0, -1.5))
    } else {
        slot_rect
    };
    let accent = icons::pin_accent(&pin.url, palette);
    let fill = if hovered {
        palette.glass_hover
    } else {
        palette.glass_rest
    };
    let stroke = Stroke::new(
        1.0_f32,
        if hovered {
            accent.linear_multiply(if palette.is_dark { 0.55 } else { 0.45 })
        } else {
            palette.hairline
        },
    );

    let painter = ui.painter();
    theme::paint_glass_surface(
        painter,
        rect,
        16.0,
        fill,
        stroke,
        palette.top_catchlight,
        if hovered { 0.65 } else { 0.35 },
    );

    let icon_center = Pos2::new(rect.center().x, rect.top() + 34.0);
    icons::paint_beauty_pin_icon(
        painter,
        icon_center,
        38.0,
        &pin.url,
        &pin.title,
        hovered,
        palette,
    );

    let label = truncate_label(&pin.title, 12);
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 18.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.5),
        if hovered {
            palette.text_primary
        } else {
            palette.text_secondary
        },
    );

    if hovered {
        let rc = remove_rect.center() + Vec2::new(0.0, -1.5);
        let bg = if remove_resp.hovered() {
            palette.status_negative.linear_multiply(0.28)
        } else {
            palette.recessed_bg
        };
        let fg = if remove_resp.hovered() {
            palette.status_negative
        } else {
            palette.text_secondary
        };
        painter.circle_filled(rc, 7.5, bg);
        let r = 2.8_f32;
        painter.line_segment(
            [Pos2::new(rc.x - r, rc.y - r), Pos2::new(rc.x + r, rc.y + r)],
            Stroke::new(1.3_f32, fg),
        );
        painter.line_segment(
            [Pos2::new(rc.x + r, rc.y - r), Pos2::new(rc.x - r, rc.y + r)],
            Stroke::new(1.3_f32, fg),
        );
    }

    if card_resp.has_focus() {
        theme::paint_focus_ring(painter, rect, 16.0, palette);
    }
    if remove_resp.on_hover_text("Remove shortcut").clicked() {
        Some(ChromeAction::RemovePin(pin.url.clone()))
    } else if card_resp.clicked() {
        Some(ChromeAction::Navigate(pin.url.clone()))
    } else {
        None
    }
}

fn draw_add_card(ui: &mut egui::Ui, width: f32, height: f32, palette: ThemePalette) -> bool {
    let (slot_rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let rect = if hovered {
        slot_rect.translate(Vec2::new(0.0, -1.5))
    } else {
        slot_rect
    };
    let fill = if hovered {
        palette.glass_hover
    } else {
        palette.glass_rest.linear_multiply(0.76)
    };
    let stroke = Stroke::new(
        1.0_f32,
        if hovered {
            palette.hairline_hover
        } else {
            palette.hairline
        },
    );

    let painter = ui.painter();
    theme::paint_glass_surface(
        painter,
        rect,
        16.0,
        fill,
        stroke,
        palette.top_catchlight,
        if hovered { 0.55 } else { 0.25 },
    );

    let icon_center = Pos2::new(rect.center().x, rect.top() + 34.0);
    icons::paint_beauty_add_icon(painter, icon_center, 38.0, hovered, palette);
    if resp.has_focus() {
        theme::paint_focus_ring(painter, rect, 16.0, palette);
    }

    let fg = if hovered {
        palette.text_primary
    } else {
        palette.text_secondary
    };
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 18.0),
        Align2::CENTER_CENTER,
        "Add",
        FontId::proportional(12.5),
        fg,
    );

    resp.clicked()
}

fn draw_pin_editor(
    ui: &mut egui::Ui,
    width: f32,
    editor: &mut PinEditorState,
    palette: ThemePalette,
) -> Option<ChromeAction> {
    let mut action = None;

    let (card_rect, _) = ui.allocate_exact_size(Vec2::new(width, 152.0), Sense::hover());
    theme::paint_glass_surface(
        ui.painter(),
        card_rect,
        16.0,
        palette.glass_floating,
        Stroke::new(1.0_f32, palette.hairline),
        palette.top_catchlight,
        0.75,
    );

    let inner = card_rect.shrink2(Vec2::new(16.0, 14.0));
    ui.allocate_ui_at_rect(inner, |ui| {
        ui.label(
            egui::RichText::new("ADD PIN")
                .font(FontId::proportional(11.0))
                .color(palette.cyan)
                .strong(),
        );
        ui.add_space(8.0);

        ui.add(
            egui::TextEdit::singleline(&mut editor.title)
                .hint_text("Name")
                .desired_width(f32::INFINITY)
                .margin(Margin::symmetric(10.0, 6.0)),
        );
        ui.add_space(6.0);
        let url_resp = ui.add(
            egui::TextEdit::singleline(&mut editor.url)
                .hint_text("URL (e.g. https://servo.org)")
                .desired_width(f32::INFINITY)
                .margin(Margin::symmetric(10.0, 6.0)),
        );
        ui.add_space(10.0);

        let enter = url_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let mut save_clicked = enter;

        ui.horizontal(|ui| {
            let (save_rect, save_resp) =
                ui.allocate_exact_size(Vec2::new(86.0, 30.0), Sense::click());
            if save_resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let (gl, gr) = if save_resp.hovered() {
                (
                    theme::lerp_color(palette.accent_magenta, Color32::WHITE, 0.14),
                    theme::lerp_color(palette.accent_violet, Color32::WHITE, 0.14),
                )
            } else {
                (palette.accent_magenta, palette.accent_violet)
            };
            theme::paint_horizontal_gradient_pill(ui.painter(), save_rect, 10.0, gl, gr);
            ui.painter().text(
                save_rect.center(),
                Align2::CENTER_CENTER,
                "Save pin",
                FontId::proportional(12.5),
                palette.accent_label,
            );
            if save_resp.clicked() {
                save_clicked = true;
            }
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new("Cancel")
                            .color(palette.text_primary)
                            .font(FontId::proportional(12.5)),
                    )
                    .fill(palette.recessed_bg)
                    .stroke(Stroke::new(1.0_f32, palette.hairline))
                    .rounding(Rounding::same(10.0)),
                )
                .clicked()
            {
                editor.close();
            }
        });

        if save_clicked && !editor.url.trim().is_empty() {
            let raw_url = editor.url.trim().to_string();
            let title = if editor.title.trim().is_empty() {
                raw_url.clone()
            } else {
                editor.title.trim().to_string()
            };
            editor.close();
            action = Some(ChromeAction::AddPin { title, url: raw_url });
        }
    });

    action
}

pub fn monogram(title: &str) -> String {
    let chars: Vec<char> = title
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect();
    if chars.len() >= 2 {
        chars.into_iter().collect::<String>().to_ascii_uppercase()
    } else {
        title
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(2)
            .collect::<String>()
            .to_ascii_uppercase()
    }
}

fn truncate_label(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}
