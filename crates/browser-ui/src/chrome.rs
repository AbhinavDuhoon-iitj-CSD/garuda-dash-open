//! Garuda Linux Dragonized translucent browser chrome across macOS, Linux, and Windows.

use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use browser_tabs::session::SessionPin;
use browser_tabs::TabManager;
use egui::{
    Align, Align2, Color32, CursorIcon, FontId, Frame, Layout, Margin, Pos2, Rect, Rounding,
    Sense, Stroke, TextureHandle, Vec2,
};
use sysinfo::{Pid, System};

use crate::icons;
use crate::memory::process_memory_mb;
use crate::newtab::{self, PinEditorState, SearchEngine, NEWTAB_URL};
use crate::theme::{
    self, ThemeMode, ThemePalette, MACOS_TRAFFIC_LIGHT_PAD, NAV_BAR_HEIGHT, SETTINGS_WIDTH,
    SIDEBAR_WIDTH, TAB_BAR_HEIGHT,
};

const RAM_REFRESH_INTERVAL: Duration = Duration::from_millis(2500);
const TRIM_NOTICE_DURATION: Duration = Duration::from_secs(4);
const OMNIBOX_MAX_WIDTH: f32 = 680.0;

/// Actions emitted by chrome, rail, settings inspector, and New Tab page back to `BrowserApp`.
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
    /// Sleep background tabs, clear the HTTP cache and return free memory to the OS.
    TrimMemory,
    SetSleepAfter(u64),
    SetUiScale(u16),
    OpenExternally,
}

/// Choices offered for putting idle background tabs to sleep.
pub const SLEEP_PRESETS_SECS: [u64; 3] = [15, 45, 120];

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

