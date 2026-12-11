//! Series commands. Each change is written to the open book and mirrored to
//! the app library, like presets and pen-name profiles, so other books pick
//! it up when they next open.

use super::{err, parse_id, require_name, with_conn, CmdResult};
use crate::commands::library;
use crate::commands::AppState;
use crate::db::publish::series::{self, BookSeries, Series};
use crate::library::shared::ItemKind;
use rusqlite::Connection;
use tauri::State;

fn book_id(conn: &Connection) -> CmdResult<uuid::Uuid> {
    let raw: String = conn
        .query_row("SELECT id FROM book LIMIT 1", [], |row| row.get(0))
        .map_err(err)?;
    parse_id(&raw)
}

/// Save a new or changed series. Returns it and any other series whose
/// book list moved with it.
pub fn save_series_in(conn: &Connection, mut s: Series) -> CmdResult<Vec<Series>> {
    s.name = require_name(&s.name, "Series name")?;
    s.books.retain(|b| !b.title.trim().is_empty());
    let now = crate::db::publish::models::now();
    if series::get_series(conn, &s.id).map_err(err)?.is_none() {
        s.created_at = now.clone();
    }
    s.modified_at = now;
    series::put_series(conn, &s).map_err(err)?;
    let mut changed = series::place_book_in_series(conn).map_err(err)?;
    if !changed.iter().any(|c| c.id == s.id) {
        changed.push(s);
    }
    Ok(changed)
}

/// Put the book in a series (or none), at a number. Returns the series whose
/// book lists changed.
pub fn set_book_series_in(conn: &Connection, value: &BookSeries) -> CmdResult<Vec<Series>> {
    if let Some(id) = value.series_id {
        if series::get_series(conn, &id).map_err(err)?.is_none() {
            return Err(format!("Series not found: {id}"));
        }
    }
    series::set_book_series(conn, &book_id(conn)?, value).map_err(err)?;
    series::place_book_in_series(conn).map_err(err)
}

fn mirror(state: &State<'_, AppState>, changed: &[Series]) {
    for s in changed {
        library::mirror_series(state, s);
    }
}

#[tauri::command]
pub async fn list_series(state: State<'_, AppState>) -> CmdResult<Vec<Series>> {
    with_conn(&state, |conn| series::get_series_list(conn).map_err(err))
}

#[tauri::command]
pub async fn get_book_series(state: State<'_, AppState>) -> CmdResult<BookSeries> {
    with_conn(&state, |conn| {
        series::get_book_series(conn, &book_id(conn)?).map_err(err)
    })
}

#[tauri::command]
pub async fn save_series(series: Series, state: State<'_, AppState>) -> CmdResult<Vec<Series>> {
    let changed = with_conn(&state, |conn| save_series_in(conn, series))?;
    mirror(&state, &changed);
    with_conn(&state, |conn| series::get_series_list(conn).map_err(err))
}

#[tauri::command]
pub async fn set_book_series(
    value: BookSeries,
    state: State<'_, AppState>,
) -> CmdResult<Vec<Series>> {
    let changed = with_conn(&state, |conn| set_book_series_in(conn, &value))?;
    mirror(&state, &changed);
    with_conn(&state, |conn| series::get_series_list(conn).map_err(err))
}

#[tauri::command]
pub async fn delete_series(
    series_id: String,
    state: State<'_, AppState>,
) -> CmdResult<Vec<Series>> {
    let id = parse_id(&series_id)?;
    with_conn(&state, |conn| {
        series::delete_series(conn, &id).map_err(err)?;
        Ok(())
    })?;
    library::mirror_delete(&state, ItemKind::Series, &id);
    with_conn(&state, |conn| series::get_series_list(conn).map_err(err))
}
