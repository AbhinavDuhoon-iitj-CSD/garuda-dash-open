pub mod session;

use std::collections::HashMap;

use browser_core::{BrowserError, Result, TabEntry};
use session::{PersistedTab, NEWTAB_URL};
use url::Url;

/// Maximum number of tabs allowed before enforcing suspension.
pub const MAX_ACTIVE_TABS: u32 = 20;
/// Idle duration (seconds) after which a background tab is suspended by default.
pub const TAB_SUSPEND_IDLE_SECS: u64 = 45;
/// Supported background-tab suspend timeout presets (seconds).
pub const SUSPEND_TIMEOUT_PRESETS: &[u64] = &[15, 45, 120];
/// Maximum number of closed tabs kept on the reopen stack.
pub const MAX_CLOSED_TABS: usize = 20;

/// Snap an arbitrary timeout value to the closest valid [`SUSPEND_TIMEOUT_PRESETS`] entry.
pub fn normalize_suspend_timeout(secs: u64) -> u64 {
    if SUSPEND_TIMEOUT_PRESETS.contains(&secs) {
        return secs;
    }
    SUSPEND_TIMEOUT_PRESETS
        .iter()
        .copied()
        .min_by_key(|&preset| preset.abs_diff(secs))
        .unwrap_or(TAB_SUSPEND_IDLE_SECS)
}

/// Whether a background tab is eligible to be suspended right now.
///
/// Never suspends the active tab, `rustium://newtab`, or tabs currently playing media.
/// Note: unsaved form input cannot be detected via `servo 0.9.0`'s public API.
pub fn is_eligible_for_suspend(
    is_active: bool,
    is_newtab: bool,
    is_playing_media: bool,
    idle_secs: u64,
    timeout_secs: u64,
) -> bool {
    !is_active && !is_newtab && !is_playing_media && idle_secs >= timeout_secs
}

/// Tab manager tracking open tabs, suspension state, LRU live-tab order,
/// and a bounded stack of recently closed tabs for `Mod+Shift+T`.
#[derive(Debug, Clone, Default)]
pub struct TabManager {
    next_id: u64,
    tabs: Vec<TabEntry>,
    active_index: Option<usize>,
    closed_tabs: Vec<TabEntry>,
    /// Live (non-suspended, non-newtab) tab IDs ordered oldest -> most recently used.
    lru_order: Vec<u64>,
    /// Timestamp (seconds) when each tab was last active.
    last_active_secs: HashMap<u64, u64>,
}

