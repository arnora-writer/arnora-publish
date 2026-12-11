//! The narrator's manuscript: the book's text as a folder of plain text files,
//! one per chapter in reading order, with opening and closing credits, and
//! optionally the same script as one Word file.
//!
//! It reads the same Book IR as print and the EPUB, so the words are exactly
//! the book's. Print-only matter (title pages, copyright, contents, Also by,
//! newsletter) is left out, scene breaks become a `[PAUSE]` line, pictures a
//! bracketed note, and notes are numbered in the text and read after each
//! chapter. Nothing is generated beyond the credits, and nothing leaves the
//! computer.

use super::ir::{Block, Inline, Section};
use super::print_layout::{is_generic_title, number_in_words, series_line, PrintInputs};
use crate::db::publish::{ChapterNumberStyle, MatterItem, MatterKind, Placement};
use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The line a narrator sees where the book has a scene break.
pub const PAUSE: &str = "[PAUSE]";

/// A run of text, with the emphasis the Word script keeps.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Span {
    pub text: String,
    pub italic: bool,
    pub bold: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParaKind {
    Text,
    /// A subheading inside a chapter.
    Heading,
    /// Read as a quotation (indented in the Word script).
    Quote,
    /// An instruction for the narrator, not book text: `[PAUSE]`, a picture.
    Direction,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Para {
    pub kind: ParaKind,
    /// A line break inside the paragraph is a `\n` in a span.
    pub spans: Vec<Span>,
}

impl Para {
    fn plain(kind: ParaKind, text: impl Into<String>) -> Self {
        Self {
            kind,
            spans: vec![Span {
                text: text.into(),
                ..Default::default()
            }],
        }
    }

    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }
}

/// One file of the script.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// For the file name: "Chapter One", "Opening Credits".
    pub name: String,
    /// The lines the narrator announces first, e.g. "Chapter One" and the
    /// chapter's title.
    pub heading: Vec<String>,
    pub paras: Vec<Para>,
}

impl Part {
    pub fn text(&self) -> String {
        let mut out: Vec<String> = self.heading.clone();
        if !out.is_empty() && !self.paras.is_empty() {
            out.push(String::new());
        }
        if !self.paras.is_empty() {
            let body: Vec<String> = self.paras.iter().map(Para::text).collect();
            out.push(body.join("\n\n"));
        }
        let mut text = out.join("\n");
        text.push('\n');
        text
    }

    fn words(&self) -> usize {
        self.paras
            .iter()
            .filter(|p| p.kind != ParaKind::Direction)
            .map(|p| p.text().split_whitespace().count())
            .sum::<usize>()
            + self
                .heading
                .iter()
                .map(|h| h.split_whitespace().count())
                .sum::<usize>()
    }
}

/// Collects a chapter's notes while its text is read.
#[derive(Default)]
struct Notes(Vec<Vec<Vec<Inline>>>);

fn spans(inlines: &[Inline], notes: &mut Notes, out: &mut Vec<Span>) {
    for inline in inlines {
        match inline {
            Inline::Text(run) => out.push(Span {
                text: run.text.clone(),
                italic: run.italic,
                bold: run.bold,
            }),
            Inline::LineBreak => out.push(Span {
                text: "\n".into(),
                ..Default::default()
            }),
            Inline::SourceLine => out.push(Span {
                text: " ".into(),
                ..Default::default()
            }),
            Inline::Note { paragraphs } => {
                notes.0.push(paragraphs.clone());
                out.push(Span {
                    text: format!("[{}]", notes.0.len()),
                    ..Default::default()
                });
            }
        }
    }
}

fn para(kind: ParaKind, inlines: &[Inline], notes: &mut Notes) -> Option<Para> {
    let mut out = Vec::new();
    spans(inlines, notes, &mut out);
    let p = Para { kind, spans: out };
    (!p.text().trim().is_empty()).then_some(p)
}

/// Verse keeps its source line ends as line breaks.
fn verse_para(inlines: &[Inline], notes: &mut Notes) -> Option<Para> {
    let lines: Vec<Inline> = inlines
        .iter()
        .map(|i| match i {
            Inline::SourceLine => Inline::LineBreak,
            other => other.clone(),
        })
        .collect();
    para(ParaKind::Text, &lines, notes)
}

