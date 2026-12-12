//! Reading a `.docx` package into classified paragraphs.
//!
//! Word keeps formatting in named styles (with inheritance through
//! `basedOn`); Google Docs writes few styles and puts most formatting on each
//! run. Both are resolved here the same way: document defaults, then the
//! paragraph style chain, then the character style chain, then the run's own
//! properties, the nearest one winning.
use std::collections::HashMap;
use std::io::Read;

use super::xml::{self, Child, Node};
use super::DocxError;
use crate::db::ImportedImage;
use uuid::Uuid;

/// Upper bound for one decompressed XML part. A long novel's `document.xml`
/// is a few megabytes; this only stops a malicious archive.
const MAX_PART_BYTES: u64 = 256 * 1024 * 1024;

/// Character styles the importer carries into the manuscript.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub small_caps: bool,
}

/// Run properties as written: `None` means "not set here, inherit".
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct RunProps {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    small_caps: Option<bool>,
}

impl RunProps {
    fn over(self, top: RunProps) -> RunProps {
        RunProps {
            bold: top.bold.or(self.bold),
            italic: top.italic.or(self.italic),
            underline: top.underline.or(self.underline),
            strike: top.strike.or(self.strike),
            small_caps: top.small_caps.or(self.small_caps),
        }
    }

    fn marks(self) -> Marks {
        Marks {
            bold: self.bold.unwrap_or(false),
            italic: self.italic.unwrap_or(false),
            underline: self.underline.unwrap_or(false),
            strike: self.strike.unwrap_or(false),
            small_caps: self.small_caps.unwrap_or(false),
        }
    }
}

/// A WordprocessingML on/off property: present with no value, or with any
/// value but an explicit "off", means on.
fn toggle(node: &Node) -> bool {
    !matches!(
        node.attr("val").map(str::to_ascii_lowercase).as_deref(),
        Some("0" | "false" | "off" | "none")
    )
}

fn run_props(rpr: Option<&Node>) -> RunProps {
    let Some(rpr) = rpr else {
        return RunProps::default();
    };
    let get = |name: &str| rpr.child(name).map(toggle);
    let strike = match (get("strike"), get("dstrike")) {
        (None, None) => None,
        (a, b) => Some(a.unwrap_or(false) || b.unwrap_or(false)),
    };
    RunProps {
        bold: get("b"),
        italic: get("i"),
        underline: get("u"),
        strike,
        small_caps: get("smallCaps"),
    }
}

#[derive(Debug, Default, Clone)]
struct Style {
    name: String,
    based_on: Option<String>,
    outline: Option<u8>,
    num_id: Option<String>,
    bottom_border: bool,
    rpr: RunProps,
}

/// Paragraph and character styles by id, plus the document's default run
/// properties.
#[derive(Debug, Default)]
pub(crate) struct Styles {
    styles: HashMap<String, Style>,
    defaults: RunProps,
}

fn has_bottom_border(ppr: &Node) -> bool {
    ppr.child("pBdr")
        .and_then(|b| b.child("bottom"))
        .is_some_and(|b| !matches!(b.attr("val"), Some("nil" | "none")))
}

fn outline_level(ppr: &Node) -> Option<u8> {
    ppr.child_val("outlineLvl")
        .and_then(|v| v.parse::<u8>().ok())
}

impl Styles {
    pub fn parse(xml: &str) -> Styles {
        let root = xml::parse(xml);
        let defaults = run_props(
            root.child("docDefaults")
                .and_then(|d| d.child("rPrDefault"))
                .and_then(|d| d.child("rPr")),
        );
        let mut styles = HashMap::new();
        for node in root.elements().filter(|n| n.name == "style") {
            let Some(id) = node.attr("styleId") else {
                continue;
            };
            let ppr = node.child("pPr");
            styles.insert(
                id.to_string(),
                Style {
                    name: node.child_val("name").unwrap_or(id).to_string(),
                    based_on: node.child_val("basedOn").map(str::to_string),
                    outline: ppr.and_then(outline_level),
                    num_id: ppr
                        .and_then(|p| p.child("numPr"))
                        .and_then(|n| n.child_val("numId"))
                        .map(str::to_string),
                    bottom_border: ppr.is_some_and(has_bottom_border),
                    rpr: run_props(node.child("rPr")),
                },
            );
        }
        Styles { styles, defaults }
    }

