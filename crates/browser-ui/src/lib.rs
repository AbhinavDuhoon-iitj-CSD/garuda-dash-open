//! Pure-Rust desktop browser UI for Rustium (Garuda Dragonized Translucent + live Servo 0.9.0).

pub mod chrome;
pub mod icons;
pub mod input_bridge;
pub mod memory;
pub mod newtab;
pub mod theme;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::{Duration, Instant};

use browser_core::BrowserConfig;
use browser_engine::{BrowserEngine, ServoEngine};
use browser_tabs::session::{
    load_session, save_session, session_file_path, SessionData, SessionPin,
};
use browser_tabs::TabManager;
use chrome::{ChromeAction, ChromeState, DiagnosticsInfo};
use egui_glow::glow::{self, HasContext as _};
use input_bridge::{
    normalize_navigation_target, servo_cursor_to_winit, servo_keyboard_event,
    servo_mouse_button_event, servo_mouse_move_event, servo_wheel_event,
    should_forward_wheel_to_servo, EguiInputBridge,
};
use newtab::{SearchEngine, NEWTAB_URL};
use servo::{
    ConsoleLogLevel, Cursor as ServoCursor, EventLoopWaker, ImeEvent, InputEvent, InputEventId,
    InputEventResult, LoadStatus, MediaSessionEvent, MediaSessionPlaybackState,
    MouseLeftViewportEvent, OffscreenRenderingContext, RenderingContext, WebView, WebViewBuilder,
    WebViewDelegate, WindowRenderingContext,
};
use theme::{ThemeMode, SETTINGS_WIDTH, SIDEBAR_WIDTH, TOP_CHROME_HEIGHT};
use url::Url;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{CursorIcon, Window};

const SERVO_INIT_HOME_URL: &str = "https://example.com";
const ACTIVE_TICK_INTERVAL: Duration = Duration::from_millis(16);
const LIVE_IDLE_TICK_INTERVAL: Duration = Duration::from_secs(1);
const IDLE_TICK_INTERVAL: Duration = Duration::from_secs(2);
const SCROLL_PUMP_DURATION: Duration = Duration::from_millis(450);
const NAV_PUMP_DURATION: Duration = Duration::from_secs(5);
const INTERACTION_PUMP_DURATION: Duration = Duration::from_millis(600);
/// Servo tears pages down asynchronously, so trim a little after dropping one.
const TRIM_DELAY: Duration = Duration::from_secs(3);

/// Optional CLI/env launch settings parsed by the `rustium` binary.
#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    /// Emit concise Servo console, load-status, animation, and input diagnostics to stderr.
    pub debug_web: bool,
    /// Optional URL to open immediately in the active tab on startup.
    pub initial_url: Option<String>,
}

/// Saves and restores OpenGL state touched by clearing, blitting, and `egui_glow`
/// so Servo's WebRender never encounters corrupted bindings or stale GL errors.
struct GlStateGuard {
    gl: Arc<glow::Context>,
    draw_framebuffer: Option<glow::NativeFramebuffer>,
    read_framebuffer: Option<glow::NativeFramebuffer>,
    viewport: [i32; 4],
    scissor_test: bool,
    scissor_box: [i32; 4],
    blend: bool,
    cull_face: bool,
    depth_test: bool,
    active_texture: u32,
    current_program: Option<glow::NativeProgram>,
    vertex_array_binding: Option<glow::NativeVertexArray>,
}

impl GlStateGuard {
    fn save(gl: Arc<glow::Context>) -> Self {
        let mut viewport = [0i32; 4];
        let mut scissor_box = [0i32; 4];
        // Safety: caller guarantees the GL context is current on this thread.
        unsafe {
            let draw_fb = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
            let read_fb = gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING);
            gl.get_parameter_i32_slice(glow::VIEWPORT, &mut viewport);
            let scissor_test = gl.is_enabled(glow::SCISSOR_TEST);
            gl.get_parameter_i32_slice(glow::SCISSOR_BOX, &mut scissor_box);
            let blend = gl.is_enabled(glow::BLEND);
            let cull_face = gl.is_enabled(glow::CULL_FACE);
            let depth_test = gl.is_enabled(glow::DEPTH_TEST);
            let active_texture = gl.get_parameter_i32(glow::ACTIVE_TEXTURE) as u32;
            let program = gl.get_parameter_i32(glow::CURRENT_PROGRAM);
            let vao = gl.get_parameter_i32(glow::VERTEX_ARRAY_BINDING);

            Self {
                gl,
                draw_framebuffer: NonZeroU32::new(draw_fb as u32).map(glow::NativeFramebuffer),
                read_framebuffer: NonZeroU32::new(read_fb as u32).map(glow::NativeFramebuffer),
                viewport,
                scissor_test,
                scissor_box,
                blend,
                cull_face,
                depth_test,
                active_texture,
                current_program: NonZeroU32::new(program as u32).map(glow::NativeProgram),
                vertex_array_binding: NonZeroU32::new(vao as u32).map(glow::NativeVertexArray),
            }
        }
    }
}

impl Drop for GlStateGuard {
    fn drop(&mut self) {
        // Safety: the GL context remains current while this guard is alive.
        unsafe {
            self.gl
                .bind_framebuffer(glow::DRAW_FRAMEBUFFER, self.draw_framebuffer);
            self.gl
                .bind_framebuffer(glow::READ_FRAMEBUFFER, self.read_framebuffer);
            self.gl.viewport(
                self.viewport[0],
                self.viewport[1],
                self.viewport[2],
                self.viewport[3],
            );
            if self.scissor_test {
                self.gl.enable(glow::SCISSOR_TEST);
            } else {
                self.gl.disable(glow::SCISSOR_TEST);
            }
            self.gl.scissor(
                self.scissor_box[0],
                self.scissor_box[1],
                self.scissor_box[2],
                self.scissor_box[3],
            );
            if self.blend {
                self.gl.enable(glow::BLEND);
            } else {
                self.gl.disable(glow::BLEND);
            }
            if self.cull_face {
                self.gl.enable(glow::CULL_FACE);
            } else {
                self.gl.disable(glow::CULL_FACE);
            }
            if self.depth_test {
                self.gl.enable(glow::DEPTH_TEST);
            } else {
                self.gl.disable(glow::DEPTH_TEST);
            }
            self.gl.active_texture(self.active_texture);
            self.gl.use_program(self.current_program);
            self.gl.bind_vertex_array(self.vertex_array_binding);
        }
    }
}

fn drain_gl_errors(gl: &glow::Context, stage: &str) {
    // Safety: caller guarantees the GL context is current on this thread.
    unsafe {
        loop {
            let err = gl.get_error();
            if err == glow::NO_ERROR {
                break;
            }
            eprintln!("Rustium GL error during {stage}: 0x{err:04X} ({err})");
        }
    }
}

/// Unified physical-pixel bounds shared by `WebView::resize`, `OffscreenRenderingContext`,
/// pointer coordinate translation, and OpenGL blit `target_rect`.
#[derive(Debug, Clone, Copy)]
struct ContentViewport {
    x: u32,
    y_from_top: u32,
    width: u32,
    height: u32,
    has_area: bool,
}

impl ContentViewport {
    fn compute(
        win_size: PhysicalSize<u32>,
        scale_factor: f64,
        sidebar_visible: bool,
        settings_open: bool,
    ) -> Self {
        let left_logical = if sidebar_visible { SIDEBAR_WIDTH } else { 0.0 };
        let right_logical = if settings_open { SETTINGS_WIDTH } else { 0.0 };
        let x = (left_logical as f64 * scale_factor).round().max(0.0) as u32;
        let y_from_top = (TOP_CHROME_HEIGHT as f64 * scale_factor).round().max(0.0) as u32;
        let right_px = (right_logical as f64 * scale_factor).round().max(0.0) as u32;
        let raw_w = win_size.width.saturating_sub(x.saturating_add(right_px));
        let raw_h = win_size.height.saturating_sub(y_from_top);
        Self {
            x,
            y_from_top,
            width: raw_w.max(1),
            height: raw_h.max(1),
            has_area: raw_w >= 1 && raw_h >= 1,
        }
    }

    fn contains(&self, pos: PhysicalPosition<f64>) -> bool {
        if !self.has_area {
            return false;
        }
        let x0 = self.x as f64;
        let y0 = self.y_from_top as f64;
        pos.x >= x0
            && pos.x < x0 + self.width as f64
            && pos.y >= y0
            && pos.y < y0 + self.height as f64
    }

    fn physical_size(&self) -> PhysicalSize<u32> {
        PhysicalSize::new(self.width.max(1), self.height.max(1))
    }
}

/// Live Servo resources owned by a single non-suspended tab.
/// Dropping this struct releases both the `WebView` and its `OffscreenRenderingContext`.
struct LiveWebView {
    webview: WebView,
    offscreen_context: Rc<OffscreenRenderingContext>,
}

/// Custom event loop messages used to wake the winit loop from Servo threads.
#[derive(Debug, Clone, Copy)]
pub enum BrowserEvent {
    ServoWake,
}

#[derive(Clone)]
struct ServoWaker {
    proxy: EventLoopProxy<BrowserEvent>,
}

impl EventLoopWaker for ServoWaker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }

    fn wake(&self) {
        let _ = self.proxy.send_event(BrowserEvent::ServoWake);
    }
}

