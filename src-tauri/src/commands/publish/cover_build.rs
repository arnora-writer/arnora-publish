//! Cover builder: the full wraparound print cover as one PDF.
//!
//! Every measurement comes from the cover spec (`cover_spec.rs`), so the
//! cover always matches the laid-out interior's page count, paper and
//! platform. The author supplies the art (front, and optionally back, logo
//! and photo); the app places it, sets the back-cover text and the spine, and
//! leaves the barcode area clear. It never designs the front.
//!
//! Template: `resources/typst/cover_build.typ`. Art reaches Typst as files
//! served by name; the blurb and spine text as JSON data.

use super::cover_spec::CoverSpec;
use super::epub::{sniff_image, ColourMode, ImageInfo};
use super::preflight::{Issue, Severity};
use super::print_layout::PrintInputs;
use super::typst_world::{compile_with_files, Compiled};
use crate::db::publish::CoverSettings;
use serde::Serialize;
use typst::foundations::{Datetime, Label, Selector, Value};
use typst::introspection::{Introspector, MetadataElem};
use typst::utils::PicoStr;

const TEMPLATE: &str = include_str!("../../../resources/typst/cover_build.typ");

/// The resolution printers ask for.
pub const MIN_PPI: f32 = 300.0;

/// How far the art's shape may differ from its panel before preflight says
/// it will be cropped.
const CROP_TOLERANCE: f32 = 0.03;

/// One piece of art, read from disk.
#[derive(Debug, Clone)]
pub struct Art {
    pub bytes: Vec<u8>,
    pub info: ImageInfo,
}

/// The cover's art, read and checked. Problems reading a file are issues.
#[derive(Debug, Clone, Default)]
pub struct CoverArt {
    pub front: Option<Art>,
    pub back: Option<Art>,
    pub logo: Option<Art>,
    pub photo: Option<Art>,
    pub issues: Vec<Issue>,
}

fn issue(severity: Severity, message: String) -> Issue {
    Issue::new(severity, "cover", message)
}

fn file_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string())
}

/// Read one image. A missing file or one that isn't a JPEG or PNG is an
/// error: the cover would come out without it.
fn read_art(path: Option<&str>, what: &str, issues: &mut Vec<Issue>) -> Option<Art> {
    let path = path.map(str::trim).filter(|p| !p.is_empty())?;
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            issues.push(issue(
                Severity::Error,
                format!(
                    "The {what} ({}) can't be read: {e}. Choose it again.",
                    file_name(path)
                ),
            ));
            return None;
        }
    };
    match sniff_image(&bytes) {
        Some(info) => Some(Art { bytes, info }),
        None => {
            issues.push(issue(
                Severity::Error,
                format!(
                    "The {what} ({}) isn't a JPEG or PNG. Export it as one of those.",
                    file_name(path)
                ),
            ));
            None
        }
    }
}

/// Read every piece of art the edition's cover settings name. With no front
/// art chosen, the front is the cover picture the manuscript opens with.
pub fn read_for(inputs: &PrintInputs) -> CoverArt {
    let settings = &inputs.edition.settings.cover;
    let mut art = read(settings);
    if art.front.is_none() && !has_path(settings.front_image_path.as_deref()) {
        art.front = manuscript_cover(inputs);
    }
    art
}

/// The manuscript's own cover picture, as front art.
fn manuscript_cover(inputs: &PrintInputs) -> Option<Art> {
    let image = inputs.cover.and_then(|id| inputs.images.get(&id))?;
    let info = sniff_image(&image.bytes)?;
    Some(Art {
        bytes: image.bytes.clone(),
        info,
    })
}

fn has_path(path: Option<&str>) -> bool {
    path.is_some_and(|p| !p.trim().is_empty())
}

/// Read every piece of art the settings name.
pub fn read(settings: &CoverSettings) -> CoverArt {
    let mut issues = Vec::new();
    CoverArt {
        front: read_art(
            settings.front_image_path.as_deref(),
            "front cover art",
            &mut issues,
        ),
        back: read_art(
            settings.back_image_path.as_deref(),
            "back cover art",
            &mut issues,
        ),
        logo: read_art(
            settings.spine_logo_path.as_deref(),
            "spine logo",
            &mut issues,
        ),
        photo: read_art(
            settings.author_photo_path.as_deref(),
            "author photo",
            &mut issues,
        ),
        issues,
    }
}

