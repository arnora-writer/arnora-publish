//! Publish tables: editions, front/back matter, presets,
//! pen-name profiles and per-chapter/scene print overrides.
//!
//! Created by [`initialize`], called from `db::initialize_schema` after the
//! manuscript tables. Each book keeps its own copy of
//! presets and pen-name profiles, so it renders the same on any computer; the
//! app library (`crate::library::shared`) shares them between books.

pub mod models;
mod queries;
pub mod series;

pub use models::*;
pub use queries::*;
pub use series::{BookSeries, Series, SeriesBook};

use rusqlite::{params, Connection, Result};
use uuid::Uuid;

/// Create the publish tables (idempotent) and refresh the built-in presets.
pub fn initialize(conn: &Connection) -> Result<()> {
    conn.execute_batch(series::SERIES_TABLE)?;
    conn.execute_batch(
        r#"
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

        CREATE TABLE IF NOT EXISTS presets (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            imprint TEXT,
            builtin INTEGER NOT NULL DEFAULT 0,
            based_on TEXT REFERENCES presets(id) ON DELETE SET NULL,
            settings TEXT NOT NULL DEFAULT '{}',
            created_at TEXT NOT NULL,
            modified_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS editions (
            id TEXT PRIMARY KEY,
            book_id TEXT NOT NULL REFERENCES book(id) ON DELETE CASCADE,
            name TEXT NOT NULL,
            kind TEXT NOT NULL,
            trim_size TEXT,
            paper TEXT CHECK (paper IN ('white', 'cream')),
            preset_id TEXT REFERENCES presets(id) ON DELETE SET NULL,
            pen_name_profile_id TEXT REFERENCES pen_name_profiles(id) ON DELETE SET NULL,
            title TEXT,
            subtitle TEXT,
            series_name TEXT,
            series_number TEXT,
            isbn TEXT,
            settings TEXT NOT NULL DEFAULT '{}',
            position INTEGER NOT NULL,
            created_at TEXT NOT NULL,
            modified_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS matter_items (
            id TEXT PRIMARY KEY,
            book_id TEXT NOT NULL REFERENCES book(id) ON DELETE CASCADE,
            kind TEXT NOT NULL,
            placement TEXT NOT NULL CHECK (placement IN ('front', 'back')),
            position INTEGER NOT NULL,
            title TEXT,
            content_html TEXT NOT NULL DEFAULT '',
            all_editions INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL,
            modified_at TEXT NOT NULL
        );

        -- Used only when matter_items.all_editions = 0.
        CREATE TABLE IF NOT EXISTS matter_item_editions (
            matter_item_id TEXT NOT NULL REFERENCES matter_items(id) ON DELETE CASCADE,
            edition_id TEXT NOT NULL REFERENCES editions(id) ON DELETE CASCADE,
            PRIMARY KEY (matter_item_id, edition_id)
        );

        -- One row per chapter or scene with overrides; exactly one target is set.
        -- NULL flag columns inherit the preset.
        CREATE TABLE IF NOT EXISTS scene_print_flags (
            chapter_id TEXT UNIQUE REFERENCES chapters(id) ON DELETE CASCADE,
            scene_id TEXT UNIQUE REFERENCES scenes(id) ON DELETE CASCADE,
            start_on_recto INTEGER,
            drop_cap INTEGER,
            ornament INTEGER,
            CHECK ((chapter_id IS NULL) <> (scene_id IS NULL))
        );

        -- The book's series (schema 2). The series rows themselves are in
        -- `series` (series::SERIES_TABLE), copied from the app library.
        CREATE TABLE IF NOT EXISTS book_series (
            book_id TEXT PRIMARY KEY REFERENCES book(id) ON DELETE CASCADE,
            series_id TEXT REFERENCES series(id) ON DELETE SET NULL,
            series_number TEXT
        );

        CREATE INDEX IF NOT EXISTS idx_editions_book ON editions(book_id);
        CREATE INDEX IF NOT EXISTS idx_matter_items_book ON matter_items(book_id);
        CREATE INDEX IF NOT EXISTS idx_matter_item_editions_edition ON matter_item_editions(edition_id);
        "#,
    )?;
    seed_builtin_presets(conn)
}

/// Built-in preset ids. Fixed so editions keep pointing at them across launches.
/// Renaming a built-in keeps its id: the seed below renames the stored row, so
/// editions made under an earlier name load unchanged.
pub const STARGAZER_PRESET_ID: &str = "5b3c1f2e-0a6d-4c1e-9f51-7a2d3e4b5c01";
pub const MOONFISH_PRESET_ID: &str = "5b3c1f2e-0a6d-4c1e-9f51-7a2d3e4b5c02";
pub const BITTERLING_PRESET_ID: &str = "5b3c1f2e-0a6d-4c1e-9f51-7a2d3e4b5c03";
pub const SUNFISH_PRESET_ID: &str = "5b3c1f2e-0a6d-4c1e-9f51-7a2d3e4b5c04";
pub const MINNOW_PRESET_ID: &str = "5b3c1f2e-0a6d-4c1e-9f51-7a2d3e4b5c05";
pub const LYRETAIL_PRESET_ID: &str = "5b3c1f2e-0a6d-4c1e-9f51-7a2d3e4b5c06";
pub const GRAYLING_PRESET_ID: &str = "5b3c1f2e-0a6d-4c1e-9f51-7a2d3e4b5c07";

/// The built-in presets: the three from PLAN.md section 5, generic starting
/// points not tied to any imprint, then large print, compact and poetry
/// designs (roadmap Phase 10) and a nonfiction design (Phase 11).
pub fn builtin_presets() -> Vec<(&'static str, &'static str, PresetSettings)> {
    let base = PresetSettings::default();
    vec![
        (
            STARGAZER_PRESET_ID,
            "Stargazer",
            PresetSettings {
                body_font: "EB Garamond".into(),
                heading_font: "Cormorant Garamond".into(),
                chapter_sink_in: 2.25,
                drop_cap: true,
                small_caps_lead_in: true,
                scene_break_glyph: "❦".into(),
                ..base.clone()
            },
        ),
        (
            MOONFISH_PRESET_ID,
            "Moonfish",
            PresetSettings {
                body_font: "Spectral".into(),
                heading_font: "Libre Baskerville".into(),
                body_size_pt: 11.5,
                leading_pt: 15.0,
                chapter_number_style: ChapterNumberStyle::Numeral,
                drop_cap: false,
                small_caps_lead_in: true,
                scene_break_glyph: "—".into(),
                small_caps_running_heads: true,
                ..base.clone()
            },
        ),
        (
            BITTERLING_PRESET_ID,
            "Bitterling",
            PresetSettings {
                body_font: "Literata".into(),
                heading_font: "Literata".into(),
                body_size_pt: 10.5,
                leading_pt: 15.0,
                heading_align: HeadingAlign::Left,
                chapter_sink_in: 1.75,
                drop_cap: false,
                small_caps_lead_in: false,
                scene_break_glyph: "⁂".into(),
                ..base.clone()
            },
        ),
        (
            // Large print: 16pt Literata (a high-legibility text face with a
            // large x-height) on generous leading, ragged right with no
            // hyphenation, as large print guidelines ask.
            SUNFISH_PRESET_ID,
            "Sunfish",
            PresetSettings {
                body_font: "Literata".into(),
                heading_font: "Literata".into(),
                body_size_pt: 16.0,
                leading_pt: 22.0,
                justify: false,
                hyphenation: false,
                chapter_sink_in: 1.5,
                chapter_number_style: ChapterNumberStyle::Numeral,
                heading_align: HeadingAlign::Left,
                drop_cap: false,
                small_caps_lead_in: false,
                scene_break_glyph: "* * *".into(),
                large_print: true,
                ..base.clone()
            },
        ),
        (
            // Compact: for 5 x 8 and other small trims. Slightly smaller type,
            // a shallower chapter sink and margins nearer the minimums.
            MINNOW_PRESET_ID,
            "Minnow",
            PresetSettings {
                body_font: "Spectral".into(),
                heading_font: "Spectral".into(),
                body_size_pt: 10.0,
                leading_pt: 13.0,
                chapter_sink_in: 1.0,
                drop_cap: false,
                small_caps_lead_in: true,
                scene_break_glyph: "·  ·  ·".into(),
                compact_margins: true,
                ..base.clone()
            },
        ),
        (
            // Poetry: lines as written, one poem per page.
            LYRETAIL_PRESET_ID,
            "Lyretail",
            PresetSettings {
                body_font: "EB Garamond".into(),
                heading_font: "EB Garamond".into(),
                body_size_pt: 11.5,
                leading_pt: 15.0,
                justify: false,
                hyphenation: false,
                chapter_sink_in: 1.0,
                chapter_number_style: ChapterNumberStyle::None,
                heading_align: HeadingAlign::Left,
                drop_cap: false,
                small_caps_lead_in: false,
                scene_break_glyph: "*".into(),
                running_heads: RunningHeads::AuthorTitle,
                verse: true,
                ..base.clone()
            },
        ),
        (
            // Nonfiction: plain chapter openings, headings set left, the
            // chapter title in the running head, footnotes at the page foot.
            GRAYLING_PRESET_ID,
            "Grayling",
            PresetSettings {
                body_font: "Literata".into(),
                heading_font: "Literata".into(),
                body_size_pt: 10.5,
                leading_pt: 14.5,
                chapter_sink_in: 1.25,
                chapter_number_style: ChapterNumberStyle::Numeral,
                heading_align: HeadingAlign::Left,
                drop_cap: false,
                small_caps_lead_in: false,
                scene_break_glyph: "*  *  *".into(),
                running_heads: RunningHeads::TitleChapter,
                notes: NoteStyle::Footnotes,
                ..base
            },
        ),
    ]
}

/// Insert the built-in presets, or refresh their name and settings if they
/// already exist (built-ins are read-only, so this loses no user edits). This
/// is also the migration for renamed built-ins: the id stays, the name and
/// settings follow the code, and the imprint is cleared.
fn seed_builtin_presets(conn: &Connection) -> Result<()> {
    let now = chrono::Utc::now().to_rfc3339();
    for (id, name, settings) in builtin_presets() {
        let json = serde_json::to_string(&settings)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        conn.execute(
            "INSERT INTO presets (id, name, imprint, builtin, based_on, settings, created_at, modified_at)
             VALUES (?1, ?2, NULL, 1, NULL, ?3, ?4, ?4)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                imprint = NULL,
                builtin = 1,
                settings = excluded.settings
             WHERE presets.settings <> excluded.settings
                OR presets.name <> excluded.name
                OR presets.imprint IS NOT NULL
                OR presets.builtin <> 1",
            params![id, name, json, now],
        )?;
    }
    Ok(())
}

/// Parse a UUID read from a publish table.
fn parse_uuid(raw: &str) -> Uuid {
    Uuid::parse_str(raw).unwrap_or_default()
}

#[cfg(test)]
mod tests;
