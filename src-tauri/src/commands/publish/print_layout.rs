//! Book IR + edition + preset → the print layout model that `book.typ` reads.
//!
//! Everything here is plain data. Book text goes to Typst as JSON strings, so
//! no character in it is ever read as Typst markup. Book conventions that need
//! decisions (which pages carry folios, where a chapter starts, which
//! paragraph gets a drop cap or small-caps lead-in) are made here, where they
//! can be unit-tested, so the template only draws.

use super::ir::{Block, Book, Indent, Inline, Run, Section};
use crate::db::publish::{
    AlsoByEntry, ChapterNumberStyle, Edition, FrontMatterFolios, HeadingAlign, MarginsIn,
    MatterItem, MatterKind, NoteStyle, PenNameProfile, Placement, PresetSettings, PrintOverrides,
    RunningHeads, Series, SeriesBook,
};
use crate::kindling_derived::typography::transform_text_in_context;
use serde::Serialize;
use std::collections::BTreeMap;
use uuid::Uuid;

// ============================================================================
// Model
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PrintDoc {
    pub title: String,
    pub author: String,
    pub settings: PrintSettings,
    pub sections: Vec<PrintSection>,
    /// The image files the sections name (`PrintBlock::Image::file`), served
    /// to Typst beside `book.json` and packed into the EPUB.
    #[serde(skip)]
    pub files: Vec<(String, Vec<u8>)>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PrintSettings {
    pub trim_width_in: f32,
    pub trim_height_in: f32,
    pub bleed: bool,
    /// Filled per compile pass by the PDF pipeline.
    pub margins_in: MarginsIn,
    pub body_font: String,
    pub heading_font: String,
    pub body_size_pt: f32,
    pub leading_pt: f32,
    pub justify: bool,
    pub hyphenate: bool,
    pub lang: String,
    pub strict_widows: bool,
    pub chapter_sink_in: f32,
    pub chapter_number_style: ChapterNumberStyle,
    pub heading_align: HeadingAlign,
    pub scene_break_glyph: String,
    pub running_heads: RunningHeads,
    pub small_caps_running_heads: bool,
    pub blank_last_page: bool,
    /// Ask the template for page markers on chapter blocks (an EPUB's print
    /// page list reads them). Off for ordinary PDFs.
    pub page_marks: bool,
    /// Poetry layout (smaller chapter titles; verse blocks carry the rest).
    pub verse: bool,
    /// Default margins nearer the platform minimums.
    pub compact_margins: bool,
    /// A large print design, for preflight's minimum size check.
    pub large_print: bool,
    /// Footnotes at the page foot, or endnotes after each chapter.
    pub notes: NoteStyle,
}

/// Where a section's first page falls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Start {
    Recto,
    Verso,
    Next,
}

/// How a matter page is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MatterLayout {
    HalfTitle,
    Title,
    Copyright,
    /// Dedication, epigraph: centred on the page.
    Centered,
    /// Also-by list: centred lines under a heading.
    List,
    Contents,
    /// Ordinary text under a heading (acknowledgments, about the author...).
    Flow,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PrintSection {
    Matter {
        /// Which matter page this is. The EPUB writer uses it for semantics;
        /// the Typst template doesn't need it.
        #[serde(skip)]
        kind: MatterKind,
        layout: MatterLayout,
        start: Start,
        /// Running heads on this section's later pages.
        heads: bool,
        folio: bool,
        /// Typst numbering pattern for folios: `"i"` or `"1"`.
        folios: String,
        reset_folio: bool,
        title: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        heading: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        subtitle: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        imprint: Option<String>,
        /// The title page's series line, e.g. "Book 2 of The Lantern Ledger".
        #[serde(skip_serializing_if = "Option::is_none")]
        series_line: Option<String>,
        blocks: Vec<PrintBlock>,
    },
    Part {
        title: String,
        reset_folio: bool,
    },
    Chapter {
        /// "Chapter One", "1" or "" depending on the preset's number style.
        number_text: String,
        title: String,
        title_runs: Vec<PrintRun>,
        show_title: bool,
        recto: bool,
        /// Follows the chapter before on the same page (run-on poems).
        run_on: bool,
        reset_folio: bool,
        blocks: Vec<PrintBlock>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum PrintBlock {
    P {
        runs: Vec<PrintRun>,
        indent: bool,
        #[serde(skip_serializing_if = "is_start")]
        align: Align,
        /// Drop-cap initial. When set, `words` holds the rest of the
        /// paragraph and `runs` is empty.
        #[serde(skip_serializing_if = "Option::is_none")]
        drop: Option<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        words: Vec<Vec<PrintRun>>,
    },
    H {
        runs: Vec<PrintRun>,
        /// The manuscript's heading level: 3 for a subheading, 4 and below
        /// for the levels under it.
        level: u8,
    },
    /// Poetry: lines as written. `stanza` puts a blank line before it.
    Verse {
        lines: Vec<Vec<PrintRun>>,
        stanza: bool,
    },
    Break {
        ornament: bool,
        /// The scene that follows, so preflight can name it.
        #[serde(skip_serializing_if = "Option::is_none")]
        scene: Option<Uuid>,
    },
    Quote {
        blocks: Vec<PrintBlock>,
    },
    List {
        ordered: bool,
        items: Vec<Vec<PrintBlock>>,
    },
    Image {
        /// Where the image is served: a Typst file name, and the EPUB href.
        file: String,
        alt: String,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        caption: Vec<PrintRun>,
        /// The manuscript's width in inches; `None` fills the measure.
        #[serde(skip_serializing_if = "Option::is_none")]
        width_in: Option<f32>,
        /// Width over height, from the pixels.
        aspect: f32,
        width_px: u32,
        height_px: u32,
    },
    /// A chapter's endnotes, in order.
    Notes {
        notes: Vec<PrintNote>,
    },
}

/// A note with its number in the chapter.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PrintNote {
    pub n: u32,
    pub paragraphs: Vec<Vec<PrintRun>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Start,
    Center,
}

fn is_start(a: &Align) -> bool {
    *a == Align::Start
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct PrintRun {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "is_false")]
    pub br: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub i: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub b: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub u: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub s: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub sc: bool,
    /// A link target. Only the ebook makes links (store pages, newsletter);
    /// print shows the text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// A note reference: the run has no text, and the note goes at the foot
    /// of the page or, numbered, after the chapter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<Box<PrintNote>>,
}