fn blocks(bs: &[Block], kind: ParaKind, verse: bool, notes: &mut Notes, out: &mut Vec<Para>) {
    for b in bs {
        match b {
            Block::Paragraph { inlines, .. } => {
                let p = if verse {
                    verse_para(inlines, notes)
                } else {
                    para(kind, inlines, notes)
                };
                out.extend(p);
            }
            Block::Heading { inlines, .. } => out.extend(para(ParaKind::Heading, inlines, notes)),
            Block::SceneBreak { .. } => {
                // Two pauses in a row, or one at the very start, say nothing more.
                if out.last().is_some_and(|p| p.text() != PAUSE) {
                    out.push(Para::plain(ParaKind::Direction, PAUSE));
                }
            }
            Block::Blockquote { blocks: inner } => {
                blocks(inner, ParaKind::Quote, verse, notes, out)
            }
            Block::List { ordered, items } => {
                for (i, item) in items.iter().enumerate() {
                    let start = out.len();
                    blocks(item, kind, verse, notes, out);
                    if let Some(first) = out.get_mut(start) {
                        let mark = if *ordered {
                            format!("{}. ", i + 1)
                        } else {
                            "• ".to_string()
                        };
                        first.spans.insert(
                            0,
                            Span {
                                text: mark,
                                ..Default::default()
                            },
                        );
                    }
                }
            }
            Block::Image { alt, caption, .. } => {
                let mut c = Vec::new();
                spans(caption, notes, &mut c);
                let caption: String = c.iter().map(|s| s.text.as_str()).collect();
                let about = [caption.trim(), alt.trim()]
                    .into_iter()
                    .find(|t| !t.is_empty())
                    .map(|t| format!("[Picture: {t}]"))
                    .unwrap_or_else(|| "[Picture]".into());
                out.push(Para::plain(ParaKind::Direction, about));
            }
        }
    }
    while out.last().is_some_and(|p| p.text() == PAUSE) {
        out.pop();
    }
}

/// The chapter's notes, read after its text.
fn notes_paras(notes: Notes, out: &mut Vec<Para>) {
    if notes.0.is_empty() {
        return;
    }
    out.push(Para::plain(ParaKind::Heading, "Notes"));
    for (i, paragraphs) in notes.0.into_iter().enumerate() {
        let mut inner = Notes::default();
        for (j, p) in paragraphs.iter().enumerate() {
            if let Some(mut p) = para(ParaKind::Text, p, &mut inner) {
                if j == 0 {
                    p.spans.insert(
                        0,
                        Span {
                            text: format!("{}. ", i + 1),
                            ..Default::default()
                        },
                    );
                }
                out.push(p);
            }
        }
    }
}

/// Matter a listener hears. Title pages, copyright, contents, book lists and
/// the newsletter are for the page only.
fn spoken(kind: MatterKind) -> bool {
    matches!(
        kind,
        MatterKind::Dedication
            | MatterKind::Epigraph
            | MatterKind::Acknowledgments
            | MatterKind::AboutAuthor
            | MatterKind::Custom
    )
}

fn matter_name(item: &MatterItem) -> String {
    if let Some(t) = item
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        return t.to_string();
    }
    match item.kind {
        MatterKind::Dedication => "Dedication",
        MatterKind::Epigraph => "Epigraph",
        MatterKind::Acknowledgments => "Acknowledgments",
        MatterKind::AboutAuthor => "About the Author",
        _ => "Page",
    }
    .to_string()
}

fn matter_part(inputs: &PrintInputs, item: &MatterItem) -> Option<Part> {
    let mut html = item.content_html.clone();
    if item.kind == MatterKind::AboutAuthor && super::ir::blocks_from_html(&html).is_empty() {
        html = inputs
            .profile
            .as_ref()
            .and_then(|p| p.bio_html.clone())
            .unwrap_or_default();
    }
    let mut paras = Vec::new();
    let mut notes = Notes::default();
    blocks(
        &super::ir::blocks_from_html(&html),
        ParaKind::Text,
        false,
        &mut notes,
        &mut paras,
    );
    notes_paras(notes, &mut paras);
    if paras.is_empty() {
        return None;
    }
    let name = matter_name(item);
    // A dedication or epigraph is read without announcing it.
    let heading = match item.kind {
        MatterKind::Dedication | MatterKind::Epigraph => Vec::new(),
        _ => vec![name.clone()],
    };
    Some(Part {
        name,
        heading,
        paras,
    })
}

