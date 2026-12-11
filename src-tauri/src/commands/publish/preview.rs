//! Live print preview for the Publish workspace.
//!
//! A full layout takes a second or more for a long book, and the workspace
//! asks for pages a few at a time as the writer scrolls. The last layout is
//! kept, keyed by a hash of everything that goes into it, so asking for more
//! pages of an unchanged edition only renders PNGs.

use super::cover_spec::{self, CoverSpec};
use super::platform::platform_for;
use super::preflight::Issue;
use super::print_layout::{build_print_doc, PrintInputs};
use super::print_pdf::{lay_out, preflight_for, render_pngs, Layout, PreviewPage};
use crate::db::publish::MarginsIn;
use serde::Serialize;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

/// The layout facts the workspace shows next to the pages.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintPreview {
    pub page_count: usize,
    pub trim_width_in: f32,
    pub trim_height_in: f32,
    pub bleed: bool,
    pub margins_in: MarginsIn,
    pub passes: usize,
    /// Preflight errors and warnings, errors first.
    pub preflight: Vec<Issue>,
    /// The full-wrap cover this page count needs.
    pub cover: CoverSpec,
    /// The pages asked for that exist, in the order asked.
    pub pages: Vec<PreviewPage>,
}

/// One cached layout: the key it was built from and the result.
type Cached = Option<(u64, Arc<Layout>)>;

/// The most recent layout. One entry is enough: the workspace previews one
/// edition at a time.
static LAST: Mutex<Cached> = Mutex::new(None);

/// A key for everything that changes the laid-out pages: the Typst input
/// document, the platform and any custom margins.
pub fn layout_key(inputs: &PrintInputs) -> Result<u64, String> {
    let platform = platform_for(inputs.edition.kind)
        .ok_or_else(|| "Print previews are only for print editions.".to_string())?;
    let doc = build_print_doc(inputs, platform.blank_last_page);
    let json = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
    let mut hasher = DefaultHasher::new();
    json.hash(&mut hasher);
    platform.name.hash(&mut hasher);
    format!("{:?}", inputs.edition.settings.custom_margins_in).hash(&mut hasher);
    Ok(hasher.finish())
}

/// The layout for `inputs`, reusing the cached one when nothing changed.
fn cached_layout(cache: &Mutex<Cached>, inputs: &PrintInputs) -> Result<Arc<Layout>, String> {
    let key = layout_key(inputs)?;
    if let Some((cached_key, layout)) = cache.lock().map_err(|e| e.to_string())?.as_ref() {
        if *cached_key == key {
            return Ok(Arc::clone(layout));
        }
    }
    let platform = platform_for(inputs.edition.kind)
        .ok_or_else(|| "Print previews are only for print editions.".to_string())?;
    let doc = build_print_doc(inputs, platform.blank_last_page);
    let layout = Arc::new(lay_out(
        doc,
        platform,
        inputs.edition.settings.custom_margins_in,
    )?);
    *cache.lock().map_err(|e| e.to_string())? = Some((key, Arc::clone(&layout)));
    Ok(layout)
}

fn summarize(
    layout: &Layout,
    inputs: &PrintInputs,
    pages: Vec<PreviewPage>,
) -> Result<PrintPreview, String> {
    let s = &layout.doc.settings;
    Ok(PrintPreview {
        page_count: layout.page_count,
        trim_width_in: s.trim_width_in,
        trim_height_in: s.trim_height_in,
        bleed: s.bleed,
        margins_in: s.margins_in,
        passes: layout.passes,
        preflight: preflight_for(layout, inputs)?,
        cover: cover_spec::for_layout(layout, inputs)?,
        pages,
    })
}

/// Preview with an explicit cache, so tests don't share the global one.
pub fn preview_with(
    cache: &Mutex<Cached>,
    inputs: &PrintInputs,
    pages: &[usize],
    pixels_per_pt: f32,
) -> Result<PrintPreview, String> {
    let layout = cached_layout(cache, inputs)?;
    let rendered = if pages.is_empty() {
        Vec::new()
    } else {
        render_pngs(&layout.document, pages, pixels_per_pt)?
    };
    summarize(&layout, inputs, rendered)
}

/// The cover spec and the interior's preflight error count for an edition,
/// reusing the preview's layout when nothing changed (the cover builder).
pub fn cover_facts(inputs: &PrintInputs) -> Result<(CoverSpec, usize), String> {
    let layout = cached_layout(&LAST, inputs)?;
    let errors = super::preflight::error_count(&preflight_for(&layout, inputs)?);
    Ok((cover_spec::for_layout(&layout, inputs)?, errors))
}

/// Lay out (or reuse) an edition and render the 1-based `pages` asked for.
/// No pages asked for returns just the layout facts.
pub fn preview(
    inputs: &PrintInputs,
    pages: &[usize],
    pixels_per_pt: f32,
) -> Result<PrintPreview, String> {
    preview_with(&LAST, inputs, pages, pixels_per_pt)
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;
