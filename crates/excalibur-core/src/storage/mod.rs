//! SQLite (WAL) persistence for bookmarks, browsing history and settings.
//!
//! `Storage` owns the connection and schema; each record type lives in its own file.

mod bookmarks;
mod history;
mod settings;

use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::Connection;

pub use bookmarks::BookmarkEntry;
pub use history::HistoryEntry;

/// Lightweight SQLite WAL store for bookmarks, browsing history, and settings.
pub struct Storage {
    conn: Connection,
}

impl Storage {
    /// Opens or creates the SQLite database at the default user data directory.
    pub fn open_default() -> Result<Self, String> {
        let path = default_db_path();
        Self::open(&path)
    }

    /// Opens or creates a SQLite database at `path` with WAL mode enabled.
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create storage directory: {e}"))?;
        }
        let conn =
            Connection::open(path).map_err(|e| format!("Failed to open SQLite database: {e}"))?;
        let storage = Self { conn };
        storage.init_schema(true)?;
        Ok(storage)
    }

    /// Opens an ephemeral in-memory SQLite database (used in tests).
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("Failed to open in-memory SQLite: {e}"))?;
        let storage = Self { conn };
        storage.init_schema(false)?;
        Ok(storage)
    }

    fn init_schema(&self, enable_wal: bool) -> Result<(), String> {
        if enable_wal {
            self.conn
                .execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")
                .map_err(|e| format!("Failed to enable WAL mode: {e}"))?;
        }
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS bookmarks (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    url TEXT NOT NULL UNIQUE,
                    title TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    url TEXT NOT NULL,
                    title TEXT NOT NULL,
                    visited_at INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_history_visited_at ON history(visited_at DESC);
                CREATE TABLE IF NOT EXISTS settings (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );",
            )
            .map_err(|e| format!("Failed to initialize SQLite schema: {e}"))?;
        Ok(())
    }
}

pub(super) fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn default_db_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local_app_data)
            .join("Excalibur")
            .join("excalibur.db");
    }

    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("Excalibur")
            .join("excalibur.db");
    }

    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("excalibur").join("excalibur.db");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("excalibur")
            .join("excalibur.db");
    }

    std::env::temp_dir().join("excalibur.db")
}
