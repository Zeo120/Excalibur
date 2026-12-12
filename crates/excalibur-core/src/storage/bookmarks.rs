//! Bookmark records: add, remove, check and list.

use rusqlite::params;

use super::{unix_now, Storage};

/// Saved bookmark record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookmarkEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub created_at: i64,
}

impl Storage {
    /// Adds or updates a bookmark for `url`.
    pub fn add_bookmark(&self, url: &str, title: &str) -> Result<(), String> {
        let clean_title = if title.trim().is_empty() { url } else { title };
        self.conn
            .execute(
                "INSERT INTO bookmarks (url, title, created_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(url) DO UPDATE SET title = excluded.title",
                params![url, clean_title, unix_now()],
            )
            .map_err(|e| format!("Failed to save bookmark: {e}"))?;
        Ok(())
    }

    /// Removes a bookmark matching `url`. Returns `true` if a row was deleted.
    pub fn remove_bookmark_by_url(&self, url: &str) -> Result<bool, String> {
        let count = self
            .conn
            .execute("DELETE FROM bookmarks WHERE url = ?1", params![url])
            .map_err(|e| format!("Failed to delete bookmark: {e}"))?;
        Ok(count > 0)
    }

    /// Checks whether `url` is currently bookmarked.
    pub fn is_bookmarked(&self, url: &str) -> Result<bool, String> {
        let exists: i64 = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM bookmarks WHERE url = ?1)",
                params![url],
                |row| row.get(0),
            )
            .map_err(|e| format!("Failed to check bookmark: {e}"))?;
        Ok(exists != 0)
    }

    /// Lists all bookmarks ordered by creation descending.
    pub fn list_bookmarks(&self) -> Result<Vec<BookmarkEntry>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, url, title, created_at FROM bookmarks ORDER BY id DESC")
            .map_err(|e| format!("Failed to prepare bookmark list: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(BookmarkEntry {
                    id: row.get(0)?,
                    url: row.get(1)?,
                    title: row.get(2)?,
                    created_at: row.get(3)?,
                })
            })
            .map_err(|e| format!("Failed to read bookmarks: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Failed to collect bookmarks: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use crate::storage::Storage;

    #[test]
    fn bookmarks_crud_works() {
        let store = Storage::open_in_memory().expect("in-memory db");
        assert!(!store.is_bookmarked("https://example.com").unwrap());

        store
            .add_bookmark("https://example.com", "Example")
            .expect("add bookmark");
        assert!(store.is_bookmarked("https://example.com").unwrap());
        assert_eq!(store.list_bookmarks().unwrap().len(), 1);

        assert!(store.remove_bookmark_by_url("https://example.com").unwrap());
        assert!(!store.is_bookmarked("https://example.com").unwrap());
    }
}
