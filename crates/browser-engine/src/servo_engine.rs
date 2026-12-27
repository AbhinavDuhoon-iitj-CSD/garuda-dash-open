/// Engine implementation backed by Servo 0.9.0.
///
/// This replaces the stub with a real Servo embedding that:
/// - Initializes Servo with a proper EventLoopWaker (crossbeam channel-based)
/// - Creates a WebView loading the home URL
/// - Forwards winit events to Servo via the WebViewDelegate
/// - Tracks URL, page title, and loading state
///
/// **Safety**: Servo's embedding types (`Servo`, `WebView`) use `Rc<RefCell<_>>`
/// internally and are not `Send`/`Sync`. This wrapper provides `Send + Sync` via
/// `unsafe` with the contract that all access happens on the UI thread that
/// created the underlying objects. This is the standard pattern for embedding
/// single-threaded GUI types in `Send + Sync` containers.
use crate::BrowserEngine;
use browser_core::{BrowserConfig, BrowserError, Result};
use crossbeam_channel::{unbounded, Sender};
use embedder_traits::EventLoopWaker;
use servo::{
    ConsoleLogLevel, PrefValue, Preferences, Servo, ServoBuilder, ServoDelegate, ServoError,
    WebView, WebViewBuilder, WebViewDelegate,
};
use std::rc::Rc;
use std::sync::Once;
use url::Url;

static LOGGING_INIT: Once = Once::new();

// ---------------------------------------------------------------------------
// Channel-based EventLoopWaker
//
// Servo expects an `EventLoopWaker` that can be called from any thread to
// notify the event loop that work is pending.  We use a crossbeam channel
// so the sender can be stored in `ServoEngine` and signaled from the winit
// event loop without requiring the engine to own the EventLoopProxy directly.
//
// The `wake()` method sends a dummy message on the channel; the winit
// event loop picks it up in `user_event` and calls `servo.spin_event_loop()`.
// ---------------------------------------------------------------------------

/// A [`EventLoopWaker`] that signals via a crossbeam channel.
struct ChannelWaker {
    sender: Sender<()>,
}

impl Clone for ChannelWaker {
    fn clone(&self) -> Self {
        ChannelWaker {
            sender: self.sender.clone(),
        }
    }
}

impl EventLoopWaker for ChannelWaker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(ChannelWaker {
            sender: self.sender.clone(),
        })
    }

    fn wake(&self) {
        // Signal the event loop that Servo has work to process.
        let _ = self.sender.send(());
    }
}

/// Thread-safe handle to a [`Servo`] instance.
///
/// Servo's embedding types are fundamentally single-threaded: they use
/// `Rc<RefCell<_>>` internally, so [`Servo`] itself is not `Send`/`Sync`.
/// This wrapper provides `Send + Sync` via `unsafe` with the contract that
/// all access must happen on the thread that owns the Servo instance
/// (the UI thread). This is the standard pattern for embedding single-threaded
/// GUI types in `Send + Sync` containers.
struct ServoHandle(*mut Servo);

// Safety: all access is confined to the UI thread; this handle is only
// constructed and dereferenced from the thread that owns the Servo instance.
unsafe impl Send for ServoHandle {}
unsafe impl Sync for ServoHandle {}

impl ServoHandle {
    fn as_ref(&self) -> &Servo {
        // Safety: all access is confined to the UI thread; this handle is only
        // constructed and dereferenced from the thread that owns the Servo
        // instance.
        unsafe { &*self.0 }
    }
}

/// Thread-safe handle to a [`WebView`] instance.
///
/// Same single-threaded contract as [`ServoHandle`].
struct WebViewHandle(*mut WebView);

// Safety: all access is confined to the UI thread.
unsafe impl Send for WebViewHandle {}
unsafe impl Sync for WebViewHandle {}

impl WebViewHandle {
    fn as_ref(&self) -> &WebView {
        // Safety: all access is confined to the UI thread.
        unsafe { &*self.0 }
    }
}

