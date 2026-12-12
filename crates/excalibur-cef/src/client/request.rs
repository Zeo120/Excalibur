//! Subresource requests: cancels ones the domain blocker matches.

use std::sync::Arc;

use cef::{rc::Rc, *};

use super::{CefEvent, ClientContext};

wrap_request_handler! {
    pub struct ExcaliburRequestHandler {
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
