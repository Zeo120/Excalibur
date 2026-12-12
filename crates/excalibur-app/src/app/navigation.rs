//! Omnibox navigation, bookmark toggle and ad-block toggle.

use super::*;

impl ExcaliburBrowserApp {
    pub(super) fn navigate_omnibox(&mut self) {
        let Some(active_id) = self.active_tab_id() else {
            return;
        };
        let target = normalize_url_or_search(&self.omnibox_text, &self.config.search_template);
        self.omnibox_text = target.clone();
        let host_changed = self
            .tabs
            .tab(active_id)
            .is_some_and(|t| domain_label(&t.url, "") != domain_label(&target, ""));
        if host_changed {
            self.favicons.remove(&active_id);
        }
        if let Some(tab) = self.tabs.tab_mut(active_id) {
            tab.url = target.clone();
            tab.is_sleeping = false;
        }
        if self.runtime.has_browser(active_id) {
            self.runtime.navigate(active_id, &target);
        } else {
            self.last_bounds = None;
        }
    }

    pub(super) fn toggle_bookmark_active(&mut self) {
        let Some(tab) = self.tabs.active_tab() else {
            return;
        };
        let url = tab.url.clone();
        let title = tab.title.clone();
        if self.storage.is_bookmarked(&url).unwrap_or(false) {
            let _ = self.storage.remove_bookmark_by_url(&url);
        } else {
            let _ = self.storage.add_bookmark(&url, &title);
        }
        self.bookmark_cache_dirty = true;
        if self.drawer.active == Some(ActiveDrawer::Bookmarks) {
            self.drawer.refresh(&self.storage, &self.config);
        }
    }

    pub(super) fn toggle_ad_block(&mut self) {
        let next = !self.config.ad_block_enabled;
        self.config.ad_block_enabled = next;
        self.runtime.blocker().set_enabled(next);
        let _ = self.storage.save_settings(&self.config);
        if self.drawer.active == Some(ActiveDrawer::Settings) {
            self.drawer.refresh(&self.storage, &self.config);
        }
    }
}