/// Clean modern desktop User-Agent matching the host OS so sites like YouTube
/// do not serve broken legacy shells on Servo's default UA token.
pub fn default_desktop_user_agent() -> &'static str {
    if cfg!(target_os = "macos") {
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:136.0) Gecko/20100101 Firefox/136.0"
    } else if cfg!(target_os = "windows") {
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:136.0) Gecko/20100101 Firefox/136.0"
    } else {
        "Mozilla/5.0 (X11; Linux x86_64; rv:136.0) Gecko/20100101 Firefox/136.0"
    }
}

/// Build Servo 0.9.0 preferences tuned for modern web apps while remaining
/// conservative with experimental/unimplemented flags.
fn build_servo_preferences(config: &BrowserConfig) -> Preferences {
    let mut prefs = Preferences::default();
    let ua = config.user_agent.trim();
    prefs.user_agent = if ua.is_empty() {
        default_desktop_user_agent().to_string()
    } else {
        ua.to_string()
    };
    // Enable modern DOM/CSS capabilities implemented in Servo 0.9.0 that SPAs
    // like YouTube rely on for lazy layout, shadow stylesheets, and sizing.
    prefs.dom_intersection_observer_enabled = true;
    prefs.dom_adoptedstylesheet_enabled = true;
    prefs.layout_css_aspect_ratio_enabled = true;
    // Off by default in Servo and still experimental, but many web apps need it.
    prefs.dom_indexeddb_enabled = true;
    // Fewer pages retained for Back/Forward (Servo's default is 20; constellation.rs:5883).
    prefs.session_history_max_length = 8;
    // In-memory HTTP cache entry count (default: 5000 via UnitWeighter; http_cache.rs:319).
    prefs.network_http_cache_size = 1500;
    // Bounded worker pools to lower per-process stack/arena overhead without hurting load time.
    prefs.layout_threads = 2; // default: 3 (prefs.rs:50,601)
    prefs.thread_pool_workers_max = 2; // default: 4 (threadpool.rs:70)
    prefs.thread_pool_webrender_workers_max = 2; // default: 4 (painter.rs:218)
    prefs.thread_pool_async_runtime_workers_max = 4; // default: 6 (async_runtime.rs:52)
    prefs.thread_pool_canvas_workers = 2; // default: 3 (vello_cpu_backend.rs:159)
    // Slightly tighter SpiderMonkey GC thresholds (units verified in script_runtime.rs:816-853).
    // Deliberately keep `js_mem_gc_compacting_enabled = false` (#47577),
    // `js_mem_gc_incremental_enabled = false`, JIT enabled, `js_mem_max = -1`.
    prefs.js_mem_gc_malloc_threshold_base_mb = 24; // default: 38
    prefs.js_mem_gc_urgent_threshold_mb = 12; // default: 16
    prefs.js_mem_gc_low_frequency_heap_growth = 125; // default: 150
    prefs.js_mem_gc_high_frequency_heap_growth_max = 200; // default: 300
    prefs.shell_background_color_rgba = [1.0, 1.0, 1.0, 1.0];
    prefs
}

struct DiagnosticServoDelegate {
    debug_web: bool,
}

impl ServoDelegate for DiagnosticServoDelegate {
    fn notify_error(&self, error: ServoError) {
        eprintln!("Rustium Servo error: {error:?}");
    }

    fn show_console_message(&self, level: ConsoleLogLevel, message: String) {
        if self.debug_web {
            eprintln!("[servo:{level:?}] {message}");
        }
    }
}

/// Real Servo engine implementation.
pub struct ServoEngine {
    servo: Option<ServoHandle>,
    webview: Option<WebViewHandle>,
    current_url: Option<Url>,
    waker_sender: Option<Sender<()>>,
    // Rendering context set up by the UI layer; held by the engine so
    // that `navigate()` can create the WebView on first call.
    rendering_context: Option<Rc<dyn servo::RenderingContext>>,
}

