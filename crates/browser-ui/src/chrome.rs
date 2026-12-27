//! Minimalist macOS/cross-OS glassmorphism browser chrome with strict 95/5 color discipline.

use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use browser_tabs::session::SessionPin;
use browser_tabs::TabManager;
use egui::{
    Align, Align2, Color32, CursorIcon, FontId, Frame, Layout, Margin, Pos2, Rect, Rounding,
    Sense, Stroke, TextureHandle, Vec2,
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::newtab::{self, PinEditorState, SearchEngine, NEWTAB_URL};
use crate::theme::{
    self, GlassTier, ThemeMode, ThemePalette, MACOS_TRAFFIC_LIGHT_PAD, NAV_BAR_HEIGHT,
    SETTINGS_WIDTH, SIDEBAR_WIDTH, TAB_BAR_HEIGHT,
};

const RAM_REFRESH_INTERVAL: Duration = Duration::from_secs(2);
const OMNIBOX_MAX_WIDTH: f32 = 560.0;

/// Actions emitted by chrome, rail, settings drawer, and New Tab page back to `BrowserApp`.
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
    TogglePinCurrent,
    AddPin { title: String, url: String },
    RemovePin(String),
    ToggleSidebar,
    ToggleSettings,
    ToggleWarmTabs,
    SetTheme(ThemeMode),
    SetSearchEngine(SearchEngine),
    StartWindowDrag,
}

#[derive(Clone, Copy)]
enum NavIcon {
    Back,
    Forward,
    Reload,
    Stop,
    Plus,
    Sidebar,
    Gear,
}

/// UI state owned by the browser chrome, rail, settings drawer, and New Tab page.
pub struct ChromeState {
    pub address_text: String,
    pub newtab_search_text: String,
    pub request_focus_address: bool,
    pub request_focus_newtab_search: bool,
    pub address_bar_has_focus: bool,
    pub newtab_search_has_focus: bool,
    pub is_loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub sidebar_visible: bool,
    pub settings_open: bool,
    pub warm_tabs: bool,
    pub theme_mode: ThemeMode,
    pub search_engine: SearchEngine,
    pub pins: Vec<SessionPin>,
    pub pin_editor: PinEditorState,
    pub garuda_texture: Option<TextureHandle>,
    ram_mb: u64,
    last_ram_refresh: Option<Instant>,
    pid: Pid,
    sys: System,
}

