use browser_core::{Result, BrowserConfig};
use url::Url;

/// Unified rendering engine abstraction for Rustium.
///
/// This trait isolates the web-rendering backend from the rest of the browser,
/// allowing us to swap engines (e.g., Servo, a headless embedding, or an
/// OS-native WebView) without touching any other crate.
pub trait BrowserEngine: Send + Sync {
    /// Initialize the engine with the given configuration.
    fn init(&mut self, config: &BrowserConfig) -> Result<()>;

    /// Navigate to a URL, possibly replacing current history.
    fn navigate(&mut self, url: &Url) -> Result<()>;

    /// Return the URL currently loaded, if any.
    fn current_url(&self) -> Option<Url>;

    /// Go back one step in the session's history.
    fn go_back(&mut self) -> Result<()>;

    /// Go forward one step in the session's history.
    fn go_forward(&mut self) -> Result<()>;

    /// Reload the current page.
    fn reload(&mut self) -> Result<()>;

    /// Stop any in-progress navigation / download.
    fn stop(&mut self) -> Result<()>;

    /// Get an approximate memory usage estimate in bytes.
    fn memory_usage_bytes(&self) -> Option<usize>;
}

pub mod servo_engine;
pub use servo_engine::ServoEngine;

#[cfg(test)]
mod tests {
    use super::*;

    struct MockEngine;

    impl BrowserEngine for MockEngine {
        fn init(&mut self, _config: &BrowserConfig) -> Result<()> { Ok(()) }
        fn navigate(&mut self, _url: &Url) -> Result<()> { Ok(()) }
        fn current_url(&self) -> Option<Url> { None }
        fn go_back(&mut self) -> Result<()> { Ok(()) }
        fn go_forward(&mut self) -> Result<()> { Ok(()) }
        fn reload(&mut self) -> Result<()> { Ok(()) }
        fn stop(&mut self) -> Result<()> { Ok(()) }
        fn memory_usage_bytes(&self) -> Option<usize> { Some(0) }
    }

    #[test]
    fn test_trait_impl() {
        let mut e = MockEngine;
        assert!(e.init(&BrowserConfig::default()).is_ok());
    }
}
