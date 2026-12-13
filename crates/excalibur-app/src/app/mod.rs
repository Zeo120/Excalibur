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
    collections::{HashMap, VecDeque},
    rc::Rc,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};

use excalibur_cef::{BrowserShortcut, CefEvent, CefRuntime, DownloadState, HostKey, HostKeyCode};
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
    submit_navigation: bool,
    toggle_blocker: bool,
    trigger_sleep_idle: bool,
}

/// Chrome tab-strip presentation. Labels collapses to icons on narrow windows without changing
/// the stored mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum StripMode {
    #[default]
    Icons,
    Labels,
    Hidden,
}

impl StripMode {
    fn cycle(self) -> Self {
        match self {
            Self::Icons => Self::Labels,
            Self::Labels => Self::Hidden,
            Self::Hidden => Self::Icons,
        }
    }
}

struct ActiveUiSnapshot {
    active_id: Option<u64>,
    can_back: bool,
    can_forward: bool,
    is_loading: bool,
    load_progress: f32,
    is_sleeping: bool,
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
    omnibox_wants_focus: bool,
    strip: StripMode,
    status_hint: Option<String>,
    /// The latest download's status line, and when it ended (shown 8 s more after that).
    download_status: Option<(String, Option<Instant>)>,
    closed: VecDeque<String>,
    last_bounds: Option<(i32, i32, i32, i32)>,
    last_window_title: String,
    memory: MemorySnapshot,
    memory_label: String,
    memory_trigger_tx: mpsc::Sender<()>,
    memory_result_rx: mpsc::Receiver<MemorySnapshot>,
    last_housekeeping: Instant,
    last_memory_poll: Instant,
    /// Set when the window close was deferred so the tabs can close first.
    closing_since: Option<Instant>,
    /// URLs from later launches of Excalibur, each opened as a tab.
    launch_rx: mpsc::Receiver<String>,
    /// Keeps the single-instance socket until the window closes.
    _instance: Option<crate::platform::Instance>,
}

impl ExcaliburBrowserApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: BrowserConfig,
        storage: Storage,
        runtime: Rc<CefRuntime>,
        initial_url: String,
        mut instance: Option<crate::platform::Instance>,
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
            .stack_size(128 * 1024)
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

        let (launch_tx, launch_rx) = mpsc::channel::<String>();
        if let Some(instance) = instance.as_mut() {
            let launch_ctx = cc.egui_ctx.clone();
            instance.serve(move |url| {
                if launch_tx.send(url).is_ok() {
                    launch_ctx.request_repaint();
                }
            });
        }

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
            omnibox_wants_focus: false,
            strip: StripMode::default(),
            status_hint: None,
            download_status: None,
            closed: VecDeque::new(),
            last_bounds: None,
            last_window_title: "Excalibur".to_owned(),
            memory,
            memory_label: format_ram_label(memory.total_mb),
            memory_trigger_tx,
            memory_result_rx,
            last_housekeeping: now,
            last_memory_poll: now,
            closing_since: None,
            launch_rx,
            _instance: instance,
        }
    }

    fn active_tab_id(&self) -> Option<u64> {
        self.tabs.active_tab_id()
    }

    /// Routes a hovered widget's hint to the status line (the omnibox pill) instead of a tooltip,
    /// which the native page window would clip.
    fn hint(&mut self, resp: &egui::Response, text: impl Into<String>) {
        if resp.hovered() {
            self.status_hint = Some(text.into());
        }
    }

    /// The mode the strip actually draws; Labels falls back to Icons on narrow windows.
    fn effective_strip(&self, ctx: &egui::Context) -> StripMode {
        match self.strip {
            StripMode::Labels if ctx.content_rect().width() < theme::STRIP_LABELS_MIN_WINDOW => {
                StripMode::Icons
            }
            mode => mode,
        }
    }
}

impl ExcaliburBrowserApp {
    /// Closes the tabs while Chromium's message loop still runs, then lets the window close.
    /// Closing them after the window is gone stalls for 2 s and trips a Chromium check.
    fn finish_close(&mut self, ctx: &egui::Context) -> bool {
        if self.closing_since.is_none() {
            if !ctx.input(|i| i.viewport().close_requested()) || !self.runtime.any_browser_alive() {
                return false;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.drawer.close();
            self.runtime.close_all_browsers();
            self.closing_since = Some(Instant::now());
        }
        let waited = self.closing_since.map_or(Duration::ZERO, |t| t.elapsed());
        if !self.runtime.any_browser_alive() || waited > Duration::from_secs(2) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            ctx.request_repaint_after(Duration::from_millis(10));
        }
        true
    }
}