fn matter_parts(inputs: &PrintInputs, placement: Placement) -> Vec<Part> {
    let mut items: Vec<&MatterItem> = inputs
        .matter
        .iter()
        .filter(|m| m.in_edition(&inputs.edition.id) && m.placement == placement && spoken(m.kind))
        .collect();
    items.sort_by_key(|m| m.position);
    items
        .into_iter()
        .filter_map(|m| matter_part(inputs, m))
        .collect()
}

fn credit_name(narrator: Option<&str>) -> String {
    narrator
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("[narrator's name]")
        .to_string()
}

fn opening_credits(inputs: &PrintInputs, narrator: Option<&str>) -> Part {
    let title = inputs.title();
    let author = inputs.author();
    let mut lines = vec![match inputs
        .edition
        .subtitle
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(sub) => format!("{title}: {sub}."),
        None => format!("{title}."),
    }];
    if let Some(series) = series_line(inputs) {
        lines.push(format!("{series}."));
    }
    if !author.is_empty() {
        lines.push(format!("Written by {author}."));
    }
    lines.push(format!("Narrated by {}.", credit_name(narrator)));
    Part {
        name: "Opening Credits".into(),
        heading: Vec::new(),
        paras: lines
            .into_iter()
            .map(|l| Para::plain(ParaKind::Text, l))
            .collect(),
    }
}

fn closing_credits(inputs: &PrintInputs, narrator: Option<&str>) -> Part {
    let title = inputs.title();
    let author = inputs.author();
    let mut lines = vec![if author.is_empty() {
        format!("This has been {title}.")
    } else {
        format!("This has been {title}, written by {author}.")
    }];
    lines.push(format!("Narrated by {}.", credit_name(narrator)));
    if !author.is_empty() {
        lines.push(format!("Copyright {} by {author}.", inputs.year));
    }
    Part {
        name: "Closing Credits".into(),
        heading: Vec::new(),
        paras: lines
            .into_iter()
            .map(|l| Para::plain(ParaKind::Text, l))
            .collect(),
    }
}

/// Titles read as they are, never as a numbered chapter.
const UNNUMBERED: [&str; 9] = [
    "prologue",
    "epilogue",
    "interlude",
    "afterword",
    "foreword",
    "introduction",
    "preface",
    "coda",
    "postscript",
];

fn is_unnumbered(title: &str) -> bool {
    let first = title
        .trim()
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or("")
        .to_lowercase();
    UNNUMBERED.contains(&first.as_str())
}

/// The whole script, in reading order.
pub fn build_script(inputs: &PrintInputs, narrator: Option<&str>) -> Vec<Part> {
    let mut parts = vec![opening_credits(inputs, narrator)];
    parts.extend(matter_parts(inputs, Placement::Front));
    let style = inputs.preset.chapter_number_style;
    let verse = inputs.preset.verse;
    // Chapters are counted for the listener: a prologue or epilogue isn't one.
    let mut count = 0;
    for section in &inputs.book.sections {
        match section {
            Section::Part { title, .. } => parts.push(Part {
                name: title.trim().to_string(),
                heading: vec![title.trim().to_string()],
                paras: Vec::new(),
            }),
            Section::Chapter(ch) => {
                let numbered = matches!(
                    style,
                    ChapterNumberStyle::Word | ChapterNumberStyle::Numeral
                );
                let title = ch.title.trim();
                let unnumbered = is_unnumbered(title);
                if !unnumbered {
                    count += 1;
                }
                let number = format!("Chapter {}", number_in_words(count));
                let generic = !unnumbered && is_generic_title(title, ch.number);
                let mut heading = Vec::new();
                if !unnumbered && (numbered || generic || title.is_empty()) {
                    heading.push(number.clone());
                }
                if !generic && !title.is_empty() {
                    heading.push(title.to_string());
                }
                let mut paras = Vec::new();
                let mut notes = Notes::default();
                blocks(&ch.blocks, ParaKind::Text, verse, &mut notes, &mut paras);
                notes_paras(notes, &mut paras);
                parts.push(Part {
                    name: heading.join(" - "),
                    heading,
                    paras,
                });
            }
        }
    }
    parts.extend(matter_parts(inputs, Placement::Back));
    parts.push(closing_credits(inputs, narrator));
    parts
}

