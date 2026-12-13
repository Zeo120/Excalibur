//! Browser chrome: one-row toolbar (nav, URL pill, utilities) and the tab strip.

use super::*;

impl ExcaliburBrowserApp {
    pub(super) fn render_nav_controls(&mut self, ui: &mut egui::Ui, snap: &ActiveUiSnapshot) {
        let sidebar_tip = match self.strip {
            StripMode::Hidden => "Show tabs (Ctrl+\\ or Alt+S)",
            StripMode::Icons => "Show tab labels (Ctrl+\\ or Alt+S)",
            StripMode::Labels => "Hide tabs (Ctrl+\\ or Alt+S)",
        };
        ui.spacing_mut().item_spacing.x = 2.0;

        let resp = icon_button_sized(ui, IconKind::Sidebar, 32.0, true, false, None);
        self.hint(&resp, sidebar_tip);
        if resp.clicked() {
            self.strip = self.strip.cycle();
            self.last_bounds = None;
        }

        let unavailable = theme::TEXT_MUTED.gamma_multiply(0.5);
        let back_tint = (!snap.can_back).then_some(unavailable);
        let resp = icon_button_sized(ui, IconKind::Back, 32.0, snap.can_back, false, back_tint);
        self.hint(&resp, "Back (Alt+Left)");
        if resp.clicked() {
            if let Some(id) = snap.active_id {
                self.runtime.go_back(id);
            }
        }

        let forward_tint = (!snap.can_forward).then_some(unavailable);
        let resp = icon_button_sized(
            ui,
            IconKind::Forward,
            32.0,
            snap.can_forward,
            false,
            forward_tint,
        );
        self.hint(&resp, "Forward (Alt+Right)");
        if resp.clicked() {
            if let Some(id) = snap.active_id {
                self.runtime.go_forward(id);
            }
        }

        let (reload_icon, reload_tip) = if snap.is_loading {
            (IconKind::Stop, "Stop loading")
        } else {
            (IconKind::Reload, "Reload (F5)")
        };
        let resp = icon_button_sized(ui, reload_icon, 32.0, snap.active_id.is_some(), false, None);
        self.hint(&resp, reload_tip);
        if resp.clicked() {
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

    pub(super) fn render_url_field(
        &mut self,
        ui: &mut egui::Ui,
        field_width: f32,
        snap: &ActiveUiSnapshot,
        actions: &mut ChromeActions,
    ) -> Option<egui::Rect> {
        let has_focus = ui.ctx().memory(|m| m.has_focus(self.omnibox_id));
        let editing = has_focus || self.focus_omnibox_next_frame;
        let (is_https, is_http) = self.tabs.active_tab().map_or((false, false), |tab| {
            (
                tab.url.starts_with("https://"),
                tab.url.starts_with("http://"),
            )
        });
        let field_rect = egui::Rect::from_min_size(
            ui.next_widget_position(),
            egui::vec2(field_width, ui.available_height()),
        );
        let hovered = !has_focus && ui.rect_contains_pointer(field_rect);
        let fill = if has_focus {
            theme::BG_PILL
        } else if hovered {
            theme::BG_PILL.gamma_multiply(0.6)
        } else {
            egui::Color32::TRANSPARENT
        };
        let stroke = if has_focus {
            egui::Stroke::new(1.0, theme::BORDER_HAIRLINE)
        } else {
            egui::Stroke::NONE
        };
        let field_frame = egui::Frame::NONE
            .fill(fill)
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(8, 4))
            .stroke(stroke);

        let count_width = if snap.tab_blocked > 0 {
            let digits = snap.tab_blocked.to_string().len() as f32;
            digits * 6.5 + 4.0
        } else {
            0.0
        };
        // Fixed widths inside the field: 13 pt lock + 4 pt gaps + 20 pt shield, plus the blocked
        // count and its gap. The text takes the rest so the shield never spills past the frame.
        let fixed_width = 41.0 + count_width;
        let text_width = (field_width - 16.0 - fixed_width).max(40.0);

        let mut text_rect = None;
        field_frame.show(ui, |ui| {
            let content_w = (field_width - 16.0).max(110.0);
            ui.allocate_ui_with_layout(
                egui::vec2(content_w, 22.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    let (lock_rect, lock_resp) =
                        ui.allocate_exact_size(egui::vec2(13.0, 13.0), egui::Sense::hover());
                    let lock_tip = if is_https {
                        "Secure connection (HTTPS)"
                    } else if is_http {
                        "Not secure: this page uses HTTP"
                    } else {
                        "Browser page"
                    };
                    paint_icon(ui.painter(), lock_rect, IconKind::Lock, theme::TEXT_MUTED);
                    self.hint(&lock_resp, lock_tip);

                    if editing {
                        let mut output = egui::TextEdit::singleline(&mut self.omnibox_text)
                            .id(self.omnibox_id)
                            .desired_width(text_width)
                            .frame(egui::Frame::NONE)
                            .hint_text("Search or enter address")
                            .show(ui);
                        text_rect = Some(output.response.rect);

                        if self.focus_omnibox_next_frame || output.response.gained_focus() {
                            output.response.request_focus();
                            let char_len = self.omnibox_text.chars().count();
                            output.state.cursor.set_char_range(Some(
                                egui::text::CCursorRange::two(
                                    egui::text::CCursor::new(0),
                                    egui::text::CCursor::new(char_len),
                                ),
                            ));
                            output.state.store(ui.ctx(), output.response.id);
                            self.focus_omnibox_next_frame = false;
                        }
                        if output.response.gained_focus() || output.response.clicked() {
                            self.omnibox_wants_focus = true;
                        }

                        if output.response.has_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Escape))
                        {
                            output.response.surrender_focus();
                            self.omnibox_text = self
                                .tabs
                                .active_tab()
                                .map_or_else(String::new, |t| t.url.clone());
                            self.omnibox_wants_focus = false;
                        }
                        if output.response.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        {
                            actions.submit_navigation = true;
                            self.omnibox_wants_focus = false;
                        }
                        if ui.input(|i| i.pointer.any_pressed())
                            && ui
                                .input(|i| i.pointer.interact_pos())
                                .is_some_and(|pos| !output.response.rect.contains(pos))
                        {
                            self.omnibox_wants_focus = false;
                        }
                    } else {
                        // Minimal URL: host in primary, the rest of the path in muted when it fits.
                        let url = self.tabs.active_tab().map_or("", |t| t.url.as_str());
                        let resp = render_page_url(ui, text_width, url);
                        text_rect = Some(resp.rect);
                        if resp.clicked() {
                            self.focus_omnibox_next_frame = true;
                            self.omnibox_wants_focus = true;
                        }
                    }

                    let shield_tint = if snap.tab_blocked > 0 {
                        theme::STATUS_SUCCESS
                    } else {
                        theme::TEXT_MUTED
                    };
                    let shield = icon_button_sized(
                        ui,
                        IconKind::Shield,
                        20.0,
                        true,
                        false,
                        Some(shield_tint),
                    );
                    self.hint(
                        &shield,
                        format!(
                            "Tracker blocker: {} ({} blocked on tab, {} total)",
                            if self.config.ad_block_enabled {
                                "ON"
                            } else {
                                "OFF"
                            },
                            snap.tab_blocked,
                            self.tabs.total_blocked_count()
                        ),
                    );
                    if shield.clicked() {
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
                },
            );
        });
        text_rect
    }