impl PrintRun {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    fn line_break() -> Self {
        Self {
            br: true,
            ..Self::default()
        }
    }

    fn from_run(run: &Run) -> Self {
        Self {
            text: run.text.clone(),
            br: false,
            i: run.italic,
            b: run.bold,
            u: run.underline,
            s: run.strikethrough,
            sc: run.small_caps,
            link: None,
            note: None,
        }
    }

    fn with_text(&self, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..self.clone()
        }
    }
}

// ============================================================================
// Inputs
// ============================================================================

/// Which kind of book a layout model is for. The ebook gets links on its
/// "Also by" and newsletter pages; print shows the same text without them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Target {
    #[default]
    Print,
    Ebook,
}

/// Everything a print render needs, gathered from the database up front so
/// the (slow) Typst compile runs without holding the database lock.
#[derive(Debug, Clone)]
pub struct PrintInputs {
    pub book: Book,
    pub edition: Edition,
    /// The edition's preset with its overrides already applied.
    pub preset: PresetSettings,
    pub profile: Option<PenNameProfile>,
    /// All of the project's matter items; filtered per edition here.
    pub matter: Vec<MatterItem>,
    pub trim_in: (f32, f32),
    pub year: i32,
    /// For an ebook: the print edition its page list comes from
    /// (`ebook.page_numbers_from`), gathered ready to lay out.
    pub page_source: Option<Box<PrintInputs>>,
    /// The manuscript's images, by asset id.
    pub images: BTreeMap<Uuid, BookImage>,
    /// The cover picture the manuscript opens with (one of `images`), used
    /// when the edition chooses no cover art of its own.
    pub cover: Option<Uuid>,
    pub series: SeriesContext,
}

/// The book's series and every series in its file, for the title-page line,
/// "Also in this series" and the pen name's "Also by" list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeriesContext {
    pub book_id: Option<Uuid>,
    /// The book's series, and its number there.
    pub own: Option<Series>,
    pub number: Option<String>,
    pub all: Vec<Series>,
}

