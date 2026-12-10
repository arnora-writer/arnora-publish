//! Cover-spec sheet: the full-wrap cover a print edition needs, worked out
//! from the laid-out page count, the paper and the platform's cover rules
//! (`[cover]` in `resources/platforms/*.toml`). Arnora Publish doesn't design
//! covers; this is what to send the person who does.
//!
//! It exports as Markdown (numbers to read and paste) and as a PDF template
//! at full size, with trim, bleed, spine, hinge, safe area and barcode box
//! drawn as guides to place art over.

use super::platform::{paper_name, platform_for, Platform};
use super::print_layout::PrintInputs;
use super::print_pdf::Layout;
use super::typst_world::compile_source;
use crate::db::publish::Paper;
use serde::Serialize;
use typst::foundations::Datetime;

/// A box on the full cover, in inches from its top-left corner.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoxIn {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverSpec {
    pub platform: String,
    /// Case laminate: wrap instead of bleed, and hinges beside the spine.
    pub case_laminate: bool,
    pub title: String,
    pub author: String,
    pub isbn: Option<String>,
    pub trim_width_in: f32,
    pub trim_height_in: f32,
    pub page_count: usize,
    pub paper: &'static str,
    pub spine_width_in: f32,
    /// False when the spine is an estimate to check against the platform.
    pub spine_exact: bool,
    pub spine_text_allowed: bool,
    pub spine_text_min_pages: u32,
    pub spine_text_clearance_in: f32,
    /// Bleed (paperback) or wrap (case laminate) on every outside edge.
    pub bleed_in: f32,
    pub hinge_in: f32,
    pub safe_in: f32,
    pub full_width_in: f32,
    pub full_height_in: f32,
    /// At 300 DPI, the resolution printers ask for.
    pub full_width_px: u32,
    pub full_height_px: u32,
    pub back: BoxIn,
    pub spine: BoxIn,
    pub front: BoxIn,
    pub barcode: BoxIn,
    pub source: String,
    pub template_note: String,
}

/// Round to the thousandth of an inch platforms quote.
fn r3(x: f32) -> f32 {
    (x * 1000.0).round() / 1000.0
}

/// Work the spec out from its parts.
pub fn compute(
    platform: &Platform,
    trim_in: (f32, f32),
    page_count: usize,
    paper: Paper,
    title: &str,
    author: &str,
    isbn: Option<&str>,
) -> CoverSpec {
    let c = &platform.cover;
    let (tw, th) = trim_in;
    let spine = r3(page_count as f32 * platform.spine_per_page_in(paper) + c.spine_extra_in);
    let bleed = c.bleed_in;
    let hinge = c.hinge_in;
    let full_w = r3(2.0 * bleed + 2.0 * tw + 2.0 * hinge + spine);
    let full_h = r3(2.0 * bleed + th);
    let panel = |x: f32| BoxIn {
        x: r3(x),
        y: r3(bleed),
        width: tw,
        height: th,
    };
    let back = panel(bleed);
    let spine_box = BoxIn {
        x: r3(bleed + tw + hinge),
        y: r3(bleed),
        width: spine,
        height: th,
    };
    let front = panel(bleed + tw + 2.0 * hinge + spine);
    let barcode = BoxIn {
        x: r3(bleed + tw - c.barcode_from_spine_in - c.barcode_width_in),
        y: r3(bleed + th - c.barcode_from_bottom_in - c.barcode_height_in),
        width: c.barcode_width_in,
        height: c.barcode_height_in,
    };
    CoverSpec {
        platform: platform.name.clone(),
        case_laminate: hinge > 0.0,
        title: title.to_string(),
        author: author.to_string(),
        isbn: isbn
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from),
        trim_width_in: tw,
        trim_height_in: th,
        page_count,
        paper: paper_name(paper),
        spine_width_in: spine,
        spine_exact: c.spine_exact,
        spine_text_allowed: page_count >= c.spine_text_min_pages as usize,
        spine_text_min_pages: c.spine_text_min_pages,
        spine_text_clearance_in: c.spine_text_clearance_in,
        bleed_in: bleed,
        hinge_in: hinge,
        safe_in: c.safe_in,
        full_width_in: full_w,
        full_height_in: full_h,
        full_width_px: (full_w * 300.0).round() as u32,
        full_height_px: (full_h * 300.0).round() as u32,
        back,
        spine: spine_box,
        front,
        barcode,
        source: c.source.clone(),
        template_note: c.template_note.clone(),
    }
}

