//! CRUD for the publish tables. Update functions replace every editable
//! column of the row from the struct passed in (the UI edits whole records),
//! bump `modified_at`, and return whether a row matched.

use super::models::*;
use super::parse_uuid;
use rusqlite::{params, Connection, OptionalExtension, Result, Row};
use std::collections::HashMap;
use uuid::Uuid;

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn to_json<T: serde::Serialize>(value: &T) -> Result<String> {
    serde_json::to_string(value).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

/// Read a JSON column, falling back to the type's default if it's malformed,
/// so one bad cell never hides a whole edition or profile.
fn from_json<T: serde::de::DeserializeOwned + Default>(raw: &str) -> T {
    serde_json::from_str(raw).unwrap_or_default()
}

fn invalid_text(column: usize, raw: &str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        column,
        rusqlite::types::Type::Text,
        format!("unexpected value {raw:?}").into(),
    )
}

fn opt_uuid(raw: Option<String>) -> Option<Uuid> {
    raw.and_then(|s| Uuid::parse_str(&s).ok())
}

/// Rewrite `position` to match the order of `ids`. Ids not owned by the
/// `owner_sql` filter are ignored.
fn reorder(
    conn: &Connection,
    sql: &str,
    ids: &[Uuid],
    owner: &[&dyn rusqlite::ToSql],
) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    for (position, id) in (0i64..).zip(ids) {
        let id = id.to_string();
        let mut values: Vec<&dyn rusqlite::ToSql> = vec![&position, &id];
        values.extend_from_slice(owner);
        tx.execute(sql, values.as_slice())?;
    }
    tx.commit()
}

// ============================================================================
// Editions
// ============================================================================

const EDITION_COLUMNS: &str = "id, book_id, name, kind, trim_size, paper, preset_id,
    pen_name_profile_id, title, subtitle, series_name, series_number, isbn, settings,
    position, created_at, modified_at";

fn edition_from_row(row: &Row) -> Result<Edition> {
    let kind: String = row.get(3)?;
    let paper: Option<String> = row.get(5)?;
    let paper = match paper {
        Some(raw) => Some(Paper::parse(&raw).ok_or_else(|| invalid_text(5, &raw))?),
        None => None,
    };
    Ok(Edition {
        id: parse_uuid(&row.get::<_, String>(0)?),
        book_id: parse_uuid(&row.get::<_, String>(1)?),
        name: row.get(2)?,
        kind: EditionKind::parse(&kind).ok_or_else(|| invalid_text(3, &kind))?,
        trim_size: row.get(4)?,
        paper,
        preset_id: opt_uuid(row.get(6)?),
        pen_name_profile_id: opt_uuid(row.get(7)?),
        title: row.get(8)?,
        subtitle: row.get(9)?,
        series_name: row.get(10)?,
        series_number: row.get(11)?,
        isbn: row.get(12)?,
        settings: from_json(&row.get::<_, String>(13)?),
        position: row.get(14)?,
        created_at: row.get(15)?,
        modified_at: row.get(16)?,
    })
}

pub fn get_editions(conn: &Connection, book_id: &Uuid) -> Result<Vec<Edition>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {EDITION_COLUMNS} FROM editions WHERE book_id = ?1 ORDER BY position, created_at"
    ))?;
    let rows = stmt.query_map(params![book_id.to_string()], edition_from_row)?;
    rows.collect()
}

pub fn get_edition(conn: &Connection, id: &Uuid) -> Result<Option<Edition>> {
    conn.query_row(
        &format!("SELECT {EDITION_COLUMNS} FROM editions WHERE id = ?1"),
        params![id.to_string()],
        edition_from_row,
    )
    .optional()
}

pub fn insert_edition(conn: &Connection, e: &Edition) -> Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO editions ({EDITION_COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)"
        ),
        params![
            e.id.to_string(),
            e.book_id.to_string(),
            e.name,
            e.kind.as_str(),
            e.trim_size,
            e.paper.map(|p| p.as_str()),
            e.preset_id.map(|id| id.to_string()),
            e.pen_name_profile_id.map(|id| id.to_string()),
            e.title,
            e.subtitle,
            e.series_name,
            e.series_number,
            e.isbn,
            to_json(&e.settings)?,
            e.position,
            e.created_at,
            e.modified_at,
        ],
    )?;
    Ok(())
}

