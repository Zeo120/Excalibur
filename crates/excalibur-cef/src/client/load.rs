//! Loading state and back/forward availability for a tab.

use std::sync::Arc;

use cef::{rc::Rc, *};

use super::{CefEvent, ClientContext};

wrap_load_handler! {
    pub struct ExcaliburLoadHandler {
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
