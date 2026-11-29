pub mod app;
pub mod client;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use cef::{
    api_hash, args::Args, browser_host_create_browser, do_message_loop_work, execute_process,
    initialize, shutdown, sys, Browser, BrowserSettings, CefString, ImplBrowser, ImplBrowserHost,
    ImplCommandLine, ImplFrame, Rect, Settings, WindowInfo,
};
use excalibur_core::{BrowserConfig, DomainBlocker};
use raw_window_handle::RawWindowHandle;

use app::{ExcaliburApp, SharedAppState};
pub use client::{BrowserShortcut, CefEvent, ExcaliburClientHandle};

#[cfg(target_os = "macos")]
pub type CefLibraryGuard = cef::library_loader::LibraryLoader;
#[cfg(not(target_os = "macos"))]
pub struct CefLibraryGuard;

/// Controls CEF initialization, message pumping, and browser instances.
pub struct CefRuntime {
    _library_guard: CefLibraryGuard,
    cache_dir: std::path::PathBuf,
    shared_state: Arc<SharedAppState>,
    blocker: Arc<DomainBlocker>,
    event_rx: std::sync::mpsc::Receiver<CefEvent>,
    event_tx: std::sync::mpsc::Sender<CefEvent>,
    browsers: Arc<Mutex<Vec<ExcaliburClientHandle>>>,
    closing_browsers: Arc<Mutex<Vec<ExcaliburClientHandle>>>,
    shutdown_done: AtomicBool,
}

/// Result of early process startup.
pub enum StartupOutcome {
    /// Current process was a Chromium helper sub-process and has finished.
    SubprocessExited(i32),
    /// Current process is the main browser process and CEF is initialized.
    BrowserInitialized(CefRuntime),
}