/// Update an edition's editable fields. `book_id`, `position` and
/// `created_at` are left alone (use [`reorder_editions`] for order).
pub fn update_edition(conn: &Connection, e: &Edition) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE editions SET name = ?2, kind = ?3, trim_size = ?4, paper = ?5, preset_id = ?6,
            pen_name_profile_id = ?7, title = ?8, subtitle = ?9, series_name = ?10,
            series_number = ?11, isbn = ?12, settings = ?13, modified_at = ?14
         WHERE id = ?1",
        params![
            e.id.to_string(),
            e.name,
            e.kind.as_str(),
            e.trim_size,
            e.paper.map(|p| p.as_str()),
            e.preset_id.map(|id| id.to_string()),
            e.pen_name_profile_id.map(|id| id.to_string()),
            e.title,
            e.subtitle,
            e.series_name,
            e.series_number,
            e.isbn,
            to_json(&e.settings)?,
            now(),
        ],
    )?;
    Ok(changed > 0)
}

pub fn delete_edition(conn: &Connection, id: &Uuid) -> Result<bool> {
    Ok(conn.execute(
        "DELETE FROM editions WHERE id = ?1",
        params![id.to_string()],
    )? > 0)
}

pub fn reorder_editions(conn: &Connection, book_id: &Uuid, ids: &[Uuid]) -> Result<()> {
    let book = book_id.to_string();
    reorder(
        conn,
        "UPDATE editions SET position = ?1 WHERE id = ?2 AND book_id = ?3",
        ids,
        &[&book],
    )
}

pub fn next_edition_position(conn: &Connection, book_id: &Uuid) -> Result<i32> {
    conn.query_row(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM editions WHERE book_id = ?1",
        params![book_id.to_string()],
        |row| row.get(0),
    )
}

// ============================================================================
// Matter items
// ============================================================================

const MATTER_COLUMNS: &str = "id, book_id, kind, placement, position, title, content_html,
    all_editions, created_at, modified_at";

fn matter_from_row(row: &Row) -> Result<MatterItem> {
    let kind: String = row.get(2)?;
    let placement: String = row.get(3)?;
    Ok(MatterItem {
        id: parse_uuid(&row.get::<_, String>(0)?),
        book_id: parse_uuid(&row.get::<_, String>(1)?),
        // An unknown kind (e.g. written by a newer version) reads as custom.
        kind: MatterKind::parse(&kind).unwrap_or(MatterKind::Custom),
        placement: Placement::parse(&placement).ok_or_else(|| invalid_text(3, &placement))?,
        position: row.get(4)?,
        title: row.get(5)?,
        content_html: row.get(6)?,
        all_editions: row.get(7)?,
        edition_ids: Vec::new(),
        created_at: row.get(8)?,
        modified_at: row.get(9)?,
    })
}

fn matter_edition_ids(conn: &Connection, item_id: &Uuid) -> Result<Vec<Uuid>> {
    let mut stmt = conn.prepare(
        "SELECT mie.edition_id FROM matter_item_editions mie
         JOIN editions e ON e.id = mie.edition_id
         WHERE mie.matter_item_id = ?1 ORDER BY e.position",
    )?;
    let ids = stmt
        .query_map(params![item_id.to_string()], |row| {
            Ok(parse_uuid(&row.get::<_, String>(0)?))
        })?
        .collect();
    ids
}

fn set_matter_editions(conn: &Connection, item: &MatterItem) -> Result<()> {
    let id = item.id.to_string();
    conn.execute(
        "DELETE FROM matter_item_editions WHERE matter_item_id = ?1",
        params![id],
    )?;
    if item.all_editions {
        return Ok(());
    }
    // Only editions of the same book can be linked.
    for edition_id in &item.edition_ids {
        conn.execute(
            "INSERT OR IGNORE INTO matter_item_editions (matter_item_id, edition_id)
             SELECT ?1, id FROM editions WHERE id = ?2 AND book_id = ?3",
            params![id, edition_id.to_string(), item.book_id.to_string()],
        )?;
    }
    Ok(())
}

