//! Word `.docx` importer. Reads Word files and Google Docs
//! downloads (File → Download → Microsoft Word) on the writer's machine, with
//! no network and no Google API.
//!
//! Headings map to parts, chapters and scene titles; scene-break lines map to
//! scene splits; italic, bold, underline, strikethrough and small caps carry
//! over, and so do images (with alt text and captions) and footnotes and
//! endnotes. Prose is stored as a small HTML subset in each scene, which the
//! Book IR reads for the print PDF and EPUB; images go to the book file's
//! `assets`.
//!
//! [`preview`] reports what an import would create, with the heading-level
//! mapping it chose, so the writer can adjust [`DocxOptions`] before
//! [`parse_docx`] builds the book.
mod epub;
mod markdown;
mod read;
mod xml;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::db::publish::{MatterItem, MatterKind, Placement};
use crate::db::{BookMeta, Chapter, ImportedImage, Scene, SourceKind};

use super::matter::{self, SectionRole, SectionText};

pub use read::Dropped;
use read::{Marks, ParaKind, Paragraph, Piece};

#[derive(Debug, Error)]
pub enum DocxError {
    #[error("Failed to read file: {0}")]
    Io(#[from] std::io::Error),
    #[error("This file isn't a Word document (.docx). If it's an older .doc file, open it in Word or Google Docs and save it as .docx first.")]
    NotDocx,
    #[error("Couldn't read the Word document: {0}")]
    Archive(String),
    #[error("The Word document is too large to import ({0}).")]
    TooLarge(String),
    #[error("This file isn't an EPUB that can be read: it has no package file inside. Ebooks from a store may be in another format, such as Kindle's AZW or KFX.")]
    NotEpub,
    #[error("This EPUB is copy protected (DRM), so it can't be opened. Use a copy without DRM, such as the EPUB your formatting app exported, or import your original manuscript instead.")]
    Protected,
}

/// What a heading level becomes in the book.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeadingRole {
    /// The book's title: names the book, adds nothing to the manuscript.
    BookTitle,
    Part,
    Chapter,
    /// Starts a new scene with this title.
    Scene,
    /// Kept in the prose as a subheading.
    Text,
}

/// The writer's choices from the mapping preview. Anything left out uses
/// what [`preview`] detected.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DocxOptions {
    /// Role per heading level (0 = Title style, 1–9 = Heading 1–9). Levels
    /// missing here use the detected role.
    pub heading_roles: BTreeMap<u8, HeadingRole>,
    /// Empty lines in a row that count as a scene break: 0 (off), 1, 2 or more.
    pub blank_line_break: u8,
    /// Keep text before the first chapter as a "Front Matter" chapter instead
    /// of skipping it (Arnora Publish builds front matter per edition).
    pub keep_front_matter: bool,
    /// What each headed section becomes, by its heading text: a chapter, a
    /// matter page (title page, dedication, copyright…) or left out.
    /// Sections missing here use the detected role.
    pub section_roles: BTreeMap<String, SectionRole>,
    /// What a picture alone at the very start of the manuscript (before any
    /// text) becomes. An EPUB's own cover image is always the book's cover.
    pub cover_picture: CoverPicture,
}

/// What a picture that opens the manuscript, with no text before it,
/// becomes. Ebooks usually open with the colour cover and then a black and
/// white title page picture, so by default it is the book's title page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverPicture {
    /// The title page: the picture stands in for the generated one.
    #[default]
    TitlePage,
    /// The ebook cover and the print cover's front art, for every edition
    /// that hasn't chosen its own.
    Cover,
    /// A full-page picture in the front matter.
    Page,
    /// Left out.
    Skip,
}

