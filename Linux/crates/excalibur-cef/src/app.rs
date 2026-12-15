use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
    Arc, Mutex,
};

use cef::{rc::Rc, *};
use excalibur_core::BrowserConfig;

use crate::client::CefEvent;

type WakeCallback = Arc<dyn Fn(i64) + Send + Sync>;

/// Shared state accessed by CEF application and process handlers.
pub struct SharedAppState {
    renderer_process_limit: u32,
    low_end_mode: bool,
    context_ready: AtomicBool,
    omnibox_focused: AtomicBool,
    wake_callback: Mutex<Option<WakeCallback>>,
    event_tx: Sender<CefEvent>,
    multi_threaded: bool,
}

impl SharedAppState {
    pub fn new(config: &BrowserConfig, event_tx: Sender<CefEvent>) -> Self {
        Self {
            renderer_process_limit: config.renderer_process_limit,
            low_end_mode: config.low_end_mode,
            context_ready: AtomicBool::new(false),
            omnibox_focused: AtomicBool::new(false),
            wake_callback: Mutex::new(None),
            event_tx,
            // Chromium runs its loop on its own thread: idle CPU fell from 160 % to 18 % of a
            // core in testing. EXCALIBUR_CEF_THREAD=0 goes back to pumping it from our frames.
            multi_threaded: std::env::var_os("EXCALIBUR_CEF_THREAD").is_none_or(|v| v != "0"),
        }
    }

    /// Whether Chromium runs its message loop on its own thread instead of inside our frames.
    pub fn multi_threaded(&self) -> bool {
        self.multi_threaded
    }

    /// Queues an event for the UI. With Chromium on its own thread, nothing else would wake
    /// the UI to read it.
    pub(crate) fn emit(&self, event: CefEvent) {
        if self.event_tx.send(event).is_ok() && self.multi_threaded {
            self.wake(0);
        }
    }

    pub fn set_omnibox_focused(&self, v: bool) {
        self.omnibox_focused.store(v, Ordering::Relaxed);
    }

    pub(crate) fn omnibox_focused(&self) -> bool {
        self.omnibox_focused.load(Ordering::Relaxed)
    }

    pub fn set_wake_callback(&self, cb: WakeCallback) {
        if let Ok(mut guard) = self.wake_callback.lock() {
            *guard = Some(cb);
        }
    }

    pub fn is_context_ready(&self) -> bool {
        self.context_ready.load(Ordering::Acquire)
    }

    fn notify_context_initialized(&self) {
        self.context_ready.store(true, Ordering::Release);
        let _ = self.event_tx.send(CefEvent::ContextInitialized);
        self.wake(0);
    }

    pub(crate) fn wake(&self, delay_ms: i64) {
        if let Ok(guard) = self.wake_callback.lock() {
            if let Some(cb) = guard.as_ref() {
                cb(delay_ms);
            }
        }
    }
}

/// Chromium features Excalibur turns off on top of CEF's own list (fewer idle processes, less RAM).
const EXTRA_DISABLED_FEATURES: &[&str] = &["SpareRendererForSitePerProcess", "BackForwardCache"];

/// Appends `extra` to a comma-separated Chromium feature list, skipping empty entries and duplicates.
fn merge_feature_list(existing: &str, extra: &[&str]) -> String {
    let mut out: Vec<&str> = Vec::new();
    for feature in existing
        .split(',')
        .map(str::trim)
        .chain(extra.iter().copied())
    {
        if !feature.is_empty() && !out.contains(&feature) {
            out.push(feature);
        }
    }
    out.join(",")
}

wrap_app! {
    pub struct ExcaliburApp {
        state: Arc<SharedAppState>,
    }

    impl App {
        fn on_before_command_line_processing(
            &self,
            process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            let Some(command_line) = command_line else {
                return;
            };
            let is_browser_process = process_type
                .map(CefString::to_string)
                .unwrap_or_default()
                .is_empty();
            if !is_browser_process {
                return;
            }

            // Strip background services and cap renderer proliferation to limit baseline RAM.
            for switch in [
                "disable-background-networking",
                "disable-sync",
                "disable-component-update",
                "disable-domain-reliability",
                "disable-breakpad",
                "no-pings",
                "disable-extensions",
                "disable-speech-api",
                "hide-crash-restore-bubble",
                "noerrdialogs",
                "disable-gpu-shader-disk-cache",
            ] {
                command_line.append_switch(Some(&CefString::from(switch)));
            }

            for (name, value) in [
                ("disk-cache-size", "67108864"),
                ("js-flags", "--optimize-for-size"),
            ] {
                command_line.append_switch_with_value(
                    Some(&CefString::from(name)),
                    Some(&CefString::from(value)),
                );
            }

            // Chromium reads only the last value of a repeated switch, so a second
            // --disable-features would silently drop the list CEF already set (e.g. its
            // HangWatcher opt-out). Merge into the existing value instead.
            let features = CefString::from("disable-features");
            let existing = if command_line.has_switch(Some(&features)) != 0 {
                CefString::from(&command_line.switch_value(Some(&features))).to_string()
            } else {
                String::new()
            };
            let merged = merge_feature_list(&existing, EXTRA_DISABLED_FEATURES);
            command_line.append_switch_with_value(
                Some(&features),
                Some(&CefString::from(merged.as_str())),
            );
            if self.state.low_end_mode {
                command_line.append_switch(Some(&CefString::from("enable-low-end-device-mode")));
            }

            // Platform switches (e.g. the X11 ozone platform on Linux) Chromium must see.
            for (name, value) in crate::platform::command_line_switches() {
                match value {
                    Some(value) => command_line.append_switch_with_value(
                        Some(&CefString::from(*name)),
                        Some(&CefString::from(*value)),
                    ),
                    None => command_line.append_switch(Some(&CefString::from(*name))),
                }
            }

            let limit = self.state.renderer_process_limit.to_string();
            command_line.append_switch_with_value(
                Some(&CefString::from("renderer-process-limit")),
                Some(&CefString::from(limit.as_str())),
            );
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(ExcaliburBrowserProcessHandler::new(self.state.clone()))
        }
    }
}

wrap_browser_process_handler! {
    struct ExcaliburBrowserProcessHandler {
        state: Arc<SharedAppState>,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            self.state.notify_context_initialized();
        }

        fn on_schedule_message_pump_work(&self, delay_ms: i64) {
            self.state.wake(delay_ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::merge_feature_list;

    #[test]
    fn merge_keeps_existing_features_and_dedups() {
        assert_eq!(
            merge_feature_list(
                "EnableHangWatcher,LensOverlay",
                &["BackForwardCache", "LensOverlay"]
            ),
            "EnableHangWatcher,LensOverlay,BackForwardCache"
        );
    }

    #[test]
    fn merge_with_no_existing_list() {
        assert_eq!(merge_feature_list("", &["A", "B"]), "A,B");
        assert_eq!(merge_feature_list(" , ", &["A"]), "A");
    }

    #[test]
    fn merge_cleans_existing_list_and_is_idempotent() {
        assert_eq!(merge_feature_list("A,,B,A,", &["B"]), "A,B");
        let once = merge_feature_list("A", &["B", "C"]);
        assert_eq!(merge_feature_list(&once, &["B", "C"]), once);
    }
}
