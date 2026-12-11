//! Book IR: the one typed tree every Arnora Publish output reads.
//!
//! Scene HTML is parsed here once, with smart quotes and dash cleanup applied
//! once (Kindling's `transform_text_in_context`), so the Typst and EPUB
//! renderers stay consistent and never parse HTML themselves.
//!
//! Images (`<img src="asset:…">`, stored in the book file's `assets` table) and
//! notes (`<arnora-note>`, with `<arnora-np/>` between a note's paragraphs)
//! come from the manuscript importers. Variants for content the importers
//! can't express yet (letters, explicit page breaks) are added when a source
//! produces them.

use crate::db::publish::{print_flags_map, FlagTarget, PrintOverrides};
use crate::kindling_derived::html::{html_events_with_attrs, HtmlEvent};
use crate::kindling_derived::typography::transform_text_in_context;
use crate::kindling_derived::xml_text::LINE_BREAK_CONTROLS;
use rusqlite::Connection;
use serde::Serialize;
use uuid::Uuid;

/// A stretch of text with one set of character styles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct Run {
    pub text: String,
    pub italic: bool,
    pub bold: bool,
    pub underline: bool,
    pub strikethrough: bool,
    /// Set by importers that carry small caps.
    pub small_caps: bool,
}

impl Run {
    fn same_style(&self, other: &Run) -> bool {
        (
            self.italic,
            self.bold,
            self.underline,
            self.strikethrough,
            self.small_caps,
        ) == (
            other.italic,
            other.bold,
            other.underline,
            other.strikethrough,
            other.small_caps,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Inline {
    Text(Run),
    /// A soft line break inside a paragraph (`<br>`).
    LineBreak,
    /// A line end in the source that prose joins up with a space and poetry
    /// keeps as a line break: a soft-wrapped Markdown line, stored as U+2028.
    SourceLine,
    /// A footnote or endnote, at the place its number goes. Print sets it as
    /// a footnote or a chapter endnote (the design's `notes`); the ebook
    /// always links it to an endnote.
    Note {
        paragraphs: Vec<Vec<Inline>>,
    },
}

/// The character the importers store for a [`Inline::SourceLine`].
pub const SOURCE_LINE: char = '\u{2028}';

fn is_false(b: &bool) -> bool {
    !*b
}

/// Whether a paragraph's first line is indented. Book convention: the first
/// paragraph of a chapter, and any paragraph after a heading, scene break,
/// quote or list, sets flush left; every later one indents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Indent {
    FirstLine,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Paragraph {
        inlines: Vec<Inline>,
        indent: Indent,
        /// An empty paragraph (a blank line) came before this one. Prose
        /// ignores it; poetry reads it as a stanza break.
        #[serde(skip_serializing_if = "is_false")]
        gap_before: bool,
    },
    Heading {
        level: u8,
        inlines: Vec<Inline>,
    },
    /// A break between scenes, or a `<hr>` / `***`-style line in the prose.
    /// `overrides` belong to the scene that follows (none for in-prose breaks).
    SceneBreak {
        overrides: PrintOverrides,
        /// The scene that follows, for a break between scenes, so a page
        /// review can offer that scene's print flags.
        #[serde(skip_serializing_if = "Option::is_none")]
        scene: Option<Uuid>,
    },
    Blockquote {
        blocks: Vec<Block>,
    },
    List {
        ordered: bool,
        items: Vec<Vec<Block>>,
    },
    /// An image from the manuscript, with its caption.
    Image {
        /// The image's row in the book file's `assets` table.
        asset: Uuid,
        /// Text alternative for the ebook; empty for a decorative image.
        alt: String,
        caption: Vec<Inline>,
        /// The width the manuscript gave it, in inches (Word's own size).
        /// `None` fills the text width.
        #[serde(skip_serializing_if = "Option::is_none")]
        width_in: Option<f32>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChapterIr {
    pub id: Uuid,
    /// 1-based count of chapters, skipping parts.
    pub number: u32,
    pub title: String,
    /// The chapter's own print overrides, with the first scene's filling any
    /// field the chapter leaves unset.
    pub overrides: PrintOverrides,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Section {
    Part { id: Uuid, title: String },
    Chapter(ChapterIr),
}

/// A book's manuscript as the publish renderers see it. Front and back
/// matter are added per edition by the renderers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Book {
    pub book_id: Uuid,
    pub title: String,
    pub author: Option<String>,
    pub sections: Vec<Section>,
}

// ============================================================================
// HTML → blocks
// ============================================================================

/// A paragraph line made only of these (and spaces) is a scene break the
/// writer typed, e.g. `***`, `* * *`, `#`, `⁂`.
fn is_scene_break_marker(text: &str) -> bool {
    let trimmed = text.trim();
    !trimmed.is_empty()
        && trimmed.chars().count() <= 12
        && trimmed.chars().all(|c| {
            matches!(
                c,
                '*' | '#' | '~' | '⁂' | '❦' | '•' | '·' | ' ' | '\u{00A0}'
            )
        })
}

enum Frame {
    Root(Vec<Block>),
    Quote(Vec<Block>),
    List {
        ordered: bool,
        items: Vec<Vec<Block>>,
    },
    Item(Vec<Block>),
}

#[derive(Clone, Copy, PartialEq)]
enum PendingKind {
    Paragraph,
    Heading(u8),
    /// A `<figcaption>`: becomes the caption of the image just before it.
    Caption,
}

enum RawRun {
    Text(String, [bool; 5]),
    /// A `<br>`.
    Break,
    Note(Vec<Vec<Inline>>),
}

/// A note being read: the paragraph runs it interrupted, and its own
/// finished paragraphs.
struct OpenNote {
    outer: Vec<RawRun>,
    paragraphs: Vec<Vec<Inline>>,
}

/// `<img src="asset:…">` → the asset id.
fn asset_id(src: &str) -> Option<Uuid> {
    Uuid::parse_str(src.trim().strip_prefix("asset:")?).ok()
}

struct Builder {
    frames: Vec<Frame>,
    kind: PendingKind,
    runs: Vec<RawRun>,
    /// bold, italic, strikethrough, underline, small caps nesting depth
    marks: [u32; 5],
    /// An empty paragraph since the last block.
    gap: bool,
    notes: Vec<OpenNote>,
    /// Inside `<figure>`: a `<figcaption>` there captions its image.
    in_figure: bool,
}

impl Builder {
    fn new() -> Self {
        Self {
            frames: vec![Frame::Root(Vec::new())],
            kind: PendingKind::Paragraph,
            runs: Vec::new(),
            marks: [0; 5],
            gap: false,
            notes: Vec::new(),
            in_figure: false,
        }
    }

    fn current_marks(&self) -> [bool; 5] {
        self.marks.map(|n| n > 0)
    }

    fn push_block(&mut self, block: Block) {
        self.gap = false;
        match self.frames.last_mut().expect("root frame is never popped") {
            Frame::Root(blocks) | Frame::Quote(blocks) | Frame::Item(blocks) => blocks.push(block),
            // Content directly inside <ul>/<ol> becomes its own item.
            Frame::List { items, .. } => items.push(vec![block]),
        }
    }

    /// Close the pending paragraph or heading, if it has any visible text.
    /// Returns whether it made a block.
    fn flush(&mut self) -> bool {
        let kind = std::mem::replace(&mut self.kind, PendingKind::Paragraph);
        let runs = std::mem::take(&mut self.runs);
        let inlines = typeset(runs);
        if inlines.is_empty() {
            return false;
        }
        let block = match kind {
            PendingKind::Heading(level) => Block::Heading { level, inlines },
            PendingKind::Caption => {
                let in_figure = self.in_figure;
                if let Some(Block::Image { caption, .. }) = self.last_block_mut() {
                    if caption.is_empty() && in_figure {
                        *caption = inlines;
                        return true;
                    }
                }
                Block::Paragraph {
                    inlines,
                    indent: Indent::FirstLine,
                    gap_before: self.gap,
                }
            }
            PendingKind::Paragraph if is_scene_break_marker(&plain_text(&inlines)) => {
                Block::SceneBreak {
                    overrides: PrintOverrides::default(),
                    scene: None,
                }
            }
            PendingKind::Paragraph => Block::Paragraph {
                inlines,
                indent: Indent::FirstLine,
                gap_before: self.gap,
            },
        };
        self.push_block(block);
        true
    }

    fn last_block_mut(&mut self) -> Option<&mut Block> {
        match self.frames.last_mut()? {
            Frame::Root(blocks) | Frame::Quote(blocks) | Frame::Item(blocks) => blocks.last_mut(),
            Frame::List { items, .. } => items.last_mut()?.last_mut(),
        }
    }

    /// Pop the top frame and attach it to its parent. Never pops the root.
    fn close_top(&mut self) {
        if self.frames.len() < 2 {
            return;
        }
        let frame = self.frames.pop().expect("checked length");
        match frame {
            Frame::Root(_) => unreachable!("root is always at index 0"),
            Frame::Quote(blocks) => {
                if !blocks.is_empty() {
                    self.push_block(Block::Blockquote { blocks });
                }
            }
            Frame::List { ordered, items } => {
                if !items.is_empty() {
                    self.push_block(Block::List { ordered, items });
                }
            }
            Frame::Item(blocks) => match self.frames.last_mut() {
                Some(Frame::List { items, .. }) => {
                    if !blocks.is_empty() {
                        items.push(blocks);
                    }
                }
                // A stray <li> outside a list: keep its content in place.
                _ => {
                    for block in blocks {
                        self.push_block(block);
                    }
                }
            },
        }
    }

    /// Close frames down to and including the nearest one `matches` accepts.
    /// A closing tag with no open frame of its kind is ignored.
    fn close_until(&mut self, matches: fn(&Frame) -> bool) {
        if !self.frames.iter().skip(1).any(matches) {
            return;
        }
        loop {
            let done = self.frames.last().is_some_and(matches);
            self.close_top();
            if done {
                break;
            }
        }
    }

    fn finish(mut self) -> Vec<Block> {
        while !self.notes.is_empty() {
            self.close_note();
        }
        self.flush();
        while self.frames.len() > 1 {
            self.close_top();
        }
        match self.frames.pop() {
            Some(Frame::Root(blocks)) => blocks,
            _ => Vec::new(),
        }
    }
}

impl Builder {
    fn open_note(&mut self) {
        let outer = std::mem::take(&mut self.runs);
        self.notes.push(OpenNote {
            outer,
            paragraphs: Vec::new(),
        });
    }

    fn note_paragraph(&mut self) {
        let runs = std::mem::take(&mut self.runs);
        if let Some(note) = self.notes.last_mut() {
            let inlines = typeset(runs);
            if !inlines.is_empty() {
                note.paragraphs.push(inlines);
            }
        }
    }

    fn close_note(&mut self) {
        self.note_paragraph();
        let Some(note) = self.notes.pop() else {
            return;
        };
        self.runs = note.outer;
        if !note.paragraphs.is_empty() {
            self.runs.push(RawRun::Note(note.paragraphs));
        }
    }
}

/// Apply typography to raw runs and turn them into trimmed, merged inlines.
/// Each chunk is transformed knowing its neighbours, as Kindling's exporters did
/// do, so a quote next to italic text still curls the right way.
fn typeset(runs: Vec<RawRun>) -> Vec<Inline> {
    let mut inlines: Vec<Inline> = Vec::new();
    let mut prev: Option<char> = None;
    for (i, run) in runs.iter().enumerate() {
        let (text, marks) = match run {
            RawRun::Break => {
                inlines.push(Inline::LineBreak);
                prev = Some('\n');
                continue;
            }
            RawRun::Note(paragraphs) => {
                inlines.push(Inline::Note {
                    paragraphs: paragraphs.clone(),
                });
                continue;
            }
            RawRun::Text(text, marks) => (text, *marks),
        };
        let next = runs[i + 1..]
            .iter()
            .find_map(|r| match r {
                RawRun::Text(t, _) if !t.is_empty() => Some(t.as_str()),
                _ => None,
            })
            .unwrap_or("");
        let text = transform_text_in_context(prev, text, next);
        prev = text.chars().last().or(prev);
        let mut ends = text
            .match_indices(|c| LINE_BREAK_CONTROLS.contains(&c) || c == SOURCE_LINE)
            .map(|(_, c)| c.starts_with(SOURCE_LINE));
        for (j, piece) in text
            .split(|c| LINE_BREAK_CONTROLS.contains(&c) || c == SOURCE_LINE)
            .enumerate()
        {
            if j > 0 {
                inlines.push(if ends.next() == Some(true) {
                    Inline::SourceLine
                } else {
                    Inline::LineBreak
                });
            }
            if piece.is_empty() {
                continue;
            }
            let [bold, italic, strikethrough, underline, small_caps] = marks;
            let next_run = Run {
                text: piece.to_string(),
                italic,
                bold,
                underline,
                strikethrough,
                small_caps,
            };
            match inlines.last_mut() {
                Some(Inline::Text(last)) if last.same_style(&next_run) => {
                    last.text.push_str(&next_run.text)
                }
                _ => inlines.push(Inline::Text(next_run)),
            }
        }
    }
    trim_inlines(inlines)
}

/// Drop line breaks and whitespace at either end. Empty if nothing visible.
fn trim_inlines(mut inlines: Vec<Inline>) -> Vec<Inline> {
    let visible = |inline: &Inline| match inline {
        Inline::Text(r) => !r.text.trim().is_empty(),
        Inline::Note { .. } => true,
        Inline::LineBreak | Inline::SourceLine => false,
    };
    let Some(first) = inlines.iter().position(visible) else {
        return Vec::new();
    };
    let last = inlines.iter().rposition(visible).expect("first exists");
    inlines.truncate(last + 1);
    inlines.drain(..first);
    if let Some(Inline::Text(run)) = inlines.first_mut() {
        run.text = run.text.trim_start().to_string();
    }
    if let Some(Inline::Text(run)) = inlines.last_mut() {
        run.text = run.text.trim_end().to_string();
    }
    inlines
}

/// The text of some inlines with line breaks as `\n`.
pub fn plain_text(inlines: &[Inline]) -> String {
    inlines
        .iter()
        .map(|inline| match inline {
            Inline::Text(run) => run.text.as_str(),
            Inline::LineBreak => "\n",
            Inline::SourceLine => " ",
            Inline::Note { .. } => "",
        })
        .collect()
}

/// Set first-line indents by the book convention described on [`Indent`].
fn apply_indents(blocks: &mut [Block]) {
    let mut after_paragraph = false;
    for block in blocks {
        match block {
            Block::Paragraph { indent, .. } => {
                *indent = if after_paragraph {
                    Indent::FirstLine
                } else {
                    Indent::None
                };
                after_paragraph = true;
                continue;
            }
            Block::Blockquote { blocks } => apply_indents(blocks),
            Block::List { items, .. } => items.iter_mut().for_each(|item| apply_indents(item)),
            Block::Heading { .. } | Block::SceneBreak { .. } | Block::Image { .. } => {}
        }
        after_paragraph = false;
    }
}

/// The span the `.docx` importer writes for small caps. The HTML subset has no small
/// caps mark, so this is the only form that reaches the IR.
const SMALL_CAPS_SPAN: &str = "<span style=\"font-variant: small-caps\">";
const SMALL_CAPS_TAG: &str = "arnora-sc";

/// `html_events` reports tag names only, so give the small-caps span (and the
/// `</span>` that closes it; the importer never nests spans) a tag of its own.
fn mark_small_caps(html: &str) -> std::borrow::Cow<'_, str> {
    if !html.contains(SMALL_CAPS_SPAN) {
        return std::borrow::Cow::Borrowed(html);
    }
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find(SMALL_CAPS_SPAN) {
        out.push_str(&rest[..start]);
        out.push_str("<arnora-sc>");
        rest = &rest[start + SMALL_CAPS_SPAN.len()..];
        match rest.find("</span>") {
            Some(end) => {
                out.push_str(&rest[..end]);
                out.push_str("</arnora-sc>");
                rest = &rest[end + "</span>".len()..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    std::borrow::Cow::Owned(out)
}

/// Parse scene HTML into blocks with typography and indents applied.
/// Tolerates malformed HTML the same way Kindling's exporters did.
pub fn blocks_from_html(html: &str) -> Vec<Block> {
    let mut b = Builder::new();
    for (event, attrs) in html_events_with_attrs(&mark_small_caps(html)) {
        let (tag, ending, empty) = match event {
            HtmlEvent::Text(text) => {
                if !text.is_empty() {
                    let marks = b.current_marks();
                    b.runs.push(RawRun::Text(text, marks));
                }
                continue;
            }
            HtmlEvent::Start(tag) => (tag, false, false),
            HtmlEvent::End(tag) => (tag, true, false),
            HtmlEvent::Empty(tag) => (tag, false, true),
        };
        let mark = match tag.as_str() {
            "strong" | "b" => Some(0),
            "em" | "i" => Some(1),
            "s" | "del" | "strike" => Some(2),
            "u" => Some(3),
            SMALL_CAPS_TAG => Some(4),
            _ => None,
        };
        if let Some(index) = mark {
            if !empty {
                b.marks[index] = if ending {
                    b.marks[index].saturating_sub(1)
                } else {
                    b.marks[index] + 1
                };
            }
            continue;
        }
        match (tag.as_str(), ending) {
            ("br", false) => b.runs.push(RawRun::Break),
            ("arnora-note", false) if !empty => b.open_note(),
            ("arnora-note", true) => b.close_note(),
            ("arnora-np", false) => b.note_paragraph(),
            // Inside a note, block tags only separate its paragraphs.
            (_, _) if !b.notes.is_empty() => {
                if matches!(tag.as_str(), "p" | "div") && ending {
                    b.note_paragraph();
                }
            }
            ("img", false) => {
                let attr = |name: &str| {
                    attrs
                        .iter()
                        .find(|(k, _)| k == name)
                        .map(|(_, v)| v.as_str())
                };
                if let Some(asset) = attr("src").and_then(asset_id) {
                    b.flush();
                    b.push_block(Block::Image {
                        asset,
                        alt: attr("alt").unwrap_or("").trim().to_string(),
                        caption: Vec::new(),
                        width_in: attr("data-width-in")
                            .and_then(|w| w.trim().parse::<f32>().ok())
                            .filter(|w| w.is_finite() && *w > 0.0),
                    });
                }
            }
            ("figure", _) => {
                b.flush();
                b.in_figure = !ending && !empty;
            }
            ("figcaption", false) if !empty => {
                b.flush();
                b.kind = PendingKind::Caption;
            }
            ("figcaption", true) => {
                b.flush();
            }
            ("p" | "div", false) => {
                b.flush();
            }
            // An empty paragraph is a blank line: kept for poetry's stanzas.
            ("p" | "div", true) => {
                if !b.flush() {
                    b.gap = true;
                }
            }
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", _) => {
                b.flush();
                if !ending && !empty {
                    b.kind = PendingKind::Heading(tag.as_bytes()[1] - b'0');
                }
            }
            ("hr", false) => {
                b.flush();
                b.push_block(Block::SceneBreak {
                    overrides: PrintOverrides::default(),
                    scene: None,
                });
            }
            ("blockquote", false) if !empty => {
                b.flush();
                b.frames.push(Frame::Quote(Vec::new()));
            }
            ("blockquote", true) => {
                b.flush();
                b.close_until(|f| matches!(f, Frame::Quote(_)));
            }
            ("ul" | "ol", false) if !empty => {
                b.flush();
                b.frames.push(Frame::List {
                    ordered: tag == "ol",
                    items: Vec::new(),
                });
            }
            ("ul" | "ol", true) => {
                b.flush();
                b.close_until(|f| matches!(f, Frame::List { .. }));
            }
            ("li", false) if !empty => {
                b.flush();
                b.frames.push(Frame::Item(Vec::new()));
            }
            ("li", true) => {
                b.flush();
                b.close_until(|f| matches!(f, Frame::Item(_)));
            }
            _ => {}
        }
    }
    let mut blocks = b.finish();
    apply_indents(&mut blocks);
    blocks
}

// ============================================================================
// Book store → Book IR
// ============================================================================

/// Drop scene breaks at the start or end of a chapter and merge runs of
/// consecutive breaks (keeping the first, with any unset field filled from the
/// ones merged into it), so a `***` typed at a scene's edge never doubles the
/// break between scenes.
fn tidy_scene_breaks(blocks: Vec<Block>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::with_capacity(blocks.len());
    for block in blocks {
        if let Block::SceneBreak { overrides, scene } = block {
            match out.last_mut() {
                None => continue,
                Some(Block::SceneBreak {
                    overrides: kept,
                    scene: kept_scene,
                }) => {
                    *kept = kept.or(overrides);
                    *kept_scene = kept_scene.or(scene);
                    continue;
                }
                Some(_) => {}
            }
        }
        out.push(block);
    }
    if matches!(out.last(), Some(Block::SceneBreak { .. })) {
        out.pop();
    }
    out
}

/// Build the Book IR from the book's parts, chapters and scenes.
pub fn build_book(conn: &Connection, book_id: &Uuid) -> Result<Book, String> {
    let book = crate::db::get_book_by_id(conn, book_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Book not found: {book_id}"))?;
    let flags = print_flags_map(conn, book_id).map_err(|e| e.to_string())?;
    let flag = |target, id| flags.get(&(target, id)).copied().unwrap_or_default();

    let mut sections = Vec::new();
    let mut number = 0;
    for chapter in crate::db::get_chapters(conn, book_id).map_err(|e| e.to_string())? {
        if chapter.is_part {
            sections.push(Section::Part {
                id: chapter.id,
                title: chapter.title,
            });
            continue;
        }
        number += 1;
        let mut blocks = Vec::new();
        let mut first_scene: Option<PrintOverrides> = None;
        for scene in crate::db::get_scenes(conn, &chapter.id).map_err(|e| e.to_string())? {
            let scene_blocks = blocks_from_html(&scene.html);
            if scene_blocks.is_empty() {
                continue;
            }
            let overrides = flag(FlagTarget::Scene, scene.id);
            if first_scene.is_none() {
                first_scene = Some(overrides);
            } else {
                blocks.push(Block::SceneBreak {
                    overrides,
                    scene: Some(scene.id),
                });
            }
            blocks.extend(scene_blocks);
        }
        let mut blocks = tidy_scene_breaks(blocks);
        apply_indents(&mut blocks);
        sections.push(Section::Chapter(ChapterIr {
            id: chapter.id,
            number,
            title: chapter.title,
            overrides: flag(FlagTarget::Chapter, chapter.id).or(first_scene.unwrap_or_default()),
            blocks,
        }));
    }

    Ok(Book {
        book_id: book.id,
        title: book.title,
        author: book.author,
        sections,
    })
}

#[cfg(test)]
#[path = "ir_tests.rs"]
mod tests;