/// The picture found at the start of the manuscript, for the preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundPicture {
    /// Its file name inside the manuscript.
    pub name: String,
    pub width_px: u32,
    pub height_px: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LevelSummary {
    pub level: u8,
    /// "Title", "Heading 2", or "Chapter lines" when found from the text.
    pub label: String,
    pub count: u32,
    pub role: HeadingRole,
    /// Up to three headings at this level, for the writer to recognise.
    pub examples: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChapterSummary {
    pub title: String,
    pub is_part: bool,
    pub scene_count: u32,
    pub word_count: u32,
}

/// One headed section of the manuscript and what it becomes, in the file's
/// order, for the writer to check and correct.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SectionSummary {
    /// The heading as written: the key in [`DocxOptions::section_roles`].
    pub key: String,
    pub title: String,
    pub is_part: bool,
    pub role: SectionRole,
    /// What the import guessed before the writer's choice.
    pub detected: SectionRole,
    pub scene_count: u32,
    pub word_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocxPreview {
    pub book_title: String,
    pub part_count: u32,
    pub chapter_count: u32,
    pub scene_count: u32,
    pub word_count: u32,
    pub levels: Vec<LevelSummary>,
    /// True when the file has no heading styles and chapters were found from
    /// lines like "Chapter 3" or "Prologue".
    pub headings_from_text: bool,
    /// Parts and chapters in order, as they would be created.
    pub chapters: Vec<ChapterSummary>,
    /// Every headed section with its role, matter pages and left-out
    /// sections included.
    pub sections: Vec<SectionSummary>,
    /// Front and back matter pages the import makes.
    pub matter_count: u32,
    /// Text before the first chapter (title page, copyright, dedication).
    pub front_matter_paragraphs: u32,
    pub front_matter_words: u32,
    pub front_matter_kept: bool,
    /// Text between a part heading and its first chapter, which has nowhere
    /// to go and is skipped.
    pub skipped_part_paragraphs: u32,
    /// Places with exactly one empty line, and with two or more, between
    /// paragraphs: a hint for the blank-line scene-break option.
    pub single_blank_runs: u32,
    pub multi_blank_runs: u32,
    pub dropped: Dropped,
    /// Images and notes carried into the book.
    pub image_count: u32,
    pub note_count: u32,
    /// Scrivener only: Draft items left out because "Include in Compile" is
    /// off, by title.
    pub skipped_documents: Vec<String>,
    /// A picture alone at the start of the manuscript, which
    /// [`DocxOptions::cover_picture`] decides about.
    pub cover_picture: Option<FoundPicture>,
    /// The options this preview used, with every detected level filled in.
    pub options: DocxOptions,
}

#[derive(Debug)]
pub struct ParsedDocx {
    pub book: BookMeta,
    pub source_kind: SourceKind,
    pub chapters: Vec<Chapter>,
    pub scenes: Vec<Scene>,
    /// The images the scenes show (`<img src="asset:…">`), each once.
    pub images: Vec<ImportedImage>,
    /// Front and back matter pages found in the manuscript.
    pub matter: Vec<MatterItem>,
    /// The book's cover picture (one of `images`), when the manuscript opens
    /// with one and [`DocxOptions::cover_picture`] keeps it as the cover.
    pub cover: Option<uuid::Uuid>,
    pub preview: DocxPreview,
}

// ============================================================================
// Headings found from text
// ============================================================================

/// "Chapter 3", "CHAPTER THREE: The Mill", "Prologue", or a bare "12" line.
fn chapter_line(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    if lower.is_empty() || lower.chars().count() > 60 {
        return false;
    }
    if !lower.is_empty() && lower.len() <= 3 && lower.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let first = lower
        .split(|c: char| c.is_whitespace() || c == ':' || c == '.')
        .next()
        .unwrap_or("");
    match first {
        "chapter" => lower.split_whitespace().count() >= 2,
        "prologue" | "epilogue" | "interlude" => true,
        _ => false,
    }
}

/// "Part One", "PART II: Winter", "Book 2".
fn part_line(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    let mut words = lower.split_whitespace();
    matches!(words.next(), Some("part" | "book"))
        && words.next().is_some()
        && lower.chars().count() <= 60
}

/// "Chapter 1: The Mill" → "The Mill". The print template already sets the
/// chapter number above the title, so a numbered prefix would print twice.
/// A heading that is only "Chapter 1" stays as it is.
pub(crate) fn chapter_title(heading: &str) -> String {
    let trimmed = heading.trim();
    let mut words = trimmed.splitn(3, char::is_whitespace);
    let (Some(first), Some(number)) = (words.next(), words.next()) else {
        return trimmed.to_string();
    };
    if !first.eq_ignore_ascii_case("chapter") {
        return trimmed.to_string();
    }
    let rest = format!("{number} {}", words.next().unwrap_or(""));
    let Some(split) = rest.find([':', '.', '-', '\u{2013}', '\u{2014}']) else {
        return trimmed.to_string();
    };
    let (num, title) = rest.split_at(split);
    let title = title[title.chars().next().map_or(0, char::len_utf8)..].trim();
    if num.trim().contains(char::is_whitespace) || num.trim().is_empty() || title.is_empty() {
        return trimmed.to_string();
    }
    title.to_string()
}

/// Synthetic levels for headings found from text.
const TEXT_PART_LEVEL: u8 = 1;
const TEXT_CHAPTER_LEVEL: u8 = 2;

/// When the file uses no heading styles at all, promote chapter- and
/// part-looking lines to headings. Returns whether any were found.
fn detect_text_headings(paragraphs: &mut [Paragraph]) -> bool {
    if paragraphs
        .iter()
        .any(|p| matches!(p.kind, ParaKind::Heading(l) if l > 0))
    {
        return false;
    }
    let mut found = false;
    for p in paragraphs.iter_mut() {
        if p.kind != ParaKind::Body {
            continue;
        }
        let text = p.text();
        if part_line(&text) {
            p.kind = ParaKind::Heading(TEXT_PART_LEVEL);
            found = true;
        } else if chapter_line(&text) {
            p.kind = ParaKind::Heading(TEXT_CHAPTER_LEVEL);
            found = true;
        }
    }
    found
}

// ============================================================================
// Heading roles
// ============================================================================

fn detect_roles(paragraphs: &[Paragraph]) -> BTreeMap<u8, HeadingRole> {
    let mut counts: BTreeMap<u8, u32> = BTreeMap::new();
    for p in paragraphs {
        if let ParaKind::Heading(level) = p.kind {
            *counts.entry(level).or_default() += 1;
        }
    }
    let mut roles = BTreeMap::new();
    // One Title is the book's title. Several act as the top heading level.
    let title_count = counts.get(&0).copied().unwrap_or(0);
    let mut levels: Vec<(u8, u32)> = counts.iter().map(|(l, c)| (*l, *c)).collect();
    if title_count == 1 {
        roles.insert(0, HeadingRole::BookTitle);
        levels.retain(|(l, _)| *l != 0);
    }
    let structural = match levels.as_slice() {
        [] => vec![],
        [_] => vec![HeadingRole::Chapter],
        [(_, top), (_, next), ..] if top < next => {
            vec![HeadingRole::Part, HeadingRole::Chapter, HeadingRole::Scene]
        }
        _ => vec![HeadingRole::Chapter, HeadingRole::Scene],
    };
    for (i, (level, _)) in levels.iter().enumerate() {
        roles.insert(
            *level,
            structural.get(i).copied().unwrap_or(HeadingRole::Text),
        );
    }
    roles
}

// ============================================================================
// HTML
// ============================================================================

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// Opening and closing tags for a run's marks, nested in a fixed order.
fn mark_tags(marks: Marks) -> (String, String) {
    let tags: [(bool, &str, &str); 5] = [
        (marks.bold, "<strong>", "</strong>"),
        (marks.italic, "<em>", "</em>"),
        (marks.underline, "<u>", "</u>"),
        (marks.strike, "<s>", "</s>"),
        (
            marks.small_caps,
            "<span style=\"font-variant: small-caps\">",
            "</span>",
        ),
    ];
    let open = tags.iter().filter(|t| t.0).map(|t| t.1).collect();
    let close = tags.iter().rev().filter(|t| t.0).map(|t| t.2).collect();
    (open, close)
}

fn inline_html(pieces: &[Piece]) -> String {
    let mut out = String::new();
    for piece in pieces {
        match piece {
            Piece::Break => out.push_str("<br>"),
            // Figures are their own paragraphs by now (`split_images`).
            Piece::Image(_) => {}
            Piece::Note(paragraphs) => {
                out.push_str("<arnora-note>");
                let parts: Vec<String> = paragraphs.iter().map(|p| inline_html(p)).collect();
                out.push_str(&parts.join("<arnora-np/>"));
                out.push_str("</arnora-note>");
            }
            Piece::Text(text, marks) => {
                let (open, close) = mark_tags(*marks);
                out.push_str(&open);
                out.push_str(&escape(text));
                out.push_str(&close);
            }
        }
    }
    out
}

/// The empty paragraph a blank line between paragraphs leaves in a scene.
static BLANK: Paragraph = Paragraph {
    kind: ParaKind::Blank,
    pieces: Vec::new(),
};

fn figure_html(p: &Paragraph, caption: Option<&Paragraph>) -> String {
    let Some(Piece::Image(image)) = p.pieces.first() else {
        return String::new();
    };
    let width = image
        .width_in
        .map(|w| format!(" data-width-in=\"{w:.2}\""))
        .unwrap_or_default();
    let mut out = format!(
        "<figure><img src=\"asset:{}\" alt=\"{}\"{width}/>",
        image.id,
        escape(&image.alt)
    );
    if let Some(caption) = caption {
        out.push_str(&format!(
            "<figcaption>{}</figcaption>",
            inline_html(&caption.pieces)
        ));
    }
    out.push_str("</figure>");
    out
}

/// The HTML heading tag level for each heading level kept in the prose as a
/// subheading: the highest such level is `h3`, the next `h4`, and so on.
pub(crate) type SubLevels = BTreeMap<u8, u8>;

fn sub_levels(options: &DocxOptions, paragraphs: &[Paragraph]) -> SubLevels {
    let mut levels: Vec<u8> = paragraphs
        .iter()
        .filter_map(|p| match p.kind {
            ParaKind::Heading(l)
                if options
                    .heading_roles
                    .get(&l)
                    .copied()
                    .unwrap_or(HeadingRole::Text)
                    == HeadingRole::Text =>
            {
                Some(l)
            }
            _ => None,
        })
        .collect();
    levels.sort_unstable();
    levels.dedup();
    levels
        .into_iter()
        .enumerate()
        .map(|(i, l)| (l, (3 + i as u8).min(6)))
        .collect()
}

/// Render a scene's paragraphs, grouping list items into lists and quote
/// paragraphs into one blockquote.
fn scene_html(paragraphs: &[&Paragraph], subs: &SubLevels) -> String {
    let mut out = String::new();
    let mut open: Option<&str> = None;
    let mut skip_caption = false;
    for (i, p) in paragraphs.iter().enumerate() {
        if std::mem::take(&mut skip_caption) && p.kind == ParaKind::Caption {
            continue;
        }
        // A blank line inside a list or quote doesn't split it.
        if p.kind == ParaKind::Blank && open.is_some() {
            continue;
        }
        let wanted = match p.kind {
            ParaKind::ListItem { ordered: true } => Some("ol"),
            ParaKind::ListItem { ordered: false } => Some("ul"),
            ParaKind::Quote => Some("blockquote"),
            _ => None,
        };
        if open != wanted {
            if let Some(tag) = open {
                out.push_str(&format!("</{tag}>"));
            }
            if let Some(tag) = wanted {
                out.push_str(&format!("<{tag}>"));
            }
            open = wanted;
        }
        let inner = inline_html(&p.pieces);
        match p.kind {
            ParaKind::ListItem { .. } => out.push_str(&format!("<li><p>{inner}</p></li>")),
            ParaKind::Heading(level) => {
                let h = subs.get(&level).copied().unwrap_or(3);
                out.push_str(&format!("<h{h}>{inner}</h{h}>"))
            }
            ParaKind::Figure => {
                let caption = paragraphs
                    .get(i + 1)
                    .copied()
                    .filter(|n| n.kind == ParaKind::Caption);
                skip_caption = caption.is_some();
                out.push_str(&figure_html(p, caption));
            }
            ParaKind::Blank => out.push_str("<p></p>"),
            _ => out.push_str(&format!("<p>{inner}</p>")),
        }
    }
    if let Some(tag) = open {
        out.push_str(&format!("</{tag}>"));
    }
    out
}

fn words(text: &str) -> u32 {
    text.split_whitespace().count() as u32
}

// ============================================================================
// Outline
// ============================================================================

struct SceneBuild<'a> {
    title: Option<String>,
    paragraphs: Vec<&'a Paragraph>,
}

