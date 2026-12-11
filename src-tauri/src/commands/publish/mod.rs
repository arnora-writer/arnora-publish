//! The publishing engine (Book IR, print PDF, EPUB, preflight, cover spec)
//! and the Tauri commands for editions, front/back matter, presets, pen-name
//! profiles and print flags in the open book.
//!
//! Each command is a thin wrapper over a function that takes a `&Connection`,
//! so the logic is tested without a Tauri runtime.

pub mod cover_build;
pub mod cover_spec;
pub mod epub;
pub mod epubcheck;
pub mod export_all;
pub mod ir;
pub mod kepub;
pub mod narration;
pub mod page_list;
pub mod platform;
pub mod preflight;
pub mod preview;
pub mod print_layout;
pub mod print_pdf;
pub mod series;
pub mod typst_world;

use crate::commands::library;
use crate::commands::AppState;
use crate::db;
use crate::db::publish::{
    self as pdb, Edition, EditionKind, MatterItem, MatterKind, PenNameProfile, Placement, Preset,
    PrintFlags,
};
use crate::library::shared::ItemKind;
use rusqlite::Connection;
use tauri::State;
use uuid::Uuid;

type CmdResult<T> = Result<T, String>;

fn parse_id(raw: &str) -> CmdResult<Uuid> {
    Uuid::parse_str(raw).map_err(|e| format!("Invalid id {raw:?}: {e}"))
}

fn err(e: rusqlite::Error) -> String {
    e.to_string()
}

fn with_conn<T>(
    state: &State<'_, AppState>,
    f: impl FnOnce(&Connection) -> CmdResult<T>,
) -> CmdResult<T> {
    state.with_book(|book| f(&book.conn))
}

fn require_name(name: &str, what: &str) -> CmdResult<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(format!("{what} can't be empty"));
    }
    Ok(trimmed.to_string())
}

/// Parse a trim size such as `"6x9"` or `"5.5 x 8.5"` into inches.
pub fn parse_trim_size(raw: &str) -> Option<(f32, f32)> {
    let (w, h) = raw.split_once(['x', 'X', '×'])?;
    let w: f32 = w.trim().parse().ok()?;
    let h: f32 = h.trim().parse().ok()?;
    (w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0).then_some((w, h))
}

fn touch_book(conn: &Connection, book_id: &Uuid) -> CmdResult<()> {
    db::touch_book(conn, book_id).map_err(err)
}

// ============================================================================
// Editions
// ============================================================================

pub fn create_edition_in(
    conn: &Connection,
    book_id: &Uuid,
    name: &str,
    kind: EditionKind,
) -> CmdResult<Edition> {
    let name = require_name(name, "Edition name")?;
    if db::get_book_by_id(conn, book_id).map_err(err)?.is_none() {
        return Err(format!("Book not found: {book_id}"));
    }
    let position = pdb::next_edition_position(conn, book_id).map_err(err)?;
    let edition = Edition::new(*book_id, name, kind, position);
    pdb::insert_edition(conn, &edition).map_err(err)?;
    touch_book(conn, book_id)?;
    Ok(edition)
}

/// Validate and save an edition, returning the stored row. EPUB editions
/// never keep a trim size or paper.
pub fn update_edition_in(conn: &Connection, mut edition: Edition) -> CmdResult<Edition> {
    edition.name = require_name(&edition.name, "Edition name")?;
    if edition.kind.is_print() {
        if let Some(trim) = &edition.trim_size {
            if parse_trim_size(trim).is_none() {
                return Err(format!("Trim size {trim:?} should look like 6x9 (inches)"));
            }
        }
    } else {
        edition.trim_size = None;
        edition.paper = None;
    }
    if !pdb::update_edition(conn, &edition).map_err(err)? {
        return Err(format!("Edition not found: {}", edition.id));
    }
    let stored = pdb::get_edition(conn, &edition.id)
        .map_err(err)?
        .ok_or_else(|| format!("Edition not found: {}", edition.id))?;
    touch_book(conn, &stored.book_id)?;
    Ok(stored)
}

