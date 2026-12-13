//! `CefRuntime`: message pumping, per-tab browser creation, visibility, navigation and shutdown.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use cef::{
    browser_host_create_browser, do_message_loop_work, shutdown, Browser, BrowserSettings,
    CefString, ImplBrowser, ImplBrowserHost, ImplFrame, Rect, WindowInfo,
};
use excalibur_core::DomainBlocker;
use raw_window_handle::RawWindowHandle;

use crate::app::SharedAppState;
use crate::{bootstrap::CefLibraryGuard, client, platform::*, CefEvent, ExcaliburClientHandle};

/// Controls CEF initialization, message pumping, and browser instances.
pub struct CefRuntime {
    pub(crate) _library_guard: CefLibraryGuard,
    pub(crate) ephemeral_cache_dir: Option<std::path::PathBuf>,
    pub(crate) shared_state: Arc<SharedAppState>,
    pub(crate) blocker: Arc<DomainBlocker>,
    pub(crate) event_rx: std::sync::mpsc::Receiver<CefEvent>,
    pub(crate) event_tx: std::sync::mpsc::Sender<CefEvent>,
    pub(crate) browsers: Arc<Mutex<Vec<ExcaliburClientHandle>>>,
    pub(crate) closing_browsers: Arc<Mutex<Vec<ExcaliburClientHandle>>>,
    pub(crate) shutdown_done: AtomicBool,
    pub(crate) native_pump: NativePump,
    pub(crate) sandboxed: bool,
}

impl CefRuntime {
    /// Whether pages run inside Chromium's sandbox.
    pub fn is_sandboxed(&self) -> bool {
        self.sandboxed
    }

    /// Returns the shared domain blocker used by CEF resource request handlers.
    pub fn blocker(&self) -> &Arc<DomainBlocker> {
        &self.blocker
    }
    /// Registers a callback invoked when CEF schedules message-pump work.
    pub fn set_wake_callback(&self, cb: Arc<dyn Fn(i64) + Send + Sync>) {
        self.shared_state.set_wake_callback(cb);
    }

    /// Returns `true` once CEF has fired `on_context_initialized`.
    pub fn is_context_ready(&self) -> bool {
        self.shared_state.is_context_ready()
    }

    /// Records whether the host omnibox currently owns keyboard focus.
    pub fn set_omnibox_focused(&self, focused: bool) {
        self.shared_state.set_omnibox_focused(focused);
    }

    /// Advances CEF's message loop work on the UI thread.
    pub fn pump_work(&self) {
        if !self.shared_state.multi_threaded() && !self.shutdown_done.load(Ordering::Acquire) {
            self.native_pump.pump();
            do_message_loop_work();
        }
    }

