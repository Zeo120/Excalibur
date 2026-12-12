use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
    Arc, Mutex,
};

use cef::{rc::Rc, *};
use excalibur_core::DomainBlocker;

/// Browser-level keyboard shortcuts intercepted before the webview consumes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserShortcut {
    NewTab,
    CloseTab,
    FocusOmnibox,
    ToggleSidebar,
    ToggleBookmark,
    ToggleBookmarksDrawer,
    ToggleHistoryDrawer,
    Reload,
    NextTab,
    PrevTab,
}

/// Events emitted from CEF callbacks to the host UI.
#[derive(Debug, Clone)]
pub enum CefEvent {
    ContextInitialized,
    BrowserCreated {
        tab_id: u64,
    },
    TitleChanged {
        tab_id: u64,
        title: String,
    },
    FaviconUpdated {
        tab_id: u64,
        width: usize,
        height: usize,
        rgba: Vec<u8>,
    },
    AddressChanged {
        tab_id: u64,
        url: String,
    },
    LoadingStateChanged {
        tab_id: u64,
        is_loading: bool,
        can_go_back: bool,
        can_go_forward: bool,
    },
    RequestBlocked {
        tab_id: u64,
        host: String,
    },
    OpenPopup {
        url: String,
    },
    Shortcut(BrowserShortcut),
    BrowserClosed {
        tab_id: u64,
    },
}

/// Shared handle to a single tab's underlying CEF browser.
#[derive(Clone)]
pub struct ExcaliburClientHandle {
    tab_id: u64,
    browser: Arc<Mutex<Option<Browser>>>,
    closing: Arc<AtomicBool>,
}

impl ExcaliburClientHandle {
    pub fn new(tab_id: u64) -> Self {
        Self {
            tab_id,
            browser: Arc::new(Mutex::new(None)),
            closing: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn tab_id(&self) -> u64 {
        self.tab_id
    }

    pub fn browser(&self) -> Option<Browser> {
        self.browser.lock().ok().and_then(|b| b.clone())
    }

    pub fn mark_closing(&self) {
        self.closing.store(true, Ordering::Release);
    }

    pub fn is_closing(&self) -> bool {
        self.closing.load(Ordering::Acquire)
    }

    fn set_browser(&self, browser: Option<Browser>) {
        if let Ok(mut guard) = self.browser.lock() {
            *guard = browser;
        }
    }
}

struct ClientContext {
    tab_id: u64,
    handle: ExcaliburClientHandle,
    blocker: Arc<DomainBlocker>,
    event_tx: Sender<CefEvent>,
    last_favicon_url: Mutex<String>,
    last_page_host: Mutex<String>,
}

pub fn build_client(
    tab_id: u64,
    handle: ExcaliburClientHandle,
    blocker: Arc<DomainBlocker>,
    event_tx: Sender<CefEvent>,
) -> Client {
    let ctx = Arc::new(ClientContext {
        tab_id,
        handle,
        blocker,
        event_tx,
        last_favicon_url: Mutex::new(String::new()),
        last_page_host: Mutex::new(String::new()),
    });
    ExcaliburClient::new(ctx)
}

wrap_client! {
    struct ExcaliburClient {
        ctx: Arc<ClientContext>,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(ExcaliburDisplayHandler::new(self.ctx.clone()))
        }

        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(ExcaliburKeyboardHandler::new(self.ctx.clone()))
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(ExcaliburLifeSpanHandler::new(self.ctx.clone()))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(ExcaliburLoadHandler::new(self.ctx.clone()))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(ExcaliburRequestHandler::new(self.ctx.clone()))
        }
    }
}

