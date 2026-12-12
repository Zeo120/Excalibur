//! Browser chrome: nav buttons, URL pill, utility buttons, sidebar and compact top bar.

use super::*;

impl ExcaliburBrowserApp {
    pub(super) fn render_nav_controls(&mut self, ui: &mut egui::Ui, snap: &ActiveUiSnapshot) {
        let sidebar_tip = if self.compact_mode {
            "Show sidebar (Ctrl+\\ or Alt+S)"
        } else {
            "Switch to compact top bar (Ctrl+\\ or Alt+S)"
        };
        if icon_button(
            ui,
            IconKind::Sidebar,
            true,
            false,
            (!self.compact_mode).then_some(theme::TEXT_PRIMARY),
        )
        .on_hover_text(sidebar_tip)
        .clicked()
        {
            self.compact_mode = !self.compact_mode;
            self.last_bounds = None;
        }

        if icon_button(ui, IconKind::Back, snap.can_back, false, None)
            .on_hover_text("Back")
            .clicked()
        {
            if let Some(id) = snap.active_id {
                self.runtime.go_back(id);
            }
        }
        if icon_button(ui, IconKind::Forward, snap.can_forward, false, None)
            .on_hover_text("Forward")
            .clicked()
        {
            if let Some(id) = snap.active_id {
                self.runtime.go_forward(id);
            }
        }
        let (reload_icon, reload_tip) = if snap.is_loading {
            (IconKind::Stop, "Stop loading")
        } else {
            (IconKind::Reload, "Reload (F5)")
        };
        if icon_button(ui, reload_icon, snap.active_id.is_some(), false, None)
            .on_hover_text(reload_tip)
            .clicked()
        {
            if let Some(id) = snap.active_id {
                if snap.is_sleeping {
                    self.wake_tab(id);
                } else if snap.is_loading {
                    self.runtime.stop_load(id);
                } else {
                    self.runtime.reload(id);
                }
            }
        }
    }

    pub(super) fn render_url_pill(
        &mut self,
        ui: &mut egui::Ui,
        pill_width: f32,
        snap: &ActiveUiSnapshot,
        actions: &mut ChromeActions,
    ) {
        let has_focus = ui.ctx().memory(|m| m.has_focus(self.omnibox_id));
        let stroke = if has_focus {
            egui::Stroke::new(1.0, theme::ACCENT)
        } else {
            egui::Stroke::new(1.0, theme::BORDER_HAIRLINE)
        };
        let pill_frame = egui::Frame::NONE
            .fill(theme::BG_PILL)
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(8, 4))
            .stroke(stroke);

        let count_width = if snap.tab_blocked > 0 {
            let digits = snap.tab_blocked.to_string().len() as f32;
            digits * 6.5 + 6.0
        } else {
            0.0
        };
        let trailing_width = 50.0 + count_width;
        let text_width = (pill_width - 16.0 - 17.0 - trailing_width).max(40.0);

