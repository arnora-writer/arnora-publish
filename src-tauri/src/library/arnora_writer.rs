//! The one-time import from Arnora Writer, the app this one succeeds.
//!
//! Arnora Writer kept its presets and pen-name profiles in `kindling.db` in
//! its own app-data folder (identifier `com.arnorawriter.app`), in tables of
//! the same shape as ours. The import opens that file read-only and copies
//! the writer's own presets (never the built-ins) and profiles into the app
//! library. Items already there are left alone; nothing in Arnora Writer's
//! file changes.

use super::shared;
use crate::db::publish as pdb;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const IDENTIFIER: &str = "com.arnorawriter.app";
pub const DB_FILE: &str = "kindling.db";

/// Where Arnora Writer keeps its data, next to this app's own data folder
/// (both live in the platform's app-data folder, under their identifiers).
pub fn default_path(our_data_dir: &Path) -> Option<PathBuf> {
    our_data_dir
        .parent()
        .map(|dir| dir.join(IDENTIFIER).join(DB_FILE))
}

/// What the import found or did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub presets: usize,
    pub pen_names: usize,
    /// Items the library already had.
    pub skipped: usize,
}

fn open_read_only(path: &Path) -> Result<Connection, String> {
    if !path.is_file() {
        return Err(format!(
            "Arnora Writer's data wasn't found at {}.",
            path.display()
        ));
    }
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("Couldn't open {}: {e}", path.display()))?;
    let tables: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table'
             AND name IN ('presets', 'pen_name_profiles')",
            [],
            |r| r.get(0),
        )
        .map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
    if tables < 2 {
        return Err(format!(
            "{} has no presets or pen names to import. Is it Arnora Writer's data file?",
            path.display()
        ));
    }
    Ok(conn)
}

/// How many items an import from `path` would bring in, without changing
/// anything.
pub fn preview(lib: &Connection, path: &Path) -> Result<ImportReport, String> {
    run(lib, path, false)
}

/// Copy Arnora Writer's own presets and pen-name profiles into the library.
pub fn import(lib: &Connection, path: &Path) -> Result<ImportReport, String> {
    run(lib, path, true)
}

fn run(lib: &Connection, path: &Path, write: bool) -> Result<ImportReport, String> {
    let source = open_read_only(path)?;
    let e = |e: rusqlite::Error| format!("Couldn't import from Arnora Writer: {e}");
    let presets = shared::custom_presets(&source).map_err(e)?;
    let profiles = pdb::get_pen_name_profiles(&source).map_err(e)?;
    let mut report = ImportReport::default();
    let tx = lib.unchecked_transaction().map_err(e)?;
    for p in presets {
        if pdb::get_preset(lib, &p.id).map_err(e)?.is_some() {
            report.skipped += 1;
        } else {
            if write {
                shared::undelete(lib, &p.id).map_err(e)?;
                shared::put_preset(lib, &p).map_err(e)?;
            }
            report.presets += 1;
        }
    }
    for p in profiles {
        if pdb::get_pen_name_profile(lib, &p.id).map_err(e)?.is_some() {
            report.skipped += 1;
        } else {
            if write {
                shared::undelete(lib, &p.id).map_err(e)?;
                shared::put_profile(lib, &p).map_err(e)?;
            }
            report.pen_names += 1;
        }
    }
    tx.commit().map_err(e)?;
    Ok(report)
}

#[cfg(test)]
#[path = "arnora_writer_tests.rs"]
mod tests;
