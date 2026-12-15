//! History, settings and file-upload drawers beside the native page view.

use std::path::PathBuf;

use excalibur_cef::client::dialog::FileDialogRequest;
use excalibur_core::{BrowserConfig, HistoryEntry, Storage};

use crate::{
    icons::{icon_button, IconKind},
    theme,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveDrawer {
    History,
    Settings,
    Upload,
}

pub enum DrawerAction {
    NavigateActive(String),
    OpenNewTab(String),
    SaveSettings(BrowserConfig),
}

pub struct DrawerState {
    upload: Option<UploadPicker>,
    pub active: Option<ActiveDrawer>,
    pub history_query: String,
    pub history: Vec<HistoryEntry>,
    history_typed_at: Option<std::time::Instant>,
    pub draft_home_url: String,
    pub draft_search_template: String,
    pub draft_renderer_limit: String,
    pub draft_sleep_secs: String,
    pub draft_ad_block: bool,
    pub draft_low_end: bool,
    pub draft_keep_signed_in: bool,
    pub status_message: Option<(bool, String)>,
}

impl DrawerState {
    pub fn new(config: &BrowserConfig) -> Self {
        Self {
            upload: None,
            active: None,
            history_query: String::new(),
            history: Vec::new(),
            history_typed_at: None,
            draft_home_url: config.home_url.clone(),
            draft_search_template: config.search_template.clone(),
            draft_renderer_limit: config.renderer_process_limit.to_string(),
            draft_sleep_secs: config.tab_sleep_timeout_secs.to_string(),
            draft_ad_block: config.ad_block_enabled,
            draft_low_end: config.low_end_mode,
            draft_keep_signed_in: config.keep_signed_in,
            status_message: None,
        }
    }

    pub fn toggle(&mut self, target: ActiveDrawer, storage: &Storage, config: &BrowserConfig) {
        if self.active == Some(target) {
            self.close();
            return;
        }
        self.close();
        self.active = Some(target);
        self.status_message = None;
        self.refresh(storage, config);
    }

    pub fn close(&mut self) {
        self.upload = None;
        self.active = None;
        self.history.clear();
        self.history.shrink_to_fit();
    }

    pub fn refresh(&mut self, storage: &Storage, config: &BrowserConfig) {
        match self.active {
            Some(ActiveDrawer::History) => {
                self.history = storage
                    .search_history(&self.history_query, 100)
                    .unwrap_or_default();
            }
            Some(ActiveDrawer::Settings) => {
                self.draft_home_url = config.home_url.clone();
                self.draft_search_template = config.search_template.clone();
                self.draft_renderer_limit = config.renderer_process_limit.to_string();
                self.draft_sleep_secs = config.tab_sleep_timeout_secs.to_string();
                self.draft_ad_block = config.ad_block_enabled;
                self.draft_low_end = config.low_end_mode;
                self.draft_keep_signed_in = config.keep_signed_in;
            }
            Some(ActiveDrawer::Upload) | None => {}
        }
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        storage: &Storage,
        status_hint: &mut Option<String>,
    ) -> Option<DrawerAction> {
        let active = self.active?;
        let mut action = None;

        let panel_frame = egui::Frame::NONE
            .fill(theme::BG_SURFACE)
            .inner_margin(egui::Margin::symmetric(14, 12))
            .stroke(egui::Stroke::new(1.0, theme::BORDER_HAIRLINE));

        egui::Panel::right("excalibur_drawer")
            .exact_size(320.0)
            .frame(panel_frame)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let heading = match active {
                        ActiveDrawer::History => "History",
                        ActiveDrawer::Settings => "Settings",
                        ActiveDrawer::Upload => "Upload files",
                    };
                    ui.label(
                        egui::RichText::new(heading)
                            .size(15.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let close = icon_button(ui, IconKind::Close, true, false, None);
                        hint_to(status_hint, &close, "Close panel");
                        if close.clicked() {
                            self.close();
                        }
                    });
                });
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(8.0);

                match active {
                    ActiveDrawer::History => {
                        action = self.show_history(ui, storage, status_hint);
                    }
                    ActiveDrawer::Settings => {
                        action = self.show_settings(ui, status_hint);
                    }
                    ActiveDrawer::Upload => {
                        if self.upload.as_mut().is_some_and(|picker| picker.show(ui)) {
                            self.close();
                        }
                    }
                }
            });

        action
    }

    pub fn open_upload(&mut self, tab_id: u64, url: String, request: FileDialogRequest) {
        self.close();
        let mut picker = UploadPicker {
            tab_id,
            url,
            request,
            directory: PathBuf::new(),
            entries: Vec::new(),
            selected: Vec::new(),
            error: None,
        };
        if let Some(home) = std::env::home_dir().filter(|path| path.is_absolute()) {
            picker.read_directory(home);
        } else {
            picker.error = Some("Home folder is unavailable.".into());
        }
        self.upload = Some(picker);
        self.active = Some(ActiveDrawer::Upload);
    }

    pub fn cancel_upload_for(&mut self, tab_id: u64) {
        if self
            .upload
            .as_ref()
            .is_some_and(|picker| picker.tab_id == tab_id)
        {
            self.close();
        }
    }

    fn show_history(
        &mut self,
        ui: &mut egui::Ui,
        storage: &Storage,
        status_hint: &mut Option<String>,
    ) -> Option<DrawerAction> {
        let mut action = None;
        ui.horizontal(|ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.history_query)
                    .desired_width(220.0)
                    .hint_text("Filter history by URL or title"),
            );
            if resp.changed() {
                self.history_typed_at = Some(std::time::Instant::now());
            }
            if let Some(at) = self.history_typed_at {
                let debounce = std::time::Duration::from_millis(250);
                let waited = at.elapsed();
                if waited >= debounce {
                    self.history_typed_at = None;
                    self.history = storage
                        .search_history(&self.history_query, 100)
                        .unwrap_or_default();
                } else {
                    // Nothing else may redraw before the filter is due.
                    ui.ctx().request_repaint_after(debounce - waited);
                }
            }
            let clear = ui.button("Clear");
            hint_to(status_hint, &clear, "Clear all browsing history");
            if clear.clicked() {
                let _ = storage.clear_history();
                self.history.clear();
            }
        });
        ui.add_space(8.0);

        if self.history.is_empty() {
            let msg = if self.history_query.trim().is_empty() {
                "History is empty. Pages appear here once finished loading."
            } else {
                "No history entries match your filter."
            };
            ui.label(egui::RichText::new(msg).color(theme::TEXT_SECONDARY));
            return None;
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            for item in &self.history {
                let row_frame = egui::Frame::NONE
                    .fill(theme::BG_PILL)
                    .corner_radius(egui::CornerRadius::same(7))
                    .inner_margin(egui::Margin::symmetric(8, 6));
                row_frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_max_width(232.0);
                            let title = ui.selectable_label(false, truncate_text(&item.title, 28));
                            hint_to(status_hint, &title, &item.url);
                            if title.clicked() {
                                action = Some(DrawerAction::NavigateActive(item.url.clone()));
                            }
                            let url = ui.add(
                                egui::Label::new(
                                    egui::RichText::new(truncate_text(&item.url, 36))
                                        .size(11.0)
                                        .color(theme::TEXT_SECONDARY),
                                )
                                .sense(egui::Sense::click()),
                            );
                            hint_to(status_hint, &url, &item.url);
                            if url.clicked() {
                                action = Some(DrawerAction::NavigateActive(item.url.clone()));
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let new_tab = icon_button(ui, IconKind::Plus, true, false, None);
                            hint_to(status_hint, &new_tab, "Open in new tab");
                            if new_tab.clicked() {
                                action = Some(DrawerAction::OpenNewTab(item.url.clone()));
                            }
                        });
                    });
                });
                ui.add_space(4.0);
            }
        });

        action
    }

    fn show_settings(
        &mut self,
        ui: &mut egui::Ui,
        status_hint: &mut Option<String>,
    ) -> Option<DrawerAction> {
        let mut action = None;

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.checkbox(
                &mut self.draft_ad_block,
                "Enable built-in ad and tracker blocker",
            );
            ui.checkbox(
                &mut self.draft_low_end,
                "Low-end mode (less RAM, restart needed)",
            );
            ui.checkbox(
                &mut self.draft_keep_signed_in,
                "Keep me signed in (cookies stay on disk, applies at the next start)",
            );
            ui.add_space(8.0);

            ui.label(egui::RichText::new("Home URL").color(theme::TEXT_SECONDARY));
            ui.add(
                egui::TextEdit::singleline(&mut self.draft_home_url).desired_width(f32::INFINITY),
            );
            ui.add_space(8.0);

            ui.label(
                egui::RichText::new("Search template (requires {query})")
                    .color(theme::TEXT_SECONDARY),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.draft_search_template)
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(8.0);

            ui.label(
                egui::RichText::new("Max renderer processes (1-32, restart required)")
                    .color(theme::TEXT_SECONDARY),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.draft_renderer_limit)
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(8.0);

            ui.label(
                egui::RichText::new("Idle tab sleep timeout in seconds (min 30)")
                    .color(theme::TEXT_SECONDARY),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.draft_sleep_secs).desired_width(f32::INFINITY),
            );
            ui.add_space(12.0);

            ui.horizontal(|ui| {
                let save_btn = egui::Button::new(
                    egui::RichText::new("Save Settings")
                        .color(theme::TEXT_PRIMARY)
                        .strong(),
                )
                .fill(theme::ACCENT_SOFT)
                .stroke(egui::Stroke::new(1.0, theme::ACCENT));

                if ui.add(save_btn).clicked() {
                    let home = self.draft_home_url.trim();
                    let search = self.draft_search_template.trim();
                    let limit = self.draft_renderer_limit.trim().parse::<u32>();
                    let sleep = self.draft_sleep_secs.trim().parse::<u64>();

                    match (home.is_empty(), search.contains("{query}"), limit, sleep) {
                        (false, true, Ok(limit), Ok(sleep)) => {
                            let cfg = BrowserConfig {
                                home_url: home.to_owned(),
                                search_template: search.to_owned(),
                                renderer_process_limit: limit.clamp(1, 32),
                                tab_sleep_timeout_secs: sleep.max(30),
                                ad_block_enabled: self.draft_ad_block,
                                low_end_mode: self.draft_low_end,
                                keep_signed_in: self.draft_keep_signed_in,
                            };
                            self.status_message = Some((true, "Settings saved.".to_owned()));
                            action = Some(DrawerAction::SaveSettings(cfg));
                        }
                        (true, _, _, _) => {
                            self.status_message =
                                Some((false, "Home URL cannot be empty.".to_owned()));
                        }
                        (_, false, _, _) => {
                            self.status_message =
                                Some((false, "Search template must include {query}.".to_owned()));
                        }
                        _ => {
                            self.status_message = Some((
                                false,
                                "Enter valid numbers for limits and timeout.".to_owned(),
                            ));
                        }
                    }
                }

                let reset = ui.button("Reset Defaults");
                hint_to(status_hint, &reset, "Restore default settings in form");
                if reset.clicked() {
                    let defaults = BrowserConfig::default();
                    self.draft_home_url = defaults.home_url;
                    self.draft_search_template = defaults.search_template;
                    self.draft_renderer_limit = defaults.renderer_process_limit.to_string();
                    self.draft_sleep_secs = defaults.tab_sleep_timeout_secs.to_string();
                    self.draft_ad_block = defaults.ad_block_enabled;
                    self.draft_low_end = defaults.low_end_mode;
                    self.draft_keep_signed_in = defaults.keep_signed_in;
                    self.status_message = Some((
                        true,
                        "Defaults loaded. Click Save Settings to apply.".to_owned(),
                    ));
                }
            });

            if let Some((ok, msg)) = &self.status_message {
                ui.add_space(8.0);
                let color = if *ok {
                    theme::STATUS_SUCCESS
                } else {
                    theme::STATUS_DANGER
                };
                ui.label(egui::RichText::new(msg).color(color));
            }
        });

        action
    }
}

