//! EPUB manuscript reader. Reads a DRM-free EPUB 2 or 3 (as exported by a
//! formatting or writing app) into the same classified paragraphs as a Word
//! file, so the outline, mapping preview and scene HTML are shared.
//!
//! The book's own table of contents decides where chapters start: each
//! contents entry becomes a heading at its place in the text, nested entries
//! one level down, and the chapter's own title lines in the text are dropped
//! so the title isn't printed twice. Without a usable table of contents, the
//! `h1`–`h6` headings in the text are used instead.
//!
//! Front and back matter (title page, copyright, contents, "Also by", and so
//! on) is left out by default, since Arnora Publish builds those for each
//! edition; the writer can bring any section back in the preview. Footnotes
//! and endnotes linked from the text become notes at their reference.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Cursor;

use super::markdown::percent_decode;
use super::read::{
    is_break_marker, part_name, read_bytes, read_part, split_images, tidy_pieces, Document,
    ImageRef, Marks, ParaKind, Paragraph, Piece, MAX_IMAGE_BYTES,
};
use super::xml::{self, Child, Node};
use super::{chapter_line, part_line, DocxError, HeadingRole};
use crate::db::ImportedImage;
use crate::parsers::matter::SectionRole;

type Zip<'b> = zip::ZipArchive<Cursor<&'b [u8]>>;

/// What the EPUB reader hands to the shared outline builder.
pub(crate) struct EpubBook {
    pub document: Document,
    pub author: Option<String>,
    pub language: Option<String>,
    /// What sections headed by these titles are, from the EPUB's own
    /// markup (`epub:type="copyright-page"`, a "Notes" section whose notes
    /// are already in the text): the importer's starting guess.
    pub section_hints: BTreeMap<String, SectionRole>,
    /// True when chapters come from the table of contents (heading levels
    /// 1–3 are its levels; the text's own headings are 4 and down).
    pub from_contents: bool,
    /// Suggested roles for the heading levels this reader made.
    pub roles: BTreeMap<u8, HeadingRole>,
}

// ============================================================================
// Small helpers
// ============================================================================

/// Named HTML entities that XHTML files written as HTML sometimes use. XML
/// only knows `&amp; &lt; &gt; &quot; &apos;`, so these become numeric
/// references before parsing.
const ENTITIES: &[(&str, char)] = &[
    ("nbsp", '\u{a0}'),
    ("ensp", '\u{2002}'),
    ("emsp", '\u{2003}'),
    ("thinsp", '\u{2009}'),
    ("hairsp", '\u{200a}'),
    ("zwnj", '\u{200c}'),
    ("zwj", '\u{200d}'),
    ("shy", '\u{ad}'),
    ("ndash", '\u{2013}'),
    ("mdash", '\u{2014}'),
    ("lsquo", '\u{2018}'),
    ("rsquo", '\u{2019}'),
    ("sbquo", '\u{201a}'),
    ("ldquo", '\u{201c}'),
    ("rdquo", '\u{201d}'),
    ("bdquo", '\u{201e}'),
    ("hellip", '\u{2026}'),
    ("bull", '\u{2022}'),
    ("middot", '\u{b7}'),
    ("copy", '\u{a9}'),
    ("reg", '\u{ae}'),
    ("trade", '\u{2122}'),
    ("deg", '\u{b0}'),
    ("times", '\u{d7}'),
    ("divide", '\u{f7}'),
    ("para", '\u{b6}'),
    ("sect", '\u{a7}'),
    ("laquo", '\u{ab}'),
    ("raquo", '\u{bb}'),
    ("lsaquo", '\u{2039}'),
    ("rsaquo", '\u{203a}'),
    ("iexcl", '\u{a1}'),
    ("iquest", '\u{bf}'),
    ("dagger", '\u{2020}'),
    ("Dagger", '\u{2021}'),
    ("prime", '\u{2032}'),
    ("Prime", '\u{2033}'),
    ("pound", '\u{a3}'),
    ("euro", '\u{20ac}'),
    ("cent", '\u{a2}'),
    ("frac12", '\u{bd}'),
    ("frac14", '\u{bc}'),
    ("frac34", '\u{be}'),
    ("aacute", 'á'),
    ("agrave", 'à'),
    ("acirc", 'â'),
    ("auml", 'ä'),
    ("atilde", 'ã'),
    ("aring", 'å'),
    ("aelig", 'æ'),
    ("ccedil", 'ç'),
    ("eacute", 'é'),
    ("egrave", 'è'),
    ("ecirc", 'ê'),
    ("euml", 'ë'),
    ("iacute", 'í'),
    ("igrave", 'ì'),
    ("icirc", 'î'),
    ("iuml", 'ï'),
    ("ntilde", 'ñ'),
    ("oacute", 'ó'),
    ("ograve", 'ò'),
    ("ocirc", 'ô'),
    ("ouml", 'ö'),
    ("otilde", 'õ'),
    ("oslash", 'ø'),
    ("oelig", 'œ'),
    ("szlig", 'ß'),
    ("uacute", 'ú'),
    ("ugrave", 'ù'),
    ("ucirc", 'û'),
    ("uuml", 'ü'),
    ("yacute", 'ý'),
    ("yuml", 'ÿ'),
    ("Aacute", 'Á'),
    ("Agrave", 'À'),
    ("Acirc", 'Â'),
    ("Auml", 'Ä'),
    ("Aring", 'Å'),
    ("AElig", 'Æ'),
    ("Ccedil", 'Ç'),
    ("Eacute", 'É'),
    ("Egrave", 'È'),
    ("Ecirc", 'Ê'),
    ("Iacute", 'Í'),
    ("Ntilde", 'Ñ'),
    ("Oacute", 'Ó'),
    ("Ouml", 'Ö'),
    ("Oslash", 'Ø'),
    ("OElig", 'Œ'),
    ("Uacute", 'Ú'),
    ("Uuml", 'Ü'),
];

/// Replace the named HTML entities in [`ENTITIES`] with the characters
/// they stand for. XML's own five are left for the XML reader.
pub(crate) fn html_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let name_len = after
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(after.len());
        let name = &after[..name_len];
        let replaced = after[name_len..]
            .starts_with(';')
            .then(|| ENTITIES.iter().find(|(n, _)| *n == name))
            .flatten();
        match replaced {
            Some((_, c)) => {
                out.push(*c);
                rest = &after[name_len + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn ptr(node: &Node) -> usize {
    std::ptr::from_ref(node) as usize
}

fn collapse_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Lowercase letters and digits, everything else one space: for comparing
/// titles written slightly differently.
fn norm(text: &str) -> String {
    let mapped: String = text
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                ' '
            }
        })
        .collect();
    collapse_spaces(&mapped)
}

/// `epub:type` and ARIA `role` values of an element, lowercased, with the
/// `doc-` prefix of roles removed (`doc-footnote` → `footnote`).
fn semantics(node: &Node) -> Vec<String> {
    let mut out = Vec::new();
    for key in ["type", "role"] {
        if let Some(value) = node.attr(key) {
            for token in value.split_whitespace() {
                let token = token.to_ascii_lowercase();
                let token = token.strip_prefix("doc-").unwrap_or(&token).to_string();
                out.push(token);
            }
        }
    }
    out
}

