//! Garuda Linux Sweetified browser chrome:
//! - Slim 74px top chrome (34px tab strip + 40px navigation & omnibox bar)
//! - Collapsible 48px left quick-access sidebar rail
//! - Non-blocking 280px right-side settings drawer (closed by default)
//! - Native instant New Tab Page (`rustium://newtab`)

use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use browser_tabs::TabManager;
use egui::{
    Align, Align2, Color32, CursorIcon, FontId, Frame, Layout, Margin, Pos2, Rect, Rounding,
    Sense, Stroke, TextureHandle, Vec2,
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::newtab::{self, SearchEngine, NEWTAB_URL};
use crate::theme::{
    self, ThemeMode, ThemePalette, NAV_BAR_HEIGHT, SETTINGS_WIDTH, SIDEBAR_WIDTH, TAB_BAR_HEIGHT,
};

const RAM_REFRESH_INTERVAL: Duration = Duration::from_secs(2);

/// Actions emitted by the chrome UI back to [`crate::BrowserApp`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChromeAction {
    Navigate(String),
    GoHome,
    Back,
    Forward,
    Reload,
    Stop,
    NewTab,
    SelectTab(u64),
    CloseTab(u64),
    ToggleSidebar,
    ToggleSettings,
    ToggleTheme,
    SetTheme(ThemeMode),
    SetSearchEngine(SearchEngine),
}

#[derive(Clone, Copy)]
enum NavIcon {
    Back,
    Forward,
    Reload,
    Stop,
    Home,
    Plus,
    Sidebar,
    Sun,
    Moon,
    Gear,
}

struct SidebarShortcut {
    tooltip: &'static str,
    badge: &'static str,
    url: &'static str,
    accent: Color32,
}

const SIDEBAR_SHORTCUTS: [SidebarShortcut; 6] = [
    SidebarShortcut {
        tooltip: "Home / New Tab",
        badge: "H",
        url: NEWTAB_URL,
        accent: Color32::from_rgb(0x00, 0xC1, 0xE4),
    },
    SidebarShortcut {
        tooltip: "Google",
        badge: "G",
        url: "https://www.google.com",
        accent: Color32::from_rgb(0x3D, 0xAE, 0xE9),
    },
    SidebarShortcut {
        tooltip: "GitHub",
        badge: "GH",
        url: "https://github.com",
        accent: Color32::from_rgb(0xC5, 0x0E, 0xD2),
    },
    SidebarShortcut {
        tooltip: "YouTube",
        badge: "YT",
        url: "https://www.youtube.com",
        accent: Color32::from_rgb(0xED, 0x25, 0x4E),
    },
    SidebarShortcut {
        tooltip: "Rust Docs",
        badge: "RS",
        url: "https://doc.rust-lang.org",
        accent: Color32::from_rgb(0xFF, 0x6A, 0x00),
    },
    SidebarShortcut {
        tooltip: "Wikipedia",
        badge: "W",
        url: "https://www.wikipedia.org",
        accent: Color32::from_rgb(0x71, 0xF7, 0x9F),
    },
];

/// UI state owned by the Garuda chrome, sidebar, settings drawer, and New Tab page.
pub struct ChromeState {
    pub address_text: String,
    pub newtab_search_text: String,
    pub request_focus_address: bool,
    pub address_bar_has_focus: bool,
    pub newtab_search_has_focus: bool,
    pub is_loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub sidebar_visible: bool,
    pub settings_open: bool,
    pub theme_mode: ThemeMode,
    pub search_engine: SearchEngine,
    pub garuda_texture: Option<TextureHandle>,
    ram_mb: u64,
    last_ram_refresh: Option<Instant>,
    pid: Pid,
    sys: System,
}

impl ChromeState {
    pub fn new(initial_url: String) -> Self {
        let mut sys = System::new();
        let pid = Pid::from_u32(std::process::id());
        let ram_mb = refresh_process_ram_mb(&mut sys, pid);
        Self {
            address_text: initial_url,
            newtab_search_text: String::new(),
            request_focus_address: false,
            address_bar_has_focus: false,
            newtab_search_has_focus: false,
            is_loading: false,
            can_go_back: false,
            can_go_forward: false,
            sidebar_visible: true,
            settings_open: false,
            theme_mode: ThemeMode::Dark,
            search_engine: SearchEngine::DuckDuckGo,
            garuda_texture: None,
            ram_mb,
            last_ram_refresh: Some(Instant::now()),
            pid,
            sys,
        }
    }

    pub fn palette(&self) -> ThemePalette {
        self.theme_mode.palette()
    }

