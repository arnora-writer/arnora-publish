//! Print PDF pipeline: gather inputs, compile with margins that suit the page
//! count, and export PDF/A-1b. With bleed, Typst's `page.bleed` writes the
//! TrimBox and makes the MediaBox the trim plus bleed.
//!
//! KDP's minimum gutter grows with page count, and the page count depends on
//! the gutter, so the book is compiled, counted, and recompiled whenever the
//! count lands in a different gutter band (PLAN.md section 2.3).

use super::ir;
use super::platform::{platform_for, Platform};
use super::preflight::{self, Issue};
use super::print_layout::{build_print_doc, BookImage, PrintDoc, PrintInputs, SeriesContext};
use super::typst_world::{compile_book, compile_source, has_family, Compiled};
use crate::db::publish::{self as pdb, MarginsIn, PresetSettings, STARGAZER_PRESET_ID};
use base64::Engine;
use rusqlite::Connection;
use serde::Serialize;
use typst::foundations::Datetime;
use typst_layout::PagedDocument;
use uuid::Uuid;

/// A band change can flip back at a boundary; stop after this many passes and
/// keep the widest gutter seen.
const MAX_PASSES: usize = 3;

// ============================================================================
// Inputs
// ============================================================================

/// Gather everything a print render needs. Runs under the database lock;
/// the compile that follows doesn't.
pub fn gather_inputs(
    conn: &Connection,
    edition_id: &Uuid,
    year: i32,
) -> Result<PrintInputs, String> {
    let edition = pdb::get_edition(conn, edition_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Edition not found: {edition_id}"))?;
    if !edition.kind.is_print() {
        return Err(format!(
            "\u{201C}{}\u{201D} is an ebook edition; print PDFs are for paperback, hardcover and IngramSpark editions.",
            edition.name
        ));
    }
    let trim_raw = edition.trim_size.clone().ok_or_else(|| {
        format!(
            "Choose a trim size for \u{201C}{}\u{201D} first.",
            edition.name
        )
    })?;
    let trim_in = super::parse_trim_size(&trim_raw)
        .ok_or_else(|| format!("Trim size {trim_raw:?} should look like 6x9 (inches)"))?;
    gather_edition(conn, edition, trim_in, year)
}

/// Everything but the trim checks, shared with the EPUB writer (which passes
/// a zero trim it never reads).
pub fn gather_edition(
    conn: &Connection,
    mut edition: pdb::Edition,
    trim_in: (f32, f32),
    year: i32,
) -> Result<PrintInputs, String> {
    let preset_id = match edition.preset_id {
        Some(id) => id,
        None => Uuid::parse_str(STARGAZER_PRESET_ID).map_err(|e| e.to_string())?,
    };
    let preset: PresetSettings = pdb::get_preset(conn, &preset_id)
        .map_err(|e| e.to_string())?
        .map(|p| p.settings)
        .ok_or_else(|| format!("Preset not found: {preset_id}"))?
        .with_overrides(&edition.settings.preset_overrides);

    let profile = match edition.pen_name_profile_id {
        Some(id) => pdb::get_pen_name_profile(conn, &id).map_err(|e| e.to_string())?,
        None => None,
    };
    let matter = pdb::get_matter_items(conn, &edition.book_id).map_err(|e| e.to_string())?;
    let book = ir::build_book(conn, &edition.book_id)?;
    // An image the importer stored is always a PNG or JPEG; anything else
    // is left out of the layout.
    let images: std::collections::BTreeMap<Uuid, BookImage> =
        crate::db::get_assets(conn, &edition.book_id)
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter_map(|(id, bytes)| BookImage::from_bytes(bytes).map(|image| (id, image)))
            .collect();

    // The book's series wins over the edition's own series text (files made
    // before series kept it there), so the EPUB metadata reads it too.
    let book_series =
        pdb::series::get_book_series(conn, &edition.book_id).map_err(|e| e.to_string())?;
    let all = pdb::series::get_series_list(conn).map_err(|e| e.to_string())?;
    let own = book_series
        .series_id
        .and_then(|id| all.iter().find(|s| s.id == id).cloned());
    if let Some(own) = &own {
        edition.series_name = Some(own.name.clone());
        edition.series_number = book_series.series_number.clone();
    }
    let series = SeriesContext {
        book_id: Some(edition.book_id),
        own,
        number: book_series.series_number,
        all,
    };

    let cover = crate::db::get_book_cover(conn, &edition.book_id)
        .map_err(|e| e.to_string())?
        .filter(|id| images.contains_key(id));
    Ok(PrintInputs {
        book,
        edition,
        series,
        preset,
        profile,
        matter,
        trim_in,
        year,
        page_source: None,
        cover,
        images,
    })
}

// ============================================================================
// Ornament image (for the EPUB)
// ============================================================================

const GLYPH_SOURCE: &str = r##"#let d = json("book.json")
#set page(width: auto, height: auto, margin: 0pt, fill: none)
#set text(font: d.font, size: 36pt, fill: rgb("#4a4238"), fallback: false)
#box(inset: 3pt, d.glyph)
"##;

/// A scene-break glyph drawn with a bundled font as a transparent PNG, so an
/// e-reader without that glyph still shows the ornament.
pub fn render_glyph_png(glyph: &str, font: &str) -> Result<Vec<u8>, String> {
    let data = serde_json::to_vec(&serde_json::json!({ "glyph": glyph, "font": font }))
        .map_err(|e| e.to_string())?;
    let compiled = compile_source(GLYPH_SOURCE, data)?;
    if let Some(w) = compiled.warnings.first() {
        return Err(format!("The scene-break ornament couldn't be drawn: {w}"));
    }
    let page = compiled
        .document
        .pages()
        .first()
        .ok_or("The scene-break ornament came out empty.")?;
    let options = typst_render::RenderOptions {
        pixel_per_pt: typst::utils::Scalar::new(2.0),
        ..Default::default()
    };
    typst_render::render(page, &options)
        .encode_png()
        .map_err(|e| e.to_string())
}

// ============================================================================
// Compile
// ============================================================================

/// A laid-out book and what was decided along the way.
pub struct Layout {
    pub document: PagedDocument,
    pub doc: PrintDoc,
    pub page_count: usize,
    pub passes: usize,
    /// What the Typst compiler warned about. Preflight reports these.
    pub warnings: Vec<String>,
}

fn compile_doc(doc: &PrintDoc) -> Result<Compiled, String> {
    let json = serde_json::to_vec(doc).map_err(|e| e.to_string())?;
    compile_book(
        json,
        doc.files
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.clone()))
            .collect(),
    )
}