    /// Right end of the toolbar: memory readout and "sleep idle tabs".
    pub(super) fn render_utility_controls(
        &mut self,
        ui: &mut egui::Ui,
        snap: &ActiveUiSnapshot,
        actions: &mut ChromeActions,
        toolbar_w: f32,
    ) {
        if toolbar_w >= 560.0 {
            let resp = icon_button(
                ui,
                IconKind::Sleep,
                snap.idle_sleepable_count > 0,
                false,
                None,
            );
            self.hint(
                &resp,
                format!("Sleep {} idle tabs", snap.idle_sleepable_count),
            );
            if resp.clicked() {
                actions.trigger_sleep_idle = true;
            }
        }

        let ram_color = theme::TEXT_MUTED;

        if !self.runtime.is_sandboxed() {
            let resp = ui.add(
                egui::Label::new(
                    egui::RichText::new("UNSANDBOXED")
                        .monospace()
                        .size(11.0)
                        .strong()
                        .color(theme::STATUS_DANGER),
                )
                .selectable(false),
            );
            self.hint(
                &resp,
                "Chromium's sandbox could not start, so a hacked page could reach your files. \
                 Allow unprivileged user namespaces to fix it.",
            );
        }

        if toolbar_w >= 760.0 {
            let resp = ui.add(
                egui::Label::new(
                    egui::RichText::new(self.memory_label.as_str())
                        .monospace()
                        .size(11.0)
                        .color(ram_color),
                )
                .selectable(false),
            );
            if resp.hovered() {
                self.status_hint = Some(format!(
                    "Host: {:.1} MB | Chromium ({} procs): {:.1} MB | Sleeping tabs: {}",
                    self.memory.host_mb,
                    self.memory.child_process_count,
                    self.memory.chromium_mb,
                    snap.sleeping_count
                ));
            }
        } else {
            let (dot_rect, resp) = ui.allocate_exact_size(
                egui::vec2(theme::MEMORY_DOT, theme::MEMORY_DOT),
                egui::Sense::hover(),
            );
            ui.painter()
                .circle_filled(dot_rect.center(), theme::MEMORY_DOT / 2.0, ram_color);
            if resp.hovered() {
                self.status_hint = Some(format!(
                    "Host: {:.1} MB | Chromium ({} procs): {:.1} MB | Sleeping tabs: {}",
                    self.memory.host_mb,
                    self.memory.child_process_count,
                    self.memory.chromium_mb,
                    snap.sleeping_count
                ));
            }
        }
    }