/// UI state owned by the browser chrome, rail, settings inspector, and New Tab page.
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
    pub backdrop_dark: Option<TextureHandle>,
    pub backdrop_light: Option<TextureHandle>,
    pub sleep_after_secs: u64,
    pub ui_scale_percent: u16,
    pub window_hidden: bool,
    trim_notice: Option<(String, Instant)>,
    ram_mb: u64,
    ram_label: String,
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
        let ram_mb = process_memory_mb(&mut sys, pid);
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
            backdrop_dark: None,
            backdrop_light: None,
            sleep_after_secs: browser_tabs::TAB_SUSPEND_IDLE_SECS,
            ui_scale_percent: 100,
            window_hidden: false,
            trim_notice: None,
            ram_mb,
            ram_label: format!("{ram_mb} MB"),
            last_ram_refresh: Some(Instant::now()),
            pid,
            sys,
        }
    }

    pub fn palette(&self) -> ThemePalette {
        self.theme_mode.palette()
    }

    pub fn active_backdrop(&self) -> Option<&TextureHandle> {
        match self.theme_mode {
            ThemeMode::Dark => self.backdrop_dark.as_ref(),
            ThemeMode::Light => self.backdrop_light.as_ref(),
        }
    }

    /// Ensure the cached smooth dithered backdrop texture for the active theme exists.
    /// Generated at most once per theme (zero per-frame CPU cost).
    pub fn ensure_backdrop(&mut self, ctx: &egui::Context) {
        let mode = self.theme_mode;
        let slot = match mode {
            ThemeMode::Dark => &mut self.backdrop_dark,
            ThemeMode::Light => &mut self.backdrop_light,
        };
        if slot.is_none() {
            let name = match mode {
                ThemeMode::Dark => "garuda-backdrop-dark",
                ThemeMode::Light => "garuda-backdrop-light",
            };
            let image = icons::generate_backdrop_image(mode);
            *slot = Some(ctx.load_texture(name, image, egui::TextureOptions::LINEAR));
        }
    }

    pub fn any_text_has_focus(&self) -> bool {
        self.address_bar_has_focus
            || self.newtab_search_has_focus
            || self.request_focus_address
            || self.request_focus_newtab_search
            || self.pin_editor.open
    }

    pub fn maybe_refresh_ram(&mut self) {
        if self.window_hidden {
            return;
        }
        let should_refresh = self
            .last_ram_refresh
            .map(|t| t.elapsed() >= RAM_REFRESH_INTERVAL)
            .unwrap_or(true);
        if should_refresh {
            let next = process_memory_mb(&mut self.sys, self.pid);
            if next != self.ram_mb {
                self.ram_mb = next;
                self.ram_label = format!("{next} MB");
            }
            self.last_ram_refresh = Some(Instant::now());
        }
    }

    pub fn refresh_ram_now(&mut self) -> u64 {
        let next = process_memory_mb(&mut self.sys, self.pid);
        if next != self.ram_mb {
            self.ram_mb = next;
            self.ram_label = format!("{next} MB");
        }
        self.last_ram_refresh = Some(Instant::now());
        self.ram_mb
    }

    /// Record a brief "Trimmed N MB" notice using the real measured delta (including 0).
    pub fn set_trim_notice(&mut self, before_mb: u64, after_mb: u64) {
        let delta = before_mb.saturating_sub(after_mb);
        self.trim_notice = Some((
            format!("Trimmed {delta} MB"),
            Instant::now() + TRIM_NOTICE_DURATION,
        ));
    }

    pub fn active_trim_notice(&self) -> Option<&str> {
        let (msg, until) = self.trim_notice.as_ref()?;
        if Instant::now() < *until {
            Some(msg.as_str())
        } else {
            None
        }
    }

    pub fn prune_expired_notice(&mut self) -> bool {
        if self
            .trim_notice
            .as_ref()
            .is_some_and(|(_, until)| Instant::now() >= *until)
        {
            self.trim_notice = None;
            true
        } else {
            false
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

/// Snapshot of real runtime diagnostics shown in the Settings inspector.
pub struct DiagnosticsInfo {
    pub live_webviews: usize,
    pub live_contexts: usize,
    pub sleeping_tabs: usize,
    pub scale_factor: f32,
}

/// Draw top chrome, collapsible left pins rail, optional right settings inspector,
/// and (when active tab is `rustium://newtab`) the native New Tab page.
///
/// Every translucent smoky-glass panel paints its UV slice of the cached smooth
/// atmospheric backdrop behind it so glass depth reads cleanly while `surfman`'s
/// main framebuffer stays 100% opaque.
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
    state.ensure_backdrop(ctx);
    let screen_rect = ctx.screen_rect();
    let backdrop = state.active_backdrop().cloned();

    // Row 1: Tab strip (`38px` macOS aligned with traffic lights, `34px` Linux/Windows)
    let tab_v_pad = (TAB_BAR_HEIGHT - 26.0) * 0.5;
    egui::TopBottomPanel::top("garuda_tab_bar")
        .exact_height(TAB_BAR_HEIGHT)
        .show_separator_line(false)
        .frame(
            Frame::none()
                .fill(Color32::TRANSPARENT)
                .inner_margin(Margin::symmetric(8.0, tab_v_pad)),
        )
        .show(ctx, |ui| {
            let full = ui.max_rect().expand2(Vec2::new(8.0, tab_v_pad));
            icons::paint_backdrop_slice(
                ui.painter(),
                backdrop.as_ref(),
                full,
                screen_rect,
                palette.canvas_bg,
            );
            ui.painter().rect_filled(full, Rounding::ZERO, palette.chrome_bg);
            draw_tab_bar(ui, tab_manager, state, palette, &mut actions);
        });

    // Row 2: Minimal Nav Bar (`40px`)
    egui::TopBottomPanel::top("garuda_nav_bar")
        .exact_height(NAV_BAR_HEIGHT)
        .show_separator_line(false)
        .frame(
            Frame::none()
                .fill(Color32::TRANSPARENT)
                .inner_margin(Margin::symmetric(8.0, 6.0)),
        )
        .show(ctx, |ui| {
            let panel_rect = ui.max_rect();
            let full = panel_rect.expand2(Vec2::new(8.0, 6.0));
            icons::paint_backdrop_slice(
                ui.painter(),
                backdrop.as_ref(),
                full,
                screen_rect,
                palette.canvas_bg,
            );
            ui.painter().rect_filled(full, Rounding::ZERO, palette.chrome_bg);
            draw_nav_bar(ui, state, is_newtab, palette, &mut actions);

            let y = full.bottom();
            let full_left = full.left();
            let full_right = full.right();
            let painter = ui.painter();
            painter.line_segment(
                [Pos2::new(full_left, y - 0.5), Pos2::new(full_right, y - 0.5)],
                Stroke::new(1.0_f32, palette.divider),
            );
            if state.is_loading && !is_newtab {
                let t = (ui.input(|i| i.time) as f32 * 0.95).fract();
                let bar_w = (full_right - full_left) * 0.28;
                let start = full_left + (full_right - full_left + bar_w) * t - bar_w;
                let cl = start.max(full_left);
                let cr = (start + bar_w).min(full_right);
                if cr > cl {
                    theme::paint_horizontal_gradient_pill(
                        painter,
                        Rect::from_min_max(Pos2::new(cl, y - 2.0), Pos2::new(cr, y)),
                        1.0,
                        palette.cyan,
                        palette.accent_magenta,
                    );
                }
                // egui subtracts one predicted frame, so this lands near 30 fps.
                ctx.request_repaint_after(Duration::from_millis(50));
            }
        });

    // Collapsible Left Dock Rail (`48px`, translucent smoky glass + BeautyLine icons)
    if state.sidebar_visible {
        egui::SidePanel::left("garuda_sidebar")
            .exact_width(SIDEBAR_WIDTH)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::none()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin::symmetric(6.0, 10.0)),
            )
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                let full = panel_rect.expand2(Vec2::new(6.0, 10.0));
                icons::paint_backdrop_slice(
                    ui.painter(),
                    backdrop.as_ref(),
                    full,
                    screen_rect,
                    palette.canvas_bg,
                );
                ui.painter().rect_filled(full, Rounding::ZERO, palette.chrome_bg);
                ui.painter().line_segment(
                    [
                        Pos2::new(full.right() - 0.5, full.top()),
                        Pos2::new(full.right() - 0.5, full.bottom()),
                    ],
                    Stroke::new(1.0_f32, palette.divider),
                );
                draw_sidebar(ui, &state.pins, palette, &mut actions);
            });
    }

    // Non-blocking Right Settings Inspector (`280px`, translucent smoky glass)
    if state.settings_open {
        egui::SidePanel::right("garuda_settings")
            .exact_width(SETTINGS_WIDTH)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::none()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(Margin::symmetric(16.0, 16.0)),
            )
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                let full = panel_rect.expand2(Vec2::new(16.0, 16.0));
                icons::paint_backdrop_slice(
                    ui.painter(),
                    backdrop.as_ref(),
                    full,
                    screen_rect,
                    palette.canvas_bg,
                );
                ui.painter().rect_filled(full, Rounding::ZERO, palette.chrome_bg);
                ui.painter().line_segment(
                    [
                        Pos2::new(full.left() + 0.5, full.top()),
                        Pos2::new(full.left() + 0.5, full.bottom()),
                    ],
                    Stroke::new(1.0_f32, palette.divider),
                );
                draw_settings_inspector(ui, state, diagnostics, palette, &mut actions);
            });
    }

    if is_newtab {
        if let Some(action) = newtab::draw_newtab_page(
            ctx,
            palette,
            state.garuda_texture.as_ref(),
            backdrop.as_ref(),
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

        // Crisp `18×18` Garuda emblem (click -> New Tab)
        let (logo_rect, logo_resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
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
        let tab_width = (available / tab_count as f32 - 4.0).clamp(108.0, 200.0);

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
            let label = truncate_label(raw_label, 20);

            let (pill_rect, _) =
                ui.allocate_exact_size(Vec2::new(tab_width, 26.0), Sense::hover());

            // Disjoint hitboxes: close `×` (`16×16`) always consumes clicks before tab body.
            let close_rect = Rect::from_center_size(
                Pos2::new(pill_rect.right() - 12.0, pill_rect.center().y),
                Vec2::splat(16.0),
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
                theme::paint_glass_surface(
                    painter,
                    pill_rect,
                    9.0,
                    palette.glass_rest,
                    Stroke::new(1.0_f32, palette.hairline_hover),
                    palette.top_catchlight,
                    0.35,
                );
                // Crisp subtle bottom magenta-to-cyan Garuda accent bar
                let bar_rect = Rect::from_min_max(
                    Pos2::new(pill_rect.left() + 12.0, pill_rect.bottom() - 2.0),
                    Pos2::new(pill_rect.right() - 12.0, pill_rect.bottom() - 0.5),
                );
                theme::paint_horizontal_gradient_pill(
                    painter,
                    bar_rect,
                    0.75,
                    palette.accent_magenta,
                    palette.cyan,
                );
            } else {
                if any_hover {
                    painter.rect_filled(
                        pill_rect,
                        Rounding::same(9.0),
                        palette.glass_hover.linear_multiply(0.75),
                    );
                }
                if is_sleeping {
                    // Hollow 1.5px muted ring (6px diameter) for sleeping zero-RAM tab
                    painter.circle_stroke(
                        Pos2::new(pill_rect.left() + 10.0, pill_rect.center().y),
                        2.5,
                        Stroke::new(1.5_f32, palette.text_disabled),
                    );
                }
            }

            let text_left = if is_sleeping {
                pill_rect.left() + 19.0
            } else {
                pill_rect.left() + 11.0
            };

            let show_close = is_active || any_hover;
            let text_right = if show_close {
                close_rect.left() - 2.0
            } else {
                pill_rect.right() - 8.0
            };

            let text_color = if is_active || any_hover {
                palette.text_primary
            } else {
                palette.text_secondary
            };
            let text_clip = Rect::from_min_max(
                Pos2::new(text_left, pill_rect.top()),
                Pos2::new(text_right, pill_rect.bottom()),
            );
            painter.with_clip_rect(text_clip).text(
                Pos2::new(text_left, pill_rect.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(13.0),
                text_color,
            );

            if show_close {
                if close_resp.hovered() {
                    painter.circle_filled(
                        close_rect.center(),
                        7.5,
                        palette.status_negative.linear_multiply(0.22),
                    );
                }
                let close_color = if close_resp.hovered() {
                    palette.status_negative
                } else {
                    palette.text_secondary
                };
                draw_cross_icon(
                    painter,
                    close_rect.center(),
                    3.2,
                    Stroke::new(1.4_f32, close_color),
                );
            }

            if show_close && close_resp.on_hover_text(if cfg!(target_os = "macos") { "Close tab (⌘W)" } else { "Close tab (Ctrl+W)" }).clicked() {
                actions.push(ChromeAction::CloseTab(tab.id));
            } else if body_resp.clicked() {
                actions.push(ChromeAction::SelectTab(tab.id));
            }
            if body_resp.has_focus() {
                theme::paint_focus_ring(painter, pill_rect, 9.0, palette);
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
            if cfg!(target_os = "macos") { "New tab (⌘T)" } else { "New tab (Ctrl+T)" },
        ) {
            actions.push(ChromeAction::NewTab);
        }

        // Empty remaining tab-strip space triggers native window drag.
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
    let ram_text = state.ram_label.as_str();
    let ram_font = FontId::proportional(11.0);
    let ram_text_w = ui
        .painter()
        .layout_no_wrap(ram_text.to_owned(), ram_font.clone(), palette.text_secondary)
        .size()
        .x;
    let ram_pill_w = ram_text_w + 26.0;
    let left_cluster_w = 4.0 * btn_sz.x + 12.0;
    let right_cluster_w = ram_pill_w + btn_sz.x + 12.0;

    // 1. Left cluster: Back, Forward, Reload/Stop, Left Rail toggle
    let left_rect = Rect::from_min_size(row_rect.min, Vec2::new(left_cluster_w, row_rect.height()));
    ui.allocate_ui_at_rect(left_rect, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if ghost_icon_button(ui, NavIcon::Back, state.can_go_back, false, btn_sz, 14.0, palette, if cfg!(target_os = "macos") { "Back (⌥←)" } else { "Back (Alt+←)" }) {
                actions.push(ChromeAction::Back);
            }
            if ghost_icon_button(ui, NavIcon::Forward, state.can_go_forward, false, btn_sz, 14.0, palette, if cfg!(target_os = "macos") { "Forward (⌥→)" } else { "Forward (Alt+→)" }) {
                actions.push(ChromeAction::Forward);
            }
            if state.is_loading && !is_newtab {
                if ghost_icon_button(ui, NavIcon::Stop, true, false, btn_sz, 14.0, palette, "Stop loading") {
                    actions.push(ChromeAction::Stop);
                }
            } else if ghost_icon_button(ui, NavIcon::Reload, !is_newtab, false, btn_sz, 14.0, palette, if cfg!(target_os = "macos") { "Reload (⌘R)" } else { "Reload (Ctrl+R)" }) {
                actions.push(ChromeAction::Reload);
            }
            if ghost_icon_button(
                ui,
                NavIcon::Sidebar,
                true,
                state.sidebar_visible,
                btn_sz,
                14.0,
                palette,
                if cfg!(target_os = "macos") { "Toggle pins rail (⇧⌘B)" } else { "Toggle pins rail (Ctrl+Shift+B)" },
            ) {
                actions.push(ChromeAction::ToggleSidebar);
            }
        });
    });

    // 2. Centered capsule Omnibox (`height 28`, `radius 14`, capped at `680px`)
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

    if state.address_bar_has_focus {
        ui.painter().rect_filled(
            omni_rect.expand(2.5),
            Rounding::same(16.5),
            palette.accent_halo,
        );
    }

    let stroke = if state.address_bar_has_focus {
        Stroke::new(1.0_f32, palette.cyan)
    } else if omni_hover {
        Stroke::new(1.0_f32, palette.hairline_hover)
    } else {
        Stroke::new(1.0_f32, palette.hairline)
    };
    theme::paint_glass_surface(
        ui.painter(),
        omni_rect,
        14.0,
        palette.recessed_bg,
        stroke,
        palette.divider,
        0.0,
    );

    let inner_rect = omni_rect.shrink2(Vec2::new(12.0, 4.0));
    ui.allocate_ui_at_rect(inner_rect, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            let (ico_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
            if is_https {
                draw_lock_icon(ui.painter(), ico_rect.center(), palette.status_positive);
            } else {
                draw_search_icon(ui.painter(), ico_rect.center(), palette.text_secondary);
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
                    egui::RichText::new("Search or enter URL...").color(palette.text_secondary),
                )
                .text_color(palette.text_primary)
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
                    palette.accent_magenta
                } else if star_resp.hovered() {
                    palette.cyan
                } else {
                    palette.text_secondary
                };
                draw_pin_dot_icon(ui.painter(), star_rect.center(), is_pinned, star_color);
                let tip = if is_pinned { "Unpin site" } else { "Pin site" };
                if star_resp.on_hover_text(tip).clicked() {
                    actions.push(ChromeAction::TogglePinCurrent);
                }
            }
        });
    });

    // 3. Single predictable right utility group: RSS pill + single Settings gear
    let right_rect = Rect::from_min_size(
        Pos2::new(row_rect.right() - right_cluster_w, row_rect.top()),
        Vec2::new(right_cluster_w, row_rect.height()),
    );
    ui.allocate_ui_at_rect(right_rect, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            if ghost_icon_button(
                ui,
                NavIcon::Gear,
                true,
                state.settings_open,
                btn_sz,
                14.0,
                palette,
                if cfg!(target_os = "macos") { "Settings (⌘,)" } else { "Settings (Ctrl+,)" },
            ) {
                actions.push(ChromeAction::ToggleSettings);
            }

            let dot_color = if state.ram_mb < 250 {
                palette.status_positive
            } else if state.ram_mb <= 500 {
                palette.status_warning
            } else {
                palette.status_negative
            };

            let (rss_rect, _) = ui.allocate_exact_size(Vec2::new(ram_pill_w, 24.0), Sense::hover());
            let pill_id = ui.make_persistent_id("memory_pill");
            let rss_hovered = ui.rect_contains_pointer(rss_rect)
                || ui.memory(|m| m.has_focus(pill_id));
            theme::paint_glass_surface(
                ui.painter(),
                rss_rect,
                12.0,
                if rss_hovered { palette.glass_hover } else { palette.glass_rest },
                Stroke::new(
                    1.0_f32,
                    if rss_hovered { palette.cyan } else { palette.hairline },
                ),
                palette.divider,
                0.0,
            );
            ui.allocate_ui_at_rect(rss_rect.shrink2(Vec2::new(8.0, 2.0)), |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(6.0), Sense::hover());
                    ui.painter().circle_filled(dot_rect.center(), 2.8, dot_color);
                    ui.label(
                        egui::RichText::new(ram_text)
                            .font(ram_font)
                            .color(palette.text_primary),
                    );
                });
            });
            let tip = if cfg!(target_os = "macos") {
                "Memory in use. Click to trim (⇧⌘M)"
            } else {
                "Memory in use. Click to trim (Ctrl+Shift+M)"
            };
            // Registered after the label so the whole pill receives the click.
            let pill = ui.interact(rss_rect, pill_id, Sense::click());
            if pill.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if pill.has_focus() {
                theme::paint_focus_ring(ui.painter(), rss_rect, 12.0, palette);
            }
            if pill.on_hover_text(tip).clicked() {
                actions.push(ChromeAction::TrimMemory);
            }
        });
    });
}

