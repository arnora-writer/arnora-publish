//! The shared preset, pen-name and series library.
//!
//! The writer's own presets and pen-name profiles are kept in the app library
//! as well as in each book, so a preset made in one book shows up in the next.
//! Each book still keeps its own copy, so it renders the same on a computer
//! without this library.
//!
//! [`sync_book`] runs when a book is opened or made: whichever side changed an
//! item last wins, items new on either side are copied across, and items the
//! writer deleted (a tombstone in `deleted_items`) are removed from the book
//! unless one of its editions still uses them. The commands that change a
//! preset or profile call [`put_preset`], [`put_profile`] or [`forget_item`]
//! so the library follows straight away.

use crate::db::publish::{self as pdb, PenNameProfile, Preset};
use rusqlite::{params, Connection, OptionalExtension, Result};
use serde::Serialize;

pub(super) const TABLES: &str = "
    CREATE TABLE IF NOT EXISTS presets (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        imprint TEXT,
        builtin INTEGER NOT NULL DEFAULT 0,
        based_on TEXT,
        settings TEXT NOT NULL DEFAULT '{}',
        created_at TEXT NOT NULL,
        modified_at TEXT NOT NULL
    );
    CREATE TABLE IF NOT EXISTS pen_name_profiles (
        id TEXT PRIMARY KEY,
        pen_name TEXT NOT NULL,
        imprint TEXT,
        logo_path TEXT,
        copyright_template TEXT,
        also_by TEXT NOT NULL DEFAULT '[]',
        bio_html TEXT,
        website TEXT,
        newsletter_url TEXT,
        created_at TEXT NOT NULL,
        modified_at TEXT NOT NULL
    );
    CREATE TABLE IF NOT EXISTS deleted_items (
        id TEXT PRIMARY KEY,
        kind TEXT NOT NULL CHECK (kind IN ('preset', 'pen_name', 'series')),
        deleted_at TEXT NOT NULL
    );";

/// Libraries made before series had a `deleted_items` table whose check
/// refused series tombstones; rebuild it with the new check.
pub(super) fn upgrade(conn: &Connection) -> Result<()> {
    conn.execute_batch(pdb::series::SERIES_TABLE)?;
    let sql: String = conn.query_row(
        "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'deleted_items'",
        [],
        |row| row.get(0),
    )?;
    if !sql.contains("'series'") {
        conn.execute_batch(
            "BEGIN;
             ALTER TABLE deleted_items RENAME TO deleted_items_old;
             CREATE TABLE deleted_items (
                 id TEXT PRIMARY KEY,
                 kind TEXT NOT NULL CHECK (kind IN ('preset', 'pen_name', 'series')),
                 deleted_at TEXT NOT NULL
             );
             INSERT INTO deleted_items SELECT id, kind, deleted_at FROM deleted_items_old;
             DROP TABLE deleted_items_old;
             COMMIT;",
        )?;
    }
    Ok(())
}

/// Which kind of item a tombstone is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Preset,
    PenName,
    Series,
}

impl ItemKind {
    fn as_str(self) -> &'static str {
        match self {
            ItemKind::Preset => "preset",
            ItemKind::PenName => "pen_name",
            ItemKind::Series => "series",
        }
    }
}

/// What a sync changed, in each direction.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    pub to_book: usize,
    pub to_library: usize,
    pub removed_from_book: usize,
}