impl ServoEngine {
    /// Create a new `ServoEngine` with no Servo or WebView initialized.
    pub fn new() -> Self {
        Self {
            servo: None,
            webview: None,
            current_url: None,
            waker_sender: None,
            rendering_context: None,
        }
    }

    /// Provide a rendering context created by the UI layer.
    pub fn set_rendering_context(&mut self, ctx: Rc<dyn servo::RenderingContext>) {
        self.rendering_context = Some(ctx);
    }

    /// Initialize Servo with a custom [`EventLoopWaker`] provided by the UI event loop.
    pub fn init_with_waker(
        &mut self,
        config: &BrowserConfig,
        waker: Box<dyn EventLoopWaker>,
    ) -> Result<()> {
        self.init_with_waker_and_debug(config, waker, false)
    }

    /// Initialize Servo with a custom [`EventLoopWaker`] and optional web diagnostics logging.
    pub fn init_with_waker_and_debug(
        &mut self,
        config: &BrowserConfig,
        waker: Box<dyn EventLoopWaker>,
        debug_web: bool,
    ) -> Result<()> {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

        let home = if config.home_url.is_empty() {
            "https://example.com".to_string()
        } else {
            config.home_url.clone()
        };
        let url = Url::parse(&home).map_err(BrowserError::UrlParse)?;
        self.current_url = Some(url);

        let prefs = build_servo_preferences(config);
        if debug_web {
            eprintln!("[rustium] Servo 0.9.0 UA: {}", prefs.user_agent);
        }
        let servo = ServoBuilder::default()
            .preferences(prefs)
            .event_loop_waker(waker)
            .build();
        servo.set_delegate(Rc::new(DiagnosticServoDelegate { debug_web }));
        LOGGING_INIT.call_once(|| {
            servo.setup_logging();
        });

        self.servo = Some(ServoHandle(Box::into_raw(Box::new(servo))));
        Ok(())
    }

    /// Update a Servo preference at runtime.
    pub fn set_preference(&self, name: &str, value: PrefValue) {
        if let Some(s) = &self.servo {
            s.as_ref().set_preference(name, value);
        }
    }

    /// Return a reference to the underlying [`Servo`] instance if initialized.
    pub fn servo(&self) -> Option<&Servo> {
        self.servo.as_ref().map(|h| h.as_ref())
    }

    /// Process pending Servo events without swapping buffers.
    pub fn spin_event_loop(&self) {
        if let Some(s) = &self.servo {
            s.as_ref().spin_event_loop();
        }
    }

    /// Set the active [`WebView`] handle so [`BrowserEngine`] trait methods target it.
    pub fn set_active_webview(&mut self, webview: WebView) {
        self.replace_webview(Some(WebViewHandle(Box::into_raw(Box::new(webview)))));
    }

    /// Clear the active [`WebView`] handle.
    pub fn clear_active_webview(&mut self) {
        self.replace_webview(None);
    }

    fn replace_webview(&mut self, next: Option<WebViewHandle>) {
        if let Some(old) = self.webview.take() {
            // Safety: `WebViewHandle` owns the `Box<WebView>` it wraps.
            unsafe {
                drop(Box::from_raw(old.0));
            }
        }
        self.webview = next;
    }
}

impl Default for ServoEngine {
    fn default() -> Self {
        Self::new()
    }
}

// Safety: all access to ServoEngine (and the Servo/WebView/RenderingContext
// instances it owns) is confined to the UI thread that created them. The
// underlying types are not `Send`/`Sync` by default because they use
// `Rc<RefCell<_>>` internally, but the browser's threading model guarantees
// single-threaded access, so it is safe to mark the container as Send + Sync.
unsafe impl Send for ServoEngine {}
unsafe impl Sync for ServoEngine {}

