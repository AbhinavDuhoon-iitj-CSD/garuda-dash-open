//! Lightweight local JSON session and pin persistence.

use std::fs;
use std::path::{Path, PathBuf};

use browser_core::{BrowserError, Result};
use serde::{Deserialize, Serialize};

/// Internal URL for the native New Tab page.
pub const NEWTAB_URL: &str = "rustium://newtab";

/// Persisted visual theme choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SessionTheme {
    #[default]
    Dark,
    Light,
}

/// Persisted default search engine choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SessionSearchEngine {
    #[default]
    DuckDuckGo,
    Google,
}

/// User-pinned shortcut shared by the left rail and New Tab speed dial.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPin {
    pub title: String,
    pub url: String,
}

impl SessionPin {
    pub fn new(title: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            url: url.into(),
        }
    }
}

/// Minimal persisted state for an open tab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedTab {
    pub url: String,
    pub title: Option<String>,
    #[serde(default)]
    pub scroll_y: f32,
}

/// Full local session file stored as JSON in the OS config directory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionData {
    #[serde(default)]
    pub tabs: Vec<PersistedTab>,
    #[serde(default)]
    pub active_index: usize,
    #[serde(default = "default_pins")]
    pub pins: Vec<SessionPin>,
    #[serde(default)]
    pub theme: SessionTheme,
    #[serde(default)]
    pub search_engine: SessionSearchEngine,
    /// When `false` (default), at most 1 live WebView is kept.
    /// When `true`, up to 2 warm live WebViews are kept (LRU eviction).
    #[serde(default)]
    pub warm_tabs: bool,
    #[serde(default = "default_true")]
    pub sidebar_visible: bool,
    /// Idle seconds before a background tab is put to sleep.
    #[serde(default = "default_sleep_secs")]
    pub sleep_after_secs: u64,
    /// Browser chrome UI scale percentage (`100`, `110`, or `120`). Never alters web zoom.
    #[serde(default = "default_ui_scale_percent")]
    pub ui_scale_percent: u16,
}

/// Supported chrome UI scale presets (percentage).
pub const UI_SCALE_PRESETS: &[u16] = &[100, 110, 120];

pub fn normalize_ui_scale_percent(percent: u16) -> u16 {
    if UI_SCALE_PRESETS.contains(&percent) {
        return percent;
    }
    UI_SCALE_PRESETS
        .iter()
        .copied()
        .min_by_key(|&preset| preset.abs_diff(percent))
        .unwrap_or(100)
}

fn default_ui_scale_percent() -> u16 {
    100
}

fn default_sleep_secs() -> u64 {
    crate::TAB_SUSPEND_IDLE_SECS
}

fn default_true() -> bool {
    true
}

/// Initial seed pins created only when no session file exists yet.
pub fn default_pins() -> Vec<SessionPin> {
    vec![
        SessionPin::new("Google", "https://www.google.com"),
        SessionPin::new("GitHub", "https://github.com"),
        SessionPin::new("Rust Docs", "https://doc.rust-lang.org"),
        SessionPin::new("Wikipedia", "https://www.wikipedia.org"),
    ]
}

impl Default for SessionData {
    fn default() -> Self {
        Self {
            tabs: vec![PersistedTab {
                url: NEWTAB_URL.to_string(),
                title: Some("New Tab".to_string()),
                scroll_y: 0.0,
            }],
            active_index: 0,
            pins: default_pins(),
            theme: SessionTheme::Dark,
            search_engine: SessionSearchEngine::DuckDuckGo,
            warm_tabs: false,
            sidebar_visible: true,
            sleep_after_secs: default_sleep_secs(),
            ui_scale_percent: default_ui_scale_percent(),
        }
    }
}

/// Resolve the OS-standard config file path (`session.json`).
pub fn session_file_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("rustium")
                .join("session.json"),
        )
    }
    #[cfg(target_os = "windows")]
    {
        let appdata = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(appdata).join("rustium").join("session.json"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("rustium").join("session.json"))
    }
}

/// Load a [`SessionData`] JSON file, returning defaults if missing or unreadable.
pub fn load_session(path: &Path) -> SessionData {
    let Ok(raw) = fs::read_to_string(path) else {
        return SessionData::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

/// Persist [`SessionData`] to `path` via a temp file rename to avoid partial writes.
pub fn save_session(path: &Path, data: &SessionData) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(data)
        .map_err(|e| BrowserError::Io(std::io::Error::other(e.to_string())))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json)?;
    fs::rename(&tmp_path, path)?;
    Ok(())
}
