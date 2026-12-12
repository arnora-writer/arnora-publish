//! Manuscript readers. `.docx` (Word, Google Docs downloads) and Markdown share
//! one reader in `docx`; Scrivener 3 projects are read by `scrivener`. All of
//! them return the same [`docx::ParsedDocx`], so the rest of the app doesn't
//! care where a book came from.

pub mod docx;
pub mod matter;
pub mod scrivener;

use std::path::Path;

use sha2::{Digest, Sha256};

use docx::{DocxOptions, DocxPreview, ParsedDocx};

/// Read any supported manuscript: an EPUB, a Scrivener project (`.scriv`, or the
/// `.scrivx` inside one), Markdown (`.md`, `.markdown`, `.txt`) or Word.
/// `options` apply to Word and Markdown; Scrivener follows its binder.
pub fn parse_manuscript(path: &Path, options: Option<&DocxOptions>) -> Result<ParsedDocx, String> {
    if scrivener::is_scrivener(path) {
        return scrivener::parse_scrivener(path).map_err(|e| e.to_string());
    }
    docx::parse_manuscript(path, options).map_err(|e| e.to_string())
}

/// What importing `path` with `options` would create.
pub fn preview_manuscript(
    path: &Path,
    options: Option<&DocxOptions>,
) -> Result<DocxPreview, String> {
    parse_manuscript(path, options).map(|parsed| parsed.preview)
}

/// SHA-256 of a manuscript's content, hex encoded. For a Scrivener project it
/// covers the binder and the documents' text, not Scrivener's own settings.
pub fn source_hash(path: &Path) -> Result<String, String> {
    if scrivener::is_scrivener(path) {
        return scrivener::bundle_hash(path).map_err(|e| e.to_string());
    }
    let bytes =
        std::fs::read(path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
    Ok(Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}