impl ChromeState {
    pub fn new(
        initial_url: String,
        pins: Vec<SessionPin>,
        theme_mode: ThemeMode,
        search_engine: SearchEngine,
        warm_tabs: bool,
        sidebar_visible: bool,
    ) -> Self {
        let mut sys = System::new();
        let pid = Pid::from_u32(std::process::id());
        let ram_mb = refresh_process_ram_mb(&mut sys, pid);
        Self {
            address_text: initial_url,
            newtab_search_text: String::new(),
            request_focus_address: false,
            request_focus_newtab_search: false,
            address_bar_has_focus: false,
            newtab_search_has_focus: false,
            is_loading: false,
            can_go_back: false,
            can_go_forward: false,
            sidebar_visible,
            settings_open: false,
            warm_tabs,
            theme_mode,
            search_engine,
            pins,
            pin_editor: PinEditorState::default(),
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
        self.address_bar_has_focus
            || self.newtab_search_has_focus
            || self.request_focus_address
            || self.request_focus_newtab_search
            || self.pin_editor.open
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
        self.request_focus_newtab_search = false;
    }

    pub fn focus_newtab_search(&mut self) {
        self.request_focus_newtab_search = true;
        self.request_focus_address = false;
    }

    pub fn clear_text_focus(&mut self, ctx: &egui::Context) {
        if self.address_bar_has_focus || self.newtab_search_has_focus {
            ctx.memory_mut(|mem| mem.stop_text_input());
            self.address_bar_has_focus = false;
            self.newtab_search_has_focus = false;
        }
        self.request_focus_address = false;
        self.request_focus_newtab_search = false;
    }

    pub fn is_url_pinned(&self, url: &str) -> bool {
        !url.is_empty() && url != NEWTAB_URL && self.pins.iter().any(|p| p.url == url)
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

/// Snapshot of real runtime diagnostics shown in the Settings drawer.
pub struct DiagnosticsInfo {
    pub live_webviews: usize,
    pub sleeping_tabs: usize,
    pub scale_factor: f32,
}

/// Draw top chrome, collapsible left rail, optional right settings drawer,
/// and (when active tab is `rustium://newtab`) the native New Tab page.
pub fn draw_ui(
    ctx: &egui::Context,
    tab_manager: &TabManager,
    state: &mut ChromeState,
    is_newtab: bool,
    diagnostics: DiagnosticsInfo,
) -> Vec<ChromeAction> {
    let mut actions = Vec::new();
    let palette = state.palette();
    state.maybe_refresh_ram();

    // Row 1: Tab strip (`38px` macOS aligned with traffic lights, `34px` Linux/Win)
    let tab_v_pad = (TAB_BAR_HEIGHT - 26.0) * 0.5;
    egui::TopBottomPanel::top("garuda_tab_bar")
        .exact_height(TAB_BAR_HEIGHT)
        .show_separator_line(false)
        .frame(
            Frame::none()
                .fill(palette.chrome_bg)
                .inner_margin(Margin::symmetric(8.0, tab_v_pad)),
        )
        .show(ctx, |ui| {
            draw_tab_bar(ui, tab_manager, state, palette, &mut actions);
        });

    // Row 2: Navigation & centered capped omnibox (`40px`)
    egui::TopBottomPanel::top("garuda_nav_bar")
        .exact_height(NAV_BAR_HEIGHT)
        .show_separator_line(false)
        .frame(
            Frame::none()
                .fill(palette.chrome_bg)
                .inner_margin(Margin::symmetric(8.0, 6.0)),
        )
        .show(ctx, |ui| {
            let panel_rect = ui.max_rect();
            draw_nav_bar(ui, state, is_newtab, palette, &mut actions);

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
                let bar_w = (full_right - full_left) * 0.26;
                let start = full_left + (full_right - full_left + bar_w) * t - bar_w;
                let cl = start.max(full_left);
                let cr = (start + bar_w).min(full_right);
                if cr > cl {
                    let mid = (cl + cr) * 0.5;
                    painter.rect_filled(
                        Rect::from_min_max(Pos2::new(cl, y - 2.0), Pos2::new(mid, y)),
                        Rounding::ZERO,
                        palette.cyan,
                    );
                    painter.rect_filled(
                        Rect::from_min_max(Pos2::new(mid, y - 2.0), Pos2::new(cr, y)),
                        Rounding::ZERO,
                        palette.ember,
                    );
                }
                ctx.request_repaint();
            }
        });

    // Collapsible Left Dock Rail (48px, unified chrome surface)
    if state.sidebar_visible {
        egui::SidePanel::left("garuda_sidebar")
            .exact_width(SIDEBAR_WIDTH)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::none()
                    .fill(palette.chrome_bg)
                    .inner_margin(Margin::symmetric(7.0, 10.0)),
            )
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(panel_rect.right() + 7.0, panel_rect.top() - 10.0),
                        Pos2::new(panel_rect.right() + 7.0, panel_rect.bottom() + 10.0),
                    ],
                    Stroke::new(1.0_f32, palette.border),
                );
                draw_sidebar(ui, &state.pins, palette, state.settings_open, &mut actions);
            });
    }

    // Non-blocking Right Settings Drawer (280px, unified chrome surface)
    if state.settings_open {
        egui::SidePanel::right("garuda_settings")
            .exact_width(SETTINGS_WIDTH)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::none()
                    .fill(palette.chrome_bg)
                    .inner_margin(Margin::symmetric(16.0, 16.0)),
            )
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(panel_rect.left() - 16.0, panel_rect.top() - 16.0),
                        Pos2::new(panel_rect.left() - 16.0, panel_rect.bottom() + 16.0),
                    ],
                    Stroke::new(1.0_f32, palette.border),
                );
                draw_settings_drawer(ui, state, diagnostics, palette, &mut actions);
            });
    }

    if is_newtab {
        if let Some(action) = newtab::draw_newtab_page(
            ctx,
            palette,
            state.garuda_texture.as_ref(),
            &mut state.newtab_search_text,
            &mut state.newtab_search_has_focus,
            &mut state.request_focus_newtab_search,
            state.search_engine,
            &state.pins,
            &mut state.pin_editor,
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
        ui.spacing_mut().item_spacing.x = 4.0;

        // Native macOS traffic-light clearance (`76px` on macOS, `0px` on Linux/Windows).
        if MACOS_TRAFFIC_LIGHT_PAD > 0.0 {
            ui.add_space(MACOS_TRAFFIC_LIGHT_PAD - 8.0);
        }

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
        if logo_resp.on_hover_text("New Tab").clicked() {
            actions.push(ChromeAction::GoHome);
        }

        ui.add_space(4.0);

        let active_id = tab_manager.active_tab_id();
        let tab_count = tab_manager.len().max(1);
        let available = (ui.available_width() - 34.0).max(120.0);
        let tab_width = (available / tab_count as f32 - 4.0).clamp(108.0, 210.0);

        for tab in tab_manager.tabs() {
            let is_active = Some(tab.id) == active_id;
            let is_sleeping = tab.url != NEWTAB_URL && tab.is_suspended;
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

            // Disjoint hitboxes: `×` (18×18) always consumes clicks before the parent tab body.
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

            let painter = ui.painter();
            if is_active {
                theme::paint_glass_card(
                    painter,
                    pill_rect,
                    10.0,
                    GlassTier::Surface,
                    false,
                    false,
                    palette,
                );
                painter.circle_filled(
                    Pos2::new(pill_rect.left() + 10.0, pill_rect.center().y),
                    2.6,
                    palette.ember,
                );
            } else {
                let fill = if any_hover {
                    palette.surface_hover.linear_multiply(0.65)
                } else {
                    Color32::TRANSPARENT
                };
                painter.rect_filled(pill_rect, Rounding::same(10.0), fill);
                if is_sleeping {
                    painter.circle_filled(
                        Pos2::new(pill_rect.left() + 10.0, pill_rect.center().y),
                        2.2,
                        palette.text_muted.linear_multiply(0.75),
                    );
                }
            }

            let text_left = if is_active || is_sleeping {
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
                FontId::proportional(13.0),
                text_color,
            );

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
                palette.text_primary
            } else {
                palette.text_muted
            };
            draw_cross_icon(
                painter,
                close_rect.center(),
                3.4,
                Stroke::new(1.4_f32, close_color),
            );

            if close_resp.on_hover_text("Close tab").clicked() {
                actions.push(ChromeAction::CloseTab(tab.id));
            } else if body_resp.clicked() {
                actions.push(ChromeAction::SelectTab(tab.id));
            }
        }

        if ghost_icon_button(
            ui,
            NavIcon::Plus,
            true,
            false,
            Vec2::new(26.0, 26.0),
            8.0,
            palette,
            "New tab",
        ) {
            actions.push(ChromeAction::NewTab);
        }

        // Empty remaining tab-strip space acts as a native window drag region.
        let drag_w = ui.available_width();
        if drag_w > 4.0 {
            let (_, drag_resp) = ui.allocate_exact_size(Vec2::new(drag_w, 26.0), Sense::drag());
            if drag_resp.drag_started() {
                actions.push(ChromeAction::StartWindowDrag);
            }
        }
    });
}

