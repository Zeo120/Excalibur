//! SQLite (WAL) persistence for browsing history and settings.
//!
//! `Storage` owns the connection and schema; each record type lives in its own file.

mod history;
mod settings;

use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::Connection;

pub use history::HistoryEntry;

/// Lightweight SQLite WAL store for browsing history and settings.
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
            crate::platform::create_private_dir(parent)
                .map_err(|e| format!("Failed to create storage directory: {e}"))?;
        }
        let conn =
            Connection::open(path).map_err(|e| format!("Failed to open SQLite database: {e}"))?;
        let storage = Self::with_conn(conn);
        storage.init_schema(true)?;
        storage.trim_history_to_limit()?;
        Ok(storage)
    }

    /// Opens an ephemeral in-memory SQLite database (used in tests).
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("Failed to open in-memory SQLite: {e}"))?;
        let storage = Self::with_conn(conn);
        storage.init_schema(false)?;
        Ok(storage)
    }

    fn with_conn(conn: Connection) -> Self {
        Self { conn }
    }

    fn init_schema(&self, enable_wal: bool) -> Result<(), String> {
        if enable_wal {
            self.conn
                .execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")
                .map_err(|e| format!("Failed to enable WAL mode: {e}"))?;
        }
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS history (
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

        // Older databases stored one row per visit: keep the newest row per URL before the
        // unique index makes duplicates impossible. Once the index exists there is nothing
        // to migrate, and the full-table scan would only slow every start.
        let migrated = self
            .conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = 'idx_history_url'",
                [],
                |_| Ok(()),
            )
            .is_ok();
        if migrated {
            return Ok(());
        }
        self.conn
            .execute_batch(
                "DELETE FROM history WHERE id IN (
                    SELECT id FROM (
                        SELECT id,
                               ROW_NUMBER() OVER (
                                   PARTITION BY url ORDER BY visited_at DESC, id DESC
                               ) AS rn
                        FROM history
                    ) WHERE rn > 1
                );
                CREATE UNIQUE INDEX IF NOT EXISTS idx_history_url ON history(url);",
            )
            .map_err(|e| format!("Failed to migrate history table: {e}"))?;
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
    if let Some(dir) = crate::platform::default_data_dir() {
        return dir.join("excalibur.db");
    }
    std::env::temp_dir().join("excalibur.db")
}