wrap_display_handler! {
    struct ExcaliburDisplayHandler {
        ctx: Arc<ClientContext>,
    }

    impl DisplayHandler {
        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            if self.ctx.handle.is_closing() {
                return;
            }
            let title = title.map(CefString::to_string).unwrap_or_default();
            let _ = self.ctx.event_tx.send(CefEvent::TitleChanged {
                tab_id: self.ctx.tab_id,
                title,
            });
        }

        fn on_favicon_urlchange(
            &self,
            browser: Option<&mut Browser>,
            icon_urls: Option<&mut CefStringList>,
        ) {
            if self.ctx.handle.is_closing() {
                return;
            }
            let Some(icon_urls) = icon_urls else {
                return;
            };
            let candidates = read_cef_string_list(icon_urls);
            let chosen = candidates
                .iter()
                .find(|u| !u.is_empty() && !u.to_ascii_lowercase().contains(".svg"))
                .or_else(|| candidates.iter().find(|u| !u.is_empty()))
                .cloned();
            let Some(icon_url) = chosen else {
                return;
            };

            if let Ok(mut last) = self.ctx.last_favicon_url.lock() {
                if *last == icon_url {
                    return;
                }
                *last = icon_url.clone();
            }

            let host = browser
                .and_then(|b| b.host())
                .or_else(|| self.ctx.handle.browser().and_then(|b| b.host()));
            let Some(host) = host else {
                return;
            };
            let url_cef = CefString::from(icon_url.as_str());
            let mut callback = ExcaliburDownloadImageCallback::new(self.ctx.clone());
            host.download_image(Some(&url_cef), 1, 64, 0, Some(&mut callback));
        }

        fn on_address_change(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            if self.ctx.handle.is_closing() {
                return;
            }
            let is_main = frame.is_some_and(|f| cef::ImplFrame::is_main(f) != 0);
            if !is_main {
                return;
            }
            let url = url.map(CefString::to_string).unwrap_or_default();
            let host = url_host(&url);
            if let Ok(mut prev_host) = self.ctx.last_page_host.lock() {
                if *prev_host != host {
                    *prev_host = host;
                    if let Ok(mut last_icon) = self.ctx.last_favicon_url.lock() {
                        last_icon.clear();
                    }
                }
            }
            let _ = self.ctx.event_tx.send(CefEvent::AddressChanged {
                tab_id: self.ctx.tab_id,
                url,
            });
        }
    }
}

wrap_life_span_handler! {
    struct ExcaliburLifeSpanHandler {
        ctx: Arc<ClientContext>,
    }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            // Only honor popups caused by a real user action, and only for web URLs, so
            // pages cannot spam tabs or reach file:// / chrome:// / devtools:// via window.open.
            if user_gesture != 0 {
                if let Some(url) = target_url.map(CefString::to_string) {
                    if is_allowed_popup_url(&url) {
                        let _ = self.ctx.event_tx.send(CefEvent::OpenPopup { url });
                    }
                }
            }
            // Cancel Chromium's standalone popup window so Excalibur opens it as a managed tab.
            1
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if self.ctx.handle.is_closing() {
                // Tab was closed or put to sleep while browser creation was in flight.
                if let Some(host) = browser.and_then(|b| b.host()) {
                    host.close_browser(1);
                }
                return;
            }
            self.ctx.handle.set_browser(browser.cloned());
            let _ = self.ctx.event_tx.send(CefEvent::BrowserCreated {
                tab_id: self.ctx.tab_id,
            });
        }

        fn do_close(&self, browser: Option<&mut Browser>) -> ::std::os::raw::c_int {
            // Destroy only the embedded child view so closing or sleeping one tab
            // never posts WM_CLOSE to the host window.
            #[cfg(target_os = "windows")]
            {
                if let Some(hwnd) = browser.and_then(|b| b.host()).map(|h| h.window_handle().0) {
                    if !hwnd.is_null() {
                        unsafe {
                            windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd as _);
                        }
                    }
                }
                1
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = browser;
                0
            }
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            self.ctx.handle.set_browser(None);
            let _ = self.ctx.event_tx.send(CefEvent::BrowserClosed {
                tab_id: self.ctx.tab_id,
            });
        }
    }
}

