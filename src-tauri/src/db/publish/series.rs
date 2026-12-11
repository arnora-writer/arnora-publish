//! Series: a named run of books under one pen name, kept in the app library
//! and copied into every book file (like pen-name profiles), so a book lays
//! out the same on a computer without the library.
//!
//! A book joins a series through its one `book_series` row (series id and
//! number). The series' own `books` list is what the "Also by" and "Also in
//! this series" pages read: a book file adds and updates its own entry each
//! time it is opened (`library::shared::sync_book`), and books made outside
//! the app can be typed in.

use super::models::now;
use rusqlite::{params, Connection, OptionalExtension, Result, Row};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The `series` table, the same in a book file and in the app library.
pub const SERIES_TABLE: &str = "
    CREATE TABLE IF NOT EXISTS series (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        pen_name_profile_id TEXT,
        title_line TEXT,
        newsletter_html TEXT,
        books TEXT NOT NULL DEFAULT '[]',
        created_at TEXT NOT NULL,
        modified_at TEXT NOT NULL
    );";

/// The title-page line when a series has none of its own.
pub const DEFAULT_TITLE_LINE: &str = "Book {number} of {series}";

/// One book in a series' list.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct SeriesBook {
    /// The book file's id, for books made in the app. `None` for a book typed
    /// in by hand.
    pub book_id: Option<Uuid>,
    pub title: String,
    /// As written: "1", "2.5", "Prequel".
    pub number: Option<String>,
    /// Store link for the ebook's lists; print shows the title only.
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Series {
    pub id: Uuid,
    pub name: String,
    /// The pen name whose "Also by" page lists this series.
    pub pen_name_profile_id: Option<Uuid>,
    /// Title-page line with `{series}` and `{number}` placeholders. `None`
    /// uses [`DEFAULT_TITLE_LINE`]; an empty string turns the line off.
    pub title_line: Option<String>,
    /// The series' "Join my readers" text, used by a Newsletter page that has
    /// none of its own. HTML, the same subset as matter.
    pub newsletter_html: Option<String>,
    pub books: Vec<SeriesBook>,
    pub created_at: String,
    pub modified_at: String,
}

/// A series number as a sort key: numbers in order, anything else after them.
fn number_key(number: Option<&str>) -> f64 {
    number
        .map(str::trim)
        .and_then(|n| n.parse::<f64>().ok())
        .filter(|n| n.is_finite())
        .unwrap_or(f64::INFINITY)
}

impl Series {
    pub fn new(name: String) -> Self {
        let created = now();
        Self {
            id: Uuid::new_v4(),
            name,
            pen_name_profile_id: None,
            title_line: None,
            newsletter_html: None,
            books: Vec::new(),
            created_at: created.clone(),
            modified_at: created,
        }
    }

    /// The books in reading order: by number, keeping the typed order for
    /// books with the same number or none, which go last.
    pub fn in_order(&self) -> Vec<&SeriesBook> {
        let mut books: Vec<&SeriesBook> = self
            .books
            .iter()
            .filter(|b| !b.title.trim().is_empty())
            .collect();
        books.sort_by(|a, b| {
            number_key(a.number.as_deref()).total_cmp(&number_key(b.number.as_deref()))
        });
        books
    }

    /// The title-page line for book `number`, or `None` when the series turns
    /// it off. Without a number, `{number}` lines fall back to the name.
    pub fn title_line_for(&self, number: Option<&str>) -> Option<String> {
        let template = self
            .title_line
            .as_deref()
            .unwrap_or(DEFAULT_TITLE_LINE)
            .trim();
        if template.is_empty() || self.name.trim().is_empty() {
            return None;
        }
        let number = number.map(str::trim).filter(|n| !n.is_empty());
        let line = match number {
            Some(n) => template.replace("{number}", n),
            None if template.contains("{number}") => "{series}".to_string(),
            None => template.to_string(),
        };
        Some(line.replace("{series}", self.name.trim()))
    }

    /// Put `book` in the list as the entry for `book_id`, adding it if
    /// missing. Returns whether anything changed.
    pub fn place_book(&mut self, book_id: Uuid, title: &str, number: Option<&str>) -> bool {
        let number = number
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(String::from);
        if let Some(entry) = self.books.iter_mut().find(|b| b.book_id == Some(book_id)) {
            if entry.title == title && entry.number == number {
                return false;
            }
            entry.title = title.to_string();
            entry.number = number;
            return true;
        }
        // A book typed in by hand with the same title becomes this book's entry.
        if let Some(entry) = self
            .books
            .iter_mut()
            .find(|b| b.book_id.is_none() && b.title.trim().eq_ignore_ascii_case(title.trim()))
        {
            entry.book_id = Some(book_id);
            entry.title = title.to_string();
            if number.is_some() {
                entry.number = number;
            }
            return true;
        }
        self.books.push(SeriesBook {
            book_id: Some(book_id),
            title: title.to_string(),
            number,
            url: None,
        });
        true
    }

    /// Drop the entry for `book_id`. Returns whether there was one.
    pub fn remove_book(&mut self, book_id: Uuid) -> bool {
        let before = self.books.len();
        self.books.retain(|b| b.book_id != Some(book_id));
        self.books.len() != before
    }
}

/// Which series a book belongs to, and where.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct BookSeries {
    pub series_id: Option<Uuid>,
    pub series_number: Option<String>,
}