    pub fn any_text_has_focus(&self) -> bool {
        self.address_bar_has_focus || self.newtab_search_has_focus || self.request_focus_address
    }

    pub fn maybe_refresh_ram(&mut self) {
        let should_refresh = self
            .last_ram_refresh
            .map(|t| t.elapsed() >= RAM_REFRESH_INTERVAL)
            .unwrap_or(true);
        if should_refresh {
            self.ram_mb = refresh_process_ram_mb(&mut self.sys, self.pid);
            self.last_ram_refresh = Some(Instant::now());
        }
    }

    pub fn focus_address_bar(&mut self) {
        self.request_focus_address = true;
    }

    pub fn clear_text_focus(&mut self, ctx: &egui::Context) {
        if self.address_bar_has_focus || self.newtab_search_has_focus {
            ctx.memory_mut(|mem| mem.stop_text_input());
            self.address_bar_has_focus = false;
            self.newtab_search_has_focus = false;
        }
        self.request_focus_address = false;
    }

    pub fn ram_mb(&self) -> u64 {
        self.ram_mb
    }
}

fn refresh_process_ram_mb(sys: &mut System, pid: Pid) -> u64 {
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::new().with_memory(),
    );
    sys.process(pid)
        .map(|p| p.memory() / (1024 * 1024))
        .unwrap_or(0)
}

/// Draw the full browser chrome, optional sidebar rail, optional settings drawer,
/// and (when active tab is `rustium://newtab`) the native New Tab Page.
pub fn draw_ui(
    ctx: &egui::Context,
    tab_manager: &TabManager,
    state: &mut ChromeState,
    is_newtab: bool,
    scale_factor: f32,
) -> Vec<ChromeAction> {
    let mut actions = Vec::new();
    let palette = state.palette();
    state.maybe_refresh_ram();

    // Allow `Esc` to close the right settings drawer when no text field is focused.
    if state.settings_open
        && !state.any_text_has_focus()
        && ctx.input(|i| i.key_pressed(egui::Key::Escape))
    {
        actions.push(ChromeAction::ToggleSettings);
    }

    // Row 1: Slim Tab Strip (34px logical)
    egui::TopBottomPanel::top("garuda_tab_bar")
        .exact_height(TAB_BAR_HEIGHT)
        .frame(
            Frame::none()
                .fill(palette.chrome_bg)
                .inner_margin(Margin::symmetric(8.0, 4.0)),
        )
        .show(ctx, |ui| {
            draw_tab_bar(ui, tab_manager, state, palette, &mut actions);
        });

    // Row 2: Slim Navigation & Omnibox Bar (40px logical)
    egui::TopBottomPanel::top("garuda_nav_bar")
        .exact_height(NAV_BAR_HEIGHT)
        .frame(
            Frame::none()
                .fill(palette.chrome_bg)
                .inner_margin(Margin::symmetric(8.0, 6.0)),
        )
        .show(ctx, |ui| {
            let panel_rect = ui.max_rect();
            draw_nav_bar(ui, state, palette, &mut actions);

            // Bottom hairline divider + cyan->magenta loading progress line.
            let y = panel_rect.bottom() + 6.0;
            let full_left = panel_rect.left() - 8.0;
            let full_right = panel_rect.right() + 8.0;
            let painter = ui.painter();
            painter.line_segment(
                [Pos2::new(full_left, y - 0.5), Pos2::new(full_right, y - 0.5)],
                Stroke::new(1.0_f32, palette.border),
            );
            if state.is_loading && !is_newtab {
                let t = (ui.input(|i| i.time) as f32 * 0.95).fract();
                let bar_w = (full_right - full_left) * 0.28;
                let start = full_left + (full_right - full_left + bar_w) * t - bar_w;
                let cl = start.max(full_left);
                let cr = (start + bar_w).min(full_right);
                if cr > cl {
                    let mid = (cl + cr) * 0.5;
                    painter.rect_filled(
                        Rect::from_min_max(Pos2::new(cl, y - 2.0), Pos2::new(mid, y)),
                        Rounding::ZERO,
                        palette.accent_cyan,
                    );
                    painter.rect_filled(
                        Rect::from_min_max(Pos2::new(mid, y - 2.0), Pos2::new(cr, y)),
                        Rounding::ZERO,
                        palette.accent_magenta,
                    );
                }
                ctx.request_repaint();
            }
        });

    // Collapsible Left Quick-Access Sidebar Rail (48px logical)
    if state.sidebar_visible {
        egui::SidePanel::left("garuda_sidebar")
            .exact_width(SIDEBAR_WIDTH)
            .resizable(false)
            .frame(
                Frame::none()
                    .fill(palette.view_bg)
                    .inner_margin(Margin::symmetric(6.0, 8.0)),
            )
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(panel_rect.right() + 6.0, panel_rect.top() - 8.0),
                        Pos2::new(panel_rect.right() + 6.0, panel_rect.bottom() + 8.0),
                    ],
                    Stroke::new(1.0_f32, palette.border),
                );
                draw_sidebar(ui, palette, state.settings_open, &mut actions);
            });
    }

    // Non-Blocking Right Settings Drawer (280px logical, closed by default)
    if state.settings_open {
        egui::SidePanel::right("garuda_settings")
            .exact_width(SETTINGS_WIDTH)
            .resizable(false)
            .frame(
                Frame::none()
                    .fill(palette.chrome_bg)
                    .inner_margin(Margin::symmetric(14.0, 12.0)),
            )
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(panel_rect.left() - 14.0, panel_rect.top() - 12.0),
                        Pos2::new(panel_rect.left() - 14.0, panel_rect.bottom() + 12.0),
                    ],
                    Stroke::new(1.0_f32, palette.border),
                );
                draw_settings_drawer(ui, state, tab_manager.len(), scale_factor, palette, &mut actions);
            });
    }

    // Native New Tab Page inside main canvas when active tab is `rustium://newtab`
    if is_newtab {
        if let Some(action) = newtab::draw_newtab_page(
            ctx,
            palette,
            state.garuda_texture.as_ref(),
            &mut state.newtab_search_text,
            &mut state.newtab_search_has_focus,
            state.search_engine,
        ) {
            actions.push(action);
        }
    }

    actions
}