wrap_keyboard_handler! {
    struct ExcaliburKeyboardHandler {
        ctx: Arc<ClientContext>,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut sys::MSG>,
            is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let Some(event) = event else {
                return 0;
            };
            if event.type_ != KeyEventType::RAWKEYDOWN && event.type_ != KeyEventType::KEYDOWN {
                return 0;
            }

            let ctrl_flag = sys::cef_event_flags_t::CEF_EVENTFLAG_CONTROL_DOWN.0 as u32;
            let cmd_flag = sys::cef_event_flags_t::CEF_EVENTFLAG_COMMAND_DOWN.0 as u32;
            let shift_flag = sys::cef_event_flags_t::CEF_EVENTFLAG_SHIFT_DOWN.0 as u32;
            let alt_flag = sys::cef_event_flags_t::CEF_EVENTFLAG_ALT_DOWN.0 as u32;

            let cmd = (event.modifiers & (ctrl_flag | cmd_flag)) != 0
                && (event.modifiers & alt_flag) == 0;
            let alt = (event.modifiers & alt_flag) != 0
                && (event.modifiers & (ctrl_flag | cmd_flag)) == 0;
            let shift = (event.modifiers & shift_flag) != 0;

            let shortcut = shortcut_for_key(event.windows_key_code, cmd, alt, shift);

            if let Some(shortcut) = shortcut {
                if let Some(flag) = is_keyboard_shortcut {
                    *flag = 1;
                }
                let _ = self.ctx.event_tx.send(CefEvent::Shortcut(shortcut));
                return 1;
            }
            0
        }
    }
}

wrap_load_handler! {
    struct ExcaliburLoadHandler {
        ctx: Arc<ClientContext>,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            _browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            can_go_back: ::std::os::raw::c_int,
            can_go_forward: ::std::os::raw::c_int,
        ) {
            if self.ctx.handle.is_closing() {
                return;
            }
            let _ = self.ctx.event_tx.send(CefEvent::LoadingStateChanged {
                tab_id: self.ctx.tab_id,
                is_loading: is_loading != 0,
                can_go_back: can_go_back != 0,
                can_go_forward: can_go_forward != 0,
            });
        }
    }
}

wrap_request_handler! {
    struct ExcaliburRequestHandler {
        ctx: Arc<ClientContext>,
    }

    impl RequestHandler {
        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            let is_main_nav =
                is_navigation != 0 && frame.is_some_and(|f| cef::ImplFrame::is_main(f) != 0);
            if is_main_nav {
                return None;
            }
            Some(ExcaliburResourceRequestHandler::new(self.ctx.clone()))
        }
    }
}

wrap_resource_request_handler! {
    struct ExcaliburResourceRequestHandler {
        ctx: Arc<ClientContext>,
    }

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(request) = request else {
                return ReturnValue::CONTINUE;
            };
            let url = CefString::from(&request.url()).to_string();
            if let Some(host) = self.ctx.blocker.should_block_url(&url) {
                let _ = self.ctx.event_tx.send(CefEvent::RequestBlocked {
                    tab_id: self.ctx.tab_id,
                    host,
                });
                return ReturnValue::CANCEL;
            }
            ReturnValue::CONTINUE
        }
    }
}

wrap_download_image_callback! {
    struct ExcaliburDownloadImageCallback {
        ctx: Arc<ClientContext>,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(
            &self,
            _image_url: Option<&CefString>,
            _http_status_code: ::std::os::raw::c_int,
            image: Option<&mut Image>,
        ) {
            if self.ctx.handle.is_closing() {
                return;
            }
            let Some(image) = image else {
                return;
            };
            let mut width: ::std::os::raw::c_int = 0;
            let mut height: ::std::os::raw::c_int = 0;
            let Some(bin) = image.as_bitmap(
                1.0,
                ColorType::default(),
                AlphaType::POSTMULTIPLIED,
                Some(&mut width),
                Some(&mut height),
            ) else {
                return;
            };
            let (Ok(w), Ok(h)) = (usize::try_from(width), usize::try_from(height)) else {
                return;
            };
            if w == 0 || h == 0 {
                return;
            }
            let expected = w.saturating_mul(h).saturating_mul(4);
            let size = bin.size();
            if size < expected {
                return;
            }
            let mut rgba = vec![0u8; size];
            let read = bin.data(Some(&mut rgba), 0);
            rgba.truncate(expected.min(read));
            if rgba.len() == expected {
                let _ = self.ctx.event_tx.send(CefEvent::FaviconUpdated {
                    tab_id: self.ctx.tab_id,
                    width: w,
                    height: h,
                    rgba,
                });
            }
        }
    }
}