    /// The style and its ancestors, nearest first. Stops at cycles.
    fn chain(&self, id: Option<&str>) -> Vec<&Style> {
        let mut out: Vec<&Style> = Vec::new();
        let mut next = id;
        while let Some(id) = next {
            let Some(style) = self.styles.get(id) else {
                break;
            };
            if out.len() > 32 || out.iter().any(|s| std::ptr::eq(*s, style)) {
                break;
            }
            out.push(style);
            next = style.based_on.as_deref();
        }
        out
    }

    fn rpr(&self, id: Option<&str>) -> RunProps {
        self.chain(id)
            .iter()
            .rev()
            .fold(RunProps::default(), |acc, s| acc.over(s.rpr))
    }

    fn name(&self, id: Option<&str>) -> Option<String> {
        self.chain(id).first().map(|s| s.name.to_ascii_lowercase())
    }

    fn outline(&self, id: Option<&str>) -> Option<u8> {
        self.chain(id).iter().find_map(|s| s.outline)
    }

    fn num_id(&self, id: Option<&str>) -> Option<String> {
        self.chain(id).iter().find_map(|s| s.num_id.clone())
    }

    fn bottom_border(&self, id: Option<&str>) -> bool {
        self.chain(id).iter().any(|s| s.bottom_border)
    }
}

/// Which list ids are numbered rather than bulleted.
#[derive(Debug, Default)]
pub(crate) struct Numbering {
    ordered: HashMap<String, bool>,
}

impl Numbering {
    pub fn parse(xml: &str) -> Numbering {
        let root = xml::parse(xml);
        let abstract_ordered: HashMap<&str, bool> = root
            .elements()
            .filter(|n| n.name == "abstractNum")
            .filter_map(|n| {
                let id = n.attr("abstractNumId")?;
                let fmt = n
                    .elements()
                    .find(|l| l.name == "lvl")
                    .and_then(|l| l.child_val("numFmt"))
                    .unwrap_or("bullet");
                Some((id, !matches!(fmt, "bullet" | "none")))
            })
            .collect();
        let ordered = root
            .elements()
            .filter(|n| n.name == "num")
            .filter_map(|n| {
                let id = n.attr("numId")?;
                let abs = n.child_val("abstractNumId")?;
                Some((
                    id.to_string(),
                    abstract_ordered.get(abs).copied().unwrap_or(false),
                ))
            })
            .collect();
        Numbering { ordered }
    }

    fn is_ordered(&self, num_id: &str) -> bool {
        self.ordered.get(num_id).copied().unwrap_or(false)
    }
}

/// An image in the manuscript, stored as one of the document's images.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ImageRef {
    pub id: Uuid,
    pub alt: String,
    /// The width the manuscript shows it at, in inches.
    pub width_in: Option<f32>,
    /// A caption carried with the image (Markdown's title).
    pub caption: Option<String>,
}