fn to_json<T: Serialize>(value: &T) -> Result<String> {
    serde_json::to_string(value).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

/// Later of two stored timestamps. Both sides write RFC 3339, but parse them
/// so a different fraction length can't decide it.
fn is_newer(a: &str, b: &str) -> bool {
    match (
        chrono::DateTime::parse_from_rfc3339(a),
        chrono::DateTime::parse_from_rfc3339(b),
    ) {
        (Ok(a), Ok(b)) => a > b,
        _ => a > b,
    }
}

pub fn is_deleted(conn: &Connection, id: &uuid::Uuid) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM deleted_items WHERE id = ?1",
            params![id.to_string()],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

fn exists(conn: &Connection, table: &str, id: &uuid::Uuid) -> Result<bool> {
    Ok(conn
        .query_row(
            &format!("SELECT 1 FROM {table} WHERE id = ?1"),
            params![id.to_string()],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Write a preset as it is, timestamps included, inserting or updating, on
/// the library ([`put_preset`]) or a book ([`put_preset_in_book`]).
pub fn put_preset(conn: &Connection, p: &Preset) -> Result<()> {
    write_preset(conn, p, p.based_on.map(|id| id.to_string()))
}

/// Like [`put_preset`], but a `based_on` the book doesn't hold is dropped,
/// since the book's foreign key would refuse it.
pub fn put_preset_in_book(book: &Connection, p: &Preset) -> Result<()> {
    let based_on = match p.based_on {
        Some(id) if exists(book, "presets", &id)? => Some(id.to_string()),
        _ => None,
    };
    write_preset(book, p, based_on)
}

fn write_preset(conn: &Connection, p: &Preset, based_on: Option<String>) -> Result<()> {
    conn.execute(
        "INSERT INTO presets (id, name, imprint, builtin, based_on, settings, created_at, modified_at)
         VALUES (?1, ?2, ?3, 0, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET name = ?2, imprint = ?3, based_on = ?4,
             settings = ?5, modified_at = ?7
         WHERE builtin = 0",
        params![
            p.id.to_string(),
            p.name,
            p.imprint,
            based_on,
            to_json(&p.settings)?,
            p.created_at,
            p.modified_at,
        ],
    )?;
    Ok(())
}

/// Write a pen-name profile as it is, timestamps included.
pub fn put_profile(conn: &Connection, p: &PenNameProfile) -> Result<()> {
    conn.execute(
        "INSERT INTO pen_name_profiles (id, pen_name, imprint, logo_path, copyright_template,
             also_by, bio_html, website, newsletter_url, created_at, modified_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(id) DO UPDATE SET pen_name = ?2, imprint = ?3, logo_path = ?4,
             copyright_template = ?5, also_by = ?6, bio_html = ?7, website = ?8,
             newsletter_url = ?9, modified_at = ?11",
        params![
            p.id.to_string(),
            p.pen_name,
            p.imprint,
            p.logo_path,
            p.copyright_template,
            to_json(&p.also_by)?,
            p.bio_html,
            p.website,
            p.newsletter_url,
            p.created_at,
            p.modified_at,
        ],
    )?;
    Ok(())
}

/// The writer deleted an item: drop it from the library and remember that,
/// so other books lose it too when they next open.
pub fn forget_item(lib: &Connection, kind: ItemKind, id: &uuid::Uuid) -> Result<()> {
    let table = match kind {
        ItemKind::Preset => "presets",
        ItemKind::PenName => "pen_name_profiles",
        ItemKind::Series => "series",
    };
    lib.execute(
        &format!("DELETE FROM {table} WHERE id = ?1"),
        params![id.to_string()],
    )?;
    lib.execute(
        "INSERT INTO deleted_items (id, kind, deleted_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET deleted_at = ?3",
        params![
            id.to_string(),
            kind.as_str(),
            chrono::Utc::now().to_rfc3339()
        ],
    )?;
    Ok(())
}

/// Bring an item back from a tombstone (an explicit import does this).
pub fn undelete(lib: &Connection, id: &uuid::Uuid) -> Result<()> {
    lib.execute(
        "DELETE FROM deleted_items WHERE id = ?1",
        params![id.to_string()],
    )?;
    Ok(())
}

fn in_use(book: &Connection, column: &str, id: &uuid::Uuid) -> Result<bool> {
    let table = if column == "series_id" {
        "book_series"
    } else {
        "editions"
    };
    Ok(book
        .query_row(
            &format!("SELECT 1 FROM {table} WHERE {column} = ?1 LIMIT 1"),
            params![id.to_string()],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// The writer's own presets in a library or book (never the built-ins).
pub fn custom_presets(conn: &Connection) -> Result<Vec<Preset>> {
    Ok(pdb::get_presets(conn)?
        .into_iter()
        .filter(|p| !p.builtin)
        .collect())
}

/// Two-way sync between the library and a book. Runs in one transaction on
/// each side, so a failure leaves both as they were.
pub fn sync_book(lib: &Connection, book: &Connection) -> Result<SyncReport> {
    let mut report = SyncReport::default();
    let lib_tx = lib.unchecked_transaction()?;
    let book_tx = book.unchecked_transaction()?;

    // Presets. Library ones first, so a book copy that is based on another
    // library preset finds it already there.
    let mut lib_presets = custom_presets(lib)?;
    let ids: std::collections::HashSet<_> = lib_presets.iter().map(|p| p.id).collect();
    lib_presets.sort_by_key(|p| p.based_on.is_some_and(|b| ids.contains(&b)));
    for p in &lib_presets {
        match pdb::get_preset(book, &p.id)? {
            Some(b) if b.builtin => {}
            Some(b) if !is_newer(&p.modified_at, &b.modified_at) => {}
            _ => {
                put_preset_in_book(book, p)?;
                report.to_book += 1;
            }
        }
    }
    for p in custom_presets(book)? {
        if is_deleted(lib, &p.id)? {
            if !in_use(book, "preset_id", &p.id)? {
                pdb::delete_preset(book, &p.id)?;
                report.removed_from_book += 1;
            }
            continue;
        }
        match pdb::get_preset(lib, &p.id)? {
            Some(l) if !is_newer(&p.modified_at, &l.modified_at) => {}
            _ => {
                put_preset(lib, &p)?;
                report.to_library += 1;
            }
        }
    }

    // Pen-name profiles.
    for p in pdb::get_pen_name_profiles(lib)? {
        match pdb::get_pen_name_profile(book, &p.id)? {
            Some(b) if !is_newer(&p.modified_at, &b.modified_at) => {}
            _ => {
                put_profile(book, &p)?;
                report.to_book += 1;
            }
        }
    }
    for p in pdb::get_pen_name_profiles(book)? {
        if is_deleted(lib, &p.id)? {
            if !in_use(book, "pen_name_profile_id", &p.id)? {
                pdb::delete_pen_name_profile(book, &p.id)?;
                report.removed_from_book += 1;
            }
            continue;
        }
        match pdb::get_pen_name_profile(lib, &p.id)? {
            Some(l) if !is_newer(&p.modified_at, &l.modified_at) => {}
            _ => {
                put_profile(lib, &p)?;
                report.to_library += 1;
            }
        }
    }

    // Series, then this book's own place in them.
    for s in pdb::series::get_series_list(lib)? {
        match pdb::series::get_series(book, &s.id)? {
            Some(b) if !is_newer(&s.modified_at, &b.modified_at) => {}
            _ => {
                pdb::series::put_series(book, &s)?;
                report.to_book += 1;
            }
        }
    }
    for s in pdb::series::get_series_list(book)? {
        if is_deleted(lib, &s.id)? {
            if !in_use(book, "series_id", &s.id)? {
                pdb::series::delete_series(book, &s.id)?;
                report.removed_from_book += 1;
            }
            continue;
        }
        match pdb::series::get_series(lib, &s.id)? {
            Some(l) if !is_newer(&s.modified_at, &l.modified_at) => {}
            _ => {
                pdb::series::put_series(lib, &s)?;
                report.to_library += 1;
            }
        }
    }
    for s in pdb::series::place_book_in_series(book)? {
        if !is_deleted(lib, &s.id)? {
            pdb::series::put_series(lib, &s)?;
            report.to_library += 1;
        }
    }

    book_tx.commit()?;
    lib_tx.commit()?;
    Ok(report)
}

#[cfg(test)]
#[path = "shared_tests.rs"]
mod tests;
