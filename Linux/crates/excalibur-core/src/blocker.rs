//! Ad and tracker blocking by host name (exact match or any parent domain).

use std::{
    collections::HashSet,
    sync::atomic::{AtomicBool, Ordering},
};

const DEFAULT_BLOCKED_DOMAINS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "google-analytics.com",
    "googletagmanager.com",
    "googletagservices.com",
    "adservice.google.com",
    "pagead2.googlesyndication.com",
    "connect.facebook.net",
    "pixel.facebook.com",
    "an.facebook.com",
    "ads.twitter.com",
    "analytics.twitter.com",
    "static.ads-twitter.com",
    "ads.linkedin.com",
    "snap.licdn.com",
    "bat.bing.com",
    "adnxs.com",
    "rubiconproject.com",
    "pubmatic.com",
    "openx.net",
    "casalemedia.com",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
    "scorecardresearch.com",
    "quantserve.com",
    "moatads.com",
    "adsrvr.org",
    "mathtag.com",
    "adroll.com",
    "amazon-adsystem.com",
    "mediavine.com",
    "adthrive.com",
    "advertising.com",
    "ads.yahoo.com",
    "gemini.yahoo.com",
    "analytics.tiktok.com",
    "ads.tiktok.com",
    "hotjar.com",
    "mixpanel.com",
    "segment.io",
    "segment.com",
    "amplitude.com",
    "sentry.io",
    "bugsnag.com",
    "nr-data.net",
    "newrelic.com",
    "chartbeat.com",
    "omtrdc.net",
    "demdex.net",
    "krxd.net",
    "bluekai.com",
    "app-measurement.com",
    "branch.io",
    "adjust.com",
    "appsflyer.com",
    "telemetry.mozilla.org",
    "clarity.ms",
    "fullstory.com",
    "mouseflow.com",
];

/// Fast host/subdomain matcher for blocking ad and tracker subresources before network allocation.
pub struct DomainBlocker {
    enabled: AtomicBool,
    domains: HashSet<&'static str>,
}

impl DomainBlocker {
    /// Creates a blocker seeded with the built-in domain list.
    pub fn new(enabled: bool) -> Self {
        let domains = DEFAULT_BLOCKED_DOMAINS.iter().copied().collect();
        Self {
            enabled: AtomicBool::new(enabled),
            domains,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn rule_count(&self) -> usize {
        self.domains.len()
    }

    /// Returns the matched host if `url` should be blocked, or `None` if allowed.
    pub fn should_block_url(&self, url: &str) -> Option<String> {
        if !self.is_enabled() {
            return None;
        }
        let raw_host = extract_host_slice(url)?;
        if raw_host.bytes().all(|b| !b.is_ascii_uppercase()) {
            return self.matches_host(raw_host).then(|| raw_host.to_owned());
        }

        // Fast stack path avoids heap allocation on allowed mixed-case hosts.
        if raw_host.len() <= 256 {
            let mut buf = [0u8; 256];
            for (dst, src) in buf.iter_mut().zip(raw_host.as_bytes()) {
                *dst = src.to_ascii_lowercase();
            }
            if let Ok(lower) = std::str::from_utf8(&buf[..raw_host.len()]) {
                return self.matches_host(lower).then(|| lower.to_owned());
            }
        }

        let lower = raw_host.to_ascii_lowercase();
        self.matches_host(&lower).then_some(lower)
    }

    /// Returns `true` when `host` is a blocked domain or a subdomain of one.
    pub fn matches_host(&self, host: &str) -> bool {
        if self.domains.contains(host) {
            return true;
        }
        let mut rest = host;
        while let Some((_, tail)) = rest.split_once('.') {
            if self.domains.contains(tail) {
                return true;
            }
            rest = tail;
        }
        false
    }
}

fn extract_host_slice(url: &str) -> Option<&str> {
    let (_, after_scheme) = url.split_once("://")?;
    let authority = after_scheme.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if host_port.starts_with('[') {
        host_port
            .trim_start_matches('[')
            .split(']')
            .next()
            .unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    let trimmed = host.trim_end_matches('.');
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_exact_and_subdomains_without_suffix_false_positives() {
        let blocker = DomainBlocker::new(true);
        assert_eq!(
            blocker.should_block_url("https://google-analytics.com/collect"),
            Some("google-analytics.com".to_owned())
        );
        assert_eq!(
            blocker.should_block_url("https://pixel.ads.doubleclick.net:443/img.gif"),
            Some("pixel.ads.doubleclick.net".to_owned())
        );
        assert_eq!(
            blocker.should_block_url("https://notdoubleclick.net/app.js"),
            None
        );
        assert_eq!(
            blocker.should_block_url("https://PIXEL.ADS.DOUBLECLICK.NET/img.gif"),
            Some("pixel.ads.doubleclick.net".to_owned())
        );
        assert_eq!(blocker.should_block_url("https://example.com/"), None);
    }

    #[test]
    fn toggle_disables_and_reenables_blocking() {
        let blocker = DomainBlocker::new(false);
        assert_eq!(
            blocker.should_block_url("https://www.googletagmanager.com/gtm.js"),
            None
        );
        blocker.set_enabled(true);
        assert_eq!(
            blocker.should_block_url("https://www.googletagmanager.com/gtm.js"),
            Some("www.googletagmanager.com".to_owned())
        );
    }

    #[test]
    fn matches_host_accepts_exact_and_parent_domains() {
        let blocker = DomainBlocker::new(true);
        assert!(blocker.matches_host("doubleclick.net"));
        assert!(blocker.matches_host("pixel.ads.doubleclick.net"));
        assert!(!blocker.matches_host("notdoubleclick.net"));
        assert!(!blocker.matches_host("example.com"));
    }
}
