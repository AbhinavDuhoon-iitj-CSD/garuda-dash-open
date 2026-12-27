//! Spotlight-minimalist native Garuda New Tab Page (`rustium://newtab`).

use browser_tabs::session::{SessionPin, SessionSearchEngine};
pub use browser_tabs::session::NEWTAB_URL;
use egui::{
    Align2, Color32, CursorIcon, FontId, Frame, Margin, Pos2, Rect, Rounding, Sense, Stroke,
    TextureHandle, Vec2,
};

use crate::chrome::ChromeAction;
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

/// Low-cost atmospheric backdrop: warm ember glow upper-left, cool cyan glow lower-right.
fn paint_atmospheric_backdrop(painter: &egui::Painter, rect: Rect, palette: ThemePalette) {
    let warm_center = Pos2::new(
        rect.left() + rect.width() * 0.24,
        rect.top() + rect.height() * 0.22,
    );
    let cool_center = Pos2::new(
        rect.left() + rect.width() * 0.78,
        rect.top() + rect.height() * 0.76,
    );
    let base_r = rect.width().min(rect.height()).max(260.0) * 0.56;

    for step in (1..=5).rev() {
        let frac = step as f32 / 5.0;
        let fade = (1.0 - frac * 0.68).clamp(0.0, 1.0);
        painter.circle_filled(
            warm_center,
            base_r * frac,
            palette.glow_warm.linear_multiply(fade),
        );
        painter.circle_filled(
            cool_center,
            base_r * frac * 1.05,
            palette.glow_cool.linear_multiply(fade),
        );
    }
}

/// Draw the Spotlight-minimalist New Tab Page:
/// - Atmospheric backdrop
/// - Garuda emblem + `"Private by default. One page awake."`
/// - Concentric floating Spotlight capsule (`height 46`, `radius 23`, `pad 5`) with
///   embedded `#FF6A00` Search capsule (`height 36`, `radius 18`)
/// - Symmetrical Speed Dial grid (`112×94` cards, `radius 18`, `14px` gap) wrapping cleanly
///   when the Settings inspector is open on narrower windows.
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
            paint_atmospheric_backdrop(ui.painter(), panel_rect, palette);

            let avail = ui.available_size();
            let top_pad = ((avail.y - 390.0) * 0.34).max(32.0);
            let search_bar_w = (avail.x - 48.0).clamp(280.0, 560.0);

            ui.vertical_centered(|ui| {
                ui.add_space(top_pad);

                // Garuda emblem (60×60 logical)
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

                ui.add_space(12.0);

                ui.label(
                    egui::RichText::new("Private by default. One page awake.")
                        .font(FontId::proportional(13.0))
                        .color(palette.text_secondary),
                );

                ui.add_space(24.0);

                // Concentric Spotlight search capsule: outer r=23 (h=46), pad=5, inner CTA r=18 (h=36)
                let pill_h = 46.0_f32;
                let outer_r = 23.0_f32;
                let pad = 5.0_f32;
                let btn_h = pill_h - pad * 2.0; // 36.0
                let btn_r = btn_h * 0.5; // 18.0 -> exact 18 + 5 = 23 concentric radius
                let btn_w = 88.0_f32;

                let (pill_rect, pill_bg_resp) =
                    ui.allocate_exact_size(Vec2::new(search_bar_w, pill_h), Sense::hover());

                if *search_has_focus {
                    ui.painter().rect_filled(
                        pill_rect.expand(2.5),
                        Rounding::same(outer_r + 2.5),
                        palette.ember_halo,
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
                    0.85,
                );

                // Subtle vector magnifying glass on the left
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

                // Embedded Dragon Ember Search capsule (`r=18`)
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
                let btn_fill = if btn_hovered {
                    theme::lerp_color(palette.ember, Color32::WHITE, 0.14)
                } else {
                    palette.ember
                };
                ui.painter()
                    .rect_filled(btn_rect, Rounding::same(btn_r), btn_fill);
                ui.painter().text(
                    btn_rect.center(),
                    Align2::CENTER_CENTER,
                    "Search",
                    FontId::proportional(13.0),
                    palette.ember_label,
                );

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
                            egui::RichText::new("What are you looking for today?")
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

                ui.add_space(32.0);

                // Symmetrical Speed Dial grid: up to 5 uniform `112×94` glass cards (`radius 18`, `gap 14`),
                // wrapping cleanly when narrower (e.g. Settings inspector open).
                let total_items = pins.len() + 1;
                let card_w = 112.0_f32;
                let card_h = 94.0_f32;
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
    let fill = if hovered {
        palette.glass_hover
    } else {
        palette.glass_rest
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
        18.0,
        fill,
        stroke,
        palette.top_catchlight,
        if hovered { 0.8 } else { 0.45 },
    );

    let badge = monogram(&pin.title);
    let badge_center = Pos2::new(rect.center().x, rect.top() + 34.0);
    painter.circle_filled(badge_center, 18.0, theme::pin_tint(&pin.url, palette));
    painter.circle_stroke(badge_center, 18.0, Stroke::new(1.0_f32, palette.hairline));
    painter.text(
        badge_center,
        Align2::CENTER_CENTER,
        badge,
        FontId::proportional(11.5),
        palette.text_primary,
    );

    let label = truncate_label(&pin.title, 12);
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 20.0),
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
        palette.glass_rest.linear_multiply(0.70)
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
        18.0,
        fill,
        stroke,
        palette.top_catchlight,
        if hovered { 0.7 } else { 0.35 },
    );

    let c = Pos2::new(rect.center().x, rect.top() + 34.0);
    let fg = if hovered {
        palette.text_primary
    } else {
        palette.text_secondary
    };
    painter.circle_stroke(c, 16.0, Stroke::new(1.0_f32, fg));
    painter.line_segment(
        [Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x + 5.0, c.y)],
        Stroke::new(1.5_f32, fg),
    );
    painter.line_segment(
        [Pos2::new(c.x, c.y - 5.0), Pos2::new(c.x, c.y + 5.0)],
        Stroke::new(1.5_f32, fg),
    );
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 20.0),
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
            let save_btn = egui::Button::new(
                egui::RichText::new("Save pin")
                    .color(palette.ember_label)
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