fn class_of(node: &Node) -> String {
    node.attr("class").unwrap_or("").to_ascii_lowercase()
}

fn has_semantic(node: &Node, wanted: &[&str]) -> bool {
    semantics(node).iter().any(|t| wanted.contains(&t.as_str()))
}

const NOTE_TYPES: &[&str] = &[
    "footnote",
    "footnotes",
    "endnote",
    "endnotes",
    "rearnote",
    "rearnotes",
];

const BLOCKS: &[&str] = &[
    "p",
    "div",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "blockquote",
    "ul",
    "ol",
    "li",
    "figure",
    "figcaption",
    "table",
    "thead",
    "tbody",
    "tfoot",
    "tr",
    "td",
    "th",
    "caption",
    "section",
    "article",
    "main",
    "header",
    "footer",
    "aside",
    "nav",
    "pre",
    "dl",
    "dt",
    "dd",
    "hgroup",
    "address",
    "details",
    "summary",
    "center",
    "body",
    "html",
];

fn is_block(name: &str) -> bool {
    BLOCKS.contains(&name)
}

fn has_block_child(node: &Node) -> bool {
    node.elements().any(|n| is_block(&n.name))
}

fn heading_level(name: &str) -> Option<u8> {
    match name {
        "h1" => Some(1),
        "h2" => Some(2),
        "h3" => Some(3),
        "h4" => Some(4),
        "h5" => Some(5),
        "h6" => Some(6),
        _ => None,
    }
}

fn descendants<'a>(node: &'a Node, name: &str, out: &mut Vec<&'a Node>) {
    for child in node.elements() {
        if child.name == name {
            out.push(child);
        }
        descendants(child, name, out);
    }
}

/// A link's text that only numbers or marks a note: `1`, `12`, `*`, `†`,
/// `[3]`, `a`.
fn is_marker(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty()
        && t.chars().count() <= 4
        && t.chars().all(|c| {
            c.is_ascii_digit()
                || c.is_ascii_lowercase()
                || matches!(c, '*' | '†' | '‡' | '§' | '¶' | '[' | ']' | '(' | ')')
        })
}

/// A note's link back to its reference (`↩`, "Back", or marked as one).
fn is_backlink(a: &Node) -> bool {
    let text = a.text();
    has_semantic(a, &["backlink"])
        || class_of(a).contains("back")
        || text.contains(['↩', '↑', '⏎'])
        || is_marker(&text)
        || norm(&text) == "back"
        || norm(&text) == "return"
}

/// "One", "XII", "12", "Chapter Twenty-One": lines that only number a
/// chapter, which the print template sets itself.
fn is_number_line(text: &str) -> bool {
    const WORDS: &[&str] = &[
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
        "twenty",
        "thirty",
        "forty",
        "fifty",
        "sixty",
        "seventy",
        "eighty",
        "ninety",
        "hundred",
    ];
    let n = norm(text);
    let n = n
        .strip_prefix("chapter ")
        .or_else(|| n.strip_prefix("part "))
        .unwrap_or(&n);
    !n.is_empty()
        && n.split(' ').all(|w| {
            w.chars().all(|c| c.is_ascii_digit())
                || (w.len() <= 7 && w.chars().all(|c| "ivxlcdm".contains(c)))
                || WORDS.contains(&w)
        })
}

const STORY_TYPES: &[&str] = &[
    "chapter",
    "part",
    "volume",
    "division",
    "prologue",
    "epilogue",
    "foreword",
    "preface",
    "introduction",
    "afterword",
    "conclusion",
    "appendix",
    "epigraph",
    "interlude",
];

/// Section titles of front and back matter that the app builds itself.
fn is_matter_title(title: &str) -> bool {
    const EXACT: &[&str] = &[
        "cover",
        "contents",
        "toc",
        "index",
        "credits",
        "dedication",
        "imprint",
        "colophon",
        "notes",
        "endnotes",
        "footnotes",
        "title",
        "copyright",
    ];
    const PREFIX: &[&str] = &[
        "copyright",
        "table of contents",
        "title page",
        "half title",
        "also by",
        "also in ",
        "books by",
        "other books",
        "more books",
        "by the same author",
        "about the author",
        "meet the author",
        "acknowledg",
        "praise for",
        "thank you for reading",
        "newsletter",
    ];
    let t = norm(title);
    EXACT.contains(&t.as_str()) || PREFIX.iter().any(|p| t.starts_with(p))
}

/// "1. The Mill", "12: Snow", "3) Rain", "1.2 Methods" → the title alone.
/// The print template numbers chapters itself.
fn strip_entry_number(title: &str) -> String {
    let t = title.trim();
    let num_len = t
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(t.len());
    if num_len == 0 {
        return t.to_string();
    }
    let (number, rest) = t.split_at(num_len);
    let (punctuated, rest) = match rest.strip_prefix([':', ')', '\u{2013}', '\u{2014}', '-']) {
        Some(after) => (true, after),
        None => (number.ends_with('.'), rest),
    };
    let rest_trimmed = rest.trim_start();
    if !punctuated || !rest.starts_with(char::is_whitespace) || rest_trimmed.is_empty() {
        return t.to_string();
    }
    rest_trimmed.to_string()
}

// ============================================================================
// Package
// ============================================================================

#[derive(Debug, Default)]
struct Package {
    title: Option<String>,
    author: Option<String>,
    language: Option<String>,
    /// Text documents in reading order: (path, linear).
    spine: Vec<(String, bool)>,
    nav: Option<String>,
    ncx: Option<String>,
    /// EPUB 2 guide references: (type, path).
    guide: Vec<(String, String)>,
    cover_image: Option<String>,
}

fn parent_dir(path: &str) -> &str {
    path.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
}

/// A link target from the document at `from`: its part name and fragment.
fn resolve(from: &str, href: &str) -> (String, Option<String>) {
    let (file, fragment) = match href.split_once('#') {
        Some((f, x)) => (f, Some(x.to_string())),
        None => (href, None),
    };
    let file = file.split('?').next().unwrap_or(file);
    let path = if file.is_empty() {
        from.to_string()
    } else {
        part_name(parent_dir(from), &percent_decode(file))
    };
    (path, fragment.filter(|f| !f.is_empty()))
}

fn meta_text(metadata: &Node, name: &str) -> Option<String> {
    metadata
        .elements()
        .filter(|n| n.name == name)
        .map(|n| collapse_spaces(&n.text()))
        .find(|t| !t.is_empty())
}