impl TabManager {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            tabs: Vec::new(),
            active_index: None,
            closed_tabs: Vec::new(),
            lru_order: Vec::new(),
            last_active_secs: HashMap::new(),
        }
    }

    /// Open a new active tab with the given URL and return its ID.
    pub fn open_tab(&mut self, url: &str) -> Result<u64> {
        if self.tabs.len() >= MAX_ACTIVE_TABS as usize {
            self.suspend_oldest();
        }

        let id = self.next_id;
        self.next_id += 1;

        let mut entry = TabEntry::new(id, url.to_string());
        entry.title = derive_title(&entry.url);
        entry.is_suspended = entry.url != NEWTAB_URL;

        let idx = self.tabs.len();
        self.tabs.push(entry);
        self.active_index = Some(idx);
        Ok(id)
    }

    /// Append a restored tab marked asleep (no WebView allocated).
    pub fn open_tab_asleep(&mut self, url: &str, title: Option<String>, scroll_y: f32) -> u64 {
        let id = self.next_id;
        self.next_id += 1;

        let mut entry = TabEntry::new(id, url.to_string());
        entry.title = title.or_else(|| derive_title(&entry.url));
        entry.scroll_y = scroll_y;
        entry.is_suspended = entry.url != NEWTAB_URL;

        self.tabs.push(entry);
        if self.active_index.is_none() {
            self.active_index = Some(0);
        }
        id
    }

    fn suspend_oldest(&mut self) {
        if let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|t| !t.is_suspended && t.url != NEWTAB_URL)
        {
            tab.suspend();
        }
    }

    /// Close the active tab and push it onto the reopen stack.
    pub fn close_active(&mut self) -> Result<()> {
        let Some(id) = self.active_tab_id() else {
            return Err(BrowserError::Tab("No active tab to close".into()));
        };
        self.close_tab(id)
    }

    /// Close a specific tab by ID and push it onto the reopen stack.
    pub fn close_tab(&mut self, id: u64) -> Result<()> {
        let Some(idx) = self.tabs.iter().position(|t| t.id == id) else {
            return Err(BrowserError::Tab(format!("Tab {id} not found")));
        };

        let removed = self.tabs.remove(idx);
        self.lru_order.retain(|&tid| tid != id);
        self.last_active_secs.remove(&id);

        if self.closed_tabs.len() >= MAX_CLOSED_TABS {
            self.closed_tabs.remove(0);
        }
        self.closed_tabs.push(removed);

        if self.tabs.is_empty() {
            self.active_index = None;
        } else if let Some(active) = self.active_index {
            if active == idx {
                self.active_index = Some(idx.min(self.tabs.len() - 1));
            } else if active > idx {
                self.active_index = Some(active - 1);
            }
        }

        Ok(())
    }

    /// Reopen the most recently closed tab and select it as active.
    pub fn reopen_last_closed(&mut self) -> Option<u64> {
        let entry = self.closed_tabs.pop()?;
        let id = self.next_id;
        self.next_id += 1;

        let mut restored = TabEntry::new(id, entry.url);
        restored.title = entry.title;
        restored.scroll_y = entry.scroll_y;
        restored.is_suspended = restored.url != NEWTAB_URL;

        let idx = self.tabs.len();
        self.tabs.push(restored);
        self.active_index = Some(idx);
        Some(id)
    }

    /// Select a tab by ID as active. Returns `true` if found.
    pub fn select_tab(&mut self, id: u64) -> bool {
        if let Some(idx) = self.tabs.iter().position(|t| t.id == id) {
            self.active_index = Some(idx);
            true
        } else {
            false
        }
    }

    /// Select a tab by 0-based index. Returns its ID if in bounds.
    pub fn select_index(&mut self, idx: usize) -> Option<u64> {
        let tab = self.tabs.get(idx)?;
        self.active_index = Some(idx);
        Some(tab.id)
    }

    /// Cycle relative to the active tab (`+1` next, `-1` previous) with wrap-around.
    pub fn cycle_tab(&mut self, delta: isize) -> Option<u64> {
        if self.tabs.is_empty() {
            return None;
        }
        let len = self.tabs.len() as isize;
        let current = self.active_index.unwrap_or(0) as isize;
        let next = (current + delta).rem_euclid(len) as usize;
        self.select_index(next)
    }

    /// Mark a tab as having a live WebView and move it to MRU position.
    pub fn mark_live(&mut self, id: u64, now_secs: u64) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.resume();
            self.lru_order.retain(|&tid| tid != id);
            self.lru_order.push(id);
            self.last_active_secs.insert(id, now_secs);
        }
    }

    /// Mark a tab as suspended (call right when dropping its live WebView).
    pub fn mark_suspended(&mut self, id: u64) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            if tab.url != NEWTAB_URL {
                tab.suspend();
            }
            self.lru_order.retain(|&tid| tid != id);
        }
    }

    /// Update the last-active timestamp for a tab without changing live status.
    pub fn touch_active_time(&mut self, id: u64, now_secs: u64) {
        self.last_active_secs.insert(id, now_secs);
    }

    /// Evict oldest background live tabs until at most `max_live` remain.
    /// Never evicts the currently active tab. Marks evicted tabs suspended
    /// and returns their IDs so the UI layer drops their WebViews immediately.
    pub fn evict_lru_tabs(&mut self, max_live: usize) -> Vec<u64> {
        let active_id = self.active_tab_id();
        let cap = max_live.max(1);
        let mut evicted = Vec::new();

        while self.lru_order.len() > cap {
            let Some(pos) = self
                .lru_order
                .iter()
                .position(|&tid| Some(tid) != active_id)
            else {
                break;
            };
            let id = self.lru_order.remove(pos);
            if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                tab.suspend();
            }
            evicted.push(id);
        }

        evicted
    }

    /// Return background live tab IDs idle for at least `idle_secs`.
    pub fn tabs_idle_longer_than(&self, idle_secs: u64, now_secs: u64) -> Vec<u64> {
        self.tabs_idle_longer_than_filtered(idle_secs, now_secs, |_| false)
    }

    /// Return background live tab IDs eligible for suspension, skipping any tab
    /// for which `is_protected(tab_id)` returns `true` (e.g. currently playing media).
    pub fn tabs_idle_longer_than_filtered(
        &self,
        idle_secs: u64,
        now_secs: u64,
        mut is_protected: impl FnMut(u64) -> bool,
    ) -> Vec<u64> {
        let active_id = self.active_tab_id();
        self.lru_order
            .iter()
            .copied()
            .filter(|&tid| {
                let is_active = Some(tid) == active_id;
                let is_newtab = self
                    .tab(tid)
                    .map(|t| t.url == NEWTAB_URL)
                    .unwrap_or(false);
                let elapsed = self
                    .last_active_secs
                    .get(&tid)
                    .map(|&last| now_secs.saturating_sub(last))
                    .unwrap_or(0);
                is_eligible_for_suspend(
                    is_active,
                    is_newtab,
                    is_protected(tid),
                    elapsed,
                    idle_secs,
                )
            })
            .collect()
    }

    /// Update the stored URL for a tab.
    pub fn update_tab_url(&mut self, id: u64, url: String) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.url = url;
            if tab.url == NEWTAB_URL {
                tab.is_suspended = false;
                self.lru_order.retain(|&tid| tid != id);
            }
        }
    }

    /// Update the stored title for a tab.
    pub fn update_tab_title(&mut self, id: u64, title: Option<String>) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.title = title;
        }
    }

    /// Copy a page's URL and title into its tab, allocating only when they changed.
    pub fn sync_tab(&mut self, id: u64, url: &str, title: Option<&str>) {
        let Some(tab) = self.tabs.iter().find(|t| t.id == id) else {
            return;
        };
        if tab.url != url {
            self.update_tab_url(id, url.to_string());
        }
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            if tab.title.as_deref() != title {
                tab.title = title.map(str::to_string);
            }
        }
    }

    /// Update the stored vertical scroll offset for a tab.
    pub fn update_tab_scroll(&mut self, id: u64, scroll_y: f32) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.scroll_y = scroll_y.max(0.0);
        }
    }

    pub fn active_tab_id(&self) -> Option<u64> {
        self.active_index.map(|i| self.tabs[i].id)
    }

    pub fn active_index(&self) -> Option<usize> {
        self.active_index
    }

    pub fn active_tab(&self) -> Option<&TabEntry> {
        self.active_index.map(|i| &self.tabs[i])
    }

    pub fn tab(&self, id: u64) -> Option<&TabEntry> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn tabs(&self) -> std::slice::Iter<'_, TabEntry> {
        self.tabs.iter()
    }

    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    /// Number of non-newtab tabs currently sleeping (no live WebView).
    pub fn suspended_count(&self) -> usize {
        self.tabs
            .iter()
            .filter(|t| t.url != NEWTAB_URL && t.is_suspended)
            .count()
    }

    /// Serialize open tabs for local JSON session persistence.
    pub fn to_persisted_tabs(&self) -> Vec<PersistedTab> {
        self.tabs
            .iter()
            .map(|t| PersistedTab {
                url: t.url.clone(),
                title: t.title.clone(),
                scroll_y: t.scroll_y,
            })
            .collect()
    }

    pub fn closed_stack_len(&self) -> usize {
        self.closed_tabs.len()
    }
}

