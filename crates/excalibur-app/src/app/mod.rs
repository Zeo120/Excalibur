//! The egui application: owns tabs, storage and the CEF runtime, and draws the browser
//! chrome each frame. Behavior is split by concern into the sibling files below.

mod chrome;
mod domain;
mod events;
mod navigation;
mod shortcuts;
mod tab_widgets;
mod tabs;

use std::{
    collections::HashMap,
    rc::Rc,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};

use excalibur_cef::{BrowserShortcut, CefEvent, CefRuntime};
use excalibur_core::{
    normalize_url_or_search, sample_process_tree_memory, BrowserConfig, MemorySnapshot, Storage,
    TabInfo, TabManager,
};
use raw_window_handle::HasWindowHandle;

use crate::{
    drawer::{truncate_text, ActiveDrawer, DrawerAction, DrawerState},
    icons::{icon_button, icon_button_sized, paint_icon, IconKind},
    theme,
};

use domain::*;
use tab_widgets::*;

#[derive(Default)]
struct TabActions {
    switch: Option<u64>,
    close: Option<u64>,
    pin: Option<u64>,
    sleep: Option<u64>,
    wake: Option<u64>,
    duplicate_url: Option<String>,
    open_new: bool,
}

#[derive(Default)]
struct ChromeActions {
    omnibox_focused: bool,
    submit_navigation: bool,
    toggle_bookmark: bool,
    toggle_blocker: bool,
    trigger_sleep_idle: bool,
}

struct ActiveUiSnapshot {
    active_id: Option<u64>,
    can_back: bool,
    can_forward: bool,
    is_loading: bool,
    is_sleeping: bool,
    current_url: String,
    is_bookmarked: bool,
    tab_blocked: u64,
    idle_sleepable_count: usize,
    sleeping_count: usize,
}

pub struct ExcaliburBrowserApp {
    config: BrowserConfig,
    storage: Storage,
    runtime: Rc<CefRuntime>,
    tabs: TabManager,
    favicons: HashMap<u64, egui::TextureHandle>,
    drawer: DrawerState,
    omnibox_id: egui::Id,
    omnibox_text: String,
    focus_omnibox_next_frame: bool,
    focus_host_next_frame: bool,
    compact_mode: bool,
    last_bounds: Option<(i32, i32, i32, i32)>,
    last_window_title: String,
    cached_bookmark_url: String,
    cached_is_bookmarked: bool,
    bookmark_cache_dirty: bool,
    memory: MemorySnapshot,
    memory_trigger_tx: mpsc::Sender<()>,
    memory_result_rx: mpsc::Receiver<MemorySnapshot>,
    last_housekeeping: Instant,
    last_memory_poll: Instant,
}

impl ExcaliburBrowserApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: BrowserConfig,
        storage: Storage,
        runtime: Rc<CefRuntime>,
        initial_url: String,
    ) -> Self {
        let ctx = cc.egui_ctx.clone();
        runtime.set_wake_callback(Arc::new(move |delay_ms| {
            if delay_ms <= 0 {
                ctx.request_repaint();
            } else {
                let capped = u64::try_from(delay_ms).unwrap_or(16).min(250);
                ctx.request_repaint_after(Duration::from_millis(capped));
            }
        }));

        theme::apply_theme(&cc.egui_ctx);

        let mut tabs = TabManager::new();
        tabs.open_tab(initial_url.clone());
        let drawer = DrawerState::new(&config);
        let memory = sample_process_tree_memory();
        let (memory_trigger_tx, memory_trigger_rx) = mpsc::channel::<()>();
        let (memory_result_tx, memory_result_rx) = mpsc::channel::<MemorySnapshot>();
        let bg_ctx = cc.egui_ctx.clone();
        std::thread::Builder::new()
            .name("excalibur-mem-sampler".to_owned())
            .spawn(move || {
                while memory_trigger_rx.recv().is_ok() {
                    while memory_trigger_rx.try_recv().is_ok() {}
                    let snap = sample_process_tree_memory();
                    if memory_result_tx.send(snap).is_err() {
                        break;
                    }
                    bg_ctx.request_repaint();
                }
            })
            .ok();

        let now = Instant::now();
        Self {
            config,
            storage,
            runtime,
            tabs,
            favicons: HashMap::new(),
            drawer,
            omnibox_id: egui::Id::unique("excalibur_omnibox"),
            omnibox_text: initial_url,
            focus_omnibox_next_frame: false,
            focus_host_next_frame: false,
            compact_mode: false,
            last_bounds: None,
            last_window_title: "Excalibur".to_owned(),
            cached_bookmark_url: String::new(),
            cached_is_bookmarked: false,
            bookmark_cache_dirty: true,
            memory,
            memory_trigger_tx,
            memory_result_rx,
            last_housekeeping: now,
            last_memory_poll: now,
        }
    }

    fn active_tab_id(&self) -> Option<u64> {
        self.tabs.active_tab_id()
    }
}

