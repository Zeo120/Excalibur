//! Browsing history: record visits (one row per URL), search and clear.

use rusqlite::params;

use super::{unix_now, Storage};

/// History rows kept on disk; older visits are dropped on the hundredth insert.
const HISTORY_LIMIT: usize = 10_000;

/// Recorded history visit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub visited_at: i64,
}

impl Storage {
    /// Records a page visit, keeping one row per URL (skips `about:blank`).
    pub fn record_history(&self, url: &str, title: &str) -> Result<(), String> {
        let trimmed = url.trim();
        if trimmed.is_empty() || trimmed == "about:blank" {
            return Ok(());
        }
        let clean_title = if title.trim().is_empty() {
            trimmed
        } else {
            title
        };
        self.conn
            .execute(
                "INSERT INTO history (url, title, visited_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(url) DO UPDATE SET
                     title = excluded.title,
                     visited_at = excluded.visited_at",
                params![trimmed, clean_title, unix_now()],
            )
            .map_err(|e| format!("Failed to record history: {e}"))?;

        let inserts = self.history_inserts.get().wrapping_add(1);
        self.history_inserts.set(inserts);
        if inserts.is_multiple_of(100) {
            self.trim_history(HISTORY_LIMIT)?;
        }
        Ok(())
    }

    /// Keeps only the newest `limit` history rows.
    fn trim_history(&self, limit: usize) -> Result<(), String> {
        self.conn
            .execute(
                "DELETE FROM history WHERE id NOT IN (
                    SELECT id FROM history ORDER BY visited_at DESC, id DESC LIMIT ?1
                )",
                params![i64::try_from(limit).unwrap_or(10_000)],
            )
            .map_err(|e| format!("Failed to trim history: {e}"))?;
        Ok(())
    }

    /// Returns up to `limit` history entries matching `query` (or most recent when empty).
    pub fn search_history(&self, query: &str, limit: usize) -> Result<Vec<HistoryEntry>, String> {
        let limit_i64 = i64::try_from(limit).unwrap_or(100);
        let q = query.trim();
        let (sql, pattern) = if q.is_empty() {
            (
                "SELECT id, url, title, visited_at FROM history ORDER BY visited_at DESC, id DESC LIMIT ?1",
                None,
            )
        } else {
            (
                "SELECT id, url, title, visited_at FROM history
                 WHERE url LIKE ?1 OR title LIKE ?1
                 ORDER BY visited_at DESC, id DESC LIMIT ?2",
                Some(format!("%{q}%")),
            )
        };

        let mut stmt = self
            .conn
            .prepare(sql)
            .map_err(|e| format!("Failed to query history: {e}"))?;

        let map_row = |row: &rusqlite::Row<'_>| {
            Ok(HistoryEntry {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                visited_at: row.get(3)?,
            })
        };

        let entries = if let Some(pat) = pattern {
            stmt.query_map(params![pat, limit_i64], map_row)
                .map_err(|e| format!("Failed to search history: {e}"))?
                .collect::<Result<Vec<_>, _>>()
        } else {
            stmt.query_map(params![limit_i64], map_row)
                .map_err(|e| format!("Failed to list history: {e}"))?
                .collect::<Result<Vec<_>, _>>()
        };

        entries.map_err(|e| format!("Failed to collect history: {e}"))
    }

    /// Clears all browsing history.
    pub fn clear_history(&self) -> Result<(), String> {
        self.conn
            .execute("DELETE FROM history", [])
            .map_err(|e| format!("Failed to clear history: {e}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_record_search_and_clear() {
        let store = Storage::open_in_memory().expect("in-memory db");
        store.record_history("about:blank", "Blank").unwrap();
        store
            .record_history("https://example.com", "Example Domain")
            .unwrap();
        store
            .record_history("https://doc.rust-lang.org", "Rust Docs")
            .unwrap();

        assert_eq!(store.search_history("", 50).unwrap().len(), 2);
        let hits = store.search_history("rust", 50).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://doc.rust-lang.org");

        store.clear_history().unwrap();
        assert!(store.search_history("", 50).unwrap().is_empty());
    }

    #[test]
    fn history_dedupes_by_url_and_updates_title() {
        let store = Storage::open_in_memory().expect("in-memory db");
        store
            .record_history("https://example.com", "First")
            .unwrap();
        store
            .record_history("https://example.com", "Second")
            .unwrap();

        let rows = store.search_history("", 50).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "Second");
    }

    #[test]
    fn history_cap_keeps_the_newest_rows() {
        let store = Storage::open_in_memory().expect("in-memory db");
        for i in 0..5 {
            store
                .record_history(&format!("https://example.com/{i}"), "Page")
                .unwrap();
        }
        store.trim_history(3).unwrap();

        let rows = store.search_history("", 50).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].url, "https://example.com/4");
        assert_eq!(rows[2].url, "https://example.com/2");
    }

    #[test]
    fn opening_old_database_dedupes_before_creating_unique_index() {
        let path = std::env::temp_dir().join(format!(
            "excalibur-history-test-{}-{}.db",
            std::process::id(),
            super::super::unix_now()
        ));
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    url TEXT NOT NULL,
                    title TEXT NOT NULL,
                    visited_at INTEGER NOT NULL
                );
                INSERT INTO history (url, title, visited_at) VALUES
                    ('https://example.com', 'Old', 1),
                    ('https://example.com', 'New', 2);",
            )
            .unwrap();
        }

        let store = Storage::open(&path).expect("open old db");
        let rows = store.search_history("", 50).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "New");
        drop(store);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }
}
