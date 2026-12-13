//! Title, address and favicon-URL changes for a tab.

use std::sync::{atomic::Ordering, Arc};

use cef::{rc::Rc, *};

use super::{
    favicon::ExcaliburDownloadImageCallback, read_cef_string_list, url_host, CefEvent,
    ClientContext,
};

wrap_display_handler! {
    pub struct ExcaliburDisplayHandler {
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
            host.download_image(Some(&url_cef), 1, 32, 0, Some(&mut callback));
        }

        fn on_loading_progress_change(
            &self,
            _browser: Option<&mut Browser>,
            progress: f64,
        ) {
            if self.ctx.handle.is_closing() {
                return;
            }
            let progress = progress.clamp(0.0, 1.0) as f32;
            let prev = f32::from_bits(self.ctx.last_progress_bits.load(Ordering::Relaxed));
            if (progress - prev).abs() < 0.05 && !(progress == 1.0 && prev < 1.0) {
                return;
            }
            self.ctx
                .last_progress_bits
                .store(progress.to_bits(), Ordering::Relaxed);
            let _ = self.ctx.event_tx.send(CefEvent::LoadProgress {
                tab_id: self.ctx.tab_id,
                progress,
            });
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