struct ChapterBuild<'a> {
    /// The heading as written ("Chapter 1: The Mill").
    heading: String,
    title: String,
    is_part: bool,
    scenes: Vec<SceneBuild<'a>>,
}

impl<'a> ChapterBuild<'a> {
    fn new(heading: String, title: String, is_part: bool) -> Self {
        Self {
            heading,
            title,
            is_part,
            scenes: if is_part {
                Vec::new()
            } else {
                vec![SceneBuild {
                    title: None,
                    paragraphs: Vec::new(),
                }]
            },
        }
    }

    fn current_is_empty(&self) -> bool {
        self.scenes.last().is_none_or(|s| s.paragraphs.is_empty())
    }

    fn new_scene(&mut self, title: Option<String>) {
        if self.current_is_empty() {
            if let Some(last) = self.scenes.last_mut() {
                if title.is_some() {
                    last.title = title;
                }
                return;
            }
        }
        self.scenes.push(SceneBuild {
            title,
            paragraphs: Vec::new(),
        });
    }

    fn push(&mut self, p: &'a Paragraph) {
        if let Some(scene) = self.scenes.last_mut() {
            scene.paragraphs.push(p);
        }
    }

    /// Drop empty scenes, keeping at least one so a chapter is never empty.
    fn finish(mut self) -> Self {
        if !self.is_part {
            self.scenes.retain(|s| !s.paragraphs.is_empty());
            if self.scenes.is_empty() {
                self.scenes.push(SceneBuild {
                    title: None,
                    paragraphs: Vec::new(),
                });
            }
        }
        self
    }
}