fn read_package(opf: &str, opf_path: &str) -> Package {
    let root = xml::parse(opf);
    let mut pkg = Package::default();
    let mut cover_id = None;
    if let Some(metadata) = root.find("metadata") {
        pkg.title = meta_text(metadata, "title");
        pkg.author = meta_text(metadata, "creator");
        pkg.language = meta_text(metadata, "language").filter(|l| l.len() <= 35);
        cover_id = metadata
            .elements()
            .find(|n| n.name == "meta" && n.attr("name") == Some("cover"))
            .and_then(|n| n.attr("content"))
            .map(str::to_string);
    }
    let mut items: HashMap<String, (String, String)> = HashMap::new();
    if let Some(manifest) = root.find("manifest") {
        for item in manifest.elements().filter(|n| n.name == "item") {
            let (Some(id), Some(href)) = (item.attr("id"), item.attr("href")) else {
                continue;
            };
            let (path, _) = resolve(opf_path, href);
            let media = item.attr("media-type").unwrap_or("").to_string();
            let props = item.attr("properties").unwrap_or("");
            if props.split_whitespace().any(|p| p == "nav") {
                pkg.nav = Some(path.clone());
            }
            if props.split_whitespace().any(|p| p == "cover-image")
                || cover_id.as_deref() == Some(id)
            {
                pkg.cover_image = Some(path.clone());
            }
            items.insert(id.to_string(), (path, media));
        }
    }
    if let Some(spine) = root.find("spine") {
        pkg.ncx = spine
            .attr("toc")
            .and_then(|id| items.get(id))
            .map(|(p, _)| p.clone());
        for itemref in spine.elements().filter(|n| n.name == "itemref") {
            let Some((path, media)) = itemref.attr("idref").and_then(|id| items.get(id)) else {
                continue;
            };
            let lower = path.to_ascii_lowercase();
            let is_text = media.contains("html")
                || lower.ends_with(".xhtml")
                || lower.ends_with(".html")
                || lower.ends_with(".htm");
            if is_text && !pkg.spine.iter().any(|(p, _)| p == path) {
                pkg.spine
                    .push((path.clone(), itemref.attr("linear") != Some("no")));
            }
        }
    }
    if pkg.ncx.is_none() {
        pkg.ncx = items
            .values()
            .find(|(_, media)| media == "application/x-dtbncx+xml")
            .map(|(p, _)| p.clone());
    }
    if let Some(guide) = root.find("guide") {
        for reference in guide.elements().filter(|n| n.name == "reference") {
            if let (Some(kind), Some(href)) = (reference.attr("type"), reference.attr("href")) {
                pkg.guide
                    .push((kind.to_ascii_lowercase(), resolve(opf_path, href).0));
            }
        }
    }
    pkg
}

/// Whether the package is copy protected. Font obfuscation (the IDPF and
/// Adobe schemes) is not protection and is allowed.
fn is_protected(zip: &mut Zip<'_>) -> Result<bool, DocxError> {
    for marker in [
        "META-INF/rights.xml",
        "META-INF/license.lcpl",
        "META-INF/sinf.xml",
    ] {
        if zip.index_for_name(marker).is_some() {
            return Ok(true);
        }
    }
    let Some(encryption) = read_part(zip, "META-INF/encryption.xml")? else {
        return Ok(false);
    };
    let root = xml::parse(&encryption);
    let mut data = Vec::new();
    descendants(&root, "EncryptedData", &mut data);
    Ok(data.iter().any(|d| {
        let algorithm = d
            .find("EncryptionMethod")
            .and_then(|m| m.attr("Algorithm"))
            .unwrap_or("");
        let uri = d
            .find("CipherReference")
            .and_then(|c| c.attr("URI"))
            .unwrap_or("")
            .to_ascii_lowercase();
        let font_obfuscation = algorithm == "http://www.idpf.org/2008/embedding"
            || algorithm == "http://ns.adobe.com/pdf/enc#RC";
        let font = [".ttf", ".otf", ".woff", ".woff2"]
            .iter()
            .any(|e| uri.ends_with(e));
        !(font_obfuscation || font)
    }))
}

// ============================================================================
// Table of contents
// ============================================================================

#[derive(Debug, Clone)]
struct TocEntry {
    depth: u8,
    title: String,
    path: String,
    fragment: Option<String>,
}

fn nav_list(ol: &Node, nav_path: &str, depth: u8, out: &mut Vec<TocEntry>) {
    for li in ol.elements().filter(|n| n.name == "li") {
        let label = li.elements().find(|n| n.name == "a" || n.name == "span");
        if let Some(href) = label.and_then(|a| a.attr("href")) {
            let (path, fragment) = resolve(nav_path, href);
            out.push(TocEntry {
                depth,
                title: collapse_spaces(&label.map(Node::text).unwrap_or_default()),
                path,
                fragment,
            });
        }
        if let Some(sub) = li.child("ol") {
            nav_list(sub, nav_path, depth.saturating_add(1), out);
        }
    }
}

/// The contents and landmarks of an EPUB 3 navigation document.
fn read_nav(nav: &Node, nav_path: &str) -> (Vec<TocEntry>, Vec<(String, String)>) {
    let mut navs = Vec::new();
    descendants(nav, "nav", &mut navs);
    let mut toc = Vec::new();
    let mut landmarks = Vec::new();
    for n in navs {
        let kinds = semantics(n);
        if toc.is_empty() && kinds.iter().any(|k| k == "toc") {
            if let Some(ol) = n.find("ol") {
                nav_list(ol, nav_path, 1, &mut toc);
            }
        } else if kinds.iter().any(|k| k == "landmarks") {
            let mut links = Vec::new();
            descendants(n, "a", &mut links);
            for a in links {
                if let (Some(href), Some(kind)) = (a.attr("href"), a.attr("type")) {
                    let (path, _) = resolve(nav_path, href);
                    for k in kind.split_whitespace() {
                        landmarks.push((k.to_ascii_lowercase(), path.clone()));
                    }
                }
            }
        }
    }
    (toc, landmarks)
}

fn ncx_points(node: &Node, ncx_path: &str, depth: u8, out: &mut Vec<TocEntry>) {
    for point in node.elements().filter(|n| n.name == "navPoint") {
        let title = point
            .child("navLabel")
            .map(|l| collapse_spaces(&l.text()))
            .unwrap_or_default();
        if let Some(src) = point.child("content").and_then(|c| c.attr("src")) {
            let (path, fragment) = resolve(ncx_path, src);
            out.push(TocEntry {
                depth,
                title,
                path,
                fragment,
            });
        }
        ncx_points(point, ncx_path, depth.saturating_add(1), out);
    }
}

/// The contents of an EPUB 2 NCX file.
fn read_ncx(ncx: &str, ncx_path: &str) -> Vec<TocEntry> {
    let root = xml::parse(ncx);
    let mut out = Vec::new();
    if let Some(map) = root.find("navMap") {
        ncx_points(map, ncx_path, 1, &mut out);
    }
    out
}

// ============================================================================
// Text documents
// ============================================================================

struct Loaded {
    path: String,
    root: Node,
}

impl Loaded {
    fn body(&self) -> Option<&Node> {
        self.root.find("body")
    }

    /// The document's own `<title>`.
    fn title(&self) -> Option<String> {
        self.root
            .find("head")
            .and_then(|h| h.child("title"))
            .map(|t| collapse_spaces(&t.text()))
            .filter(|t| !t.is_empty())
    }
}

/// Every element id in the book: (document, id) → (the element, its nearest
/// block, itself if it is one).
type Ids<'d> = HashMap<(String, String), (&'d Node, &'d Node)>;

fn index_ids<'d>(node: &'d Node, block: Option<&'d Node>, path: &str, out: &mut Ids<'d>) {
    let here = if is_block(&node.name) {
        Some(node)
    } else {
        block
    };
    if let Some(id) = node.attr("id") {
        out.entry((path.to_string(), id.to_string()))
            .or_insert((node, here.unwrap_or(node)));
    }
    for child in node.elements() {
        index_ids(child, here, path, out);
    }
}