fn draw_tab_bar(
    ui: &mut egui::Ui,
    tab_manager: &TabManager,
    state: &ChromeState,
    palette: ThemePalette,
    actions: &mut Vec<ChromeAction>,
) {
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;

        // Crisp 20×20 Garuda PNG logo (click goes Home / New Tab)
        let (logo_rect, logo_resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
        if logo_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if let Some(tex) = &state.garuda_texture {
            ui.painter().image(
                tex.id(),
                logo_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            theme::paint_fallback_garuda_icon(ui.painter(), logo_rect, palette);
        }
        if logo_resp.on_hover_text("Rustium Home").clicked() {
            actions.push(ChromeAction::GoHome);
        }

        ui.add_space(4.0);

        let active_id = tab_manager.active_tab_id();
        let tab_count = tab_manager.len().max(1);
        let available = (ui.available_width() - 34.0).max(120.0);
        let tab_width = (available / tab_count as f32 - 5.0).clamp(108.0, 210.0);

        for tab in tab_manager.tabs() {
            let is_active = Some(tab.id) == active_id;
            let raw_label = if tab.url == NEWTAB_URL {
                "New Tab"
            } else {
                tab.title
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(tab.url.as_str())
            };
            let label = truncate_label(raw_label, 22);

            let (pill_rect, _) =
                ui.allocate_exact_size(Vec2::new(tab_width, 26.0), Sense::hover());

            // Split pill hitboxes tightly so close `×` (18×18) always consumes clicks BEFORE tab select.
            let close_rect = Rect::from_center_size(
                Pos2::new(pill_rect.right() - 12.0, pill_rect.center().y),
                Vec2::splat(18.0),
            );
            let body_rect = Rect::from_min_max(
                pill_rect.min,
                Pos2::new(close_rect.left() - 1.0, pill_rect.bottom()),
            );

            let close_resp = ui.interact(
                close_rect,
                ui.make_persistent_id(("tab_close", tab.id)),
                Sense::click(),
            );
            let body_resp = ui.interact(
                body_rect,
                ui.make_persistent_id(("tab_body", tab.id)),
                Sense::click(),
            );

            let any_hover = close_resp.hovered() || body_resp.hovered();
            if any_hover {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }

            let fill = if is_active {
                palette.surface
            } else if any_hover {
                palette.surface.linear_multiply(0.85)
            } else {
                Color32::TRANSPARENT
            };
            let stroke = if is_active {
                Stroke::new(1.5_f32, palette.accent_cyan)
            } else if any_hover {
                Stroke::new(1.0_f32, palette.border)
            } else {
                Stroke::NONE
            };

            let painter = ui.painter();
            painter.rect(pill_rect, Rounding::same(8.0), fill, stroke);

            // Subtle active dot on left
            let text_left = if is_active {
                painter.circle_filled(
                    Pos2::new(pill_rect.left() + 10.0, pill_rect.center().y),
                    2.6,
                    palette.accent_magenta,
                );
                pill_rect.left() + 18.0
            } else {
                pill_rect.left() + 10.0
            };

            let text_color = if is_active {
                palette.text_active
            } else if any_hover {
                palette.text_primary
            } else {
                palette.text_muted
            };
            let text_clip = Rect::from_min_max(
                Pos2::new(text_left, pill_rect.top()),
                Pos2::new(close_rect.left() - 2.0, pill_rect.bottom()),
            );
            painter.with_clip_rect(text_clip).text(
                Pos2::new(text_left, pill_rect.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(12.5),
                text_color,
            );

            // Vector `×` close button (hover turns `#ED254E`)
            if close_resp.hovered() {
                painter.circle_filled(
                    close_rect.center(),
                    8.0,
                    palette.status_negative.linear_multiply(0.22),
                );
            }
            let close_color = if close_resp.hovered() {
                palette.status_negative
            } else if is_active || any_hover {
                palette.text_button
            } else {
                palette.text_muted
            };
            draw_cross_icon(
                painter,
                close_rect.center(),
                3.4,
                Stroke::new(1.4_f32, close_color),
            );

            if close_resp.on_hover_text("Close Tab (Cmd+W)").clicked() {
                actions.push(ChromeAction::CloseTab(tab.id));
            } else if body_resp.clicked() {
                actions.push(ChromeAction::SelectTab(tab.id));
            }
        }

        // Compact `+` New Tab button (`26×26` exact hitbox)
        if icon_button(
            ui,
            NavIcon::Plus,
            true,
            false,
            Vec2::new(26.0, 26.0),
            7.0,
            palette,
            "New Tab (Cmd+T)",
        ) {
            actions.push(ChromeAction::NewTab);
        }
    });
}

fn draw_nav_bar(
    ui: &mut egui::Ui,
    state: &mut ChromeState,
    palette: ThemePalette,
    actions: &mut Vec<ChromeAction>,
) {
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;

        // Left cluster: Back, Forward, Reload/Stop, Home (`28×28` exact hitboxes)
        let btn_sz = Vec2::new(28.0, 28.0);
        if icon_button(ui, NavIcon::Back, state.can_go_back, false, btn_sz, 8.0, palette, "Back") {
            actions.push(ChromeAction::Back);
        }
        if icon_button(ui, NavIcon::Forward, state.can_go_forward, false, btn_sz, 8.0, palette, "Forward") {
            actions.push(ChromeAction::Forward);
        }
        if state.is_loading {
            if icon_button(ui, NavIcon::Stop, true, false, btn_sz, 8.0, palette, "Stop Loading") {
                actions.push(ChromeAction::Stop);
            }
        } else if icon_button(ui, NavIcon::Reload, true, false, btn_sz, 8.0, palette, "Reload (Cmd+R)") {
            actions.push(ChromeAction::Reload);
        }
        if icon_button(ui, NavIcon::Home, true, false, btn_sz, 8.0, palette, "Home / New Tab") {
            actions.push(ChromeAction::GoHome);
        }

        ui.add_space(3.0);

        // Right cluster width measurement so the Omnibox fills the exact center space.
        let ram_text = format!("{} MB", state.ram_mb);
        let ram_font = FontId::proportional(11.5);
        let ram_text_w = ui
            .painter()
            .layout_no_wrap(ram_text.clone(), ram_font.clone(), palette.text_button)
            .size()
            .x;
        let ram_pill_w = ram_text_w + 26.0;
        let right_controls_w = ram_pill_w + 3.0 * (28.0 + 5.0) + 6.0;
        let omnibox_outer_w = (ui.available_width() - right_controls_w).max(140.0);

        let url_id = ui.make_persistent_id("garuda_address_bar");
        let border_stroke = if state.address_bar_has_focus {
            Stroke::new(1.5_f32, palette.accent_magenta)
        } else {
            Stroke::new(1.0_f32, palette.border)
        };
        let is_https = state.address_text.starts_with("https://");

        Frame::none()
            .fill(palette.surface)
            .stroke(border_stroke)
            .rounding(Rounding::same(14.0))
            .inner_margin(Margin::symmetric(10.0, 4.0))
            .show(ui, |ui| {
                ui.set_min_width((omnibox_outer_w - 22.0).max(80.0));
                ui.set_max_width((omnibox_outer_w - 22.0).max(80.0));
                ui.set_min_height(18.0);

                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    // Tiny lock / search vector icon inside the omnibox
                    let (ico_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    if is_https {
                        draw_lock_icon(
                            ui.painter(),
                            ico_rect.center(),
                            palette.status_positive,
                        );
                    } else {
                        draw_search_icon(
                            ui.painter(),
                            ico_rect.center(),
                            palette.text_muted,
                        );
                    }

                    let edit_w = (ui.available_width() - 2.0).max(60.0);
                    let edit = egui::TextEdit::singleline(&mut state.address_text)
                        .id(url_id)
                        .frame(false)
                        .hint_text(
                            egui::RichText::new("Search or enter URL...")
                                .color(palette.text_muted),
                        )
                        .text_color(palette.text_active)
                        .desired_width(edit_w)
                        .font(FontId::proportional(13.0));

                    let mut output = edit.show(ui);
                    let resp = output.response;
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::Text);
                    }

                    if state.request_focus_address {
                        resp.request_focus();
                        let len = state.address_text.chars().count();
                        output.state.cursor.set_char_range(Some(
                            egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(len),
                            ),
                        ));
                        output.state.store(ui.ctx(), url_id);
                        state.request_focus_address = false;
                    }

                    let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let escape_pressed = ui.input(|i| i.key_pressed(egui::Key::Escape));

                    if enter_pressed && (resp.lost_focus() || resp.has_focus()) {
                        ui.memory_mut(|m| m.stop_text_input());
                        state.address_bar_has_focus = false;
                        actions.push(ChromeAction::Navigate(state.address_text.clone()));
                    } else if escape_pressed && resp.has_focus() {
                        ui.memory_mut(|m| m.stop_text_input());
                        state.address_bar_has_focus = false;
                    } else {
                        state.address_bar_has_focus = resp.has_focus();
                    }
                });
            });

        // Right cluster: Settings, Theme toggle, Sidebar toggle, Live RAM pill
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;

            if icon_button(
                ui,
                NavIcon::Gear,
                true,
                state.settings_open,
                btn_sz,
                8.0,
                palette,
                "Settings",
            ) {
                actions.push(ChromeAction::ToggleSettings);
            }

            let theme_icon = if state.theme_mode == ThemeMode::Dark {
                NavIcon::Sun
            } else {
                NavIcon::Moon
            };
            let theme_tip = if state.theme_mode == ThemeMode::Dark {
                "Switch to Light Theme"
            } else {
                "Switch to Garuda Dark Theme"
            };
            if icon_button(ui, theme_icon, true, false, btn_sz, 8.0, palette, theme_tip) {
                actions.push(ChromeAction::ToggleTheme);
            }

            if icon_button(
                ui,
                NavIcon::Sidebar,
                true,
                state.sidebar_visible,
                btn_sz,
                8.0,
                palette,
                "Toggle Quick-Access Sidebar",
            ) {
                actions.push(ChromeAction::ToggleSidebar);
            }

            // Color-coded live RAM pill
            let dot_color = if state.ram_mb < 250 {
                palette.status_positive
            } else if state.ram_mb <= 500 {
                palette.status_neutral
            } else {
                palette.status_negative
            };

            Frame::none()
                .fill(palette.surface)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .rounding(Rounding::same(12.0))
                .inner_margin(Margin::symmetric(8.0, 5.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                        ui.painter().circle_filled(dot_rect.center(), 3.2, dot_color);
                        ui.label(
                            egui::RichText::new(ram_text)
                                .font(ram_font)
                                .color(palette.text_button),
                        );
                    });
                });
        });
    });
}

