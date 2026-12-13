//! Tells the host when a page takes keyboard focus, and whether a click caused it.
//! While the omnibox owns focus, the keyboard handler forwards keys to it, so pages may
//! keep X focus without swallowing what the user types.

use std::sync::Arc;

use cef::{rc::Rc, *};

use super::{CefEvent, ClientContext};

wrap_focus_handler! {
    pub struct ExcaliburFocusHandler {
        ctx: Arc<ClientContext>,
    }

    impl FocusHandler {
        fn on_got_focus(&self, _browser: Option<&mut Browser>) {
            let _ = self.ctx.event_tx.send(CefEvent::PageFocused {
                tab_id: self.ctx.tab_id,
                by_click: crate::platform::pointer_button_down(),
            });
        }
    }
}