    /// Minimise, maximise/restore, close at the far right of the toolbar.
    fn render_window_controls(&mut self, ui: &mut egui::Ui) {
        let maximized = ui.input(|i| i.viewport().maximized).unwrap_or(false);

        if window_button(ui, IconKind::Close, true).clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let maximize_icon = if maximized {
            IconKind::Restore
        } else {
            IconKind::Maximize
        };
        if window_button(ui, maximize_icon, false).clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
        if window_button(ui, IconKind::Minimize, false).clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
    }

    /// Single 40 pt row: nav group, left-aligned URL field, then utilities and window buttons.
    pub(super) fn show_toolbar(
        &mut self,
        ui: &mut egui::Ui,
        snap: &ActiveUiSnapshot,
        chrome: &mut ChromeActions,
    ) -> Option<egui::Rect> {
        let frame = egui::Frame::NONE
            .fill(theme::BG_SHELL)
            .inner_margin(egui::Margin::symmetric(8, 4));

        let toolbar_w = ui.ctx().content_rect().width();
        let mut pill_text_rect = None;
        let panel = egui::Panel::top("excalibur_toolbar")
            .exact_size(theme::TOOLBAR_H)
            .show_separator_line(false)
            .frame(frame)
            .show(ui, |ui| {
                // The empty part of the row drags the window; widgets drawn after it win clicks.
                let drag = ui.interact(
                    ui.max_rect(),
                    ui.scope_id().with("toolbar_drag"),
                    egui::Sense::click_and_drag(),
                );
                if drag.drag_started_by(egui::PointerButton::Primary) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag.double_clicked() {
                    let maximized = ui.input(|i| i.viewport().maximized).unwrap_or(false);
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                }

                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    self.render_nav_controls(ui, snap);
                    ui.add_space(24.0);

                    let utility_w = if toolbar_w >= 760.0 {
                        150.0
                    } else if toolbar_w >= 560.0 {
                        40.0
                    } else {
                        0.0
                    };
                    let window_buttons_w = 3.0 * 32.0 + 4.0;
                    let field_w = (ui.available_width() - window_buttons_w - utility_w - 16.0)
                        .clamp(80.0, theme::URL_BAR_MAX_W);
                    pill_text_rect = self.render_url_field(ui, field_w, snap, chrome);

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        self.render_window_controls(ui);
                        ui.add_space(6.0);
                        self.render_utility_controls(ui, snap, chrome, toolbar_w);
                    });
                });
            });

        if snap.is_loading && snap.load_progress > 0.0 {
            let rect = panel.response.rect;
            let width = rect.width() * snap.load_progress.clamp(0.0, 1.0);
            let line = egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.bottom() - theme::PROGRESS_LINE_H),
                egui::vec2(width, theme::PROGRESS_LINE_H),
            );
            ui.painter()
                .rect_filled(line, egui::CornerRadius::ZERO, theme::ACCENT);
        }
        pill_text_rect
    }

    /// The tab strip: icon or label rows, a pinned divider, and pinned footer buttons.
    pub(super) fn show_tab_strip(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        snap: &ActiveUiSnapshot,
    ) {
        let mode = self.effective_strip(ctx);
        let with_label = mode == StripMode::Labels;
        let strip_w = if with_label {
            theme::STRIP_LABELS_W
        } else {
            theme::STRIP_ICONS_W
        };
        let mut tab_actions = TabActions::default();
        let mut hover_hint = None;
        let frame = egui::Frame::NONE
            .fill(theme::BG_SHELL)
            .inner_margin(egui::Margin::symmetric(8, 6));

        egui::Panel::left("excalibur_tab_strip")
            .exact_size(strip_w)
            .show_separator_line(false)
            .frame(frame)
            .show(ui, |ui| {
                let footer_h = 72.0;
                let list_h = (ui.available_height() - footer_h).max(40.0);
                ui.allocate_ui(egui::vec2(ui.available_width(), list_h), |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("excalibur_tab_icons")
                        .max_height(list_h)
                        .auto_shrink([false, false])
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            let layout = if with_label {
                                egui::Layout::top_down(egui::Align::Min)
                            } else {
                                egui::Layout::top_down(egui::Align::Center)
                            };
                            ui.with_layout(layout, |ui| {
                                let row_w = if with_label {
                                    ui.available_width()
                                } else {
                                    theme::TAB_ROW_H
                                };
                                let tabs = self.tabs.tabs();
                                let pinned_count = tabs.iter().take_while(|t| t.pinned).count();
                                for (index, tab) in tabs.iter().enumerate() {
                                    if index == pinned_count
                                        && pinned_count > 0
                                        && pinned_count < tabs.len()
                                    {
                                        ui.add_space(6.0);
                                        let (line_rect, _) = ui.allocate_exact_size(
                                            egui::vec2(row_w, 1.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().hline(
                                            line_rect.x_range(),
                                            line_rect.center().y,
                                            egui::Stroke::new(1.0, theme::BORDER_HAIRLINE),
                                        );
                                        ui.add_space(6.0);
                                    }
                                    let is_active = Some(tab.id) == snap.active_id;
                                    let favicon = self.favicons.get(&tab.id);
                                    if let Some(hint) = render_tab_row(
                                        ui,
                                        tab,
                                        favicon,
                                        is_active,
                                        row_w,
                                        with_label,
                                        &mut tab_actions,
                                    ) {
                                        hover_hint = Some(hint);
                                    }
                                }
                                ui.add_space(6.0);
                                let plus =
                                    icon_button_sized(ui, IconKind::Plus, 32.0, true, false, None);
                                if plus.hovered() {
                                    hover_hint = Some("New tab (Ctrl+T)".to_owned());
                                }
                                if plus.clicked() {
                                    tab_actions.open_new = true;
                                }
                            });
                        });
                });

                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let settings = icon_button_sized(
                        ui,
                        IconKind::Settings,
                        30.0,
                        true,
                        self.drawer.active == Some(ActiveDrawer::Settings),
                        None,
                    );
                    self.hint(&settings, "Settings");
                    if settings.clicked() {
                        self.drawer
                            .toggle(ActiveDrawer::Settings, &self.storage, &self.config);
                    }
                    let history = icon_button_sized(
                        ui,
                        IconKind::History,
                        30.0,
                        true,
                        self.drawer.active == Some(ActiveDrawer::History),
                        None,
                    );
                    self.hint(&history, "History (Ctrl+H)");
                    if history.clicked() {
                        self.drawer
                            .toggle(ActiveDrawer::History, &self.storage, &self.config);
                    }
                });
            });

        if let Some(hint) = hover_hint {
            self.status_hint = Some(hint);
        }
        self.apply_tab_actions(ctx, tab_actions);
    }
}