fn draw_sidebar(
    ui: &mut egui::Ui,
    palette: ThemePalette,
    settings_open: bool,
    actions: &mut Vec<ChromeAction>,
) {
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;

        for sc in SIDEBAR_SHORTCUTS {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
            let hovered = resp.hovered();
            if hovered {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let fill = if hovered {
                sc.accent.linear_multiply(0.24)
            } else {
                palette.surface
            };
            let stroke = if hovered {
                Stroke::new(1.3_f32, sc.accent)
            } else {
                Stroke::new(1.0_f32, palette.border)
            };
            let painter = ui.painter();
            painter.rect(rect, Rounding::same(9.0), fill, stroke);
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                sc.badge,
                FontId::proportional(11.0),
                if hovered {
                    palette.text_active
                } else {
                    palette.text_button
                },
            );
            if resp.on_hover_text(sc.tooltip).clicked() {
                if sc.url == NEWTAB_URL {
                    actions.push(ChromeAction::GoHome);
                } else {
                    actions.push(ChromeAction::Navigate(sc.url.to_string()));
                }
            }
        }

        // Bottom-anchored Settings circular pill
        let remaining = (ui.available_height() - 36.0).max(8.0);
        ui.add_space(remaining);

        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
        let hovered = resp.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let fill = if settings_open {
            palette.accent_magenta.linear_multiply(0.25)
        } else if hovered {
            palette.status_negative.linear_multiply(0.20)
        } else {
            palette.surface
        };
        let stroke = if settings_open {
            Stroke::new(1.4_f32, palette.accent_magenta)
        } else if hovered {
            Stroke::new(1.2_f32, palette.status_negative)
        } else {
            Stroke::new(1.0_f32, palette.border)
        };
        let fg = if settings_open || hovered {
            palette.text_active
        } else {
            palette.text_button
        };
        ui.painter().circle_filled(rect.center(), 16.0, fill);
        ui.painter().circle_stroke(rect.center(), 16.0, stroke);
        draw_gear_icon(ui.painter(), rect.center(), Stroke::new(1.5_f32, fg));
        if resp.on_hover_text("Settings").clicked() {
            actions.push(ChromeAction::ToggleSettings);
        }
    });
}