fn derive_title(url: &str) -> Option<String> {
    if url == NEWTAB_URL {
        return Some("New Tab".to_string());
    }
    Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_string))
}

#[cfg(test)]
mod tests {
    use super::*;
    use session::{load_session, save_session, SessionData, SessionPin, SessionSearchEngine, SessionTheme};

    #[test]
    fn test_tab_lifecycle() {
        let mut manager = TabManager::new();
        let t1 = manager.open_tab("https://example.com").unwrap();
        let t2 = manager.open_tab("https://rust-lang.org").unwrap();
        assert_eq!(manager.len(), 2);
        assert_eq!(manager.active_tab_id(), Some(t2));

        assert!(manager.select_tab(t1));
        assert_eq!(manager.active_tab_id(), Some(t1));
        assert_eq!(manager.cycle_tab(1), Some(t2));
        assert_eq!(manager.cycle_tab(-1), Some(t1));

        manager.update_tab_title(t1, Some("Example Domain".to_string()));
        assert_eq!(
            manager.active_tab().and_then(|t| t.title.as_deref()),
            Some("Example Domain")
        );

        manager.close_tab(t2).unwrap();
        assert_eq!(manager.len(), 1);
        assert_eq!(manager.active_tab_id(), Some(t1));

        manager.close_active().unwrap();
        assert!(manager.is_empty());
        assert_eq!(manager.active_tab_id(), None);
    }