/// One piece of a paragraph's content.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Piece {
    Text(String, Marks),
    Break,
    /// Taken out of its paragraph into a figure of its own by
    /// [`split_images`].
    Image(ImageRef),
    /// A footnote or endnote at this place: its paragraphs.
    Note(Vec<Vec<Piece>>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParaKind {
    /// 0 is the `Title` style; 1–9 are Heading 1–9 or an outline level.
    Heading(u8),
    Body,
    Quote,
    ListItem {
        ordered: bool,
    },
    SceneBreak,
    Blank,
    /// One image (its only piece is a [`Piece::Image`]).
    Figure,
    /// A caption, which follows the figure it belongs to.
    Caption,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Paragraph {
    pub kind: ParaKind,
    pub pieces: Vec<Piece>,
}

impl Paragraph {
    pub fn text(&self) -> String {
        let mut out = String::new();
        for piece in &self.pieces {
            match piece {
                Piece::Text(t, _) => out.push_str(t),
                Piece::Break => out.push(' '),
                Piece::Image(_) | Piece::Note(_) => {}
            }
        }
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// What the importer read but did not carry over, shown in the preview.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Dropped {
    pub tracked_changes: u32,
    pub comments: u32,
    pub notes: u32,
    pub images: u32,
    pub tables: u32,
}

#[derive(Debug, Default)]
pub(crate) struct Document {
    pub paragraphs: Vec<Paragraph>,
    pub dropped: Dropped,
    pub title: Option<String>,
    /// The images the paragraphs use, each once.
    pub images: Vec<ImportedImage>,
    /// A cover image the file names apart from its text (an EPUB's
    /// `cover-image`). Word and Markdown put theirs in the text.
    pub cover: Option<ImportedImage>,
}

/// Take the images out of a paragraph: the text (if any is left) stays a
/// paragraph of `kind`, and each image follows as a figure, with its own
/// caption after it when it carries one.
pub(crate) fn split_images(kind: ParaKind, pieces: Vec<Piece>) -> Vec<Paragraph> {
    if !pieces.iter().any(|p| matches!(p, Piece::Image(_))) {
        return vec![Paragraph { kind, pieces }];
    }
    let mut images = Vec::new();
    let mut rest = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Image(image) => images.push(image),
            other => rest.push(other),
        }
    }
    let rest = tidy_pieces(rest);
    let mut out = Vec::new();
    let text = Paragraph { kind, pieces: rest };
    if !text.text().is_empty() {
        out.push(text);
    }
    for image in images {
        let caption = image.caption.clone().filter(|c| !c.trim().is_empty());
        out.push(Paragraph {
            kind: ParaKind::Figure,
            pieces: vec![Piece::Image(image)],
        });
        if let Some(caption) = caption {
            out.push(Paragraph {
                kind: ParaKind::Caption,
                pieces: vec![Piece::Text(caption.trim().to_string(), Marks::default())],
            });
        }
    }
    out
}

/// A paragraph line made only of these (and spaces) is a scene break the
/// writer typed: `***`, `* * *`, `#`, `~`, `⁂`, a dinkus of dots or dashes.
pub(crate) fn is_break_marker(text: &str) -> bool {
    let trimmed = text.trim();
    !trimmed.is_empty()
        && trimmed.chars().count() <= 16
        && trimmed.chars().all(|c| {
            c.is_whitespace()
                || matches!(
                    c,
                    '*' | '#'
                        | '~'
                        | '⁂'
                        | '❦'
                        | '❧'
                        | '☙'
                        | '•'
                        | '·'
                        | '◆'
                        | '◇'
                        | '✦'
                        | '✧'
                        | '✱'
                        | '✻'
                        | '§'
                        | '-'
                        | '–'
                        | '—'
                        | '='
                        | '_'
                        | 'o'
                        | 'O'
                        | '0'
                )
        })
        // "o", "O" and "0" only count with other marker characters around them.
        && trimmed.chars().any(|c| !matches!(c, 'o' | 'O' | '0') && !c.is_whitespace())
}

fn is_scene_break_style(name: &str) -> bool {
    [
        "scene break",
        "scenebreak",
        "separator",
        "section break",
        "dinkus",
        "ornament",
    ]
    .iter()
    .any(|s| name.contains(s))
}

fn is_caption_style(name: &str) -> bool {
    name == "caption" || name.contains("caption")
}

fn is_quote_style(name: &str) -> bool {
    name.contains("quote") || name.contains("block text") || name.contains("epigraph")
}

fn is_toc_style(name: &str) -> bool {
    let compact: String = name.chars().filter(|c| !c.is_whitespace()).collect();
    compact.starts_with("toc")
        && compact[3..].chars().all(|c| c.is_ascii_digit())
        && compact.len() > 3
        || name.starts_with("table of contents")
        || name == "toc heading"
}

fn heading_from_name(name: &str) -> Option<u8> {
    let compact: String = name.chars().filter(|c| !c.is_whitespace()).collect();
    if compact == "title" {
        return Some(0);
    }
    let digits = compact.strip_prefix("heading")?;
    match digits.parse::<u8>() {
        Ok(n @ 1..=9) => Some(n),
        _ => None,
    }
}

/// What a run can point at outside `document.xml`.
#[derive(Debug, Default)]
pub(crate) struct Linked {
    /// Image relationship id → the stored image, `None` for one that can't
    /// be used (a linked file, or a format other than PNG and JPEG).
    pub images: HashMap<String, Option<ImageRef>>,
    pub footnotes: HashMap<String, Vec<Vec<Piece>>>,
    pub endnotes: HashMap<String, Vec<Vec<Piece>>>,
}

struct Walker<'a> {
    styles: &'a Styles,
    numbering: &'a Numbering,
    linked: &'a Linked,
    doc: Document,
}

/// State collected while reading one paragraph's runs.
#[derive(Default)]
struct ParaBuf {
    pieces: Vec<Piece>,
    rule: bool,
    symbol: bool,
    /// A picture was here, kept or not.
    picture: bool,
}

