//! Turns a downloaded favicon into RGBA pixels for the tab strip.

use std::sync::Arc;

use cef::{rc::Rc, *};

use super::{CefEvent, ClientContext};

wrap_download_image_callback! {
    pub struct ExcaliburDownloadImageCallback {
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