fn check_fonts(doc: &PrintDoc) -> Result<(), String> {
    for font in [&doc.settings.body_font, &doc.settings.heading_font] {
        if !has_family(font) {
            return Err(format!(
                "The font \u{201C}{font}\u{201D} isn't bundled with Arnora Publish. Pick one of the bundled fonts in Design."
            ));
        }
    }
    Ok(())
}

/// Lay out the book. With `custom` margins the book compiles once; otherwise
/// the gutter follows the platform's band for the page count.
pub fn lay_out(
    mut doc: PrintDoc,
    platform: &Platform,
    custom: Option<MarginsIn>,
) -> Result<Layout, String> {
    check_fonts(&doc)?;
    let bleed = doc.settings.bleed;
    let mut passes = 0;
    let (compiled, page_count) = match custom {
        Some(margins) => {
            doc.settings.margins_in = margins;
            let compiled = compile_doc(&doc)?;
            passes += 1;
            let pages = compiled.document.pages().len();
            (compiled, pages)
        }
        None => {
            // Start from the smallest band: most books grow into a wider one.
            let mut band = 0;
            loop {
                let guess = platform.gutter[band].max_pages as usize;
                doc.settings.margins_in = if doc.settings.compact_margins {
                    platform.compact_margins(guess, bleed)
                } else {
                    platform.default_margins(guess, bleed)
                };
                let compiled = compile_doc(&doc)?;
                passes += 1;
                let pages = compiled.document.pages().len();
                let needed = platform.band(pages);
                if needed <= band || passes >= MAX_PASSES {
                    break (compiled, pages);
                }
                band = needed;
            }
        }
    };

    Ok(Layout {
        document: compiled.document,
        doc,
        page_count,
        passes,
        warnings: compiled.warnings,
    })
}

/// Lay out an edition from its gathered inputs.
pub fn lay_out_inputs(inputs: &PrintInputs) -> Result<Layout, String> {
    let platform = platform_for(inputs.edition.kind)
        .ok_or_else(|| "Print PDFs are only for print editions.".to_string())?;
    let doc = build_print_doc(inputs, platform.blank_last_page);
    lay_out(doc, platform, inputs.edition.settings.custom_margins_in)
}

// ============================================================================
// Export
// ============================================================================