/// The section's markup semantics near the top of its body.
fn section_semantics(body: &Node) -> Vec<String> {
    let mut out = semantics(body);
    // A chapter's own footnotes section doesn't make the chapter notes.
    for child in body.elements().filter(|c| !has_semantic(c, NOTE_TYPES)) {
        if matches!(child.name.as_str(), "section" | "div" | "article" | "main") {
            out.extend(semantics(child));
            for grandchild in child.elements().filter(|g| !has_semantic(g, NOTE_TYPES)) {
                if matches!(grandchild.name.as_str(), "section" | "div" | "article") {
                    out.extend(semantics(grandchild));
                }
            }
        }
    }
    out
}

fn first_heading(node: &Node) -> Option<String> {
    for child in node.elements() {
        if heading_level(&child.name).is_some_and(|l| l <= 3) {
            let text = collapse_spaces(&child.text());
            if !text.is_empty() {
                return Some(text);
            }
        }
        if let Some(found) = first_heading(child) {
            return Some(found);
        }
    }
    None
}

fn has_image(node: &Node) -> bool {
    node.elements()
        .any(|n| matches!(n.name.as_str(), "img" | "image") || has_image(n))
}

// ============================================================================
// Walking the text
// ============================================================================

#[derive(Default)]
struct Buf {
    pieces: Vec<Piece>,
    /// An ornament picture stood here (and was left out).
    ornament: bool,
}

impl Buf {
    fn ends_open(&self) -> bool {
        match self.pieces.last() {
            None | Some(Piece::Break) => true,
            Some(Piece::Text(t, _)) => t.ends_with(' '),
            Some(_) => false,
        }
    }

    fn push_text(&mut self, text: &str, marks: Marks) {
        let mut collapsed = String::with_capacity(text.len());
        for c in text.chars() {
            if matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c') {
                if !collapsed.ends_with(' ') {
                    collapsed.push(' ');
                }
            } else {
                collapsed.push(c);
            }
        }
        if collapsed.starts_with(' ') && self.ends_open() {
            collapsed.remove(0);
        }
        if collapsed.is_empty() {
            return;
        }
        if let Some(Piece::Text(prev, m)) = self.pieces.last_mut() {
            if *m == marks {
                prev.push_str(&collapsed);
                return;
            }
        }
        self.pieces.push(Piece::Text(collapsed, marks));
    }

    fn push_pre(&mut self, text: &str, marks: Marks) {
        for (n, line) in text.split('\n').enumerate() {
            if n > 0 {
                self.pieces.push(Piece::Break);
            }
            if !line.is_empty() {
                self.pieces.push(Piece::Text(line.to_string(), marks));
            }
        }
    }
}

/// Character formatting from an element's name, inline style and classes.
fn marks_for(node: &Node, marks: Marks) -> Marks {
    let mut m = marks;
    match node.name.as_str() {
        "em" | "i" | "cite" | "dfn" | "var" => m.italic = true,
        "strong" | "b" => m.bold = true,
        "u" | "ins" => m.underline = true,
        "s" | "strike" | "del" => m.strike = true,
        _ => {}
    }
    if let Some(style) = node.attr("style") {
        for decl in style.split(';') {
            let Some((prop, value)) = decl.split_once(':') else {
                continue;
            };
            let prop = prop.trim().to_ascii_lowercase();
            let value = value.trim().to_ascii_lowercase();
            match prop.as_str() {
                "font-style" => m.italic = value.starts_with("italic") || value == "oblique",
                "font-weight" => {
                    m.bold =
                        value.starts_with("bold") || value.parse::<u32>().is_ok_and(|w| w >= 600)
                }
                "font-variant" | "font-variant-caps" => {
                    if value.contains("small-caps") {
                        m.small_caps = true;
                    } else if value == "normal" {
                        m.small_caps = false;
                    }
                }
                "text-decoration" | "text-decoration-line" => {
                    if value.contains("underline") {
                        m.underline = true;
                    }
                    if value.contains("line-through") {
                        m.strike = true;
                    }
                }
                _ => {}
            }
        }
    }
    for class in class_of(node).split_whitespace() {
        match class {
            "italic" | "italics" | "ital" | "emphasis" => m.italic = true,
            "bold" | "strong" => m.bold = true,
            "smallcaps" | "small-caps" | "small_caps" | "sc" => m.small_caps = true,
            "underline" => m.underline = true,
            _ => {}
        }
    }
    m
}

fn is_scene_break_class(node: &Node) -> bool {
    const BREAKS: &[&str] = &[
        "scene-break",
        "scenebreak",
        "scene_break",
        "section-break",
        "sectionbreak",
        "separator",
        "dinkus",
        "ornament",
        "space-break",
        "spacebreak",
        "asterism",
        "sbreak",
    ];
    let class = class_of(node);
    BREAKS.iter().any(|b| class.contains(b))
}

fn is_ornament_image(node: &Node) -> bool {
    const WORDS: &[&str] = &[
        "ornament",
        "separator",
        "divider",
        "dinkus",
        "scene-break",
        "scenebreak",
        "section-break",
        "flourish",
        "fleuron",
    ];
    let hay = format!(
        "{} {} {}",
        class_of(node),
        node.attr("alt").unwrap_or("").to_ascii_lowercase(),
        node.attr("src")
            .or_else(|| node.attr("href"))
            .unwrap_or("")
            .to_ascii_lowercase()
    );
    WORDS.iter().any(|w| hay.contains(w))
}

/// Class or semantics that mark a line as part of a chapter's heading:
/// "chapter-number", "chapter-title", "subtitle", and so on.
fn is_headerish(node: &Node) -> bool {
    const WORDS: &[&str] = &[
        "title", "chapter", "head", "number", "num", "label", "ordinal", "part", "orn",
    ];
    let hay = format!("{} {}", class_of(node), semantics(node).join(" "));
    WORDS.iter().any(|w| hay.contains(w))
}

fn is_quote_class(node: &Node) -> bool {
    let class = class_of(node);
    ["epigraph", "blockquote", "quote", "extract"]
        .iter()
        .any(|w| class.contains(w))
        || has_semantic(node, &["epigraph"])
}

/// Take a leading "1.", "[2]" or "3" off a note's first paragraph.
fn strip_note_number(pieces: &mut [Piece]) {
    let Some(Piece::Text(text, _)) = pieces.first_mut() else {
        return;
    };
    let t = text.trim_start();
    let inner = t.trim_start_matches(['[', '(']);
    let digits = inner.chars().take_while(char::is_ascii_digit).count();
    let after = &inner[digits..];
    let after = after.strip_prefix([')', ']', '.', ':']).unwrap_or(after);
    if ((1..=3).contains(&digits)
        || digits == 0 && after.len() < inner.len() && t.len() == inner.len())
        && (after.is_empty() || after.starts_with(char::is_whitespace))
    {
        *text = after.trim_start().to_string();
    }
}