fn draw_nav_bar(
    ui: &mut egui::Ui,
    state: &mut ChromeState,
    is_newtab: bool,
    palette: ThemePalette,
    actions: &mut Vec<ChromeAction>,
) {
    let row_rect = ui.max_rect();
    let btn_sz = Vec2::new(28.0, 28.0);
    let ram_text = format!("{} MB", state.ram_mb);
    let ram_font = FontId::proportional(11.0);
    let ram_text_w = ui
        .painter()
        .layout_no_wrap(ram_text.clone(), ram_font.clone(), palette.text_muted)
        .size()
        .x;
    let ram_pill_w = ram_text_w + 26.0;
    let left_cluster_w = 3.0 * btn_sz.x + 8.0;
    let right_cluster_w = ram_pill_w + 2.0 * btn_sz.x + 16.0;

    // 1. Quiet ghost left navigation cluster
    let left_rect = Rect::from_min_size(row_rect.min, Vec2::new(left_cluster_w, row_rect.height()));
    ui.allocate_ui_at_rect(left_rect, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if ghost_icon_button(ui, NavIcon::Back, state.can_go_back, false, btn_sz, 8.0, palette, "Back") {
                actions.push(ChromeAction::Back);
            }
            if ghost_icon_button(ui, NavIcon::Forward, state.can_go_forward, false, btn_sz, 8.0, palette, "Forward") {
                actions.push(ChromeAction::Forward);
            }
            if state.is_loading && !is_newtab {
                if ghost_icon_button(ui, NavIcon::Stop, true, false, btn_sz, 8.0, palette, "Stop") {
                    actions.push(ChromeAction::Stop);
                }
            } else if ghost_icon_button(ui, NavIcon::Reload, !is_newtab, false, btn_sz, 8.0, palette, "Reload") {
                actions.push(ChromeAction::Reload);
            }
        });
    });

    // 2. Centered, width-capped glass omnibox
    let free_left = row_rect.left() + left_cluster_w + 16.0;
    let free_right = row_rect.right() - right_cluster_w - 16.0;
    let free_w = (free_right - free_left).max(120.0);
    let omni_w = free_w.min(OMNIBOX_MAX_WIDTH);
    let omni_x = free_left + (free_w - omni_w) * 0.5;
    let omni_rect = Rect::from_center_size(
        Pos2::new(omni_x + omni_w * 0.5, row_rect.center().y),
        Vec2::new(omni_w, 28.0),
    );

    let url_id = ui.make_persistent_id("garuda_address_bar");
    let is_https = state.address_text.starts_with("https://");
    let is_pinned = state.is_url_pinned(&state.address_text);
    let omni_hover = ui
        .interact(omni_rect, ui.make_persistent_id("garuda_omni_hover"), Sense::hover())
        .hovered();
    theme::paint_glass_card(
        ui.painter(),
        omni_rect,
        12.0,
        GlassTier::Surface,
        state.address_bar_has_focus,
        omni_hover && !state.address_bar_has_focus,
        palette,
    );

    let inner_rect = omni_rect.shrink2(Vec2::new(10.0, 4.0));
    ui.allocate_ui_at_rect(inner_rect, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            let (ico_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
            if is_https {
                draw_lock_icon(ui.painter(), ico_rect.center(), palette.status_positive);
            } else {
                draw_search_icon(ui.painter(), ico_rect.center(), palette.text_muted);
            }

            let reserve_pin = if !is_newtab && !state.address_text.is_empty() {
                24.0
            } else {
                2.0
            };
            let edit_w = (ui.available_width() - reserve_pin).max(60.0);
            let edit = egui::TextEdit::singleline(&mut state.address_text)
                .id(url_id)
                .frame(false)
                .hint_text(
                    egui::RichText::new("Search or enter URL...").color(palette.text_muted),
                )
                .text_color(palette.text_active)
                .desired_width(edit_w)
                .font(FontId::proportional(13.5));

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

            if !is_newtab && !state.address_text.is_empty() {
                let (star_rect, star_resp) =
                    ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                if star_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let star_color = if is_pinned {
                    palette.ember
                } else if star_resp.hovered() {
                    palette.cyan
                } else {
                    palette.text_muted
                };
                draw_pin_dot_icon(ui.painter(), star_rect.center(), is_pinned, star_color);
                let tip = if is_pinned { "Unpin site" } else { "Pin site" };
                if star_resp.on_hover_text(tip).clicked() {
                    actions.push(ChromeAction::TogglePinCurrent);
                }
            }
        });
    });

    // 3. Quiet ghost right utility cluster
    let right_rect = Rect::from_min_size(
        Pos2::new(row_rect.right() - right_cluster_w, row_rect.top()),
        Vec2::new(right_cluster_w, row_rect.height()),
    );
    ui.allocate_ui_at_rect(right_rect, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;

            if ghost_icon_button(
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

            if ghost_icon_button(
                ui,
                NavIcon::Sidebar,
                true,
                state.sidebar_visible,
                btn_sz,
                8.0,
                palette,
                "Toggle sidebar",
            ) {
                actions.push(ChromeAction::ToggleSidebar);
            }

            ui.add_space(4.0);

            let dot_color = if state.ram_mb < 250 {
                palette.status_positive
            } else if state.ram_mb <= 500 {
                palette.ember
            } else {
                palette.status_negative
            };

            Frame::none()
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::symmetric(8.0, 5.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(6.0), Sense::hover());
                        ui.painter().circle_filled(dot_rect.center(), 2.8, dot_color);
                        ui.label(
                            egui::RichText::new(ram_text)
                                .font(ram_font)
                                .color(palette.text_muted),
                        );
                    });
                });
        });
    });
}