struct TabMeta {
    url: String,
    url_dirty: bool,
    title: Option<String>,
    is_loading: bool,
    animating: bool,
    is_playing_media: bool,
    can_go_back: bool,
    can_go_forward: bool,
    cursor: ServoCursor,
}

impl TabMeta {
    fn new(url: String, is_loading: bool) -> Self {
        Self {
            url,
            url_dirty: false,
            title: None,
            is_loading,
            animating: false,
            is_playing_media: false,
            can_go_back: false,
            can_go_forward: false,
            cursor: ServoCursor::Default,
        }
    }
}

struct TabWebViewDelegate {
    tab_id: u64,
    window: Rc<Window>,
    shared: Rc<RefCell<HashMap<u64, TabMeta>>>,
    debug_web: bool,
    needs_paint: Rc<Cell<bool>>,
}

impl WebViewDelegate for TabWebViewDelegate {
    fn notify_new_frame_ready(&self, _webview: WebView) {
        self.needs_paint.set(true);
        self.window.request_redraw();
    }

    fn notify_url_changed(&self, _webview: WebView, url: Url) {
        if self.debug_web {
            eprintln!("[tab:{}] url -> {url}", self.tab_id);
        }
        if let Some(meta) = self.shared.borrow_mut().get_mut(&self.tab_id) {
            meta.url = url.to_string();
            meta.url_dirty = true;
        }
        self.window.request_redraw();
    }

    fn notify_page_title_changed(&self, _webview: WebView, title: Option<String>) {
        if self.debug_web {
            eprintln!("[tab:{}] title -> {:?}", self.tab_id, title);
        }
        if let Some(meta) = self.shared.borrow_mut().get_mut(&self.tab_id) {
            meta.title = title;
        }
        self.window.request_redraw();
    }

    fn notify_animating_changed(&self, _webview: WebView, animating: bool) {
        if self.debug_web {
            eprintln!("[tab:{}] animating -> {animating}", self.tab_id);
        }
        if let Some(meta) = self.shared.borrow_mut().get_mut(&self.tab_id) {
            meta.animating = animating;
        }
        self.window.request_redraw();
    }

    fn notify_load_status_changed(&self, _webview: WebView, status: LoadStatus) {
        if self.debug_web {
            eprintln!("[tab:{}] load_status -> {status:?}", self.tab_id);
        }
        let is_loading = matches!(status, LoadStatus::Started | LoadStatus::HeadParsed);
        if let Some(meta) = self.shared.borrow_mut().get_mut(&self.tab_id) {
            meta.is_loading = is_loading;
        }
        self.window.request_redraw();
    }

    fn notify_crashed(&self, _webview: WebView, reason: String, _backtrace: Option<String>) {
        if let Some(meta) = self.shared.borrow_mut().get_mut(&self.tab_id) {
            meta.is_loading = false;
            meta.animating = false;
        }
        eprintln!("Rustium tab {} crashed: {reason}", self.tab_id);
        self.window.request_redraw();
    }

    fn notify_history_changed(&self, _webview: WebView, entries: Vec<Url>, current: usize) {
        if let Some(meta) = self.shared.borrow_mut().get_mut(&self.tab_id) {
            meta.can_go_back = current > 0;
            meta.can_go_forward = current + 1 < entries.len();
        }
        self.window.request_redraw();
    }

    fn notify_cursor_changed(&self, _webview: WebView, cursor: ServoCursor) {
        if let Some(meta) = self.shared.borrow_mut().get_mut(&self.tab_id) {
            meta.cursor = cursor;
        }
        self.window.request_redraw();
    }

    fn notify_input_event_handled(
        &self,
        _webview: WebView,
        event_id: InputEventId,
        result: InputEventResult,
    ) {
        if self.debug_web
            && (result.contains(InputEventResult::DefaultPrevented)
                || result.contains(InputEventResult::DispatchFailed))
        {
            eprintln!(
                "[tab:{}] input_event {:?} handled -> default_prevented={} dispatch_failed={}",
                self.tab_id,
                event_id,
                result.contains(InputEventResult::DefaultPrevented),
                result.contains(InputEventResult::DispatchFailed),
            );
        }
    }

    fn show_console_message(&self, _webview: WebView, level: ConsoleLogLevel, message: String) {
        if self.debug_web {
            eprintln!("[tab:{} console:{level:?}] {message}", self.tab_id);
        }
    }