/// `#rrggbb` (or `#rgb`), as Typst's `rgb()` reads it.
pub fn valid_colour(raw: &str) -> bool {
    let hex = raw.trim().strip_prefix('#').unwrap_or("");
    matches!(hex.len(), 3 | 6) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

/// The region each piece of art fills, in inches: (width, height).
pub fn front_region(spec: &CoverSpec) -> (f32, f32) {
    (
        spec.full_width_in - (spec.spine.x + spec.spine.width),
        spec.full_height_in,
    )
}

pub fn back_region(spec: &CoverSpec) -> (f32, f32) {
    (spec.spine.x, spec.full_height_in)
}

/// Resolution and cropping of art that fills `region` ("cover" fit: scaled
/// until it covers the region, then cropped).
fn art_issues(art: &Art, region: (f32, f32), what: &str, out: &mut Vec<Issue>) {
    let (w, h) = (art.info.width as f32, art.info.height as f32);
    if w <= 0.0 || h <= 0.0 || region.0 <= 0.0 || region.1 <= 0.0 {
        return;
    }
    let ppi = (w / region.0).min(h / region.1);
    if ppi < MIN_PPI {
        out.push(issue(
            Severity::Warning,
            format!(
                "The {what} is {:.0} ppi at print size; printers ask for {MIN_PPI:.0}. For this cover it should be at least {} × {} px.",
                ppi,
                (region.0 * MIN_PPI).ceil(),
                (region.1 * MIN_PPI).ceil()
            ),
        ));
    }
    let art_ratio = w / h;
    let region_ratio = region.0 / region.1;
    let off = (art_ratio - region_ratio).abs() / region_ratio;
    if off > CROP_TOLERANCE {
        let edges = if art_ratio > region_ratio {
            "left and right"
        } else {
            "top and bottom"
        };
        out.push(issue(
            Severity::Warning,
            format!(
                "The {what} is a different shape from its panel, so its {edges} edges will be cropped. Art made at {:.3} × {:.3} in (bleed included) fits exactly.",
                region.0, region.1
            ),
        ));
    }
    if art.info.colour == ColourMode::Cmyk {
        out.push(issue(
            Severity::Warning,
            format!("The {what} is CMYK; its colours may shift. Check the printed proof."),
        ));
    }
}

/// Everything preflight says about the cover, before it's drawn. Overflowing
/// back text is found while drawing ([`build`]).
pub fn check(spec: &CoverSpec, settings: &CoverSettings, art: &CoverArt) -> Vec<Issue> {
    let mut out = art.issues.clone();
    match &art.front {
        Some(front) => art_issues(front, front_region(spec), "front cover art", &mut out),
        None if settings
            .front_image_path
            .as_deref()
            .is_none_or(|p| p.trim().is_empty()) =>
        {
            out.push(issue(
                Severity::Error,
                "Choose the front cover art: a JPEG or PNG of the front, at print size.".into(),
            ))
        }
        None => {}
    }
    if let Some(back) = &art.back {
        art_issues(back, back_region(spec), "back cover art", &mut out);
    }
    if let Some(photo) = &art.photo {
        if photo.info.width < (1.1 * MIN_PPI) as u32 {
            out.push(issue(
                Severity::Warning,
                format!(
                    "The author photo is {} px wide; at 1.1 in on the cover it should be at least {} px.",
                    photo.info.width,
                    (1.1 * MIN_PPI) as u32
                ),
            ));
        }
    }
    for (raw, what) in [
        (&settings.background, "background colour"),
        (&settings.text_colour, "text colour"),
    ] {
        if !valid_colour(raw) {
            out.push(issue(
                Severity::Error,
                format!("The {what} {raw:?} should look like #22262e."),
            ));
        }
    }
    if settings.spine_text && !spec.spine_text_allowed {
        out.push(issue(
            Severity::Warning,
            format!(
                "{} pages is too few for spine text on {} (it needs {}), so the spine is left blank.",
                spec.page_count, spec.platform, spec.spine_text_min_pages
            ),
        ));
    }
    if !spec.spine_exact {
        out.push(issue(
            Severity::Warning,
            format!(
                "{} doesn't publish its spine formula, so the spine width is an estimate. Check the cover against the platform's own template before you upload.",
                spec.platform
            ),
        ));
    }
    out
}

/// The blurb as paragraphs: a blank line starts a new one; single line
/// breaks inside a paragraph become spaces.
pub fn paragraphs(blurb: &str) -> Vec<String> {
    blurb
        .replace("\r\n", "\n")
        .split("\n\n")
        .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|p| !p.is_empty())
        .collect()
}

