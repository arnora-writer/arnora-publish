//! Front and back matter found in a manuscript: title page, copyright,
//! dedication, epigraph, contents, "Also by", acknowledgements, about the
//! author, newsletter and similar pages.
//!
//! Every importer cuts a manuscript into headed sections; this module guesses
//! which of them are matter pages rather than chapters, from the heading text
//! first and the text itself second. It knows nothing about any one file
//! format, so the Word, Markdown and EPUB readers share it. Plain rules, no
//! network, and the import preview lets the writer correct every guess.

use serde::{Deserialize, Serialize};

use crate::db::publish::MatterKind;

/// What one headed section of a manuscript becomes in the book.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SectionRole {
    Chapter,
    /// Left out of the book.
    Skip,
    /// Arnora Publish builds the title page; the section's text names the
    /// book and its author.
    TitlePage,
    HalfTitle,
    Copyright,
    Dedication,
    Epigraph,
    /// Arnora Publish builds the contents from the chapters.
    Contents,
    AlsoBy,
    AlsoInSeries,
    Acknowledgments,
    AboutAuthor,
    Newsletter,
    /// Any other page that isn't a chapter (an author's note, a glossary,
    /// a cast of characters): a custom matter page with the section's title.
    OtherPage,
}

impl SectionRole {
    /// The matter page this role makes, or `None` for a chapter or a
    /// section left out.
    pub fn matter_kind(self) -> Option<MatterKind> {
        Some(match self {
            SectionRole::Chapter | SectionRole::Skip => return None,
            SectionRole::TitlePage => MatterKind::Title,
            SectionRole::HalfTitle => MatterKind::HalfTitle,
            SectionRole::Copyright => MatterKind::Copyright,
            SectionRole::Dedication => MatterKind::Dedication,
            SectionRole::Epigraph => MatterKind::Epigraph,
            SectionRole::Contents => MatterKind::Contents,
            SectionRole::AlsoBy => MatterKind::AlsoBy,
            SectionRole::AlsoInSeries => MatterKind::AlsoInSeries,
            SectionRole::Acknowledgments => MatterKind::Acknowledgments,
            SectionRole::AboutAuthor => MatterKind::AboutAuthor,
            SectionRole::Newsletter => MatterKind::Newsletter,
            SectionRole::OtherPage => MatterKind::Custom,
        })
    }

    /// True for pages Arnora Publish builds itself, so the manuscript's own
    /// text for them isn't kept (the title page and the contents).
    pub fn is_generated(self) -> bool {
        matches!(
            self,
            SectionRole::TitlePage | SectionRole::HalfTitle | SectionRole::Contents
        )
    }
}

/// Where a section sits relative to the story's chapters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Before the first chapter.
    Before,
    /// Between chapters: only a heading that clearly names a matter page
    /// moves it out of the story.
    Within,
    /// After the last chapter.
    After,
}

/// One headed section as an importer found it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionText {
    pub heading: String,
    /// Plain text of each paragraph, empty ones left out.
    pub paragraphs: Vec<String>,
}

impl SectionText {
    pub fn words(&self) -> usize {
        self.paragraphs
            .iter()
            .map(|p| p.split_whitespace().count())
            .sum()
    }
}

/// Lowercase, straight apostrophes, single spaces, no trailing punctuation.
fn normalise(text: &str) -> String {
    let lower = text
        .trim()
        .to_lowercase()
        .replace(['\u{2019}', '\u{2018}', '`'], "'");
    let words: Vec<&str> = lower.split_whitespace().collect();
    words
        .join(" ")
        .trim_matches(|c: char| c.is_ascii_punctuation() && c != '\'')
        .trim()
        .to_string()
}

/// "Chapter 3", "Prologue", "Part Two", "12": headings that are story, never
/// matter.
fn story_heading(heading: &str) -> bool {
    let h = normalise(heading);
    if !h.is_empty() && h.len() <= 3 && h.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let first = h
        .split(|c: char| c.is_whitespace() || c == ':' || c == '.')
        .next()
        .unwrap_or("");
    matches!(
        first,
        "chapter" | "prologue" | "epilogue" | "interlude" | "part" | "book" | "act"
    )
}

