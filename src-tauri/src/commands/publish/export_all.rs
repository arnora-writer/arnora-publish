//! Export all: every edition of the open book into one folder, in one go.
//!
//! A print edition writes its PDF and its cover-spec sheet (PDF template and
//! Markdown); an ebook edition writes its EPUB and runs EPUBCheck when it is
//! installed. Each edition is exported on its own, so one with preflight
//! errors is reported and the rest still export. Files with the same names
//! are replaced, as a re-export expects.

use super::{build_epub_package, epub, epub_preflight, epubcheck, preflight, print_pdf};
use super::{print_layout::PrintInputs, validate_into, write_cover_spec, EpubReport};
use crate::db::publish::{self as pdb, Edition, EditionKind};
use rusqlite::Connection;
use serde::Serialize;
use std::path::Path;

/// One edition's result.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditionExport {
    pub edition_id: String,
    pub name: String,
    pub kind: EditionKind,
    /// The files written, full paths.
    pub files: Vec<String>,
    /// Why nothing (or not everything) was written.
    pub error: Option<String>,
    /// Preflight and package warnings.
    pub warnings: usize,
    /// EPUBCheck's verdict for an EPUB: `None` when it didn't run.
    pub epubcheck_passed: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportAllReport {
    pub folder: String,
    pub editions: Vec<EditionExport>,
    /// Shown once, when EPUBCheck isn't installed and an EPUB was written.
    pub epubcheck_hint: Option<String>,
}

/// What an export needs from the book, gathered while the book is locked.
pub struct Job {
    pub edition: Edition,
    pub inputs: Result<PrintInputs, String>,
}

/// "Title - Edition name", safe as a file name on every system. Matches the
/// name the workspace suggests for a single export.
pub fn file_stem(book_title: &str, edition: &Edition) -> String {
    let clean = |s: &str| {
        s.chars()
            .filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
            .filter(|c| !c.is_control())
            .collect::<String>()
            .trim()
            .to_string()
    };
    let title = edition
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .unwrap_or(book_title);
    let title = clean(title);
    let title = if title.is_empty() {
        "Book".into()
    } else {
        title
    };
    let name = clean(&edition.name);
    if name.is_empty() {
        title
    } else {
        format!("{title} - {name}")
    }
}

/// Gather every edition's inputs from the open book.
pub fn gather(conn: &Connection, book_id: &uuid::Uuid, year: i32) -> Result<Vec<Job>, String> {
    let editions = pdb::get_editions(conn, book_id).map_err(|e| e.to_string())?;
    Ok(editions
        .into_iter()
        .map(|edition| {
            let inputs = if edition.kind.is_print() {
                print_pdf::gather_inputs(conn, &edition.id, year)
            } else {
                epub::gather_inputs(conn, &edition.id, year)
            };
            Job { edition, inputs }
        })
        .collect())
}

/// Write every job into `folder`. `modified` is the EPUB's modified date and
/// `timestamp` the PDFs'.
pub fn run(
    jobs: Vec<Job>,
    book_title: &str,
    folder: &Path,
    timestamp: typst::foundations::Datetime,
    modified: &str,
    epubcheck_tool: Option<epubcheck::Tool>,
) -> Result<ExportAllReport, String> {
    if !folder.is_dir() {
        return Err(format!("{} isn't a folder.", folder.display()));
    }
    let mut report = ExportAllReport {
        folder: folder.display().to_string(),
        editions: Vec::new(),
        epubcheck_hint: None,
    };
    let mut used = std::collections::HashSet::new();
    for job in jobs {
        let mut stem = file_stem(book_title, &job.edition);
        // Two editions with the same name and title still get their own files.
        let mut n = 2;
        let base = stem.clone();
        while !used.insert(stem.to_lowercase()) {
            stem = format!("{base} ({n})");
            n += 1;
        }
        let mut out = EditionExport {
            edition_id: job.edition.id.to_string(),
            name: job.edition.name.clone(),
            kind: job.edition.kind,
            files: Vec::new(),
            error: None,
            warnings: 0,
            epubcheck_passed: None,
        };
        match job.inputs {
            Err(e) => out.error = Some(e),
            Ok(inputs) if job.edition.kind.is_print() => {
                export_print(&inputs, folder, &stem, timestamp, &mut out)
            }
            Ok(inputs) => {
                let hint = export_ebook(
                    &inputs,
                    folder,
                    &stem,
                    modified,
                    epubcheck_tool.clone(),
                    &mut out,
                );
                if hint.is_some() {
                    report.epubcheck_hint = hint;
                }
            }
        }
        report.editions.push(out);
    }
    Ok(report)
}

fn path_in(folder: &Path, stem: &str, suffix: &str) -> String {
    folder.join(format!("{stem}{suffix}")).display().to_string()
}

fn export_print(
    inputs: &PrintInputs,
    folder: &Path,
    stem: &str,
    timestamp: typst::foundations::Datetime,
    out: &mut EditionExport,
) {
    let pdf = path_in(folder, stem, ".pdf");
    match print_pdf::write_print_pdf(inputs, &pdf, timestamp) {
        Ok(r) => {
            out.warnings = r.preflight.len();
            out.files.push(r.path);
        }
        Err(e) => {
            out.error = Some(e);
            return;
        }
    }
    match write_cover_spec(
        inputs,
        &path_in(folder, stem, " - Cover spec.pdf"),
        timestamp,
    ) {
        Ok(r) => out.files.extend([r.pdf_path, r.markdown_path]),
        Err(e) => out.error = Some(format!("The cover spec wasn't written: {e}")),
    }
}

/// Returns EPUBCheck's install tip when it isn't installed.
fn export_ebook(
    inputs: &PrintInputs,
    folder: &Path,
    stem: &str,
    modified: &str,
    tool: Option<epubcheck::Tool>,
    out: &mut EditionExport,
) -> Option<String> {
    let pkg = match build_epub_package(inputs, modified) {
        Ok(pkg) => pkg,
        Err(e) => {
            out.error = Some(e);
            return None;
        }
    };
    let issues = epub_preflight(inputs, &pkg);
    if let Some(message) = preflight::blocking_message(&issues) {
        out.error = Some(message);
        return None;
    }
    let path = path_in(folder, stem, ".epub");
    if let Err(e) = epub::write_epub(&pkg, &path) {
        out.error = Some(e);
        return None;
    }
    let mut report = EpubReport {
        path,
        document_count: pkg.docs.len(),
        warnings: pkg.warnings,
        epubcheck: None,
        epubcheck_hint: None,
    };
    validate_into(&mut report, tool);
    out.files.push(report.path);
    out.warnings = report.warnings.len();
    out.epubcheck_passed = report.epubcheck.as_ref().map(|r| r.passed());
    report.epubcheck_hint
}

#[cfg(test)]
#[path = "export_all_tests.rs"]
mod tests;
