//! Command-line argument handling and process working-directory setup.

use excalibur_core::{normalize_url_or_search, BrowserConfig};

pub fn url_arg() -> Option<String> {
    std::env::args().skip(1).find(|arg| !arg.starts_with('-'))
}

pub fn is_cef_subprocess() -> bool {
    std::env::args().any(|arg| arg.starts_with("--type="))
}

// Avoid running Chromium from read-only OS directories such as System32.
pub fn enter_exe_dir() {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let _ = std::env::set_current_dir(exe_dir);
        }
    }
}

pub fn initial_url(arg: Option<String>, config: &BrowserConfig) -> String {
    arg.map(|arg| normalize_url_or_search(&arg, &config.search_template))
        .unwrap_or_else(|| config.home_url.clone())
}