fn draw_settings_drawer(
    ui: &mut egui::Ui,
    state: &ChromeState,
    tab_count: usize,
    scale_factor: f32,
    palette: ThemePalette,
    actions: &mut Vec<ChromeAction>,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Settings")
                .font(FontId::proportional(16.0))
                .color(palette.text_active)
                .strong(),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
            let hovered = resp.hovered();
            if hovered {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                ui.painter().circle_filled(
                    rect.center(),
                    11.0,
                    palette.status_negative.linear_multiply(0.22),
                );
            }
            let color = if hovered {
                palette.status_negative
            } else {
                palette.text_button
            };
            draw_cross_icon(ui.painter(), rect.center(), 4.2, Stroke::new(1.6_f32, color));
            if resp.on_hover_text("Close Settings (Esc)").clicked() {
                actions.push(ChromeAction::ToggleSettings);
            }
        });
    });

    ui.add_space(10.0);
    ui.separator();
    ui.add_space(10.0);

    // Theme Switcher
    section_heading(ui, "APPEARANCE", palette);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let dark_active = state.theme_mode == ThemeMode::Dark;
        if option_pill(ui, "Garuda Dark", dark_active, palette) && !dark_active {
            actions.push(ChromeAction::SetTheme(ThemeMode::Dark));
        }
        if option_pill(ui, "Clean Light", !dark_active, palette) && dark_active {
            actions.push(ChromeAction::SetTheme(ThemeMode::Light));
        }
    });

    ui.add_space(14.0);

    // Default Search Engine
    section_heading(ui, "SEARCH ENGINE", palette);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let ddg_active = state.search_engine == SearchEngine::DuckDuckGo;
        if option_pill(ui, "DuckDuckGo", ddg_active, palette) && !ddg_active {
            actions.push(ChromeAction::SetSearchEngine(SearchEngine::DuckDuckGo));
        }
        if option_pill(ui, "Google", !ddg_active, palette) && ddg_active {
            actions.push(ChromeAction::SetSearchEngine(SearchEngine::Google));
        }
    });

    ui.add_space(14.0);

    // Layout Toggle
    section_heading(ui, "LAYOUT", palette);
    ui.add_space(6.0);
    let sidebar_label = if state.sidebar_visible {
        "Hide Left Sidebar"
    } else {
        "Show Left Sidebar"
    };
    if option_pill(ui, sidebar_label, state.sidebar_visible, palette) {
        actions.push(ChromeAction::ToggleSidebar);
    }

    ui.add_space(16.0);
    ui.separator();
    ui.add_space(12.0);

    // Live Diagnostics
    section_heading(ui, "DIAGNOSTICS", palette);
    ui.add_space(6.0);
    Frame::none()
        .fill(palette.surface)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(12.0, 10.0))
        .show(ui, |ui| {
            diag_row(ui, "Process RAM", &format!("{} MB", state.ram_mb), palette);
            diag_row(ui, "Active Tabs", &tab_count.to_string(), palette);
            diag_row(ui, "Scale Factor", &format!("{scale_factor:.2}x"), palette);
            diag_row(ui, "Engine", "Servo 0.9.0 Pure Rust", palette);
        });
}