#[tauri::command]
pub async fn list_editions(book_id: String, state: State<'_, AppState>) -> CmdResult<Vec<Edition>> {
    let id = parse_id(&book_id)?;
    with_conn(&state, |conn| pdb::get_editions(conn, &id).map_err(err))
}

#[tauri::command]
pub async fn create_edition(
    book_id: String,
    name: String,
    kind: EditionKind,
    state: State<'_, AppState>,
) -> CmdResult<Edition> {
    let id = parse_id(&book_id)?;
    with_conn(&state, |conn| create_edition_in(conn, &id, &name, kind))
}

#[tauri::command]
pub async fn update_edition(edition: Edition, state: State<'_, AppState>) -> CmdResult<Edition> {
    with_conn(&state, |conn| update_edition_in(conn, edition))
}

#[tauri::command]
pub async fn delete_edition(edition_id: String, state: State<'_, AppState>) -> CmdResult<()> {
    let id = parse_id(&edition_id)?;
    with_conn(&state, |conn| {
        pdb::delete_edition(conn, &id).map_err(err)?;
        Ok(())
    })
}

#[tauri::command]
pub async fn reorder_editions(
    book_id: String,
    edition_ids: Vec<String>,
    state: State<'_, AppState>,
) -> CmdResult<()> {
    let book = parse_id(&book_id)?;
    let ids = edition_ids
        .iter()
        .map(|id| parse_id(id))
        .collect::<CmdResult<Vec<_>>>()?;
    with_conn(&state, |conn| {
        pdb::reorder_editions(conn, &book, &ids).map_err(err)
    })
}

// ============================================================================
// Matter
// ============================================================================

pub fn create_matter_item_in(
    conn: &Connection,
    book_id: &Uuid,
    kind: MatterKind,
    placement: Option<Placement>,
) -> CmdResult<MatterItem> {
    if db::get_book_by_id(conn, book_id).map_err(err)?.is_none() {
        return Err(format!("Book not found: {book_id}"));
    }
    let placement = placement.unwrap_or_else(|| kind.default_placement());
    let position = pdb::next_matter_position(conn, book_id, placement).map_err(err)?;
    let item = MatterItem::new(*book_id, kind, placement, position);
    pdb::insert_matter_item(conn, &item).map_err(err)?;
    touch_book(conn, book_id)?;
    Ok(item)
}

/// Save a matter item. Moving it to the other placement puts it last there.
pub fn update_matter_item_in(conn: &Connection, item: MatterItem) -> CmdResult<MatterItem> {
    let before = pdb::get_matter_item(conn, &item.id)
        .map_err(err)?
        .ok_or_else(|| format!("Matter item not found: {}", item.id))?;
    pdb::update_matter_item(conn, &item).map_err(err)?;
    if before.placement != item.placement {
        let mut ids: Vec<Uuid> = pdb::get_matter_items(conn, &before.book_id)
            .map_err(err)?
            .into_iter()
            .filter(|m| m.placement == item.placement && m.id != item.id)
            .map(|m| m.id)
            .collect();
        ids.push(item.id);
        pdb::reorder_matter_items(conn, &before.book_id, item.placement, &ids).map_err(err)?;
    }
    touch_book(conn, &before.book_id)?;
    pdb::get_matter_item(conn, &item.id)
        .map_err(err)?
        .ok_or_else(|| format!("Matter item not found: {}", item.id))
}

#[tauri::command]
pub async fn list_matter_items(
    book_id: String,
    state: State<'_, AppState>,
) -> CmdResult<Vec<MatterItem>> {
    let id = parse_id(&book_id)?;
    with_conn(&state, |conn| pdb::get_matter_items(conn, &id).map_err(err))
}

#[tauri::command]
pub async fn create_matter_item(
    book_id: String,
    kind: MatterKind,
    placement: Option<Placement>,
    state: State<'_, AppState>,
) -> CmdResult<MatterItem> {
    let id = parse_id(&book_id)?;
    with_conn(&state, |conn| {
        create_matter_item_in(conn, &id, kind, placement)
    })
}

#[tauri::command]
pub async fn update_matter_item(
    item: MatterItem,
    state: State<'_, AppState>,
) -> CmdResult<MatterItem> {
    with_conn(&state, |conn| update_matter_item_in(conn, item))
}

