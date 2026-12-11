//! The app library: a small SQLite file in the app-data folder that remembers
//! things across books: recent books, the writer's own presets and pen-name
//! profiles ([`shared`]), app settings ([`settings`]) and the one-time import
//! from Arnora Writer ([`arnora_writer`]).
//!
//! Like a book file it uses the rollback journal, and it is stamped with its
//! own `application_id` ("ARNL") so it is never mistaken for a book.

pub mod arnora_writer;
pub mod settings;
pub mod shared;

use rusqlite::{params, Connection, Result};
use serde::Serialize;
use std::path::Path;

pub const LIBRARY_FILE: &str = "library.sqlite";
pub const APPLICATION_ID: i32 = 0x4152_4E4C;
/// How many recent books are kept.
pub const RECENT_LIMIT: usize = 20;

/// A book the writer opened or made recently.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecentBook {
    pub path: String,
    pub title: String,
    pub author: Option<String>,
    pub opened_at: String,
    /// False when the file is no longer where it was (moved, renamed, on an
    /// unplugged drive).
    pub exists: bool,
}

fn initialize(conn: &Connection) -> Result<()> {
    conn.execute_batch(&format!(
        "CREATE TABLE IF NOT EXISTS recent_books (
            path TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            author TEXT,
            opened_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        {}
        PRAGMA application_id = {APPLICATION_ID};",
        shared::TABLES
    ))?;
    shared::upgrade(conn)
}

/// Open (or create) the library in `dir`, creating the folder if needed.
pub fn open_library(dir: &Path) -> std::result::Result<Connection, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    let conn = Connection::open(dir.join(LIBRARY_FILE)).map_err(|e| e.to_string())?;
    initialize(&conn).map_err(|e| e.to_string())?;
    Ok(conn)
}

#[cfg(test)]
pub fn open_in_memory() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    initialize(&conn).unwrap();
    conn
}

/// Put a book at the top of the recent list, keeping the list short.
pub fn record_opened(
    conn: &Connection,
    path: &Path,
    title: &str,
    author: Option<&str>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO recent_books (path, title, author, opened_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(path) DO UPDATE SET title = ?2, author = ?3, opened_at = ?4",
        params![
            path.display().to_string(),
            title,
            author,
            chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, true)
        ],
    )?;
    conn.execute(
        "DELETE FROM recent_books WHERE path NOT IN
         (SELECT path FROM recent_books ORDER BY opened_at DESC LIMIT ?1)",
        params![RECENT_LIMIT as i64],
    )?;
    Ok(())
}

/// Recent books, newest first.
pub fn list_recent(conn: &Connection) -> Result<Vec<RecentBook>> {
    let mut stmt = conn.prepare(
        "SELECT path, title, author, opened_at FROM recent_books ORDER BY opened_at DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        let path: String = row.get(0)?;
        Ok(RecentBook {
            exists: Path::new(&path).is_file(),
            path,
            title: row.get(1)?,
            author: row.get(2)?,
            opened_at: row.get(3)?,
        })
    })?;
    rows.collect()
}

/// Take a book off the recent list. The file itself is left alone.
pub fn forget(conn: &Connection, path: &str) -> Result<()> {
    conn.execute("DELETE FROM recent_books WHERE path = ?1", params![path])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_a_book_puts_it_on_top() {
        let conn = open_in_memory();
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.arnorabook");
        std::fs::write(&a, "x").unwrap();
        record_opened(&conn, &a, "The Lantern Ledger", Some("Mara Quill")).unwrap();
        record_opened(&conn, Path::new("/gone/b.arnorabook"), "Northlight", None).unwrap();

        let recent = list_recent(&conn).unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].title, "Northlight");
        assert!(!recent[0].exists);
        assert!(recent[1].exists);
        assert_eq!(recent[1].author.as_deref(), Some("Mara Quill"));

        // Opening again moves it up and refreshes its title.
        record_opened(&conn, &a, "The Lantern Ledger (2nd ed.)", None).unwrap();
        let recent = list_recent(&conn).unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].title, "The Lantern Ledger (2nd ed.)");
    }

    #[test]
    fn the_list_is_capped() {
        let conn = open_in_memory();
        for i in 0..RECENT_LIMIT + 5 {
            record_opened(
                &conn,
                Path::new(&format!("/b/{i}.arnorabook")),
                "Book",
                None,
            )
            .unwrap();
        }
        let recent = list_recent(&conn).unwrap();
        assert_eq!(recent.len(), RECENT_LIMIT);
        assert_eq!(
            recent[0].path,
            format!("/b/{}.arnorabook", RECENT_LIMIT + 4)
        );
    }

    #[test]
    fn forgetting_removes_only_that_entry() {
        let conn = open_in_memory();
        record_opened(&conn, Path::new("/b/1.arnorabook"), "One", None).unwrap();
        record_opened(&conn, Path::new("/b/2.arnorabook"), "Two", None).unwrap();
        forget(&conn, "/b/1.arnorabook").unwrap();
        let recent = list_recent(&conn).unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].title, "Two");
    }

    #[test]
    fn the_library_file_is_created_and_stamped() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("app-data");
        let conn = open_library(&nested).unwrap();
        let id: i32 = conn
            .query_row("PRAGMA application_id", [], |r| r.get(0))
            .unwrap();
        assert_eq!(id, APPLICATION_ID);
        assert!(nested.join(LIBRARY_FILE).is_file());
        drop(conn);
        // Opening again keeps what was there.
        let conn = open_library(&nested).unwrap();
        record_opened(&conn, Path::new("/b/1.arnorabook"), "One", None).unwrap();
        drop(conn);
        assert_eq!(
            list_recent(&open_library(&nested).unwrap()).unwrap().len(),
            1
        );
    }
}