fn section_heading(ui: &mut egui::Ui, label: &str, palette: ThemePalette) {
    ui.label(
        egui::RichText::new(label)
            .font(FontId::proportional(11.0))
            .color(palette.accent_cyan)
            .strong(),
    );
}

fn option_pill(ui: &mut egui::Ui, label: &str, active: bool, palette: ThemePalette) -> bool {
    let font = FontId::proportional(12.0);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), palette.text_primary)
        .size()
        .x;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(text_w + 22.0, 28.0), Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let fill = if active {
        palette.accent_magenta.linear_multiply(0.24)
    } else if hovered {
        palette.surface_alt.linear_multiply(0.6)
    } else {
        palette.surface
    };
    let border = if active {
        Stroke::new(1.3_f32, palette.accent_magenta)
    } else if hovered {
        Stroke::new(1.0_f32, palette.accent_cyan)
    } else {
        Stroke::new(1.0_f32, palette.border)
    };
    ui.painter().rect(rect, Rounding::same(8.0), fill, border);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        if active || hovered {
            palette.text_active
        } else {
            palette.text_button
        },
    );
    resp.clicked()
}

fn diag_row(ui: &mut egui::Ui, key: &str, val: &str, palette: ThemePalette) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(key)
                .font(FontId::proportional(12.0))
                .color(palette.text_muted),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                egui::RichText::new(val)
                    .font(FontId::proportional(12.0))
                    .color(palette.text_primary)
                    .strong(),
            );
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn icon_button(
    ui: &mut egui::Ui,
    icon: NavIcon,
    enabled: bool,
    toggled: bool,
    size: Vec2,
    rounding: f32,
    palette: ThemePalette,
    tooltip: &str,
) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let hovered = enabled && resp.hovered();
    let down = enabled && resp.is_pointer_button_down_on();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let fill = if down {
        palette.accent_magenta.linear_multiply(0.28)
    } else if toggled {
        palette.accent_cyan.linear_multiply(0.18)
    } else if hovered {
        palette.surface_alt.linear_multiply(0.55)
    } else {
        Color32::TRANSPARENT
    };
    let border = if toggled {
        Stroke::new(1.0_f32, palette.accent_cyan)
    } else if hovered {
        Stroke::new(1.0_f32, palette.accent_magenta)
    } else {
        Stroke::NONE
    };
    let fg = if !enabled {
        palette.text_muted.linear_multiply(0.5)
    } else if toggled {
        palette.accent_cyan
    } else if hovered {
        palette.accent_blue
    } else {
        palette.text_button
    };

    let painter = ui.painter();
    painter.rect(rect, Rounding::same(rounding), fill, border);
    let c = rect.center();
    let stroke = Stroke::new(1.6_f32, fg);

    match icon {
        NavIcon::Back => draw_back_icon(painter, c, stroke),
        NavIcon::Forward => draw_forward_icon(painter, c, stroke),
        NavIcon::Reload => draw_reload_icon(painter, c, stroke),
        NavIcon::Stop => draw_cross_icon(painter, c, 4.2, stroke),
        NavIcon::Home => draw_home_icon(painter, c, stroke),
        NavIcon::Plus => draw_plus_icon(painter, c, 4.8, stroke),
        NavIcon::Sidebar => draw_sidebar_icon(painter, c, stroke),
        NavIcon::Sun => draw_sun_icon(painter, c, stroke),
        NavIcon::Moon => draw_moon_icon(painter, c, stroke),
        NavIcon::Gear => draw_gear_icon(painter, c, stroke),
    }

    let resp = resp.on_hover_text(tooltip);
    enabled && resp.clicked()
}

