//! Tab creation/closing, and popups (only user-initiated web URLs open as new tabs).

use std::sync::Arc;

use cef::{rc::Rc, *};

use super::{CefEvent, ClientContext};

wrap_life_span_handler! {
    pub struct ExcaliburLifeSpanHandler {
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
            // never closes the host window (WM_CLOSE on Windows, a top-level close on X11).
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
            #[cfg(target_os = "linux")]
            {
                if let Some(host) = browser.and_then(|b| b.host()) {
                    crate::native::destroy_native_child(&host);
                }
                1
            }
            #[cfg(not(any(target_os = "windows", target_os = "linux")))]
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

fn is_allowed_popup_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower == "about:blank"
}

#[cfg(test)]
mod tests {
    use super::*;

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
