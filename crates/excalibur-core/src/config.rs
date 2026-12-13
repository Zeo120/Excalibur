//! `BrowserConfig`: user-tunable settings and their defaults.

/// Runtime and memory-budget configuration for Excalibur.
#[derive(Debug, Clone)]
pub struct BrowserConfig {
    /// URL loaded in new tabs, and in the first tab when no URL argument is supplied.
    pub home_url: String,
    /// Search URL template containing `{query}` placeholder.
    pub search_template: String,
    /// Maximum Chromium renderer processes allowed (`--renderer-process-limit`).
    pub renderer_process_limit: u32,
    /// Idle duration in seconds before a background tab is eligible to sleep.
    pub tab_sleep_timeout_secs: u64,
    /// Whether the built-in ad and tracker domain blocker is enabled.
    pub ad_block_enabled: bool,
    /// Whether Chromium runs in low-end mode (smaller caches, less RAM).
    pub low_end_mode: bool,
    /// Whether cookies and site data persist across restarts in a shared profile folder.
    pub keep_signed_in: bool,
}

impl Default for BrowserConfig {
    fn default() -> Self {
        Self {
            home_url: "https://duckduckgo.com/".to_owned(),
            search_template: "https://duckduckgo.com/?q={query}".to_owned(),
            renderer_process_limit: 4,
            tab_sleep_timeout_secs: 1800,
            ad_block_enabled: true,
            low_end_mode: true,
            keep_signed_in: false,
        }
    }
}