fn draw_back_icon(painter: &egui::Painter, c: Pos2, stroke: Stroke) {
    painter.line_segment([Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x + 5.0, c.y)], stroke);
    painter.line_segment([Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x - 0.8, c.y - 4.2)], stroke);
    painter.line_segment([Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x - 0.8, c.y + 4.2)], stroke);
}

fn draw_forward_icon(painter: &egui::Painter, c: Pos2, stroke: Stroke) {
    painter.line_segment([Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x + 5.0, c.y)], stroke);
    painter.line_segment([Pos2::new(c.x + 5.0, c.y), Pos2::new(c.x + 0.8, c.y - 4.2)], stroke);
    painter.line_segment([Pos2::new(c.x + 5.0, c.y), Pos2::new(c.x + 0.8, c.y + 4.2)], stroke);
}

fn draw_reload_icon(painter: &egui::Painter, c: Pos2, stroke: Stroke) {
    let radius = 4.9_f32;
    let segments = 16usize;
    let start_angle = -0.35_f32;
    let sweep = TAU * 0.78_f32;
    let pts: Vec<Pos2> = (0..=segments)
        .map(|i| {
            let a = start_angle + sweep * (i as f32 / segments as f32);
            Pos2::new(c.x + a.cos() * radius, c.y - a.sin() * radius)
        })
        .collect();
    painter.add(egui::Shape::line(pts, stroke));

    let tip = Pos2::new(
        c.x + start_angle.cos() * radius,
        c.y - start_angle.sin() * radius,
    );
    painter.line_segment([tip, Pos2::new(tip.x - 3.3, tip.y - 0.5)], stroke);
    painter.line_segment([tip, Pos2::new(tip.x - 0.2, tip.y - 3.4)], stroke);
}