impl ParaBuf {
    fn push_text(&mut self, text: &str, marks: Marks) {
        if text.is_empty() {
            return;
        }
        if let Some(Piece::Text(prev, m)) = self.pieces.last_mut() {
            if *m == marks {
                prev.push_str(text);
                return;
            }
        }
        self.pieces.push(Piece::Text(text.to_string(), marks));
    }
}

impl Walker<'_> {
    fn body(&mut self, node: &Node) {
        for el in node.elements() {
            match el.name.as_str() {
                "p" => self.paragraph(el),
                "tbl" => {
                    self.doc.dropped.tables += 1;
                    self.body_descend(el);
                }
                "sdt" => {
                    let gallery = el
                        .child("sdtPr")
                        .and_then(|p| p.find("docPartGallery"))
                        .and_then(|g| g.attr("val"))
                        .unwrap_or("");
                    if !gallery.to_ascii_lowercase().contains("table of contents") {
                        if let Some(content) = el.child("sdtContent") {
                            self.body(content);
                        }
                    }
                }
                "ins" | "moveTo" => {
                    self.doc.dropped.tracked_changes += 1;
                    self.body(el);
                }
                "del" | "moveFrom" => self.doc.dropped.tracked_changes += 1,
                "customXml" => self.body(el),
                "AlternateContent" => {
                    if let Some(choice) = el.child("Choice") {
                        self.body(choice);
                    }
                }
                _ => {}
            }
        }
    }

    /// Paragraphs inside tables (rows, cells) are read in order, as body text.
    fn body_descend(&mut self, node: &Node) {
        for el in node.elements() {
            match el.name.as_str() {
                "tr" | "tc" | "sdtContent" | "customXml" => self.body_descend(el),
                "sdt" | "p" | "tbl" => self.body(&Node {
                    children: vec![Child::El(el.clone())],
                    ..Node::default()
                }),
                _ => {}
            }
        }
    }

    fn inline(&mut self, node: &Node, para_rpr: RunProps, buf: &mut ParaBuf) {
        for el in node.elements() {
            match el.name.as_str() {
                "r" => self.run(el, para_rpr, buf),
                "ins" | "moveTo" => {
                    self.doc.dropped.tracked_changes += 1;
                    self.inline(el, para_rpr, buf);
                }
                "del" | "moveFrom" => self.doc.dropped.tracked_changes += 1,
                "hyperlink" | "smartTag" | "customXml" | "fldSimple" | "dir" | "bdo" => {
                    self.inline(el, para_rpr, buf)
                }
                "sdt" => {
                    if let Some(content) = el.child("sdtContent") {
                        self.inline(content, para_rpr, buf);
                    }
                }
                "AlternateContent" => {
                    if let Some(choice) = el.child("Choice") {
                        self.inline(choice, para_rpr, buf);
                    }
                }
                _ => {}
            }
        }
    }

    fn run(&mut self, run: &Node, para_rpr: RunProps, buf: &mut ParaBuf) {
        let rpr = run.child("rPr");
        let char_style = rpr.and_then(|r| r.child_val("rStyle"));
        let marks = para_rpr
            .over(self.styles.rpr(char_style))
            .over(run_props(rpr))
            .marks();
        for el in run.elements() {
            match el.name.as_str() {
                "t" => buf.push_text(&el.text(), marks),
                "tab" | "ptab" => buf.push_text("\t", marks),
                "br" => {
                    if !matches!(el.attr("type"), Some("page" | "column")) {
                        buf.pieces.push(Piece::Break);
                    }
                }
                "cr" => buf.pieces.push(Piece::Break),
                "noBreakHyphen" => buf.push_text("-", marks),
                "softHyphen" => buf.push_text("\u{00AD}", marks),
                "sym" => buf.symbol = true,
                "footnoteReference" | "endnoteReference" => {
                    let notes = if el.name == "footnoteReference" {
                        &self.linked.footnotes
                    } else {
                        &self.linked.endnotes
                    };
                    match el.attr("id").and_then(|id| notes.get(id)) {
                        Some(note) => buf.pieces.push(Piece::Note(note.clone())),
                        None => self.doc.dropped.notes += 1,
                    }
                }
                "commentReference" => self.doc.dropped.comments += 1,
                "drawing" => self.image(el, buf),
                "object" => self.doc.dropped.images += 1,
                "pict" => {
                    if el
                        .find("rect")
                        .and_then(|r| r.attr("hr"))
                        .is_some_and(|v| matches!(v, "t" | "true"))
                    {
                        buf.rule = true;
                    } else {
                        self.image(el, buf);
                    }
                }
                "AlternateContent" => {
                    let choice = el.child("Choice");
                    match choice.and_then(|c| c.find("drawing").or_else(|| c.find("pict"))) {
                        Some(found) => self.image(found, buf),
                        None if el.find("drawing").is_some() || el.find("pict").is_some() => {
                            self.doc.dropped.images += 1;
                        }
                        None => {}
                    }
                }
                _ => {}
            }
        }
    }

    /// A `w:drawing` (or an older VML `w:pict`): the picture it shows, with
    /// its alt text and the width Word gives it.
    fn image(&mut self, el: &Node, buf: &mut ParaBuf) {
        buf.picture = true;
        let rel = el
            .find("blip")
            .and_then(|b| b.attr("embed"))
            .or_else(|| el.find("imagedata").and_then(|i| i.attr("id")));
        let Some(Some(image)) = rel.and_then(|r| self.linked.images.get(r)) else {
            self.doc.dropped.images += 1;
            return;
        };
        let props = el.find("docPr");
        let alt = props
            .and_then(|p| p.attr("descr").filter(|d| !d.trim().is_empty()))
            .or_else(|| props.and_then(|p| p.attr("title")))
            .unwrap_or("")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        // English Metric Units: 914,400 to the inch.
        let width_in = el
            .find("extent")
            .and_then(|e| e.attr("cx"))
            .and_then(|cx| cx.parse::<f64>().ok())
            .map(|cx| (cx / 914_400.0) as f32)
            .filter(|w| *w > 0.05);
        buf.pieces.push(Piece::Image(ImageRef {
            alt,
            width_in,
            ..image.clone()
        }));
    }

    fn paragraph(&mut self, p: &Node) {
        let ppr = p.child("pPr");
        let style_id = ppr.and_then(|p| p.child_val("pStyle"));
        let style_name = self.styles.name(style_id).unwrap_or_default();
        if is_toc_style(&style_name) {
            return;
        }
        let para_rpr = self.styles.defaults.over(self.styles.rpr(style_id));
        let mut buf = ParaBuf::default();
        self.inline(p, para_rpr, &mut buf);

        let pieces = tidy_pieces(buf.pieces);
        let text = Paragraph {
            kind: ParaKind::Body,
            pieces: pieces.clone(),
        }
        .text();
        let border = ppr.is_some_and(has_bottom_border) || self.styles.bottom_border(style_id);

        let heading = heading_from_name(&style_name).or_else(|| {
            ppr.and_then(outline_level)
                .or_else(|| self.styles.outline(style_id))
                .filter(|l| *l < 9)
                .map(|l| l + 1)
        });
        let num_id = ppr
            .and_then(|p| p.child("numPr"))
            .and_then(|n| n.child_val("numId"))
            .map(str::to_string)
            .or_else(|| self.styles.num_id(style_id))
            .filter(|id| id != "0");

        let has_image = pieces.iter().any(|p| matches!(p, Piece::Image(_)));
        // A paragraph that only held pictures that couldn't be kept is not a
        // blank line.
        if text.is_empty() && buf.picture && !has_image {
            return;
        }
        let kind = if is_scene_break_style(&style_name) && !has_image {
            ParaKind::SceneBreak
        } else if text.is_empty() && has_image {
            ParaKind::Body
        } else if is_caption_style(&style_name) && !text.is_empty() {
            ParaKind::Caption
        } else if text.is_empty() {
            if buf.rule || buf.symbol || border {
                ParaKind::SceneBreak
            } else {
                ParaKind::Blank
            }
        } else if let Some(level) = heading {
            ParaKind::Heading(level)
        } else if is_break_marker(&text) {
            ParaKind::SceneBreak
        } else if let Some(id) = num_id {
            ParaKind::ListItem {
                ordered: self.numbering.is_ordered(&id),
            }
        } else if is_quote_style(&style_name) {
            ParaKind::Quote
        } else {
            ParaKind::Body
        };
        self.doc.paragraphs.extend(split_images(kind, pieces));
    }
}