fn read_cef_string_list(list: &mut CefStringList) -> Vec<String> {
    let raw: *mut sys::_cef_string_list_t = list.into();
    if raw.is_null() {
        return Vec::new();
    }
    let mut out = Vec::new();
    unsafe {
        let count = sys::cef_string_list_size(raw);
        for i in 0..count {
            let mut value = std::mem::zeroed();
            if sys::cef_string_list_value(raw, i, &mut value) != 0 {
                out.push(CefString::from(std::ptr::from_ref(&value)).to_string());
            }
        }
    }
    out
}

// Windows virtual-key codes used by browser shortcuts.
const VK_TAB: i32 = 0x09;
const VK_B: i32 = 0x42;
const VK_D: i32 = 0x44;
const VK_H: i32 = 0x48;
const VK_L: i32 = 0x4C;
const VK_R: i32 = 0x52;
const VK_S: i32 = 0x53;
const VK_T: i32 = 0x54;
const VK_W: i32 = 0x57;
const VK_F5: i32 = 0x74;
const VK_OEM_5_BACKSLASH: i32 = 0xDC;

/// Maps a key press and its modifier state to a browser-level shortcut, if any.
///
/// `cmd` is Ctrl (or Command on macOS) without Alt; `alt` is Alt without Ctrl/Command.
fn shortcut_for_key(key_code: i32, cmd: bool, alt: bool, shift: bool) -> Option<BrowserShortcut> {
    if key_code == VK_F5 {
        return Some(BrowserShortcut::Reload);
    }
    if alt && !shift && key_code == VK_S {
        return Some(BrowserShortcut::ToggleSidebar);
    }
    if !cmd {
        return None;
    }
    match (key_code, shift) {
        (VK_T, false) => Some(BrowserShortcut::NewTab),
        (VK_W, false) => Some(BrowserShortcut::CloseTab),
        (VK_L, false) => Some(BrowserShortcut::FocusOmnibox),
        (VK_OEM_5_BACKSLASH, false) => Some(BrowserShortcut::ToggleSidebar),
        (VK_D, false) => Some(BrowserShortcut::ToggleBookmark),
        (VK_B, false) => Some(BrowserShortcut::ToggleBookmarksDrawer),
        (VK_H, false) => Some(BrowserShortcut::ToggleHistoryDrawer),
        (VK_R, _) => Some(BrowserShortcut::Reload),
        (VK_TAB, true) => Some(BrowserShortcut::PrevTab),
        (VK_TAB, false) => Some(BrowserShortcut::NextTab),
        _ => None,
    }
}

fn is_allowed_popup_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower == "about:blank"
}

fn url_host(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_keys_to_shortcuts() {
        assert_eq!(
            shortcut_for_key(VK_F5, false, false, false),
            Some(BrowserShortcut::Reload)
        );
        assert_eq!(
            shortcut_for_key(VK_T, true, false, false),
            Some(BrowserShortcut::NewTab)
        );
        assert_eq!(shortcut_for_key(VK_T, false, false, false), None);
        assert_eq!(
            shortcut_for_key(VK_TAB, true, false, true),
            Some(BrowserShortcut::PrevTab)
        );
        assert_eq!(
            shortcut_for_key(VK_S, false, true, false),
            Some(BrowserShortcut::ToggleSidebar)
        );
    }

    #[test]
    fn popup_urls_are_limited_to_web_schemes() {
        assert!(is_allowed_popup_url("https://example.com"));
        assert!(is_allowed_popup_url("HTTP://example.com"));
        assert!(is_allowed_popup_url("about:blank"));
        assert!(!is_allowed_popup_url("file:///etc/passwd"));
        assert!(!is_allowed_popup_url("chrome://settings"));
        assert!(!is_allowed_popup_url("javascript:alert(1)"));
    }
}