/// A chapter's first words set in small caps by the ebook's own design
/// ("T<sc>he lamp had been</sc> lit…") become plain text: each Arnora
/// Publish design sets its own opening.
fn plain_lead_in(pieces: &mut [Piece]) {
    let mut before = 0;
    let mut start = None;
    for (i, piece) in pieces.iter().enumerate() {
        match piece {
            Piece::Text(text, marks) if marks.small_caps => {
                start = Some(i);
                break;
            }
            Piece::Text(text, _) => {
                before += text.chars().filter(|c| !c.is_whitespace()).count();
                if before > 3 {
                    return;
                }
            }
            _ => return,
        }
    }
    let Some(start) = start else { return };
    for piece in &mut pieces[start..] {
        match piece {
            Piece::Text(_, marks) if marks.small_caps => marks.small_caps = false,
            _ => break,
        }
    }
}

struct Walker<'d, 'b> {
    zip: Zip<'b>,
    ids: Ids<'d>,
    /// Elements read as notes, left out of the running text.
    skip: HashSet<usize>,
    cover_image: Option<String>,
    from_contents: bool,
    images: Vec<ImportedImage>,
    image_cache: HashMap<String, Option<ImageRef>>,
    dropped: super::read::Dropped,
    path: String,
    /// Contents entries of the current document not placed yet:
    /// (fragment, depth, title).
    entries: Vec<(Option<String>, u8, String)>,
    /// The title just placed, until the chapter's text starts.
    pending: Option<String>,
    /// A chapter heading came last, so the next paragraph opens a chapter.
    opening: bool,
    out: Vec<Paragraph>,
}