struct Outline<'a> {
    book_title: Option<String>,
    chapters: Vec<ChapterBuild<'a>>,
    front: Vec<&'a Paragraph>,
    skipped_part_paragraphs: u32,
    single_blank_runs: u32,
    multi_blank_runs: u32,
}

fn build_outline<'a>(paragraphs: &'a [Paragraph], options: &DocxOptions) -> Outline<'a> {
    let mut outline = Outline {
        book_title: None,
        chapters: Vec::new(),
        front: Vec::new(),
        skipped_part_paragraphs: 0,
        single_blank_runs: 0,
        multi_blank_runs: 0,
    };
    let mut current: Option<ChapterBuild<'a>> = None;
    let mut after_part = false;
    let mut blanks: u8 = 0;
    let mut seen_content = false;

    for p in paragraphs {
        if p.kind == ParaKind::Blank {
            blanks = blanks.saturating_add(1);
            continue;
        }
        let blank_run = std::mem::take(&mut blanks);
        if seen_content && blank_run > 0 && !matches!(p.kind, ParaKind::Heading(_)) {
            if blank_run == 1 {
                outline.single_blank_runs += 1;
            } else {
                outline.multi_blank_runs += 1;
            }
            if options.blank_line_break > 0 && blank_run >= options.blank_line_break {
                if let Some(ch) = current.as_mut() {
                    ch.new_scene(None);
                }
            } else if let Some(ch) = current.as_mut() {
                // Kept as one empty paragraph: prose ignores it, and poetry
                // reads it as the space between stanzas.
                if !ch.current_is_empty() {
                    ch.push(&BLANK);
                }
            }
        }
        match p.kind {
            ParaKind::Blank => {}
            ParaKind::Heading(level) => {
                let role = options
                    .heading_roles
                    .get(&level)
                    .copied()
                    .unwrap_or(HeadingRole::Text);
                let title = p.text();
                match role {
                    HeadingRole::BookTitle => {
                        if outline.book_title.is_none() {
                            outline.book_title = Some(title);
                        }
                    }
                    HeadingRole::Part | HeadingRole::Chapter => {
                        if let Some(ch) = current.take() {
                            outline.chapters.push(ch.finish());
                        }
                        let is_part = role == HeadingRole::Part;
                        if is_part {
                            outline
                                .chapters
                                .push(ChapterBuild::new(title.clone(), title, true));
                            after_part = true;
                        } else {
                            current = Some(ChapterBuild::new(
                                title.clone(),
                                chapter_title(&title),
                                false,
                            ));
                            after_part = false;
                        }
                        seen_content = false;
                    }
                    HeadingRole::Scene => match current.as_mut() {
                        Some(ch) => ch.new_scene(Some(title)),
                        None => {
                            outline.front.push(p);
                        }
                    },
                    HeadingRole::Text => match current.as_mut() {
                        Some(ch) => {
                            ch.push(p);
                            seen_content = true;
                        }
                        None if after_part => outline.skipped_part_paragraphs += 1,
                        None => outline.front.push(p),
                    },
                }
            }
            ParaKind::SceneBreak => {
                if let Some(ch) = current.as_mut() {
                    ch.new_scene(None);
                }
            }
            ParaKind::Body
            | ParaKind::Quote
            | ParaKind::ListItem { .. }
            | ParaKind::Figure
            | ParaKind::Caption => match current.as_mut() {
                Some(ch) => {
                    ch.push(p);
                    seen_content = true;
                }
                None if after_part => outline.skipped_part_paragraphs += 1,
                None => {
                    outline.front.push(p);
                    seen_content = true;
                }
            },
        }
    }
    if let Some(ch) = current.take() {
        outline.chapters.push(ch.finish());
    }
    outline
}

