//! Per-tab CEF client: the events it sends to the UI, the shared tab handle, and the
//! handler set (one file per CEF handler) wired up by `build_client`.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
    Arc, Mutex,
};

use cef::{rc::Rc, *};
use excalibur_core::DomainBlocker;

use crate::app::SharedAppState;

mod display;
mod favicon;
mod focus;
mod keyboard;
mod life_span;
mod load;
mod request;

use display::ExcaliburDisplayHandler;
use focus::ExcaliburFocusHandler;
use keyboard::ExcaliburKeyboardHandler;
use life_span::ExcaliburLifeSpanHandler;
use load::ExcaliburLoadHandler;
use request::ExcaliburRequestHandler;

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
    LoadProgress {
        tab_id: u64,
        progress: f32,
    },
    RequestBlocked {
        tab_id: u64,
        host: String,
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
            Some(ExcaliburRequestHandler::new(self.ctx.clone()))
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
