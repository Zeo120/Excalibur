//! Subresource requests: cancels ones the domain blocker matches.

use std::sync::Arc;

use cef::{rc::Rc, *};

use super::{lower_host_into, CefEvent, ClientContext};

wrap_request_handler! {
    pub struct ExcaliburRequestHandler {
        ctx: Arc<ClientContext>,
        resource_handler: ResourceRequestHandler,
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
            Some(self.resource_handler.clone())
        }
    }
}

wrap_resource_request_handler! {
    pub struct ExcaliburResourceRequestHandler {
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
            if !self.ctx.blocker.is_enabled() {
                return ReturnValue::CONTINUE;
            }
            let url = request.url();
            let Some(raw) = Option::<&cef::sys::_cef_string_utf16_t>::from(&url) else {
                return ReturnValue::CONTINUE;
            };
            if raw.str_.is_null() || raw.length == 0 {
                return ReturnValue::CONTINUE;
            }
            let units = unsafe { std::slice::from_raw_parts(raw.str_, raw.length) };
            let mut host_buf = [0u8; 256];
            let Some(host) = lower_host_into(units, &mut host_buf) else {
                return ReturnValue::CONTINUE;
            };
            if self.ctx.blocker.matches_host(host) {
                let _ = self.ctx.event_tx.send(CefEvent::RequestBlocked {
                    tab_id: self.ctx.tab_id,
                });
                return ReturnValue::CANCEL;
            }
            ReturnValue::CONTINUE
        }
    }
}