/// Trim leading and trailing whitespace (manuscripts often indent with a tab
/// or spaces) and turn the remaining tabs into spaces.
pub(crate) fn tidy_pieces(pieces: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = pieces
        .into_iter()
        .map(|p| match p {
            Piece::Text(t, m) => Piece::Text(t.replace('\t', " "), m),
            other => other,
        })
        .collect();
    while let Some(first) = out.first_mut() {
        match first {
            Piece::Image(_) | Piece::Note(_) => break,
            Piece::Break => {
                out.remove(0);
            }
            Piece::Text(t, _) => {
                let trimmed = t.trim_start().to_string();
                if trimmed.is_empty() {
                    out.remove(0);
                } else {
                    *t = trimmed;
                    break;
                }
            }
        }
    }
    while let Some(last) = out.last_mut() {
        match last {
            Piece::Image(_) | Piece::Note(_) => break,
            Piece::Break => {
                out.pop();
            }
            Piece::Text(t, _) => {
                let trimmed = t.trim_end().to_string();
                if trimmed.is_empty() {
                    out.pop();
                } else {
                    *t = trimmed;
                    break;
                }
            }
        }
    }
    out
}

/// Upper bound for one image in the package.
pub(crate) const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;

pub(crate) fn read_bytes<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
    limit: u64,
) -> Result<Option<Vec<u8>>, DocxError> {
    let file = match archive.by_name(name) {
        Ok(file) => file,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(DocxError::Archive(e.to_string())),
    };
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| DocxError::Archive(e.to_string()))?;
    if bytes.len() as u64 > limit {
        return Err(DocxError::TooLarge(name.to_string()));
    }
    Ok(Some(bytes))
}