/// Export PDF/A-1b with every font embedded.
pub fn export_pdf(layout: &Layout, timestamp: Datetime) -> Result<Vec<u8>, String> {
    let options = typst_pdf::PdfOptions {
        standards: typst_pdf::PdfStandards::new(&[typst_pdf::PdfStandard::A_1b])
            .map_err(|e| e.message().to_string())?,
        timestamp: Some(typst_pdf::Timestamp::new_utc(timestamp)),
        ..Default::default()
    };
    typst_pdf::pdf(&layout.document, &options).map_err(|errors| {
        format!(
            "PDF export failed: {}",
            errors
                .iter()
                .map(|e| e.message.to_string())
                .collect::<Vec<_>>()
                .join("; ")
        )
    })
}

// ============================================================================
// Preview
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewPage {
    /// 1-based page number.
    pub page: usize,
    pub width_px: u32,
    pub height_px: u32,
    /// `data:image/png;base64,...`
    pub data_url: String,
}

/// Render 1-based `pages` (all pages when empty) to PNG at `pixels_per_pt`.
pub fn render_pngs(
    document: &PagedDocument,
    pages: &[usize],
    pixels_per_pt: f32,
) -> Result<Vec<PreviewPage>, String> {
    let all: Vec<usize> = (1..=document.pages().len()).collect();
    let wanted = if pages.is_empty() { &all } else { pages };
    let options = typst_render::RenderOptions {
        pixel_per_pt: typst::utils::Scalar::new(pixels_per_pt.clamp(0.1, 8.0) as f64),
        ..Default::default()
    };
    wanted
        .iter()
        .filter_map(|&n| document.pages().get(n.wrapping_sub(1)).map(|p| (n, p)))
        .map(|(n, page)| {
            let pixmap = typst_render::render(page, &options);
            let png = pixmap.encode_png().map_err(|e| e.to_string())?;
            Ok(PreviewPage {
                page: n,
                width_px: pixmap.width(),
                height_px: pixmap.height(),
                data_url: format!(
                    "data:image/png;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(png)
                ),
            })
        })
        .collect()
}

// ============================================================================
// Results
// ============================================================================

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PrintReport {
    pub path: String,
    pub page_count: usize,
    pub trim_width_in: f32,
    pub trim_height_in: f32,
    pub bleed: bool,
    pub margins_in: MarginsIn,
    pub passes: usize,
    /// Preflight warnings (errors stop the export before it writes).
    pub preflight: Vec<Issue>,
}

pub fn report(layout: &Layout, path: &str, preflight: Vec<Issue>) -> PrintReport {
    let s = &layout.doc.settings;
    PrintReport {
        path: path.to_string(),
        page_count: layout.page_count,
        trim_width_in: s.trim_width_in,
        trim_height_in: s.trim_height_in,
        bleed: s.bleed,
        margins_in: s.margins_in,
        passes: layout.passes,
        preflight,
    }
}

/// Preflight a laid-out edition.
pub fn preflight_for(layout: &Layout, inputs: &PrintInputs) -> Result<Vec<Issue>, String> {
    let platform = platform_for(inputs.edition.kind)
        .ok_or_else(|| "Print PDFs are only for print editions.".to_string())?;
    Ok(preflight::check_print(layout, &inputs.edition, platform))
}

/// Lay out and preflight an edition, then export and write its PDF to
/// `path`. Preflight errors stop it before anything is written.
pub fn write_print_pdf(
    inputs: &PrintInputs,
    path: &str,
    timestamp: Datetime,
) -> Result<PrintReport, String> {
    let layout = lay_out_inputs(inputs)?;
    let issues = preflight_for(&layout, inputs)?;
    if let Some(message) = preflight::blocking_message(&issues) {
        return Err(message);
    }
    let pdf = export_pdf(&layout, timestamp)?;
    std::fs::write(path, pdf).map_err(|e| format!("Couldn't write {path}: {e}"))?;
    Ok(report(&layout, path, issues))
}

/// The current UTC time as a Typst datetime, for the PDF's dates.
pub fn now_datetime() -> Datetime {
    use chrono::{Datelike, Timelike};
    let now = chrono::Utc::now();
    Datetime::from_ymd_hms(
        now.year(),
        now.month() as u8,
        now.day() as u8,
        now.hour() as u8,
        now.minute() as u8,
        now.second() as u8,
    )
    .expect("chrono produces a valid date")
}

#[cfg(test)]
#[path = "print_tests.rs"]
mod tests;