/// What the template reads besides the spec.
#[derive(Debug, Serialize)]
struct TemplateCover {
    background: String,
    text_colour: String,
    heading_font: String,
    body_font: String,
    blurb: Vec<String>,
    spine_text: bool,
    spine_title: String,
    spine_author: String,
    front: Option<String>,
    back: Option<String>,
    logo: Option<String>,
    photo: Option<String>,
}

#[derive(Debug, Serialize)]
struct TemplateData<'a> {
    spec: &'a CoverSpec,
    cover: TemplateCover,
    guides: bool,
}

/// A drawn cover and anything found while drawing it.
pub struct Built {
    pub compiled: Compiled,
    pub issues: Vec<Issue>,
}

fn colour_or_default(raw: &str, fallback: String) -> String {
    if valid_colour(raw) {
        raw.trim().to_string()
    } else {
        fallback
    }
}

/// Draw the cover. `guides` adds trim, safe-area and barcode lines (preview
/// only, never in the exported file).
pub fn build(
    spec: &CoverSpec,
    inputs: &PrintInputs,
    art: &CoverArt,
    guides: bool,
) -> Result<Built, String> {
    let settings = &inputs.edition.settings.cover;
    let defaults = CoverSettings::default();
    let mut files: Vec<(&str, Vec<u8>)> = Vec::new();
    let mut name = |art: &Option<Art>, stem: &'static str| -> Option<String> {
        let a = art.as_ref()?;
        let file: &'static str = match (stem, a.info.extension) {
            ("front", "png") => "front.png",
            ("front", _) => "front.jpg",
            ("back", "png") => "back.png",
            ("back", _) => "back.jpg",
            ("logo", "png") => "logo.png",
            ("logo", _) => "logo.jpg",
            ("photo", "png") => "photo.png",
            (_, _) => "photo.jpg",
        };
        files.push((file, a.bytes.clone()));
        Some(file.to_string())
    };
    let cover = TemplateCover {
        background: colour_or_default(&settings.background, defaults.background),
        text_colour: colour_or_default(&settings.text_colour, defaults.text_colour),
        heading_font: inputs.preset.heading_font.clone(),
        body_font: inputs.preset.body_font.clone(),
        blurb: paragraphs(&settings.blurb),
        spine_text: settings.spine_text,
        spine_title: settings
            .spine_title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| spec.title.clone()),
        spine_author: settings
            .spine_author
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| spec.author.clone()),
        front: name(&art.front, "front"),
        back: name(&art.back, "back"),
        logo: name(&art.logo, "logo"),
        photo: name(&art.photo, "photo"),
    };
    let data = serde_json::to_vec(&TemplateData {
        spec,
        cover,
        guides,
    })
    .map_err(|e| e.to_string())?;
    let compiled = compile_with_files(TEMPLATE, data, files)?;
    if let Some(w) = compiled.warnings.first() {
        return Err(format!("The cover couldn't be drawn: {w}"));
    }
    let mut issues = Vec::new();
    if let Some(needed) = overflow(&compiled) {
        issues.push(issue(
            Severity::Error,
            format!(
                "The back cover text doesn't fit above the barcode: it needs {needed:.2} in of height. Shorten it."
            ),
        ));
    }
    Ok(Built { compiled, issues })
}

/// The height the blurb needed, when it didn't fit.
fn overflow(compiled: &Compiled) -> Option<f64> {
    let introspector = compiled.document.introspector();
    let label = Label::new(PicoStr::intern("overflow"))?;
    introspector
        .query(&Selector::Label(label))
        .iter()
        .find_map(|c| match &c.to_packed::<MetadataElem>()?.value {
            Value::Float(f) => Some(*f),
            _ => None,
        })
}

