//! Keyboard shortcuts, both from the egui window and forwarded from CEF.

use super::*;

impl ExcaliburBrowserApp {
    pub(super) fn execute_shortcut(&mut self, ctx: &egui::Context, shortcut: BrowserShortcut) {
        match shortcut {
            BrowserShortcut::NewTab => {
                self.open_new_tab(ctx, self.config.home_url.clone(), true);
            }
            BrowserShortcut::CloseTab => {
                if let Some(active) = self.tabs.active_tab() {
                    if !active.pinned {
                        let id = active.id;
                        self.close_tab(ctx, id);
                    }
                }
            }
            BrowserShortcut::NextTab => {
                if let Some(next_id) = self.tabs.cycle_tab(true) {
                    self.sync_after_cycle(ctx, next_id);
                }
            }
            BrowserShortcut::PrevTab => {
                if let Some(prev_id) = self.tabs.cycle_tab(false) {
                    self.sync_after_cycle(ctx, prev_id);
                }
            }
            BrowserShortcut::FocusOmnibox => {
                self.focus_omnibox_next_frame = true;
                self.focus_host_next_frame = true;
                self.omnibox_wants_focus = true;
            }
            BrowserShortcut::ToggleSidebar => {
                self.strip = self.strip.cycle();
                self.last_bounds = None;
            }
            BrowserShortcut::ToggleHistoryDrawer => {
                self.drawer
                    .toggle(ActiveDrawer::History, &self.storage, &self.config);
                if self.drawer.active.is_some() {
                    self.focus_host_next_frame = true;
                }
            }
            BrowserShortcut::Reload => {
                if let Some(active_id) = self.active_tab_id() {
                    if self.tabs.tab(active_id).is_some_and(|t| t.is_sleeping) {
                        self.wake_tab(active_id);
                    } else {
                        self.runtime.reload(active_id);
                    }
                }
            }
            BrowserShortcut::GoToTab(n) => {
                let target = {
                    let tabs = self.tabs.tabs();
                    if n >= 9 {
                        tabs.last().map(|t| t.id)
                    } else {
                        tabs.get(usize::from(n.saturating_sub(1))).map(|t| t.id)
                    }
                };
                if let Some(id) = target {
                    if self.active_tab_id() != Some(id) {
                        self.switch_to_tab(ctx, id);
                    }
                }
            }
            BrowserShortcut::Back => {
                if let Some(id) = self.active_tab_id() {
                    self.runtime.go_back(id);
                }
            }
            BrowserShortcut::Forward => {
                if let Some(id) = self.active_tab_id() {
                    self.runtime.go_forward(id);
                }
            }
            BrowserShortcut::ReopenClosedTab => {
                if let Some(url) = self.closed.pop_back() {
                    self.open_new_tab(ctx, url, false);
                }
            }
        }
    }

    pub(super) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let mut shortcuts = Vec::new();
        ctx.input(|i| {
            let cmd = i.modifiers.command;
            let shift = i.modifiers.shift;
            let plain_cmd = cmd && !shift && !i.modifiers.alt;
            let alt_only = i.modifiers.alt && !cmd && !shift;

            if plain_cmd && i.key_pressed(egui::Key::T) {
                shortcuts.push(BrowserShortcut::NewTab);
            }
            if plain_cmd && i.key_pressed(egui::Key::W) {
                shortcuts.push(BrowserShortcut::CloseTab);
            }
            if plain_cmd && i.key_pressed(egui::Key::L) {
                shortcuts.push(BrowserShortcut::FocusOmnibox);
            }
            if plain_cmd && i.key_pressed(egui::Key::Backslash) {
                shortcuts.push(BrowserShortcut::ToggleSidebar);
            }
            if alt_only && i.key_pressed(egui::Key::S) {
                shortcuts.push(BrowserShortcut::ToggleSidebar);
            }
            if plain_cmd && i.key_pressed(egui::Key::H) {
                shortcuts.push(BrowserShortcut::ToggleHistoryDrawer);
            }
            if i.key_pressed(egui::Key::F5) || (cmd && i.key_pressed(egui::Key::R)) {
                shortcuts.push(BrowserShortcut::Reload);
            }
            if plain_cmd && i.key_pressed(egui::Key::Tab) {
                shortcuts.push(BrowserShortcut::NextTab);
            } else if cmd && shift && i.key_pressed(egui::Key::Tab) {
                shortcuts.push(BrowserShortcut::PrevTab);
            }
            if cmd && shift && i.key_pressed(egui::Key::T) {
                shortcuts.push(BrowserShortcut::ReopenClosedTab);
            }
            if alt_only && i.key_pressed(egui::Key::ArrowLeft) {
                shortcuts.push(BrowserShortcut::Back);
            }
            if alt_only && i.key_pressed(egui::Key::ArrowRight) {
                shortcuts.push(BrowserShortcut::Forward);
            }

            let number_keys = [
                egui::Key::Num1,
                egui::Key::Num2,
                egui::Key::Num3,
                egui::Key::Num4,
                egui::Key::Num5,
                egui::Key::Num6,
                egui::Key::Num7,
                egui::Key::Num8,
                egui::Key::Num9,
            ];
            for (index, key) in number_keys.into_iter().enumerate() {
                if plain_cmd && i.key_pressed(key) {
                    shortcuts.push(BrowserShortcut::GoToTab((index + 1) as u8));
                }
            }
        });

        for shortcut in shortcuts {
            self.execute_shortcut(ctx, shortcut);
        }
    }
}