// ============================================================================
// Files
// ============================================================================

/// A file name part that is safe on every desktop system.
fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let squeezed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed: String = squeezed
        .trim_matches(|c: char| c == '.' || c.is_whitespace())
        .chars()
        .take(60)
        .collect();
    if trimmed.trim().is_empty() {
        "Untitled".into()
    } else {
        trimmed.trim().to_string()
    }
}

/// "03 - Chapter Three - The Baker's Question.txt"
pub fn file_names(parts: &[Part]) -> Vec<String> {
    let width = parts.len().saturating_sub(1).to_string().len().max(2);
    parts
        .iter()
        .enumerate()
        .map(|(i, p)| format!("{i:0width$} - {}.txt", safe_name(&p.name)))
        .collect()
}

/// A file this export wrote before: "NN - Name.txt".
fn is_ours(name: &str) -> bool {
    let Some(rest) = name.strip_suffix(".txt") else {
        return false;
    };
    let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    digits >= 2 && rest[digits..].starts_with(" - ")
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NarrationReport {
    pub folder: String,
    pub files: Vec<String>,
    pub docx_path: Option<String>,
    pub word_count: usize,
}

/// Write the script into `<parent>/<title> - narration/`, replacing the text
/// files an earlier export wrote there.
pub fn write_narration(
    inputs: &PrintInputs,
    parent: &Path,
    narrator: Option<&str>,
    docx: bool,
) -> Result<NarrationReport, String> {
    let parts = build_script(inputs, narrator);
    let title = safe_name(&inputs.title());
    let folder: PathBuf = parent.join(format!("{title} - narration"));
    std::fs::create_dir_all(&folder)
        .map_err(|e| format!("Couldn't make {}: {e}", folder.display()))?;
    if let Ok(entries) = std::fs::read_dir(&folder) {
        for entry in entries.flatten() {
            if entry.file_name().to_str().is_some_and(is_ours) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    let names = file_names(&parts);
    for (part, name) in parts.iter().zip(&names) {
        let path = folder.join(name);
        std::fs::write(&path, part.text())
            .map_err(|e| format!("Couldn't write {}: {e}", path.display()))?;
    }
    let docx_path = if docx {
        let path = folder.join(format!("{title} - narration script.docx"));
        write_docx(&parts, &inputs.title(), &path)?;
        Some(path.display().to_string())
    } else {
        None
    };
    Ok(NarrationReport {
        folder: folder.display().to_string(),
        files: names,
        docx_path,
        word_count: parts.iter().map(Part::words).sum(),
    })
}

// ============================================================================
// Word
// ============================================================================

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn run_xml(span: &Span) -> String {
    let mut props = String::new();
    if span.bold {
        props.push_str("<w:b/>");
    }
    if span.italic {
        props.push_str("<w:i/>");
    }
    let props = if props.is_empty() {
        String::new()
    } else {
        format!("<w:rPr>{props}</w:rPr>")
    };
    let body: Vec<String> = span
        .text
        .split('\n')
        .map(|t| {
            if t.is_empty() {
                String::new()
            } else {
                format!("<w:t xml:space=\"preserve\">{}</w:t>", xml_escape(t))
            }
        })
        .collect();
    format!("<w:r>{props}{}</w:r>", body.join("<w:br/>"))
}

fn para_xml(style: Option<&str>, page_break: bool, runs: &str) -> String {
    let mut props = String::new();
    if let Some(s) = style {
        props.push_str(&format!("<w:pStyle w:val=\"{s}\"/>"));
    }
    if page_break {
        props.push_str("<w:pageBreakBefore/>");
    }
    let props = if props.is_empty() {
        String::new()
    } else {
        format!("<w:pPr>{props}</w:pPr>")
    };
    format!("<w:p>{props}{runs}</w:p>")
}

/// The script as one Word document: each part starts a page with its
/// heading, emphasis is kept, and directions are set apart.
pub fn docx_bytes(parts: &[Part], title: &str) -> Result<Vec<u8>, String> {
    let mut body = String::new();
    for (i, part) in parts.iter().enumerate() {
        let heading = if part.heading.is_empty() {
            part.name.clone()
        } else {
            part.heading.join(": ")
        };
        let run = run_xml(&Span {
            text: heading,
            ..Default::default()
        });
        body.push_str(&para_xml(Some("Heading1"), i > 0, &run));
        for p in &part.paras {
            let runs: String = p.spans.iter().map(run_xml).collect();
            let style = match p.kind {
                ParaKind::Text => None,
                ParaKind::Heading => Some("Heading2"),
                ParaKind::Quote => Some("Quote"),
                ParaKind::Direction => Some("Direction"),
            };
            body.push_str(&para_xml(style, false, &runs));
        }
    }
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}\
<w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/></w:sectPr>\
</w:body></w:document>"
    );
    let core = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{} - narration script</dc:title></cp:coreProperties>",
        xml_escape(title)
    );
    let files: [(&str, String); 6] = [
        ("[Content_Types].xml", CONTENT_TYPES.to_string()),
        ("_rels/.rels", ROOT_RELS.to_string()),
        ("docProps/core.xml", core),
        ("word/_rels/document.xml.rels", DOC_RELS.to_string()),
        ("word/styles.xml", STYLES.to_string()),
        ("word/document.xml", document),
    ];
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, content) in files {
        zip.start_file(name, options).map_err(|e| e.to_string())?;
        zip.write_all(content.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    Ok(zip.finish().map_err(|e| e.to_string())?.into_inner())
}

fn write_docx(parts: &[Part], title: &str, path: &Path) -> Result<(), String> {
    std::fs::write(path, docx_bytes(parts, title)?)
        .map_err(|e| format!("Couldn't write {}: {e}", path.display()))
}

const CONTENT_TYPES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\
<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
</Types>";

const ROOT_RELS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
</Relationships>";

const DOC_RELS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\
</Relationships>";

/// Large, double-spaced text: a script is read from a screen or a stand.
const STYLES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Georgia\" w:hAnsi=\"Georgia\" w:cs=\"Georgia\"/><w:sz w:val=\"28\"/></w:rPr></w:rPrDefault>\
<w:pPrDefault><w:pPr><w:spacing w:after=\"240\" w:line=\"480\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:pPr><w:keepNext/><w:spacing w:after=\"480\"/><w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"36\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading2\"><w:name w:val=\"heading 2\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:pPr><w:keepNext/><w:outlineLvl w:val=\"1\"/></w:pPr><w:rPr><w:b/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Quote\"><w:name w:val=\"Quote\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:ind w:left=\"720\" w:right=\"720\"/></w:pPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Direction\"><w:name w:val=\"Direction\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:rPr><w:b/><w:color w:val=\"7A5C00\"/></w:rPr></w:style>\
</w:styles>";

/// Write the narrator's manuscript for an edition (print or ebook: the
/// edition decides the title, pen name and matter) into `folder`.
#[tauri::command]
pub async fn export_narration(
    edition_id: String,
    folder: String,
    narrator: Option<String>,
    docx: bool,
    state: tauri::State<'_, crate::commands::AppState>,
) -> Result<NarrationReport, String> {
    use chrono::Datelike;
    let id = uuid::Uuid::parse_str(&edition_id).map_err(|e| format!("Invalid id: {e}"))?;
    let year = chrono::Utc::now().year();
    let inputs = state.with_book(|book| {
        let edition = crate::db::publish::get_edition(&book.conn, &id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("Edition not found: {id}"))?;
        super::print_pdf::gather_edition(&book.conn, edition, (0.0, 0.0), year)
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        write_narration(&inputs, Path::new(&folder), narrator.as_deref(), docx)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
#[path = "narration_tests.rs"]
mod tests;
