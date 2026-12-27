//! Pure-Rust desktop browser UI for Rustium (Garuda Sweetified theme + live Servo 0.9.0 rendering).

pub mod chrome;
pub mod input_bridge;
pub mod newtab;
pub mod theme;

use std::cell::RefCell;
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use browser_core::BrowserConfig;
use browser_engine::{BrowserEngine, ServoEngine};
use browser_tabs::TabManager;
use chrome::{ChromeAction, ChromeState};
use egui_glow::glow::{self, HasContext as _};
use input_bridge::{
    normalize_navigation_target, servo_cursor_to_winit, servo_keyboard_event,
    servo_mouse_button_event, servo_mouse_move_event, servo_wheel_event, EguiInputBridge,
};
use newtab::NEWTAB_URL;
use servo::{
    Cursor as ServoCursor, EventLoopWaker, ImeEvent, InputEvent, LoadStatus,
    MouseLeftViewportEvent, OffscreenRenderingContext, RenderingContext, WebView, WebViewBuilder,
    WebViewDelegate, WindowRenderingContext,
};
use theme::{SETTINGS_WIDTH, SIDEBAR_WIDTH, TOP_CHROME_HEIGHT};
use url::Url;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key as WinitKey, ModifiersState};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{CursorIcon, Window};

const STARTUP_URL: &str = NEWTAB_URL;
const SERVO_INIT_HOME_URL: &str = "https://example.com";
const RAM_TICK_INTERVAL: Duration = Duration::from_secs(2);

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

/// Physical-pixel bounds of the Servo WebView region inside the main window.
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
}

impl WebViewDelegate for TabWebViewDelegate {
    fn notify_new_frame_ready(&self, _webview: WebView) {
        self.window.request_redraw();
    }

    fn notify_url_changed(&self, _webview: WebView, url: Url) {
        if let Some(meta) = self.shared.borrow_mut().get_mut(&self.tab_id) {
            meta.url = url.to_string();
            meta.url_dirty = true;
        }
        self.window.request_redraw();
    }

    fn notify_page_title_changed(&self, _webview: WebView, title: Option<String>) {
        if let Some(meta) = self.shared.borrow_mut().get_mut(&self.tab_id) {
            meta.title = title;
        }
        self.window.request_redraw();
    }

    fn notify_load_status_changed(&self, _webview: WebView, status: LoadStatus) {
        let is_loading = matches!(status, LoadStatus::Started | LoadStatus::HeadParsed);
        if let Some(meta) = self.shared.borrow_mut().get_mut(&self.tab_id) {
            meta.is_loading = is_loading;
        }
        eprintln!("Rustium tab {} load status: {status:?}", self.tab_id);
        self.window.request_redraw();
    }