        pill_frame.show(ui, |ui| {
            let content_w = (pill_width - 16.0).max(110.0);
            ui.allocate_ui_with_layout(
                egui::vec2(content_w, 22.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    let (lock_rect, lock_resp) =
                        ui.allocate_exact_size(egui::vec2(13.0, 13.0), egui::Sense::hover());
                    let (lock_color, lock_tip) = if snap.current_url.starts_with("https://") {
                        (theme::STATUS_SUCCESS, "Secure connection (HTTPS)")
                    } else if snap.current_url.starts_with("http://") {
                        (theme::STATUS_WARNING, "Not secure: this page uses HTTP")
                    } else {
                        (theme::TEXT_MUTED, "Browser page")
                    };
                    paint_icon(ui.painter(), lock_rect, IconKind::Lock, lock_color);
                    lock_resp.on_hover_text(lock_tip);

                    let mut output = egui::TextEdit::singleline(&mut self.omnibox_text)
                        .id(self.omnibox_id)
                        .desired_width(text_width)
                        .frame(egui::Frame::NONE)
                        .hint_text("Search or enter URL (Ctrl+L)")
                        .show(ui);

                    if self.focus_omnibox_next_frame || output.response.gained_focus() {
                        output.response.request_focus();
                        let char_len = self.omnibox_text.chars().count();
                        output
                            .state
                            .cursor
                            .set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(char_len),
                            )));
                        output.state.store(ui.ctx(), output.response.id);
                        self.focus_omnibox_next_frame = false;
                    }

                    actions.omnibox_focused = output.response.has_focus();
                    if output.response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        output.response.surrender_focus();
                        self.omnibox_text = snap.current_url.clone();
                        actions.omnibox_focused = false;
                    }
                    if output.response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        actions.submit_navigation = true;
                    }

                    let shield_tint = if self.config.ad_block_enabled {
                        theme::STATUS_SUCCESS
                    } else {
                        theme::TEXT_MUTED
                    };
                    if icon_button_sized(ui, IconKind::Shield, 20.0, true, false, Some(shield_tint))
                        .on_hover_text(format!(
                            "Tracker blocker: {} ({} blocked on tab, {} total)",
                            if self.config.ad_block_enabled {
                                "ON"
                            } else {
                                "OFF"
                            },
                            snap.tab_blocked,
                            self.tabs.total_blocked_count()
                        ))
                        .clicked()
                    {
                        actions.toggle_blocker = true;
                    }

                    if snap.tab_blocked > 0 {
                        ui.label(
                            egui::RichText::new(format!("{}", snap.tab_blocked))
                                .monospace()
                                .size(10.5)
                                .color(theme::STATUS_SUCCESS),
                        );
                    }

                    let (star_icon, star_tint) = if snap.is_bookmarked {
                        (IconKind::StarFilled, Some(theme::STATUS_WARNING))
                    } else {
                        (IconKind::StarOutline, None)
                    };
                    if icon_button_sized(
                        ui,
                        star_icon,
                        20.0,
                        snap.active_id.is_some(),
                        false,
                        star_tint,
                    )
                    .on_hover_text("Bookmark (Ctrl+D)")
                    .clicked()
                    {
                        actions.toggle_bookmark = true;
                    }
                },
            );
        });
    }

    pub(super) fn render_utility_controls(
        &mut self,
        ui: &mut egui::Ui,
        snap: &ActiveUiSnapshot,
        actions: &mut ChromeActions,
    ) {
        let ram_color = if self.memory.total_mb >= 700.0 {
            theme::STATUS_DANGER
        } else if self.memory.total_mb >= 350.0 {
            theme::STATUS_WARNING
        } else {
            theme::STATUS_SUCCESS
        };

        let (dot_rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 14.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(dot_rect.center(), 3.0, ram_color);

        ui.add(
            egui::Label::new(
                egui::RichText::new(format!("{:.0} MB", self.memory.total_mb))
                    .monospace()
                    .size(11.0)
                    .color(theme::TEXT_SECONDARY),
            )
            .selectable(false),
        )
        .on_hover_text(format!(
            "Host: {:.1} MB\nChromium ({} procs): {:.1} MB\nSleeping tabs: {}",
            self.memory.host_mb,
            self.memory.child_process_count,
            self.memory.chromium_mb,
            snap.sleeping_count
        ));

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;

            if icon_button(
                ui,
                IconKind::Settings,
                true,
                self.drawer.active == Some(ActiveDrawer::Settings),
                None,
            )
            .on_hover_text("Settings")
            .clicked()
            {
                self.drawer
                    .toggle(ActiveDrawer::Settings, &self.storage, &self.config);
            }
            if icon_button(
                ui,
                IconKind::History,
                true,
                self.drawer.active == Some(ActiveDrawer::History),
                None,
            )
            .on_hover_text("History (Ctrl+H)")
            .clicked()
            {
                self.drawer
                    .toggle(ActiveDrawer::History, &self.storage, &self.config);
            }
            if icon_button(
                ui,
                IconKind::Bookmarks,
                true,
                self.drawer.active == Some(ActiveDrawer::Bookmarks),
                None,
            )
            .on_hover_text("Bookmarks (Ctrl+B)")
            .clicked()
            {
                self.drawer
                    .toggle(ActiveDrawer::Bookmarks, &self.storage, &self.config);
            }
            if icon_button(
                ui,
                IconKind::Sleep,
                snap.idle_sleepable_count > 0,
                false,
                (snap.idle_sleepable_count > 0).then_some(theme::STATUS_WARNING),
            )
            .on_hover_text(format!("Sleep {} idle tabs", snap.idle_sleepable_count))
            .clicked()
            {
                actions.trigger_sleep_idle = true;
            }
        });
    }

    pub(super) fn show_sidebar(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        snap: &ActiveUiSnapshot,
        chrome: &mut ChromeActions,
    ) {
        let mut tab_actions = TabActions::default();
        let sidebar_frame = egui::Frame::NONE
            .fill(theme::BG_SHELL)
            .inner_margin(egui::Margin::symmetric(10, 10));

        egui::Panel::left("excalibur_sidebar")
            .exact_size(240.0)
            .show_separator_line(false)
            .frame(sidebar_frame)
            .show(ui, |ui| {
                let inner_w = ui.available_width();

                // Navigation controls row
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    self.render_nav_controls(ui, snap);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(ui, IconKind::Plus, true, false, None)
                            .on_hover_text("New tab (Ctrl+T)")
                            .clicked()
                        {
                            tab_actions.open_new = true;
                        }
                    });
                });

                ui.add_space(8.0);

                // Integrated Zen URL pill
                self.render_url_pill(ui, inner_w, snap, chrome);

                ui.add_space(8.0);
                paint_hairline_rule(ui, inner_w);
                ui.add_space(6.0);

                // Pinned tabs compact tiles (if any)
                let has_pinned = self.tabs.tabs().iter().any(|t| t.pinned);
                if has_pinned {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                        for tab in self.tabs.tabs().iter().filter(|t| t.pinned) {
                            let is_active = Some(tab.id) == snap.active_id;
                            let favicon = self.favicons.get(&tab.id);
                            render_pinned_tile(ui, tab, favicon, is_active, &mut tab_actions);
                        }
                    });
                    ui.add_space(6.0);
                    paint_hairline_rule(ui, inner_w);
                    ui.add_space(6.0);
                }

                // Vertical tab list
                let footer_reserve = 46.0;
                let list_height = (ui.available_height() - footer_reserve).max(80.0);

                ui.allocate_ui(egui::vec2(inner_w, list_height), |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("zen_vertical_tabs")
                        .max_height(list_height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            for tab in self.tabs.tabs().iter().filter(|t| !t.pinned) {
                                let is_active = Some(tab.id) == snap.active_id;
                                let favicon = self.favicons.get(&tab.id);
                                render_vertical_tab_row(
                                    ui,
                                    tab,
                                    favicon,
                                    is_active,
                                    &mut tab_actions,
                                );
                            }

                            ui.add_space(4.0);
                            if render_new_tab_row(ui) {
                                tab_actions.open_new = true;
                            }
                        });
                });

                // Quiet bottom utility footer
                paint_hairline_rule(ui, inner_w);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.set_height(26.0);
                    self.render_utility_controls(ui, snap, chrome);
                });
            });

        self.apply_tab_actions(ctx, tab_actions);
    }

    pub(super) fn show_compact_top_bar(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        snap: &ActiveUiSnapshot,
        chrome: &mut ChromeActions,
    ) {
        let mut tab_actions = TabActions::default();
        let top_frame = egui::Frame::NONE
            .fill(theme::BG_SHELL)
            .inner_margin(egui::Margin::symmetric(8, 6));

        egui::Panel::top("excalibur_compact_bar")
            .exact_size(42.0)
            .show_separator_line(false)
            .frame(top_frame)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    self.render_nav_controls(ui, snap);

                    ui.add_space(2.0);

                    let total_w = ui.available_width();
                    let pill_w = (total_w * 0.28).clamp(200.0, 320.0);
                    self.render_url_pill(ui, pill_w, snap, chrome);

                    ui.add_space(4.0);

                    let right_reserve = 200.0;
                    let tabs_width = (ui.available_width() - right_reserve).max(100.0);

                    ui.allocate_ui(egui::vec2(tabs_width, 28.0), |ui| {
                        egui::ScrollArea::horizontal()
                            .id_salt("compact_tab_scroll")
                            .show(ui, |ui| {
                                ui.horizontal_centered(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    for tab in self.tabs.tabs() {
                                        let is_active = Some(tab.id) == snap.active_id;
                                        let favicon = self.favicons.get(&tab.id);
                                        render_compact_tab_pill(
                                            ui,
                                            tab,
                                            favicon,
                                            is_active,
                                            &mut tab_actions,
                                        );
                                    }
                                    if icon_button(ui, IconKind::Plus, true, false, None)
                                        .on_hover_text("New tab (Ctrl+T)")
                                        .clicked()
                                    {
                                        tab_actions.open_new = true;
                                    }
                                });
                            });
                    });

                    self.render_utility_controls(ui, snap, chrome);
                });
            });

        self.apply_tab_actions(ctx, tab_actions);
    }
}