impl<'d> Walker<'d, '_> {
    /// The note a link points at, when it is a note reference.
    fn note_target(&self, a: &Node, in_sup: bool) -> Option<&'d Node> {
        let href = a.attr("href")?;
        let lower = href.to_ascii_lowercase();
        if lower.contains("://") || lower.starts_with("mailto:") {
            return None;
        }
        let (path, fragment) = resolve(&self.path, href);
        let (element, block) = *self.ids.get(&(path, fragment?))?;
        // A note's link back to its reference, or a link to a reference.
        if has_semantic(a, &["backlink"])
            || class_of(a).contains("back")
            || has_semantic(element, &["noteref"])
        {
            return None;
        }
        let explicit = has_semantic(a, &["noteref"]);
        let typed = |n: &Node| has_semantic(n, NOTE_TYPES);
        let marker = is_marker(&a.text())
            && (in_sup
                || a.elements().any(|n| n.name == "sup")
                || class_of(a).contains("note")
                || class_of(a).contains("fn"));
        if !(explicit || typed(element) || typed(block) || marker) {
            return None;
        }
        let note = if typed(element) { element } else { block };
        if (heading_level(&note.name).is_some()
            || matches!(note.name.as_str(), "body" | "section" | "nav" | "html"))
            && !typed(note)
        {
            return None;
        }
        Some(note)
    }

    fn note_blocks(node: &'d Node, out: &mut Vec<&'d Node>) {
        if !has_block_child(node) {
            out.push(node);
            return;
        }
        for child in node.elements() {
            if is_block(&child.name) {
                Self::note_blocks(child, out);
            }
        }
    }

    fn note_paragraphs(&mut self, note: &'d Node) -> Vec<Vec<Piece>> {
        let mut blocks = Vec::new();
        Self::note_blocks(note, &mut blocks);
        let mut out = Vec::new();
        for block in blocks {
            let mut buf = Buf::default();
            self.inline(
                &block.children,
                marks_for(block, Marks::default()),
                &mut buf,
                true,
            );
            let mut pieces: Vec<Piece> = buf
                .pieces
                .into_iter()
                .filter(|p| !matches!(p, Piece::Note(_) | Piece::Image(_)))
                .collect();
            if out.is_empty() {
                strip_note_number(&mut pieces);
            }
            let pieces = tidy_pieces(pieces);
            if pieces
                .iter()
                .any(|p| matches!(p, Piece::Text(t, _) if !t.trim().is_empty()))
            {
                out.push(pieces);
            }
        }
        out
    }

    fn image(&mut self, node: &Node, buf: &mut Buf, in_note: bool) {
        if in_note {
            return;
        }
        let Some(src) = node.attr("src").or_else(|| node.attr("href")) else {
            return;
        };
        if is_ornament_image(node) {
            buf.ornament = true;
            return;
        }
        let lower = src.to_ascii_lowercase();
        if lower.contains("://") || lower.starts_with("data:") {
            self.dropped.images += 1;
            return;
        }
        let (path, _) = resolve(&self.path, src);
        if self.cover_image.as_deref() == Some(path.as_str()) {
            return;
        }
        let cached = match self.image_cache.get(&path) {
            Some(found) => found.clone(),
            None => {
                let image = read_bytes(&mut self.zip, &path, MAX_IMAGE_BYTES)
                    .ok()
                    .flatten()
                    .and_then(|bytes| {
                        let name = path.rsplit('/').next().unwrap_or(&path).to_string();
                        ImportedImage::new(name, bytes)
                    });
                let reference = image.map(|image| {
                    let id = image.id;
                    if !self.images.iter().any(|i| i.id == id) {
                        self.images.push(image);
                    }
                    ImageRef {
                        id,
                        alt: String::new(),
                        width_in: None,
                        caption: None,
                    }
                });
                self.image_cache.insert(path, reference.clone());
                reference
            }
        };
        match cached {
            Some(mut reference) => {
                reference.alt = collapse_spaces(node.attr("alt").unwrap_or(""));
                buf.pieces.push(Piece::Image(reference));
            }
            None => self.dropped.images += 1,
        }
    }

    fn inline(&mut self, children: &'d [Child], marks: Marks, buf: &mut Buf, in_note: bool) {
        for child in children {
            match child {
                Child::Text(text) => buf.push_text(text, marks),
                Child::El(node) => self.inline_el(node, marks, buf, in_note),
            }
        }
    }

    fn push_note(&mut self, note: &'d Node, buf: &mut Buf) {
        let paragraphs = self.note_paragraphs(note);
        if paragraphs.is_empty() {
            self.dropped.notes += 1;
        } else {
            buf.pieces.push(Piece::Note(paragraphs));
        }
    }

    fn inline_el(&mut self, node: &'d Node, marks: Marks, buf: &mut Buf, in_note: bool) {
        if self.skip.contains(&ptr(node)) && !in_note {
            return;
        }
        match node.name.as_str() {
            "br" => buf.pieces.push(Piece::Break),
            "script" | "style" | "rt" | "rp" | "head" | "title" => {}
            "img" | "image" => self.image(node, buf, in_note),
            "svg" => {
                let mut found = Vec::new();
                descendants(node, "image", &mut found);
                for image in found {
                    self.image(image, buf, in_note);
                }
            }
            "a" if in_note => {
                if !is_backlink(node) {
                    self.inline(&node.children, marks_for(node, marks), buf, in_note);
                }
            }
            "a" => match self.note_target(node, false) {
                Some(note) => self.push_note(note, buf),
                None => self.inline(&node.children, marks_for(node, marks), buf, in_note),
            },
            "sup" => {
                if in_note {
                    if !is_marker(&node.text()) {
                        self.inline(&node.children, marks_for(node, marks), buf, in_note);
                    }
                    return;
                }
                let mut links = Vec::new();
                descendants(node, "a", &mut links);
                let notes: Vec<&'d Node> = links
                    .iter()
                    .filter_map(|a| self.note_target(a, true))
                    .collect();
                if notes.is_empty() {
                    self.inline(&node.children, marks_for(node, marks), buf, in_note);
                } else {
                    for note in notes {
                        self.push_note(note, buf);
                    }
                }
            }
            name => {
                if is_block(name) && !buf.ends_open() {
                    buf.push_text(" ", marks);
                }
                self.inline(&node.children, marks_for(node, marks), buf, in_note);
            }
        }
    }

    /// Place the contents entries that point at this element.
    fn place_entries(&mut self, node: &Node, deep: bool) {
        if self.entries.is_empty() {
            return;
        }
        let mut ids = Vec::new();
        if let Some(id) = node.attr("id") {
            ids.push(id.to_string());
        }
        if deep {
            fn collect(node: &Node, out: &mut Vec<String>) {
                for child in node.elements() {
                    if let Some(id) = child.attr("id") {
                        out.push(id.to_string());
                    }
                    collect(child, out);
                }
            }
            collect(node, &mut ids);
        }
        if ids.is_empty() {
            return;
        }
        let mut i = 0;
        while i < self.entries.len() {
            if self.entries[i].0.as_ref().is_some_and(|f| ids.contains(f)) {
                let (_, depth, title) = self.entries.remove(i);
                self.place_heading(depth, title);
            } else {
                i += 1;
            }
        }
    }

    fn place_heading(&mut self, depth: u8, title: String) {
        self.out.push(Paragraph {
            kind: ParaKind::Heading(depth),
            pieces: vec![Piece::Text(title.clone(), Marks::default())],
        });
        self.pending = Some(title);
        self.opening = true;
    }

    /// Add a paragraph, leaving out a chapter's own title lines right after
    /// a contents heading.
    fn push(&mut self, p: Paragraph, headerish: bool) {
        if let Some(title) = &self.pending {
            let drop = match p.kind {
                ParaKind::Heading(_) | ParaKind::Blank | ParaKind::SceneBreak => true,
                ParaKind::Figure => headerish,
                ParaKind::Caption => false,
                ParaKind::Body | ParaKind::Quote | ParaKind::ListItem { .. } => {
                    let text = p.text();
                    let n = norm(&text);
                    text.split_whitespace().count() <= 10
                        && (headerish
                            || chapter_line(&text)
                            || part_line(&text)
                            || is_number_line(&text)
                            || (!n.is_empty() && norm(title).contains(&n)))
                }
            };
            if drop {
                return;
            }
            if p.kind != ParaKind::Figure {
                self.pending = None;
            }
        }
        let mut p = p;
        match p.kind {
            ParaKind::Heading(_) => self.opening = !self.from_contents,
            ParaKind::Body if self.opening => {
                self.opening = false;
                plain_lead_in(&mut p.pieces);
            }
            ParaKind::Figure | ParaKind::Caption | ParaKind::Blank | ParaKind::SceneBreak => {}
            _ => self.opening = false,
        }
        self.out.push(p);
    }

    fn finish(&mut self, buf: Buf, kind: ParaKind, node: Option<&Node>, is_p: bool) {
        let pieces = tidy_pieces(buf.pieces);
        let has_image = pieces.iter().any(|p| matches!(p, Piece::Image(_)));
        let has_note = pieces.iter().any(|p| matches!(p, Piece::Note(_)));
        let probe = Paragraph {
            kind,
            pieces: Vec::new(),
        };
        let text = Paragraph {
            pieces: pieces.clone(),
            ..probe
        }
        .text();
        let headerish = node.is_some_and(is_headerish);
        let break_class = node.is_some_and(is_scene_break_class);
        let empty = |kind| Paragraph {
            kind,
            pieces: Vec::new(),
        };
        if !has_image && (break_class || (buf.ornament && text.is_empty() && !has_note)) {
            self.push(empty(ParaKind::SceneBreak), headerish);
            return;
        }
        if text.is_empty() && !has_image && !has_note {
            if is_p && matches!(kind, ParaKind::Body) {
                self.push(empty(ParaKind::Blank), headerish);
            }
            return;
        }
        if !has_image && !has_note && is_break_marker(&text) {
            self.push(empty(ParaKind::SceneBreak), headerish);
            return;
        }
        for p in split_images(kind, pieces) {
            self.push(p, headerish);
        }
    }

    fn heading_kind(&self, level: u8) -> ParaKind {
        if self.from_contents {
            ParaKind::Heading((3 + level).min(9))
        } else {
            ParaKind::Heading(level)
        }
    }

    fn leaf(&mut self, node: &'d Node, kind: ParaKind) {
        self.place_entries(node, true);
        let mut buf = Buf::default();
        if node.name == "pre" {
            fn pre_text(node: &Node, marks: Marks, buf: &mut Buf) {
                for child in &node.children {
                    match child {
                        Child::Text(t) => buf.push_pre(t, marks),
                        Child::El(n) if n.name == "br" => buf.pieces.push(Piece::Break),
                        Child::El(n) => pre_text(n, marks_for(n, marks), buf),
                    }
                }
            }
            pre_text(node, marks_for(node, Marks::default()), &mut buf);
        } else {
            self.inline(
                &node.children,
                marks_for(node, Marks::default()),
                &mut buf,
                false,
            );
        }
        self.finish(buf, kind, Some(node), node.name == "p");
    }

    fn list_item(&mut self, li: &'d Node, ordered: bool) {
        if self.skip.contains(&ptr(li)) {
            return;
        }
        self.place_entries(li, true);
        let mut buf = Buf::default();
        let mut nested = Vec::new();
        for child in &li.children {
            match child {
                Child::Text(t) => buf.push_text(t, Marks::default()),
                Child::El(n) if matches!(n.name.as_str(), "ul" | "ol") => nested.push(n),
                Child::El(n) => self.inline_el(n, Marks::default(), &mut buf, false),
            }
        }
        self.finish(buf, ParaKind::ListItem { ordered }, Some(li), false);
        for list in nested {
            self.block(list, ParaKind::Body);
        }
    }

    fn figure(&mut self, node: &'d Node, kind: ParaKind) {
        if !has_image(node) {
            self.container(node, kind);
            return;
        }
        self.place_entries(node, true);
        let mut buf = Buf::default();
        let mut caption = String::new();
        for child in &node.children {
            match child {
                Child::El(n) if n.name == "figcaption" => {
                    caption = collapse_spaces(&n.text());
                }
                Child::El(n) => self.inline_el(n, Marks::default(), &mut buf, false),
                Child::Text(t) => buf.push_text(t, Marks::default()),
            }
        }
        if !caption.is_empty() {
            if let Some(Piece::Image(image)) =
                buf.pieces.iter_mut().find(|p| matches!(p, Piece::Image(_)))
            {
                image.caption = Some(caption);
            }
        }
        self.finish(buf, kind, Some(node), false);
    }

    /// An element holding blocks: each block in turn, with any loose text
    /// between them as paragraphs of its own.
    fn container(&mut self, node: &'d Node, kind: ParaKind) {
        self.place_entries(node, false);
        let mut loose = Buf::default();
        for child in &node.children {
            match child {
                Child::Text(t) => loose.push_text(t, Marks::default()),
                Child::El(n) if is_block(&n.name) => {
                    let run = std::mem::take(&mut loose);
                    if !run.pieces.is_empty() || run.ornament {
                        self.finish(run, kind, None, false);
                    }
                    self.block(n, kind);
                }
                Child::El(n) => self.inline_el(n, Marks::default(), &mut loose, false),
            }
        }
        if !loose.pieces.is_empty() || loose.ornament {
            self.finish(loose, kind, None, false);
        }
    }

    fn block(&mut self, node: &'d Node, kind: ParaKind) {
        if self.skip.contains(&ptr(node)) || has_semantic(node, NOTE_TYPES) {
            return;
        }
        let kind = if is_quote_class(node) {
            ParaKind::Quote
        } else {
            kind
        };
        match node.name.as_str() {
            "script" | "style" | "nav" | "head" | "title" => {}
            "hr" => {
                self.place_entries(node, false);
                self.push(
                    Paragraph {
                        kind: ParaKind::SceneBreak,
                        pieces: Vec::new(),
                    },
                    false,
                );
            }
            "ul" | "ol" => {
                self.place_entries(node, false);
                let ordered = node.name == "ol";
                for child in node.elements() {
                    if child.name == "li" {
                        self.list_item(child, ordered);
                    } else {
                        self.block(child, kind);
                    }
                }
            }
            "blockquote" => self.container(node, ParaKind::Quote),
            "figure" => self.figure(node, kind),
            "table" => {
                self.dropped.tables += 1;
                self.container(node, kind);
            }
            "pre" | "p" => self.leaf(node, kind),
            name => match heading_level(name) {
                Some(level) => {
                    let heading = self.heading_kind(level);
                    self.leaf(node, heading);
                }
                None if has_block_child(node) => self.container(node, kind),
                None => self.leaf(node, kind),
            },
        }
    }
}