fn draw_home_icon(painter: &egui::Painter, c: Pos2, stroke: Stroke) {
    painter.line_segment([Pos2::new(c.x, c.y - 5.2), Pos2::new(c.x - 5.4, c.y - 0.5)], stroke);
    painter.line_segment([Pos2::new(c.x, c.y - 5.2), Pos2::new(c.x + 5.4, c.y - 0.5)], stroke);
    painter.line_segment([Pos2::new(c.x - 3.8, c.y - 1.0), Pos2::new(c.x - 3.8, c.y + 4.8)], stroke);
    painter.line_segment([Pos2::new(c.x + 3.8, c.y - 1.0), Pos2::new(c.x + 3.8, c.y + 4.8)], stroke);
    painter.line_segment([Pos2::new(c.x - 3.8, c.y + 4.8), Pos2::new(c.x + 3.8, c.y + 4.8)], stroke);
}

fn draw_sidebar_icon(painter: &egui::Painter, c: Pos2, stroke: Stroke) {
    let r = Rect::from_center_size(c, Vec2::new(12.0, 10.0));
    painter.rect_stroke(r, Rounding::same(2.0), stroke);
    painter.line_segment(
        [Pos2::new(r.left() + 4.0, r.top()), Pos2::new(r.left() + 4.0, r.bottom())],
        stroke,
    );
}

fn draw_sun_icon(painter: &egui::Painter, c: Pos2, stroke: Stroke) {
    painter.circle_stroke(c, 3.0, stroke);
    for i in 0..8 {
        let a = (i as f32 / 8.0) * TAU;
        let inner = Pos2::new(c.x + a.cos() * 4.8, c.y + a.sin() * 4.8);
        let outer = Pos2::new(c.x + a.cos() * 6.5, c.y + a.sin() * 6.5);
        painter.line_segment([inner, outer], stroke);
    }
}

fn draw_moon_icon(painter: &egui::Painter, c: Pos2, stroke: Stroke) {
    let r = 5.0_f32;
    let pts: Vec<Pos2> = (0..=14)
        .map(|i| {
            let a = 0.65 + (TAU * 0.72) * (i as f32 / 14.0);
            Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r)
        })
        .collect();
    painter.add(egui::Shape::line(pts, stroke));
    painter.line_segment(
        [
            Pos2::new(c.x + 0.65_f32.cos() * r, c.y + 0.65_f32.sin() * r),
            Pos2::new(c.x + 1.0, c.y - 1.5),
        ],
        stroke,
    );
}

fn draw_gear_icon(painter: &egui::Painter, c: Pos2, stroke: Stroke) {
    painter.circle_stroke(c, 3.5, stroke);
    for i in 0..6 {
        let a = (i as f32 / 6.0) * TAU;
        let inner = Pos2::new(c.x + a.cos() * 3.8, c.y + a.sin() * 3.8);
        let outer = Pos2::new(c.x + a.cos() * 5.8, c.y + a.sin() * 5.8);
        painter.line_segment([inner, outer], stroke);
    }
}

fn draw_lock_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.3_f32, color);
    let body = Rect::from_center_size(Pos2::new(c.x, c.y + 1.8), Vec2::new(7.4, 5.6));
    painter.rect_stroke(body, Rounding::same(1.2), stroke);
    let shackle: Vec<Pos2> = (0..=8)
        .map(|i| {
            let a = std::f32::consts::PI * (i as f32 / 8.0);
            Pos2::new(c.x - a.cos() * 2.3, c.y - 1.0 - a.sin() * 2.4)
        })
        .collect();
    painter.add(egui::Shape::line(shackle, stroke));
}

fn draw_search_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.3_f32, color);
    painter.circle_stroke(Pos2::new(c.x - 1.0, c.y - 1.0), 3.6, stroke);
    painter.line_segment(
        [Pos2::new(c.x + 1.7, c.y + 1.7), Pos2::new(c.x + 4.4, c.y + 4.4)],
        stroke,
    );
}

fn draw_cross_icon(painter: &egui::Painter, c: Pos2, r: f32, stroke: Stroke) {
    painter.line_segment([Pos2::new(c.x - r, c.y - r), Pos2::new(c.x + r, c.y + r)], stroke);
    painter.line_segment([Pos2::new(c.x + r, c.y - r), Pos2::new(c.x - r, c.y + r)], stroke);
}

fn draw_plus_icon(painter: &egui::Painter, c: Pos2, r: f32, stroke: Stroke) {
    painter.line_segment([Pos2::new(c.x - r, c.y), Pos2::new(c.x + r, c.y)], stroke);
    painter.line_segment([Pos2::new(c.x, c.y - r), Pos2::new(c.x, c.y + r)], stroke);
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