fn draw_sidebar(
    ui: &mut egui::Ui,
    pins: &[SessionPin],
    palette: ThemePalette,
    actions: &mut Vec<ChromeAction>,
) {
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;

        for pin in pins {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
            let hovered = resp.hovered();
            if hovered {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            icons::paint_beauty_pin_icon(
                ui.painter(),
                rect.center(),
                36.0,
                &pin.url,
                &pin.title,
                hovered,
                palette,
            );
            if resp.has_focus() {
                theme::paint_focus_ring(ui.painter(), rect, 11.0, palette);
            }
            if resp.on_hover_text(&pin.title).clicked() {
                actions.push(ChromeAction::Navigate(pin.url.clone()));
            }
        }
    });
}

fn draw_settings_inspector(
    ui: &mut egui::Ui,
    state: &ChromeState,
    diagnostics: DiagnosticsInfo,
    palette: ThemePalette,
    actions: &mut Vec<ChromeAction>,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Inspector")
                .font(FontId::proportional(15.0))
                .color(palette.text_primary)
                .strong(),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
            let hovered = resp.hovered();
            if hovered {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                ui.painter()
                    .circle_filled(rect.center(), 11.0, palette.glass_hover);
            }
            let color = if hovered {
                palette.text_primary
            } else {
                palette.text_secondary
            };
            draw_cross_icon(ui.painter(), rect.center(), 4.0, Stroke::new(1.5_f32, color));
            if resp.on_hover_text("Close").clicked() {
                actions.push(ChromeAction::ToggleSettings);
            }
        });
    });

    ui.add_space(18.0);

    section_heading(ui, "APPEARANCE", palette);
    ui.add_space(6.0);
    let theme_idx = usize::from(state.theme_mode == ThemeMode::Light);
    if let Some(next) =
        segmented_control(ui, &["Dragonized", "Frost Light"], theme_idx, palette, "seg_theme")
    {
        let mode = if next == 0 {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        actions.push(ChromeAction::SetTheme(mode));
    }

    ui.add_space(18.0);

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

    ui.add_space(18.0);

    section_heading(ui, "MEMORY", palette);
    ui.add_space(6.0);
    let warm_idx = usize::from(state.warm_tabs);
    if let Some(next) = segmented_control(ui, &["1 live", "2 warm"], warm_idx, palette, "seg_warm") {
        let want_warm = next == 1;
        if want_warm != state.warm_tabs {
            actions.push(ChromeAction::ToggleWarmTabs);
        }
    }

    ui.add_space(10.0);
    let sleep_idx = SLEEP_PRESETS_SECS
        .iter()
        .position(|&secs| secs == state.sleep_after_secs)
        .unwrap_or(1);
    if let Some(next) =
        segmented_control(ui, &["15 s", "45 s", "2 min"], sleep_idx, palette, "seg_sleep")
    {
        actions.push(ChromeAction::SetSleepAfter(SLEEP_PRESETS_SECS[next]));
    }
    ui.add_space(8.0);
    if ui.button("Sleep Other Tabs & Trim RAM").clicked() {
        actions.push(ChromeAction::TrimMemory);
    }
    if let Some(notice) = state.active_trim_notice() {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(notice)
                .font(FontId::proportional(11.5))
                .color(palette.status_positive),
        );
    }
    if ui
        .button("Open page in default browser")
        .on_hover_text("For video and other things Servo cannot play")
        .clicked()
    {
        actions.push(ChromeAction::OpenExternally);
    }

    ui.add_space(18.0);

    section_heading(ui, "UI SCALE", palette);
    ui.add_space(6.0);
    let scale_presets = browser_tabs::session::UI_SCALE_PRESETS;
    let scale_idx = scale_presets
        .iter()
        .position(|&p| p == state.ui_scale_percent)
        .unwrap_or(0);
    if let Some(next) = segmented_control(ui, &["100%", "110%", "120%"], scale_idx, palette, "seg_ui_scale") {
        actions.push(ChromeAction::SetUiScale(scale_presets[next]));
    }

    ui.add_space(18.0);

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

    ui.add_space(22.0);

    section_heading(ui, "DIAGNOSTICS", palette);
    ui.add_space(8.0);
    let (card_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 168.0), Sense::hover());
    theme::paint_glass_surface(
        ui.painter(),
        card_rect,
        14.0,
        palette.glass_rest,
        Stroke::new(1.0_f32, palette.hairline),
        palette.top_catchlight,
        0.45,
    );
    let inner = card_rect.shrink2(Vec2::new(14.0, 14.0));
    ui.allocate_ui_at_rect(inner, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        diag_row(
            ui,
            if cfg!(target_os = "macos") {
                "Footprint"
            } else {
                "Process RSS"
            },
            &state.ram_label,
            palette,
        );
        diag_row(
            ui,
            "Live WebViews",
            &diagnostics.live_webviews.to_string(),
            palette,
        );
        diag_row(
            ui,
            "Live Contexts",
            &diagnostics.live_contexts.to_string(),
            palette,
        );
        diag_row(
            ui,
            "Sleeping Tabs",
            &diagnostics.sleeping_tabs.to_string(),
            palette,
        );
        diag_row(
            ui,
            "Scale Factor",
            &format!("{:.2}x", diagnostics.scale_factor),
            palette,
        );
        diag_row(ui, "Engine", "Servo 0.9.0", palette);
    });
}

