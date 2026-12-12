//! The manuscript inside a book file: the book's own details, where it was
//! imported from, and its parts, chapters and scenes.
//!
//! A scene is a run of prose between scene breaks, stored as the small HTML
//! subset the Book IR reads (`p`, `em`, `strong`, `u`, `s`, `br`, `h1`-`h6`,
//! `blockquote`, `ul`/`ol`/`li`, `hr`, small-caps spans, `figure` with
//! `<img src="asset:…">` and `figcaption`, and `<arnora-note>` notes).
//! Importers write it; nothing in the app edits it. The images it names are
//! rows of `assets`, kept in step with the manuscript on every import.

use rusqlite::{params, Connection, OptionalExtension, Result, Row};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn parse_uuid(raw: &str) -> Uuid {
    Uuid::parse_str(raw).unwrap_or_default()
}

/// Create the manuscript tables. Idempotent.
pub fn initialize(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS book (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            subtitle TEXT,
            author TEXT,
            language TEXT NOT NULL DEFAULT 'en',
            created_at TEXT NOT NULL,
            modified_at TEXT NOT NULL,
            -- The cover picture the manuscript opens with (a row of assets).
            cover_asset_id TEXT
        );

        -- The file the manuscript was imported from, for Update manuscript.
        CREATE TABLE IF NOT EXISTS source (
            book_id TEXT PRIMARY KEY REFERENCES book(id) ON DELETE CASCADE,
            kind TEXT NOT NULL CHECK (kind IN ('docx', 'markdown', 'scrivener', 'epub')),
            path TEXT NOT NULL,
            content_hash TEXT NOT NULL,
            options TEXT NOT NULL DEFAULT '{}',
            imported_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS chapters (
            id TEXT PRIMARY KEY,
            book_id TEXT NOT NULL REFERENCES book(id) ON DELETE CASCADE,
            position INTEGER NOT NULL,
            title TEXT NOT NULL,
            is_part INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS scenes (
            id TEXT PRIMARY KEY,
            chapter_id TEXT NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
            position INTEGER NOT NULL,
            title TEXT NOT NULL DEFAULT '',
            html TEXT NOT NULL DEFAULT ''
        );

        -- The manuscript's images, stored in the file so the book renders the
        -- same on any computer. The id comes from the image's bytes, so an
        -- unchanged image keeps its id when the manuscript is imported again.
        CREATE TABLE IF NOT EXISTS assets (
            id TEXT PRIMARY KEY,
            book_id TEXT NOT NULL REFERENCES book(id) ON DELETE CASCADE,
            name TEXT NOT NULL,
            media_type TEXT NOT NULL,
            data BLOB NOT NULL,
            created_at TEXT NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_chapters_book ON chapters(book_id, position);
        CREATE INDEX IF NOT EXISTS idx_scenes_chapter ON scenes(chapter_id, position);
        "#,
    )
}

// ============================================================================
// Images
// ============================================================================

/// An image read from a manuscript, ready to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedImage {
    pub id: Uuid,
    /// The file name it had in the manuscript, for people reading the file.
    pub name: String,
    pub media_type: String,
    pub data: Vec<u8>,
}

/// A PNG with transparency, flattened onto white (greyscale stays
/// greyscale). `None` when it has none, or can't be decoded.
fn opaque_png(data: &[u8]) -> Option<Vec<u8>> {
    use image::{DynamicImage, ImageBuffer, ImageFormat, Luma, Rgb};
    let img = image::load_from_memory_with_format(data, ImageFormat::Png).ok()?;
    if !img.color().has_alpha() {
        return None;
    }
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let over_white = |c: u8, a: u8| {
        ((u16::from(c) * u16::from(a) + 255 * (255 - u16::from(a)) + 127) / 255) as u8
    };
    let flat = if img.color().has_color() {
        DynamicImage::ImageRgb8(ImageBuffer::from_fn(w, h, |x, y| {
            let p = rgba.get_pixel(x, y).0;
            Rgb([
                over_white(p[0], p[3]),
                over_white(p[1], p[3]),
                over_white(p[2], p[3]),
            ])
        }))
    } else {
        DynamicImage::ImageLuma8(ImageBuffer::from_fn(w, h, |x, y| {
            let p = rgba.get_pixel(x, y).0;
            Luma([over_white(p[0], p[3])])
        }))
    };
    let mut out = std::io::Cursor::new(Vec::new());
    flat.write_to(&mut out, ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

impl ImportedImage {
    /// A PNG or JPEG, with an id made from its bytes. `None` for any other
    /// format (Word's EMF drawings, GIFs, SVGs), which the importers count
    /// as left out. A transparent PNG is flattened onto white, since print
    /// PDFs can't carry transparency.
    pub fn new(name: impl Into<String>, data: Vec<u8>) -> Option<Self> {
        use sha2::{Digest, Sha256};
        crate::commands::publish::epub::sniff_image(&data)?;
        let data = opaque_png(&data).unwrap_or(data);
        let info = crate::commands::publish::epub::sniff_image(&data)?;
        let digest = Sha256::digest(&data);
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&digest[..16]);
        Some(Self {
            id: uuid::Builder::from_random_bytes(bytes).into_uuid(),
            name: name.into(),
            media_type: info.media_type.to_string(),
            data,
        })
    }
}

/// Every stored image of the book, as `(id, bytes)`.
pub fn get_assets(conn: &Connection, book_id: &Uuid) -> Result<Vec<(Uuid, Vec<u8>)>> {
    let mut stmt = conn.prepare("SELECT id, data FROM assets WHERE book_id = ?1 ORDER BY id")?;
    let rows = stmt.query_map(params![book_id.to_string()], |row| {
        Ok((parse_uuid(&row.get::<_, String>(0)?), row.get(1)?))
    })?;
    rows.collect()
}

/// Make the stored images exactly `images`: add new ones, drop the rest.
pub fn sync_assets(conn: &Connection, book_id: &Uuid, images: &[ImportedImage]) -> Result<()> {
    let keep: Vec<String> = images.iter().map(|i| i.id.to_string()).collect();
    let mut stmt = conn.prepare("SELECT id FROM assets WHERE book_id = ?1")?;
    let stored: Vec<String> = stmt
        .query_map(params![book_id.to_string()], |row| row.get(0))?
        .collect::<Result<_>>()?;
    for id in stored.iter().filter(|id| !keep.contains(id)) {
        conn.execute("DELETE FROM assets WHERE id = ?1", params![id])?;
    }
    let now = now();
    for image in images {
        conn.execute(
            "INSERT OR IGNORE INTO assets (id, book_id, name, media_type, data, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                image.id.to_string(),
                book_id.to_string(),
                image.name,
                image.media_type,
                image.data,
                now
            ],
        )?;
    }
    Ok(())
}

// ============================================================================
// Book
// ============================================================================

/// The book's own details. A book file holds exactly one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookMeta {
    pub id: Uuid,
    pub title: String,
    pub subtitle: Option<String>,
    pub author: Option<String>,
    /// BCP 47 language tag, e.g. `en` or `en-GB`.
    pub language: String,
    pub created_at: String,
    pub modified_at: String,
}