/// The spec for a laid-out print edition.
pub fn for_layout(layout: &Layout, inputs: &PrintInputs) -> Result<CoverSpec, String> {
    let platform = platform_for(inputs.edition.kind)
        .ok_or_else(|| "Cover specs are only for print editions.".to_string())?;
    let s = &layout.doc.settings;
    Ok(compute(
        platform,
        (s.trim_width_in, s.trim_height_in),
        layout.page_count,
        inputs.edition.paper.unwrap_or(Paper::White),
        &inputs.title(),
        &inputs.author(),
        inputs.edition.isbn.as_deref(),
    ))
}

fn inches(x: f32) -> String {
    format!("{x:.3} in ({:.1} mm)", x * 25.4)
}

/// The sheet as Markdown. `open_errors` is the interior's preflight error
/// count: while it's above zero the page count, and so the spine, can move.
pub fn to_markdown(spec: &CoverSpec, open_errors: usize) -> String {
    let mut md = String::new();
    let line = |md: &mut String, s: &str| {
        md.push_str(s);
        md.push('\n');
    };
    line(&mut md, &format!("# Cover spec: {}", spec.title));
    line(&mut md, "");
    let by = if spec.author.is_empty() {
        String::new()
    } else {
        format!(" by {}", spec.author)
    };
    line(
        &mut md,
        &format!(
            "{}{by}, {} edition. Made by Arnora Publish from the laid-out interior.",
            spec.title, spec.platform
        ),
    );
    line(&mut md, "");
    if open_errors > 0 {
        line(
            &mut md,
            &format!(
                "> **Not final.** The interior still has {open_errors} preflight {} to fix, so the page count and spine width may change.",
                if open_errors == 1 { "error" } else { "errors" }
            ),
        );
        line(&mut md, "");
    }
    if !spec.spine_exact {
        line(
            &mut md,
            "> **The spine width is an estimate.** Use the platform's own template for final art (see the last section).",
        );
        line(&mut md, "");
    }
    line(&mut md, "## The book");
    line(&mut md, "");
    line(&mut md, "| | |");
    line(&mut md, "|---|---|");
    line(
        &mut md,
        &format!(
            "| Trim | {} × {} in |",
            spec.trim_width_in, spec.trim_height_in
        ),
    );
    line(&mut md, &format!("| Pages | {} |", spec.page_count));
    line(&mut md, &format!("| Paper | {} |", spec.paper));
    line(
        &mut md,
        &format!(
            "| Binding | {} |",
            if spec.case_laminate {
                "case laminate hardcover"
            } else {
                "paperback"
            }
        ),
    );
    if let Some(isbn) = &spec.isbn {
        line(&mut md, &format!("| ISBN | {isbn} |"));
    }
    line(&mut md, "");
    line(&mut md, "## Full cover");
    line(&mut md, "");
    line(&mut md, "| | |");
    line(&mut md, "|---|---|");
    line(
        &mut md,
        &format!(
            "| Full size | {:.3} × {:.3} in ({} × {} px at 300 DPI) |",
            spec.full_width_in, spec.full_height_in, spec.full_width_px, spec.full_height_px
        ),
    );
    line(
        &mut md,
        &format!(
            "| Spine | {}{} |",
            inches(spec.spine_width_in),
            if spec.spine_exact { "" } else { ", estimate" }
        ),
    );
    line(
        &mut md,
        &format!(
            "| {} | {} on the top, bottom and outside edges |",
            if spec.case_laminate { "Wrap" } else { "Bleed" },
            inches(spec.bleed_in)
        ),
    );
    if spec.case_laminate {
        line(
            &mut md,
            &format!(
                "| Hinge | {} each side of the spine |",
                inches(spec.hinge_in)
            ),
        );
    }
    line(
        &mut md,
        &format!(
            "| Safe area | keep text and logos {} inside the trim{} |",
            inches(spec.safe_in),
            if spec.case_laminate {
                " and hinges"
            } else {
                ""
            }
        ),
    );
    line(&mut md, "");
    line(
        &mut md,
        "Left to right, measured from the left edge of the full cover:",
    );
    line(&mut md, "");
    line(&mut md, "| Part | From | Width |");
    line(&mut md, "|---|---|---|");
    let row = |md: &mut String, name: &str, b: &BoxIn| {
        line(
            md,
            &format!("| {name} | {:.3} in | {:.3} in |", b.x, b.width),
        );
    };
    row(&mut md, "Back cover", &spec.back);
    row(&mut md, "Spine", &spec.spine);
    row(&mut md, "Front cover", &spec.front);
    line(&mut md, "");
    line(&mut md, "## Spine text");
    line(&mut md, "");
    if spec.spine_text_allowed {
        line(
            &mut md,
            &format!(
                "Spine text is fine at {} pages. Keep {} clear on each side of it.",
                spec.page_count,
                inches(spec.spine_text_clearance_in)
            ),
        );
    } else {
        line(
            &mut md,
            &format!(
                "Leave the spine blank: {} needs at least {} pages for spine text, and this book has {}.",
                spec.platform, spec.spine_text_min_pages, spec.page_count
            ),
        );
    }
    line(&mut md, "");
    line(&mut md, "## Barcode");
    line(&mut md, "");
    line(
        &mut md,
        &format!(
            "Leave a white box of {} × {} in on the back cover, {:.3} in from the left edge and {:.3} in from the top edge of the full cover (bottom right of the back, next to the spine). Nothing important behind it.",
            spec.barcode.width, spec.barcode.height, spec.barcode.x, spec.barcode.y
        ),
    );
    line(&mut md, "");
    line(&mut md, "## Check before final art");
    line(&mut md, "");
    line(&mut md, &spec.template_note);
    line(&mut md, "");
    line(&mut md, &format!("Rules from: {}.", spec.source));
    md
}