fn to_json<T: Serialize>(value: &T) -> Result<String> {
    serde_json::to_string(value).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

const COLUMNS: &str =
    "id, name, pen_name_profile_id, title_line, newsletter_html, books, created_at, modified_at";

fn from_row(row: &Row) -> Result<Series> {
    let uuid = |s: Option<String>| s.and_then(|s| Uuid::parse_str(&s).ok());
    Ok(Series {
        id: uuid(Some(row.get(0)?)).unwrap_or_default(),
        name: row.get(1)?,
        pen_name_profile_id: uuid(row.get(2)?),
        title_line: row.get(3)?,
        newsletter_html: row.get(4)?,
        books: serde_json::from_str(&row.get::<_, String>(5)?).unwrap_or_default(),
        created_at: row.get(6)?,
        modified_at: row.get(7)?,
    })
}

/// Every series, by name.
pub fn get_series_list(conn: &Connection) -> Result<Vec<Series>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM series ORDER BY name COLLATE NOCASE"
    ))?;
    let rows = stmt.query_map([], from_row)?;
    rows.collect()
}

pub fn get_series(conn: &Connection, id: &Uuid) -> Result<Option<Series>> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM series WHERE id = ?1"),
        params![id.to_string()],
        from_row,
    )
    .optional()
}

/// Write a series as it is, timestamps included, inserting or updating.
pub fn put_series(conn: &Connection, s: &Series) -> Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO series ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET name = ?2, pen_name_profile_id = ?3,
                 title_line = ?4, newsletter_html = ?5, books = ?6, modified_at = ?8"
        ),
        params![
            s.id.to_string(),
            s.name,
            s.pen_name_profile_id.map(|id| id.to_string()),
            s.title_line,
            s.newsletter_html,
            to_json(&s.books)?,
            s.created_at,
            s.modified_at,
        ],
    )?;
    Ok(())
}

pub fn delete_series(conn: &Connection, id: &Uuid) -> Result<bool> {
    Ok(conn.execute("DELETE FROM series WHERE id = ?1", params![id.to_string()])? > 0)
}

/// The book's series and number (both `None` when it has none).
pub fn get_book_series(conn: &Connection, book_id: &Uuid) -> Result<BookSeries> {
    Ok(conn
        .query_row(
            "SELECT series_id, series_number FROM book_series WHERE book_id = ?1",
            params![book_id.to_string()],
            |row| {
                Ok(BookSeries {
                    series_id: row
                        .get::<_, Option<String>>(0)?
                        .and_then(|s| Uuid::parse_str(&s).ok()),
                    series_number: row.get(1)?,
                })
            },
        )
        .optional()?
        .unwrap_or_default())
}

pub fn set_book_series(conn: &Connection, book_id: &Uuid, value: &BookSeries) -> Result<()> {
    let number = value
        .series_number
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    conn.execute(
        "INSERT INTO book_series (book_id, series_id, series_number) VALUES (?1, ?2, ?3)
         ON CONFLICT(book_id) DO UPDATE SET series_id = ?2, series_number = ?3",
        params![
            book_id.to_string(),
            value.series_id.map(|id| id.to_string()),
            number
        ],
    )?;
    Ok(())
}

/// Keep this book's entry in the series lists in step with its title and
/// series: added to or updated in its own series, removed from any other.
/// Returns the series that changed (already written to the book), for the
/// library to follow.
pub fn place_book_in_series(conn: &Connection) -> Result<Vec<Series>> {
    let Some((book_id, title)) = conn
        .query_row("SELECT id, title FROM book LIMIT 1", [], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .optional()?
    else {
        return Ok(Vec::new());
    };
    let Ok(book_id) = Uuid::parse_str(&book_id) else {
        return Ok(Vec::new());
    };
    let own = get_book_series(conn, &book_id)?;
    let mut changed = Vec::new();
    for mut series in get_series_list(conn)? {
        let moved = if own.series_id == Some(series.id) {
            series.place_book(book_id, &title, own.series_number.as_deref())
        } else {
            series.remove_book(book_id)
        };
        if moved {
            series.modified_at = now();
            put_series(conn, &series)?;
            changed.push(series);
        }
    }
    Ok(changed)
}

/// Version 1 files kept the series as free text on each edition. Give each
/// book the series its first edition named (one row per name), so the series
/// picker and the library pick it up.
pub fn migrate_edition_series(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT e.book_id, e.series_name, e.series_number, e.pen_name_profile_id
         FROM editions e
         WHERE TRIM(COALESCE(e.series_name, '')) <> ''
           AND NOT EXISTS (SELECT 1 FROM book_series b WHERE b.book_id = e.book_id)
         ORDER BY e.position",
    )?;
    let rows: Vec<(String, String, Option<String>, Option<String>)> = stmt
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<Result<_>>()?;
    let mut done = std::collections::HashSet::new();
    for (book_id, name, number, profile) in rows {
        if !done.insert(book_id.clone()) {
            continue;
        }
        let Ok(book_id) = Uuid::parse_str(&book_id) else {
            continue;
        };
        let name = name.trim().to_string();
        let mut series = match get_series_list(conn)?
            .into_iter()
            .find(|s| s.name.trim().eq_ignore_ascii_case(&name))
        {
            Some(s) => s,
            None => Series::new(name),
        };
        if series.pen_name_profile_id.is_none() {
            series.pen_name_profile_id = profile.and_then(|p| Uuid::parse_str(&p).ok());
        }
        put_series(conn, &series)?;
        set_book_series(
            conn,
            &book_id,
            &BookSeries {
                series_id: Some(series.id),
                series_number: number,
            },
        )?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "series_tests.rs"]
mod tests;