impl BookMeta {
    pub fn new(title: impl Into<String>) -> Self {
        let now = now();
        Self {
            id: Uuid::new_v4(),
            title: title.into(),
            subtitle: None,
            author: None,
            language: "en".into(),
            created_at: now.clone(),
            modified_at: now,
        }
    }
}

fn book_from_row(row: &Row) -> Result<BookMeta> {
    Ok(BookMeta {
        id: parse_uuid(&row.get::<_, String>(0)?),
        title: row.get(1)?,
        subtitle: row.get(2)?,
        author: row.get(3)?,
        language: row.get(4)?,
        created_at: row.get(5)?,
        modified_at: row.get(6)?,
    })
}

pub fn insert_book(conn: &Connection, book: &BookMeta) -> Result<()> {
    conn.execute(
        "INSERT INTO book (id, title, subtitle, author, language, created_at, modified_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            book.id.to_string(),
            book.title,
            book.subtitle,
            book.author,
            book.language,
            book.created_at,
            book.modified_at
        ],
    )?;
    Ok(())
}

/// The file's book, or `None` for a file that has none yet.
pub fn get_book(conn: &Connection) -> Result<Option<BookMeta>> {
    conn.query_row(
        "SELECT id, title, subtitle, author, language, created_at, modified_at
         FROM book ORDER BY created_at LIMIT 1",
        [],
        book_from_row,
    )
    .optional()
}