impl eframe::App for ExcaliburBrowserApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.runtime.pump_work();
        // Read Chromium's events here rather than in ui(): eframe skips ui() while the window
        // is minimized, and the queue would otherwise grow until it is restored.
        self.process_cef_events(ctx);
        if self.finish_close(ctx) {
            return;
        }
        while let Ok(text) = self.launch_rx.try_recv() {
            let url = if text.is_empty() {
                self.config.home_url.clone()
            } else {
                normalize_url_or_search(&text, &self.config.search_template)
            };
            self.open_new_tab(ctx, url, false);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        self.run_housekeeping();
        // CEF's on_schedule_message_pump_work triggers immediate repaints when active;
        // 500ms keeps idle housekeeping/sleep checks alive without burning 30Hz wakeups.
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.status_hint = None;
        if let Some((text, ended)) = &self.download_status {
            match ended.map(|t| t.elapsed()) {
                Some(age) if age >= Duration::from_secs(8) => self.download_status = None,
                Some(age) => {
                    self.status_hint = Some(text.clone());
                    ctx.request_repaint_after(Duration::from_secs(8) - age);
                }
                None => self.status_hint = Some(text.clone()),
            }
        }
        self.handle_shortcuts(&ctx);
        edge_resize_handles(&ctx);
        let refocus = ui.input(|i| i.pointer.any_pressed())
            || self.focus_omnibox_next_frame
            || self.focus_host_next_frame;
        // When the omnibox is about to own the keyboard, the active page keeps X focus (see
        // below). Focusing the host first would open a gap where keys take the other path.
        let omnibox_via_page = (self.focus_omnibox_next_frame || self.omnibox_wants_focus)
            && self
                .active_tab_id()
                .is_some_and(|id| self.runtime.has_browser(id));
        if refocus {
            if !omnibox_via_page {
                if let Ok(window_handle) = frame.window_handle() {
                    self.runtime.focus_host_window(window_handle.as_raw());
                }
            }
            self.focus_host_next_frame = false;
        }

        let (active_id, can_back, can_forward, is_loading, is_sleeping, tab_blocked) = self
            .tabs
            .active_tab()
            .map(|t| {
                (
                    Some(t.id),
                    t.can_go_back,
                    t.can_go_forward,
                    t.is_loading,
                    t.is_sleeping,
                    t.blocked_count,
                )
            })
            .unwrap_or((None, false, false, false, false, 0));
        let load_progress = self.tabs.active_tab().map_or(0.0, |t| t.load_progress);

        let snap = ActiveUiSnapshot {
            active_id,
            can_back,
            can_forward,
            is_loading,
            load_progress,
            is_sleeping,
            tab_blocked,
            idle_sleepable_count: self.tabs.idle_sleepable_count(),
            sleeping_count: self.tabs.tabs().iter().filter(|t| t.is_sleeping).count(),
        };

        let mut chrome = ChromeActions::default();

        let pill_text_rect = self.show_toolbar(ui, &snap, &mut chrome);
        self.runtime.set_omnibox_focused(self.omnibox_wants_focus);
        // Keys for the omnibox must arrive by one path only, or a fast typist sees them reordered:
        // X sends keys to the page window under the pointer even while the host is focused. So
        // the active page takes X focus and the keyboard handler forwards everything to egui.
        if refocus && self.omnibox_wants_focus {
            if let Some(id) = self
                .active_tab_id()
                .filter(|id| self.runtime.has_browser(*id))
            {
                self.runtime.focus_browser(id);
            }
        }
        if self.omnibox_wants_focus && !ctx.memory(|m| m.has_focus(self.omnibox_id)) {
            ctx.memory_mut(|m| m.request_focus(self.omnibox_id));
        }
        if self.strip != StripMode::Hidden {
            self.show_tab_strip(ui, &ctx, &snap);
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

        if let Some(action) = self.drawer.show(ui, &self.storage, &mut self.status_hint) {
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

        egui::CentralPanel::no_frame()
            .frame(egui::Frame::NONE.fill(theme::BG_SHELL))
            .show(ui, |ui| {
                let outer_rect = ui.available_rect_before_wrap();
                // CEF starts 1 pt in on the top/left so the chrome's hairline frame shows.
                let page_rect =
                    egui::Rect::from_min_max(outer_rect.min + egui::vec2(1.0, 1.0), outer_rect.max);
                paint_page_frame(ui.painter(), outer_rect);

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
                    ui.painter()
                        .rect_filled(page_rect, egui::CornerRadius::ZERO, theme::BG_FIELD);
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

                let rect = page_rect;
                let ppp = ctx.pixels_per_point();
                let bounds = (
                    (rect.min.x * ppp).round() as i32,
                    (rect.min.y * ppp).round() as i32,
                    (rect.width() * ppp).round() as i32,
                    (rect.height() * ppp).round() as i32,
                );

                if !self.runtime.has_browser(tab_id) {
                    // While the window is closing, a closed tab must not get a new browser.
                    if self.closing_since.is_none()
                        && self.runtime.is_context_ready()
                        && bounds.2 > 0
                        && bounds.3 > 0
                    {
                        if let Ok(window_handle) = frame.window_handle() {
                            match self.runtime.create_child_browser(
                                tab_id,
                                window_handle.as_raw(),
                                bounds,
                                &current_url,
                            ) {
                                Ok(_) => {
                                    self.last_bounds = Some(bounds);
                                    if self.omnibox_wants_focus {
                                        self.runtime.focus_browser(tab_id);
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

        // A hint from the strip or utilities is collected after the pill was drawn, so paint it
        // over the pill's text area at the end of the frame instead of using a clipped tooltip.
        if let Some(rect) = pill_text_rect {
            if !ctx.memory(|m| m.has_focus(self.omnibox_id)) {
                if let Some(hint) = self.status_hint.take() {
                    let galley = egui::WidgetText::from(
                        egui::RichText::new(hint)
                            .size(12.0)
                            .color(theme::TEXT_MUTED),
                    )
                    .into_galley(
                        ui,
                        Some(egui::TextWrapMode::Truncate),
                        rect.width(),
                        egui::FontSelection::Default,
                    );
                    let painter = ui.painter();
                    painter.rect_filled(rect, egui::CornerRadius::same(4), theme::BG_PILL);
                    let pos = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
                    painter.galley(pos, galley, theme::TEXT_MUTED);
                }
            }
        }
    }
}

/// One hairline along the page's top and left edges; the native page view covers the rest, so
/// nothing drawn inside the page rect would be visible.
fn paint_page_frame(painter: &egui::Painter, outer: egui::Rect) {
    let stroke = egui::Stroke::new(1.0, theme::BORDER_HAIRLINE);
    painter.hline(outer.x_range(), outer.top() + 0.5, stroke);
    painter.vline(outer.left() + 0.5, outer.y_range(), stroke);
}

/// Resize handles for the undecorated window. Only the left and top edges belong to egui (the
/// page's native view covers the right and bottom), so those edges and both top corners resize.
fn edge_resize_handles(ctx: &egui::Context) {
    use egui::{CursorIcon, ResizeDirection as D};
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let r = ctx.content_rect();
    let e = 5.0;
    let zones = [
        (
            egui::Rect::from_min_size(r.min, egui::vec2(e, e)),
            D::NorthWest,
            CursorIcon::ResizeNorthWest,
        ),
        (
            egui::Rect::from_min_size(egui::pos2(r.right() - e, r.top()), egui::vec2(e, e)),
            D::NorthEast,
            CursorIcon::ResizeNorthEast,
        ),
        (
            egui::Rect::from_min_max(
                egui::pos2(r.left() + e, r.top()),
                egui::pos2(r.right() - e, r.top() + e),
            ),
            D::North,
            CursorIcon::ResizeVertical,
        ),
        (
            egui::Rect::from_min_max(
                egui::pos2(r.left(), r.top() + e),
                egui::pos2(r.left() + e, r.bottom()),
            ),
            D::West,
            CursorIcon::ResizeHorizontal,
        ),
    ];
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    for (rect, dir, cursor) in zones {
        if rect.contains(pos) {
            ctx.set_cursor_icon(cursor);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
            }
            return;
        }
    }
}

fn format_ram_label(total_mb: f64) -> String {
    if total_mb >= 1024.0 {
        format!("RAM {:.1} GB", total_mb / 1024.0)
    } else {
        format!("RAM {:.0} MB", total_mb)
    }
}