/// The cover as a PDF.
pub fn to_pdf(built: &Built, timestamp: Datetime) -> Result<Vec<u8>, String> {
    let options = typst_pdf::PdfOptions {
        timestamp: Some(typst_pdf::Timestamp::new_utc(timestamp)),
        ..Default::default()
    };
    typst_pdf::pdf(&built.compiled.document, &options).map_err(|errors| {
        format!(
            "Cover export failed: {}",
            errors
                .iter()
                .map(|e| e.message.to_string())
                .collect::<Vec<_>>()
                .join("; ")
        )
    })
}

/// The cover preview the workspace shows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverPreview {
    pub data_url: String,
    pub width_px: u32,
    pub height_px: u32,
    pub spec: CoverSpec,
    /// Cover preflight, errors first.
    pub preflight: Vec<Issue>,
}

/// Errors first, then warnings, each in the order found.
pub fn sort_issues(mut issues: Vec<Issue>) -> Vec<Issue> {
    issues.sort_by_key(|i| i.severity != Severity::Error);
    issues
}

/// Draw the cover with guides and render it to a PNG about `width_px` wide.
pub fn preview(
    spec: &CoverSpec,
    inputs: &PrintInputs,
    width_px: u32,
) -> Result<CoverPreview, String> {
    let art = read_for(inputs);
    let mut preflight = check(spec, &inputs.edition.settings.cover, &art);
    let built = build(spec, inputs, &art, true)?;
    preflight.extend(built.issues.iter().cloned());
    let pixels_per_pt = width_px.max(200) as f32 / (spec.full_width_in * 72.0);
    let page = super::print_pdf::render_pngs(&built.compiled.document, &[1], pixels_per_pt)?
        .into_iter()
        .next()
        .ok_or_else(|| "The cover preview came out empty.".to_string())?;
    Ok(CoverPreview {
        data_url: page.data_url,
        width_px: page.width_px,
        height_px: page.height_px,
        spec: spec.clone(),
        preflight: sort_issues(preflight),
    })
}

/// What `export_cover` wrote.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverReport {
    pub path: String,
    pub spec: CoverSpec,
    /// Warnings (errors stop the export).
    pub preflight: Vec<Issue>,
}

/// Check, draw and write the cover to `path` (`.pdf` added if missing).
/// `interior_errors` is the interior's preflight error count: the page
/// count, and so the spine, can still move while it's above zero.
pub fn write(
    spec: &CoverSpec,
    inputs: &PrintInputs,
    interior_errors: usize,
    path: &str,
    timestamp: Datetime,
) -> Result<CoverReport, String> {
    let art = read_for(inputs);
    let mut issues = check(spec, &inputs.edition.settings.cover, &art);
    let built = if super::preflight::error_count(&issues) == 0 {
        let built = build(spec, inputs, &art, false)?;
        issues.extend(built.issues.iter().cloned());
        Some(built)
    } else {
        None
    };
    if let Some(message) = super::preflight::blocking_message(&issues) {
        return Err(message);
    }
    let built = built.expect("built when there are no errors");
    if interior_errors > 0 {
        issues.push(issue(
            Severity::Warning,
            format!(
                "The interior still has {interior_errors} preflight {}, so its page count and the spine width may change. Export the cover again once they're fixed.",
                if interior_errors == 1 { "error" } else { "errors" }
            ),
        ));
    }
    let pdf_path = std::path::Path::new(path).with_extension("pdf");
    std::fs::write(&pdf_path, to_pdf(&built, timestamp)?)
        .map_err(|e| format!("Couldn't write {}: {e}", pdf_path.display()))?;
    Ok(CoverReport {
        path: pdf_path.display().to_string(),
        spec: spec.clone(),
        preflight: sort_issues(issues),
    })
}

/// Whether an edition has asked for a cover (has front art chosen).
pub fn wanted(settings: &CoverSettings) -> bool {
    has_path(settings.front_image_path.as_deref())
}

/// Whether Export all makes this edition's cover: it has front art chosen,
/// or the manuscript opens with a cover picture.
pub fn wanted_for(inputs: &PrintInputs) -> bool {
    wanted(&inputs.edition.settings.cover) || manuscript_cover(inputs).is_some()
}

#[cfg(test)]
#[path = "cover_build_tests.rs"]
mod tests;