/// Update the editable details. `id` and `created_at` never change.
pub fn update_book(conn: &Connection, book: &BookMeta) -> Result<BookMeta> {
    let modified = now();
    let changed = conn.execute(
        "UPDATE book SET title = ?2, subtitle = ?3, author = ?4, language = ?5, modified_at = ?6
         WHERE id = ?1",
        params![
            book.id.to_string(),
            book.title,
            book.subtitle,
            book.author,
            book.language,
            modified
        ],
    )?;
    if changed == 0 {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    Ok(BookMeta {
        modified_at: modified,
        ..book.clone()
    })
}

// ============================================================================
// Source
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Docx,
    Markdown,
    Scrivener,
    Epub,
}

impl SourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            SourceKind::Docx => "docx",
            SourceKind::Markdown => "markdown",
            SourceKind::Scrivener => "scrivener",
            SourceKind::Epub => "epub",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "docx" => Some(SourceKind::Docx),
            "markdown" => Some(SourceKind::Markdown),
            "scrivener" => Some(SourceKind::Scrivener),
            "epub" => Some(SourceKind::Epub),
            _ => None,
        }
    }
}

/// Where the manuscript came from. `options` is the importer's mapping (for
/// `.docx` and Markdown, `DocxOptions` as JSON), reused on re-import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub kind: SourceKind,
    pub path: String,
    pub content_hash: String,
    pub options: String,
    pub imported_at: String,
}

/// Schema 3: `source.kind` also allows `epub`. SQLite can't change a CHECK
/// constraint in place, so a book file made before that has its `source`
/// table rebuilt (it holds one row). Does nothing when the table already
/// allows it.
pub fn allow_epub_source(conn: &Connection) -> Result<()> {
    let sql: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'source'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if sql.is_none_or(|sql| sql.contains("'epub'")) {
        return Ok(());
    }
    conn.execute_batch(
        "SAVEPOINT allow_epub_source;
         CREATE TABLE source_new (
             book_id TEXT PRIMARY KEY REFERENCES book(id) ON DELETE CASCADE,
             kind TEXT NOT NULL CHECK (kind IN ('docx', 'markdown', 'scrivener', 'epub')),
             path TEXT NOT NULL,
             content_hash TEXT NOT NULL,
             options TEXT NOT NULL DEFAULT '{}',
             imported_at TEXT NOT NULL
         );
         INSERT INTO source_new (book_id, kind, path, content_hash, options, imported_at)
             SELECT book_id, kind, path, content_hash, options, imported_at FROM source;
         DROP TABLE source;
         ALTER TABLE source_new RENAME TO source;
         RELEASE allow_epub_source;",
    )
}

/// Schema 4: the book can carry the cover picture its manuscript opens with.
pub fn add_cover_asset(conn: &Connection) -> Result<()> {
    let has_column = conn
        .prepare("SELECT 1 FROM pragma_table_info('book') WHERE name = 'cover_asset_id'")?
        .exists([])?;
    if !has_column {
        conn.execute_batch("ALTER TABLE book ADD COLUMN cover_asset_id TEXT")?;
    }
    Ok(())
}

/// The cover picture the manuscript opens with: an asset id. Editions that
/// choose no cover of their own use it.
pub fn get_book_cover(conn: &Connection, book_id: &Uuid) -> Result<Option<Uuid>> {
    let raw: Option<Option<String>> = conn
        .query_row(
            "SELECT cover_asset_id FROM book WHERE id = ?1",
            params![book_id.to_string()],
            |row| row.get(0),
        )
        .optional()?;
    Ok(raw.flatten().and_then(|id| Uuid::parse_str(&id).ok()))
}

pub fn set_book_cover(conn: &Connection, book_id: &Uuid, cover: Option<&Uuid>) -> Result<()> {
    conn.execute(
        "UPDATE book SET cover_asset_id = ?2 WHERE id = ?1",
        params![book_id.to_string(), cover.map(Uuid::to_string)],
    )?;
    Ok(())
}

