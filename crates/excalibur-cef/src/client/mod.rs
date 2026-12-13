//! Per-tab CEF client: the events it sends to the UI, the shared tab handle, and the
//! handler set (one file per CEF handler) wired up by `build_client`.

use std::sync::{
    atomic::{AtomicBool, AtomicU32, Ordering},
    mpsc::Sender,
    Arc, Mutex,
};

use cef::{rc::Rc, *};
use excalibur_core::DomainBlocker;

use crate::app::SharedAppState;

pub mod dialog;
mod display;
mod download;
mod favicon;
mod focus;
mod keyboard;
mod life_span;
mod load;
mod request;

use dialog::{ExcaliburDialogHandler, FileDialogRequest};
use display::ExcaliburDisplayHandler;
use download::ExcaliburDownloadHandler;
use focus::ExcaliburFocusHandler;
use keyboard::ExcaliburKeyboardHandler;
use life_span::ExcaliburLifeSpanHandler;
use load::ExcaliburLoadHandler;
use request::{ExcaliburRequestHandler, ExcaliburResourceRequestHandler};

/// Browser-level keyboard shortcuts intercepted before the webview consumes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserShortcut {
    NewTab,
    CloseTab,
    FocusOmnibox,
    ToggleSidebar,
    ToggleHistoryDrawer,
    Reload,
    NextTab,
    PrevTab,
    GoToTab(u8),
    Back,
    Forward,
    ReopenClosedTab,
}

/// Keys the page would otherwise consume while the omnibox owns focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostKeyCode {
    Backspace,
    Delete,
    Enter,
    Escape,
    Tab,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    A,
    C,
    X,
    Z,
    Paste,
}

/// One key event forwarded from CEF to the host UI.
#[derive(Debug, Clone)]
pub enum HostKey {
    Text(String),
    Key {
        code: HostKeyCode,
        pressed: bool,
        ctrl: bool,
        shift: bool,
    },
}

/// Events emitted from CEF callbacks to the host UI.
#[derive(Debug)]
pub enum CefEvent {
    FileDialog {
        tab_id: u64,
        request: FileDialogRequest,
    },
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
    LoadProgress {
        tab_id: u64,
        progress: f32,
    },
    RequestBlocked {
        tab_id: u64,
    },
    PageFocused {
        tab_id: u64,
        by_click: bool,
    },
    OpenPopup {
        url: String,
    },
    Shortcut(BrowserShortcut),
    HostKey(HostKey),
    BrowserClosed {
        tab_id: u64,
    },
    /// A download started, progressed or ended; `name` is the file name saved.
    Download {
        name: String,
        percent: i32,
        state: DownloadState,
    },
}

/// Where a download stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    InProgress,
    Complete,
    Failed,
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
    state: Arc<SharedAppState>,
    last_favicon_url: Mutex<String>,
    last_page_host: Mutex<String>,
    last_progress_bits: AtomicU32,
}

pub fn build_client(
    tab_id: u64,
    handle: ExcaliburClientHandle,
    blocker: Arc<DomainBlocker>,
    event_tx: Sender<CefEvent>,
    state: Arc<SharedAppState>,
) -> Client {
    let ctx = Arc::new(ClientContext {
        tab_id,
        handle,
        blocker,
        event_tx,
        state,
        last_favicon_url: Mutex::new(String::new()),
        last_page_host: Mutex::new(String::new()),
        last_progress_bits: AtomicU32::new(0.0f32.to_bits()),
    });
    let resource_handler = ExcaliburResourceRequestHandler::new(ctx.clone());
    ExcaliburClient::new(ctx, resource_handler)
}

wrap_client! {
    struct ExcaliburClient {
        ctx: Arc<ClientContext>,
        resource_handler: ResourceRequestHandler,
    }

    impl Client {
        fn dialog_handler(&self) -> Option<DialogHandler> {
            Some(ExcaliburDialogHandler::new(self.ctx.clone()))
        }

        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(ExcaliburDisplayHandler::new(self.ctx.clone()))
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(ExcaliburDownloadHandler::new(self.ctx.clone()))
        }

        fn focus_handler(&self) -> Option<FocusHandler> {
            Some(ExcaliburFocusHandler::new(self.ctx.clone()))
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
            Some(ExcaliburRequestHandler::new(
                self.ctx.clone(),
                self.resource_handler.clone(),
            ))
        }
    }
}

pub(super) fn read_cef_string_list(list: &mut CefStringList) -> Vec<String> {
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
            // cef_string_list_value hands back a copy that the caller owns.
            sys::cef_string_utf16_clear(&mut value);
        }
    }
    out
}

pub(super) fn url_host(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Writes the host of a UTF-16 URL into `buf` as lower-case ASCII and returns it.
///
/// Returns `None` for non-hierarchical URLs, non-ASCII hosts and hosts longer than `buf`.
/// Nothing is allocated, so the request hot path can check the blocker without a `String`.
pub(super) fn lower_host_into<'a>(units: &[u16], buf: &'a mut [u8; 256]) -> Option<&'a str> {
    const SLASH: u16 = b'/' as u16;
    const COLON: u16 = b':' as u16;
    const AT: u16 = b'@' as u16;
    const DOT: u16 = b'.' as u16;

    let mut i = 0;
    while i < units.len() && units[i] != COLON {
        i += 1;
    }
    if units.get(i + 1) != Some(&SLASH) || units.get(i + 2) != Some(&SLASH) {
        return None;
    }
    let mut start = i + 3;
    let mut end = start;
    while end < units.len() && !matches!(units[end], 0x2F | 0x3F | 0x23) {
        end += 1;
    }

    if let Some(at) = units[start..end].iter().rposition(|&unit| unit == AT) {
        start += at + 1;
    }
    let mut host_end = end;
    if units.get(start) == Some(&(b'[' as u16)) {
        start += 1;
        host_end = units[start..end]
            .iter()
            .position(|&unit| unit == b']' as u16)
            .map_or(end, |offset| start + offset);
    } else if let Some(colon) = units[start..end].iter().position(|&unit| unit == COLON) {
        host_end = start + colon;
    }
    while host_end > start && units[host_end - 1] == DOT {
        host_end -= 1;
    }

    let host = &units[start..host_end];
    if host.is_empty() || host.len() > buf.len() {
        return None;
    }
    for (dst, &src) in buf.iter_mut().zip(host) {
        if src > u16::from(u8::MAX) {
            return None;
        }
        *dst = (src as u8).to_ascii_lowercase();
    }
    std::str::from_utf8(&buf[..host.len()]).ok()
}

#[cfg(test)]
mod tests {
    use super::lower_host_into;

    fn host(url: &str) -> Option<String> {
        let units: Vec<u16> = url.encode_utf16().collect();
        let mut buf = [0u8; 256];
        lower_host_into(&units, &mut buf).map(str::to_owned)
    }

    #[test]
    fn utf16_host_extraction_is_lowercase_and_port_free() {
        assert_eq!(
            host("https://PIXEL.ADS.DoubleClick.NET:443/img.gif"),
            Some("pixel.ads.doubleclick.net".to_owned())
        );
        assert_eq!(
            host("https://user:pass@example.com/path?q=1#frag"),
            Some("example.com".to_owned())
        );
        assert_eq!(
            host("https://example.com./"),
            Some("example.com".to_owned())
        );
        assert_eq!(host("about:blank"), None);
        assert_eq!(host("https://exämple.com/"), None);
    }
}