    /// Drains pending CEF events without blocking.
    pub fn poll_events(&self) -> impl Iterator<Item = CefEvent> + '_ {
        self.event_rx.try_iter()
    }

    /// Returns the next pending CEF event, if any.
    pub fn try_recv_event(&self) -> Result<CefEvent, std::sync::mpsc::TryRecvError> {
        self.event_rx.try_recv()
    }

    /// Creates a child Chromium browser embedded inside `parent` at physical `bounds`.
    pub fn create_child_browser(
        &self,
        tab_id: u64,
        parent: RawWindowHandle,
        bounds: (i32, i32, i32, i32),
        url: &str,
    ) -> Result<ExcaliburClientHandle, String> {
        let parent_handle = raw_handle_to_cef(parent)?;
        let handle = ExcaliburClientHandle::new(tab_id);
        let mut client = client::build_client(
            tab_id,
            handle.clone(),
            self.blocker.clone(),
            self.event_tx.clone(),
            self.shared_state.clone(),
        );

        let (x, y, width, height) = child_bounds(parent_handle, bounds);
        let cef_rect = Rect {
            x,
            y,
            width: width.max(1),
            height: height.max(1),
        };
        let window_info = WindowInfo {
            runtime_style: cef::RuntimeStyle::ALLOY,
            ..Default::default()
        }
        .set_as_child(parent_handle, &cef_rect);
        let browser_settings = BrowserSettings::default();
        let url_cef = CefString::from(url);

        let created = browser_host_create_browser(
            Some(&window_info),
            Some(&mut client),
            Some(&url_cef),
            Some(&browser_settings),
            None,
            None,
        );
        if created != 1 {
            return Err("browser_host_create_browser returned 0".to_owned());
        }

        if let Ok(mut list) = self.browsers.lock() {
            list.push(handle.clone());
        }
        Ok(handle)
    }

    /// Returns `true` if `tab_id` currently has a spawned CEF browser handle.
    pub fn has_browser(&self, tab_id: u64) -> bool {
        self.browsers
            .lock()
            .ok()
            .is_some_and(|list| list.iter().any(|h| h.tab_id() == tab_id))
    }

    /// Moves OS keyboard focus back to the parent host window when interacting with browser chrome.
    pub fn focus_host_window(&self, parent: RawWindowHandle) {
        focus_native_parent(parent);
    }

    /// Gives focus to the child browser view for `tab_id` when active.
    pub fn focus_browser(&self, tab_id: u64) {
        self.with_browser(tab_id, |browser| {
            if let Some(host) = browser.host() {
                host.set_focus(1);
            }
        });
    }

    /// Shows or hides the child browser view for `tab_id` and notifies Chromium compositor.
    pub fn set_browser_visible(&self, tab_id: u64, visible: bool) {
        self.with_browser(tab_id, |browser| {
            let Some(host) = browser.host() else {
                return;
            };
            host.was_hidden(i32::from(!visible));
            set_native_child_visible(&host, visible);
            if visible {
                host.was_resized();
            }
        });
    }

    /// Requests closure of the CEF browser associated with `tab_id`.
    pub fn close_browser(&self, tab_id: u64) {
        let mut removed = Vec::new();
        if let Ok(mut list) = self.browsers.lock() {
            let mut idx = 0;
            while idx < list.len() {
                if list[idx].tab_id() == tab_id {
                    removed.push(list.swap_remove(idx));
                } else {
                    idx += 1;
                }
            }
        }

        for handle in removed {
            handle.mark_closing();
            if let Some(browser) = handle.browser() {
                if let Some(host) = browser.host() {
                    host.close_browser(1);
                }
            }
            if handle.browser().is_some() {
                if let Ok(mut closing) = self.closing_browsers.lock() {
                    closing.push(handle);
                }
            }
        }
    }

    /// Starts closing every tab's browser, as the first step of closing the window.
    pub fn close_all_browsers(&self) {
        let ids: Vec<u64> = self
            .browsers
            .lock()
            .map(|list| list.iter().map(ExcaliburClientHandle::tab_id).collect())
            .unwrap_or_default();
        for id in ids {
            self.close_browser(id);
        }
    }

    /// Whether any browser, live or closing, still exists.
    pub fn any_browser_alive(&self) -> bool {
        let live = self
            .browsers
            .lock()
            .is_ok_and(|list| list.iter().any(|h| h.browser().is_some()));
        live || self
            .closing_browsers
            .lock()
            .is_ok_and(|list| list.iter().any(|h| h.browser().is_some()))
    }

    /// Removes closed handles whose underlying CEF browser has already finished closing.
    ///
    /// A handle still waiting for its browser (a tab woken right after it slept) has no browser
    /// yet either, so only handles that went through closing are dropped from the live list.
    pub fn prune_closed(&self, tab_id: u64) {
        if let Ok(mut list) = self.browsers.lock() {
            list.retain(|h| h.tab_id() != tab_id || !h.is_closing());
        }
        if let Ok(mut closing) = self.closing_browsers.lock() {
            closing.retain(|h| h.tab_id() != tab_id || h.browser().is_some());
        }
    }

    /// Navigates the browser associated with `tab_id` to `url`.
    pub fn navigate(&self, tab_id: u64, url: &str) {
        self.with_browser(tab_id, |browser| {
            if let Some(frame) = browser.main_frame() {
                let target = CefString::from(url);
                frame.load_url(Some(&target));
            }
        });
    }

    /// Navigates backward in history for `tab_id`.
    pub fn go_back(&self, tab_id: u64) {
        self.with_browser(tab_id, |browser| browser.go_back());
    }

    /// Navigates forward in history for `tab_id`.
    pub fn go_forward(&self, tab_id: u64) {
        self.with_browser(tab_id, |browser| browser.go_forward());
    }

    /// Reloads `tab_id`.
    pub fn reload(&self, tab_id: u64) {
        self.with_browser(tab_id, |browser| browser.reload());
    }

    /// Stops loading `tab_id`.
    pub fn stop_load(&self, tab_id: u64) {
        self.with_browser(tab_id, |browser| browser.stop_load());
    }

    /// Resizes and repositions the child browser viewport for `tab_id`.
    pub fn resize_browser(&self, tab_id: u64, x: i32, y: i32, width: i32, height: i32) {
        self.with_browser(tab_id, |browser| {
            let Some(host) = browser.host() else {
                return;
            };
            resize_native_child(&host, x, y, width.max(1), height.max(1));
            host.notify_move_or_resize_started();
            host.was_resized();
        });
    }

    /// Closes all active browsers and shuts down CEF cleanly.
    pub fn shutdown_cleanly(&self) {
        if self.shutdown_done.swap(true, Ordering::AcqRel) {
            return;
        }

        let mut handles: Vec<ExcaliburClientHandle> = self
            .browsers
            .lock()
            .map(|list| list.clone())
            .unwrap_or_default();
        if let Ok(closing) = self.closing_browsers.lock() {
            handles.extend(closing.iter().cloned());
        }

        for handle in &handles {
            handle.mark_closing();
            if let Some(browser) = handle.browser() {
                if let Some(host) = browser.host() {
                    host.close_browser(1);
                }
            }
        }

        for _ in 0..200 {
            // Chromium's X and IPC sources live on GLib; without them the closes never finish.
            if !self.shared_state.multi_threaded() {
                self.native_pump.pump();
                do_message_loop_work();
            }
            let all_closed = handles.iter().all(|h| h.browser().is_none());
            if all_closed {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        if let Ok(mut list) = self.browsers.lock() {
            list.clear();
        }
        if let Ok(mut closing) = self.closing_browsers.lock() {
            closing.clear();
        }
        drop(handles);

        shutdown();
        if let Some(dir) = &self.ephemeral_cache_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    fn with_browser(&self, tab_id: u64, f: impl FnOnce(Browser)) {
        let browser = self.browsers.lock().ok().and_then(|list| {
            list.iter()
                .find(|h| h.tab_id() == tab_id)
                .and_then(|h| h.browser())
        });
        if let Some(browser) = browser {
            f(browser);
        }
    }
}

impl Drop for CefRuntime {
    fn drop(&mut self) {
        self.shutdown_cleanly();
    }
}
