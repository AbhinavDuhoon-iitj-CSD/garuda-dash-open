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

    /// Close a specific tab by ID. Returns an error if the tab is not found.
    pub fn close_tab(&mut self, id: u64) -> Result<()> {
        let Some(idx) = self.tabs.iter().position(|t| t.id == id) else {
            return Err(BrowserError::Tab(format!("Tab {id} not found")));
        };

        self.tabs.remove(idx);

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

    /// Select a tab by ID as the active tab. Returns `true` if found.
    pub fn select_tab(&mut self, id: u64) -> bool {
        if let Some(idx) = self.tabs.iter().position(|t| t.id == id) {
            self.active_index = Some(idx);
            self.tabs[idx].resume();
            true
        } else {
            false
        }
    }

    /// Update the stored URL for a tab.
    pub fn update_tab_url(&mut self, id: u64, url: String) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.url = url;
        }
    }

    /// Update the stored title for a tab.
    pub fn update_tab_title(&mut self, id: u64, title: Option<String>) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
            tab.title = title;
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tab_lifecycle() {
        let mut manager = TabManager::new();
        let t1 = manager.open_tab("https://example.com").unwrap();
        let t2 = manager.open_tab("https://rust-lang.org").unwrap();
        assert_eq!(manager.len(), 2);
        assert_eq!(manager.active_tab_id(), Some(t2));

        assert!(manager.select_tab(t1));
        assert_eq!(manager.active_tab_id(), Some(t1));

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
}
