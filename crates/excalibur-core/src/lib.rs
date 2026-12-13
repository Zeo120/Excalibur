//! Browser-agnostic core of Excalibur: config, omnibox URL handling, SQLite storage,
//! tab bookkeeping, process memory sampling and the ad/tracker domain blocker.

pub mod blocker;
pub mod config;
pub mod memory;
mod platform;
pub mod storage;
pub mod tab;
pub mod url;

pub use blocker::DomainBlocker;
pub use config::BrowserConfig;
pub use memory::{sample_process_tree_memory, MemorySnapshot};
pub use platform::{create_private_dir, default_cache_dir, default_download_dir};
pub use storage::{HistoryEntry, Storage};
pub use tab::{TabInfo, TabManager};
pub use url::normalize_url_or_search;
