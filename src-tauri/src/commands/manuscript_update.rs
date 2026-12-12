//! Update manuscript: re-read the book's source file and bring the book in
//! line with it, keeping every layout setting.
//!
//! Text fixes happen in Word, Google Docs, Scrivener or Markdown. Re-importing
//! matches the new chapters to the old ones, by title first and then by place
//! between matched chapters (so a renamed chapter keeps its settings), and the
//! scenes inside each matched chapter the same way. Matched chapters and scenes
//! keep their ids, so their print flags stay; editions, matter, presets and
//! book details are never touched. [`plan_update`] reports what would change
//! before [`apply_update`] writes it.

use rusqlite::{params, Connection};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::State;
use uuid::Uuid;

use super::book::{book_info, BookInfo};
use super::state::{AppState, OpenBook};
use crate::db::publish::{self as pdb, MatterItem, MatterKind, Placement};
use crate::db::{self, Chapter, Scene, Source};
use crate::parsers::docx::{DocxOptions, ParsedDocx};
use crate::parsers::{self, source_hash};

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Removed,
    /// Its text, or its scenes, changed.
    Changed,
    Unchanged,
}

/// One part or chapter in the update, in the new manuscript's order (removed
/// ones come last).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChapterChange {
    pub title: String,
    pub is_part: bool,
    pub kind: ChangeKind,
    /// The old title, when a matched chapter was renamed.
    pub renamed_from: Option<String>,
    pub scenes_added: u32,
    pub scenes_removed: u32,
    pub scenes_changed: u32,
}

/// What Update manuscript would do, for the confirmation step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ManuscriptUpdate {
    pub source_path: String,
    /// False when the source's content is byte for byte what was imported
    /// last time.
    pub source_changed: bool,
    pub chapters: Vec<ChapterChange>,
    pub added: u32,
    pub removed: u32,
    pub changed: u32,
    pub renamed: u32,
    pub unchanged: u32,
    /// True when chapters that are in both come in a different order.
    pub reordered: bool,
    /// Per-chapter or per-scene print settings on removed chapters and scenes,
    /// which go with them.
    pub flags_dropped: u32,
    /// Front and back matter pages found in the manuscript, added with the
    /// update when the book has none yet.
    pub matter_added: Vec<AddedMatter>,
}

/// A matter page an update adds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AddedMatter {
    pub kind: MatterKind,
    /// The page's own title, for a custom page.
    pub title: Option<String>,
}

impl ManuscriptUpdate {
    /// True when applying would change no chapter or scene.
    pub fn is_empty(&self) -> bool {
        self.added == 0
            && self.removed == 0
            && self.changed == 0
            && self.renamed == 0
            && !self.reordered
            && self.matter_added.is_empty()
    }
}