fn draw_sidebar(
    ui: &mut egui::Ui,
    pins: &[SessionPin],
    palette: ThemePalette,
    settings_open: bool,
    actions: &mut Vec<ChromeAction>,
) {
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;

        for pin in pins {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
            let hovered = resp.hovered();
            if hovered {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let painter = ui.painter();
            if hovered {
                painter.rect(
                    rect,
                    Rounding::same(10.0),
                    palette.surface_hover,
                    Stroke::new(1.0_f32, palette.border_hover),
                );
            } else {
                painter.rect(
                    rect,
                    Rounding::same(10.0),
                    palette.surface.linear_multiply(0.55),
                    Stroke::new(1.0_f32, palette.border),
                );
            }
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                newtab::monogram(&pin.title),
                FontId::proportional(11.0),
                if hovered {
                    palette.text_active
                } else {
                    palette.text_primary
                },
            );
            if resp.on_hover_text(&pin.title).clicked() {
                actions.push(ChromeAction::Navigate(pin.url.clone()));
            }
        }

        let remaining = (ui.available_height() - 38.0).max(8.0);
        ui.add_space(remaining);

        // Quiet ghost bottom-left settings button
        if ghost_icon_button(
            ui,
            NavIcon::Gear,
            true,
            settings_open,
            Vec2::splat(34.0),
            17.0,
            palette,
            "Settings",
        ) {
            actions.push(ChromeAction::ToggleSettings);
        }
    });
}

