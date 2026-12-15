//! Persistent profile and settings loading.

use excalibur_core::{BrowserConfig, Storage};

pub fn load() -> (BrowserConfig, Storage) {
    let storage = Storage::open_default().unwrap_or_else(|err| {
        eprintln!("Falling back to in-memory storage: {err}");
        Storage::open_in_memory().expect("in-memory SQLite initialization")
    });
    let config = storage
        .load_settings(&BrowserConfig::default())
        .unwrap_or_default();
    (config, storage)
}
