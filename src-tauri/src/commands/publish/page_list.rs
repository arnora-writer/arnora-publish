//! Print page numbers in an EPUB (`page-list`).
//!
//! The ebook names a print edition of the same book. That edition is laid out
//! with page markers on (`page_marks` in `book.typ`): every top-level block of
//! every chapter, and every part page, reports the page it starts on and the
//! folio printed there. Both editions read the same parts and chapters from
//! the Book IR, so a block is the same block in both, found by chapter number
//! and block index (a part by its number).
//!
//! Each printed folio gets one invisible page-break marker in the EPUB,
//! before the first block that starts on that page or later. A page that
//! begins in the middle of a paragraph is marked at the next paragraph, so
//! the numbers are accurate to the paragraph, as most retail EPUBs are.

use super::print_layout::PrintInputs;
use super::print_pdf::{lay_out, Layout};
use super::platform::platform_for;
use std::collections::HashMap;
use typst::foundations::{Label, Selector, Value};
use typst::introspection::{Introspector, MetadataElem};
use typst::utils::PicoStr;

/// What a page marker sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Anchor {
    /// A part page; 1 for the book's first part.
    Part(usize),
    /// A chapter's top-level block: chapter (1 for the first), block index.
    Block(usize, usize),
}

/// Where a part page or chapter block starts in print.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageMark {
    pub anchor: Anchor,
    /// The folio printed on that page.
    pub folio: i64,
}

/// One page-break marker for the EPUB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageBreak {
    /// Unique in the book, also when folios restart.
    pub id: String,
    /// The printed page number.
    pub label: String,
}

/// Page breaks keyed by anchor: the markers go before that block, or at the
/// top of that part page.
pub type PageBreaks = HashMap<Anchor, Vec<PageBreak>>;

/// The page markers in a layout made with `page_marks` on, in book order.
pub fn page_marks(layout: &Layout) -> Vec<PageMark> {
    let introspector = layout.document.introspector();
    let Some(label) = Label::new(PicoStr::intern("pg")) else {
        return Vec::new();
    };
    let int = |info: &typst::foundations::Dict, key: &str| match info.get(key) {
        Ok(Value::Int(n)) => Some(*n),
        _ => None,
    };
    introspector
        .query(&Selector::Label(label))
        .iter()
        .filter_map(|content| {
            let Value::Dict(info) = &content.to_packed::<MetadataElem>()?.value else {
                return None;
            };
            let num = |key: &str| usize::try_from(int(&info, key)?).ok();
            let anchor = match num("part") {
                Some(part) => Anchor::Part(part),
                None => Anchor::Block(num("c")?, num("b")?),
            };
            Some(PageMark {
                anchor,
                folio: int(&info, "n")?,
            })
        })
        .collect()
}

/// Lay out a print edition with page markers on and read them.
pub fn print_page_marks(inputs: &PrintInputs) -> Result<Vec<PageMark>, String> {
    let platform = platform_for(inputs.edition.kind)
        .ok_or_else(|| "Print page numbers come from a print edition.".to_string())?;
    let mut doc = super::print_layout::build_print_doc(inputs, platform.blank_last_page);
    doc.settings.page_marks = true;
    let layout = lay_out(doc, platform, inputs.edition.settings.custom_margins_in)?;
    Ok(page_marks(&layout))
}

/// Turn page marks into page breaks. Every folio from the first chapter's
/// first page to the last block's page is listed once, in order; a folio
/// with no block starting on it (a blank page, or one inside a long
/// paragraph) shares the next block's place. A folio that goes backwards
/// (numbering restarted) starts the count again from there.
pub fn page_breaks(marks: &[PageMark]) -> PageBreaks {
    let mut out = PageBreaks::new();
    let mut next: Option<i64> = None;
    let mut count = 0usize;
    for mark in marks {
        let start = match next {
            Some(n) if mark.folio >= n - 1 => n,
            // First mark, or the numbering restarted.
            _ => mark.folio,
        };
        if mark.folio < start {
            continue;
        }
        let entry = out.entry(mark.anchor).or_default();
        for folio in start..=mark.folio {
            count += 1;
            entry.push(PageBreak {
                id: format!("page-{count}"),
                label: folio.to_string(),
            });
        }
        next = Some(mark.folio + 1);
    }
    out.retain(|_, v| !v.is_empty());
    out
}

/// The marker written before a block.
pub fn marker_html(b: &PageBreak) -> String {
    format!(
        "<span epub:type=\"pagebreak\" role=\"doc-pagebreak\" id=\"{}\" aria-label=\"{}\"></span>\n",
        b.id, b.label
    )
}

#[cfg(test)]
#[path = "page_list_tests.rs"]
mod tests;