/// 32x28 window button with a 12 pt line icon.
fn window_button(ui: &mut egui::Ui, kind: IconKind, close: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(32.0, 28.0), egui::Sense::click());
    let hovered = resp.hovered();
    let bg = if hovered {
        if close {
            theme::STATUS_DANGER
        } else {
            theme::BG_HOVER
        }
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(6), bg);
    let color = if hovered {
        egui::Color32::WHITE
    } else {
        theme::TEXT_MUTED
    };
    let icon_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(12.0, 12.0));
    paint_icon(ui.painter(), icon_rect, kind, color);
    resp
}

fn split_url_for_display(url: &str) -> (&str, &str) {
    let without_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let without_www = without_scheme
        .strip_prefix("www.")
        .unwrap_or(without_scheme);
    let split = without_www
        .find(['/', '?', '#'])
        .unwrap_or(without_www.len());
    without_www.split_at(split)
}

/// Draws the unfocused omnibox text: host in primary, remainder in muted when it fits.
fn render_page_url(ui: &mut egui::Ui, width: f32, url: &str) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(width.max(1.0), 20.0), egui::Sense::click());
    let font = egui::TextStyle::Body.resolve(ui.style());
    let (host, rest) = split_url_for_display(url);
    let painter = ui.painter().with_clip_rect(rect);
    let host_galley = painter.layout_no_wrap(host.to_owned(), font.clone(), theme::TEXT_PRIMARY);
    let top = rect.center().y - host_galley.size().y / 2.0;
    let pos = egui::pos2(rect.left(), top);
    let host_w = host_galley.size().x;
    painter.galley(pos, host_galley, theme::TEXT_PRIMARY);
    if !rest.is_empty() {
        let rest_galley = painter.layout_no_wrap(rest.to_owned(), font, theme::TEXT_MUTED);
        if pos.x + host_w + rest_galley.size().x <= rect.right() {
            painter.galley(
                egui::pos2(pos.x + host_w, pos.y),
                rest_galley,
                theme::TEXT_MUTED,
            );
        }
    }
    resp
}