fn draw_settings_drawer(
    ui: &mut egui::Ui,
    state: &ChromeState,
    diagnostics: DiagnosticsInfo,
    palette: ThemePalette,
    actions: &mut Vec<ChromeAction>,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Settings")
                .font(FontId::proportional(15.0))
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
                    palette.status_negative.linear_multiply(0.20),
                );
            }
            let color = if hovered {
                palette.status_negative
            } else {
                palette.text_muted
            };
            draw_cross_icon(ui.painter(), rect.center(), 4.0, Stroke::new(1.5_f32, color));
            if resp.on_hover_text("Close").clicked() {
                actions.push(ChromeAction::ToggleSettings);
            }
        });
    });

    ui.add_space(16.0);

    section_heading(ui, "APPEARANCE", palette);
    ui.add_space(6.0);
    let theme_idx = usize::from(state.theme_mode == ThemeMode::Light);
    if let Some(next) = segmented_control(ui, &["Dark", "Light"], theme_idx, palette, "seg_theme") {
        let mode = if next == 0 {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        actions.push(ChromeAction::SetTheme(mode));
    }

    ui.add_space(16.0);

    section_heading(ui, "SEARCH ENGINE", palette);
    ui.add_space(6.0);
    let se_idx = usize::from(state.search_engine == SearchEngine::Google);
    if let Some(next) =
        segmented_control(ui, &["DuckDuckGo", "Google"], se_idx, palette, "seg_search")
    {
        let engine = if next == 0 {
            SearchEngine::DuckDuckGo
        } else {
            SearchEngine::Google
        };
        actions.push(ChromeAction::SetSearchEngine(engine));
    }

    ui.add_space(16.0);

    section_heading(ui, "LIVE TABS CAP", palette);
    ui.add_space(6.0);
    let warm_idx = usize::from(state.warm_tabs);
    if let Some(next) =
        segmented_control(ui, &["1 Strict", "2 Warm"], warm_idx, palette, "seg_warm")
    {
        let want_warm = next == 1;
        if want_warm != state.warm_tabs {
            actions.push(ChromeAction::ToggleWarmTabs);
        }
    }

    ui.add_space(16.0);

    section_heading(ui, "LEFT RAIL", palette);
    ui.add_space(6.0);
    let rail_idx = usize::from(!state.sidebar_visible);
    if let Some(next) = segmented_control(ui, &["Shown", "Hidden"], rail_idx, palette, "seg_rail")
    {
        let want_shown = next == 0;
        if want_shown != state.sidebar_visible {
            actions.push(ChromeAction::ToggleSidebar);
        }
    }

    ui.add_space(24.0);

    section_heading(ui, "DIAGNOSTICS", palette);
    ui.add_space(8.0);
    let (card_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 132.0), Sense::hover());
    theme::paint_glass_card(
        ui.painter(),
        card_rect,
        14.0,
        GlassTier::Surface,
        false,
        false,
        palette,
    );
    let inner = card_rect.shrink2(Vec2::new(14.0, 12.0));
    ui.allocate_ui_at_rect(inner, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        diag_row(ui, "Process RSS", &format!("{} MB", state.ram_mb), palette);
        diag_row(
            ui,
            "Live WebViews",
            &diagnostics.live_webviews.to_string(),
            palette,
        );
        diag_row(
            ui,
            "Sleeping tabs",
            &diagnostics.sleeping_tabs.to_string(),
            palette,
        );
        diag_row(
            ui,
            "Scale factor",
            &format!("{:.2}x", diagnostics.scale_factor),
            palette,
        );
        diag_row(ui, "Engine", "Servo 0.9.0", palette);
    });
}