// ============================================================================
// Entry points
// ============================================================================

fn level_label(level: u8, from_text: bool) -> String {
    match (level, from_text) {
        (0, _) => "Title".to_string(),
        (TEXT_PART_LEVEL, true) => "Part lines".to_string(),
        (TEXT_CHAPTER_LEVEL, true) => "Chapter lines".to_string(),
        (n, _) => format!("Heading {n}"),
    }
}

struct Analysis {
    paragraphs: Vec<Paragraph>,
    images: Vec<ImportedImage>,
    /// An EPUB's own cover image, which has no place in the text.
    cover: Option<ImportedImage>,
    dropped: Dropped,
    core_title: Option<String>,
    from_text: bool,
    options: DocxOptions,
}

fn analyse(bytes: &[u8], options: Option<&DocxOptions>) -> Result<Analysis, DocxError> {
    Ok(analyse_document(read::read_document(bytes)?, options))
}

fn analyse_document(doc: read::Document, options: Option<&DocxOptions>) -> Analysis {
    let mut paragraphs = doc.paragraphs;
    let from_text = detect_text_headings(&mut paragraphs);
    let mut effective = options.cloned().unwrap_or_default();
    for (level, role) in detect_roles(&paragraphs) {
        effective.heading_roles.entry(level).or_insert(role);
    }
    // Drop roles for levels the file doesn't have.
    let present: Vec<u8> = paragraphs
        .iter()
        .filter_map(|p| match p.kind {
            ParaKind::Heading(l) => Some(l),
            _ => None,
        })
        .collect();
    effective.heading_roles.retain(|l, _| present.contains(l));
    Analysis {
        paragraphs,
        images: doc.images,
        cover: doc.cover,
        dropped: doc.dropped,
        core_title: doc.title,
        from_text,
        options: effective,
    }
}

pub(crate) fn file_stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Untitled")
        .to_string()
}

/// Take the picture the manuscript opens with out of the text before the
/// first chapter: a figure (and its caption) with no text before it.
/// Returns its image id, figure and caption.
fn leading_picture(
    front: &mut Vec<&Paragraph>,
) -> Option<(uuid::Uuid, Paragraph, Option<Paragraph>)> {
    let first = front.iter().position(|p| p.kind != ParaKind::Blank)?;
    let figure = front[first];
    let Some(Piece::Image(image)) = figure.pieces.first() else {
        return None;
    };
    if figure.kind != ParaKind::Figure {
        return None;
    }
    let id = image.id;
    let caption = front
        .get(first + 1)
        .filter(|p| p.kind == ParaKind::Caption)
        .map(|p| (*p).clone());
    let end = first + 1 + usize::from(caption.is_some());
    let figure = figure.clone();
    front.drain(..end);
    Some((id, figure, caption))
}

