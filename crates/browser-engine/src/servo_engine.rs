use crate::BrowserEngine;
use browser_core::{BrowserConfig, BrowserError, Result};
use servo::{Servo, ServoBuilder, WebView};
use url::Url;

/// A thread-safe handle to a Servo [`Servo`] instance.
///
/// Servo's embedding types are fundamentally single-threaded: they use `Rc<RefCell<_>>`
/// internally, so [`Servo`] itself is not `Send`/`Sync`. This wrapper provides `Send + Sync`
/// via `unsafe` with the contract that all access must happen on the thread that created the
/// underlying objects (the UI thread). This is the standard pattern for embedding single-threaded
/// GUI types in `Send + Sync` containers.
struct ServoHandle(*mut Servo);

unsafe impl Send for ServoHandle {}
unsafe impl Sync for ServoHandle {}

impl ServoHandle {
    fn as_ref(&self) -> &Servo {
        // Safety: all access is confined to the UI thread; this handle is only constructed
        // and dereferenced from the thread that owns the Servo instance.
        unsafe { &*self.0 }
    }
}

/// A thread-safe handle to a Servo [`WebView`] instance.
///
/// Same single-threaded contract as [`ServoHandle`].
struct WebViewHandle(*mut WebView);

unsafe impl Send for WebViewHandle {}
unsafe impl Sync for WebViewHandle {}

impl WebViewHandle {
    fn as_ref(&self) -> &WebView {
        // Safety: all access is confined to the UI thread.
        unsafe { &*self.0 }
    }
}

pub struct ServoEngine {
    servo: Option<ServoHandle>,
    webview: Option<WebViewHandle>,
    current_url: Option<Url>,
}

impl ServoEngine {
    pub fn new() -> Self {
        Self {
            servo: None,
            webview: None,
            current_url: None,
        }
    }
}

impl Default for ServoEngine {
    fn default() -> Self {
        Self::new()
    }
}

struct NoOpWaker;
impl embedder_traits::EventLoopWaker for NoOpWaker {
    fn clone_box(&self) -> Box<dyn embedder_traits::EventLoopWaker> {
        Box::new(NoOpWaker)
    }
    fn wake(&self) {}
}

impl BrowserEngine for ServoEngine {
    fn init(&mut self, config: &BrowserConfig) -> Result<()> {
        let servo = ServoBuilder::default()
            .event_loop_waker(Box::new(NoOpWaker))
            .build();
        servo.setup_logging();
        self.servo = Some(ServoHandle(Box::into_raw(Box::new(servo))));
        let home = if config.home_url.is_empty() {
            "https://example.com".to_string()
        } else {
            config.home_url.clone()
        };
        let url = Url::parse(&home).map_err(BrowserError::UrlParse)?;
        self.current_url = Some(url);
        Ok(())
    }

    fn navigate(&mut self, url: &Url) -> Result<()> {
        self.current_url = Some(url.clone());
        if let Some(wv) = &self.webview {
            wv.as_ref().load(url.clone());
        }
        if let Some(s) = &self.servo {
            s.as_ref().spin_event_loop();
        }
        Ok(())
    }

    fn current_url(&self) -> Option<Url> {
        self.current_url.clone()
    }

    fn go_back(&mut self) -> Result<()> {
        if let Some(wv) = &self.webview {
            wv.as_ref().go_back(1);
        }
        if let Some(s) = &self.servo {
            s.as_ref().spin_event_loop();
        }
        Ok(())
    }

    fn go_forward(&mut self) -> Result<()> {
        if let Some(wv) = &self.webview {
            wv.as_ref().go_forward(1);
        }
        if let Some(s) = &self.servo {
            s.as_ref().spin_event_loop();
        }
        Ok(())
    }

    fn reload(&mut self) -> Result<()> {
        if let Some(wv) = &self.webview {
            wv.as_ref().reload();
        }
        if let Some(s) = &self.servo {
            s.as_ref().spin_event_loop();
        }
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        Ok(())
    }

    fn memory_usage_bytes(&self) -> Option<usize> {
        None
    }
}

impl Drop for ServoEngine {
    fn drop(&mut self) {
        if let Some(h) = self.servo.take() {
            // Safety: the ServoHandle owns the Box<Servo> it wraps.
            unsafe {
                drop(Box::from_raw(h.0));
            }
        }
    }
}