/// One stored image's bytes.
pub fn get_asset(conn: &Connection, id: &Uuid) -> Result<Option<(String, Vec<u8>)>> {
    conn.query_row(
        "SELECT name, data FROM assets WHERE id = ?1",
        params![id.to_string()],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
}

pub fn set_source(conn: &Connection, book_id: &Uuid, source: &Source) -> Result<()> {
    conn.execute(
        "INSERT INTO source (book_id, kind, path, content_hash, options, imported_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(book_id) DO UPDATE SET kind = excluded.kind, path = excluded.path,
             content_hash = excluded.content_hash, options = excluded.options,
             imported_at = excluded.imported_at",
        params![
            book_id.to_string(),
            source.kind.as_str(),
            source.path,
            source.content_hash,
            source.options,
            source.imported_at
        ],
    )?;
    Ok(())
}

pub fn get_source(conn: &Connection, book_id: &Uuid) -> Result<Option<Source>> {
    conn.query_row(
        "SELECT kind, path, content_hash, options, imported_at FROM source WHERE book_id = ?1",
        params![book_id.to_string()],
        |row| {
            let kind: String = row.get(0)?;
            Ok(Source {
                kind: SourceKind::parse(&kind).unwrap_or(SourceKind::Docx),
                path: row.get(1)?,
                content_hash: row.get(2)?,
                options: row.get(3)?,
                imported_at: row.get(4)?,
            })
        },
    )
    .optional()
}

// ============================================================================
// Chapters and scenes
// ============================================================================

/// A chapter, or a part heading when `is_part` is set (parts hold no scenes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chapter {
    pub id: Uuid,
    pub book_id: Uuid,
    pub position: i32,
    pub title: String,
    pub is_part: bool,
}

impl Chapter {
    pub fn new(book_id: Uuid, title: impl Into<String>, position: i32) -> Self {
        Self {
            id: Uuid::new_v4(),
            book_id,
            position,
            title: title.into(),
            is_part: false,
        }
    }

    pub fn with_is_part(mut self, is_part: bool) -> Self {
        self.is_part = is_part;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scene {
    pub id: Uuid,
    pub chapter_id: Uuid,
    pub position: i32,
    pub title: String,
    pub html: String,
}

impl Scene {
    pub fn new(chapter_id: Uuid, title: impl Into<String>, position: i32) -> Self {
        Self {
            id: Uuid::new_v4(),
            chapter_id,
            position,
            title: title.into(),
            html: String::new(),
        }
    }

    pub fn with_html(mut self, html: impl Into<String>) -> Self {
        self.html = html.into();
        self
    }
}

pub fn insert_chapter(conn: &Connection, chapter: &Chapter) -> Result<()> {
    conn.execute(
        "INSERT INTO chapters (id, book_id, position, title, is_part) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            chapter.id.to_string(),
            chapter.book_id.to_string(),
            chapter.position,
            chapter.title,
            chapter.is_part
        ],
    )?;
    Ok(())
}

pub fn get_chapters(conn: &Connection, book_id: &Uuid) -> Result<Vec<Chapter>> {
    let mut stmt = conn.prepare(
        "SELECT id, book_id, position, title, is_part FROM chapters
         WHERE book_id = ?1 ORDER BY position, rowid",
    )?;
    let rows = stmt.query_map(params![book_id.to_string()], |row| {
        Ok(Chapter {
            id: parse_uuid(&row.get::<_, String>(0)?),
            book_id: parse_uuid(&row.get::<_, String>(1)?),
            position: row.get(2)?,
            title: row.get(3)?,
            is_part: row.get(4)?,
        })
    })?;
    rows.collect()
}

pub fn delete_chapter(conn: &Connection, chapter_id: &Uuid) -> Result<()> {
    conn.execute(
        "DELETE FROM chapters WHERE id = ?1",
        params![chapter_id.to_string()],
    )?;
    Ok(())
}

pub fn insert_scene(conn: &Connection, scene: &Scene) -> Result<()> {
    conn.execute(
        "INSERT INTO scenes (id, chapter_id, position, title, html) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            scene.id.to_string(),
            scene.chapter_id.to_string(),
            scene.position,
            scene.title,
            scene.html
        ],
    )?;
    Ok(())
}

