//! Book files: make one from a manuscript, open, close, and edit its details.
//!
//! Each command is a thin wrapper over a function that takes plain values or a
//! `&Connection`, so the logic is tested without a Tauri runtime.

use rusqlite::Connection;
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::State;

use super::state::{AppState, OpenBook};
use crate::db::{self, BookMeta, Source};
use crate::kindling_derived::html::count_words;
use crate::library::{self, RecentBook};
use crate::parsers::docx::{DocxOptions, DocxPreview, ParsedDocx};
use crate::parsers::{self, source_hash};

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// What the app shows about the open book.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BookInfo {
    pub path: String,
    pub book: BookMeta,
    pub source: Option<Source>,
    pub outline: Vec<ChapterOutline>,
    /// The cover picture the manuscript opens with, which editions use
    /// unless they choose their own.
    pub cover_picture: Option<crate::parsers::docx::FoundPicture>,
}

/// One row of the book's outline: a part or a chapter, with its size.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChapterOutline {
    pub id: uuid::Uuid,
    pub title: String,
    pub is_part: bool,
    pub scene_count: usize,
    pub word_count: usize,
}

pub fn outline(conn: &Connection, book_id: &uuid::Uuid) -> CmdResult<Vec<ChapterOutline>> {
    let mut rows = Vec::new();
    for chapter in db::get_chapters(conn, book_id).map_err(err)? {
        let scenes = db::get_scenes(conn, &chapter.id).map_err(err)?;
        rows.push(ChapterOutline {
            id: chapter.id,
            title: chapter.title,
            is_part: chapter.is_part,
            scene_count: scenes.len(),
            word_count: scenes.iter().map(|s| count_words(&s.html)).sum(),
        });
    }
    Ok(rows)
}

fn cover_picture(
    conn: &Connection,
    book_id: &uuid::Uuid,
) -> CmdResult<Option<crate::parsers::docx::FoundPicture>> {
    let Some(id) = db::get_book_cover(conn, book_id).map_err(err)? else {
        return Ok(None);
    };
    let Some((name, data)) = db::get_asset(conn, &id).map_err(err)? else {
        return Ok(None);
    };
    Ok(
        crate::commands::publish::epub::sniff_image(&data).map(|info| {
            crate::parsers::docx::FoundPicture {
                name,
                width_px: info.width,
                height_px: info.height,
            }
        }),
    )
}

pub fn book_info(path: &Path, conn: &Connection) -> CmdResult<BookInfo> {
    let book = db::get_book(conn)
        .map_err(err)?
        .ok_or_else(|| format!("{} has no book in it.", path.display()))?;
    Ok(BookInfo {
        path: path.display().to_string(),
        source: db::get_source(conn, &book.id).map_err(err)?,
        outline: outline(conn, &book.id)?,
        cover_picture: cover_picture(conn, &book.id)?,
        book,
    })
}

/// Write a parsed manuscript into an empty book database: the book, its
/// chapters and scenes, and where it came from. One transaction.
pub fn insert_parsed(
    conn: &mut Connection,
    parsed: &ParsedDocx,
    source_path: &Path,
    options: Option<&DocxOptions>,
) -> CmdResult<()> {
    let source = Source {
        kind: parsed.source_kind,
        path: source_path.display().to_string(),
        content_hash: source_hash(source_path)?,
        options: serde_json::to_string(options.unwrap_or(&parsed.preview.options)).map_err(err)?,
        imported_at: chrono::Utc::now().to_rfc3339(),
    };
    let tx = conn.transaction().map_err(err)?;
    db::insert_book(&tx, &parsed.book).map_err(err)?;
    db::set_source(&tx, &parsed.book.id, &source).map_err(err)?;
    for chapter in &parsed.chapters {
        db::insert_chapter(&tx, chapter).map_err(err)?;
    }
    for scene in &parsed.scenes {
        db::insert_scene(&tx, scene).map_err(err)?;
    }
    db::sync_assets(&tx, &parsed.book.id, &parsed.images).map_err(err)?;
    db::set_book_cover(&tx, &parsed.book.id, parsed.cover.as_ref()).map_err(err)?;
    for item in &parsed.matter {
        crate::db::publish::insert_matter_item_in(&tx, item).map_err(err)?;
    }
    tx.commit().map_err(err)
}