struct UploadPicker {
    tab_id: u64,
    url: String,
    request: FileDialogRequest,
    directory: PathBuf,
    entries: Vec<(PathBuf, bool)>,
    selected: Vec<PathBuf>,
    error: Option<String>,
}

impl UploadPicker {
    fn read_directory(&mut self, directory: PathBuf) {
        // shortcut: synchronous folder reads; move off-thread if large/network folders stall the UI.
        let result = (|| -> std::io::Result<Vec<(PathBuf, bool)>> {
            let mut entries = Vec::new();
            for entry in std::fs::read_dir(&directory)? {
                let path = entry?.path();
                // Hidden files and folders (dotfiles) are left out to keep the list short.
                if path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'))
                {
                    continue;
                }
                let metadata = match path.metadata() {
                    Ok(metadata) => metadata,
                    Err(_) => continue,
                };
                if metadata.is_dir()
                    || (metadata.is_file()
                        && path.to_str().is_some()
                        && self.request.accepts(&path))
                {
                    entries.push((path, metadata.is_dir()));
                }
            }
            entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            Ok(entries)
        })();
        match result {
            Ok(entries) => {
                self.directory = directory;
                self.entries = entries;
                self.selected.clear();
                self.error = None;
            }
            Err(error) => self.error = Some(format!("Cannot read folder: {error}")),
        }
    }