pub fn get_scenes(conn: &Connection, chapter_id: &Uuid) -> Result<Vec<Scene>> {
    let mut stmt = conn.prepare(
        "SELECT id, chapter_id, position, title, html FROM scenes
         WHERE chapter_id = ?1 ORDER BY position, rowid",
    )?;
    let rows = stmt.query_map(params![chapter_id.to_string()], |row| {
        Ok(Scene {
            id: parse_uuid(&row.get::<_, String>(0)?),
            chapter_id: parse_uuid(&row.get::<_, String>(1)?),
            position: row.get(2)?,
            title: row.get(3)?,
            html: row.get(4)?,
        })
    })?;
    rows.collect()
}

pub fn delete_scene(conn: &Connection, scene_id: &Uuid) -> Result<()> {
    conn.execute(
        "DELETE FROM scenes WHERE id = ?1",
        params![scene_id.to_string()],
    )?;
    Ok(())
}

/// Save a chapter's title, position and part flag. Its id, and so its print
/// flags, stay.
pub fn update_chapter(conn: &Connection, chapter: &Chapter) -> Result<()> {
    conn.execute(
        "UPDATE chapters SET position = ?2, title = ?3, is_part = ?4 WHERE id = ?1",
        params![
            chapter.id.to_string(),
            chapter.position,
            chapter.title,
            chapter.is_part
        ],
    )?;
    Ok(())
}

/// Save a scene's chapter, position, title and text. Its id, and so its print
/// flags, stay.
pub fn update_scene(conn: &Connection, scene: &Scene) -> Result<()> {
    conn.execute(
        "UPDATE scenes SET chapter_id = ?2, position = ?3, title = ?4, html = ?5 WHERE id = ?1",
        params![
            scene.id.to_string(),
            scene.chapter_id.to_string(),
            scene.position,
            scene.title,
            scene.html
        ],
    )?;
    Ok(())
}

/// Replace every chapter and scene of the book in one transaction. Print flags
/// on the old chapters and scenes go with them; Update manuscript keeps them
/// by matching chapters instead (see `commands::manuscript_update`).
pub fn replace_manuscript(
    conn: &mut Connection,
    book_id: &Uuid,
    chapters: &[Chapter],
    scenes: &[Scene],
) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute(
        "DELETE FROM chapters WHERE book_id = ?1",
        params![book_id.to_string()],
    )?;
    for chapter in chapters {
        insert_chapter(&tx, chapter)?;
    }
    for scene in scenes {
        insert_scene(&tx, scene)?;
    }
    tx.execute(
        "UPDATE book SET modified_at = ?2 WHERE id = ?1",
        params![book_id.to_string(), now()],
    )?;
    tx.commit()
}

/// The book with this id, or `None` when the file holds a different one.
pub fn get_book_by_id(conn: &Connection, id: &Uuid) -> Result<Option<BookMeta>> {
    conn.query_row(
        "SELECT id, title, subtitle, author, language, created_at, modified_at
         FROM book WHERE id = ?1",
        params![id.to_string()],
        book_from_row,
    )
    .optional()
}

/// Mark the book as changed now.
pub fn touch_book(conn: &Connection, id: &Uuid) -> Result<()> {
    conn.execute(
        "UPDATE book SET modified_at = ?2 WHERE id = ?1",
        params![id.to_string(), now()],
    )?;
    Ok(())
}

/// Insert a book with a fixed id for tests, dated 2000-01-01 so a later
/// `touch_book` shows.
#[cfg(test)]
pub fn insert_test_book(conn: &Connection, id: Uuid, title: &str, author: Option<&str>) {
    insert_book(
        conn,
        &BookMeta {
            id,
            title: title.into(),
            subtitle: None,
            author: author.map(String::from),
            language: "en".into(),
            created_at: "2000-01-01".into(),
            modified_at: "2000-01-01".into(),
        },
    )
    .unwrap();
}