    fn notify_media_session_event(&self, _webview: WebView, event: MediaSessionEvent) {
        if let MediaSessionEvent::PlaybackStateChange(state) = event {
            let playing = matches!(state, MediaSessionPlaybackState::Playing);
            if self.debug_web {
                eprintln!("[tab:{}] media_playing -> {playing}", self.tab_id);
            }
            if let Some(meta) = self.shared.borrow_mut().get_mut(&self.tab_id) {
                meta.is_playing_media = playing;
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum PendingWheelDelta {
    Line(f32, f32),
    Pixel(f64, f64),
}

#[derive(Debug, Clone, Copy)]
struct PendingWheel {
    delta: PendingWheelDelta,
    pos_px: PhysicalPosition<f64>,
    vp_x: f64,
    vp_y_from_top: f64,
    modifiers: ModifiersState,
}

impl PendingWheel {
    fn to_mouse_scroll_delta(self) -> MouseScrollDelta {
        match self.delta {
            PendingWheelDelta::Line(x, y) => MouseScrollDelta::LineDelta(x, y),
            PendingWheelDelta::Pixel(x, y) => {
                MouseScrollDelta::PixelDelta(PhysicalPosition::new(x, y))
            }
        }
    }
}

struct RunningState {
    // Drop order: live WebViews + FBOs -> ServoEngine -> egui_glow::Painter -> WindowRenderingContext -> Window.
    live_webviews: HashMap<u64, LiveWebView>,
    engine: ServoEngine,
    painter: egui_glow::Painter,
    rendering_context: Rc<WindowRenderingContext>,
    window: Rc<Window>,

    tab_manager: TabManager,
    shared_tabs: Rc<RefCell<HashMap<u64, TabMeta>>>,
    egui_ctx: egui::Context,
    input_bridge: EguiInputBridge,
    chrome: ChromeState,
    session_path: Option<PathBuf>,
    start_instant: Instant,
    cursor_pos_px: Option<PhysicalPosition<f64>>,
    pointer_in_content: bool,
    chrome_dragging: bool,
    webpage_focused: bool,
    next_idle_tick: Instant,
    next_active_tick: Instant,
    active_scroll_until: Instant,
    active_pump_until: Instant,
    debug_web: bool,
    session_dirty: bool,
    proxy: EventLoopProxy<BrowserEvent>,
    /// One offscreen surface (and so one WebRender instance) shared by all live tabs.
    shared_offscreen: Weak<OffscreenRenderingContext>,
    /// Set when Servo has a new frame; otherwise the last one is just blitted again.
    needs_paint: Rc<Cell<bool>>,
    next_repaint: Option<Instant>,
    trim_at: Option<Instant>,
    trim_debouncer: memory::TrimDebouncer,
    pending_wheel: Option<PendingWheel>,
    pending_resize: Option<PhysicalSize<u32>>,
}

impl Drop for RunningState {
    fn drop(&mut self) {
        self.persist_session();
        let _ = self.rendering_context.make_current();
        self.live_webviews.clear();
        self.engine.clear_active_webview();
        self.painter.destroy();
    }
}

impl RunningState {
    fn now_secs(&self) -> u64 {
        self.start_instant.elapsed().as_secs()
    }

    fn max_live_webviews(&self) -> usize {
        if self.chrome.warm_tabs {
            2
        } else {
            1
        }
    }

    fn ui_scale(&self) -> f64 {
        browser_tabs::session::normalize_ui_scale_percent(self.chrome.ui_scale_percent) as f64
            / 100.0
    }

    fn content_viewport(&self, win_size: PhysicalSize<u32>) -> ContentViewport {
        ContentViewport::compute(
            win_size,
            self.window.scale_factor() * self.ui_scale(),
            self.chrome.sidebar_visible,
            self.chrome.settings_open,
        )
    }

    fn active_tab_is_newtab(&self) -> bool {
        self.tab_manager
            .active_tab()
            .map(|t| t.url == NEWTAB_URL)
            .unwrap_or(true)
    }

    fn active_tab_animating(&self) -> bool {
        self.tab_manager
            .active_tab_id()
            .and_then(|id| self.shared_tabs.borrow().get(&id).map(|m| m.animating))
            .unwrap_or(false)
    }

    fn bump_pump(&mut self, duration: Duration) {
        let target = Instant::now() + duration;
        if target > self.active_pump_until {
            self.active_pump_until = target;
        }
    }

    fn bump_scroll(&mut self, duration: Duration) {
        let target = Instant::now() + duration;
        if target > self.active_scroll_until {
            self.active_scroll_until = target;
        }
        self.bump_pump(duration);
    }

    fn needs_fast_pump(&self, now: Instant) -> bool {
        if self.active_tab_is_newtab() {
            return false;
        }
        self.chrome.is_loading
            || self.active_tab_animating()
            || now < self.active_scroll_until
            || now < self.active_pump_until
    }

    fn active_live(&self) -> Option<&LiveWebView> {
        let id = self.tab_manager.active_tab_id()?;
        self.live_webviews.get(&id)
    }

    fn active_webview(&self) -> Option<WebView> {
        self.active_live().map(|l| l.webview.clone())
    }

    fn window_framebuffer_id(&self) -> Option<glow::NativeFramebuffer> {
        let (device, gl_ctx) = self.rendering_context.surfman_details();
        device
            .context_surface_info(&gl_ctx)
            .ok()
            .flatten()
            .and_then(|info| info.framebuffer_object)
            .and_then(|fbo| NonZeroU32::new(fbo.0.get()))
            .map(glow::NativeFramebuffer)
    }

    fn bind_window_framebuffer_if_complete(&self) -> bool {
        self.rendering_context.prepare_for_rendering();
        let target_fbo = self.window_framebuffer_id();
        let gl = self.painter.gl();
        // Safety: the GL context is current on this UI thread.
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, target_fbo);
            gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE
        }
    }

    fn persist_session(&mut self) {
        let Some(path) = &self.session_path else {
            return;
        };
        let data = SessionData {
            tabs: self.tab_manager.to_persisted_tabs(),
            active_index: self.tab_manager.active_index().unwrap_or(0),
            pins: self.chrome.pins.clone(),
            theme: self.chrome.theme_mode.to_session(),
            search_engine: self.chrome.search_engine.to_session(),
            warm_tabs: self.chrome.warm_tabs,
            sidebar_visible: self.chrome.sidebar_visible,
            sleep_after_secs: self.chrome.sleep_after_secs,
            ui_scale_percent: self.chrome.ui_scale_percent,
        };
        if let Err(e) = save_session(path, &data) {
            eprintln!("Failed to save session: {e}");
        }
        self.session_dirty = false;
    }

    fn drop_live_tab(&mut self, tab_id: u64) {
        if self.tab_manager.active_tab_id() == Some(tab_id) {
            self.engine.clear_active_webview();
        }
        // GL objects must be deleted while our context is current.
        let _ = self.rendering_context.make_current();
        if self.live_webviews.remove(&tab_id).is_some() {
            self.rendering_context.prepare_for_rendering();
            self.engine.spin_event_loop();
            self.trim_at = Some(Instant::now() + TRIM_DELAY);
            if self.debug_web {
                eprintln!(
                    "[mem] dropped tab {tab_id} -> live_webviews={} live_contexts={}",
                    self.live_webviews.len(),
                    self.shared_offscreen.strong_count(),
                );
            }
        }
        self.tab_manager.mark_suspended(tab_id);
    }

    fn enforce_live_cap(&mut self) {
        let cap = self.max_live_webviews();
        let evicted = self.tab_manager.evict_lru_tabs(cap);
        for id in evicted {
            self.drop_live_tab(id);
        }
    }

    /// Returns `true` if any tab was put to sleep.
    fn suspend_idle_tabs(&mut self) -> bool {
        let now = self.now_secs();
        // The idle clock starts when a tab stops being active, not when it was selected.
        if let Some(active) = self.tab_manager.active_tab_id() {
            self.tab_manager.touch_active_time(active, now);
        }
        let shared = self.shared_tabs.clone();
        let idle = self.tab_manager.tabs_idle_longer_than_filtered(
            self.chrome.sleep_after_secs,
            now,
            |tid| {
                shared
                    .borrow()
                    .get(&tid)
                    .map(|m| m.is_playing_media)
                    .unwrap_or(false)
            },
        );
        let any = !idle.is_empty();
        for id in idle {
            self.drop_live_tab(id);
        }
        any
    }

    fn trim_memory(&mut self) {
        let before_mb = self.chrome.refresh_ram_now();
        let active = self.tab_manager.active_tab_id();
        let background: Vec<u64> = self
            .live_webviews
            .keys()
            .copied()
            .filter(|&id| {
                let playing = self
                    .shared_tabs
                    .borrow()
                    .get(&id)
                    .map(|m| m.is_playing_media)
                    .unwrap_or(false);
                Some(id) != active && !playing
            })
            .collect();
        for id in background {
            self.drop_live_tab(id);
        }
        if let Some(servo) = self.engine.servo() {
            servo.network_manager().clear_cache();
        }
        memory::reclaim_os_memory();
        self.trim_debouncer.record(Instant::now());
        let after_mb = self.chrome.refresh_ram_now();
        self.chrome.set_trim_notice(before_mb, after_mb);
        if self.debug_web {
            eprintln!("[mem] manual trim: {before_mb} MB -> {after_mb} MB");
        }
        // Run once more after Servo's threads finish asynchronous teardown.
        self.trim_at = Some(Instant::now() + TRIM_DELAY);
        self.window.request_redraw();
    }

    /// Start Servo the first time a web page is needed.
    fn ensure_engine(&mut self) -> bool {
        if self.engine.servo().is_some() {
            return true;
        }
        let config = BrowserConfig {
            home_url: SERVO_INIT_HOME_URL.to_string(),
            user_agent: String::new(),
            hardware_acceleration: true,
        };
        let waker = ServoWaker {
            proxy: self.proxy.clone(),
        };
        match self
            .engine
            .init_with_waker_and_debug(&config, Box::new(waker), self.debug_web)
        {
            Ok(()) => true,
            Err(e) => {
                eprintln!("Failed to initialize ServoEngine: {e}");
                false
            }
        }
    }

    fn open_externally(&self) {
        let Some(tab) = self.tab_manager.active_tab() else {
            return;
        };
        // Only web URLs are handed to the OS.
        if !(tab.url.starts_with("https://") || tab.url.starts_with("http://")) {
            return;
        }
        let mut command = if cfg!(target_os = "macos") {
            std::process::Command::new("open")
        } else if cfg!(target_os = "windows") {
            let mut c = std::process::Command::new("rundll32");
            c.arg("url.dll,FileProtocolHandler");
            c
        } else {
            std::process::Command::new("xdg-open")
        };
        match command.arg(&tab.url).spawn() {
            // Reap the helper off the UI thread so it does not linger as a zombie.
            Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
            Err(e) => eprintln!("Could not open the default browser: {e}"),
        }
    }

    /// Show only `tab_id`; tabs share a surface, so the others must be hidden.
    fn show_only(&self, tab_id: u64) {
        for (&id, live) in &self.live_webviews {
            if id == tab_id {
                live.webview.show();
            } else {
                live.webview.hide();
            }
        }
        self.needs_paint.set(true);
    }

    fn sync_servo_viewport(&mut self, win_size: PhysicalSize<u32>) {
        if win_size.width == 0 || win_size.height == 0 {
            return;
        }
        let vp = self.content_viewport(win_size);
        let safe_vp_size = vp.physical_size();
        if self.rendering_context.make_current().is_err() {
            return;
        }
        let _gl_guard = GlStateGuard::save(self.painter.gl().clone());
        let scale = euclid::Scale::new(self.window.scale_factor() as f32);
        if let Some(wv) = self.active_webview() {
            // Never pre-resize the offscreen context before `wv.resize()`:
            // Servo's `resize_rendering_context` early-returns if `ctx.size() == new_size`.
            wv.set_hidpi_scale_factor(scale);
            wv.resize(safe_vp_size);
            self.needs_paint.set(true);
        }
        drain_gl_errors(self.painter.gl(), "sync-viewport");
        drop(_gl_guard);
        self.rendering_context.prepare_for_rendering();
        self.engine.spin_event_loop();
    }

    fn ensure_live_webview(&mut self, tab_id: u64, url: &Url) -> Option<WebView> {
        let now = self.now_secs();
        if let Some(existing) = self.live_webviews.get(&tab_id) {
            let wv = existing.webview.clone();
            self.tab_manager.mark_live(tab_id, now);
            self.show_only(tab_id);
            return Some(wv);
        }

        if !self.ensure_engine() {
            return None;
        }
        let servo = self.engine.servo()?;
        if self.rendering_context.make_current().is_err() {
            return None;
        }
        let vp = self.content_viewport(self.window.inner_size());
        let safe_size = vp.physical_size();
        let offscreen_context = self.shared_offscreen.upgrade().unwrap_or_else(|| {
            Rc::new(self.rendering_context.offscreen_context(safe_size))
        });
        self.shared_offscreen = Rc::downgrade(&offscreen_context);
        self.rendering_context.prepare_for_rendering();

        let delegate = Rc::new(TabWebViewDelegate {
            tab_id,
            window: self.window.clone(),
            shared: self.shared_tabs.clone(),
            debug_web: self.debug_web,
            needs_paint: self.needs_paint.clone(),
        });
        let wv = WebViewBuilder::new(servo, offscreen_context.clone())
            .url(url.clone())
            .hidpi_scale_factor(euclid::Scale::new(self.window.scale_factor() as f32))
            .delegate(delegate)
            .build();
        wv.resize(safe_size);
        self.live_webviews.insert(
            tab_id,
            LiveWebView {
                webview: wv.clone(),
                offscreen_context,
            },
        );
        self.tab_manager.mark_live(tab_id, now);
        self.show_only(tab_id);
        self.engine.set_active_webview(wv.clone());
        self.enforce_live_cap();
        self.bump_pump(NAV_PUMP_DURATION);
        self.engine.spin_event_loop();
        Some(wv)
    }

    fn open_new_tab(&mut self, raw_url: &str, focus_search: bool) {
        let url = normalize_navigation_target(raw_url, self.chrome.search_engine);
        let url_str = url.to_string();
        let is_newtab = url_str == NEWTAB_URL;

        if let Some(prev_wv) = self.active_webview() {
            prev_wv.hide();
        }

        let tab_id = match self.tab_manager.open_tab(&url_str) {
            Ok(id) => id,
            Err(e) => {
                eprintln!("Failed to open tab: {e}");
                return;
            }
        };

        self.shared_tabs
            .borrow_mut()
            .insert(tab_id, TabMeta::new(url_str.clone(), !is_newtab));

        if is_newtab {
            self.engine.clear_active_webview();
            self.enforce_live_cap();
            self.webpage_focused = false;
            self.chrome.address_text.clear();
            self.chrome.newtab_search_text.clear();
            self.chrome.is_loading = false;
            self.chrome.can_go_back = false;
            self.chrome.can_go_forward = false;
            if focus_search {
                self.chrome.focus_newtab_search();
            }
        } else {
            self.ensure_live_webview(tab_id, &url);
            self.chrome.address_text = url_str;
            self.chrome.is_loading = true;
            self.chrome.can_go_back = false;
            self.chrome.can_go_forward = false;
            self.webpage_focused = true;
        }
        self.session_dirty = true;
        self.window.request_redraw();
    }

    fn activate_tab_by_id(&mut self, tab_id: u64) {
        if let Some(prev_wv) = self.active_webview() {
            if self.tab_manager.active_tab_id() != Some(tab_id) {
                prev_wv.hide();
            }
        }
        if !self.tab_manager.select_tab(tab_id) {
            return;
        }

        let tab_url = self
            .tab_manager
            .tab(tab_id)
            .map(|t| t.url.clone())
            .unwrap_or_else(|| NEWTAB_URL.to_string());

        if tab_url == NEWTAB_URL {
            self.engine.clear_active_webview();
            self.webpage_focused = false;
            self.chrome.address_text.clear();
            self.chrome.is_loading = false;
            self.chrome.can_go_back = false;
            self.chrome.can_go_forward = false;
        } else if let Ok(parsed) = Url::parse(&tab_url) {
            if let Some(wv) = self.ensure_live_webview(tab_id, &parsed) {
                wv.show();
                wv.set_hidpi_scale_factor(euclid::Scale::new(self.window.scale_factor() as f32));
                let vp = self.content_viewport(self.window.inner_size());
                wv.resize(vp.physical_size());
                self.engine.set_active_webview(wv);
                self.webpage_focused = true;
            }
        }

        self.sync_chrome_from_active_tab(true);
        self.session_dirty = true;
        self.engine.spin_event_loop();
        self.window.request_redraw();
    }

    fn select_tab(&mut self, tab_id: u64) {
        if self.tab_manager.active_tab_id() == Some(tab_id) {
            return;
        }
        self.activate_tab_by_id(tab_id);
    }

    fn close_tab(&mut self, tab_id: u64) {
        let was_active = self.tab_manager.active_tab_id() == Some(tab_id);
        self.drop_live_tab(tab_id);
        self.shared_tabs.borrow_mut().remove(&tab_id);
        let _ = self.tab_manager.close_tab(tab_id);

        if self.tab_manager.is_empty() {
            self.open_new_tab(NEWTAB_URL, false);
            return;
        }

        if was_active {
            if let Some(new_id) = self.tab_manager.active_tab_id() {
                self.activate_tab_by_id(new_id);
            }
        }
        self.session_dirty = true;
        self.engine.spin_event_loop();
        self.window.request_redraw();
    }

    fn close_active_tab(&mut self) {
        if let Some(id) = self.tab_manager.active_tab_id() {
            self.close_tab(id);
        }
    }

    fn reopen_closed_tab(&mut self) {
        if let Some(prev_wv) = self.active_webview() {
            prev_wv.hide();
        }
        if let Some(new_id) = self.tab_manager.reopen_last_closed() {
            if let Some(entry) = self.tab_manager.tab(new_id) {
                let url = entry.url.clone();
                let is_newtab = url == NEWTAB_URL;
                self.shared_tabs
                    .borrow_mut()
                    .insert(new_id, TabMeta::new(url, !is_newtab));
            }
            self.activate_tab_by_id(new_id);
        }
    }

    fn navigate_active(&mut self, raw: &str) {
        let url = normalize_navigation_target(raw, self.chrome.search_engine);
        let url_str = url.to_string();

        let Some(active_id) = self.tab_manager.active_tab_id() else {
            self.open_new_tab(&url_str, false);
            return;
        };

        if url_str == NEWTAB_URL {
            self.drop_live_tab(active_id);
            self.tab_manager.update_tab_url(active_id, url_str.clone());
            self.tab_manager
                .update_tab_title(active_id, Some("New Tab".to_string()));
            if let Some(meta) = self.shared_tabs.borrow_mut().get_mut(&active_id) {
                meta.url = url_str;
                meta.url_dirty = false;
                meta.title = Some("New Tab".to_string());
                meta.is_loading = false;
            }
            self.chrome.address_text.clear();
            self.chrome.newtab_search_text.clear();
            self.chrome.is_loading = false;
            self.webpage_focused = false;
            self.session_dirty = true;
            self.window.request_redraw();
            return;
        }

        let already_live = self.live_webviews.contains_key(&active_id);
        self.tab_manager.update_tab_url(active_id, url_str.clone());
        if let Some(meta) = self.shared_tabs.borrow_mut().get_mut(&active_id) {
            meta.url = url_str.clone();
            meta.url_dirty = false;
            meta.is_loading = true;
        }

        self.chrome.address_text = url_str.clone();
        self.chrome.is_loading = true;
        self.chrome.clear_text_focus(&self.egui_ctx);
        self.webpage_focused = true;

        if already_live {
            if let Some(wv) = self.live_webviews.get(&active_id).map(|l| l.webview.clone()) {
                self.show_only(active_id);
                wv.set_focused(true);
                self.engine.set_active_webview(wv);
            }
            self.tab_manager.mark_live(active_id, self.now_secs());
            if let Err(e) = self.engine.navigate(&url) {
                eprintln!("Navigation error for {url_str}: {e}");
                self.chrome.is_loading = false;
            }
        } else if let Some(wv) = self.ensure_live_webview(active_id, &url) {
            wv.set_focused(true);
        }
        if url_str != NEWTAB_URL {
            self.bump_pump(NAV_PUMP_DURATION);
        }
        self.session_dirty = true;
        self.window.request_redraw();
    }

    fn toggle_pin_current(&mut self) {
        let Some(tab) = self.tab_manager.active_tab() else {
            return;
        };
        if tab.url == NEWTAB_URL {
            return;
        }
        let url = tab.url.clone();
        let title = tab
            .title
            .clone()
            .filter(|s| !s.is_empty())
            .or_else(|| {
                Url::parse(&url)
                    .ok()
                    .and_then(|u| u.host_str().map(str::to_string))
            })
            .unwrap_or_else(|| url.clone());

        if let Some(pos) = self.chrome.pins.iter().position(|p| p.url == url) {
            self.chrome.pins.remove(pos);
        } else {
            self.chrome.pins.push(SessionPin::new(title, url));
        }
        self.session_dirty = true;
        self.window.request_redraw();
    }

    fn add_pin(&mut self, title: String, raw_url: String) {
        let url = normalize_navigation_target(&raw_url, self.chrome.search_engine).to_string();
        if url == NEWTAB_URL {
            return;
        }
        if !self.chrome.pins.iter().any(|p| p.url == url) {
            self.chrome.pins.push(SessionPin::new(title, url));
            self.session_dirty = true;
        }
        self.window.request_redraw();
    }

    fn remove_pin(&mut self, url: &str) {
        self.chrome.pins.retain(|p| p.url != url);
        self.session_dirty = true;
        self.window.request_redraw();
    }

    fn adjust_page_zoom(&mut self, delta: Option<f32>) {
        if let Some(wv) = self.active_webview() {
            let next = match delta {
                Some(d) => (wv.page_zoom() + d).clamp(0.5, 3.0),
                None => 1.0,
            };
            wv.set_page_zoom(next);
            self.engine.spin_event_loop();
            self.window.request_redraw();
        }
    }

    fn sync_chrome_from_active_tab(&mut self, force_url: bool) {
        for (&id, meta) in self.shared_tabs.borrow().iter() {
            self.tab_manager.sync_tab(id, &meta.url, meta.title.as_deref());
        }

        let Some(active_id) = self.tab_manager.active_tab_id() else {
            return;
        };

        let mut shared = self.shared_tabs.borrow_mut();
        if let Some(meta) = shared.get_mut(&active_id) {
            if (force_url || meta.url_dirty) && !self.chrome.address_bar_has_focus {
                if meta.url == NEWTAB_URL {
                    self.chrome.address_text.clear();
                } else {
                    self.chrome.address_text = meta.url.clone();
                }
                meta.url_dirty = false;
                self.session_dirty = true;
            }
            self.chrome.is_loading = meta.is_loading && meta.url != NEWTAB_URL;
            self.chrome.can_go_back = meta.can_go_back;
            self.chrome.can_go_forward = meta.can_go_forward;
        }
    }

    fn handle_chrome_actions(&mut self, actions: Vec<ChromeAction>) {
        let mut viewport_changed = false;
        for action in actions {
            match action {
                ChromeAction::Navigate(target) => self.navigate_active(&target),
                ChromeAction::GoHome => self.navigate_active(NEWTAB_URL),
                ChromeAction::Back => {
                    let _ = self.engine.go_back();
                    self.window.request_redraw();
                }
                ChromeAction::Forward => {
                    let _ = self.engine.go_forward();
                    self.window.request_redraw();
                }
                ChromeAction::Reload => {
                    if !self.active_tab_is_newtab() {
                        let _ = self.engine.reload();
                    }
                    self.window.request_redraw();
                }
                ChromeAction::Stop => {
                    let _ = self.engine.stop();
                    self.chrome.is_loading = false;
                    self.window.request_redraw();
                }
                ChromeAction::NewTab => self.open_new_tab(NEWTAB_URL, true),
                ChromeAction::SelectTab(id) => self.select_tab(id),
                ChromeAction::CloseTab(id) => self.close_tab(id),
                ChromeAction::TogglePinCurrent => self.toggle_pin_current(),
                ChromeAction::AddPin { title, url } => self.add_pin(title, url),
                ChromeAction::RemovePin(url) => self.remove_pin(&url),
                ChromeAction::ToggleSidebar => {
                    self.chrome.sidebar_visible = !self.chrome.sidebar_visible;
                    self.session_dirty = true;
                    viewport_changed = true;
                }
                ChromeAction::ToggleSettings => {
                    self.chrome.settings_open = !self.chrome.settings_open;
                    viewport_changed = true;
                }
                ChromeAction::ToggleWarmTabs => {
                    self.chrome.warm_tabs = !self.chrome.warm_tabs;
                    self.enforce_live_cap();
                    self.session_dirty = true;
                    self.window.request_redraw();
                }
                ChromeAction::SetTheme(mode) => {
                    self.chrome.theme_mode = mode;
                    theme::apply_theme(&self.egui_ctx, mode);
                    self.window.set_theme(Some(mode.winit_theme()));
                    self.session_dirty = true;
                    self.window.request_redraw();
                }
                ChromeAction::SetSearchEngine(engine) => {
                    self.chrome.search_engine = engine;
                    self.session_dirty = true;
                    self.window.request_redraw();
                }
                ChromeAction::TrimMemory => self.trim_memory(),
                ChromeAction::OpenExternally => self.open_externally(),
                ChromeAction::SetSleepAfter(secs) => {
                    self.chrome.sleep_after_secs = secs;
                    self.session_dirty = true;
                    self.window.request_redraw();
                }
                ChromeAction::SetUiScale(percent) => {
                    let normalized = browser_tabs::session::normalize_ui_scale_percent(percent);
                    self.chrome.ui_scale_percent = normalized;
                    self.egui_ctx.set_zoom_factor(normalized as f32 / 100.0);
                    self.session_dirty = true;
                    viewport_changed = true;
                }
                ChromeAction::StartWindowDrag => {
                    self.chrome_dragging = false;
                    let _ = self.window.drag_window();
                }
            }
        }
        if viewport_changed {
            self.sync_servo_viewport(self.window.inner_size());
            self.window.request_redraw();
        }
    }

    fn handle_resize(&mut self, new_size: PhysicalSize<u32>) {
        if new_size.width == 0 || new_size.height == 0 {
            return;
        }
        if self.rendering_context.make_current().is_err() {
            return;
        }
        let _gl_guard = GlStateGuard::save(self.painter.gl().clone());
        let safe_win_size = PhysicalSize::new(new_size.width.max(1), new_size.height.max(1));
        self.rendering_context.resize(safe_win_size);
        let vp = self.content_viewport(safe_win_size);
        let safe_vp_size = vp.physical_size();
        let scale = euclid::Scale::new(self.window.scale_factor() as f32);
        if let Some(wv) = self.active_webview() {
            wv.set_hidpi_scale_factor(scale);
            wv.resize(safe_vp_size);
            self.needs_paint.set(true);
        }
        drain_gl_errors(self.painter.gl(), "resize");
        drop(_gl_guard);
        self.rendering_context.prepare_for_rendering();
        self.engine.spin_event_loop();
        self.window.request_redraw();
    }

    fn flush_pending_wheel(&mut self) {
        let Some(pw) = self.pending_wheel.take() else {
            return;
        };
        if let Some(wv) = self.active_webview() {
            if self.debug_web {
                eprintln!(
                    "[wheel:flush] delta={:?} vp_pos=({:.1},{:.1})",
                    pw.delta,
                    pw.pos_px.x - pw.vp_x,
                    pw.pos_px.y - pw.vp_y_from_top,
                );
            }
            wv.notify_input_event(servo_wheel_event(
                pw.to_mouse_scroll_delta(),
                pw.pos_px,
                pw.vp_x,
                pw.vp_y_from_top,
                pw.modifiers,
            ));
            self.engine.spin_event_loop();
        }
    }

    fn queue_wheel_event(
        &mut self,
        delta: MouseScrollDelta,
        pos_px: PhysicalPosition<f64>,
        vp_x: f64,
        vp_y_from_top: f64,
        modifiers: ModifiersState,
    ) {
        let next = match delta {
            MouseScrollDelta::LineDelta(x, y) => PendingWheelDelta::Line(x, y),
            MouseScrollDelta::PixelDelta(p) => PendingWheelDelta::Pixel(p.x, p.y),
        };
        match (self.pending_wheel.as_mut(), next) {
            (
                Some(PendingWheel {
                    delta: PendingWheelDelta::Pixel(ax, ay),
                    pos_px: ap,
                    vp_x: avx,
                    vp_y_from_top: avy,
                    modifiers: am,
                }),
                PendingWheelDelta::Pixel(bx, by),
            ) => {
                *ax += bx;
                *ay += by;
                *ap = pos_px;
                *avx = vp_x;
                *avy = vp_y_from_top;
                *am = modifiers;
            }
            (
                Some(PendingWheel {
                    delta: PendingWheelDelta::Line(ax, ay),
                    pos_px: ap,
                    vp_x: avx,
                    vp_y_from_top: avy,
                    modifiers: am,
                }),
                PendingWheelDelta::Line(bx, by),
            ) => {
                *ax += bx;
                *ay += by;
                *ap = pos_px;
                *avx = vp_x;
                *avy = vp_y_from_top;
                *am = modifiers;
            }
            _ => {
                if self.pending_wheel.is_some() {
                    self.flush_pending_wheel();
                }
                self.pending_wheel = Some(PendingWheel {
                    delta: next,
                    pos_px,
                    vp_x,
                    vp_y_from_top,
                    modifiers,
                });
            }
        }
    }

    fn render(&mut self) {
        // Coalesce bursty resize & trackpad scroll events to once per frame.
        if let Some(new_size) = self.pending_resize.take() {
            self.handle_resize(new_size);
        }
        self.flush_pending_wheel();

        let win_size = self.window.inner_size();
        if win_size.width == 0 || win_size.height == 0 {
            return;
        }
        let scale_factor = self.window.scale_factor().max(0.5);
        let is_newtab = self.active_tab_is_newtab();
        let vp = self.content_viewport(win_size);

        self.sync_chrome_from_active_tab(false);

        if self.rendering_context.make_current().is_err() {
            return;
        }

        let gl_arc = self.painter.gl().clone();
        let _gl_guard = GlStateGuard::save(gl_arc.clone());
        drain_gl_errors(&gl_arc, "pre-render");

        // 1. Paint active Servo WebView first (when not on the native New Tab Page).
        let mut painted_ctx = None;
        if !is_newtab && vp.has_area {
            if let Some(live) = self.active_live() {
                if self.needs_paint.replace(false) {
                    live.webview.paint();
                }
                painted_ctx = Some(live.offscreen_context.clone());
            }
        }

        // 2. Bind and verify `WindowRenderingContext`'s actual surfman FBO (non-zero on macOS).
        if !self.bind_window_framebuffer_if_complete() {
            eprintln!("Rustium warning: window framebuffer incomplete; skipping frame");
            drain_gl_errors(&gl_arc, "incomplete-window-fbo");
            return;
        }

        let clear = self.chrome.palette().clear_color_gl();
        // Safety: GL context is current and bound window FBO is complete.
        unsafe {
            gl_arc.disable(glow::SCISSOR_TEST);
            gl_arc.viewport(0, 0, win_size.width as i32, win_size.height as i32);
            gl_arc.clear_color(clear[0], clear[1], clear[2], clear[3]);
            gl_arc.clear(glow::COLOR_BUFFER_BIT);
        }

        // 3. Blit offscreen Servo framebuffer cleanly to `(vp.x, 0) .. (vp.x + vp.width, vp.height)`
        //    in OpenGL bottom-left coordinates.
        if let Some(offscreen_ctx) = painted_ctx {
            if let Some(blit) = offscreen_ctx.render_to_parent_callback() {
                let target_rect = euclid::default::Rect::new(
                    euclid::default::Point2D::new(vp.x as i32, 0),
                    euclid::default::Size2D::new(vp.width as i32, vp.height as i32),
                );
                let glow_ctx = self.rendering_context.glow_gl_api();
                blit(&glow_ctx, target_rect);
            }
        }

        // 4. Run egui with strict single-scale contract (`zoom_factor = 1.0`).
        let diagnostics = DiagnosticsInfo {
            live_webviews: self.live_webviews.len(),
            live_contexts: self.shared_offscreen.strong_count(),
            sleeping_tabs: self.tab_manager.suspended_count(),
            scale_factor: scale_factor as f32,
        };
        let ui_scale = self.ui_scale();
        let raw_input =
            self.input_bridge
                .take_raw_input(win_size.width, win_size.height, scale_factor, ui_scale);
        let tab_manager = &self.tab_manager;
        let chrome = &mut self.chrome;
        let mut actions = Vec::new();
        let full_output = self.egui_ctx.run(raw_input, |ctx| {
            actions = chrome::draw_ui(ctx, tab_manager, chrome, is_newtab, diagnostics);
        });

        let pointer_in_webpage = !is_newtab
            && self
                .cursor_pos_px
                .map(|p| vp.contains(p))
                .unwrap_or(false);
        self.input_bridge.apply_platform_output(
            &full_output.platform_output,
            &self.window,
            !pointer_in_webpage,
        );

        if pointer_in_webpage {
            let active_cursor = self
                .tab_manager
                .active_tab_id()
                .and_then(|id| self.shared_tabs.borrow().get(&id).map(|m| m.cursor))
                .unwrap_or(ServoCursor::Default);
            self.input_bridge
                .set_window_cursor(servo_cursor_to_winit(active_cursor), &self.window);
        }

        let clipped_primitives = self
            .egui_ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);

        if self.bind_window_framebuffer_if_complete() {
            // Safety: GL context is current and window FBO is complete.
            unsafe {
                gl_arc.viewport(
                    0,
                    0,
                    win_size.width.max(1) as i32,
                    win_size.height.max(1) as i32,
                );
            }
            self.painter.paint_and_update_textures(
                [win_size.width.max(1), win_size.height.max(1)],
                full_output.pixels_per_point,
                &clipped_primitives,
                &full_output.textures_delta,
            );
        }

        drain_gl_errors(&gl_arc, "post-egui");
        drop(_gl_guard);
        self.rendering_context.prepare_for_rendering();

        // 5. Present composite frame.
        self.rendering_context.present();

        // New web frames request their own redraw; this only serves egui's timers.
        let delay = full_output
            .viewport_output
            .values()
            .map(|v| v.repaint_delay)
            .min()
            .unwrap_or(Duration::MAX);
        self.next_repaint = None;
        if delay.is_zero() {
            self.window.request_redraw();
        } else {
            self.next_repaint = Instant::now().checked_add(delay);
        }

        if !actions.is_empty() {
            self.handle_chrome_actions(actions);
        }
    }

    fn shortcut_modifier(&self, modifiers: ModifiersState) -> bool {
        if modifiers.alt_key() {
            return false;
        }
        if cfg!(target_os = "macos") {
            modifiers.super_key()
        } else {
            modifiers.control_key()
        }
    }

    /// Handle Milestone D keyboard shortcuts without hijacking text inputs or web forms
    /// (except `Mod+L` and `Esc`).
    fn handle_shortcut(
        &mut self,
        logical_key: &WinitKey,
        modifiers: ModifiersState,
        text_focused: bool,
    ) -> bool {
        // `Esc` closes settings drawer or speed-dial editor first.
        if matches!(logical_key, WinitKey::Named(NamedKey::Escape)) {
            if self.chrome.pin_editor.open {
                self.chrome.pin_editor.close();
                self.window.request_redraw();
                return true;
            }
            if self.chrome.settings_open && !self.chrome.address_bar_has_focus {
                self.chrome.settings_open = false;
                self.sync_servo_viewport(self.window.inner_size());
                self.window.request_redraw();
                return true;
            }
            return false;
        }

        // `Alt+Left` / `Alt+Right`: history navigation (only when not typing in chrome).
        if modifiers.alt_key() && !modifiers.super_key() && !modifiers.control_key() && !text_focused {
            match logical_key {
                WinitKey::Named(NamedKey::ArrowLeft) => {
                    let _ = self.engine.go_back();
                    self.window.request_redraw();
                    return true;
                }
                WinitKey::Named(NamedKey::ArrowRight) => {
                    let _ = self.engine.go_forward();
                    self.window.request_redraw();
                    return true;
                }
                _ => {}
            }
        }

        // `F5`: reload active tab
        if matches!(logical_key, WinitKey::Named(NamedKey::F5)) {
            if !self.active_tab_is_newtab() {
                let _ = self.engine.reload();
                self.window.request_redraw();
            }
            return true;
        }

        if !self.shortcut_modifier(modifiers) {
            return false;
        }

        // `Mod+L` always focuses the omnibox (even inside a webpage form).
        if let WinitKey::Character(s) = logical_key {
            if s.eq_ignore_ascii_case("l") && !modifiers.shift_key() {
                self.webpage_focused = false;
                if let Some(wv) = self.active_webview() {
                    wv.set_focused(false);
                }
                self.chrome.focus_address_bar();
                self.window.request_redraw();
                return true;
            }
        }

        // Avoid hijacking editing shortcuts when a chrome text box has focus.
        if text_focused {
            return false;
        }

        // `Mod+Tab` / `Mod+Shift+Tab`: cycle tabs.
        if matches!(logical_key, WinitKey::Named(NamedKey::Tab)) {
            let delta = if modifiers.shift_key() { -1 } else { 1 };
            if let Some(next_id) = self.tab_manager.cycle_tab(delta) {
                self.activate_tab_by_id(next_id);
            }
            return true;
        }

        let WinitKey::Character(s) = logical_key else {
            return false;
        };
        let lower = s.to_ascii_lowercase();
        match (lower.as_str(), modifiers.shift_key()) {
            ("t", false) => {
                self.open_new_tab(NEWTAB_URL, true);
                true
            }
            ("t", true) => {
                self.reopen_closed_tab();
                true
            }
            ("w", false) => {
                self.close_active_tab();
                true
            }
            ("r", false) => {
                if !self.active_tab_is_newtab() {
                    let _ = self.engine.reload();
                    self.window.request_redraw();
                }
                true
            }
            ("m", true) => {
                self.trim_memory();
                true
            }
            ("o", true) => {
                self.open_externally();
                true
            }
            ("d", false) => {
                self.toggle_pin_current();
                true
            }
            (",", false) => {
                self.chrome.settings_open = !self.chrome.settings_open;
                self.sync_servo_viewport(self.window.inner_size());
                self.window.request_redraw();
                true
            }
            ("b", true) => {
                self.chrome.sidebar_visible = !self.chrome.sidebar_visible;
                self.session_dirty = true;
                self.sync_servo_viewport(self.window.inner_size());
                self.window.request_redraw();
                true
            }
            ("=", _) | ("+", _) => {
                self.adjust_page_zoom(Some(0.1));
                true
            }
            ("-", false) => {
                self.adjust_page_zoom(Some(-0.1));
                true
            }
            ("0", false) => {
                self.adjust_page_zoom(None);
                true
            }
            ("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8", false) => {
                if let Ok(n) = lower.parse::<usize>() {
                    if let Some(id) = self.tab_manager.select_index(n - 1) {
                        self.activate_tab_by_id(id);
                    }
                    true
                } else {
                    false
                }
            }
            ("9", false) => {
                let last = self.tab_manager.len().saturating_sub(1);
                if let Some(id) = self.tab_manager.select_index(last) {
                    self.activate_tab_by_id(id);
                }
                true
            }
            _ => false,
        }
    }
}

/// Top-level `winit` application handler for Rustium.
pub struct BrowserApp {
    proxy: EventLoopProxy<BrowserEvent>,
    launch_options: LaunchOptions,
    running: Option<RunningState>,
}

impl BrowserApp {
    pub fn new(proxy: EventLoopProxy<BrowserEvent>) -> Self {
        Self {
            proxy,
            launch_options: LaunchOptions::default(),
            running: None,
        }
    }