/// Initializes the CEF API, handles helper sub-processes, or boots the main browser process.
pub fn bootstrap_cef(config: &BrowserConfig) -> Result<StartupOutcome, String> {
    #[cfg(target_os = "macos")]
    let library_guard = {
        let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
        let loader = cef::library_loader::LibraryLoader::new(&exe, false);
        if !loader.load() {
            return Err("Failed to load Chromium Embedded Framework library".to_owned());
        }
        loader
    };
    #[cfg(not(target_os = "macos"))]
    let library_guard = CefLibraryGuard;

    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);

    let args = Args::new();
    let Some(cmd_line) = args.as_cmd_line() else {
        return Err("Failed to parse CEF command line arguments".to_owned());
    };

    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let shared_state = Arc::new(SharedAppState::new(config.clone(), event_tx.clone()));
    let mut app = ExcaliburApp::new(shared_state.clone());

    let type_switch = CefString::from("type");
    let is_browser_process = cmd_line.has_switch(Some(&type_switch)) != 1;

    let sub_ret = execute_process(
        Some(args.as_main_args()),
        Some(&mut app),
        std::ptr::null_mut(),
    );
    if !is_browser_process {
        return Ok(StartupOutcome::SubprocessExited(sub_ret.max(0)));
    }
    if sub_ret >= 0 {
        return Ok(StartupOutcome::SubprocessExited(sub_ret));
    }

    let cache_dir =
        std::env::temp_dir().join(format!("excalibur_cef_cache_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&cache_dir);
    let root_cache_path = CefString::from(cache_dir.to_string_lossy().as_ref());
    let log_path = std::env::temp_dir().join("excalibur_cef.log");
    let log_file = CefString::from(log_path.to_string_lossy().as_ref());

    let settings = Settings {
        no_sandbox: 1,
        external_message_pump: 1,
        persist_session_cookies: 0,
        root_cache_path,
        log_file,
        log_severity: cef::LogSeverity::WARNING,
        ..Default::default()
    };

    let init_ok = initialize(
        Some(args.as_main_args()),
        Some(&settings),
        Some(&mut app),
        std::ptr::null_mut(),
    );
    if init_ok != 1 {
        let exit_code = cef::get_exit_code();
        let _ = std::fs::remove_dir_all(&cache_dir);
        #[cfg(target_os = "windows")]
        if exit_code == sys::cef_resultcode_t::CEF_RESULT_CODE_NORMAL_EXIT_AUTO_DE_ELEVATED as i32 {
            return Ok(StartupOutcome::SubprocessExited(38));
        }
        return Err(format!("cef::initialize failed (exit_code={exit_code})"));
    }

    Ok(StartupOutcome::BrowserInitialized(CefRuntime {
        _library_guard: library_guard,
        cache_dir,
        shared_state,
        blocker: Arc::new(DomainBlocker::new(config.ad_block_enabled)),
        event_rx,
        event_tx,
        browsers: Arc::new(Mutex::new(Vec::new())),
        closing_browsers: Arc::new(Mutex::new(Vec::new())),
        shutdown_done: AtomicBool::new(false),
    }))
}

impl CefRuntime {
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

    /// Advances CEF's message loop work on the UI thread.
    pub fn pump_work(&self) {
        if !self.shutdown_done.load(Ordering::Acquire) {
            do_message_loop_work();
        }
    }

    /// Drains pending CEF events without blocking.
    pub fn poll_events(&self) -> Vec<CefEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            events.push(ev);
        }
        events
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
        );

        let cef_rect = Rect {
            x: bounds.0,
            y: bounds.1,
            width: bounds.2.max(1),
            height: bounds.3.max(1),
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

    /// Removes closed handles whose underlying CEF browser has already finished closing.
    pub fn prune_closed(&self, tab_id: u64) {
        if let Ok(mut list) = self.browsers.lock() {
            list.retain(|h| h.tab_id() != tab_id || h.browser().is_some());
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
            do_message_loop_work();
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
        let _ = std::fs::remove_dir_all(&self.cache_dir);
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

fn raw_handle_to_cef(handle: RawWindowHandle) -> Result<sys::cef_window_handle_t, String> {
    match handle {
        #[cfg(target_os = "windows")]
        RawWindowHandle::Win32(win32) => Ok(sys::HWND(
            std::ptr::without_provenance_mut::<std::ffi::c_void>(win32.hwnd.get() as usize).cast(),
        )),
        #[cfg(target_os = "macos")]
        RawWindowHandle::AppKit(appkit) => Ok(appkit.ns_view.as_ptr() as sys::cef_window_handle_t),
        #[cfg(target_os = "linux")]
        RawWindowHandle::Xlib(xlib) => Ok(xlib.window as sys::cef_window_handle_t),
        _ => Err("Unsupported native window handle for CEF child embedding".to_owned()),
    }
}

#[cfg(target_os = "windows")]
fn resize_native_child(host: &cef::BrowserHost, x: i32, y: i32, width: i32, height: i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
    let hwnd = host.window_handle().0;
    if !hwnd.is_null() {
        unsafe {
            SetWindowPos(
                hwnd as _,
                std::ptr::null_mut(),
                x,
                y,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

#[cfg(target_os = "windows")]
fn set_native_child_visible(host: &cef::BrowserHost, visible: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOWNA};
    let hwnd = host.window_handle().0;
    if !hwnd.is_null() {
        unsafe {
            ShowWindow(hwnd as _, if visible { SW_SHOWNA } else { SW_HIDE });
        }
    }
}

#[cfg(target_os = "windows")]
fn focus_native_parent(handle: RawWindowHandle) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
    if let RawWindowHandle::Win32(win32) = handle {
        let hwnd = win32.hwnd.get() as *mut std::ffi::c_void;
        if !hwnd.is_null() {
            unsafe {
                if GetFocus() != hwnd {
                    SetFocus(hwnd);
                }
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn focus_native_parent(_handle: RawWindowHandle) {}

#[cfg(not(target_os = "windows"))]
fn set_native_child_visible(_host: &cef::BrowserHost, _visible: bool) {}

#[cfg(not(target_os = "windows"))]
fn resize_native_child(_host: &cef::BrowserHost, _x: i32, _y: i32, _width: i32, _height: i32) {}
