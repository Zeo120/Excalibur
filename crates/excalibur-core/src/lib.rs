//! Browser-agnostic core of Excalibur: config, omnibox URL handling, SQLite storage,
//! tab bookkeeping, system memory pressure and the ad/tracker domain blocker.

pub mod blocker;
pub mod config;
pub mod memory;
mod platform;
pub mod storage;
pub mod tab;
pub mod url;

pub use blocker::DomainBlocker;
pub use config::BrowserConfig;
pub use memory::system_available_pct;
pub use platform::{create_private_dir, default_cache_dir, default_download_dir};
pub use storage::{HistoryEntry, Storage};
pub use tab::{TabInfo, TabManager};
pub use url::normalize_url_or_search;