/// The role a heading names outright, such as "Dedication" or "About the
/// Author". `None` when the heading could be a chapter title.
pub fn role_from_heading(heading: &str) -> Option<SectionRole> {
    let h = normalise(heading);
    if h.is_empty() || story_heading(heading) {
        return None;
    }
    let exact: &[(&[&str], SectionRole)] = &[
        (&["title page", "title"], SectionRole::TitlePage),
        (
            &[
                "half title",
                "half-title",
                "half title page",
                "half-title page",
            ],
            SectionRole::HalfTitle,
        ),
        (
            &[
                "copyright",
                "copyright page",
                "copyrights",
                "copyright notice",
                "legal notice",
                "legal",
            ],
            SectionRole::Copyright,
        ),
        (&["dedication", "dedications"], SectionRole::Dedication),
        (&["epigraph", "epigraphs"], SectionRole::Epigraph),
        (
            &["contents", "table of contents", "toc"],
            SectionRole::Contents,
        ),
        (
            &[
                "acknowledgments",
                "acknowledgements",
                "acknowledgment",
                "acknowledgement",
            ],
            SectionRole::Acknowledgments,
        ),
        (
            &[
                "about the author",
                "about the authors",
                "meet the author",
                "author bio",
                "about me",
            ],
            SectionRole::AboutAuthor,
        ),
        (
            &[
                "author's note",
                "authors note",
                "author note",
                "a note from the author",
                "note from the author",
                "glossary",
                "cast of characters",
                "dramatis personae",
                "pronunciation guide",
                "map",
                "maps",
                "content warning",
                "content warnings",
                "content note",
                "content notes",
                "trigger warnings",
            ],
            SectionRole::OtherPage,
        ),
    ];
    for (names, role) in exact {
        if names.contains(&h.as_str()) {
            return Some(*role);
        }
    }
    let prefixes: &[(&[&str], SectionRole)] = &[
        (
            &[
                "also in the ",
                "also in this series",
                "books in this series",
                "books in the ",
                "more in the ",
                "the series",
                "in this series",
                "other books in the ",
            ],
            SectionRole::AlsoInSeries,
        ),
        (
            &[
                "also by ",
                "also available",
                "other books by ",
                "more books by ",
                "books by ",
                "other titles by ",
                "other works by ",
                "by the same author",
                "more from ",
                "also from ",
            ],
            SectionRole::AlsoBy,
        ),
        (
            &[
                "join ",
                "sign up",
                "get your free",
                "free book",
                "free story",
                "want more",
                "stay in touch",
                "keep in touch",
            ],
            SectionRole::Newsletter,
        ),
    ];
    for (starts, role) in prefixes {
        if starts.iter().any(|s| h.starts_with(s)) {
            return Some(*role);
        }
    }
    if h.contains("newsletter") || h.contains("mailing list") || h.contains("reader list") {
        return Some(SectionRole::Newsletter);
    }
    if h.starts_with("about ") && h.split_whitespace().count() <= 4 && h.contains("author") {
        return Some(SectionRole::AboutAuthor);
    }
    None
}

fn has_copyright_signal(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains('\u{a9}')
        || lower.contains("(c) ")
        || lower.contains("all rights reserved")
        || lower.contains("isbn")
        || lower.contains("no part of this publication")
        || lower.contains("no part of this book")
}

fn starts_like_dedication(text: &str) -> bool {
    let lower = normalise(text);
    [
        "to ",
        "for ",
        "in memory",
        "in loving memory",
        "dedicated to",
    ]
    .iter()
    .any(|s| lower.starts_with(s))
}

fn attribution_line(text: &str) -> bool {
    let t = text.trim_start();
    t.starts_with(['\u{2014}', '\u{2013}', '~']) || t.starts_with("- ") || t.starts_with("--")
}

/// The role a section's text suggests when its heading doesn't say.
/// Only sections outside the story are read this way.
pub fn role_from_text(section: &SectionText, place: Place) -> Option<SectionRole> {
    if place == Place::Within {
        return None;
    }
    let words = section.words();
    let all = section.paragraphs.join("\n");
    if words <= 600 && has_copyright_signal(&all) {
        return Some(SectionRole::Copyright);
    }
    if place != Place::Before {
        let lower = all.to_lowercase();
        if words <= 250 && (lower.contains("newsletter") || lower.contains("mailing list")) {
            return Some(SectionRole::Newsletter);
        }
        return None;
    }
    let first = section.paragraphs.first().map(String::as_str).unwrap_or("");
    if words <= 60 && section.paragraphs.len() <= 3 && starts_like_dedication(first) {
        return Some(SectionRole::Dedication);
    }
    if words <= 150
        && section.paragraphs.len() >= 2
        && section
            .paragraphs
            .last()
            .is_some_and(|p| attribution_line(p))
    {
        return Some(SectionRole::Epigraph);
    }
    None
}

