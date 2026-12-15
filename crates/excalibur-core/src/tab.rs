//! Tab list, active tab and idle-sleep bookkeeping (no CEF types).

use std::time::{Duration, Instant};

/// Minimal tab state tracked by the host shell.
#[derive(Debug, Clone, PartialEq)]
pub struct TabInfo {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub is_loading: bool,
    pub load_progress: f32,
    pub is_sleeping: bool,
    pub blocked_count: u64,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub browser_created: bool,
    pub last_active_at: Instant,
}

/// Manages open tabs and active selection.
#[derive(Debug, Default)]
pub struct TabManager {
    next_id: u64,
    tabs: Vec<TabInfo>,
    active_index: Option<usize>,
}

impl TabManager {
    /// Creates an empty tab manager.
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens a new tab for `url`, selects it, and returns its assigned ID.
    pub fn open_tab(&mut self, url: impl Into<String>) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        let url = url.into();
        let now = Instant::now();
        self.tabs.push(TabInfo {
            id,
            title: String::new(),
            url,
            pinned: false,
            is_loading: false,
            load_progress: 0.0,
            is_sleeping: false,
            blocked_count: 0,
            can_go_back: false,
            can_go_forward: false,
            browser_created: false,
            last_active_at: now,
        });
        self.active_index = Some(self.tabs.len() - 1);
        id
    }

    /// Returns a reference to the currently active tab.
    pub fn active_tab(&self) -> Option<&TabInfo> {
        self.active_index.and_then(|idx| self.tabs.get(idx))
    }

    /// Returns the active tab ID, if any.
    pub fn active_tab_id(&self) -> Option<u64> {
        self.active_tab().map(|tab| tab.id)
    }

    /// Selects a tab by ID, wakes it if sleeping, and updates `last_active_at`.
    pub fn select_tab(&mut self, id: u64) -> bool {
        let Some(pos) = self.tabs.iter().position(|tab| tab.id == id) else {
            return false;
        };
        let now = Instant::now();
        if let Some(prev) = self.active_index.and_then(|idx| self.tabs.get_mut(idx)) {
            prev.last_active_at = now;
        }
        self.active_index = Some(pos);
        self.tabs[pos].last_active_at = now;
        self.tabs[pos].is_sleeping = false;
        true
    }

    /// Cycles active selection forward or backward.
    pub fn cycle_tab(&mut self, forward: bool) -> Option<u64> {
        if self.tabs.is_empty() {
            return None;
        }
        let len = self.tabs.len();
        let current = self.active_index.unwrap_or(0);
        let next = if forward {
            (current + 1) % len
        } else {
            (current + len - 1) % len
        };
        let id = self.tabs[next].id;
        self.select_tab(id);
        Some(id)
    }

    /// Toggles pinned state for `id` and keeps pinned tabs grouped at the front.
    pub fn toggle_pin(&mut self, id: u64) -> Option<bool> {
        let pos = self.tabs.iter().position(|tab| tab.id == id)?;
        let active_id = self.active_tab_id();
        let new_pinned = !self.tabs[pos].pinned;
        self.tabs[pos].pinned = new_pinned;

        let tab = self.tabs.remove(pos);
        let insert_at = self.tabs.iter().filter(|t| t.pinned).count();
        self.tabs.insert(insert_at, tab);

        if let Some(aid) = active_id {
            self.active_index = self.tabs.iter().position(|t| t.id == aid);
        }
        Some(new_pinned)
    }

    /// Returns IDs of background, unpinned, awake tabs that have exceeded `timeout`.
    pub fn tabs_eligible_to_sleep(&self, timeout: Duration) -> Vec<u64> {
        let now = Instant::now();
        let active_id = self.active_tab_id();
        self.tabs
            .iter()
            .filter(|tab| {
                Some(tab.id) != active_id
                    && !tab.pinned
                    && !tab.is_sleeping
                    && now.duration_since(tab.last_active_at) >= timeout
            })
            .map(|tab| tab.id)
            .collect()
    }

    /// Returns IDs of all non-active, unpinned, awake tabs for manual sleep-all.
    pub fn idle_sleepable_ids(&self) -> Vec<u64> {
        let active_id = self.active_tab_id();
        self.tabs
            .iter()
            .filter(|tab| Some(tab.id) != active_id && !tab.pinned && !tab.is_sleeping)
            .map(|tab| tab.id)
            .collect()
    }

    /// Counts non-active, unpinned, awake tabs without allocating.
    pub fn idle_sleepable_count(&self) -> usize {
        let active_id = self.active_tab_id();
        self.tabs
            .iter()
            .filter(|tab| Some(tab.id) != active_id && !tab.pinned && !tab.is_sleeping)
            .count()
    }

    /// Returns the least-recently-active tab that may be slept, if any.
    pub fn least_recently_active_sleepable(&self) -> Option<u64> {
        let active_id = self.active_tab_id();
        self.tabs
            .iter()
            .filter(|tab| Some(tab.id) != active_id && !tab.pinned && !tab.is_sleeping)
            .min_by_key(|tab| tab.last_active_at)
            .map(|tab| tab.id)
    }

    /// Marks a tab as sleeping after its CEF browser has been closed to free RAM.
    pub fn mark_sleeping(&mut self, id: u64) -> bool {
        let Some(tab) = self.tab_mut(id) else {
            return false;
        };
        tab.is_sleeping = true;
        tab.is_loading = false;
        tab.browser_created = false;
        tab.can_go_back = false;
        tab.can_go_forward = false;
        true
    }

    /// Wakes a sleeping tab and updates its activity timestamp.
    pub fn wake_tab(&mut self, id: u64) -> bool {
        let Some(tab) = self.tab_mut(id) else {
            return false;
        };
        tab.is_sleeping = false;
        tab.last_active_at = Instant::now();
        true
    }

    /// Increments the blocked tracker counter for `id`.
    pub fn increment_blocked(&mut self, id: u64) {
        if let Some(tab) = self.tab_mut(id) {
            tab.blocked_count = tab.blocked_count.saturating_add(1);
        }
    }

    /// Returns the total blocked requests across all open tabs.
    pub fn total_blocked_count(&self) -> u64 {
        self.tabs.iter().map(|t| t.blocked_count).sum()
    }

    /// Returns a mutable reference to a tab by ID.
    pub fn tab_mut(&mut self, id: u64) -> Option<&mut TabInfo> {
        self.tabs.iter_mut().find(|tab| tab.id == id)
    }

    /// Returns a reference to a tab by ID.
    pub fn tab(&self, id: u64) -> Option<&TabInfo> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    /// Returns all tabs in order.
    pub fn tabs(&self) -> &[TabInfo] {
        &self.tabs
    }

    /// Closes a tab by ID and updates the active index.
    pub fn close_tab(&mut self, id: u64) -> bool {
        let Some(pos) = self.tabs.iter().position(|tab| tab.id == id) else {
            return false;
        };
        self.tabs.remove(pos);
        if self.tabs.is_empty() {
            self.active_index = None;
        } else if let Some(active) = self.active_index {
            if active >= self.tabs.len() {
                self.active_index = Some(self.tabs.len() - 1);
            } else if active > pos {
                self.active_index = Some(active - 1);
            }
            if let Some(tab) = self.active_index.and_then(|idx| self.tabs.get_mut(idx)) {
                tab.last_active_at = Instant::now();
                tab.is_sleeping = false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_select_cycle_and_close_tabs() {
        let mut mgr = TabManager::new();
        let t1 = mgr.open_tab("https://example.com");
        let t2 = mgr.open_tab("https://rust-lang.org");
        let t3 = mgr.open_tab("https://crates.io");
        assert_eq!(mgr.active_tab_id(), Some(t3));

        assert_eq!(mgr.cycle_tab(true), Some(t1));
        assert_eq!(mgr.cycle_tab(false), Some(t3));
        assert!(mgr.select_tab(t2));
        assert_eq!(mgr.active_tab_id(), Some(t2));

        assert!(mgr.close_tab(t2));
        assert_eq!(mgr.active_tab_id(), Some(t3));

        assert!(mgr.close_tab(t3));
        assert_eq!(mgr.active_tab_id(), Some(t1));

        assert!(mgr.close_tab(t1));
        assert!(mgr.active_tab().is_none());
    }

    #[test]
    fn toggle_pin_groups_pinned_tabs_first() {
        let mut mgr = TabManager::new();
        let t1 = mgr.open_tab("https://a.example");
        let t2 = mgr.open_tab("https://b.example");
        let _t3 = mgr.open_tab("https://c.example");

        assert_eq!(mgr.toggle_pin(t2), Some(true));
        assert_eq!(mgr.tabs()[0].id, t2);
        assert_eq!(mgr.tabs()[1].id, t1);

        assert_eq!(mgr.toggle_pin(t2), Some(false));
        assert_eq!(mgr.tabs()[0].id, t2);
    }

    #[test]
    fn pinning_a_sleeping_tab_keeps_it_asleep() {
        let mut mgr = TabManager::new();
        let t1 = mgr.open_tab("https://a.example");
        let t2 = mgr.open_tab("https://b.example");
        mgr.select_tab(t1);
        assert!(mgr.mark_sleeping(t2));

        assert_eq!(mgr.toggle_pin(t2), Some(true));
        assert!(mgr.tab(t2).unwrap().is_sleeping);
    }

    #[test]
    fn sleep_and_wake_lifecycle_respects_active_and_pinned() {
        let mut mgr = TabManager::new();
        let t1 = mgr.open_tab("https://a.example");
        let t2 = mgr.open_tab("https://b.example");
        let t3 = mgr.open_tab("https://c.example");
        mgr.toggle_pin(t1);

        // Make t2 artificially stale
        if let Some(tab) = mgr.tab_mut(t2) {
            tab.last_active_at = Instant::now() - Duration::from_secs(120);
        }

        let eligible = mgr.tabs_eligible_to_sleep(Duration::from_secs(60));
        assert_eq!(eligible, vec![t2]);
        assert!(mgr.mark_sleeping(t2));
        assert!(mgr.tab(t2).unwrap().is_sleeping);
        assert!(mgr
            .tabs_eligible_to_sleep(Duration::from_secs(60))
            .is_empty());

        // Selecting t2 wakes it automatically, and t3 becomes idle-sleepable
        assert!(mgr.select_tab(t2));
        assert!(!mgr.tab(t2).unwrap().is_sleeping);
        assert_eq!(mgr.idle_sleepable_ids(), vec![t3]);
    }

    #[test]
    fn idle_sleepable_count_matches_ids_without_allocating() {
        let mut mgr = TabManager::new();
        let t1 = mgr.open_tab("https://a.example");
        let t2 = mgr.open_tab("https://b.example");
        let _t3 = mgr.open_tab("https://c.example");
        mgr.toggle_pin(t1);
        mgr.mark_sleeping(t2);

        assert_eq!(mgr.idle_sleepable_count(), mgr.idle_sleepable_ids().len());
        assert_eq!(mgr.idle_sleepable_count(), 0);

        if let Some(tab) = mgr.tab_mut(t2) {
            tab.is_sleeping = false;
        }
        assert_eq!(mgr.idle_sleepable_count(), 1);
        assert_eq!(mgr.least_recently_active_sleepable(), Some(t2));
    }

    #[test]
    fn open_tab_starts_with_empty_title() {
        let mut mgr = TabManager::new();
        mgr.open_tab("https://example.com");
        assert_eq!(mgr.tabs()[0].title, "");
        assert_eq!(mgr.tabs()[0].url, "https://example.com");
    }
}