const COVER_TEMPLATE: &str = include_str!("../../../resources/typst/cover.typ");

/// The sheet as a full-size PDF template with guides.
pub fn to_pdf(
    spec: &CoverSpec,
    open_errors: usize,
    timestamp: Datetime,
) -> Result<Vec<u8>, String> {
    // Serialized straight from the struct so f32s keep their short form
    // (1.2, not 1.2000000476837158) in the labels.
    #[derive(Serialize)]
    struct Data<'a> {
        spec: &'a CoverSpec,
        open_errors: usize,
    }
    let data = serde_json::to_vec(&Data { spec, open_errors }).map_err(|e| e.to_string())?;
    let compiled = compile_source(COVER_TEMPLATE, data)?;
    if let Some(w) = compiled.warnings.first() {
        return Err(format!("The cover template couldn't be drawn: {w}"));
    }
    let options = typst_pdf::PdfOptions {
        timestamp: Some(typst_pdf::Timestamp::new_utc(timestamp)),
        ..Default::default()
    };
    typst_pdf::pdf(&compiled.document, &options).map_err(|errors| {
        format!(
            "Cover template export failed: {}",
            errors
                .iter()
                .map(|e| e.message.to_string())
                .collect::<Vec<_>>()
                .join("; ")
        )
    })
}

/// What `export_cover_spec` wrote.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverSpecReport {
    pub pdf_path: String,
    pub markdown_path: String,
    pub spec: CoverSpec,
}

/// Write the PDF template to `path` (`.pdf` added if missing) and the
/// Markdown sheet beside it with the same name.
pub fn write(
    spec: &CoverSpec,
    open_errors: usize,
    path: &str,
    timestamp: Datetime,
) -> Result<CoverSpecReport, String> {
    let pdf_path = std::path::Path::new(path).with_extension("pdf");
    let md_path = pdf_path.with_extension("md");
    let pdf = to_pdf(spec, open_errors, timestamp)?;
    std::fs::write(&pdf_path, pdf)
        .map_err(|e| format!("Couldn't write {}: {e}", pdf_path.display()))?;
    std::fs::write(&md_path, to_markdown(spec, open_errors))
        .map_err(|e| format!("Couldn't write {}: {e}", md_path.display()))?;
    Ok(CoverSpecReport {
        pdf_path: pdf_path.display().to_string(),
        markdown_path: md_path.display().to_string(),
        spec: spec.clone(),
    })
}

#[cfg(test)]
#[path = "cover_spec_tests.rs"]
mod tests;