/// Concentric macOS frosted segmented control (`radius 10`, `pad 3`, active thumb `radius 7`).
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
        Rounding::same(10.0),
        palette.recessed_bg,
        Stroke::new(1.0_f32, palette.hairline),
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
            let (gl, gr) = if palette.is_dark {
                (
                    theme::lerp_color(palette.accent_magenta, palette.glass_hover, 0.56),
                    theme::lerp_color(palette.accent_violet, palette.glass_hover, 0.56),
                )
            } else {
                (
                    theme::lerp_color(palette.accent_magenta, Color32::WHITE, 0.78),
                    theme::lerp_color(palette.accent_violet, Color32::WHITE, 0.78),
                )
            };
            theme::paint_horizontal_gradient_pill(ui.painter(), seg_rect, 7.0, gl, gr);
            ui.painter().rect_stroke(
                seg_rect,
                Rounding::same(7.0),
                Stroke::new(1.0_f32, palette.hairline_hover),
            );
            let inset = 4.5_f32;
            if seg_rect.width() > inset * 2.0 + 4.0 {
                ui.painter().line_segment(
                    [
                        Pos2::new(seg_rect.left() + inset, seg_rect.top() + 0.75),
                        Pos2::new(seg_rect.right() - inset, seg_rect.top() + 0.75),
                    ],
                    Stroke::new(1.0_f32, palette.top_catchlight),
                );
            }
        } else if hovered {
            ui.painter().rect_filled(
                seg_rect,
                Rounding::same(7.0),
                palette.glass_rest.linear_multiply(0.55),
            );
        }

        let text_color = if is_selected || hovered {
            palette.text_primary
        } else {
            palette.text_secondary
        };
        ui.painter().text(
            seg_rect.center(),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(12.0),
            text_color,
        );

        if resp.has_focus() {
            theme::paint_focus_ring(ui.painter(), seg_rect, 7.0, palette);
        }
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
                .font(FontId::proportional(12.0))
                .color(palette.text_secondary),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                egui::RichText::new(val)
                    .font(FontId::monospace(11.5))
                    .color(palette.text_primary),
            );
        });
    });
}

/// Quiet ghost icon button: transparent at rest, soft glass circle/pill on hover,
/// subtle `16%` tint when toggled — never a solid orange square.
#[allow(clippy::too_many_arguments)]
fn ghost_icon_button(
    ui: &mut egui::Ui,
    icon: NavIcon,
    enabled: bool,
    toggled: bool,
    size: Vec2,
    radius: f32,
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
        palette.glass_hover
    } else if hovered {
        palette.glass_hover.linear_multiply(0.85)
    } else if toggled {
        palette.glass_rest.linear_multiply(0.85)
    } else {
        Color32::TRANSPARENT
    };
    let border = if toggled {
        Stroke::new(1.0_f32, palette.hairline)
    } else {
        Stroke::NONE
    };
    let fg = if !enabled {
        palette.text_disabled
    } else if toggled || hovered {
        palette.text_primary
    } else {
        palette.text_secondary
    };

    let painter = ui.painter();
    painter.rect(rect, Rounding::same(radius), fill, border);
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

    if resp.has_focus() {
        theme::paint_focus_ring(painter, rect, radius, palette);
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
        painter.circle_filled(c, 3.4, color);
    } else {
        painter.circle_stroke(c, 3.4, Stroke::new(1.3_f32, color));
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