    #[test]
    fn test_tab_suspension_and_idle() {
        let mut manager = TabManager::new();
        let t1 = manager.open_tab("https://example.com").unwrap();
        manager.mark_live(t1, 100);
        assert_eq!(manager.suspended_count(), 0);

        let t2 = manager.open_tab("https://github.com").unwrap();
        manager.mark_live(t2, 110);

        // At t=140 (30s elapsed for t1), nothing is idle >= 45s.
        assert!(manager.tabs_idle_longer_than(TAB_SUSPEND_IDLE_SECS, 140).is_empty());

        // At t=146 (46s elapsed for t1), t1 is eligible; active t2 is never eligible.
        let idle = manager.tabs_idle_longer_than(TAB_SUSPEND_IDLE_SECS, 146);
        assert_eq!(idle, vec![t1]);

        manager.mark_suspended(t1);
        assert_eq!(manager.tab(t1).map(|t| t.is_suspended), Some(true));
        assert_eq!(manager.suspended_count(), 1);

        // `rustium://newtab` is never counted as sleeping or evicted.
        let nt = manager.open_tab(NEWTAB_URL).unwrap();
        assert_eq!(manager.tab(nt).map(|t| t.is_suspended), Some(false));
        assert_eq!(manager.suspended_count(), 1);
    }

    #[test]
    fn test_lru_warm_tab_eviction() {
        let mut manager = TabManager::new();
        let t1 = manager.open_tab("https://one.example").unwrap();
        manager.mark_live(t1, 1);
        let t2 = manager.open_tab("https://two.example").unwrap();
        manager.mark_live(t2, 2);
        let t3 = manager.open_tab("https://three.example").unwrap();
        manager.mark_live(t3, 3);

        // Warm-tab cap = 2 drops oldest (t1), keeping t2 and active t3.
        let evicted = manager.evict_lru_tabs(2);
        assert_eq!(evicted, vec![t1]);
        assert_eq!(manager.tab(t1).map(|t| t.is_suspended), Some(true));
        assert_eq!(manager.tab(t2).map(|t| t.is_suspended), Some(false));
        assert_eq!(manager.tab(t3).map(|t| t.is_suspended), Some(false));

        // Strict cap = 1 drops t2, keeping only active t3.
        let evicted2 = manager.evict_lru_tabs(1);
        assert_eq!(evicted2, vec![t2]);
        assert_eq!(manager.tab(t2).map(|t| t.is_suspended), Some(true));
        assert_eq!(manager.tab(t3).map(|t| t.is_suspended), Some(false));
    }

    #[test]
    fn test_reopen_closed_tab_stack() {
        let mut manager = TabManager::new();
        let t1 = manager.open_tab("https://first.example").unwrap();
        let t2 = manager.open_tab("https://second.example").unwrap();
        manager.update_tab_title(t2, Some("Second".to_string()));
        manager.update_tab_scroll(t2, 420.5);

        manager.close_tab(t2).unwrap();
        assert_eq!(manager.closed_stack_len(), 1);
        assert_eq!(manager.active_tab_id(), Some(t1));

        let reopened_id = manager.reopen_last_closed().unwrap();
        assert_eq!(manager.active_tab_id(), Some(reopened_id));
        let reopened = manager.tab(reopened_id).unwrap();
        assert_eq!(reopened.url, "https://second.example");
        assert_eq!(reopened.title.as_deref(), Some("Second"));
        assert_eq!(reopened.scroll_y, 420.5);
        assert!(reopened.is_suspended);
        assert_eq!(manager.closed_stack_len(), 0);
    }