/// A section a story chapter surely is: a "Chapter 3" or "Prologue"
/// heading, or long enough that it can't be a matter page.
fn surely_story(section: &SectionText) -> bool {
    story_heading(&section.heading) || section.words() >= 800
}

/// Guess what each section is. `known_title` is the book's title when the
/// file already names it (a Title style, YAML front matter); a section headed
/// with it, before the story, is the title page.
pub fn guess_roles(sections: &[SectionText], known_title: Option<&str>) -> Vec<SectionRole> {
    let by_heading: Vec<Option<SectionRole>> = sections
        .iter()
        .map(|s| role_from_heading(&s.heading))
        .collect();
    // The story runs from the first section that is surely a chapter to the
    // last one. Without any, from the first section no heading claims.
    let sure: Vec<usize> = (0..sections.len())
        .filter(|&i| by_heading[i].is_none() && surely_story(&sections[i]))
        .collect();
    let unclaimed: Vec<usize> = (0..sections.len())
        .filter(|&i| by_heading[i].is_none())
        .collect();
    let (start, end) = match (sure.first(), sure.last()) {
        (Some(&a), Some(&b)) => (a, b),
        _ => match (unclaimed.first(), unclaimed.last()) {
            (Some(&a), Some(&b)) => (a, b),
            _ => (sections.len(), sections.len()),
        },
    };
    let known = known_title.map(normalise).filter(|t| !t.is_empty());
    sections
        .iter()
        .enumerate()
        .map(|(i, section)| {
            if let Some(role) = by_heading[i] {
                return role;
            }
            let place = if i < start {
                Place::Before
            } else if i > end {
                Place::After
            } else {
                Place::Within
            };
            if place == Place::Before {
                let heading = normalise(&section.heading);
                let named = known.as_deref().is_some_and(|t| heading == t);
                let short = section.words() <= 60 && section.paragraphs.len() <= 6;
                if named
                    || (i == 0 && short && !has_copyright_signal(&section.paragraphs.join("\n")))
                {
                    return SectionRole::TitlePage;
                }
            }
            role_from_text(section, place).unwrap_or(SectionRole::Chapter)
        })
        .collect()
}

/// What a title page says about the book.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TitlePage {
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub author: Option<String>,
}

fn looks_like_name(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    (1..=5).contains(&words.len())
        && !text.chars().any(|c| c.is_ascii_digit())
        && words
            .iter()
            .all(|w| w.chars().next().is_some_and(|c| !c.is_lowercase()) || w.len() <= 3)
}

fn imprint_word(text: &str) -> bool {
    let lower = normalise(text);
    [
        "press",
        "books",
        "publishing",
        "publishers",
        "publications",
        "media",
        "house",
        "editions",
        "imprint",
        "ltd",
        "llc",
        "inc",
    ]
    .iter()
    .any(|w| lower.split_whitespace().any(|x| x == *w))
}

/// Read the title, subtitle and author from a title page section: the heading
/// is the title, a "by …" line or the first name-like line is the author, and
/// a short line before it is the subtitle. Imprint lines ("… Press") are
/// passed over.
pub fn read_title_page(section: &SectionText) -> TitlePage {
    let title = Some(section.heading.trim().to_string())
        .filter(|t| !t.is_empty() && !matches!(normalise(t).as_str(), "title page" | "title"));
    let mut page = TitlePage {
        title,
        ..TitlePage::default()
    };
    let lines: Vec<&str> = section
        .paragraphs
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !imprint_word(l))
        .collect();
    let by = lines
        .iter()
        .position(|l| l.len() > 3 && l.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("by ")));
    let author_at = by.or_else(|| lines.iter().rposition(|l| looks_like_name(l)));
    if let Some(at) = author_at {
        let line = lines[at];
        let name = if by == Some(at) {
            line[3..].trim()
        } else {
            line
        };
        page.author = Some(name.to_string()).filter(|n| !n.is_empty());
        if at > 0 {
            page.subtitle = Some(lines[0].to_string());
        }
    } else if let Some(first) = lines.first() {
        page.subtitle = Some(first.to_string());
    }
    page
}

#[cfg(test)]
#[path = "matter_tests.rs"]
mod tests;