    pub fn with_launch_options(mut self, launch_options: LaunchOptions) -> Self {
        self.launch_options = launch_options;
        self
    }
}

impl ApplicationHandler<BrowserEvent> for BrowserApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }

        // Dynamic screen-aware window sizing & centering across macOS, Windows, and Linux.
        let monitor = event_loop
            .primary_monitor()
            .or_else(|| event_loop.available_monitors().next());
        let (win_logical_w, win_logical_h, win_pos) = if let Some(m) = monitor {
            let scale = m.scale_factor().max(0.5);
            let mon_phys = m.size();
            let mon_pos = m.position();
            let mon_w = mon_phys.width as f64 / scale;
            let mon_h = mon_phys.height as f64 / scale;
            let w = (mon_w * 0.86).clamp(960.0, 1440.0);
            let h = (mon_h * 0.84).clamp(640.0, 920.0);
            let x = mon_pos.x as f64 / scale + ((mon_w - w) * 0.5).max(0.0);
            let y = mon_pos.y as f64 / scale + ((mon_h - h) * 0.5).max(0.0);
            (w, h, Some(LogicalPosition::new(x, y)))
        } else {
            (1280.0, 800.0, None)
        };

        let logo = theme::load_garuda_logo();
        let window_icon = logo
            .as_ref()
            .and_then(|l| l.window_icon.clone())
            .or_else(theme::fallback_window_icon);

        // Restore theme before creating the window so native OS chrome matches immediately.
        let session_path = session_file_path();
        let session = session_path
            .as_deref()
            .map(load_session)
            .unwrap_or_default();
        let theme_mode = ThemeMode::from_session(session.theme);
        let search_engine = SearchEngine::from_session(session.search_engine);

        let mut attrs = Window::default_attributes()
            .with_title("Rustium")
            .with_inner_size(LogicalSize::new(win_logical_w, win_logical_h))
            .with_min_inner_size(LogicalSize::new(640.0, 420.0))
            .with_window_icon(window_icon)
            .with_theme(Some(theme_mode.winit_theme()));
        if let Some(pos) = win_pos {
            attrs = attrs.with_position(pos);
        }
        #[cfg(target_os = "macos")]
        {
            use winit::platform::macos::WindowAttributesExtMacOS;
            attrs = attrs
                .with_titlebar_transparent(true)
                .with_title_hidden(true)
                .with_fullsize_content_view(true);
        }
        #[cfg(not(target_os = "macos"))]
        {
            attrs = attrs.with_decorations(true);
        }

        let window = match event_loop.create_window(attrs) {
            Ok(w) => Rc::new(w),
            Err(e) => {
                eprintln!("Failed to create Rustium window: {e}");
                event_loop.exit();
                return;
            }
        };

        let display_handle = match event_loop.display_handle() {
            Ok(dh) => dh,
            Err(e) => {
                eprintln!("Failed to obtain display handle: {e}");
                event_loop.exit();
                return;
            }
        };
        let window_handle = match window.window_handle() {
            Ok(wh) => wh,
            Err(e) => {
                eprintln!("Failed to obtain window handle: {e}");
                event_loop.exit();
                return;
            }
        };

        let win_size = window.inner_size();
        let rendering_context = match WindowRenderingContext::new(
            display_handle,
            window_handle,
            PhysicalSize::new(win_size.width.max(1), win_size.height.max(1)),
        ) {
            Ok(ctx) => Rc::new(ctx),
            Err(e) => {
                eprintln!("Failed to create Servo WindowRenderingContext: {e:?}");
                event_loop.exit();
                return;
            }
        };

        if let Err(e) = rendering_context.make_current() {
            eprintln!("Failed to make OpenGL context current: {e:?}");
            event_loop.exit();
            return;
        }

        let egui_gl = {
            let (device, gl_ctx) = rendering_context.surfman_details();
            // `egui_glow::Painter::new` requires `Arc<glow::Context>`; all GL calls stay on the UI thread.
            #[allow(clippy::arc_with_non_send_sync)]
            // Safety: `rendering_context` is current on this UI thread and `get_proc_address`
            // loads function pointers valid for the lifetime of this shared GL context.
            unsafe {
                Arc::new(glow::Context::from_loader_function(|name| {
                    device.get_proc_address(&gl_ctx, name)
                }))
            }
        };

        let painter = match egui_glow::Painter::new(egui_gl.clone(), "", None) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("Failed to create egui_glow Painter: {e}");
                event_loop.exit();
                return;
            }
        };

        rendering_context.prepare_for_rendering();
        drain_gl_errors(&egui_gl, "init");

        // Keep `zoom_factor` strictly at `1.0` so Retina scaling never double-multiplies.
        let egui_ctx = egui::Context::default();
        egui_ctx.set_zoom_factor(1.0);
        theme::apply_theme(&egui_ctx, theme_mode);

        let garuda_texture = logo.map(|l| {
            egui_ctx.load_texture(
                "garuda-logo",
                l.texture_image,
                egui::TextureOptions::LINEAR,
            )
        });

        // Servo itself starts on the first real page, so the New Tab page stays light.
        let engine = ServoEngine::new();

        let mut tab_manager = TabManager::new();
        let shared_tabs = Rc::new(RefCell::new(HashMap::new()));
        if session.tabs.is_empty() {
            let _ = tab_manager.open_tab(NEWTAB_URL);
        } else {
            for t in &session.tabs {
                let id = tab_manager.open_tab_asleep(&t.url, t.title.clone(), t.scroll_y);
                let mut meta = TabMeta::new(t.url.clone(), false);
                meta.title = t.title.clone();
                shared_tabs.borrow_mut().insert(id, meta);
            }
            let idx = session.active_index.min(tab_manager.len().saturating_sub(1));
            tab_manager.select_index(idx);
        }

        let mut chrome = ChromeState::new(
            String::new(),
            session.pins,
            theme_mode,
            search_engine,
            session.warm_tabs,
            session.sidebar_visible,
        );
        chrome.garuda_texture = garuda_texture;
        chrome.sleep_after_secs = session.sleep_after_secs;
        let initial_ui_scale =
            browser_tabs::session::normalize_ui_scale_percent(session.ui_scale_percent);
        chrome.ui_scale_percent = initial_ui_scale;
        egui_ctx.set_zoom_factor(initial_ui_scale as f32 / 100.0);

        let now = Instant::now();
        let mut state = RunningState {
            live_webviews: HashMap::new(),
            engine,
            painter,
            rendering_context,
            window,
            tab_manager,
            shared_tabs,
            egui_ctx,
            input_bridge: EguiInputBridge::new(),
            chrome,
            session_path,
            start_instant: now,
            cursor_pos_px: None,
            pointer_in_content: false,
            chrome_dragging: false,
            webpage_focused: false,
            next_idle_tick: now + IDLE_TICK_INTERVAL,
            next_active_tick: now + ACTIVE_TICK_INTERVAL,
            active_scroll_until: now,
            active_pump_until: now,
            debug_web: self.launch_options.debug_web,
            session_dirty: false,
            proxy: self.proxy.clone(),
            shared_offscreen: Weak::new(),
            needs_paint: Rc::new(Cell::new(true)),
            next_repaint: None,
            trim_at: None,
            trim_debouncer: memory::TrimDebouncer::default(),
            pending_wheel: None,
            pending_resize: None,
        };

        // Wake ONLY the active tab if it is a real webpage; `rustium://newtab` stays native.
        if let Some(initial_url) = self.launch_options.initial_url.clone() {
            state.navigate_active(&initial_url);
        } else if let Some(active_id) = state.tab_manager.active_tab_id() {
            state.activate_tab_by_id(active_id);
        }
        state.window.set_cursor(CursorIcon::Default);
        self.running = Some(state);
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: BrowserEvent) {
        if let Some(state) = self.running.as_mut() {
            match event {
                BrowserEvent::ServoWake => {
                    state.engine.spin_event_loop();
                    state.sync_chrome_from_active_tab(false);
                }
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        let Some(state) = self.running.as_mut() else {
            return;
        };

        state.engine.spin_event_loop();

        match event {
            WindowEvent::CloseRequested => {
                self.running.take();
                event_loop.exit();
            }
            WindowEvent::RedrawRequested => {
                state.render();
            }
            WindowEvent::Resized(new_size) => {
                if new_size.width > 0 && new_size.height > 0 {
                    state.pending_resize = Some(new_size);
                    state.window.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                state.egui_ctx.set_zoom_factor(state.ui_scale() as f32);
                let size = state.window.inner_size();
                state.handle_resize(size);
            }
            WindowEvent::ModifiersChanged(mods) => {
                state.input_bridge.on_modifiers_changed(mods.state());
            }
            WindowEvent::Occluded(occluded) => {
                state.chrome.window_hidden = occluded;
                if !occluded {
                    state.needs_paint.set(true);
                    state.window.request_redraw();
                }
            }
            WindowEvent::Focused(focused) => {
                state.input_bridge.on_focused(focused);
                if let Some(wv) = state.active_webview() {
                    wv.set_focused(focused && state.webpage_focused);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                state.cursor_pos_px = Some(position);
                let scale = state.window.scale_factor().max(0.5);
                let is_newtab = state.active_tab_is_newtab();
                let vp = state.content_viewport(state.window.inner_size());
                let in_webpage = !is_newtab && vp.contains(position);

                if !in_webpage || state.chrome_dragging {
                    if state.pointer_in_content {
                        state.pointer_in_content = false;
                        if let Some(wv) = state.active_webview() {
                            wv.notify_input_event(InputEvent::MouseLeftViewport(
                                MouseLeftViewportEvent::default(),
                            ));
                        }
                    }
                    state
                        .input_bridge
                        .on_cursor_moved(position, scale * state.ui_scale());
                    state.window.request_redraw();
                } else {
                    if !state.pointer_in_content {
                        state.pointer_in_content = true;
                        state.input_bridge.on_cursor_left();
                    }
                    if let Some(wv) = state.active_webview() {
                        wv.notify_input_event(servo_mouse_move_event(
                            position,
                            vp.x as f64,
                            vp.y_from_top as f64,
                        ));
                    }
                }
            }
            WindowEvent::CursorLeft { .. } => {
                state.cursor_pos_px = None;
                state.input_bridge.on_cursor_left();
                if state.pointer_in_content {
                    state.pointer_in_content = false;
                    if let Some(wv) = state.active_webview() {
                        wv.notify_input_event(InputEvent::MouseLeftViewport(
                            MouseLeftViewportEvent::default(),
                        ));
                    }
                }
                state.window.request_redraw();
            }
            WindowEvent::MouseInput {
                state: btn_state,
                button,
                ..
            } => {
                // Mouse back/forward buttons navigate history anywhere in the window.
                if btn_state == ElementState::Pressed {
                    match button {
                        MouseButton::Back => {
                            let _ = state.engine.go_back();
                            state.window.request_redraw();
                            return;
                        }
                        MouseButton::Forward => {
                            let _ = state.engine.go_forward();
                            state.window.request_redraw();
                            return;
                        }
                        _ => {}
                    }
                }

                let is_newtab = state.active_tab_is_newtab();
                let vp = state.content_viewport(state.window.inner_size());
                let pos = state
                    .cursor_pos_px
                    .unwrap_or(PhysicalPosition::new(0.0, 0.0));
                let in_webpage = !is_newtab && vp.contains(pos);

                if !in_webpage || state.chrome_dragging {
                    state.chrome_dragging = btn_state == ElementState::Pressed;
                    if btn_state == ElementState::Pressed {
                        state.webpage_focused = false;
                        if let Some(wv) = state.active_webview() {
                            wv.set_focused(false);
                        }
                    }
                    state.input_bridge.on_mouse_input(btn_state, button);
                    state.window.request_redraw();
                } else {
                    if btn_state == ElementState::Pressed {
                        state.chrome.clear_text_focus(&state.egui_ctx);
                        state.webpage_focused = true;
                        if let Some(wv) = state.active_webview() {
                            wv.set_focused(true);
                        }
                    }
                    if let Some(wv) = state.active_webview() {
                        wv.notify_input_event(servo_mouse_button_event(
                            btn_state,
                            button,
                            pos,
                            vp.x as f64,
                            vp.y_from_top as f64,
                        ));
                    }
                    state.bump_pump(INTERACTION_PUMP_DURATION);
                    state.engine.spin_event_loop();
                    state.window.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                let is_newtab = state.active_tab_is_newtab();
                let vp = state.content_viewport(state.window.inner_size());
                let pos = state.cursor_pos_px.or_else(|| {
                    if !is_newtab && state.webpage_focused && vp.has_area {
                        Some(PhysicalPosition::new(
                            vp.x as f64 + vp.width as f64 * 0.5,
                            vp.y_from_top as f64 + vp.height as f64 * 0.5,
                        ))
                    } else {
                        None
                    }
                });
                let in_webpage = !is_newtab
                    && pos.map(|p| vp.contains(p)).unwrap_or(false)
                    && !state.chrome_dragging;

                if in_webpage {
                    let target_pos = pos.unwrap_or(PhysicalPosition::new(
                        vp.x as f64 + vp.width as f64 * 0.5,
                        vp.y_from_top as f64 + vp.height as f64 * 0.5,
                    ));
                    if should_forward_wheel_to_servo(delta, phase) {
                        let mods = state.input_bridge.winit_modifiers();
                        state.queue_wheel_event(
                            delta,
                            target_pos,
                            vp.x as f64,
                            vp.y_from_top as f64,
                            mods,
                        );
                    }
                    // Keep Servo spinning and repainting smoothly for coalesced wheel & inertia.
                    state.bump_scroll(SCROLL_PUMP_DURATION);
                    state.window.request_redraw();
                } else {
                    state.input_bridge.on_mouse_wheel(
                        delta,
                        state.window.scale_factor().max(0.5) * state.ui_scale(),
                    );
                    state.window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let mods = state.input_bridge.winit_modifiers();
                let text_focused = state.chrome.any_text_has_focus();
                if event.state == ElementState::Pressed
                    && !event.repeat
                    && state.handle_shortcut(&event.logical_key, mods, text_focused)
                {
                    return;
                }

                let is_newtab = state.active_tab_is_newtab();
                let route_to_egui = is_newtab
                    || state.chrome.any_text_has_focus()
                    || !state.webpage_focused
                    || state.egui_ctx.wants_keyboard_input();

                if route_to_egui {
                    state.input_bridge.on_keyboard_input(&event);
                    state.window.request_redraw();
                } else if let Some(wv) = state.active_webview() {
                    wv.notify_input_event(servo_keyboard_event(&event, mods));
                    state.bump_pump(INTERACTION_PUMP_DURATION);
                    state.engine.spin_event_loop();
                    state.window.request_redraw();
                }
            }
            WindowEvent::Ime(ime) => {
                let is_newtab = state.active_tab_is_newtab();
                let route_to_egui = is_newtab
                    || state.chrome.any_text_has_focus()
                    || !state.webpage_focused
                    || state.egui_ctx.wants_keyboard_input();

                if route_to_egui {
                    state.input_bridge.on_ime(&ime);
                    state.window.request_redraw();
                } else if let Some(wv) = state.active_webview() {
                    if let Ime::Commit(text) = ime {
                        wv.notify_input_event(InputEvent::Ime(ImeEvent::Commit(text)));
                        state.bump_pump(INTERACTION_PUMP_DURATION);
                        state.engine.spin_event_loop();
                        state.window.request_redraw();
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(state) = self.running.as_mut() else {
            return;
        };

        let now = Instant::now();
        let is_newtab = state.active_tab_is_newtab();

        if now >= state.next_idle_tick {
            let before = state.chrome.ram_mb();
            state.chrome.window_hidden = state.window.is_minimized().unwrap_or(false)
                || state.chrome.window_hidden;
            state.chrome.maybe_refresh_ram();
            let slept = state.suspend_idle_tabs();
            let expired = state.chrome.prune_expired_notice();
            if state.session_dirty {
                state.persist_session();
            }
            state.next_idle_tick = now + IDLE_TICK_INTERVAL;
            // Redraw only when something visible changed.
            if slept || expired || state.chrome.ram_mb() != before {
                state.window.request_redraw();
            }
        }
        if state.trim_at.is_some_and(|at| now >= at) {
            state.trim_at = None;
            if state
                .trim_debouncer
                .try_acquire(now, memory::TRIM_DEBOUNCE_INTERVAL)
            {
                memory::reclaim_os_memory();
            }
        }
        if state.next_repaint.is_some_and(|at| now >= at) {
            state.next_repaint = None;
            state.window.request_redraw();
        }

        if now >= state.next_active_tick && state.pending_wheel.is_some() {
            state.flush_pending_wheel();
        }
        // Spin Servo here; repainting is driven by `notify_new_frame_ready`.
        let interval = if state.needs_fast_pump(now) {
            Some(ACTIVE_TICK_INTERVAL)
        } else if !is_newtab {
            Some(LIVE_IDLE_TICK_INTERVAL)
        } else {
            None
        };
        let mut wake_at = state.next_idle_tick;
        if let Some(interval) = interval {
            // Do not let a slow idle deadline delay the start of a fast pump.
            if now >= state.next_active_tick || state.next_active_tick > now + interval {
                state.engine.spin_event_loop();
                state.sync_chrome_from_active_tab(false);
                state.next_active_tick = now + interval;
            }
            wake_at = wake_at.min(state.next_active_tick);
        }
        for deadline in [state.trim_at, state.next_repaint].into_iter().flatten() {
            wake_at = wake_at.min(deadline);
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(wake_at));
    }
}

#[cfg(test)]
mod tests {
    use super::ContentViewport;
    use crate::theme::{ThemeMode, SETTINGS_WIDTH, SIDEBAR_WIDTH, TOP_CHROME_HEIGHT};
    use winit::dpi::{PhysicalPosition, PhysicalSize};

    #[test]
    fn test_content_viewport_unclipped_at_2x() {
        let win = PhysicalSize::new(2560, 1600);
        let scale = 2.0;

        let both_closed = ContentViewport::compute(win, scale, false, false);
        assert_eq!(both_closed.x, 0);
        assert_eq!(both_closed.y_from_top, (TOP_CHROME_HEIGHT * 2.0) as u32);
        assert_eq!(both_closed.width, 2560);
        assert_eq!(both_closed.height, 1600 - (TOP_CHROME_HEIGHT * 2.0) as u32);
        assert!(both_closed.has_area);

        let both_open = ContentViewport::compute(win, scale, true, true);
        let left_px = (SIDEBAR_WIDTH * 2.0) as u32;
        let right_px = (SETTINGS_WIDTH * 2.0) as u32;
        let top_px = (TOP_CHROME_HEIGHT * 2.0) as u32;
        assert_eq!(both_open.x, left_px);
        assert_eq!(both_open.y_from_top, top_px);
        assert_eq!(both_open.width, 2560 - left_px - right_px);
        assert_eq!(both_open.height, 1600 - top_px);

        // Edge points: chrome/sidebar/settings are excluded from webpage wheel hit area.
        assert!(!both_open.contains(PhysicalPosition::new(left_px as f64 - 1.0, 400.0)));
        assert!(!both_open.contains(PhysicalPosition::new(400.0, top_px as f64 - 1.0)));
        assert!(!both_open.contains(PhysicalPosition::new((2560 - right_px) as f64, 400.0)));
        assert!(both_open.contains(PhysicalPosition::new(left_px as f64 + 10.0, top_px as f64 + 10.0)));
    }

    #[test]
    fn test_gl_clear_color_is_opaque() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let clear = mode.palette().clear_color_gl();
            assert_eq!(clear[3], 1.0);
        }
    }
}