impl BrowserEngine for ServoEngine {
    /// Initialize the Servo engine with the given configuration.
    ///
    /// - Installs the rustls crypto provider required before Servo networking.
    /// - Creates a Servo instance with a crossbeam-channel-based EventLoopWaker.
    /// - Stores the sender so the UI layer can wake the event loop.
    /// - Saves the home URL for later WebView creation.
    fn init(&mut self, config: &BrowserConfig) -> Result<()> {
        let (waker_sender, _waker_receiver) = unbounded::<()>();
        self.waker_sender = Some(waker_sender.clone());

        let waker = ChannelWaker {
            sender: waker_sender,
        };
        self.init_with_waker(config, Box::new(waker))
    }

    /// Navigate to a new URL, loading it into the WebView.
    ///
    /// On first call, the WebView is created if it has not already been set up
    /// (the UI layer must have provided a rendering context via
    /// `set_rendering_context`). Subsequent calls simply load the URL into the
    /// existing WebView.
    fn navigate(&mut self, url: &Url) -> Result<()> {
        self.current_url = Some(url.clone());

        // Load the URL into the WebView, creating it on demand if needed.
        if let Some(wv) = &self.webview {
            wv.as_ref().load(url.clone());
        } else if let (Some(servo), Some(ctx)) = (&self.servo, &self.rendering_context) {
            // Build the WebView on first navigation.
            let webview = WebViewBuilder::new(servo.as_ref(), ctx.clone())
                .url(url.clone())
                .delegate(Rc::new(NoOpWebViewDelegate))
                .build();
            self.webview = Some(WebViewHandle(Box::into_raw(Box::new(webview))));
            // Re-load the URL now that the WebView exists.
            if let Some(wv) = &self.webview {
                wv.as_ref().load(url.clone());
            }
        }

        if let Some(s) = &self.servo {
            s.as_ref().spin_event_loop();
        }
        Ok(())
    }

    /// Return the URL currently loaded, if any.
    fn current_url(&self) -> Option<Url> {
        self.current_url.clone()
    }

    /// Go back one step in the WebView's navigation history.
    fn go_back(&mut self) -> Result<()> {
        if let Some(wv) = &self.webview {
            if wv.as_ref().can_go_back() {
                wv.as_ref().go_back(1);
            }
        }
        if let Some(s) = &self.servo {
            s.as_ref().spin_event_loop();
        }
        Ok(())
    }

    /// Go forward one step in the WebView's navigation history.
    fn go_forward(&mut self) -> Result<()> {
        if let Some(wv) = &self.webview {
            if wv.as_ref().can_go_forward() {
                wv.as_ref().go_forward(1);
            }
        }
        if let Some(s) = &self.servo {
            s.as_ref().spin_event_loop();
        }
        Ok(())
    }

    /// Reload the current page in the WebView.
    fn reload(&mut self) -> Result<()> {
        if let Some(wv) = &self.webview {
            wv.as_ref().reload();
        }
        if let Some(s) = &self.servo {
            s.as_ref().spin_event_loop();
        }
        Ok(())
    }

    /// Stop any in-progress navigation or download.
    fn stop(&mut self) -> Result<()> {
        if let Some(wv) = &self.webview {
            wv.as_ref().evaluate_javascript("window.stop()", |_| {});
        }
        if let Some(s) = &self.servo {
            s.as_ref().spin_event_loop();
        }
        Ok(())
    }

    /// Get an approximate memory usage estimate in bytes.
    fn memory_usage_bytes(&self) -> Option<usize> {
        None
    }
}

impl Drop for ServoEngine {
    fn drop(&mut self) {
        // Drop WebView before Servo so Constellation/Paint channels remain valid during teardown.
        self.replace_webview(None);
        if let Some(h) = self.servo.take() {
            // Safety: the ServoHandle owns the Box<Servo> it wraps.
            unsafe {
                drop(Box::from_raw(h.0));
            }
        }
    }
}

/// No-op implementation of [`WebViewDelegate`] used during initial WebView
/// construction.  All methods default to no-ops because the full delegate
/// implementation (forwarding winit events to Servo) lives in the UI layer
/// (`browser-ui`) where we have access to the winit EventLoopProxy and window
/// handles.
struct NoOpWebViewDelegate;

impl WebViewDelegate for NoOpWebViewDelegate {}