#[tauri::command]
pub async fn delete_matter_item(
    matter_item_id: String,
    state: State<'_, AppState>,
) -> CmdResult<()> {
    let id = parse_id(&matter_item_id)?;
    with_conn(&state, |conn| {
        pdb::delete_matter_item(conn, &id).map_err(err)?;
        Ok(())
    })
}

#[tauri::command]
pub async fn reorder_matter_items(
    book_id: String,
    placement: Placement,
    matter_item_ids: Vec<String>,
    state: State<'_, AppState>,
) -> CmdResult<()> {
    let book = parse_id(&book_id)?;
    let ids = matter_item_ids
        .iter()
        .map(|id| parse_id(id))
        .collect::<CmdResult<Vec<_>>>()?;
    with_conn(&state, |conn| {
        pdb::reorder_matter_items(conn, &book, placement, &ids).map_err(err)
    })
}

// ============================================================================
// Presets
// ============================================================================

pub fn duplicate_preset_in(conn: &Connection, preset_id: &Uuid, name: &str) -> CmdResult<Preset> {
    let name = require_name(name, "Preset name")?;
    let source = pdb::get_preset(conn, preset_id)
        .map_err(err)?
        .ok_or_else(|| format!("Preset not found: {preset_id}"))?;
    pdb::duplicate_preset(conn, &source, name).map_err(err)
}

fn editable_preset(conn: &Connection, id: &Uuid) -> CmdResult<Preset> {
    let preset = pdb::get_preset(conn, id)
        .map_err(err)?
        .ok_or_else(|| format!("Preset not found: {id}"))?;
    if preset.builtin {
        return Err(format!(
            "{} is a built-in preset. Duplicate it to make changes.",
            preset.name
        ));
    }
    Ok(preset)
}

pub fn update_preset_in(conn: &Connection, mut preset: Preset) -> CmdResult<Preset> {
    editable_preset(conn, &preset.id)?;
    preset.name = require_name(&preset.name, "Preset name")?;
    pdb::update_preset(conn, &preset).map_err(err)?;
    pdb::get_preset(conn, &preset.id)
        .map_err(err)?
        .ok_or_else(|| format!("Preset not found: {}", preset.id))
}

pub fn delete_preset_in(conn: &Connection, id: &Uuid) -> CmdResult<()> {
    editable_preset(conn, id)?;
    pdb::delete_preset(conn, id).map_err(err)?;
    Ok(())
}

#[tauri::command]
pub async fn list_presets(state: State<'_, AppState>) -> CmdResult<Vec<Preset>> {
    with_conn(&state, |conn| pdb::get_presets(conn).map_err(err))
}

#[tauri::command]
pub async fn duplicate_preset(
    preset_id: String,
    name: String,
    state: State<'_, AppState>,
) -> CmdResult<Preset> {
    let id = parse_id(&preset_id)?;
    let preset = with_conn(&state, |conn| duplicate_preset_in(conn, &id, &name))?;
    library::mirror_preset(&state, &preset);
    Ok(preset)
}

#[tauri::command]
pub async fn update_preset(preset: Preset, state: State<'_, AppState>) -> CmdResult<Preset> {
    let preset = with_conn(&state, |conn| update_preset_in(conn, preset))?;
    library::mirror_preset(&state, &preset);
    Ok(preset)
}

#[tauri::command]
pub async fn delete_preset(preset_id: String, state: State<'_, AppState>) -> CmdResult<()> {
    let id = parse_id(&preset_id)?;
    with_conn(&state, |conn| delete_preset_in(conn, &id))?;
    library::mirror_delete(&state, ItemKind::Preset, &id);
    Ok(())
}

// ============================================================================
// Pen-name profiles
// ============================================================================

pub fn create_pen_name_profile_in(conn: &Connection, pen_name: &str) -> CmdResult<PenNameProfile> {
    let profile = PenNameProfile::new(require_name(pen_name, "Pen name")?);
    pdb::insert_pen_name_profile(conn, &profile).map_err(err)?;
    Ok(profile)
}