/// Put a front matter page of `kind` first, moving the others along.
fn insert_first(items: &mut Vec<MatterItem>, book_id: uuid::Uuid, kind: MatterKind, html: String) {
    for other in items.iter_mut().filter(|m| m.placement == Placement::Front) {
        other.position += 1;
    }
    let mut item = MatterItem::new(book_id, kind, Placement::Front, 0);
    item.content_html = html;
    items.insert(0, item);
}

fn found_picture(image: &ImportedImage) -> Option<FoundPicture> {
    let info = crate::commands::publish::epub::sniff_image(&image.data)?;
    Some(FoundPicture {
        name: image.name.clone(),
        width_px: info.width,
        height_px: info.height,
    })
}

/// Turn the outline into the book, chapters and scenes to insert, plus
/// the preview that describes them.
fn assemble(analysis: &Analysis, name_fallback: String) -> ParsedDocx {
    let options = &analysis.options;
    let outline = build_outline(&analysis.paragraphs, options);
    let subs = sub_levels(options, &analysis.paragraphs);

    let known_title = outline
        .book_title
        .clone()
        .or_else(|| analysis.core_title.clone());

    // Which sections are chapters and which are front or back matter.
    let texts: Vec<SectionText> = outline
        .chapters
        .iter()
        .filter(|c| !c.is_part)
        .map(|c| SectionText {
            heading: c.heading.trim().to_string(),
            paragraphs: c
                .scenes
                .iter()
                .flat_map(|s| s.paragraphs.iter())
                .map(|p| p.text())
                .filter(|t| !t.trim().is_empty())
                .collect(),
        })
        .collect();
    let detected = matter::guess_roles(&texts, known_title.as_deref());
    let mut effective = options.clone();
    effective
        .section_roles
        .retain(|key, _| texts.iter().any(|t| &t.heading == key));
    let roles: Vec<SectionRole> = texts
        .iter()
        .zip(&detected)
        .map(
            |(text, guess)| match options.section_roles.get(&text.heading) {
                Some(role) => *role,
                None => {
                    if *guess != SectionRole::Chapter {
                        effective.section_roles.insert(text.heading.clone(), *guess);
                    }
                    *guess
                }
            },
        )
        .collect();

    let title_page = texts
        .iter()
        .zip(&roles)
        .find(|(_, role)| **role == SectionRole::TitlePage)
        .map(|(text, _)| matter::read_title_page(text))
        .unwrap_or_default();
    let book_title = known_title
        .or_else(|| title_page.title.clone())
        .unwrap_or(name_fallback);
    let mut book = BookMeta::new(book_title.clone());
    book.subtitle = title_page.subtitle.clone();
    book.author = title_page.author.clone();

    let first_chapter = roles.iter().position(|r| *r == SectionRole::Chapter);
    let last_chapter = roles.iter().rposition(|r| *r == SectionRole::Chapter);
    let mut builds = Vec::new();
    let mut sections = Vec::new();
    let mut matter_items: Vec<MatterItem> = Vec::new();
    let mut next_position = [0i32; 2];
    let mut index = 0;
    for build in outline.chapters {
        if build.is_part {
            sections.push(SectionSummary {
                key: build.heading.trim().to_string(),
                title: build.title.clone(),
                is_part: true,
                role: SectionRole::Chapter,
                detected: SectionRole::Chapter,
                scene_count: 0,
                word_count: 0,
            });
            builds.push(build);
            continue;
        }
        let i = index;
        index += 1;
        let role = roles[i];
        sections.push(SectionSummary {
            key: texts[i].heading.clone(),
            title: build.title.clone(),
            is_part: false,
            role,
            detected: detected[i],
            scene_count: build.scenes.len() as u32,
            word_count: texts[i].words() as u32,
        });
        let Some(kind) = role.matter_kind() else {
            if role == SectionRole::Chapter {
                builds.push(build);
            }
            continue;
        };
        let placement = if first_chapter.is_none_or(|first| i < first) {
            Placement::Front
        } else if last_chapter.is_some_and(|last| i > last) {
            Placement::Back
        } else {
            kind.default_placement()
        };
        let slot = &mut next_position[usize::from(placement == Placement::Back)];
        let mut item = MatterItem::new(book.id, kind, placement, *slot);
        *slot += 1;
        if !role.is_generated() {
            let paragraphs: Vec<&Paragraph> = build
                .scenes
                .iter()
                .flat_map(|s| s.paragraphs.iter().copied())
                .collect();
            item.content_html = scene_html(&paragraphs, &subs);
        }
        if kind == MatterKind::Custom {
            item.title = Some(build.title.clone());
        }
        matter_items.push(item);
    }

    // An EPUB names its cover apart from the text: that is the book's cover.
    // A picture alone before any text is usually the title page; the writer
    // can make it the cover, a picture page, or leave it out.
    let mut front = outline.front.clone();
    let mut cover = analysis.cover.as_ref().map(|image| image.id);
    let mut cover_picture = None;
    if let Some((id, figure, caption)) = leading_picture(&mut front) {
        cover_picture = analysis
            .images
            .iter()
            .find(|i| i.id == id)
            .and_then(found_picture);
        let html = figure_html(&figure, caption.as_ref());
        match options.cover_picture {
            CoverPicture::TitlePage => {
                match matter_items
                    .iter_mut()
                    .find(|m| m.kind == MatterKind::Title)
                {
                    Some(title) => title.content_html = html,
                    None => insert_first(&mut matter_items, book.id, MatterKind::Title, html),
                }
            }
            CoverPicture::Cover => cover = Some(id),
            CoverPicture::Page => {
                insert_first(&mut matter_items, book.id, MatterKind::Custom, html)
            }
            CoverPicture::Skip => {}
        }
    }

    let front_words: u32 = front.iter().map(|p| words(&p.text())).sum();
    let has_chapter = builds.iter().any(|c| !c.is_part);
    let keep_front = !front.is_empty() && (options.keep_front_matter || !has_chapter);
    if keep_front {
        let title = if has_chapter {
            "Front Matter".to_string()
        } else {
            book_title.clone()
        };
        let mut front_build = ChapterBuild::new(title.clone(), title, false);
        for p in &front {
            front_build.push(p);
        }
        builds.insert(0, front_build);
    }

    let mut chapters = Vec::new();
    let mut scenes = Vec::new();
    let mut summaries = Vec::new();
    for (position, build) in builds.into_iter().enumerate() {
        let chapter =
            Chapter::new(book.id, build.title.clone(), position as i32).with_is_part(build.is_part);
        let mut chapter_words = 0;
        let untitled = build.scenes.len();
        for (n, scene_build) in build.scenes.iter().enumerate() {
            let title = scene_build.title.clone().unwrap_or_else(|| {
                if untitled == 1 {
                    build.title.clone()
                } else {
                    format!("Scene {}", n + 1)
                }
            });
            let scene = Scene::new(chapter.id, title, n as i32)
                .with_html(scene_html(&scene_build.paragraphs, &subs));
            chapter_words += scene_build
                .paragraphs
                .iter()
                .map(|p| words(&p.text()))
                .sum::<u32>();
            scenes.push(scene);
        }
        summaries.push(ChapterSummary {
            title: build.title,
            is_part: build.is_part,
            scene_count: build.scenes.len() as u32,
            word_count: chapter_words,
        });
        chapters.push(chapter);
    }

    let mut levels: Vec<LevelSummary> = Vec::new();
    for p in &analysis.paragraphs {
        let ParaKind::Heading(level) = p.kind else {
            continue;
        };
        let entry = match levels.iter_mut().find(|l| l.level == level) {
            Some(entry) => entry,
            None => {
                levels.push(LevelSummary {
                    level,
                    label: level_label(level, analysis.from_text),
                    count: 0,
                    role: options
                        .heading_roles
                        .get(&level)
                        .copied()
                        .unwrap_or(HeadingRole::Text),
                    examples: Vec::new(),
                });
                levels.last_mut().expect("just pushed")
            }
        };
        entry.count += 1;
        if entry.examples.len() < 3 {
            entry.examples.push(p.text());
        }
    }
    levels.sort_by_key(|l| l.level);

    // Only the images that made it into a scene, a matter page or the cover.
    let images: Vec<ImportedImage> = analysis
        .images
        .iter()
        .chain(
            analysis
                .cover
                .as_ref()
                .filter(|c| !analysis.images.iter().any(|i| i.id == c.id)),
        )
        .filter(|image| {
            let src = format!("asset:{}", image.id);
            cover == Some(image.id)
                || scenes.iter().any(|s| s.html.contains(&src))
                || matter_items.iter().any(|m| m.content_html.contains(&src))
        })
        .cloned()
        .collect();
    let note_count = scenes
        .iter()
        .map(|s| s.html.matches("<arnora-note>").count() as u32)
        .sum();
    let preview = DocxPreview {
        book_title,
        part_count: summaries.iter().filter(|c| c.is_part).count() as u32,
        chapter_count: summaries.iter().filter(|c| !c.is_part).count() as u32,
        scene_count: scenes.len() as u32,
        word_count: summaries.iter().map(|c| c.word_count).sum(),
        levels,
        headings_from_text: analysis.from_text,
        chapters: summaries,
        sections,
        matter_count: matter_items.len() as u32,
        front_matter_paragraphs: front.len() as u32,
        front_matter_words: front_words,
        front_matter_kept: keep_front,
        skipped_part_paragraphs: outline.skipped_part_paragraphs,
        single_blank_runs: outline.single_blank_runs,
        multi_blank_runs: outline.multi_blank_runs,
        dropped: analysis.dropped,
        image_count: images.len() as u32,
        note_count,
        skipped_documents: Vec::new(),
        cover_picture,
        options: effective,
    };
    ParsedDocx {
        book,
        source_kind: SourceKind::Docx,
        chapters,
        scenes,
        images,
        matter: matter_items,
        cover,
        preview,
    }
}

