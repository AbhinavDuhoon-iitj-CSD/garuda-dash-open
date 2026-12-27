/// Core types and shared traits for the Rustium browser.
///
/// This crate is framework-only — it contains no heavy engine implementations,
/// ensuring quick compiles and a clean abstraction boundary.
use serde::{Deserialize, Serialize};

/// An error that can occur anywhere in the browser pipeline.
#[derive(Debug, thiserror::Error)]
pub enum BrowserError {
    #[error("URL parse error: {0}")]
    UrlParse(#[from] url::ParseError),

    #[error("Engine error: {0}")]
    Engine(String),

    #[error("Tab error: {0}")]
    Tab(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Result type alias used across the workspace.
pub type Result<T> = std::result::Result<T, BrowserError>;

/// Configuration for the browser runtime.
#[derive(Debug, Clone, Default)]
pub struct BrowserConfig {
    /// Home page to load on startup.
    pub home_url: String,
    /// Custom user-agent string.
    pub user_agent: String,
    /// Whether hardware-accelerated rendering is available.
    pub hardware_acceleration: bool,
}

/// Version string helper.
pub const fn version() -> &'static str {
    "0.1.0"
}

/// A URL entry for a tab (wrapped so we can carry title, scroll, private, and sleep state).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabEntry {
    pub id: u64,
    pub url: String,
    pub title: Option<String>,
    pub is_private: bool,
    pub is_suspended: bool,
    #[serde(default)]
    pub scroll_y: f32,
}

impl TabEntry {
    pub fn new(id: u64, url: String) -> Self {
        Self {
            id,
            url,
            title: None,
            is_private: false,
            is_suspended: false,
            scroll_y: 0.0,
        }
    }

    pub fn suspend(&mut self) {
        self.is_suspended = true;
    }

    pub fn resume(&mut self) {
        self.is_suspended = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tab_entry() {
        let mut t = TabEntry::new(1, "https://example.com".to_string());
        assert_eq!(t.id, 1);
        assert_eq!(t.url, "https://example.com");
        assert!(t.title.is_none());
        assert!(!t.is_suspended);
        t.suspend();
        assert!(t.is_suspended);
        t.resume();
        assert!(!t.is_suspended);
    }
}