/// macOS-style frosted segmented control with recessed track and floating active thumb.
fn segmented_control(
    ui: &mut egui::Ui,
    options: &[&str],
    selected: usize,
    palette: ThemePalette,
    id_salt: &str,
) -> Option<usize> {
    if options.is_empty() {
        return None;
    }
    let total_w = ui.available_width();
    let h = 30.0_f32;
    let pad = 3.0_f32;
    let (track_rect, _) = ui.allocate_exact_size(Vec2::new(total_w, h), Sense::hover());

    ui.painter().rect(
        track_rect,
        Rounding::same(9.0),
        palette.track_bg,
        Stroke::new(1.0_f32, palette.border),
    );

    let seg_w = ((total_w - pad * 2.0) / options.len() as f32).max(1.0);
    let mut clicked = None;

    for (i, label) in options.iter().enumerate() {
        let seg_rect = Rect::from_min_size(
            Pos2::new(track_rect.left() + pad + seg_w * i as f32, track_rect.top() + pad),
            Vec2::new(seg_w, h - pad * 2.0),
        );
        let resp = ui.interact(
            seg_rect,
            ui.make_persistent_id((id_salt, i)),
            Sense::click(),
        );
        let hovered = resp.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        let is_selected = i == selected;
        if is_selected {
            theme::paint_glass_card(
                ui.painter(),
                seg_rect,
                7.0,
                GlassTier::Surface,
                false,
                false,
                palette,
            );
        } else if hovered {
            ui.painter().rect_filled(
                seg_rect,
                Rounding::same(7.0),
                palette.surface_hover.linear_multiply(0.45),
            );
        }

        let text_color = if is_selected {
            palette.text_active
        } else if hovered {
            palette.text_primary
        } else {
            palette.text_muted
        };
        ui.painter().text(
            seg_rect.center(),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(12.0),
            text_color,
        );

        if resp.clicked() && !is_selected {
            clicked = Some(i);
        }
    }

    clicked
}

fn section_heading(ui: &mut egui::Ui, label: &str, palette: ThemePalette) {
    ui.label(
        egui::RichText::new(label)
            .font(FontId::proportional(11.0))
            .color(palette.cyan)
            .strong(),
    );
}

fn diag_row(ui: &mut egui::Ui, key: &str, val: &str, palette: ThemePalette) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(key)
                .font(FontId::proportional(11.5))
                .color(palette.text_muted),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                egui::RichText::new(val)
                    .font(FontId::proportional(11.5))
                    .color(palette.text_primary),
            );
        });
    });
}

/// Quiet ghost toolbar/rail icon button (transparent resting state, soft hover wash,
/// subtle neutral active tint — never a solid orange square).
#[allow(clippy::too_many_arguments)]
fn ghost_icon_button(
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
        palette.surface_hover
    } else if hovered {
        palette.surface_hover.linear_multiply(0.75)
    } else if toggled {
        palette.surface
    } else {
        Color32::TRANSPARENT
    };
    let border = if toggled {
        Stroke::new(1.0_f32, palette.border_hover)
    } else {
        Stroke::NONE
    };
    let fg = if !enabled {
        palette.text_muted.linear_multiply(0.42)
    } else if toggled || hovered {
        palette.text_active
    } else {
        palette.text_primary
    };

    let painter = ui.painter();
    painter.rect(rect, Rounding::same(rounding), fill, border);
    let c = rect.center();
    let stroke = Stroke::new(1.5_f32, fg);

    match icon {
        NavIcon::Back => draw_back_icon(painter, c, stroke),
        NavIcon::Forward => draw_forward_icon(painter, c, stroke),
        NavIcon::Reload => draw_reload_icon(painter, c, stroke),
        NavIcon::Stop => draw_cross_icon(painter, c, 4.2, stroke),
        NavIcon::Plus => draw_plus_icon(painter, c, 4.6, stroke),
        NavIcon::Sidebar => draw_sidebar_icon(painter, c, stroke),
        NavIcon::Gear => draw_gear_icon(painter, c, stroke),
    }

    let resp = resp.on_hover_text(tooltip);
    enabled && resp.clicked()
}

