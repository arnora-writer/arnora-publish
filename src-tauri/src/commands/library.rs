//! Commands for the app library: settings, the shared preset and pen-name
//! library, and the one-time import from Arnora Writer.

use crate::commands::publish::epubcheck;
use crate::commands::AppState;
use crate::db::publish::{PenNameProfile, Preset};
use crate::library::arnora_writer::{self, ImportReport};
use crate::library::settings::{self, AppSettings};
use crate::library::shared::{self, ItemKind, SyncReport};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};

type CmdResult<T> = Result<T, String>;

const NO_LIBRARY: &str =
    "The app's settings folder isn't available, so this can't be saved. Check that the app can write to its data folder.";

fn err(e: rusqlite::Error) -> String {
    e.to_string()
}

// ============================================================================
// Keeping the library and the open book in step
// ============================================================================

/// Sync the open book with the shared library. Never fails a book: a library
/// problem is only logged.
pub fn sync_open_book(state: &AppState) -> Option<SyncReport> {
    let result = state.with_book(|book| {
        state
            .with_library(|lib| shared::sync_book(lib, &book.conn).map_err(err))
            .map(|r| r.unwrap_or_default())
    });
    match result {
        Ok(report) => Some(report),
        Err(e) => {
            eprintln!("Couldn't sync presets and pen names with the app library: {e}");
            None
        }
    }
}

fn log(result: Result<Option<()>, String>) {
    if let Err(e) = result {
        eprintln!("Couldn't update the app library: {e}");
    }
}

/// A preset was made or changed in the open book.
pub fn mirror_preset(state: &AppState, preset: &Preset) {
    if !preset.builtin {
        log(state.with_library(|lib| shared::put_preset(lib, preset).map_err(err)));
    }
}

/// A pen-name profile was made or changed in the open book.
pub fn mirror_profile(state: &AppState, profile: &PenNameProfile) {
    log(state.with_library(|lib| shared::put_profile(lib, profile).map_err(err)));
}

/// A series was made or changed in the open book.
pub fn mirror_series(state: &AppState, series: &crate::db::publish::Series) {
    log(state.with_library(|lib| crate::db::publish::series::put_series(lib, series).map_err(err)));
}

/// A preset, profile or series was deleted in the open book.
pub fn mirror_delete(state: &AppState, kind: ItemKind, id: &uuid::Uuid) {
    log(state.with_library(|lib| shared::forget_item(lib, kind, id).map_err(err)));
}

// ============================================================================
// Settings
// ============================================================================

/// The saved settings, or the defaults when there's no library.
pub fn current_settings(state: &AppState) -> AppSettings {
    state
        .with_library(|lib| settings::load(lib).map_err(err))
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// Where to look for EPUBCheck: the environment, then the path in Settings.
/// `ARNORA_EPUBCHECK` still wins, so a test run can point elsewhere.
pub fn epubcheck_paths(state: &AppState) -> epubcheck::SearchPaths {
    with_settings_path(
        epubcheck::SearchPaths::from_env(),
        current_settings(state).epubcheck_path,
    )
}

fn with_settings_path(
    mut paths: epubcheck::SearchPaths,
    setting: Option<String>,
) -> epubcheck::SearchPaths {
    if paths.override_path.is_none() {
        paths.override_path = setting.map(PathBuf::from);
    }
    paths
}

/// Save settings, keeping the import date (only the import sets it).
pub fn save_settings(state: &AppState, next: AppSettings) -> CmdResult<AppSettings> {
    state
        .with_library(|lib| {
            let mut next = next.tidied();
            next.arnora_writer_imported_at =
                settings::load(lib).map_err(err)?.arnora_writer_imported_at;
            settings::save(lib, &next).map_err(err)?;
            Ok(next)
        })?
        .ok_or_else(|| NO_LIBRARY.to_string())
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> CmdResult<AppSettings> {
    Ok(current_settings(&state))
}

#[tauri::command]
pub async fn update_settings(
    settings: AppSettings,
    state: State<'_, AppState>,
) -> CmdResult<AppSettings> {
    save_settings(&state, settings)
}

// ============================================================================
// Import from Arnora Writer
// ============================================================================

/// What Settings shows before an import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArnoraWriterStatus {
    /// Where Arnora Writer's data would be on this computer.
    pub path: Option<String>,
    /// What an import from `path` would bring in, when the file is there.
    pub available: Option<ImportReport>,
    /// Why `available` is empty, when the file is there but unreadable.
    pub problem: Option<String>,
    pub imported_at: Option<String>,
}

/// What an import did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArnoraWriterImport {
    pub report: ImportReport,
    pub imported_at: String,
    /// How the open book changed, if one is open.
    pub book: Option<SyncReport>,
}

pub fn status_for(state: &AppState, path: Option<PathBuf>) -> CmdResult<ArnoraWriterStatus> {
    let imported_at = current_settings(state).arnora_writer_imported_at;
    let Some(path) = path else {
        return Ok(ArnoraWriterStatus {
            path: None,
            available: None,
            problem: None,
            imported_at,
        });
    };
    let (available, problem) = if path.is_file() {
        match state.with_library(|lib| Ok(arnora_writer::preview(lib, &path)))? {
            Some(Ok(report)) => (Some(report), None),
            Some(Err(e)) => (None, Some(e)),
            None => (None, Some(NO_LIBRARY.to_string())),
        }
    } else {
        (None, None)
    };
    Ok(ArnoraWriterStatus {
        path: Some(path.display().to_string()),
        available,
        problem,
        imported_at,
    })
}

pub fn import_from(state: &AppState, path: &Path) -> CmdResult<ArnoraWriterImport> {
    let now = chrono::Utc::now().to_rfc3339();
    let report = state
        .with_library(|lib| {
            let report = arnora_writer::import(lib, path)?;
            let mut s = settings::load(lib).map_err(err)?;
            s.arnora_writer_imported_at = Some(now.clone());
            settings::save(lib, &s).map_err(err)?;
            Ok(report)
        })?
        .ok_or_else(|| NO_LIBRARY.to_string())?;
    let book = if state.is_open() {
        sync_open_book(state)
    } else {
        None
    };
    Ok(ArnoraWriterImport {
        report,
        imported_at: now,
        book,
    })
}

fn default_writer_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .and_then(|dir| arnora_writer::default_path(&dir))
}

#[tauri::command]
pub async fn arnora_writer_status(
    path: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<ArnoraWriterStatus> {
    let path = path
        .map(PathBuf::from)
        .or_else(|| default_writer_path(&app));
    status_for(&state, path)
}

#[tauri::command]
pub async fn import_from_arnora_writer(
    path: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> CmdResult<ArnoraWriterImport> {
    let path = path
        .map(PathBuf::from)
        .or_else(|| default_writer_path(&app))
        .ok_or("Arnora Writer's data folder couldn't be worked out on this computer.")?;
    import_from(&state, &path)
}

#[cfg(test)]
#[path = "library_tests.rs"]
mod tests;