/// Front matter first, then back matter, each in position order.
pub fn get_matter_items(conn: &Connection, book_id: &Uuid) -> Result<Vec<MatterItem>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {MATTER_COLUMNS} FROM matter_items WHERE book_id = ?1
         ORDER BY CASE placement WHEN 'front' THEN 0 ELSE 1 END, position, created_at"
    ))?;
    let mut items = stmt
        .query_map(params![book_id.to_string()], matter_from_row)?
        .collect::<Result<Vec<_>>>()?;
    for item in &mut items {
        item.edition_ids = matter_edition_ids(conn, &item.id)?;
    }
    Ok(items)
}

pub fn get_matter_item(conn: &Connection, id: &Uuid) -> Result<Option<MatterItem>> {
    let item = conn
        .query_row(
            &format!("SELECT {MATTER_COLUMNS} FROM matter_items WHERE id = ?1"),
            params![id.to_string()],
            matter_from_row,
        )
        .optional()?;
    match item {
        Some(mut item) => {
            item.edition_ids = matter_edition_ids(conn, &item.id)?;
            Ok(Some(item))
        }
        None => Ok(None),
    }
}

pub fn insert_matter_item(conn: &Connection, item: &MatterItem) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    insert_matter_item_in(&tx, item)?;
    tx.commit()
}

/// [`insert_matter_item`] inside a transaction the caller already holds.
pub fn insert_matter_item_in(tx: &Connection, item: &MatterItem) -> Result<()> {
    tx.execute(
        &format!(
            "INSERT INTO matter_items ({MATTER_COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"
        ),
        params![
            item.id.to_string(),
            item.book_id.to_string(),
            item.kind.as_str(),
            item.placement.as_str(),
            item.position,
            item.title,
            item.content_html,
            item.all_editions,
            item.created_at,
            item.modified_at,
        ],
    )?;
    set_matter_editions(tx, item)
}

/// Replace one item's content only, inside the caller's transaction.
pub fn set_matter_content_in(tx: &Connection, id: &Uuid, content_html: &str) -> Result<()> {
    tx.execute(
        "UPDATE matter_items SET content_html = ?2, modified_at = ?3 WHERE id = ?1",
        params![id.to_string(), content_html, now()],
    )?;
    Ok(())
}

/// Update kind, placement, title, content and edition membership. Moving an
/// item between front and back keeps its position number; call
/// [`reorder_matter_items`] afterwards to place it.
pub fn update_matter_item(conn: &Connection, item: &MatterItem) -> Result<bool> {
    let tx = conn.unchecked_transaction()?;
    let changed = tx.execute(
        "UPDATE matter_items SET kind = ?2, placement = ?3, title = ?4, content_html = ?5,
            all_editions = ?6, modified_at = ?7
         WHERE id = ?1",
        params![
            item.id.to_string(),
            item.kind.as_str(),
            item.placement.as_str(),
            item.title,
            item.content_html,
            item.all_editions,
            now(),
        ],
    )?;
    if changed == 0 {
        return Ok(false);
    }
    // Link editions against the stored book, not the one the caller sent.
    let book_id: String = tx.query_row(
        "SELECT book_id FROM matter_items WHERE id = ?1",
        params![item.id.to_string()],
        |row| row.get(0),
    )?;
    let stored = MatterItem {
        book_id: parse_uuid(&book_id),
        ..item.clone()
    };
    set_matter_editions(&tx, &stored)?;
    tx.commit()?;
    Ok(true)
}

pub fn delete_matter_item(conn: &Connection, id: &Uuid) -> Result<bool> {
    Ok(conn.execute(
        "DELETE FROM matter_items WHERE id = ?1",
        params![id.to_string()],
    )? > 0)
}

/// Set the order of one placement's items; `ids` from the other placement
/// or another book are ignored.
pub fn reorder_matter_items(
    conn: &Connection,
    book_id: &Uuid,
    placement: Placement,
    ids: &[Uuid],
) -> Result<()> {
    let book = book_id.to_string();
    let placement = placement.as_str();
    reorder(
        conn,
        "UPDATE matter_items SET position = ?1 WHERE id = ?2 AND book_id = ?3 AND placement = ?4",
        ids,
        &[&book, &placement],
    )
}