pub fn update_pen_name_profile_in(
    conn: &Connection,
    mut profile: PenNameProfile,
) -> CmdResult<PenNameProfile> {
    profile.pen_name = require_name(&profile.pen_name, "Pen name")?;
    if !pdb::update_pen_name_profile(conn, &profile).map_err(err)? {
        return Err(format!("Pen-name profile not found: {}", profile.id));
    }
    pdb::get_pen_name_profile(conn, &profile.id)
        .map_err(err)?
        .ok_or_else(|| format!("Pen-name profile not found: {}", profile.id))
}

#[tauri::command]
pub async fn list_pen_name_profiles(state: State<'_, AppState>) -> CmdResult<Vec<PenNameProfile>> {
    with_conn(&state, |conn| pdb::get_pen_name_profiles(conn).map_err(err))
}

#[tauri::command]
pub async fn create_pen_name_profile(
    pen_name: String,
    state: State<'_, AppState>,
) -> CmdResult<PenNameProfile> {
    let profile = with_conn(&state, |conn| create_pen_name_profile_in(conn, &pen_name))?;
    library::mirror_profile(&state, &profile);
    Ok(profile)
}

#[tauri::command]
pub async fn update_pen_name_profile(
    profile: PenNameProfile,
    state: State<'_, AppState>,
) -> CmdResult<PenNameProfile> {
    let profile = with_conn(&state, |conn| update_pen_name_profile_in(conn, profile))?;
    library::mirror_profile(&state, &profile);
    Ok(profile)
}

#[tauri::command]
pub async fn delete_pen_name_profile(
    profile_id: String,
    state: State<'_, AppState>,
) -> CmdResult<()> {
    let id = parse_id(&profile_id)?;
    with_conn(&state, |conn| {
        pdb::delete_pen_name_profile(conn, &id).map_err(err)?;
        Ok(())
    })?;
    library::mirror_delete(&state, ItemKind::PenName, &id);
    Ok(())
}

// ============================================================================
// Print flags and the Book IR
// ============================================================================

#[tauri::command]
pub async fn get_print_flags(
    book_id: String,
    state: State<'_, AppState>,
) -> CmdResult<Vec<PrintFlags>> {
    let id = parse_id(&book_id)?;
    with_conn(&state, |conn| pdb::get_print_flags(conn, &id).map_err(err))
}

#[tauri::command]
pub async fn set_print_flags(flags: PrintFlags, state: State<'_, AppState>) -> CmdResult<()> {
    with_conn(&state, |conn| {
        pdb::set_print_flags(conn, &flags).map_err(err)
    })
}

/// The book's IR, for previews and debugging.
#[tauri::command]
pub async fn get_book_ir(book_id: String, state: State<'_, AppState>) -> CmdResult<ir::Book> {
    let id = parse_id(&book_id)?;
    with_conn(&state, |conn| ir::build_book(conn, &id))
}

// ============================================================================
// Print PDF
// ============================================================================

/// Gather an edition's inputs under the database lock, then release it so
/// the compile (seconds for a long book) doesn't block the rest of the app.
fn print_inputs(
    state: &State<'_, AppState>,
    edition_id: &str,
) -> CmdResult<print_layout::PrintInputs> {
    use chrono::Datelike;
    let id = parse_id(edition_id)?;
    let year = chrono::Local::now().year();
    with_conn(state, |conn| print_pdf::gather_inputs(conn, &id, year))
}