    #[test]
    fn test_session_and_pins_json_roundtrip() {
        let mut tmp_path = std::env::temp_dir();
        tmp_path.push(format!("rustium_session_test_{}.json", std::process::id()));

        let data = SessionData {
            tabs: vec![
                PersistedTab {
                    url: "https://example.com".to_string(),
                    title: Some("Example".to_string()),
                    scroll_y: 120.0,
                },
                PersistedTab {
                    url: NEWTAB_URL.to_string(),
                    title: Some("New Tab".to_string()),
                    scroll_y: 0.0,
                },
            ],
            active_index: 1,
            pins: vec![
                SessionPin::new("Rust", "https://www.rust-lang.org"),
                SessionPin::new("Servo", "https://servo.org"),
            ],
            theme: SessionTheme::Light,
            search_engine: SessionSearchEngine::Google,
            warm_tabs: true,
            sidebar_visible: false,
            sleep_after_secs: 120,
            ui_scale_percent: 110,
        };

        save_session(&tmp_path, &data).unwrap();
        let loaded = load_session(&tmp_path);
        let _ = std::fs::remove_file(&tmp_path);

        assert_eq!(loaded, data);
    }

    #[test]
    fn ui_scale_presets_normalize() {
        use session::{normalize_ui_scale_percent, UI_SCALE_PRESETS};
        assert_eq!(UI_SCALE_PRESETS, &[100, 110, 120]);
        assert_eq!(normalize_ui_scale_percent(100), 100);
        assert_eq!(normalize_ui_scale_percent(110), 110);
        assert_eq!(normalize_ui_scale_percent(120), 120);
        assert_eq!(normalize_ui_scale_percent(90), 100);
        assert_eq!(normalize_ui_scale_percent(112), 110);
        assert_eq!(normalize_ui_scale_percent(150), 120);
    }

    #[test]
    fn idle_timer_starts_when_a_tab_stops_being_active() {
        let mut m = TabManager::new();
        let first = m.open_tab("https://a.example").unwrap();
        m.mark_live(first, 0);
        m.touch_active_time(first, 300); // still in use at t=300
        let second = m.open_tab("https://b.example").unwrap();
        m.mark_live(second, 301);
        assert!(m.tabs_idle_longer_than(45, 302).is_empty());
        assert_eq!(m.tabs_idle_longer_than(45, 345), vec![first]);
    }

    #[test]
    fn sync_tab_updates_url_and_title() {
        let mut m = TabManager::new();
        let id = m.open_tab("https://a.example").unwrap();
        m.sync_tab(id, "https://b.example", Some("B"));
        let tab = m.tab(id).unwrap();
        assert_eq!((tab.url.as_str(), tab.title.as_deref()), ("https://b.example", Some("B")));
    }

    #[test]
    fn suspend_timeout_presets_and_eligibility() {
        assert_eq!(SUSPEND_TIMEOUT_PRESETS, &[15, 45, 120]);
        assert_eq!(normalize_suspend_timeout(15), 15);
        assert_eq!(normalize_suspend_timeout(45), 45);
        assert_eq!(normalize_suspend_timeout(120), 120);
        assert_eq!(normalize_suspend_timeout(10), 15);
        assert_eq!(normalize_suspend_timeout(60), 45);
        assert_eq!(normalize_suspend_timeout(999), 120);

        assert!(!is_eligible_for_suspend(true, false, false, 300, 45));
        assert!(!is_eligible_for_suspend(false, true, false, 300, 45));
        assert!(!is_eligible_for_suspend(false, false, true, 300, 45));
        assert!(!is_eligible_for_suspend(false, false, false, 44, 45));
        assert!(is_eligible_for_suspend(false, false, false, 45, 45));
    }

    #[test]
    fn filtered_idle_skips_media_playing_tabs() {
        let mut m = TabManager::new();
        let media = m.open_tab("https://video.example").unwrap();
        m.mark_live(media, 10);
        let idle = m.open_tab("https://article.example").unwrap();
        m.mark_live(idle, 10);
        let active = m.open_tab("https://active.example").unwrap();
        m.mark_live(active, 10);

        let eligible = m.tabs_idle_longer_than_filtered(45, 60, |id| id == media);
        assert_eq!(eligible, vec![idle]);
    }
}