pub fn next_matter_position(
    conn: &Connection,
    book_id: &Uuid,
    placement: Placement,
) -> Result<i32> {
    conn.query_row(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM matter_items
         WHERE book_id = ?1 AND placement = ?2",
        params![book_id.to_string(), placement.as_str()],
        |row| row.get(0),
    )
}

// ============================================================================
// Presets
// ============================================================================

const PRESET_COLUMNS: &str =
    "id, name, imprint, builtin, based_on, settings, created_at, modified_at";

fn preset_from_row(row: &Row) -> Result<Preset> {
    Ok(Preset {
        id: parse_uuid(&row.get::<_, String>(0)?),
        name: row.get(1)?,
        imprint: row.get(2)?,
        builtin: row.get(3)?,
        based_on: opt_uuid(row.get(4)?),
        settings: serde_json::from_str(&row.get::<_, String>(5)?).unwrap_or_default(),
        created_at: row.get(6)?,
        modified_at: row.get(7)?,
    })
}

/// Built-in presets first, then the writer's own, each by name.
pub fn get_presets(conn: &Connection) -> Result<Vec<Preset>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {PRESET_COLUMNS} FROM presets ORDER BY builtin DESC, name COLLATE NOCASE"
    ))?;
    let rows = stmt.query_map([], preset_from_row)?;
    rows.collect()
}

pub fn get_preset(conn: &Connection, id: &Uuid) -> Result<Option<Preset>> {
    conn.query_row(
        &format!("SELECT {PRESET_COLUMNS} FROM presets WHERE id = ?1"),
        params![id.to_string()],
        preset_from_row,
    )
    .optional()
}

/// Copy a preset (built-in or not) into a new, editable one.
pub fn duplicate_preset(conn: &Connection, source: &Preset, name: String) -> Result<Preset> {
    let created = now();
    let copy = Preset {
        id: Uuid::new_v4(),
        name,
        imprint: source.imprint.clone(),
        builtin: false,
        based_on: Some(source.id),
        settings: source.settings.clone(),
        created_at: created.clone(),
        modified_at: created,
    };
    conn.execute(
        &format!("INSERT INTO presets ({PRESET_COLUMNS}) VALUES (?1, ?2, ?3, 0, ?4, ?5, ?6, ?7)"),
        params![
            copy.id.to_string(),
            copy.name,
            copy.imprint,
            copy.based_on.map(|id| id.to_string()),
            to_json(&copy.settings)?,
            copy.created_at,
            copy.modified_at,
        ],
    )?;
    Ok(copy)
}

/// Update a user preset's name, imprint and settings. Built-in presets never
/// match, so this returns `false` for them.
pub fn update_preset(conn: &Connection, preset: &Preset) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE presets SET name = ?2, imprint = ?3, settings = ?4, modified_at = ?5
         WHERE id = ?1 AND builtin = 0",
        params![
            preset.id.to_string(),
            preset.name,
            preset.imprint,
            to_json(&preset.settings)?,
            now(),
        ],
    )?;
    Ok(changed > 0)
}

/// Delete a user preset. Editions using it fall back to no preset. Built-in
/// presets never match, so this returns `false` for them.
pub fn delete_preset(conn: &Connection, id: &Uuid) -> Result<bool> {
    Ok(conn.execute(
        "DELETE FROM presets WHERE id = ?1 AND builtin = 0",
        params![id.to_string()],
    )? > 0)
}

// ============================================================================
// Pen-name profiles
// ============================================================================

const PROFILE_COLUMNS: &str = "id, pen_name, imprint, logo_path, copyright_template, also_by,
    bio_html, website, newsletter_url, created_at, modified_at";

fn profile_from_row(row: &Row) -> Result<PenNameProfile> {
    Ok(PenNameProfile {
        id: parse_uuid(&row.get::<_, String>(0)?),
        pen_name: row.get(1)?,
        imprint: row.get(2)?,
        logo_path: row.get(3)?,
        copyright_template: row.get(4)?,
        also_by: from_json(&row.get::<_, String>(5)?),
        bio_html: row.get(6)?,
        website: row.get(7)?,
        newsletter_url: row.get(8)?,
        created_at: row.get(9)?,
        modified_at: row.get(10)?,
    })
}

pub fn get_pen_name_profiles(conn: &Connection) -> Result<Vec<PenNameProfile>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {PROFILE_COLUMNS} FROM pen_name_profiles ORDER BY pen_name COLLATE NOCASE"
    ))?;
    let rows = stmt.query_map([], profile_from_row)?;
    rows.collect()
}