fn draw_back_icon(painter: &egui::Painter, c: Pos2, stroke: Stroke) {
    painter.line_segment([Pos2::new(c.x - 4.8, c.y), Pos2::new(c.x + 4.8, c.y)], stroke);
    painter.line_segment([Pos2::new(c.x - 4.8, c.y), Pos2::new(c.x - 0.8, c.y - 4.0)], stroke);
    painter.line_segment([Pos2::new(c.x - 4.8, c.y), Pos2::new(c.x - 0.8, c.y + 4.0)], stroke);
}

fn draw_forward_icon(painter: &egui::Painter, c: Pos2, stroke: Stroke) {
    painter.line_segment([Pos2::new(c.x - 4.8, c.y), Pos2::new(c.x + 4.8, c.y)], stroke);
    painter.line_segment([Pos2::new(c.x + 4.8, c.y), Pos2::new(c.x + 0.8, c.y - 4.0)], stroke);
    painter.line_segment([Pos2::new(c.x + 4.8, c.y), Pos2::new(c.x + 0.8, c.y + 4.0)], stroke);
}

fn draw_reload_icon(painter: &egui::Painter, c: Pos2, stroke: Stroke) {
    let radius = 4.8_f32;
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
    painter.line_segment([tip, Pos2::new(tip.x - 3.2, tip.y - 0.5)], stroke);
    painter.line_segment([tip, Pos2::new(tip.x - 0.2, tip.y - 3.2)], stroke);
}

fn draw_sidebar_icon(painter: &egui::Painter, c: Pos2, stroke: Stroke) {
    let r = Rect::from_center_size(c, Vec2::new(12.0, 10.0));
    painter.rect_stroke(r, Rounding::same(2.0), stroke);
    painter.line_segment(
        [Pos2::new(r.left() + 4.0, r.top()), Pos2::new(r.left() + 4.0, r.bottom())],
        stroke,
    );
}

fn draw_gear_icon(painter: &egui::Painter, c: Pos2, stroke: Stroke) {
    painter.circle_stroke(c, 3.4, stroke);
    for i in 0..6 {
        let a = (i as f32 / 6.0) * TAU;
        let inner = Pos2::new(c.x + a.cos() * 3.7, c.y + a.sin() * 3.7);
        let outer = Pos2::new(c.x + a.cos() * 5.6, c.y + a.sin() * 5.6);
        painter.line_segment([inner, outer], stroke);
    }
}

fn draw_lock_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.3_f32, color);
    let body = Rect::from_center_size(Pos2::new(c.x, c.y + 1.8), Vec2::new(7.4, 5.4));
    painter.rect_stroke(body, Rounding::same(1.2), stroke);
    let shackle: Vec<Pos2> = (0..=8)
        .map(|i| {
            let a = std::f32::consts::PI * (i as f32 / 8.0);
            Pos2::new(c.x - a.cos() * 2.2, c.y - 0.9 - a.sin() * 2.3)
        })
        .collect();
    painter.add(egui::Shape::line(shackle, stroke));
}

fn draw_search_icon(painter: &egui::Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.3_f32, color);
    painter.circle_stroke(Pos2::new(c.x - 1.0, c.y - 1.0), 3.4, stroke);
    painter.line_segment(
        [Pos2::new(c.x + 1.6, c.y + 1.6), Pos2::new(c.x + 4.2, c.y + 4.2)],
        stroke,
    );
}

fn draw_pin_dot_icon(painter: &egui::Painter, c: Pos2, pinned: bool, color: Color32) {
    if pinned {
        painter.circle_filled(c, 3.6, color);
    } else {
        painter.circle_stroke(c, 3.6, Stroke::new(1.3_f32, color));
    }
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