/// Read `source` and write a new book file at `book_path`. On any failure the
/// half-written book file is removed, and an existing file is never touched.
pub fn create_book(
    source: &Path,
    book_path: &Path,
    options: Option<&DocxOptions>,
) -> CmdResult<OpenBook> {
    let parsed = parsers::parse_manuscript(source, options)?;
    let mut conn = db::create_book_file(book_path).map_err(err)?;
    if let Err(e) = insert_parsed(&mut conn, &parsed, source, options) {
        drop(conn);
        let _ = std::fs::remove_file(book_path);
        return Err(e);
    }
    Ok(OpenBook {
        path: book_path.to_path_buf(),
        book_id: parsed.book.id,
        conn,
    })
}

/// Open an existing book file.
pub fn open_book_at(path: &Path) -> CmdResult<OpenBook> {
    let conn = db::open_book_file(path).map_err(err)?;
    let book = db::get_book(&conn)
        .map_err(err)?
        .ok_or_else(|| format!("{} has no book in it.", path.display()))?;
    Ok(OpenBook {
        path: path.to_path_buf(),
        book_id: book.id,
        conn,
    })
}

/// Save edited book details. The id must be the open book's.
pub fn update_details(open: &OpenBook, mut book: BookMeta) -> CmdResult<BookMeta> {
    if book.id != open.book_id {
        return Err("That isn't the open book.".into());
    }
    book.title = book.title.trim().to_string();
    if book.title.is_empty() {
        return Err("Title can't be empty".into());
    }
    book.language = book.language.trim().to_string();
    if book.language.is_empty() {
        book.language = "en".into();
    }
    db::update_book(&open.conn, &book).map_err(err)
}

/// Remember the book in the app library's recent list. A library failure
/// never stops a book from opening.
fn remember(state: &AppState, info: &BookInfo) {
    let _ = state.with_library(|conn| {
        library::record_opened(
            conn,
            Path::new(&info.path),
            &info.book.title,
            info.book.author.as_deref(),
        )
        .map_err(err)
    });
}

// ============================================================================
// Commands
// ============================================================================

/// What importing `path` with `options` would create, for the mapping preview.
#[tauri::command]
pub async fn preview_manuscript_import(
    path: String,
    options: Option<DocxOptions>,
) -> CmdResult<DocxPreview> {
    parsers::preview_manuscript(Path::new(&path), options.as_ref())
}

/// Make a new book file at `book_path` from the manuscript at `source_path`,
/// and open it.
#[tauri::command]
pub async fn create_book_from_manuscript(
    source_path: String,
    book_path: String,
    options: Option<DocxOptions>,
    state: State<'_, AppState>,
) -> CmdResult<BookInfo> {
    let open = create_book(
        Path::new(&source_path),
        Path::new(&book_path),
        options.as_ref(),
    )?;
    let info = book_info(&open.path, &open.conn)?;
    state.set_book(open)?;
    super::library::sync_open_book(&state);
    remember(&state, &info);
    Ok(info)
}

#[tauri::command]
pub async fn open_book(path: String, state: State<'_, AppState>) -> CmdResult<BookInfo> {
    let open = open_book_at(&PathBuf::from(path))?;
    let info = book_info(&open.path, &open.conn)?;
    state.set_book(open)?;
    super::library::sync_open_book(&state);
    remember(&state, &info);
    Ok(info)
}

#[tauri::command]
pub async fn close_book(state: State<'_, AppState>) -> CmdResult<()> {
    state.close_book()
}

/// The open book, or `None` when no book is open.
#[tauri::command]
pub async fn get_open_book(state: State<'_, AppState>) -> CmdResult<Option<BookInfo>> {
    if !state.is_open() {
        return Ok(None);
    }
    state.with_book(|open| book_info(&open.path, &open.conn).map(Some))
}

#[tauri::command]
pub async fn update_book_details(
    book: BookMeta,
    state: State<'_, AppState>,
) -> CmdResult<BookMeta> {
    let (saved, path) =
        state.with_book(|open| Ok((update_details(open, book)?, open.path.clone())))?;
    let _ = state.with_library(|conn| {
        library::record_opened(conn, &path, &saved.title, saved.author.as_deref()).map_err(err)
    });
    Ok(saved)
}

/// Recent books, newest first. Empty when the app library is unavailable.
#[tauri::command]
pub async fn list_recent_books(state: State<'_, AppState>) -> CmdResult<Vec<RecentBook>> {
    Ok(state
        .with_library(|conn| library::list_recent(conn).map_err(err))?
        .unwrap_or_default())
}

/// Take a book off the recent list; the file is left alone.
#[tauri::command]
pub async fn forget_recent_book(path: String, state: State<'_, AppState>) -> CmdResult<()> {
    state
        .with_library(|conn| library::forget(conn, &path).map_err(err))
        .map(|_| ())
}

#[cfg(test)]
#[path = "book_tests.rs"]
mod tests;