pub fn get_pen_name_profile(conn: &Connection, id: &Uuid) -> Result<Option<PenNameProfile>> {
    conn.query_row(
        &format!("SELECT {PROFILE_COLUMNS} FROM pen_name_profiles WHERE id = ?1"),
        params![id.to_string()],
        profile_from_row,
    )
    .optional()
}

pub fn insert_pen_name_profile(conn: &Connection, p: &PenNameProfile) -> Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO pen_name_profiles ({PROFILE_COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"
        ),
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

pub fn update_pen_name_profile(conn: &Connection, p: &PenNameProfile) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE pen_name_profiles SET pen_name = ?2, imprint = ?3, logo_path = ?4,
            copyright_template = ?5, also_by = ?6, bio_html = ?7, website = ?8,
            newsletter_url = ?9, modified_at = ?10
         WHERE id = ?1",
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
            now(),
        ],
    )?;
    Ok(changed > 0)
}

/// Delete a profile. Editions using it keep working with no profile.
pub fn delete_pen_name_profile(conn: &Connection, id: &Uuid) -> Result<bool> {
    Ok(conn.execute(
        "DELETE FROM pen_name_profiles WHERE id = ?1",
        params![id.to_string()],
    )? > 0)
}

// ============================================================================
// Print flags
// ============================================================================

fn tri_state(raw: Option<i64>) -> Option<bool> {
    raw.map(|v| v != 0)
}

/// Every chapter and scene override in the book.
pub fn get_print_flags(conn: &Connection, book_id: &Uuid) -> Result<Vec<PrintFlags>> {
    let mut stmt = conn.prepare(
        "SELECT f.chapter_id, f.scene_id, f.start_on_recto, f.drop_cap, f.ornament
         FROM scene_print_flags f
         LEFT JOIN chapters c ON c.id = f.chapter_id
         LEFT JOIN scenes s ON s.id = f.scene_id
         LEFT JOIN chapters sc ON sc.id = s.chapter_id
         WHERE c.book_id = ?1 OR sc.book_id = ?1",
    )?;
    let rows = stmt.query_map(params![book_id.to_string()], |row| {
        let chapter: Option<String> = row.get(0)?;
        let scene: Option<String> = row.get(1)?;
        let (target, id) = match (chapter, scene) {
            (Some(id), _) => (FlagTarget::Chapter, id),
            (None, Some(id)) => (FlagTarget::Scene, id),
            (None, None) => return Err(invalid_text(0, "no target")),
        };
        Ok(PrintFlags {
            target,
            target_id: parse_uuid(&id),
            overrides: PrintOverrides {
                start_on_recto: tri_state(row.get(2)?),
                drop_cap: tri_state(row.get(3)?),
                ornament: tri_state(row.get(4)?),
            },
        })
    })?;
    rows.collect()
}

/// [`get_print_flags`] keyed by target, for renderers.
pub fn print_flags_map(
    conn: &Connection,
    book_id: &Uuid,
) -> Result<HashMap<(FlagTarget, Uuid), PrintOverrides>> {
    Ok(get_print_flags(conn, book_id)?
        .into_iter()
        .map(|f| ((f.target, f.target_id), f.overrides))
        .collect())
}

/// Store a chapter's or scene's overrides. All-`None` overrides delete the
/// row. Fails with a foreign-key error if the target doesn't exist.
pub fn set_print_flags(conn: &Connection, flags: &PrintFlags) -> Result<()> {
    let id = flags.target_id.to_string();
    let column = match flags.target {
        FlagTarget::Chapter => "chapter_id",
        FlagTarget::Scene => "scene_id",
    };
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        &format!("DELETE FROM scene_print_flags WHERE {column} = ?1"),
        params![id],
    )?;
    if !flags.overrides.is_empty() {
        let o = flags.overrides;
        tx.execute(
            &format!(
                "INSERT INTO scene_print_flags ({column}, start_on_recto, drop_cap, ornament)
                 VALUES (?1, ?2, ?3, ?4)"
            ),
            params![id, o.start_on_recto, o.drop_cap, o.ornament],
        )?;
    }
    tx.commit()
}