// ============================================================================
// Reading the book
// ============================================================================

/// The matter page an EPUB section's markup names, from its `epub:type`
/// or `role` values and the landmarks pointing at it. `None` for a story
/// section or one the markup says nothing about.
fn semantic_role(semantics: &[String], landmarks: &[&str]) -> Option<SectionRole> {
    if semantics.iter().any(|t| STORY_TYPES.contains(&t.as_str())) {
        return None;
    }
    semantics
        .iter()
        .map(String::as_str)
        .chain(landmarks.iter().copied())
        .find_map(|t| {
            Some(match t {
                "titlepage" | "title-page" => SectionRole::TitlePage,
                "halftitlepage" | "halftitle" => SectionRole::HalfTitle,
                "copyright-page" | "copyright" => SectionRole::Copyright,
                "dedication" => SectionRole::Dedication,
                "toc" => SectionRole::Contents,
                "acknowledgments" | "acknowledgements" => SectionRole::Acknowledgments,
                "seriespage" | "adcard" => SectionRole::AlsoBy,
                "credits" | "other-credits" | "contributors" | "imprint" | "colophon" => {
                    SectionRole::OtherPage
                }
                "cover" | "index" | "endnotes" | "rearnotes" | "footnotes" | "landmarks"
                | "page-list" | "loi" | "lot" | "imprimatur" => SectionRole::Skip,
                _ => return None,
            })
        })
}

/// A notes or index section: its notes are already at their references,
/// and an ebook's index has no page numbers.
fn is_notes_title(title: &str) -> bool {
    matches!(
        norm(title).as_str(),
        "notes" | "endnotes" | "footnotes" | "index"
    )
}

