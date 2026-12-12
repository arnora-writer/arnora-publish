//! The `.arnorabook` file: one SQLite database per book, holding the
//! manuscript (`book`), and the editions, matter, presets and pen names that
//! lay it out (`publish`).
//!
//! The file is self-contained, so it can be copied or backed up as one file.
//! It uses SQLite's default rollback journal (not WAL), so no `-wal` / `-shm`
//! files appear next to it.

pub mod book;
pub mod publish;

pub use book::*;

use rusqlite::Connection;
use std::path::Path;

/// File extension for book files, without the dot.
pub const BOOK_FILE_EXTENSION: &str = "arnorabook";

/// Stamped into SQLite's `application_id` header field ("ARNB"), so a book file
/// can be told apart from any other SQLite database.
pub const APPLICATION_ID: i32 = 0x4152_4E42;

/// The schema this build writes. Bump it, and add a migration in
/// [`initialize_schema`], when a table changes shape.
pub const SCHEMA_VERSION: i32 = 4;

#[derive(Debug, thiserror::Error)]
pub enum BookFileError {
    #[error("{0} isn't an Arnora Publish book file.")]
    NotABookFile(String),
    #[error(
        "This book was saved by a newer version of Arnora Publish. Update the app to open it."
    )]
    TooNew,
    #[error("A file already exists at {0}.")]
    AlreadyExists(String),
    #[error("{0}")]
    Sqlite(#[from] rusqlite::Error),
}

impl From<BookFileError> for String {
    fn from(err: BookFileError) -> Self {
        err.to_string()
    }
}

fn pragma_i32(conn: &Connection, name: &str) -> rusqlite::Result<i32> {
    conn.query_row(&format!("PRAGMA {name}"), [], |row| row.get(0))
}

/// Create or upgrade every table. Idempotent, and safe on an empty database.
pub fn initialize_schema(conn: &Connection) -> Result<(), BookFileError> {
    conn.execute_batch("PRAGMA foreign_keys = ON")?;
    let version = pragma_i32(conn, "user_version")?;
    if version > SCHEMA_VERSION {
        return Err(BookFileError::TooNew);
    }
    book::initialize(conn)?;
    publish::initialize(conn)?;
    // 2: series move from free text on each edition to the `series` and
    // `book_series` tables.
    if (1..2).contains(&version) {
        publish::series::migrate_edition_series(conn)?;
    }
    // 3: a manuscript can come from an EPUB.
    if (1..3).contains(&version) {
        book::allow_epub_source(conn)?;
    }
    // 4: the book keeps the cover picture its manuscript opens with.
    if (1..4).contains(&version) {
        book::add_cover_asset(conn)?;
    }
    conn.execute_batch(&format!(
        "PRAGMA application_id = {APPLICATION_ID}; PRAGMA user_version = {SCHEMA_VERSION};"
    ))?;
    Ok(())
}

/// An in-memory book database, for tests and previews.
pub fn open_in_memory() -> Result<Connection, BookFileError> {
    let conn = Connection::open_in_memory()?;
    initialize_schema(&conn)?;
    Ok(conn)
}

/// Create a new, empty book file. Refuses to overwrite an existing file.
pub fn create_book_file(path: &Path) -> Result<Connection, BookFileError> {
    if path.exists() {
        return Err(BookFileError::AlreadyExists(path.display().to_string()));
    }
    let conn = Connection::open(path)?;
    initialize_schema(&conn)?;
    Ok(conn)
}

/// Open an existing book file, upgrading its tables if this build is newer.
pub fn open_book_file(path: &Path) -> Result<Connection, BookFileError> {
    let name = path.display().to_string();
    if !path.is_file() {
        return Err(BookFileError::NotABookFile(name));
    }
    let conn = Connection::open(path).map_err(|_| BookFileError::NotABookFile(name.clone()))?;
    // Reading the header fails on a file that isn't SQLite at all.
    let app_id = pragma_i32(&conn, "application_id")
        .map_err(|_| BookFileError::NotABookFile(name.clone()))?;
    if app_id != APPLICATION_ID {
        return Err(BookFileError::NotABookFile(name));
    }
    initialize_schema(&conn)?;
    Ok(conn)
}

#[cfg(test)]
mod tests;