    fn show(&mut self, ui: &mut egui::Ui) -> bool {
        ui.label(format!("Share with: {}", self.url));
        ui.label(self.directory.display().to_string());
        ui.label(if self.request.multiple {
            "Select one or more files"
        } else {
            "Select one file"
        });
        if !self.request.filters.is_empty() {
            ui.label(format!("Accepted: {}", self.request.filters.join(", ")));
        }
        let mut directory = None;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.directory.parent().is_some(), egui::Button::new("Up"))
                .clicked()
            {
                directory = self.directory.parent().map(PathBuf::from);
            }
            if ui.button("Refresh").clicked() && !self.directory.as_os_str().is_empty() {
                directory = Some(self.directory.clone());
            }
        });
        if let Some(error) = &self.error {
            ui.colored_label(theme::STATUS_DANGER, error);
        }
        let mut done = false;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.selected.is_empty(), egui::Button::new("Upload"))
                .clicked()
            {
                match self.request.select(&self.selected) {
                    Ok(()) => done = true,
                    Err(error) => self.error = Some(error.into()),
                }
            }
            if ui.button("Cancel").clicked() {
                done = true;
            }
            ui.label(format!("{} selected", self.selected.len()));
        });
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (path, is_dir) in &self.entries {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                if *is_dir {
                    if ui.button(format!("[Folder] {name}")).clicked() {
                        directory = Some(path.clone());
                    }
                } else {
                    let selected = self.selected.contains(path);
                    if ui.selectable_label(selected, name).clicked() {
                        if selected {
                            self.selected.retain(|item| item != path);
                        } else {
                            if !self.request.multiple {
                                self.selected.clear();
                            }
                            self.selected.push(path.clone());
                        }
                    }
                }
            }
        });
        if let Some(directory) = directory {
            self.read_directory(directory);
        }
        done
    }
}

/// Routes a hovered drawer widget's hint to the browser status line instead of a tooltip.
fn hint_to(status_hint: &mut Option<String>, resp: &egui::Response, text: impl Into<String>) {
    if resp.hovered() {
        *status_hint = Some(text.into());
    }
}

pub fn truncate_text(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in text.chars().enumerate() {
        if idx >= max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        "New Tab".to_owned()
    } else {
        out
    }
}