/// Lay out a print edition and write its PDF (PDF/A-1b, fonts embedded,
/// TrimBox/BleedBox set) to `path`.
#[tauri::command]
pub async fn export_print_pdf(
    edition_id: String,
    path: String,
    state: State<'_, AppState>,
) -> CmdResult<print_pdf::PrintReport> {
    let inputs = print_inputs(&state, &edition_id)?;
    let timestamp = print_pdf::now_datetime();
    tauri::async_runtime::spawn_blocking(move || {
        print_pdf::write_print_pdf(&inputs, &path, timestamp)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Lay out a print edition and write its cover-spec sheet: a full-size PDF
/// template at `path` and a Markdown sheet beside it. Preflight errors don't
/// stop it (the designer can start early), but the sheet says it isn't final.
#[tauri::command]
pub async fn export_cover_spec(
    edition_id: String,
    path: String,
    state: State<'_, AppState>,
) -> CmdResult<cover_spec::CoverSpecReport> {
    let inputs = print_inputs(&state, &edition_id)?;
    let timestamp = print_pdf::now_datetime();
    tauri::async_runtime::spawn_blocking(move || write_cover_spec(&inputs, &path, timestamp))
        .await
        .map_err(|e| e.to_string())?
}

/// The work behind `export_cover_spec`, without the app state.
pub fn write_cover_spec(
    inputs: &print_layout::PrintInputs,
    path: &str,
    timestamp: typst::foundations::Datetime,
) -> CmdResult<cover_spec::CoverSpecReport> {
    let layout = print_pdf::lay_out_inputs(inputs)?;
    let open_errors = preflight::error_count(&print_pdf::preflight_for(&layout, inputs)?);
    let spec = cover_spec::for_layout(&layout, inputs)?;
    cover_spec::write(&spec, open_errors, path, timestamp)
}

/// The cover builder's preview: the wraparound cover with guides, about
/// `width_px` wide (default 1200), and its preflight.
#[tauri::command]
pub async fn preview_cover(
    edition_id: String,
    width_px: Option<u32>,
    state: State<'_, AppState>,
) -> CmdResult<cover_build::CoverPreview> {
    let inputs = print_inputs(&state, &edition_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let (spec, _) = preview::cover_facts(&inputs)?;
        cover_build::preview(&spec, &inputs, width_px.unwrap_or(1200).min(4000))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Write the wraparound cover PDF to `path`. Cover preflight errors stop it.
#[tauri::command]
pub async fn export_cover(
    edition_id: String,
    path: String,
    state: State<'_, AppState>,
) -> CmdResult<cover_build::CoverReport> {
    let inputs = print_inputs(&state, &edition_id)?;
    let timestamp = print_pdf::now_datetime();
    tauri::async_runtime::spawn_blocking(move || write_cover(&inputs, &path, timestamp))
        .await
        .map_err(|e| e.to_string())?
}

/// The work behind `export_cover`, without the app state.
pub fn write_cover(
    inputs: &print_layout::PrintInputs,
    path: &str,
    timestamp: typst::foundations::Datetime,
) -> CmdResult<cover_build::CoverReport> {
    let (spec, errors) = preview::cover_facts(inputs)?;
    cover_build::write(&spec, inputs, errors, path, timestamp)
}

/// PNG previews of a print edition's pages (1-based; all when empty), at
/// `pixels_per_pt` (default 1.0, i.e. 72 dpi).
#[tauri::command]
pub async fn render_print_preview(
    edition_id: String,
    pages: Option<Vec<usize>>,
    pixels_per_pt: Option<f32>,
    state: State<'_, AppState>,
) -> CmdResult<Vec<print_pdf::PreviewPage>> {
    let inputs = print_inputs(&state, &edition_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let layout = print_pdf::lay_out_inputs(&inputs)?;
        print_pdf::render_pngs(
            &layout.document,
            &pages.unwrap_or_default(),
            pixels_per_pt.unwrap_or(1.0),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The Publish workspace's live preview: the layout facts plus PNGs of the
/// 1-based `pages` asked for (none for just the facts). An unchanged edition
/// reuses its last layout, so scrolling only renders pages.
#[tauri::command]
pub async fn preview_print_edition(
    edition_id: String,
    pages: Option<Vec<usize>>,
    pixels_per_pt: Option<f32>,
    state: State<'_, AppState>,
) -> CmdResult<preview::PrintPreview> {
    let inputs = print_inputs(&state, &edition_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        preview::preview(
            &inputs,
            &pages.unwrap_or_default(),
            pixels_per_pt.unwrap_or(1.0),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

// ============================================================================
// Retail EPUB
// ============================================================================

/// An ebook edition's inputs and the package's modified date.
fn epub_inputs(
    state: &State<'_, AppState>,
    edition_id: &str,
) -> CmdResult<(print_layout::PrintInputs, String)> {
    use chrono::Datelike;
    let id = parse_id(edition_id)?;
    let now = chrono::Utc::now();
    let inputs = with_conn(state, |conn| epub::gather_inputs(conn, &id, now.year()))?;
    Ok((inputs, now.format("%Y-%m-%dT%H:%M:%SZ").to_string()))
}

/// Read the cover, draw the ornament and build the package. This is the
/// preview's package: print page numbers need a print layout, so only
/// [`build_epub_export`] adds them.
pub fn build_epub_package(
    inputs: &print_layout::PrintInputs,
    modified: &str,
) -> CmdResult<epub::EpubPackage> {
    package_with(inputs, modified, false)
}

/// The package as exported: with print page numbers when the edition asks
/// for them (laying out that print edition first).
pub fn build_epub_export(
    inputs: &print_layout::PrintInputs,
    modified: &str,
) -> CmdResult<epub::EpubPackage> {
    package_with(inputs, modified, true)
}

fn package_with(
    inputs: &print_layout::PrintInputs,
    modified: &str,
    page_list: bool,
) -> CmdResult<epub::EpubPackage> {
    let mut warnings = Vec::new();
    let (page_breaks, page_source_isbn) = if page_list {
        print_page_breaks(inputs, &mut warnings)
    } else {
        (None, None)
    };
    let extras = epub::Extras {
        cover: epub::read_cover(inputs, &mut warnings),
        ornament_png: epub::ornament_for(&inputs.preset, &mut warnings),
        page_breaks,
        page_source_isbn,
    };
    let mut pkg = epub::build_package(inputs, extras, modified)?;
    warnings.append(&mut pkg.warnings);
    pkg.warnings = warnings;
    Ok(pkg)
}

/// Page breaks from the print edition the ebook names, and its ISBN. A
/// problem is a warning: the EPUB is still written, without page numbers.
fn print_page_breaks(
    inputs: &print_layout::PrintInputs,
    warnings: &mut Vec<String>,
) -> (Option<page_list::PageBreaks>, Option<String>) {
    if inputs.edition.settings.ebook.page_numbers_from.is_none() {
        return (None, None);
    }
    let Some(source) = inputs.page_source.as_deref() else {
        warnings.push(
            "Print page numbers were left out: the print edition chosen for them is gone or has no trim size. Choose another in Book setup."
                .into(),
        );
        return (None, None);
    };
    match page_list::print_page_marks(source) {
        Ok(marks) if !marks.is_empty() => (
            Some(page_list::page_breaks(&marks)),
            source
                .edition
                .isbn
                .as_deref()
                .map(|i| {
                    i.chars()
                        .filter(|c| c.is_ascii_alphanumeric())
                        .collect::<String>()
                })
                .filter(|i| !i.is_empty()),
        ),
        Ok(_) => (None, None),
        Err(e) => {
            warnings.push(format!("Print page numbers were left out: {e}"));
            (None, None)
        }
    }
}

/// Preflight for an ebook: a mistyped ISBN is an error (stores reject it);
/// the package's own warnings stay warnings. EPUBCheck runs after export.
pub fn epub_preflight(
    inputs: &print_layout::PrintInputs,
    pkg: &epub::EpubPackage,
) -> Vec<preflight::Issue> {
    let mut issues = preflight::check_isbn(&inputs.edition, None);
    issues.extend(
        pkg.warnings
            .iter()
            .map(|w| preflight::Issue::new(preflight::Severity::Warning, "epub", w.clone())),
    );
    issues
}

/// The Publish workspace's ebook preview: the EPUB's own documents and
/// stylesheet as one HTML page, plus the export warnings.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EpubPreview {
    pub html: String,
    pub warnings: Vec<String>,
    /// The warnings as preflight issues, plus any errors that block export.
    pub preflight: Vec<preflight::Issue>,
    pub document_count: usize,
}

#[tauri::command]
pub async fn preview_epub_edition(
    edition_id: String,
    state: State<'_, AppState>,
) -> CmdResult<EpubPreview> {
    let (inputs, modified) = epub_inputs(&state, &edition_id)?;
    let pkg = build_epub_package(&inputs, &modified)?;
    let preflight = epub_preflight(&inputs, &pkg);
    Ok(EpubPreview {
        html: epub::preview_html(&pkg),
        document_count: pkg.docs.len(),
        warnings: pkg.warnings,
        preflight,
    })
}

/// What an EPUB export did. `epubcheck` is `None` when EPUBCheck isn't
/// installed (`epubcheck_hint` says how to install it) or couldn't run
/// (the reason is in `warnings`).
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EpubReport {
    pub path: String,
    pub document_count: usize,
    pub warnings: Vec<String>,
    pub epubcheck: Option<epubcheck::Report>,
    pub epubcheck_hint: Option<String>,
    /// The Kobo sideload copy, when the edition asks for one.
    pub kobo_path: Option<String>,
}

/// Validate a written EPUB and fold the result into a report.
pub fn validate_into(report: &mut EpubReport, tool: Option<epubcheck::Tool>) {
    match tool {
        None => report.epubcheck_hint = Some(epubcheck::install_hint()),
        Some(tool) => match epubcheck::run(&tool, std::path::Path::new(&report.path)) {
            Ok(result) => {
                report
                    .warnings
                    .extend(epubcheck::describe_messages(&result));
                report.epubcheck = Some(result);
            }
            Err(e) => report.warnings.push(e),
        },
    }
}

/// Write a retail EPUB 3 to `path`, then run EPUBCheck on it if installed.
#[tauri::command]
pub async fn export_epub(
    edition_id: String,
    path: String,
    state: State<'_, AppState>,
) -> CmdResult<EpubReport> {
    let (inputs, modified) = epub_inputs(&state, &edition_id)?;
    let paths = library::epubcheck_paths(&state);
    tauri::async_runtime::spawn_blocking(move || {
        write_ebook(&inputs, &modified, &path, epubcheck::find(&paths))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Build, preflight and write an EPUB (and its Kobo copy when asked for),
/// then run EPUBCheck on it. Errors in preflight stop the export.
pub fn write_ebook(
    inputs: &print_layout::PrintInputs,
    modified: &str,
    path: &str,
    tool: Option<epubcheck::Tool>,
) -> CmdResult<EpubReport> {
    let pkg = build_epub_export(inputs, modified)?;
    let issues = epub_preflight(inputs, &pkg);
    if let Some(message) = preflight::blocking_message(&issues) {
        return Err(message);
    }
    epub::write_epub(&pkg, path)?;
    let mut report = EpubReport {
        path: path.to_string(),
        document_count: pkg.docs.len(),
        warnings: pkg.warnings.clone(),
        epubcheck: None,
        epubcheck_hint: None,
        kobo_path: None,
    };
    if inputs.edition.settings.ebook.kobo_copy {
        match epub::write_kepub(&pkg, path) {
            Ok(p) => report.kobo_path = Some(p),
            Err(e) => report
                .warnings
                .push(format!("The Kobo copy wasn't written: {e}")),
        }
    }
    validate_into(&mut report, tool);
    Ok(report)
}

/// Export every edition of the open book into `folder`: print PDFs with
/// their cover specs, and EPUBs (checked with EPUBCheck when installed).
#[tauri::command]
pub async fn export_all_editions(
    folder: String,
    state: State<'_, AppState>,
) -> CmdResult<export_all::ExportAllReport> {
    use chrono::Datelike;
    let now = chrono::Utc::now();
    let year = chrono::Local::now().year();
    let (title, jobs) = state.with_book(|book| {
        let title = db::get_book(&book.conn)
            .map_err(err)?
            .map(|b| b.title)
            .unwrap_or_default();
        Ok((title, export_all::gather(&book.conn, &book.book_id, year)?))
    })?;
    let tool = epubcheck::find(&library::epubcheck_paths(&state));
    let timestamp = print_pdf::now_datetime();
    let modified = now.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    tauri::async_runtime::spawn_blocking(move || {
        export_all::run(
            jobs,
            &title,
            std::path::Path::new(&folder),
            timestamp,
            &modified,
            tool,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Whether EPUBCheck is installed, and how to install it if not.
#[tauri::command]
pub async fn epubcheck_status(state: State<'_, AppState>) -> CmdResult<epubcheck::Status> {
    Ok(epubcheck::status(&library::epubcheck_paths(&state)))
}

#[cfg(test)]
mod tests;
