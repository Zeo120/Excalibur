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
            }
            BrowserShortcut::ToggleSidebar => {
                self.compact_mode = !self.compact_mode;
                self.last_bounds = None;
            }
            BrowserShortcut::ToggleBookmark => {
                self.toggle_bookmark_active();
            }
            BrowserShortcut::ToggleBookmarksDrawer => {
                self.drawer
                    .toggle(ActiveDrawer::Bookmarks, &self.storage, &self.config);
                if self.drawer.active.is_some() {
                    self.focus_host_next_frame = true;
                }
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
        }
    }

    pub(super) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let (
            ctrl_t,
            ctrl_w,
            ctrl_l,
            ctrl_backslash,
            alt_s,
            ctrl_d,
            ctrl_b,
            ctrl_h,
            reload_key,
            tab_fwd,
            tab_bwd,
        ) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            let shift = i.modifiers.shift;
            let alt_only = i.modifiers.alt && !cmd && !shift;
            (
                cmd && !shift && i.key_pressed(egui::Key::T),
                cmd && !shift && i.key_pressed(egui::Key::W),
                cmd && !shift && i.key_pressed(egui::Key::L),
                cmd && !shift && i.key_pressed(egui::Key::Backslash),
                alt_only && i.key_pressed(egui::Key::S),
                cmd && !shift && i.key_pressed(egui::Key::D),
                cmd && !shift && i.key_pressed(egui::Key::B),
                cmd && !shift && i.key_pressed(egui::Key::H),
                i.key_pressed(egui::Key::F5) || (cmd && i.key_pressed(egui::Key::R)),
                cmd && !shift && i.key_pressed(egui::Key::Tab),
                cmd && shift && i.key_pressed(egui::Key::Tab),
            )
        });

        if ctrl_t {
            self.execute_shortcut(ctx, BrowserShortcut::NewTab);
        }
        if ctrl_w {
            self.execute_shortcut(ctx, BrowserShortcut::CloseTab);
        }
        if tab_fwd {
            self.execute_shortcut(ctx, BrowserShortcut::NextTab);
        } else if tab_bwd {
            self.execute_shortcut(ctx, BrowserShortcut::PrevTab);
        }
        if ctrl_l {
            self.execute_shortcut(ctx, BrowserShortcut::FocusOmnibox);
        }
        if ctrl_backslash || alt_s {
            self.execute_shortcut(ctx, BrowserShortcut::ToggleSidebar);
        }
        if ctrl_d {
            self.execute_shortcut(ctx, BrowserShortcut::ToggleBookmark);
        }
        if ctrl_b {
            self.execute_shortcut(ctx, BrowserShortcut::ToggleBookmarksDrawer);
        }
        if ctrl_h {
            self.execute_shortcut(ctx, BrowserShortcut::ToggleHistoryDrawer);
        }
        if reload_key {
            self.execute_shortcut(ctx, BrowserShortcut::Reload);
        }
    }
}
