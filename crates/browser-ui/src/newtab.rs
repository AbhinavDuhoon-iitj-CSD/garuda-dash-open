//! Elevated minimalist native Garuda New Tab Page (`rustium://newtab`).

use browser_tabs::session::{SessionPin, SessionSearchEngine};
pub use browser_tabs::session::NEWTAB_URL;
use egui::{
    Align2, Color32, CursorIcon, FontId, Frame, Margin, Pos2, Rect, Rounding, Sense, Stroke,
    TextureHandle, Vec2,
};

use crate::chrome::ChromeAction;
use crate::theme::{self, GlassTier, ThemePalette};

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

/// Choose a balanced column count so Speed Dial + "Add" never leaves a lonely orphan card.
fn balanced_columns(total_items: usize) -> usize {
    match total_items {
        0 | 1 => 1,
        2..=5 => total_items,
        6 => 3,
        7..=8 => 4,
        _ => 5,
    }
}

/// Paint a very subtle radial ambient glow behind the hero mark and search pill.
fn paint_ambient_glow(painter: &egui::Painter, rect: Rect, palette: ThemePalette) {
    let center = Pos2::new(rect.center().x, rect.top() + rect.height() * 0.36);
    let max_r = rect.width().min(rect.height()).max(260.0) * 0.52;
    let cyan_origin = Pos2::new(center.x - max_r * 0.22, center.y - max_r * 0.14);
    let ember_origin = Pos2::new(center.x + max_r * 0.24, center.y + max_r * 0.10);

    for step in (1..=5).rev() {
        let frac = step as f32 / 5.0;
        let alpha = (0.045 * (1.0 - frac * 0.72)).clamp(0.0, 1.0);
        let cyan_factor = (alpha * 12.0).clamp(0.0, 1.0);
        let ember_factor = (alpha * 10.0).clamp(0.0, 1.0);
        painter.circle_filled(
            cyan_origin,
            max_r * frac * 0.85,
            palette.glow_cyan.linear_multiply(cyan_factor),
        );
        painter.circle_filled(
            ember_origin,
            max_r * frac * 0.72,
            palette.glow_ember.linear_multiply(ember_factor),
        );
    }
}