impl eframe::App for ExcaliburBrowserApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.runtime.pump_work();
        self.run_housekeeping();
        // CEF's on_schedule_message_pump_work triggers immediate repaints when active;
        // 500ms keeps idle housekeeping/sleep checks alive without burning 30Hz wakeups.
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.process_cef_events(&ctx);
        self.handle_shortcuts(&ctx);
        if ui.input(|i| i.pointer.any_pressed())
            || self.focus_omnibox_next_frame
            || self.focus_host_next_frame
        {
            if let Ok(window_handle) = frame.window_handle() {
                self.runtime.focus_host_window(window_handle.as_raw());
            }
            self.focus_host_next_frame = false;
        }

        let (active_id, can_back, can_forward, is_loading, is_sleeping, current_url, tab_blocked) =
            self.tabs
                .active_tab()
                .map(|t| {
                    (
                        Some(t.id),
                        t.can_go_back,
                        t.can_go_forward,
                        t.is_loading,
                        t.is_sleeping,
                        t.url.clone(),
                        t.blocked_count,
                    )
                })
                .unwrap_or((None, false, false, false, false, String::new(), 0));

        if self.bookmark_cache_dirty || current_url != self.cached_bookmark_url {
            self.cached_bookmark_url = current_url.clone();
            self.cached_is_bookmarked = !current_url.is_empty()
                && self.storage.is_bookmarked(&current_url).unwrap_or(false);
            self.bookmark_cache_dirty = false;
        }
        let is_bookmarked = self.cached_is_bookmarked;
        let snap = ActiveUiSnapshot {
            active_id,
            can_back,
            can_forward,
            is_loading,
            is_sleeping,
            current_url,
            is_bookmarked,
            tab_blocked,
            idle_sleepable_count: self.tabs.idle_sleepable_ids().len(),
            sleeping_count: self.tabs.tabs().iter().filter(|t| t.is_sleeping).count(),
        };

        let mut chrome = ChromeActions::default();

        if self.compact_mode {
            self.show_compact_top_bar(ui, &ctx, &snap, &mut chrome);
        } else {
            self.show_sidebar(ui, &ctx, &snap, &mut chrome);
        }

        if chrome.toggle_bookmark {
            self.toggle_bookmark_active();
        }
        if chrome.toggle_blocker {
            self.toggle_ad_block();
        }
        if chrome.trigger_sleep_idle {
            self.sleep_all_idle();
        }
        if chrome.submit_navigation {
            self.navigate_omnibox();
        }

        if let Some(action) = self.drawer.show(ui, &self.storage) {
            match action {
                DrawerAction::NavigateActive(url) => {
                    self.omnibox_text = url;
                    self.navigate_omnibox();
                }
                DrawerAction::OpenNewTab(url) => {
                    self.open_new_tab(&ctx, url, false);
                }
                DrawerAction::SaveSettings(new_cfg) => {
                    self.runtime.blocker().set_enabled(new_cfg.ad_block_enabled);
                    if self.storage.save_settings(&new_cfg).is_ok() {
                        self.config = new_cfg;
                    }
                }
            }
        }
        if self.drawer.bookmarks_dirty {
            self.bookmark_cache_dirty = true;
            self.drawer.bookmarks_dirty = false;
        }

        let inset_margin = if self.compact_mode {
            egui::Margin {
                left: 6,
                right: 6,
                top: 2,
                bottom: 6,
            }
        } else {
            egui::Margin {
                left: 0,
                right: 6,
                top: 6,
                bottom: 6,
            }
        };

        egui::CentralPanel::no_frame()
            .frame(
                egui::Frame::NONE
                    .fill(theme::BG_SHELL)
                    .inner_margin(inset_margin),
            )
            .show(ui, |ui| {
                let outer_rect = ui.available_rect_before_wrap();
                ui.painter().rect_stroke(
                    outer_rect,
                    egui::CornerRadius::same(6),
                    egui::Stroke::new(1.0, theme::BORDER_HAIRLINE),
                    egui::StrokeKind::Inside,
                );

                // Re-read after chrome/drawer mutations so waking or navigating a sleeping tab
                // updates the central viewport within the same frame.
                let Some((tab_id, is_sleeping, current_url)) = self
                    .tabs
                    .active_tab()
                    .map(|t| (t.id, t.is_sleeping, t.url.clone()))
                else {
                    return;
                };
                if is_sleeping {
                    let inner = outer_rect.shrink(1.0);
                    ui.painter()
                        .rect_filled(inner, egui::CornerRadius::same(6), theme::BG_FIELD);
                    ui.centered_and_justified(|ui| {
                        let card = egui::Frame::NONE
                            .fill(theme::BG_SURFACE)
                            .corner_radius(egui::CornerRadius::same(10))
                            .inner_margin(egui::Margin::same(24))
                            .stroke(egui::Stroke::new(1.0, theme::BORDER_HAIRLINE));
                        card.show(ui, |ui| {
                            ui.set_max_width(420.0);
                            ui.vertical_centered(|ui| {
                                let (moon_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(26.0, 26.0),
                                    egui::Sense::hover(),
                                );
                                paint_icon(
                                    ui.painter(),
                                    moon_rect,
                                    IconKind::Sleep,
                                    theme::STATUS_WARNING,
                                );
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new("Tab is asleep to save memory")
                                        .size(16.0)
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new(truncate_text(&current_url, 64))
                                        .size(12.0)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.add_space(16.0);
                                let wake_btn = egui::Button::new(
                                    egui::RichText::new("Wake Tab")
                                        .color(theme::TEXT_PRIMARY)
                                        .strong(),
                                )
                                .fill(theme::ACCENT_SOFT)
                                .stroke(egui::Stroke::new(1.0, theme::ACCENT))
                                .min_size(egui::vec2(116.0, 32.0));
                                if ui.add(wake_btn).clicked() {
                                    self.wake_tab(tab_id);
                                }
                            });
                        });
                    });
                    return;
                }

                let rect = outer_rect.shrink(1.0);
                let ppp = ctx.pixels_per_point();
                let bounds = (
                    (rect.min.x * ppp).round() as i32,
                    (rect.min.y * ppp).round() as i32,
                    (rect.width() * ppp).round() as i32,
                    (rect.height() * ppp).round() as i32,
                );

                if !self.runtime.has_browser(tab_id) {
                    if self.runtime.is_context_ready() && bounds.2 > 0 && bounds.3 > 0 {
                        if let Ok(window_handle) = frame.window_handle() {
                            match self.runtime.create_child_browser(
                                tab_id,
                                window_handle.as_raw(),
                                bounds,
                                &current_url,
                            ) {
                                Ok(_) => {
                                    self.last_bounds = Some(bounds);
                                    if ctx.memory(|m| m.has_focus(self.omnibox_id))
                                        || self.focus_omnibox_next_frame
                                    {
                                        self.runtime.focus_host_window(window_handle.as_raw());
                                    }
                                }
                                Err(err) => {
                                    tracing::error!("Failed to spawn CEF child browser: {err}");
                                }
                            }
                        }
                    } else {
                        ui.centered_and_justified(|ui| {
                            ui.label(
                                egui::RichText::new("Initializing Chromium...")
                                    .color(theme::TEXT_SECONDARY),
                            );
                        });
                    }
                } else if self.last_bounds != Some(bounds) && bounds.2 > 0 && bounds.3 > 0 {
                    self.runtime
                        .resize_browser(tab_id, bounds.0, bounds.1, bounds.2, bounds.3);
                    self.last_bounds = Some(bounds);
                }
            });
    }
}
