//! Tab lifecycle: open, switch, sleep/wake, close, and keeping the window title and active view in sync.

use super::*;

impl ExcaliburBrowserApp {
    pub(super) fn open_new_tab(&mut self, ctx: &egui::Context, url: String, focus_omnibox: bool) {
        let prev_id = self.active_tab_id();
        if let Some(id) = prev_id {
            self.drawer.cancel_upload_for(id);
        }
        let new_id = self.tabs.open_tab(url.clone());
        if let Some(prev) = prev_id {
            if prev != new_id {
                self.runtime.set_browser_visible(prev, false);
            }
        }
        self.last_bounds = None;
        self.focus_omnibox_next_frame = focus_omnibox;
        if focus_omnibox {
            self.focus_host_next_frame = true;
            self.omnibox_wants_focus = true;
        }
        self.sync_active_tab_ui(ctx, new_id);
    }

    pub(super) fn switch_to_tab(&mut self, ctx: &egui::Context, target_id: u64) {
        let prev_id = self.active_tab_id();
        if prev_id == Some(target_id) {
            return;
        }
        if !self.tabs.select_tab(target_id) {
            return;
        }
        if let Some(prev) = prev_id {
            self.drawer.cancel_upload_for(prev);
            self.runtime.set_browser_visible(prev, false);
        }
        if self.runtime.has_browser(target_id) {
            self.runtime.set_browser_visible(target_id, true);
        }
        self.last_bounds = None;
        self.sync_active_tab_ui(ctx, target_id);
    }

    pub(super) fn sleep_tab(&mut self, tab_id: u64) {
        self.drawer.cancel_upload_for(tab_id);
        let was_active = self.active_tab_id() == Some(tab_id);
        if was_active {
            // Hide the page first so the sleeping-tab card shows instead of a black area.
            self.runtime.set_browser_visible(tab_id, false);
        }
        self.runtime.close_browser(tab_id);
        self.tabs.mark_sleeping(tab_id);
        self.last_bounds = None;
        if was_active {
            self.focus_host_next_frame = true;
        }
    }

    pub(super) fn sleep_all_idle(&mut self) {
        for id in self.tabs.idle_sleepable_ids() {
            self.sleep_tab(id);
        }
        let _ = self.memory_trigger_tx.send(());
        self.last_memory_poll = Instant::now();
    }

    pub(super) fn wake_tab(&mut self, tab_id: u64) {
        if self.tabs.wake_tab(tab_id) {
            self.last_bounds = None;
        }
    }

    pub(super) fn close_tab(&mut self, ctx: &egui::Context, target_id: u64) {
        let was_active = self.active_tab_id() == Some(target_id);
        let closed_url = self.tabs.tab(target_id).map(|t| t.url.clone());
        if !self.tabs.close_tab(target_id) {
            return;
        }
        self.drawer.cancel_upload_for(target_id);
        if let Some(url) = closed_url {
            if self.closed.len() >= 10 {
                self.closed.pop_front();
            }
            self.closed.push_back(url);
        }
        self.favicons.remove(&target_id);
        if was_active {
            self.runtime.set_browser_visible(target_id, false);
        }
        self.runtime.close_browser(target_id);

        if let Some(new_active) = self.active_tab_id() {
            if was_active {
                if self.runtime.has_browser(new_active) {
                    self.runtime.set_browser_visible(new_active, true);
                    self.runtime.focus_browser(new_active);
                } else {
                    self.focus_host_next_frame = true;
                }
                self.last_bounds = None;
                self.sync_active_tab_ui(ctx, new_active);
            }
        } else {
            self.open_new_tab(ctx, self.config.home_url.clone(), true);
        }
    }

    pub(super) fn sync_active_tab_ui(&mut self, ctx: &egui::Context, tab_id: u64) {
        if let Some((url, title)) = self
            .tabs
            .tab(tab_id)
            .map(|t| (t.url.clone(), t.title.clone()))
        {
            self.omnibox_text = url;
            self.update_window_title(ctx, tab_id, &title);
        }
    }

    pub(super) fn update_window_title(&mut self, ctx: &egui::Context, tab_id: u64, title: &str) {
        let url = self.tabs.tab(tab_id).map_or("", |t| t.url.as_str());
        let label = if title.trim().is_empty() { url } else { title };
        let full = if label.trim().is_empty() {
            "Excalibur".to_owned()
        } else {
            format!("{label} - Excalibur")
        };
        if full != self.last_window_title {
            self.last_window_title = full.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(full));
        }
    }

    pub(super) fn run_housekeeping(&mut self) {
        while let Ok(snap) = self.memory_result_rx.try_recv() {
            if snap != self.memory {
                self.memory = snap;
                self.memory_label = format_ram_label(snap.total_mb);
            }
        }
        if self.last_memory_poll.elapsed() >= Duration::from_secs(5) {
            self.last_memory_poll = Instant::now();
            let _ = self.memory_trigger_tx.send(());
        }
        if self.last_housekeeping.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_housekeeping = Instant::now();

        let timeout = Duration::from_secs(self.config.tab_sleep_timeout_secs);
        for id in self.tabs.tabs_eligible_to_sleep(timeout) {
            self.sleep_tab(id);
        }

        if self.memory.system_available_pct < 15.0 {
            if let Some(id) = self.tabs.least_recently_active_sleepable() {
                self.sleep_tab(id);
            }
        }
    }

    pub(super) fn sync_after_cycle(&mut self, ctx: &egui::Context, new_active_id: u64) {
        let all_ids: Vec<u64> = self.tabs.tabs().iter().map(|t| t.id).collect();
        for id in all_ids {
            if id != new_active_id {
                self.drawer.cancel_upload_for(id);
                self.runtime.set_browser_visible(id, false);
            }
        }
        if self.runtime.has_browser(new_active_id) {
            self.runtime.set_browser_visible(new_active_id, true);
        }
        self.last_bounds = None;
        self.sync_active_tab_ui(ctx, new_active_id);
    }

    pub(super) fn apply_tab_actions(&mut self, ctx: &egui::Context, actions: TabActions) {
        if let Some(id) = actions.switch {
            self.switch_to_tab(ctx, id);
        }
        if let Some(id) = actions.pin {
            self.tabs.toggle_pin(id);
        }
        if let Some(id) = actions.sleep {
            self.sleep_tab(id);
        }
        if let Some(id) = actions.wake {
            // A background tab only gets a page once it is shown, so waking it
            // means switching to it (select_tab wakes it).
            if self.active_tab_id() == Some(id) {
                self.wake_tab(id);
            } else {
                self.switch_to_tab(ctx, id);
            }
        }
        if let Some(url) = actions.duplicate_url {
            self.open_new_tab(ctx, url, false);
        }
        if let Some(id) = actions.close {
            self.close_tab(ctx, id);
        }
        if actions.open_new {
            self.open_new_tab(ctx, self.config.home_url.clone(), true);
        }
    }
}
