use browser_core::{BrowserError, Result, TabEntry};
use url::Url;

/// Maximum number of tabs allowed before enforcing suspension.
pub const MAX_ACTIVE_TABS: u32 = 20;

/// A tab manager that tracks open tabs, their state, and which one is active.
#[derive(Debug, Clone, Default)]
pub struct TabManager {
    /// Next tab ID to assign.
    next_id: u64,
    /// All open tabs, indexed by insertion order but looked up by ID.
    tabs: Vec<TabEntry>,
    /// Index of the currently active tab (or `None` if no tab is open).
    active_index: Option<usize>,
}

impl TabManager {
    /// Create a new tab manager with no tabs open.
    pub fn new() -> Self {
        Self {
            next_id: 1,
            tabs: Vec::new(),
            active_index: None,
        }
    }

    /// Open a new tab with the given URL. Returns the tab's ID.
    pub fn open_tab(&mut self, url: &str) -> Result<u64> {
        if self.tabs.len() >= MAX_ACTIVE_TABS as usize {
            self.suspend_oldest();
        }

        let id = self.next_id;
        self.next_id += 1;

        let mut entry = TabEntry::new(id, url.to_string());
        if let Ok(parsed) = Url::parse(&entry.url) {
            entry.title = parsed.host_str().map(|s| s.to_string());
        }

        let idx = self.tabs.len();
        self.tabs.push(entry);
        self.active_index = Some(idx);
        Ok(id)
    }

    fn suspend_oldest(&mut self) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| !t.is_suspended) {
            tab.suspend();
        }
    }

    /// Close the active tab.
    pub fn close_active(&mut self) -> Result<()> {
        let idx = match self.active_index {
            Some(i) => i,
            None => return Err(BrowserError::Tab("No active tab to close".into())),
        };

        if self.tabs.len() == 1 {
            self.tabs.clear();
            self.active_index = None;
            return Ok(());
        }

        self.tabs.remove(idx);

        let mut new_idx = idx;
        if new_idx >= self.tabs.len() {
            new_idx = self.tabs.len().saturating_sub(1);
        }

        if self.tabs.is_empty() {
            self.active_index = None;
        } else {
            self.active_index = Some(new_idx);
        }

        Ok(())
    }

    pub fn active_tab_id(&self) -> Option<u64> {
        self.active_index.map(|i| self.tabs[i].id)
    }

    pub fn active_tab(&self) -> Option<&TabEntry> {
        self.active_index.map(|i| &self.tabs[i])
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
}
