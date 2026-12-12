//! Applies events coming from CEF (titles, URLs, favicons, loading state, popups, shortcuts) to UI state.

use super::*;

impl ExcaliburBrowserApp {
    pub(super) fn process_cef_events(&mut self, ctx: &egui::Context) {
        for event in self.runtime.poll_events() {
            let active_id = self.active_tab_id();
            let omnibox_focused =
                ctx.memory(|m| m.has_focus(self.omnibox_id)) || self.focus_omnibox_next_frame;
            match event {
                CefEvent::ContextInitialized => {
                    ctx.request_repaint();
                }
                CefEvent::BrowserCreated { tab_id } => {
                    let should_close = self.tabs.tab(tab_id).is_none_or(|t| t.is_sleeping);
                    if should_close {
                        self.runtime.close_browser(tab_id);
                        continue;
                    }
                    if let Some(tab) = self.tabs.tab_mut(tab_id) {
                        tab.browser_created = true;
                    }
                    if Some(tab_id) == active_id {
                        self.last_bounds = None;
                        if omnibox_focused {
                            self.focus_host_next_frame = true;
                        }
                    } else {
                        self.runtime.set_browser_visible(tab_id, false);
                    }
                    ctx.request_repaint();
                }
                CefEvent::TitleChanged { tab_id, title } => {
                    if let Some(tab) = self.tabs.tab_mut(tab_id) {
                        tab.title = title.clone();
                    }
                    if Some(tab_id) == active_id {
                        self.update_window_title(ctx, &title);
                    }
                    ctx.request_repaint();
                }
                CefEvent::FaviconUpdated {
                    tab_id,
                    width,
                    height,
                    rgba,
                } => {
                    if self.tabs.tab(tab_id).is_some()
                        && width > 0
                        && height > 0
                        && rgba.len() == width.saturating_mul(height).saturating_mul(4)
                    {
                        let image =
                            egui::ColorImage::from_rgba_unmultiplied([width, height], &rgba);
                        let tex = ctx.load_texture(
                            format!("excalibur_favicon_{tab_id}"),
                            image,
                            egui::TextureOptions::LINEAR,
                        );
                        self.favicons.insert(tab_id, tex);
                        ctx.request_repaint();
                    }
                }
                CefEvent::AddressChanged { tab_id, url } => {
                    let host_changed = self
                        .tabs
                        .tab(tab_id)
                        .is_some_and(|t| domain_label(&t.url, "") != domain_label(&url, ""));
                    if host_changed {
                        self.favicons.remove(&tab_id);
                    }
                    if let Some(tab) = self.tabs.tab_mut(tab_id) {
                        tab.url = url.clone();
                    }
                    if Some(tab_id) == active_id && !omnibox_focused {
                        self.omnibox_text = url;
                    }
                    ctx.request_repaint();
                }
                CefEvent::LoadingStateChanged {
                    tab_id,
                    is_loading,
                    can_go_back,
                    can_go_forward,
                } => {
                    let finished_loading = self
                        .tabs
                        .tab(tab_id)
                        .is_some_and(|t| t.is_loading && !is_loading);

                    if let Some(tab) = self.tabs.tab_mut(tab_id) {
                        tab.is_loading = is_loading;
                        tab.can_go_back = can_go_back;
                        tab.can_go_forward = can_go_forward;
                    }

                    if finished_loading {
                        if let Some(tab) = self.tabs.tab(tab_id) {
                            let _ = self.storage.record_history(&tab.url, &tab.title);
                            if self.drawer.active == Some(ActiveDrawer::History) {
                                self.drawer.refresh(&self.storage, &self.config);
                            }
                        }
                    }
                    ctx.request_repaint();
                }
                CefEvent::RequestBlocked { tab_id, .. } => {
                    self.tabs.increment_blocked(tab_id);
                    ctx.request_repaint();
                }
                CefEvent::OpenPopup { url } => {
                    self.open_new_tab(ctx, url, false);
                    ctx.request_repaint();
                }
                CefEvent::Shortcut(shortcut) => {
                    self.execute_shortcut(ctx, shortcut);
                    ctx.request_repaint();
                }
                CefEvent::BrowserClosed { tab_id } => {
                    self.runtime.prune_closed(tab_id);
                    ctx.request_repaint();
                }
            }
        }
    }
}