/// Parse `.docx` bytes. `name` is used for the book's title when the file has no
/// title of its own.
pub fn parse_docx_bytes(
    bytes: &[u8],
    name: &str,
    options: Option<&DocxOptions>,
) -> Result<ParsedDocx, DocxError> {
    let analysis = analyse(bytes, options)?;
    Ok(assemble(&analysis, name.to_string()))
}

/// Parse a `.docx` file into a book ready to insert.
pub fn parse_docx<P: AsRef<Path>>(
    path: P,
    options: Option<&DocxOptions>,
) -> Result<ParsedDocx, DocxError> {
    let path = path.as_ref();
    let bytes = std::fs::read(path)?;
    parse_docx_bytes(&bytes, &file_stem(path), options)
}

/// Whether `path` is a Markdown file (by extension), read by the manuscript
/// reader instead of as a Word package.
fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "md" | "markdown" | "txt"))
}

/// Parse Markdown manuscript text: the same outline, prose and preview as a
/// Word file, with a Markdown source.
pub fn parse_markdown_manuscript_text(
    text: &str,
    name: &str,
    options: Option<&DocxOptions>,
) -> ParsedDocx {
    parse_markdown_manuscript_in(text, name, options, None)
}

/// [`parse_markdown_manuscript_text`] with images read from `base`, the
/// manuscript's folder.
pub fn parse_markdown_manuscript_in(
    text: &str,
    name: &str,
    options: Option<&DocxOptions>,
    base: Option<&Path>,
) -> ParsedDocx {
    let md = markdown::read_markdown_in(text, base);
    let analysis = analyse_document(md.document, options);
    let mut parsed = assemble(&analysis, name.to_string());
    parsed.source_kind = SourceKind::Markdown;
    if md.front_matter.author.is_some() {
        parsed.book.author = md.front_matter.author;
    }
    for level in &mut parsed.preview.levels {
        if !analysis.from_text {
            level.label = match level.level {
                0 => "Title line (#)".to_string(),
                n => format!("{} headings", "#".repeat(n as usize)),
            };
        }
    }
    parsed
}

