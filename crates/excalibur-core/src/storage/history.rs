//! Browsing history: record visits, search and clear.

use rusqlite::params;

use super::{unix_now, Storage};

/// Recorded history visit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub visited_at: i64,
}

impl Storage {
    /// Records a page visit in history (skips `about:blank`).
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
                "INSERT INTO history (url, title, visited_at) VALUES (?1, ?2, ?3)",
                params![trimmed, clean_title, unix_now()],
            )
            .map_err(|e| format!("Failed to record history: {e}"))?;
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
    use crate::storage::Storage;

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
}