    fn notify_crashed(&self, _webview: WebView, reason: String, _backtrace: Option<String>) {
        if let Some(meta) = self.shared.borrow_mut().get_mut(&self.tab_id) {
            meta.is_loading = false;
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
}

struct RunningState {
    // Field declaration order ensures safe teardown:
    // WebViews -> ServoEngine -> egui_glow::Painter -> GL contexts -> Window.
    tab_webviews: HashMap<u64, WebView>,
    engine: ServoEngine,
    painter: egui_glow::Painter,
    offscreen_context: Rc<OffscreenRenderingContext>,
    rendering_context: Rc<WindowRenderingContext>,
    window: Rc<Window>,

    tab_manager: TabManager,
    shared_tabs: Rc<RefCell<HashMap<u64, TabMeta>>>,
    egui_ctx: egui::Context,
    input_bridge: EguiInputBridge,
    chrome: ChromeState,
    cursor_pos_px: Option<PhysicalPosition<f64>>,
    pointer_in_content: bool,
    chrome_dragging: bool,
    webpage_focused: bool,
    next_ram_tick: Instant,
}

impl Drop for RunningState {
    fn drop(&mut self) {
        let _ = self.rendering_context.make_current();
        self.tab_webviews.clear();
        self.engine.clear_active_webview();
        self.painter.destroy();
    }
}

impl RunningState {
    fn content_viewport(&self, win_size: PhysicalSize<u32>) -> ContentViewport {
        ContentViewport::compute(
            win_size,
            self.window.scale_factor(),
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

    fn active_webview(&self) -> Option<WebView> {
        let id = self.tab_manager.active_tab_id()?;
        self.tab_webviews.get(&id).cloned()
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
        self.offscreen_context.resize(safe_vp_size);
        if let Some(wv) = self.active_webview() {
            wv.set_hidpi_scale_factor(euclid::Scale::new(self.window.scale_factor() as f32));
            wv.resize(safe_vp_size);
        }
        drain_gl_errors(self.painter.gl(), "sync-viewport");
        drop(_gl_guard);
        self.rendering_context.prepare_for_rendering();
        self.engine.spin_event_loop();
    }

    fn ensure_webview_for_tab(&mut self, tab_id: u64, url: &Url) -> Option<WebView> {
        if let Some(wv) = self.tab_webviews.get(&tab_id).cloned() {
            return Some(wv);
        }
        let servo = self.engine.servo()?;
        let vp = self.content_viewport(self.window.inner_size());
        let safe_size = vp.physical_size();
        self.offscreen_context.resize(safe_size);

        let delegate = Rc::new(TabWebViewDelegate {
            tab_id,
            window: self.window.clone(),
            shared: self.shared_tabs.clone(),
        });
        let wv = WebViewBuilder::new(servo, self.offscreen_context.clone())
            .url(url.clone())
            .hidpi_scale_factor(euclid::Scale::new(self.window.scale_factor() as f32))
            .delegate(delegate)
            .build();
        wv.resize(safe_size);
        wv.show();
        self.tab_webviews.insert(tab_id, wv.clone());
        self.engine.set_active_webview(wv.clone());
        self.engine.spin_event_loop();
        Some(wv)
    }

    fn open_new_tab(&mut self, raw_url: &str) {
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
            self.webpage_focused = false;
            self.chrome.address_text.clear();
            self.chrome.newtab_search_text.clear();
            self.chrome.is_loading = false;
            self.chrome.can_go_back = false;
            self.chrome.can_go_forward = false;
        } else {
            self.ensure_webview_for_tab(tab_id, &url);
            self.chrome.address_text = url_str;
            self.chrome.is_loading = true;
            self.chrome.can_go_back = false;
            self.chrome.can_go_forward = false;
            self.webpage_focused = true;
        }
        self.window.request_redraw();
    }

    fn select_tab(&mut self, tab_id: u64) {
        if self.tab_manager.active_tab_id() == Some(tab_id) {
            return;
        }
        if let Some(prev_wv) = self.active_webview() {
            prev_wv.hide();
        }
        if !self.tab_manager.select_tab(tab_id) {
            return;
        }
        if let Some(next_wv) = self.tab_webviews.get(&tab_id).cloned() {
            next_wv.show();
            let vp = self.content_viewport(self.window.inner_size());
            next_wv.resize(vp.physical_size());
            next_wv.set_hidpi_scale_factor(euclid::Scale::new(self.window.scale_factor() as f32));
            self.engine.set_active_webview(next_wv);
            self.webpage_focused = true;
        } else {
            self.engine.clear_active_webview();
            self.webpage_focused = false;
        }
        self.sync_chrome_from_active_tab(true);
        self.engine.spin_event_loop();
        self.window.request_redraw();
    }

    fn close_tab(&mut self, tab_id: u64) {
        let was_active = self.tab_manager.active_tab_id() == Some(tab_id);
        if was_active {
            self.engine.clear_active_webview();
        }
        self.tab_webviews.remove(&tab_id);
        self.shared_tabs.borrow_mut().remove(&tab_id);
        let _ = self.tab_manager.close_tab(tab_id);

        if self.tab_manager.is_empty() {
            self.open_new_tab(NEWTAB_URL);
            return;
        }

        if was_active {
            if let Some(new_id) = self.tab_manager.active_tab_id() {
                if let Some(wv) = self.tab_webviews.get(&new_id).cloned() {
                    wv.show();
                    let vp = self.content_viewport(self.window.inner_size());
                    wv.resize(vp.physical_size());
                    self.engine.set_active_webview(wv);
                    self.webpage_focused = true;
                } else {
                    self.engine.clear_active_webview();
                    self.webpage_focused = false;
                }
                self.sync_chrome_from_active_tab(true);
            }
        }
        self.engine.spin_event_loop();
        self.window.request_redraw();
    }

    fn close_active_tab(&mut self) {
        if let Some(id) = self.tab_manager.active_tab_id() {
            self.close_tab(id);
        }
    }

    fn navigate_active(&mut self, raw: &str) {
        let url = normalize_navigation_target(raw, self.chrome.search_engine);
        let url_str = url.to_string();

        let Some(active_id) = self.tab_manager.active_tab_id() else {
            self.open_new_tab(&url_str);
            return;
        };

        if url_str == NEWTAB_URL {
            if let Some(wv) = self.tab_webviews.get(&active_id) {
                wv.hide();
            }
            self.engine.clear_active_webview();
            self.tab_manager.update_tab_url(active_id, url_str.clone());
            self.tab_manager.update_tab_title(active_id, Some("New Tab".to_string()));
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
            self.window.request_redraw();
            return;
        }

        let already_had_wv = self.tab_webviews.contains_key(&active_id);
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

        eprintln!("Rustium navigating to: {url_str}");
        if already_had_wv {
            if let Some(wv) = self.tab_webviews.get(&active_id).cloned() {
                wv.show();
                wv.set_focused(true);
                self.engine.set_active_webview(wv);
            }
            if let Err(e) = self.engine.navigate(&url) {
                eprintln!("Navigation error for {url_str}: {e}");
                self.chrome.is_loading = false;
            }
        } else {
            self.ensure_webview_for_tab(active_id, &url);
            if let Some(wv) = self.tab_webviews.get(&active_id) {
                wv.set_focused(true);
            }
        }
        self.window.request_redraw();
    }

    fn sync_chrome_from_active_tab(&mut self, force_url: bool) {
        let mut tab_updates = Vec::new();
        {
            let shared = self.shared_tabs.borrow();
            for (&id, meta) in shared.iter() {
                tab_updates.push((id, meta.url.clone(), meta.title.clone()));
            }
        }
        for (id, url, title) in tab_updates {
            self.tab_manager.update_tab_url(id, url);
            self.tab_manager.update_tab_title(id, title);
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
                ChromeAction::NewTab => self.open_new_tab(NEWTAB_URL),
                ChromeAction::SelectTab(id) => self.select_tab(id),
                ChromeAction::CloseTab(id) => self.close_tab(id),
                ChromeAction::ToggleSidebar => {
                    self.chrome.sidebar_visible = !self.chrome.sidebar_visible;
                    viewport_changed = true;
                }
                ChromeAction::ToggleSettings => {
                    self.chrome.settings_open = !self.chrome.settings_open;
                    viewport_changed = true;
                }
                ChromeAction::ToggleTheme => {
                    self.chrome.theme_mode = self.chrome.theme_mode.toggle();
                    theme::apply_theme(&self.egui_ctx, self.chrome.theme_mode);
                    self.window.request_redraw();
                }
                ChromeAction::SetTheme(mode) => {
                    self.chrome.theme_mode = mode;
                    theme::apply_theme(&self.egui_ctx, mode);
                    self.window.request_redraw();
                }
                ChromeAction::SetSearchEngine(engine) => {
                    self.chrome.search_engine = engine;
                    self.window.request_redraw();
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
        self.offscreen_context.resize(safe_vp_size);
        if let Some(wv) = self.active_webview() {
            wv.set_hidpi_scale_factor(euclid::Scale::new(self.window.scale_factor() as f32));
            wv.resize(safe_vp_size);
        }
        drain_gl_errors(self.painter.gl(), "resize");
        drop(_gl_guard);
        self.rendering_context.prepare_for_rendering();
        self.engine.spin_event_loop();
        self.window.request_redraw();
    }

    fn render(&mut self) {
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
        let mut painted_webview = false;
        if !is_newtab && vp.has_area {
            if let Some(wv) = self.active_webview() {
                wv.paint();
                painted_webview = true;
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
        //    in OpenGL bottom-left coordinates (flush right of sidebar, below top chrome, left of settings).
        if painted_webview {
            if let Some(blit) = self.offscreen_context.render_to_parent_callback() {
                let target_rect = euclid::default::Rect::new(
                    euclid::default::Point2D::new(vp.x as i32, 0),
                    euclid::default::Size2D::new(vp.width as i32, vp.height as i32),
                );
                let glow_ctx = self.rendering_context.glow_gl_api();
                blit(&glow_ctx, target_rect);
            }
        }

        // 4. Run egui with strict single-scale contract (`zoom_factor = 1.0`, `native_pixels_per_point = scale_factor`).
        let raw_input =
            self.input_bridge
                .take_raw_input(win_size.width, win_size.height, scale_factor);
        let tab_manager = &self.tab_manager;
        let chrome = &mut self.chrome;
        let mut actions = Vec::new();
        let full_output = self.egui_ctx.run(raw_input, |ctx| {
            actions = chrome::draw_ui(ctx, tab_manager, chrome, is_newtab, scale_factor as f32);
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

        let wants_repaint = full_output
            .viewport_output
            .values()
            .any(|v| v.repaint_delay.is_zero());
        if wants_repaint || (self.chrome.is_loading && !is_newtab) {
            self.window.request_redraw();
        }

        if !actions.is_empty() {
            self.handle_chrome_actions(actions);
        }
    }

    fn shortcut_pressed(&self, modifiers: ModifiersState) -> bool {
        if modifiers.alt_key() {
            return false;
        }
        if cfg!(target_os = "macos") {
            modifiers.super_key()
        } else {
            modifiers.control_key()
        }
    }

    fn handle_shortcut(&mut self, logical_key: &WinitKey) -> bool {
        let WinitKey::Character(s) = logical_key else {
            return false;
        };
        match s.to_ascii_lowercase().as_str() {
            "l" => {
                self.webpage_focused = false;
                if let Some(wv) = self.active_webview() {
                    wv.set_focused(false);
                }
                self.chrome.focus_address_bar();
                self.window.request_redraw();
                true
            }
            "t" => {
                self.open_new_tab(NEWTAB_URL);
                true
            }
            "w" => {
                self.close_active_tab();
                true
            }
            "r" => {
                if !self.active_tab_is_newtab() {
                    let _ = self.engine.reload();
                }
                self.window.request_redraw();
                true
            }
            _ => false,
        }
    }
}

/// Top-level `winit` application handler for Rustium.
pub struct BrowserApp {
    proxy: EventLoopProxy<BrowserEvent>,
    running: Option<RunningState>,
}

impl BrowserApp {
    pub fn new(proxy: EventLoopProxy<BrowserEvent>) -> Self {
        Self {
            proxy,
            running: None,
        }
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

        let mut attrs = Window::default_attributes()
            .with_title("Rustium")
            .with_inner_size(LogicalSize::new(win_logical_w, win_logical_h))
            .with_min_inner_size(LogicalSize::new(640.0, 420.0))
            .with_window_icon(window_icon);
        if let Some(pos) = win_pos {
            attrs = attrs.with_position(pos);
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

        let initial_vp =
            ContentViewport::compute(win_size, window.scale_factor(), true, false);
        let offscreen_context =
            Rc::new(rendering_context.offscreen_context(initial_vp.physical_size()));

        let egui_gl = {
            let (device, gl_ctx) = rendering_context.surfman_details();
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

        // Keep `zoom_factor` strictly at `1.0`! Never call `set_pixels_per_point` before the
        // first frame, otherwise egui 0.28 computes `zoom = scale / 1.0` and double-multiplies
        // `pixels_per_point = scale * scale` (4.0 on Retina 2.0!).
        let egui_ctx = egui::Context::default();
        egui_ctx.set_zoom_factor(1.0);
        theme::apply_theme(&egui_ctx, theme::ThemeMode::Dark);

        let garuda_texture = logo.map(|l| {
            egui_ctx.load_texture(
                "garuda-logo",
                l.texture_image,
                egui::TextureOptions::LINEAR,
            )
        });

        let mut engine = ServoEngine::new();
        let config = BrowserConfig {
            home_url: SERVO_INIT_HOME_URL.to_string(),
            user_agent: String::new(),
            hardware_acceleration: true,
        };
        let waker = ServoWaker {
            proxy: self.proxy.clone(),
        };
        if let Err(e) = engine.init_with_waker(&config, Box::new(waker)) {
            eprintln!("Failed to initialize ServoEngine: {e}");
            event_loop.exit();
            return;
        }
        engine.set_rendering_context(offscreen_context.clone());

        let mut chrome = ChromeState::new(String::new());
        chrome.garuda_texture = garuda_texture;

        let mut state = RunningState {
            tab_webviews: HashMap::new(),
            engine,
            painter,
            offscreen_context,
            rendering_context,
            window,
            tab_manager: TabManager::new(),
            shared_tabs: Rc::new(RefCell::new(HashMap::new())),
            egui_ctx,
            input_bridge: EguiInputBridge::new(),
            chrome,
            cursor_pos_px: None,
            pointer_in_content: false,
            chrome_dragging: false,
            webpage_focused: false,
            next_ram_tick: Instant::now() + RAM_TICK_INTERVAL,
        };

        // Start instantaneously on the native Garuda New Tab Page (0ms, zero extra RAM).
        state.open_new_tab(STARTUP_URL);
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
                state.handle_resize(new_size);
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                // Keep `zoom_factor` strictly 1.0 so `pixels_per_point == native_pixels_per_point`.
                state.egui_ctx.set_zoom_factor(1.0);
                let size = state.window.inner_size();
                state.handle_resize(size);
            }
            WindowEvent::ModifiersChanged(mods) => {
                state.input_bridge.on_modifiers_changed(mods.state());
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
                    state.input_bridge.on_cursor_moved(position, scale);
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
                    state.window.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let is_newtab = state.active_tab_is_newtab();
                let vp = state.content_viewport(state.window.inner_size());
                let pos = state
                    .cursor_pos_px
                    .unwrap_or(PhysicalPosition::new(0.0, 0.0));
                if !is_newtab && vp.contains(pos) {
                    if let Some(wv) = state.active_webview() {
                        let mods = state.input_bridge.winit_modifiers();
                        wv.notify_input_event(servo_wheel_event(
                            delta,
                            pos,
                            vp.x as f64,
                            vp.y_from_top as f64,
                            mods,
                        ));
                    }
                } else {
                    state
                        .input_bridge
                        .on_mouse_wheel(delta, state.window.scale_factor().max(0.5));
                    state.window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let mods = state.input_bridge.winit_modifiers();
                if event.state == ElementState::Pressed
                    && !event.repeat
                    && state.shortcut_pressed(mods)
                    && state.handle_shortcut(&event.logical_key)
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
        if now >= state.next_ram_tick {
            state.chrome.maybe_refresh_ram();
            state.next_ram_tick = now + RAM_TICK_INTERVAL;
            state.window.request_redraw();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(state.next_ram_tick));
    }
}