/// Part-like top-level entries (little text of their own before their first
/// chapter) make the contents' top level parts; otherwise the top level is
/// chapters and the next level sections of them, kept as subheadings.
fn suggest_roles(paragraphs: &mut [Paragraph], max_depth: u8) -> BTreeMap<u8, HeadingRole> {
    let mut roles = BTreeMap::new();
    let mut with_children = 0;
    let mut part_like = 0;
    let mut i = 0;
    let mut childless_tops = Vec::new();
    while i < paragraphs.len() {
        if paragraphs[i].kind != ParaKind::Heading(1) {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        let mut own_words = 0;
        let mut has_child = false;
        while j < paragraphs.len() && paragraphs[j].kind != ParaKind::Heading(1) {
            if paragraphs[j].kind == ParaKind::Heading(2) {
                has_child = true;
            } else if !has_child {
                own_words += paragraphs[j].text().split_whitespace().count();
            }
            j += 1;
        }
        if has_child {
            with_children += 1;
            if own_words < 150 {
                part_like += 1;
            }
        } else {
            childless_tops.push(i);
        }
        i = j;
    }
    let parts = max_depth >= 2 && with_children > 0 && part_like * 2 > with_children;
    if parts {
        // A prologue or epilogue beside the parts is a chapter, not a part.
        for i in childless_tops {
            paragraphs[i].kind = ParaKind::Heading(2);
        }
        roles.insert(1, HeadingRole::Part);
        roles.insert(2, HeadingRole::Chapter);
    } else {
        roles.insert(1, HeadingRole::Chapter);
        roles.insert(2, HeadingRole::Text);
    }
    for level in 3..=9 {
        roles.insert(level, HeadingRole::Text);
    }
    roles
}

/// Read an EPUB's bytes. `choices` keeps (true) or leaves out (false)
/// sections by path, over the importer's own guess.
pub(crate) fn read_epub(bytes: &[u8]) -> Result<EpubBook, DocxError> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| DocxError::NotEpub)?;
    let container = read_part(&mut zip, "META-INF/container.xml")?.ok_or(DocxError::NotEpub)?;
    let opf_path = xml::parse(&container)
        .find("rootfile")
        .and_then(|r| r.attr("full-path"))
        .map(|p| p.trim_start_matches('/').to_string())
        .ok_or(DocxError::NotEpub)?;
    if is_protected(&mut zip)? {
        return Err(DocxError::Protected);
    }
    let opf = read_part(&mut zip, &opf_path)?.ok_or(DocxError::NotEpub)?;
    let pkg = read_package(&opf, &opf_path);

    // Contents: the EPUB 3 navigation document, else the EPUB 2 NCX.
    let mut toc = Vec::new();
    let mut landmarks: Vec<(String, String)> = pkg.guide.clone();
    if let Some(nav_path) = &pkg.nav {
        if let Some(nav) = read_part(&mut zip, nav_path)? {
            let (entries, marks) = read_nav(&xml::parse(&html_entities(&nav)), nav_path);
            toc = entries;
            landmarks.extend(marks);
        }
    }
    if toc.is_empty() {
        if let Some(ncx_path) = &pkg.ncx {
            if let Some(ncx) = read_part(&mut zip, ncx_path)? {
                toc = read_ncx(&html_entities(&ncx), ncx_path);
            }
        }
    }
    toc.retain(|e| e.depth <= 3);

    let mut docs = Vec::new();
    for (path, _) in &pkg.spine {
        let Some(text) = read_part(&mut zip, path)? else {
            continue;
        };
        docs.push(Loaded {
            path: path.clone(),
            root: xml::parse(&html_entities(&text)),
        });
    }

    // Which sections to read, and which are matter pages.
    struct Plan {
        read: bool,
        title: String,
        matter: bool,
        hint: Option<SectionRole>,
    }
    let mut plans = Vec::new();
    for (index, doc) in docs.iter().enumerate() {
        let linear = pkg
            .spine
            .iter()
            .find(|(p, _)| *p == doc.path)
            .is_none_or(|(_, l)| *l);
        let body = doc.body();
        let sem = body.map(section_semantics).unwrap_or_default();
        let marks: Vec<&str> = landmarks
            .iter()
            .filter(|(_, p)| *p == doc.path)
            .map(|(k, _)| k.as_str())
            .collect();
        let toc_title = toc
            .iter()
            .find(|e| e.path == doc.path && !e.title.is_empty())
            .map(|e| strip_entry_number(&e.title));
        let title = toc_title
            .or_else(|| body.and_then(first_heading))
            .or_else(|| doc.title())
            .unwrap_or_else(|| "Untitled section".to_string());
        let words = body.map_or(0, |b| b.text().split_whitespace().count());
        let has_cover = pkg.cover_image.as_ref().is_some_and(|cover| {
            let mut imgs = Vec::new();
            if let Some(b) = body {
                descendants(b, "img", &mut imgs);
                descendants(b, "image", &mut imgs);
            }
            imgs.iter().any(|i| {
                i.attr("src")
                    .or_else(|| i.attr("href"))
                    .is_some_and(|s| resolve(&doc.path, s).0 == *cover)
            })
        });
        // A picture with no text at the very start is the cover.
        let cover = words == 0 && body.is_some_and(has_image) && (index == 0 || has_cover);
        let is_nav = pkg.nav.as_deref() == Some(doc.path.as_str());
        let hint = semantic_role(&sem, &marks)
            .or_else(|| is_notes_title(&title).then_some(SectionRole::Skip));
        plans.push(Plan {
            read: linear && !is_nav && !cover && body.is_some(),
            matter: hint.is_some() || is_matter_title(&title),
            title,
            hint,
        });
    }

    // Contents entries that lead into a section that is read.
    let read_paths: HashSet<&str> = docs
        .iter()
        .zip(&plans)
        .filter(|(_, p)| p.read)
        .map(|(d, _)| d.path.as_str())
        .collect();
    let book_title = pkg.title.as_deref().map(norm).unwrap_or_default();
    let mut toc: Vec<TocEntry> = toc
        .into_iter()
        .filter(|e| read_paths.contains(e.path.as_str()) && !e.title.is_empty())
        // An entry naming the book itself (a single-file book's title line)
        // is the title, not a part.
        .filter(|e| book_title.is_empty() || norm(&e.title) != book_title)
        .collect();
    if let Some(top) = toc.iter().map(|e| e.depth).min() {
        for entry in &mut toc {
            entry.depth -= top - 1;
            entry.title = strip_entry_number(&entry.title);
        }
    }
    let from_contents = !toc.is_empty();

    let mut ids = Ids::new();
    for doc in &docs {
        if let Some(body) = doc.body() {
            index_ids(body, None, &doc.path, &mut ids);
        }
    }
    let mut walker = Walker {
        zip,
        ids,
        skip: HashSet::new(),
        cover_image: pkg.cover_image.clone(),
        from_contents,
        images: Vec::new(),
        image_cache: HashMap::new(),
        dropped: Default::default(),
        path: String::new(),
        entries: Vec::new(),
        pending: None,
        opening: false,
        out: Vec::new(),
    };
    // Notes: every element a note reference in a read section points at.
    for (doc, plan) in docs.iter().zip(&plans) {
        let Some(body) = doc.body().filter(|_| plan.read) else {
            continue;
        };
        walker.path = doc.path.clone();
        let mut sups = Vec::new();
        descendants(body, "sup", &mut sups);
        let in_sup: HashSet<usize> = sups
            .iter()
            .flat_map(|s| {
                let mut links = Vec::new();
                descendants(s, "a", &mut links);
                links.into_iter().map(ptr)
            })
            .collect();
        let mut links = Vec::new();
        descendants(body, "a", &mut links);
        for a in links {
            if let Some(note) = walker.note_target(a, in_sup.contains(&ptr(a))) {
                walker.skip.insert(ptr(note));
            }
        }
    }

    let mut max_depth = 0;
    // Sections with no contents entry of their own before the first entry
    // or after the last (or anywhere, for matter pages) get a heading from
    // their title, so each is a section the importer can name. Others
    // continue the chapter before them (a chapter split over two files).
    let with_entries: Vec<bool> = docs
        .iter()
        .map(|d| toc.iter().any(|e| e.path == d.path))
        .collect();
    let first_entry = with_entries.iter().position(|w| *w);
    let last_entry = with_entries.iter().rposition(|w| *w);
    let mut section_hints = BTreeMap::new();
    for (i, (doc, plan)) in docs.iter().zip(&plans).enumerate() {
        if !plan.read {
            continue;
        }
        let Some(body) = doc.body() else { continue };
        let outside = from_contents
            && (first_entry.is_none_or(|f| i < f) || last_entry.is_none_or(|l| i > l));
        let heading = if with_entries[i] {
            toc.iter()
                .find(|e| e.path == doc.path)
                .map(|e| e.title.clone())
        } else if plan.matter || outside {
            walker.place_heading(1, plan.title.clone());
            Some(plan.title.clone())
        } else {
            None
        };
        if let (Some(heading), Some(hint)) = (heading, plan.hint) {
            section_hints.entry(heading).or_insert(hint);
        }
        walker.path = doc.path.clone();
        walker.entries = toc
            .iter()
            .filter(|e| e.path == doc.path)
            .map(|e| (e.fragment.clone(), e.depth, e.title.clone()))
            .collect();
        max_depth = toc
            .iter()
            .filter(|e| e.path == doc.path)
            .map(|e| e.depth)
            .fold(max_depth, u8::max);
        // Entries for the top of the file, or for an id it doesn't have.
        let path = doc.path.clone();
        let mut i = 0;
        while i < walker.entries.len() {
            let at_top = walker.entries[i]
                .0
                .as_ref()
                .is_none_or(|f| !walker.ids.contains_key(&(path.clone(), f.clone())));
            if at_top {
                let (_, depth, title) = walker.entries.remove(i);
                walker.place_heading(depth, title);
            } else {
                i += 1;
            }
        }
        walker.container(body, ParaKind::Body);
        walker.entries.clear();
    }

    let mut paragraphs = walker.out;
    let roles = if from_contents {
        suggest_roles(&mut paragraphs, max_depth)
    } else {
        BTreeMap::new()
    };
    let images = walker
        .images
        .into_iter()
        .filter(|image| {
            paragraphs.iter().any(|p| {
                p.pieces
                    .iter()
                    .any(|piece| matches!(piece, Piece::Image(i) if i.id == image.id))
            })
        })
        .collect();
    let cover = pkg.cover_image.as_deref().and_then(|path| {
        let bytes = read_bytes(&mut walker.zip, path, MAX_IMAGE_BYTES).ok()??;
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        ImportedImage::new(name, bytes)
    });
    Ok(EpubBook {
        document: Document {
            paragraphs,
            dropped: walker.dropped,
            title: pkg.title,
            images,
            cover,
        },
        author: pkg.author,
        language: pkg.language,
        section_hints,
        from_contents,
        roles,
    })
}

#[cfg(test)]
#[path = "epub_tests.rs"]
mod tests;