/// Whether `path` is an EPUB (by extension, so `.kepub.epub` counts too).
pub(crate) fn is_epub(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("epub"))
}

/// Parse an EPUB's bytes: the same outline, prose and preview as a Word
/// file, with chapters from the EPUB's table of contents. `name` is the
/// book's title when the EPUB names none.
pub fn parse_epub_bytes(
    bytes: &[u8],
    name: &str,
    options: Option<&DocxOptions>,
) -> Result<ParsedDocx, DocxError> {
    let book = epub::read_epub(bytes)?;
    let mut merged = options.cloned().unwrap_or_default();
    for (level, role) in &book.roles {
        merged.heading_roles.entry(*level).or_insert(*role);
    }
    for (heading, role) in book.section_hints {
        merged.section_roles.entry(heading).or_insert(role);
    }
    let analysis = analyse_document(book.document, Some(&merged));
    let mut parsed = assemble(&analysis, name.to_string());
    parsed.source_kind = SourceKind::Epub;
    if book.author.is_some() {
        parsed.book.author = book.author;
    }
    if let Some(language) = book.language {
        parsed.book.language = language;
    }
    if book.from_contents {
        for level in &mut parsed.preview.levels {
            level.label = match level.level {
                1 => "Contents, top level".to_string(),
                2 => "Contents, second level".to_string(),
                3 => "Contents, third level".to_string(),
                n => format!("Heading {} in the text", n - 3),
            };
        }
    }
    Ok(parsed)
}

/// Parse a Word file, a Markdown manuscript when the path ends in `.md`, or
/// an EPUB when it ends in `.epub`.
pub fn parse_manuscript<P: AsRef<Path>>(
    path: P,
    options: Option<&DocxOptions>,
) -> Result<ParsedDocx, DocxError> {
    let path = path.as_ref();
    if is_epub(path) {
        let bytes = std::fs::read(path)?;
        return parse_epub_bytes(&bytes, &file_stem(path), options);
    }
    if !is_markdown(path) {
        return parse_docx(path, options);
    }
    let text = std::fs::read_to_string(path)?;
    Ok(parse_markdown_manuscript_in(
        &text,
        &file_stem(path),
        options,
        path.parent(),
    ))
}

/// What [`parse_docx`] would create with these options.
pub fn preview<P: AsRef<Path>>(
    path: P,
    options: Option<&DocxOptions>,
) -> Result<DocxPreview, DocxError> {
    parse_manuscript(path, options).map(|parsed| parsed.preview)
}