/// Draw the elevated minimalist New Tab Page:
/// subtle radial ambient glow, Garuda mark, unified Spotlight-style floating search pill
/// with embedded `#FF6A00` Search button, and balanced Speed Dial grid.
#[allow(clippy::too_many_arguments)]
pub fn draw_newtab_page(
    ctx: &egui::Context,
    palette: ThemePalette,
    garuda_texture: Option<&TextureHandle>,
    search_text: &mut String,
    search_has_focus: &mut bool,
    request_focus_search: &mut bool,
    search_engine: SearchEngine,
    pins: &[SessionPin],
    pin_editor: &mut PinEditorState,
) -> Option<ChromeAction> {
    let mut action = None;

    egui::CentralPanel::default()
        .frame(Frame::none().fill(palette.canvas_bg))
        .show(ctx, |ui| {
            let panel_rect = ui.max_rect();
            paint_ambient_glow(ui.painter(), panel_rect, palette);

            let avail = ui.available_size();
            let top_pad = ((avail.y - 360.0) * 0.34).max(36.0);
            let search_bar_w = (avail.x - 48.0).clamp(300.0, 580.0);

            ui.vertical_centered(|ui| {
                ui.add_space(top_pad);

                // Centered Garuda mark (60×60 logical)
                let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(60.0), Sense::hover());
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

                ui.add_space(24.0);

                // Unified Spotlight-style floating search pill with embedded `#FF6A00` CTA
                let pill_h = 48.0;
                let (pill_rect, pill_bg_resp) =
                    ui.allocate_exact_size(Vec2::new(search_bar_w, pill_h), Sense::hover());
                theme::paint_glass_card(
                    ui.painter(),
                    pill_rect,
                    24.0,
                    GlassTier::Floating,
                    *search_has_focus,
                    pill_bg_resp.hovered(),
                    palette,
                );

                // Left search icon inside floating pill
                let ico_center = Pos2::new(pill_rect.left() + 24.0, pill_rect.center().y);
                let ico_stroke = Stroke::new(
                    1.5_f32,
                    if *search_has_focus {
                        palette.cyan
                    } else {
                        palette.text_muted
                    },
                );
                ui.painter()
                    .circle_stroke(Pos2::new(ico_center.x - 1.2, ico_center.y - 1.2), 4.6, ico_stroke);
                ui.painter().line_segment(
                    [
                        Pos2::new(ico_center.x + 2.2, ico_center.y + 2.2),
                        Pos2::new(ico_center.x + 5.8, ico_center.y + 5.8),
                    ],
                    ico_stroke,
                );

                // Embedded Dragon Ember Search pill on the right edge
                let btn_w = 88.0;
                let btn_h = 36.0;
                let btn_rect = Rect::from_min_size(
                    Pos2::new(pill_rect.right() - btn_w - 6.0, pill_rect.top() + 6.0),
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
                let btn_fill = if btn_hovered {
                    theme::blend_rgb(palette.ember, Color32::WHITE, 0.14)
                } else {
                    palette.ember
                };
                ui.painter()
                    .rect_filled(btn_rect, Rounding::same(18.0), btn_fill);
                ui.painter().text(
                    btn_rect.center(),
                    Align2::CENTER_CENTER,
                    "Search",
                    FontId::proportional(13.0),
                    Color32::WHITE,
                );

                // Borderless text input between the search icon and embedded CTA
                let input_rect = Rect::from_min_max(
                    Pos2::new(pill_rect.left() + 42.0, pill_rect.top() + 10.0),
                    Pos2::new(btn_rect.left() - 10.0, pill_rect.bottom() - 10.0),
                );
                let mut submit_search = false;
                ui.allocate_ui_at_rect(input_rect, |ui| {
                    let id = ui.make_persistent_id("newtab_search_input");
                    let edit = egui::TextEdit::singleline(search_text)
                        .id(id)
                        .frame(false)
                        .hint_text(
                            egui::RichText::new("What are you looking for today?")
                                .color(palette.text_muted),
                        )
                        .text_color(palette.text_active)
                        .desired_width(input_rect.width())
                        .font(FontId::proportional(14.0));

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

                ui.add_space(32.0);

                // Balanced Speed Dial grid including the "Add" card (no lonely orphan)
                let total_items = pins.len() + 1;
                let cols = balanced_columns(total_items);
                let card_gap = 12.0_f32;
                let grid_w = search_bar_w;
                let card_w =
                    ((grid_w - card_gap * (cols as f32 - 1.0)) / cols as f32).clamp(84.0, 128.0);
                let card_h = 84.0_f32;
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
                        draw_pin_editor(ui, search_bar_w.min(420.0), pin_editor, palette)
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
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let remove_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 13.0, rect.top() + 13.0),
        Vec2::splat(18.0),
    );
    let remove_resp = ui.interact(
        remove_rect,
        ui.make_persistent_id(("sd_remove", idx)),
        Sense::click(),
    );
    let card_resp = ui.interact(
        rect,
        ui.make_persistent_id(("sd_card", idx)),
        Sense::click(),
    );

    let hovered = card_resp.hovered() || remove_resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let painter = ui.painter();
    theme::paint_glass_card(
        painter,
        rect,
        16.0,
        GlassTier::Surface,
        false,
        hovered,
        palette,
    );

    let badge = monogram(&pin.title);
    let badge_center = Pos2::new(rect.center().x, rect.top() + 30.0);
    painter.circle_filled(badge_center, 16.0, palette.canvas_bg);
    painter.circle_stroke(badge_center, 16.0, Stroke::new(1.0_f32, palette.border));
    painter.text(
        badge_center,
        Align2::CENTER_CENTER,
        badge,
        FontId::proportional(11.0),
        palette.text_active,
    );

    let label = truncate_label(&pin.title, 12);
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 18.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.0),
        if hovered {
            palette.text_active
        } else {
            palette.text_primary
        },
    );

    if hovered {
        let rc = remove_rect.center();
        let bg = if remove_resp.hovered() {
            palette.status_negative.linear_multiply(0.28)
        } else {
            palette.canvas_bg
        };
        let fg = if remove_resp.hovered() {
            palette.status_negative
        } else {
            palette.text_muted
        };
        painter.circle_filled(rc, 8.0, bg);
        let r = 3.0_f32;
        painter.line_segment(
            [Pos2::new(rc.x - r, rc.y - r), Pos2::new(rc.x + r, rc.y + r)],
            Stroke::new(1.3_f32, fg),
        );
        painter.line_segment(
            [Pos2::new(rc.x + r, rc.y - r), Pos2::new(rc.x - r, rc.y + r)],
            Stroke::new(1.3_f32, fg),
        );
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
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let painter = ui.painter();
    theme::paint_glass_card(
        painter,
        rect,
        16.0,
        GlassTier::Surface,
        false,
        hovered,
        palette,
    );

    let c = Pos2::new(rect.center().x, rect.top() + 30.0);
    let fg = if hovered {
        palette.text_active
    } else {
        palette.text_muted
    };
    painter.circle_stroke(c, 15.0, Stroke::new(1.0_f32, fg));
    painter.line_segment(
        [Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x + 5.0, c.y)],
        Stroke::new(1.5_f32, fg),
    );
    painter.line_segment(
        [Pos2::new(c.x, c.y - 5.0), Pos2::new(c.x, c.y + 5.0)],
        Stroke::new(1.5_f32, fg),
    );
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 18.0),
        Align2::CENTER_CENTER,
        "Add",
        FontId::proportional(12.0),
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
    theme::paint_glass_card(
        ui.painter(),
        card_rect,
        16.0,
        GlassTier::Floating,
        false,
        false,
        palette,
    );

    let inner = card_rect.shrink2(Vec2::new(16.0, 14.0));
    ui.allocate_ui_at_rect(inner, |ui| {
        ui.label(
            egui::RichText::new("ADD SHORTCUT")
                .font(FontId::proportional(11.0))
                .color(palette.cyan)
                .strong(),
        );
        ui.add_space(8.0);

        ui.add(
            egui::TextEdit::singleline(&mut editor.title)
                .hint_text("Title (e.g. Servo)")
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
            let save_btn = egui::Button::new(
                egui::RichText::new("Save")
                    .color(Color32::WHITE)
                    .font(FontId::proportional(12.5)),
            )
            .fill(palette.ember)
            .stroke(Stroke::NONE)
            .rounding(Rounding::same(10.0));
            if ui.add(save_btn).clicked() {
                save_clicked = true;
            }
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new("Cancel")
                            .color(palette.text_primary)
                            .font(FontId::proportional(12.5)),
                    )
                    .fill(palette.chrome_bg)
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