impl SeriesContext {
    /// The other books in the book's series, in reading order.
    pub fn others(&self) -> Vec<&SeriesBook> {
        self.own
            .as_ref()
            .map(|s| {
                s.in_order()
                    .into_iter()
                    .filter(|b| b.book_id.is_none() || b.book_id != self.book_id)
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// "Book 2" for a numbered entry.
fn book_number_label(number: Option<&str>) -> Option<String> {
    number
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| format!("Book {n}"))
}

/// The pen name's "Also by" list: its series' other books in reading order,
/// then the books typed into the profile that aren't already listed.
pub fn also_by_entries(inputs: &PrintInputs) -> Vec<AlsoByEntry> {
    let Some(profile) = inputs.profile.as_ref() else {
        return Vec::new();
    };
    let mut out: Vec<AlsoByEntry> = Vec::new();
    let mut series: Vec<&Series> = inputs
        .series
        .all
        .iter()
        .filter(|s| s.pen_name_profile_id == Some(profile.id))
        .collect();
    // The book's own series first.
    series.sort_by_key(|s| Some(s.id) != inputs.series.own.as_ref().map(|o| o.id));
    for s in series {
        for b in s.in_order() {
            if b.book_id.is_some() && b.book_id == inputs.series.book_id {
                continue;
            }
            let line = match book_number_label(b.number.as_deref()) {
                Some(n) => format!("{}, {n}", s.name.trim()),
                None => s.name.trim().to_string(),
            };
            out.push(AlsoByEntry {
                title: b.title.trim().to_string(),
                series: Some(line),
                url: b.url.clone(),
            });
        }
    }
    let own_title = inputs.book.title.trim().to_lowercase();
    for e in &profile.also_by {
        let title = e.title.trim().to_lowercase();
        if title.is_empty()
            || title == own_title
            || out.iter().any(|o| o.title.trim().to_lowercase() == title)
        {
            continue;
        }
        out.push(e.clone());
    }
    out
}

/// The title page's series line, from the book's series or, for a book
/// without one, the edition's own series text.
pub(crate) fn series_line(inputs: &PrintInputs) -> Option<String> {
    match &inputs.series.own {
        Some(s) => s.title_line_for(inputs.series.number.as_deref()),
        None => {
            let name = inputs.edition.series_name.as_deref()?.trim();
            (!name.is_empty())
                .then(|| Series::new(name.to_string()))
                .and_then(|s| s.title_line_for(inputs.edition.series_number.as_deref()))
        }
    }
    .map(|l| typeset_plain(&l))
}

/// An image from the book file, checked to be a PNG or JPEG.
#[derive(Debug, Clone, PartialEq)]
pub struct BookImage {
    pub extension: &'static str,
    pub bytes: Vec<u8>,
    pub width_px: u32,
    pub height_px: u32,
}

impl BookImage {
    /// `None` for anything but a PNG or JPEG with readable dimensions.
    pub fn from_bytes(bytes: Vec<u8>) -> Option<Self> {
        let info = super::epub::sniff_image(&bytes)?;
        (info.width > 0 && info.height > 0).then_some(Self {
            extension: info.extension,
            width_px: info.width,
            height_px: info.height,
            bytes,
        })
    }

    pub fn file_name(&self, id: &Uuid) -> String {
        format!("images/{id}.{}", self.extension)
    }
}

impl PrintInputs {
    pub fn title(&self) -> String {
        self.edition
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or(&self.book.title)
            .to_string()
    }

    /// The edition's language tag, `"en"` when unset.
    pub fn language(&self) -> String {
        self.edition
            .settings
            .language
            .as_deref()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .unwrap_or("en")
            .to_string()
    }

    pub fn author(&self) -> String {
        self.profile
            .as_ref()
            .map(|p| p.pen_name.trim().to_string())
            .filter(|p| !p.is_empty())
            .or_else(|| self.book.author.clone())
            .unwrap_or_default()
    }
}

// ============================================================================
// Text helpers
// ============================================================================

const ONES: [&str; 20] = [
    "Zero",
    "One",
    "Two",
    "Three",
    "Four",
    "Five",
    "Six",
    "Seven",
    "Eight",
    "Nine",
    "Ten",
    "Eleven",
    "Twelve",
    "Thirteen",
    "Fourteen",
    "Fifteen",
    "Sixteen",
    "Seventeen",
    "Eighteen",
    "Nineteen",
];
const TENS: [&str; 10] = [
    "", "", "Twenty", "Thirty", "Forty", "Fifty", "Sixty", "Seventy", "Eighty", "Ninety",
];

/// A chapter number in words, as book openers set it: 21 → "Twenty-One".
/// Numbers of 1000 or more fall back to numerals.
pub fn number_in_words(n: u32) -> String {
    match n {
        0..=19 => ONES[n as usize].to_string(),
        20..=99 => {
            let (t, o) = (n / 10, n % 10);
            if o == 0 {
                TENS[t as usize].to_string()
            } else {
                format!("{}-{}", TENS[t as usize], ONES[o as usize])
            }
        }
        100..=999 => {
            let (h, rest) = (n / 100, n % 100);
            if rest == 0 {
                format!("{} Hundred", ONES[h as usize])
            } else {
                format!("{} Hundred {}", ONES[h as usize], number_in_words(rest))
            }
        }
        _ => n.to_string(),
    }
}

fn is_roman(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| "ivxlcdm".contains(c))
}

/// A chapter title that only repeats the number ("Chapter 3", "3", "III",
/// "Chapter Three") isn't printed under the number line.
pub fn is_generic_title(title: &str, number: u32) -> bool {
    let lower = title.trim().to_lowercase();
    let rest = lower.strip_prefix("chapter").unwrap_or(&lower).trim();
    let rest = rest.trim_end_matches(['.', ':']).trim();
    rest.is_empty()
        || rest.chars().all(|c| c.is_ascii_digit())
        || is_roman(rest)
        || rest == number_in_words(number).to_lowercase()
}

/// Smart quotes and dashes for a plain string, as the IR does for prose.
fn typeset_plain(text: &str) -> String {
    transform_text_in_context(None, text.trim(), "")
}

/// A note reference run, numbered next in `notes` (which also keeps it).
fn note_run(paragraphs: &[Vec<Inline>], notes: &mut Vec<PrintNote>) -> PrintRun {
    let note = PrintNote {
        n: notes.len() as u32 + 1,
        // A note inside a note has nowhere to go; its text is kept.
        paragraphs: paragraphs
            .iter()
            .map(|p| runs_of(p, &mut Vec::new()))
            .collect(),
    };
    notes.push(note.clone());
    PrintRun {
        note: Some(Box::new(note)),
        ..PrintRun::default()
    }
}

fn runs_of(inlines: &[Inline], notes: &mut Vec<PrintNote>) -> Vec<PrintRun> {
    inlines
        .iter()
        .map(|inline| match inline {
            Inline::Text(run) => PrintRun::from_run(run),
            Inline::LineBreak => PrintRun::line_break(),
            Inline::SourceLine => PrintRun::plain(" "),
            Inline::Note { paragraphs } => note_run(paragraphs, notes),
        })
        .collect()
}

/// A paragraph's lines as written, for poetry: split at every line break,
/// soft-wrapped source lines included.
fn verse_lines(inlines: &[Inline], notes: &mut Vec<PrintNote>) -> Vec<Vec<PrintRun>> {
    let mut lines = vec![Vec::new()];
    for inline in inlines {
        match inline {
            Inline::Text(run) => lines.last_mut().unwrap().push(PrintRun::from_run(run)),
            Inline::Note { paragraphs } => {
                lines.last_mut().unwrap().push(note_run(paragraphs, notes))
            }
            Inline::LineBreak | Inline::SourceLine => lines.push(Vec::new()),
        }
    }
    lines.retain(|line| !line.is_empty());
    lines
}

/// Split runs into words at spaces, keeping each piece's style. A word can
/// span several runs (`<em>Hel</em>lo`). A line break is a word of its own.
pub fn split_words(runs: &[PrintRun]) -> Vec<Vec<PrintRun>> {
    let mut words: Vec<Vec<PrintRun>> = Vec::new();
    let mut current: Vec<PrintRun> = Vec::new();
    for run in runs {
        if run.br {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            words.push(vec![run.clone()]);
            continue;
        }
        // A note reference sticks to the word before it.
        if run.note.is_some() {
            match words.last_mut() {
                Some(last) if current.is_empty() => last.push(run.clone()),
                _ => current.push(run.clone()),
            }
            continue;
        }
        let mut pieces = run.text.split(' ').peekable();
        while let Some(piece) = pieces.next() {
            if !piece.is_empty() {
                current.push(run.with_text(piece));
            }
            if pieces.peek().is_some() && !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// Leading quote marks that travel with a drop-cap initial.
fn is_opening_punct(c: char) -> bool {
    matches!(
        c,
        '"' | '\'' | '\u{201C}' | '\u{2018}' | '\u{00AB}' | '\u{2039}' | '(' | '['
    )
}

/// Take the drop-cap initial (any opening quotes plus the first letter or
/// digit) off the front of `runs`. `None` when the paragraph doesn't start
/// with a letter or digit, so no drop cap is set.
fn take_initial(runs: &mut [PrintRun]) -> Option<String> {
    let first = runs.first_mut().filter(|r| !r.br)?;
    let mut end = 0;
    let mut found = false;
    for (i, c) in first.text.char_indices() {
        if is_opening_punct(c) {
            continue;
        }
        if c.is_alphanumeric() {
            end = i + c.len_utf8();
            found = true;
        }
        break;
    }
    if !found {
        return None;
    }
    let initial = first.text[..end].to_string();
    first.text = first.text[end..].to_string();
    Some(initial)
}

/// How many words of an opening paragraph go in small caps: up to four, or
/// fewer if a word ends a phrase first.
const LEAD_IN_MAX_WORDS: usize = 4;

fn ends_phrase(word: &[PrintRun]) -> bool {
    word.last()
        .and_then(|r| r.text.chars().last())
        .is_some_and(|c| {
            matches!(
                c,
                ',' | '.' | ';' | ':' | '!' | '?' | '\u{2014}' | '\u{2026}'
            )
        })
}

fn mark_lead_in(words: &mut [Vec<PrintRun>]) {
    for word in words.iter_mut().take(LEAD_IN_MAX_WORDS) {
        if word.iter().any(|r| r.br) {
            break;
        }
        for run in word.iter_mut() {
            run.sc = true;
        }
        if ends_phrase(word) {
            break;
        }
    }
}

/// Rejoin words into runs, one space between words, merging same-style runs.
pub fn join_words(words: Vec<Vec<PrintRun>>) -> Vec<PrintRun> {
    let mut out: Vec<PrintRun> = Vec::new();
    let push = |run: PrintRun, out: &mut Vec<PrintRun>| match out.last_mut() {
        Some(last)
            if !last.br
                && !run.br
                && last.note.is_none()
                && run.note.is_none()
                && last.with_text("") == run.with_text("") =>
        {
            last.text.push_str(&run.text)
        }
        _ => out.push(run),
    };
    for (i, word) in words.into_iter().enumerate() {
        if i > 0 {
            let space_style = word
                .first()
                .filter(|r| !r.br)
                .map(|r| r.with_text(" "))
                .unwrap_or_else(|| PrintRun::plain(" "));
            push(space_style, &mut out);
        }
        for run in word {
            push(run, &mut out);
        }
    }
    out
}

/// What an opening paragraph (start of a chapter, or after a scene break)
/// gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Opener {
    pub drop_cap: bool,
    pub lead_in: bool,
}

fn paragraph(
    inlines: &[Inline],
    indent: Indent,
    opener: Opener,
    notes: &mut Vec<PrintNote>,
) -> PrintBlock {
    let mut runs = runs_of(inlines, notes);
    let indent = indent == Indent::FirstLine;
    if !opener.drop_cap && !opener.lead_in {
        return PrintBlock::P {
            runs,
            indent,
            align: Align::Start,
            drop: None,
            words: Vec::new(),
        };
    }
    let drop = if opener.drop_cap {
        take_initial(&mut runs)
    } else {
        None
    };
    let mut words = split_words(&runs);
    if opener.lead_in {
        mark_lead_in(&mut words);
    }
    match drop {
        Some(initial) => PrintBlock::P {
            runs: Vec::new(),
            indent: false,
            align: Align::Start,
            drop: Some(initial),
            words,
        },
        None => PrintBlock::P {
            runs: join_words(words),
            indent,
            align: Align::Start,
            drop: None,
            words: Vec::new(),
        },
    }
}

// ============================================================================
// Blocks
// ============================================================================

/// What block conversion needs besides the blocks themselves.
struct Conv<'a> {
    /// The opener for the paragraph after a scene break with these overrides.
    after_break: &'a dyn Fn(PrintOverrides) -> Opener,
    break_ornament: bool,
    verse: bool,
    images: &'a BTreeMap<Uuid, BookImage>,
}

/// Convert IR blocks. `first` is the opener for a paragraph that starts the
/// sequence. Notes are numbered on into `notes`.
fn convert_blocks(
    blocks: &[Block],
    first: Opener,
    c: &Conv,
    notes: &mut Vec<PrintNote>,
) -> Vec<PrintBlock> {
    let mut out = Vec::with_capacity(blocks.len());
    let mut pending = Some(first);
    // Lines in the previous verse paragraph; 0 when it wasn't one.
    let mut last_lines = 0;
    for block in blocks {
        let opener = pending.take().unwrap_or_default();
        if let (
            true,
            Block::Paragraph {
                inlines,
                gap_before,
                ..
            },
        ) = (c.verse, block)
        {
            let lines = verse_lines(inlines, notes);
            // A blank line before it, or several lines in it or the one
            // before (one paragraph per stanza), starts a stanza. Lines typed
            // one paragraph each with no blank between stay together.
            let stanza = last_lines > 0 && (*gap_before || last_lines > 1 || lines.len() > 1);
            last_lines = lines.len();
            out.push(PrintBlock::Verse { lines, stanza });
            continue;
        }
        last_lines = 0;
        match block {
            Block::Paragraph {
                inlines, indent, ..
            } => {
                out.push(paragraph(inlines, *indent, opener, notes));
            }
            Block::Heading { inlines, level } => out.push(PrintBlock::H {
                runs: runs_of(inlines, notes),
                level: (*level).max(3),
            }),
            Block::SceneBreak { overrides, scene } => {
                out.push(PrintBlock::Break {
                    ornament: overrides.ornament.unwrap_or(c.break_ornament),
                    scene: *scene,
                });
                pending = Some((c.after_break)(*overrides));
            }
            Block::Blockquote { blocks } => out.push(PrintBlock::Quote {
                blocks: convert_blocks(blocks, Opener::default(), c, notes),
            }),
            Block::List { ordered, items } => out.push(PrintBlock::List {
                ordered: *ordered,
                items: items
                    .iter()
                    .map(|item| convert_blocks(item, Opener::default(), c, notes))
                    .collect(),
            }),
            Block::Image {
                asset,
                alt,
                caption,
                width_in,
            } => {
                // An image missing from the book file is left out.
                if let Some(image) = c.images.get(asset) {
                    out.push(PrintBlock::Image {
                        file: image.file_name(asset),
                        alt: alt.clone(),
                        caption: runs_of(caption, notes),
                        width_in: *width_in,
                        aspect: image.width_px as f32 / image.height_px as f32,
                        width_px: image.width_px,
                        height_px: image.height_px,
                    });
                }
            }
        }
    }
    out
}

/// Matter blocks: no openers, and optionally no indents and centred lines.
/// Matter has no images or notes of its own.
fn matter_blocks(
    blocks: &[Block],
    centered: bool,
    images: &BTreeMap<Uuid, BookImage>,
) -> Vec<PrintBlock> {
    let plain = |_: PrintOverrides| Opener::default();
    let c = Conv {
        after_break: &plain,
        break_ornament: true,
        verse: false,
        images,
    };
    let mut out = convert_blocks(blocks, Opener::default(), &c, &mut Vec::new());
    if centered {
        for block in &mut out {
            if let PrintBlock::P { indent, align, .. } = block {
                *indent = false;
                *align = Align::Center;
            }
        }
    }
    out
}

fn plain_lines(text: &str, centered: bool) -> Vec<PrintBlock> {
    text.lines()
        .map(|line| {
            let line = typeset_plain(line);
            if line.is_empty() {
                PrintBlock::Break {
                    ornament: false,
                    scene: None,
                }
            } else {
                PrintBlock::P {
                    runs: vec![PrintRun::plain(line)],
                    indent: false,
                    align: if centered {
                        Align::Center
                    } else {
                        Align::Start
                    },
                    drop: None,
                    words: Vec::new(),
                }
            }
        })
        .collect()
}

// ============================================================================
// Matter
// ============================================================================

pub const DEFAULT_COPYRIGHT: &str = "Copyright \u{00A9} {year} {pen_name}\n\nAll rights reserved. No part of this book may be reproduced in any form without written permission from the publisher, except for brief quotations in reviews.\n\nThis is a work of fiction. Names, characters, places and incidents are products of the author's imagination or are used fictitiously.\n\nISBN {isbn}\n\nPublished by {imprint}";

/// Fill a copyright template. A line whose placeholders are all empty (no
/// ISBN yet, no imprint) is dropped, so it never prints "ISBN ".
pub fn fill_copyright(
    template: &str,
    year: i32,
    pen_name: &str,
    imprint: &str,
    isbn: &str,
) -> String {
    let values = [
        ("{year}", year.to_string()),
        ("{pen_name}", pen_name.to_string()),
        ("{imprint}", imprint.to_string()),
        ("{isbn}", isbn.to_string()),
    ];
    let mut out: Vec<String> = Vec::new();
    for line in template.lines() {
        let used: Vec<&String> = values
            .iter()
            .filter(|(key, _)| line.contains(key))
            .map(|(_, v)| v)
            .collect();
        if !used.is_empty() && used.iter().all(|v| v.trim().is_empty()) {
            continue;
        }
        let mut filled = line.to_string();
        for (key, value) in &values {
            filled = filled.replace(key, value);
        }
        out.push(filled);
    }
    // Collapse blank lines left behind by dropped lines.
    let mut collapsed: Vec<String> = Vec::new();
    for line in out {
        if line.trim().is_empty() && collapsed.last().is_none_or(|l| l.trim().is_empty()) {
            continue;
        }
        collapsed.push(line);
    }
    while collapsed.last().is_some_and(|l| l.trim().is_empty()) {
        collapsed.pop();
    }
    collapsed.join("\n")
}

fn default_heading(kind: MatterKind, author: &str) -> Option<String> {
    match kind {
        MatterKind::Contents => Some("Contents".into()),
        MatterKind::AlsoBy => Some(if author.is_empty() {
            "Also Available".into()
        } else {
            format!("Also by {author}")
        }),
        MatterKind::Acknowledgments => Some("Acknowledgments".into()),
        MatterKind::AboutAuthor => Some("About the Author".into()),
        _ => None,
    }
}

fn matter_section(
    item: &MatterItem,
    inputs: &PrintInputs,
    target: Target,
    title: &str,
    author: &str,
    folios: &str,
    front_folio: bool,
) -> Option<PrintSection> {
    let html_blocks = super::ir::blocks_from_html(&item.content_html);
    let has_content = !html_blocks.is_empty();
    let profile = inputs.profile.as_ref();
    let front = item.placement == Placement::Front;
    let flow_start = if front { Start::Recto } else { Start::Next };

    let (layout, start, blocks) = match item.kind {
        MatterKind::HalfTitle => (MatterLayout::HalfTitle, Start::Recto, Vec::new()),
        // A title page picture from the manuscript stands in for the
        // generated title page.
        MatterKind::Title => {
            let picture: Vec<PrintBlock> = matter_blocks(&html_blocks, true, &inputs.images)
                .into_iter()
                .filter(|b| matches!(b, PrintBlock::Image { .. }))
                .collect();
            (MatterLayout::Title, Start::Recto, picture)
        }
        MatterKind::Copyright => {
            let blocks = if has_content {
                matter_blocks(&html_blocks, false, &inputs.images)
            } else {
                let template = profile
                    .and_then(|p| p.copyright_template.as_deref())
                    .filter(|t| !t.trim().is_empty())
                    .unwrap_or(DEFAULT_COPYRIGHT);
                let imprint = profile.and_then(|p| p.imprint.as_deref()).unwrap_or("");
                let isbn = inputs.edition.isbn.as_deref().unwrap_or("");
                let text = fill_copyright(template, inputs.year, author, imprint, isbn);
                plain_lines(&text, false)
            };
            (MatterLayout::Copyright, Start::Verso, blocks)
        }
        MatterKind::Dedication | MatterKind::Epigraph => (
            MatterLayout::Centered,
            Start::Recto,
            matter_blocks(&html_blocks, true, &inputs.images),
        ),
        MatterKind::AlsoBy | MatterKind::AlsoInSeries => {
            let entries = match item.kind {
                MatterKind::AlsoBy => also_by_entries(inputs),
                _ => inputs
                    .series
                    .others()
                    .into_iter()
                    .map(|b| AlsoByEntry {
                        title: b.title.trim().to_string(),
                        series: book_number_label(b.number.as_deref()),
                        url: b.url.clone(),
                    })
                    .collect(),
            };
            let blocks = if has_content {
                matter_blocks(&html_blocks, true, &inputs.images)
            } else {
                Some(entries)
                    .map(|entries| {
                        entries
                            .iter()
                            .filter(|e| !e.title.trim().is_empty())
                            .map(|e| {
                                let link = (target == Target::Ebook)
                                    .then(|| e.url.as_deref().map(str::trim))
                                    .flatten()
                                    .filter(|u| !u.is_empty())
                                    .map(str::to_string);
                                let mut runs = vec![PrintRun {
                                    i: true,
                                    link,
                                    ..PrintRun::plain(typeset_plain(&e.title))
                                }];
                                if let Some(series) =
                                    e.series.as_deref().filter(|s| !s.trim().is_empty())
                                {
                                    runs.push(PrintRun::line_break());
                                    runs.push(PrintRun::plain(typeset_plain(series)));
                                }
                                PrintBlock::P {
                                    runs,
                                    indent: false,
                                    align: Align::Center,
                                    drop: None,
                                    words: Vec::new(),
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let start = if front { Start::Verso } else { Start::Next };
            (MatterLayout::List, start, blocks)
        }
        MatterKind::Contents => (MatterLayout::Contents, Start::Recto, Vec::new()),
        MatterKind::AboutAuthor if !has_content => {
            let bio = profile
                .and_then(|p| p.bio_html.as_deref())
                .map(super::ir::blocks_from_html)
                .unwrap_or_default();
            (
                MatterLayout::Flow,
                flow_start,
                matter_blocks(&bio, false, &inputs.images),
            )
        }
        MatterKind::Newsletter
            if !has_content
                && inputs
                    .series
                    .own
                    .as_ref()
                    .and_then(|s| s.newsletter_html.as_deref())
                    .is_some_and(|h| !super::ir::blocks_from_html(h).is_empty()) =>
        {
            let html = inputs
                .series
                .own
                .as_ref()
                .and_then(|s| s.newsletter_html.as_deref())
                .unwrap_or_default();
            (
                MatterLayout::Centered,
                flow_start,
                matter_blocks(&super::ir::blocks_from_html(html), true, &inputs.images),
            )
        }
        MatterKind::Newsletter if !has_content => {
            let url = profile
                .and_then(|p| p.newsletter_url.as_deref().or(p.website.as_deref()))
                .map(str::trim)
                .filter(|u| !u.is_empty());
            let blocks = match (url, target) {
                (Some(url), Target::Ebook) => vec![PrintBlock::P {
                    runs: vec![
                        PrintRun::plain("For news of new books, "),
                        PrintRun {
                            link: Some(url.to_string()),
                            ..PrintRun::plain("sign up for the newsletter")
                        },
                        PrintRun::plain("."),
                    ],
                    indent: false,
                    align: Align::Center,
                    drop: None,
                    words: Vec::new(),
                }],
                (Some(url), Target::Print) => {
                    plain_lines(&format!("For news of new books, sign up at\n{url}"), true)
                }
                (None, _) => Vec::new(),
            };
            (MatterLayout::Centered, flow_start, blocks)
        }
        MatterKind::Newsletter => (
            MatterLayout::Centered,
            flow_start,
            matter_blocks(&html_blocks, true, &inputs.images),
        ),
        _ => (
            MatterLayout::Flow,
            flow_start,
            matter_blocks(&html_blocks, false, &inputs.images),
        ),
    };

    let generated = matches!(
        layout,
        MatterLayout::HalfTitle | MatterLayout::Title | MatterLayout::Contents
    );
    if !generated && blocks.is_empty() {
        return None;
    }
    // A page that holds only a picture (a frontispiece) carries no folio.
    let picture_only =
        !blocks.is_empty() && blocks.iter().all(|b| matches!(b, PrintBlock::Image { .. }));
    let display = picture_only
        || matches!(
            layout,
            MatterLayout::HalfTitle
                | MatterLayout::Title
                | MatterLayout::Copyright
                | MatterLayout::Centered
                | MatterLayout::List
        );
    let heading = item
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(typeset_plain)
        .or_else(|| default_heading(item.kind, author))
        .or_else(|| {
            (item.kind == MatterKind::AlsoInSeries)
                .then_some(inputs.series.own.as_ref())
                .flatten()
                .map(|s| typeset_plain(&format!("Also in {}", s.name.trim())))
        });
    let heading = match layout {
        MatterLayout::Contents | MatterLayout::List | MatterLayout::Flow => heading,
        _ => None,
    };
    Some(PrintSection::Matter {
        kind: item.kind,
        layout,
        start,
        heads: false,
        folio: !display && (!front || front_folio),
        folios: folios.to_string(),
        reset_folio: false,
        title: heading.clone().unwrap_or_else(|| title.to_string()),
        heading,
        subtitle: (layout == MatterLayout::Title)
            .then(|| inputs.edition.subtitle.as_deref().map(typeset_plain))
            .flatten()
            .filter(|s| !s.is_empty()),
        imprint: (layout == MatterLayout::Title)
            .then(|| profile.and_then(|p| p.imprint.clone()))
            .flatten()
            .filter(|s| !s.trim().is_empty()),
        series_line: (layout == MatterLayout::Title)
            .then(|| series_line(inputs))
            .flatten(),
        blocks,
    })
}

// ============================================================================
// Book
// ============================================================================

fn chapter_number_text(style: ChapterNumberStyle, number: u32) -> String {
    match style {
        ChapterNumberStyle::Word => format!("Chapter {}", number_in_words(number)),
        ChapterNumberStyle::Numeral => number.to_string(),
        ChapterNumberStyle::Ornament | ChapterNumberStyle::None => String::new(),
    }
}

/// Build the layout model. Margins are left at the preset's starting values;
/// the PDF pipeline sets them per pass from the platform and page count.
pub fn build_print_doc(inputs: &PrintInputs, blank_last_page: bool) -> PrintDoc {
    build_doc(inputs, blank_last_page, Target::Print)
}

/// The layout model for print or for the ebook. The EPUB writer reads the
/// same model as Typst, so matter, openers and copyright text agree.
pub fn build_doc(inputs: &PrintInputs, blank_last_page: bool, target: Target) -> PrintDoc {
    let preset = &inputs.preset;
    let settings_ed = &inputs.edition.settings;
    let title = typeset_plain(&inputs.title());
    let author = typeset_plain(&inputs.author());
    let front_folio = settings_ed.front_matter_folios == FrontMatterFolios::Roman;

    let mut matter: Vec<&MatterItem> = inputs
        .matter
        .iter()
        .filter(|m| m.in_edition(&inputs.edition.id))
        .collect();
    matter.sort_by_key(|m| (m.placement == Placement::Back, m.position));

    let mut sections: Vec<PrintSection> = Vec::new();
    for item in matter.iter().filter(|m| m.placement == Placement::Front) {
        sections.extend(matter_section(
            item,
            inputs,
            target,
            &title,
            &author,
            "i",
            front_folio,
        ));
    }

    let after_break = |o: PrintOverrides| Opener {
        drop_cap: o.drop_cap.unwrap_or(false),
        lead_in: preset.small_caps_lead_in,
    };
    let conv = Conv {
        after_break: &after_break,
        break_ornament: true,
        verse: preset.verse,
        images: &inputs.images,
    };
    // The ebook always links notes to endnotes after the chapter.
    let endnotes = target == Target::Ebook || preset.notes == NoteStyle::Endnotes;
    let mut first_body = true;
    let mut after_part = false;
    let mut after_chapter = false;
    for section in &inputs.book.sections {
        match section {
            Section::Part { title, .. } => {
                sections.push(PrintSection::Part {
                    title: typeset_plain(title),
                    reset_folio: std::mem::take(&mut first_body),
                });
                after_part = true;
                after_chapter = false;
            }
            Section::Chapter(ch) => {
                let opener = Opener {
                    drop_cap: ch.overrides.drop_cap.unwrap_or(preset.drop_cap),
                    lead_in: preset.small_caps_lead_in,
                };
                let ch_title = typeset_plain(&ch.title);
                let show_title = !is_generic_title(&ch_title, ch.number);
                let mut notes = Vec::new();
                let mut blocks = convert_blocks(&ch.blocks, opener, &conv, &mut notes);
                if endnotes && !notes.is_empty() {
                    blocks.push(PrintBlock::Notes { notes });
                }
                sections.push(PrintSection::Chapter {
                    number_text: chapter_number_text(preset.chapter_number_style, ch.number),
                    title: if show_title {
                        ch_title.clone()
                    } else {
                        chapter_number_text(ChapterNumberStyle::Word, ch.number)
                    },
                    title_runs: vec![PrintRun::plain(ch_title)],
                    show_title,
                    recto: after_part
                        || ch
                            .overrides
                            .start_on_recto
                            .unwrap_or(preset.chapters_start_recto),
                    run_on: preset.run_on_chapters && after_chapter,
                    reset_folio: std::mem::take(&mut first_body),
                    blocks,
                });
                after_part = false;
                after_chapter = true;
            }
        }
    }

    for item in matter.iter().filter(|m| m.placement == Placement::Back) {
        sections.extend(matter_section(
            item, inputs, target, &title, &author, "1", true,
        ));
    }

    PrintDoc {
        title,
        author,
        settings: PrintSettings {
            trim_width_in: inputs.trim_in.0,
            trim_height_in: inputs.trim_in.1,
            bleed: inputs.edition.kind.is_print() && settings_ed.bleed,
            margins_in: MarginsIn {
                top: 0.75,
                bottom: 0.75,
                inside: 0.75,
                outside: 0.625,
            },
            body_font: preset.body_font.clone(),
            heading_font: preset.heading_font.clone(),
            body_size_pt: preset.body_size_pt,
            leading_pt: preset.leading_pt.max(preset.body_size_pt),
            justify: preset.justify,
            hyphenate: settings_ed.hyphenation.unwrap_or(preset.hyphenation),
            lang: inputs.language(),
            strict_widows: settings_ed.strict_widows,
            chapter_sink_in: preset.chapter_sink_in,
            chapter_number_style: preset.chapter_number_style,
            heading_align: preset.heading_align,
            scene_break_glyph: preset.scene_break_glyph.clone(),
            running_heads: preset.running_heads,
            small_caps_running_heads: preset.small_caps_running_heads,
            blank_last_page,
            page_marks: false,
            verse: preset.verse,
            compact_margins: preset.compact_margins,
            large_print: preset.large_print,
            notes: preset.notes,
        },
        files: used_files(&sections, &inputs.images),
        sections,
    }
}

/// The image files the sections use, each once.
fn used_files(
    sections: &[PrintSection],
    images: &BTreeMap<Uuid, BookImage>,
) -> Vec<(String, Vec<u8>)> {
    fn walk(blocks: &[PrintBlock], out: &mut Vec<String>) {
        for b in blocks {
            match b {
                PrintBlock::Image { file, .. } if !out.contains(file) => out.push(file.clone()),
                PrintBlock::Quote { blocks } => walk(blocks, out),
                PrintBlock::List { items, .. } => items.iter().for_each(|i| walk(i, out)),
                _ => {}
            }
        }
    }
    let mut names = Vec::new();
    for s in sections {
        if let PrintSection::Chapter { blocks, .. } | PrintSection::Matter { blocks, .. } = s {
            walk(blocks, &mut names);
        }
    }
    images
        .iter()
        .map(|(id, image)| (image.file_name(id), image))
        .filter(|(name, _)| names.contains(name))
        .map(|(name, image)| (name, image.bytes.clone()))
        .collect()
}

/// All the text a reader would see in the body, for tests and word checks.
pub fn body_text(doc: &PrintDoc) -> String {
    fn runs_text(runs: &[PrintRun]) -> String {
        runs.iter()
            .map(|r| if r.br { "\n" } else { r.text.as_str() })
            .collect()
    }
    fn blocks_text(blocks: &[PrintBlock], out: &mut Vec<String>) {
        for b in blocks {
            match b {
                PrintBlock::P {
                    runs, drop, words, ..
                } => {
                    if let Some(initial) = drop {
                        let rest: Vec<String> = words.iter().map(|w| runs_text(w)).collect();
                        out.push(format!("{initial}{}", rest.join(" ")));
                    } else {
                        out.push(runs_text(runs));
                    }
                }
                PrintBlock::H { runs, .. } => out.push(runs_text(runs)),
                PrintBlock::Image { caption, .. } => {
                    if !caption.is_empty() {
                        out.push(runs_text(caption))
                    }
                }
                PrintBlock::Notes { .. } => {}
                PrintBlock::Verse { lines, .. } => {
                    let lines: Vec<String> = lines.iter().map(|l| runs_text(l)).collect();
                    out.push(lines.join("\n"));
                }
                PrintBlock::Break { .. } => {}
                PrintBlock::Quote { blocks } => blocks_text(blocks, out),
                PrintBlock::List { items, .. } => {
                    for item in items {
                        blocks_text(item, out);
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    for s in &doc.sections {
        match s {
            PrintSection::Chapter { blocks, .. } | PrintSection::Matter { blocks, .. } => {
                blocks_text(blocks, &mut out)
            }
            PrintSection::Part { .. } => {}
        }
    }
    out.join("\n")
}

#[cfg(test)]
#[path = "print_layout_tests.rs"]
mod tests;