/// A relationship target as a part name: relative to `dir` unless it
/// starts with `/`, with `..` steps resolved.
pub(crate) fn part_name(dir: &str, target: &str) -> String {
    let joined = match target.strip_prefix('/') {
        Some(absolute) => absolute.to_string(),
        None => format!("{dir}/{target}"),
    };
    let mut parts: Vec<&str> = Vec::new();
    for piece in joined.split('/') {
        match piece {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// The main part's images by relationship id, read and stored once each.
fn read_images<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    main: &str,
    images: &mut Vec<ImportedImage>,
) -> Result<HashMap<String, Option<ImageRef>>, DocxError> {
    let (dir, file) = main.rsplit_once('/').unwrap_or(("", main));
    let rels_name = if dir.is_empty() {
        format!("_rels/{file}.rels")
    } else {
        format!("{dir}/_rels/{file}.rels")
    };
    let mut out = HashMap::new();
    let Some(rels) = read_part(archive, &rels_name)? else {
        return Ok(out);
    };
    for rel in xml::parse(&rels).elements() {
        let (Some(id), Some(target)) = (rel.attr("Id"), rel.attr("Target")) else {
            continue;
        };
        if !rel.attr("Type").is_some_and(|t| t.ends_with("/image")) {
            continue;
        }
        let image = if rel.attr("TargetMode") == Some("External") {
            None
        } else {
            let name = part_name(dir, target);
            read_bytes(archive, &name, MAX_IMAGE_BYTES)?.and_then(|bytes| {
                let file_name = name.rsplit('/').next().unwrap_or(&name).to_string();
                ImportedImage::new(file_name, bytes)
            })
        };
        let image = image.map(|image| {
            let id = image.id;
            if !images.iter().any(|i| i.id == id) {
                images.push(image);
            }
            ImageRef {
                id,
                alt: String::new(),
                width_in: None,
                caption: None,
            }
        });
        out.insert(id.to_string(), image);
    }
    Ok(out)
}

/// Footnotes or endnotes (`footnotes.xml` / `endnotes.xml`) by id, each as
/// its paragraphs. Word's separator notes are skipped.
fn read_notes(
    xml: &str,
    styles: &Styles,
    numbering: &Numbering,
    linked: &Linked,
) -> HashMap<String, Vec<Vec<Piece>>> {
    let root = xml::parse(xml);
    let mut walker = Walker {
        styles,
        numbering,
        linked,
        doc: Document::default(),
    };
    let mut out = HashMap::new();
    for note in root.elements() {
        let Some(id) = note.attr("id") else { continue };
        if note.attr("type").is_some_and(|t| t != "normal") {
            continue;
        }
        let mut paragraphs = Vec::new();
        for p in note.elements().filter(|e| e.name == "p") {
            let style_id = p.child("pPr").and_then(|pp| pp.child_val("pStyle"));
            let para_rpr = styles.defaults.over(styles.rpr(style_id));
            let mut buf = ParaBuf::default();
            walker.inline(p, para_rpr, &mut buf);
            let pieces: Vec<Piece> = tidy_pieces(buf.pieces)
                .into_iter()
                // A note inside a note, or a picture in one, has nowhere to go.
                .filter(|p| !matches!(p, Piece::Note(_) | Piece::Image(_)))
                .collect();
            if pieces
                .iter()
                .any(|p| matches!(p, Piece::Text(t, _) if !t.trim().is_empty()))
            {
                paragraphs.push(pieces);
            }
        }
        if !paragraphs.is_empty() {
            out.insert(id.to_string(), paragraphs);
        }
    }
    out
}

pub(crate) fn read_part<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
) -> Result<Option<String>, DocxError> {
    let file = match archive.by_name(name) {
        Ok(file) => file,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(DocxError::Archive(e.to_string())),
    };
    let mut bytes = Vec::new();
    file.take(MAX_PART_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| DocxError::Archive(e.to_string()))?;
    if bytes.len() as u64 > MAX_PART_BYTES {
        return Err(DocxError::TooLarge(name.to_string()));
    }
    let text = String::from_utf8_lossy(&bytes);
    Ok(Some(text.trim_start_matches('\u{feff}').to_string()))
}

/// The main document part's name, from the package relationships. Almost
/// always `word/document.xml`, but the package format allows any name.
fn main_part(rels: Option<&str>) -> String {
    rels.map(xml::parse)
        .and_then(|root| {
            root.elements()
                .find(|r| {
                    r.attr("Type")
                        .is_some_and(|t| t.ends_with("/officeDocument"))
                })
                .and_then(|r| r.attr("Target"))
                .map(|t| t.trim_start_matches('/').to_string())
        })
        .unwrap_or_else(|| "word/document.xml".to_string())
}

/// Read and classify every paragraph of a `.docx` file's bytes.
pub(crate) fn read_document(bytes: &[u8]) -> Result<Document, DocxError> {
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| DocxError::NotDocx)?;
    let rels = read_part(&mut archive, "_rels/.rels")?;
    let main = main_part(rels.as_deref());
    let document = read_part(&mut archive, &main)?.ok_or(DocxError::NotDocx)?;
    let dir = main.rsplit_once('/').map(|(d, _)| d).unwrap_or("word");
    let styles = read_part(&mut archive, &format!("{dir}/styles.xml"))?
        .map(|x| Styles::parse(&x))
        .unwrap_or_default();
    let numbering = read_part(&mut archive, &format!("{dir}/numbering.xml"))?
        .map(|x| Numbering::parse(&x))
        .unwrap_or_default();
    let title = read_part(&mut archive, "docProps/core.xml")?
        .and_then(|x| xml::parse(&x).child("title").map(|t| t.text()))
        .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|t| !t.is_empty());

    let mut images = Vec::new();
    let mut linked = Linked {
        images: read_images(&mut archive, &main, &mut images)?,
        ..Linked::default()
    };
    // Notes come after the images, which they never use.
    for (part, footnotes) in [("footnotes.xml", true), ("endnotes.xml", false)] {
        if let Some(xml) = read_part(&mut archive, &format!("{dir}/{part}"))? {
            let notes = read_notes(&xml, &styles, &numbering, &linked);
            if footnotes {
                linked.footnotes = notes;
            } else {
                linked.endnotes = notes;
            }
        }
    }

    let mut doc = parse_document_xml(&document, &styles, &numbering, &linked);
    doc.title = title;
    // Keep only the images the text uses.
    doc.images = images
        .into_iter()
        .filter(|image| {
            doc.paragraphs.iter().any(|p| {
                p.pieces
                    .iter()
                    .any(|piece| matches!(piece, Piece::Image(i) if i.id == image.id))
            })
        })
        .collect();
    Ok(doc)
}

pub(crate) fn parse_document_xml(
    xml: &str,
    styles: &Styles,
    numbering: &Numbering,
    linked: &Linked,
) -> Document {
    let root = xml::parse(xml);
    let mut walker = Walker {
        styles,
        numbering,
        linked,
        doc: Document::default(),
    };
    if let Some(body) = root.find("body") {
        walker.body(body);
    }
    walker.doc
}