/// Collapse spaces and case, so "Chapter  One" matches "chapter one".
fn normalise(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Match new items to old ones. Returns, for each new item, the index of its
/// old item. Items with the same key match first, in order; then unmatched
/// items between two matched neighbours pair up in order, when `pairable`
/// allows. Each old item matches at most once.
fn align<T>(
    old: &[T],
    new: &[T],
    key: impl Fn(&T) -> String,
    pairable: impl Fn(&T, &T) -> bool,
) -> Vec<Option<usize>> {
    let mut used = vec![false; old.len()];
    let mut matched: Vec<Option<usize>> = new
        .iter()
        .map(|n| {
            let k = key(n);
            let found = (0..old.len()).find(|&i| !used[i] && key(&old[i]) == k);
            if let Some(i) = found {
                used[i] = true;
            }
            found
        })
        .collect();

    let mut start = 0;
    while start < new.len() {
        if matched[start].is_some() {
            start += 1;
            continue;
        }
        let end = (start..new.len())
            .find(|&j| matched[j].is_some())
            .unwrap_or(new.len());
        let lower = start
            .checked_sub(1)
            .and_then(|p| matched[p])
            .map_or(0, |o| o + 1);
        let upper = matched.get(end).copied().flatten().unwrap_or(old.len());
        let candidates: Vec<usize> = (lower..upper.max(lower)).filter(|&i| !used[i]).collect();
        for ((slot, item), i) in matched[start..end]
            .iter_mut()
            .zip(&new[start..end])
            .zip(candidates)
        {
            if pairable(&old[i], item) {
                used[i] = true;
                *slot = Some(i);
            }
        }
        start = end;
    }
    matched
}

/// The book's chapters with their scenes, in order.
fn load_manuscript(conn: &Connection, book_id: &Uuid) -> CmdResult<Vec<(Chapter, Vec<Scene>)>> {
    db::get_chapters(conn, book_id)
        .map_err(err)?
        .into_iter()
        .map(|c| {
            let scenes = db::get_scenes(conn, &c.id).map_err(err)?;
            Ok((c, scenes))
        })
        .collect()
}

/// New chapters with their scenes, in order.
fn group_parsed(parsed: &ParsedDocx) -> Vec<(Chapter, Vec<Scene>)> {
    let mut chapters = parsed.chapters.clone();
    chapters.sort_by_key(|c| c.position);
    chapters
        .into_iter()
        .map(|c| {
            let mut scenes: Vec<Scene> = parsed
                .scenes
                .iter()
                .filter(|s| s.chapter_id == c.id)
                .cloned()
                .collect();
            scenes.sort_by_key(|s| s.position);
            (c, scenes)
        })
        .collect()
}

fn flag_count(conn: &Connection, id: &Uuid) -> CmdResult<u32> {
    conn.query_row(
        "SELECT COUNT(*) FROM scene_print_flags WHERE chapter_id = ?1 OR scene_id = ?1",
        params![id.to_string()],
        |row| row.get(0),
    )
    .map_err(err)
}

/// Everything the update writes, worked out in one place so the preview and
/// the write agree.
struct Plan {
    summary: ManuscriptUpdate,
    chapters_to_update: Vec<Chapter>,
    chapters_to_insert: Vec<Chapter>,
    chapters_to_delete: Vec<Uuid>,
    scenes_to_update: Vec<Scene>,
    scenes_to_insert: Vec<Scene>,
    scenes_to_delete: Vec<Uuid>,
    matter_to_insert: Vec<MatterItem>,
    matter_to_fill: Vec<MatterFill>,
}

/// A matter page to fill with new content: its id and the content.
type MatterFill = (Uuid, String);

/// The manuscript's matter pages, for a book that has no front or back
/// matter yet (one imported before matter was detected). A book with pages
/// keeps exactly the ones the writer chose, so a page deleted on purpose
/// doesn't come back with every update. The exception is a picture page
/// (a title page picture, a frontispiece) whose picture is new to the book:
/// it is added, and a title page picture fills a text title page.
/// Returns the pages to add and the (id, content) of pages to fill.
fn new_matter(
    conn: &Connection,
    book_id: &Uuid,
    parsed: &ParsedDocx,
) -> CmdResult<(Vec<MatterItem>, Vec<MatterFill>)> {
    let existing = pdb::get_matter_items(conn, book_id).map_err(err)?;
    let mine = |item: &MatterItem| MatterItem {
        book_id: *book_id,
        ..item.clone()
    };
    if existing.is_empty() {
        return Ok((parsed.matter.iter().map(mine).collect(), Vec::new()));
    }
    let known: Vec<String> = db::get_assets(conn, book_id)
        .map_err(err)?
        .into_iter()
        .map(|(id, _)| format!("asset:{id}"))
        .collect();
    let first_front = existing
        .iter()
        .filter(|m| m.placement == Placement::Front)
        .map(|m| m.position)
        .min()
        .unwrap_or(0);
    let mut added = Vec::new();
    let mut filled = Vec::new();
    for item in &parsed.matter {
        let pictures: Vec<&str> = item
            .content_html
            .match_indices("asset:")
            .map(|(i, _)| &item.content_html[i..(i + 42).min(item.content_html.len())])
            .collect();
        let picture_page = item.content_html.starts_with("<figure>")
            && !pictures.is_empty()
            && pictures.iter().all(|p| !known.iter().any(|k| k == p));
        if !picture_page {
            continue;
        }
        let empty_title = existing
            .iter()
            .find(|m| m.kind == MatterKind::Title && m.content_html.trim().is_empty());
        match (item.kind, empty_title) {
            (MatterKind::Title, Some(title)) => filled.push((title.id, item.content_html.clone())),
            _ => {
                let mut page = mine(item);
                page.position = first_front - 1 - added.len() as i32;
                added.push(page);
            }
        }
    }
    Ok((added, filled))
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn plan(
    conn: &Connection,
    book_id: &Uuid,
    parsed: &ParsedDocx,
    source_path: &Path,
    source_changed: bool,
) -> CmdResult<Plan> {
    let old = load_manuscript(conn, book_id)?;
    let new = group_parsed(parsed);
    let chapter_match = align(
        &old,
        &new,
        |(c, _)| format!("{}|{}", c.is_part, normalise(&c.title)),
        |(a, _), (b, _)| a.is_part == b.is_part,
    );

    let (matter_to_insert, matter_to_fill) = new_matter(conn, book_id, parsed)?;
    let mut plan = Plan {
        summary: ManuscriptUpdate {
            source_path: source_path.display().to_string(),
            source_changed,
            chapters: Vec::new(),
            added: 0,
            removed: 0,
            changed: 0,
            renamed: 0,
            unchanged: 0,
            reordered: false,
            flags_dropped: 0,
            matter_added: Vec::new(),
        },
        chapters_to_update: Vec::new(),
        chapters_to_insert: Vec::new(),
        chapters_to_delete: Vec::new(),
        scenes_to_update: Vec::new(),
        scenes_to_insert: Vec::new(),
        scenes_to_delete: Vec::new(),
        matter_to_insert,
        matter_to_fill,
    };
    plan.summary.matter_added = plan
        .matter_to_insert
        .iter()
        .map(|m| AddedMatter {
            kind: m.kind,
            title: m.title.clone(),
        })
        .chain(plan.matter_to_fill.iter().map(|_| AddedMatter {
            kind: MatterKind::Title,
            title: None,
        }))
        .collect();
    let mut old_used = vec![false; old.len()];
    let order: Vec<usize> = chapter_match.iter().flatten().copied().collect();
    plan.summary.reordered = order.windows(2).any(|w| w[0] > w[1]);

    for ((new_chapter, new_scenes), matched) in new.iter().zip(&chapter_match) {
        let Some(oi) = *matched else {
            let mut chapter = new_chapter.clone();
            chapter.book_id = *book_id;
            plan.chapters_to_insert.push(chapter);
            plan.scenes_to_insert.extend(new_scenes.iter().cloned());
            plan.summary.chapters.push(ChapterChange {
                title: new_chapter.title.clone(),
                is_part: new_chapter.is_part,
                kind: ChangeKind::Added,
                renamed_from: None,
                scenes_added: count(new_scenes.len()),
                scenes_removed: 0,
                scenes_changed: 0,
            });
            plan.summary.added += 1;
            continue;
        };
        old_used[oi] = true;
        let (old_chapter, old_scenes) = &old[oi];
        let renamed_from =
            (old_chapter.title != new_chapter.title).then(|| old_chapter.title.clone());
        plan.chapters_to_update.push(Chapter {
            id: old_chapter.id,
            book_id: *book_id,
            position: new_chapter.position,
            title: new_chapter.title.clone(),
            is_part: new_chapter.is_part,
        });

        let scene_match = align(old_scenes, new_scenes, |s| normalise(&s.title), |_, _| true);
        let mut scene_used = vec![false; old_scenes.len()];
        let (mut added, mut changed, mut removed) = (0, 0, 0);
        let mut moved = false;
        for (new_scene, matched) in new_scenes.iter().zip(&scene_match) {
            match *matched {
                Some(si) => {
                    scene_used[si] = true;
                    let old_scene = &old_scenes[si];
                    // Scene titles aren't printed, so only the text counts.
                    if old_scene.html != new_scene.html {
                        changed += 1;
                    }
                    moved |= old_scene.position != new_scene.position;
                    plan.scenes_to_update.push(Scene {
                        id: old_scene.id,
                        chapter_id: old_chapter.id,
                        ..new_scene.clone()
                    });
                }
                None => {
                    added += 1;
                    plan.scenes_to_insert.push(Scene {
                        chapter_id: old_chapter.id,
                        ..new_scene.clone()
                    });
                }
            }
        }
        for (old_scene, used) in old_scenes.iter().zip(&scene_used) {
            if !used {
                removed += 1;
                plan.summary.flags_dropped += flag_count(conn, &old_scene.id)?;
                plan.scenes_to_delete.push(old_scene.id);
            }
        }

        let text_changed = added + removed + changed > 0 || moved;
        let kind = if text_changed {
            plan.summary.changed += 1;
            ChangeKind::Changed
        } else {
            ChangeKind::Unchanged
        };
        if renamed_from.is_some() {
            plan.summary.renamed += 1;
        } else if !text_changed {
            plan.summary.unchanged += 1;
        }
        plan.summary.chapters.push(ChapterChange {
            title: new_chapter.title.clone(),
            is_part: new_chapter.is_part,
            kind,
            renamed_from,
            scenes_added: added,
            scenes_removed: removed,
            scenes_changed: changed,
        });
    }

    for ((old_chapter, old_scenes), used) in old.iter().zip(&old_used) {
        if *used {
            continue;
        }
        plan.summary.flags_dropped += flag_count(conn, &old_chapter.id)?;
        for scene in old_scenes {
            plan.summary.flags_dropped += flag_count(conn, &scene.id)?;
        }
        plan.chapters_to_delete.push(old_chapter.id);
        plan.summary.removed += 1;
        plan.summary.chapters.push(ChapterChange {
            title: old_chapter.title.clone(),
            is_part: old_chapter.is_part,
            kind: ChangeKind::Removed,
            renamed_from: None,
            scenes_added: 0,
            scenes_removed: count(old_scenes.len()),
            scenes_changed: 0,
        });
    }
    Ok(plan)
}

/// Where to read the manuscript from and with which options: the ones given,
/// else what the book was imported with.
fn resolve_source(
    conn: &Connection,
    book_id: &Uuid,
    source_path: Option<&Path>,
    options: Option<DocxOptions>,
) -> CmdResult<(Source, PathBuf, DocxOptions)> {
    let source = db::get_source(conn, book_id)
        .map_err(err)?
        .ok_or("This book has no manuscript file to update from.")?;
    let path = source_path.map_or_else(|| PathBuf::from(&source.path), Path::to_path_buf);
    if !path.exists() {
        return Err(format!(
            "Couldn't find the manuscript at {}. Choose where it is now.",
            path.display()
        ));
    }
    let options = match options {
        Some(options) => options,
        None => serde_json::from_str(&source.options).unwrap_or_default(),
    };
    Ok((source, path, options))
}

/// What updating from the source would change, without writing anything.
pub fn preview_update(
    conn: &Connection,
    book_id: &Uuid,
    source_path: Option<&Path>,
    options: Option<DocxOptions>,
) -> CmdResult<ManuscriptUpdate> {
    let (source, path, options) = resolve_source(conn, book_id, source_path, options)?;
    let parsed = parsers::parse_manuscript(&path, Some(&options))?;
    let hash = source_hash(&path)?;
    let changed = hash != source.content_hash || path.display().to_string() != source.path;
    Ok(plan(conn, book_id, &parsed, &path, changed)?.summary)
}

/// Re-read the source and update the book in one transaction. Returns what
/// changed.
pub fn apply_update(
    conn: &mut Connection,
    book_id: &Uuid,
    source_path: Option<&Path>,
    options: Option<DocxOptions>,
) -> CmdResult<ManuscriptUpdate> {
    let (source, path, options) = resolve_source(conn, book_id, source_path, options)?;
    let parsed = parsers::parse_manuscript(&path, Some(&options))?;
    let hash = source_hash(&path)?;
    let changed = hash != source.content_hash || path.display().to_string() != source.path;
    let plan = plan(conn, book_id, &parsed, &path, changed)?;

    let tx = conn.transaction().map_err(err)?;
    for id in &plan.chapters_to_delete {
        db::delete_chapter(&tx, id).map_err(err)?;
    }
    for id in &plan.scenes_to_delete {
        db::delete_scene(&tx, id).map_err(err)?;
    }
    for chapter in &plan.chapters_to_update {
        db::update_chapter(&tx, chapter).map_err(err)?;
    }
    for chapter in &plan.chapters_to_insert {
        db::insert_chapter(&tx, chapter).map_err(err)?;
    }
    for scene in &plan.scenes_to_update {
        db::update_scene(&tx, scene).map_err(err)?;
    }
    for scene in &plan.scenes_to_insert {
        db::insert_scene(&tx, scene).map_err(err)?;
    }
    for item in &plan.matter_to_insert {
        pdb::insert_matter_item_in(&tx, item).map_err(err)?;
    }
    for (id, html) in &plan.matter_to_fill {
        pdb::set_matter_content_in(&tx, id, html).map_err(err)?;
    }
    let new_source = Source {
        kind: parsed.source_kind,
        path: path.display().to_string(),
        content_hash: hash,
        options: serde_json::to_string(&options).map_err(err)?,
        imported_at: chrono::Utc::now().to_rfc3339(),
    };
    db::set_source(&tx, book_id, &new_source).map_err(err)?;
    db::sync_assets(&tx, book_id, &parsed.images).map_err(err)?;
    db::set_book_cover(&tx, book_id, parsed.cover.as_ref()).map_err(err)?;
    db::touch_book(&tx, book_id).map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(plan.summary)
}

/// The update result with the refreshed book.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UpdatedBook {
    pub update: ManuscriptUpdate,
    pub book: BookInfo,
}

fn apply_to_open(
    open: &mut OpenBook,
    source_path: Option<&Path>,
    options: Option<DocxOptions>,
) -> CmdResult<UpdatedBook> {
    let book_id = open.book_id;
    let update = apply_update(&mut open.conn, &book_id, source_path, options)?;
    Ok(UpdatedBook {
        update,
        book: book_info(&open.path, &open.conn)?,
    })
}

// ============================================================================
// Commands
// ============================================================================

/// What Update manuscript would change in the open book. `source_path` points
/// at a moved manuscript; `options` override the import options.
#[tauri::command]
pub async fn preview_manuscript_update(
    source_path: Option<String>,
    options: Option<DocxOptions>,
    state: State<'_, AppState>,
) -> CmdResult<ManuscriptUpdate> {
    state.with_book(|open| {
        preview_update(
            &open.conn,
            &open.book_id,
            source_path.as_deref().map(Path::new),
            options,
        )
    })
}

/// Update the open book from its manuscript.
#[tauri::command]
pub async fn update_manuscript(
    source_path: Option<String>,
    options: Option<DocxOptions>,
    state: State<'_, AppState>,
) -> CmdResult<UpdatedBook> {
    state.with_book(|open| apply_to_open(open, source_path.as_deref().map(Path::new), options))
}

#[cfg(test)]
#[path = "manuscript_update_tests.rs"]
mod tests;
