//! Retail EPUB 3 for KDP, Draft2Digital, Apple Books and Kobo.
//!
//! The EPUB reads the same layout model as the print PDF
//! ([`build_doc`] with [`Target::Ebook`]), so matter pages, copyright text,
//! drop caps and small-caps lead-ins agree between editions. Only the ebook
//! adds links (store pages, newsletter) and skips print-only pages (the half
//! title).
//!
//! Book text is escaped once, here, as it goes into XHTML.

use super::kepub::kobo_body;
use super::page_list::{marker_html, Anchor, PageBreaks};
use super::print_layout::{
    build_doc, join_words, Align, MatterLayout, PrintBlock, PrintDoc, PrintInputs, PrintRun,
    PrintSection, Target,
};
use super::typst_world::FONT_ASSETS;
use crate::db::publish::{
    ChapterNumberStyle, HeadingAlign, MatterKind, Placement, PresetSettings, Store,
};
use serde::Deserialize;
use std::io::Write;
use std::sync::OnceLock;

// ============================================================================
// Platform rules
// ============================================================================

/// A store's ebook rules and package tweaks, from `resources/stores/*.toml`.
/// Every limit is optional: a store checks only what it publishes.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct StoreProfile {
    pub name: String,
    /// The store expects the cover inside the EPUB (KDP takes it separately).
    pub cover_expected: bool,
    /// False keeps the cover page out of the reading order (`linear="no"`).
    #[serde(default = "yes")]
    pub cover_in_reading_order: bool,
    #[serde(default)]
    pub cover_min_width_px: u32,
    #[serde(default)]
    pub cover_min_height_px: u32,
    #[serde(default)]
    pub cover_min_short_side_px: u32,
    /// Who sets the minimum size and the shorter-side rule, when the profile
    /// combines several stores (the generic one). Defaults to `name`.
    #[serde(default)]
    pub cover_min_by: Option<String>,
    #[serde(default)]
    pub cover_short_side_by: Option<String>,
    pub cover_ideal_height_px: u32,
    #[serde(default)]
    pub cover_max_side_px: Option<u32>,
    #[serde(default)]
    pub cover_max_bytes: Option<u64>,
    /// Height over width the store suggests, as a range.
    #[serde(default)]
    pub cover_ratio_min: Option<f32>,
    #[serde(default)]
    pub cover_ratio_max: Option<f32>,
    #[serde(default)]
    pub cover_ratio_note: Option<String>,
    /// The cover must be RGB (not greyscale or CMYK).
    #[serde(default)]
    pub cover_rgb_only: bool,
    #[serde(default)]
    pub image_max_bytes: Option<u64>,
    #[serde(default)]
    pub image_max_pixels: Option<u64>,
    /// Image types the store reads; empty takes any the EPUB allows.
    #[serde(default)]
    pub image_types: Vec<String>,
    #[serde(default)]
    pub svg_max_px: Option<u32>,
    /// Largest XHTML document, in bytes.
    #[serde(default)]
    pub doc_max_bytes: Option<u64>,
    /// Write `ibooks:specified-fonts` when fonts are embedded (Apple Books).
    #[serde(default)]
    pub specified_fonts: bool,
}

fn yes() -> bool {
    true
}

const GENERIC: &str = include_str!("../../../resources/stores/generic.toml");
const KINDLE: &str = include_str!("../../../resources/stores/kindle.toml");
const APPLE: &str = include_str!("../../../resources/stores/apple.toml");
const KOBO: &str = include_str!("../../../resources/stores/kobo.toml");
const GOOGLE: &str = include_str!("../../../resources/stores/google.toml");

/// The bundled profile for a store.
pub fn store_profile(store: Store) -> &'static StoreProfile {
    static CELLS: [OnceLock<StoreProfile>; 5] = [
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
    ];
    let (i, text) = match store {
        Store::Generic => (0, GENERIC),
        Store::Kindle => (1, KINDLE),
        Store::Apple => (2, APPLE),
        Store::Kobo => (3, KOBO),
        Store::Google => (4, GOOGLE),
    };
    // Bundled and parsed in tests, so a failure is a build defect.
    CELLS[i].get_or_init(|| toml::from_str(text).expect("bundled store profile parses"))
}

// ============================================================================
// Images
// ============================================================================

/// A raster image's type and size, read from its header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageInfo {
    pub media_type: &'static str,
    pub extension: &'static str,
    pub width: u32,
    pub height: u32,
    pub colour: ColourMode,
}

/// How an image stores colour, as far as its header says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColourMode {
    Rgb,
    Grey,
    Cmyk,
}

fn be16(b: &[u8], at: usize) -> Option<u32> {
    Some(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?]) as u32)
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *b.get(at)?,
        *b.get(at + 1)?,
        *b.get(at + 2)?,
        *b.get(at + 3)?,
    ]))
}

/// The type and pixel size of a PNG or JPEG. `None` for anything else.
pub fn sniff_image(bytes: &[u8]) -> Option<ImageInfo> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16) == Some(b"IHDR") {
        return Some(ImageInfo {
            media_type: "image/png",
            extension: "png",
            width: be32(bytes, 16)?,
            height: be32(bytes, 20)?,
            // PNG colour types 0 and 4 are greyscale; 2, 3 and 6 are colour.
            colour: match bytes.get(25) {
                Some(0 | 4) => ColourMode::Grey,
                _ => ColourMode::Rgb,
            },
        });
    }
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    // Walk the JPEG segments to the first start-of-frame marker.
    let mut at = 2;
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xFF {
            return None;
        }
        let marker = bytes[at + 1];
        if marker == 0xFF {
            at += 1;
            continue;
        }
        let len = be16(bytes, at + 2)? as usize;
        let is_sof = matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if is_sof {
            return Some(ImageInfo {
                media_type: "image/jpeg",
                extension: "jpg",
                height: be16(bytes, at + 5)?,
                width: be16(bytes, at + 7)?,
                // The frame's component count: 1 grey, 3 YCbCr, 4 CMYK/YCCK.
                colour: match bytes.get(at + 9) {
                    Some(1) => ColourMode::Grey,
                    Some(4) => ColourMode::Cmyk,
                    _ => ColourMode::Rgb,
                },
            });
        }
        at += 2 + len;
    }
    None
}

/// A store's problems with a cover, as warnings. The cover is never changed.
pub fn cover_warnings(info: &ImageInfo, bytes: usize, store: &StoreProfile) -> Vec<String> {
    let mut out = Vec::new();
    let (w, h) = (info.width, info.height);
    let name = &store.name;
    if w < store.cover_min_width_px || h < store.cover_min_height_px {
        out.push(format!(
            "The cover is {w} × {h} px. {} needs at least {} × {} px; {} px tall is ideal.",
            store.cover_min_by.as_deref().unwrap_or(name),
            store.cover_min_width_px,
            store.cover_min_height_px,
            store.cover_ideal_height_px
        ));
    } else if w.min(h) < store.cover_min_short_side_px {
        out.push(format!(
            "The cover is {w} × {h} px. {} wants at least {} px on the shorter side; {} px tall is ideal.",
            store.cover_short_side_by.as_deref().unwrap_or(name),
            store.cover_min_short_side_px,
            store.cover_ideal_height_px
        ));
    }
    if let Some(max) = store.cover_max_side_px.filter(|max| w.max(h) > *max) {
        out.push(format!(
            "The cover is {w} × {h} px. {name} accepts at most {max} px on a side."
        ));
    }
    if w > h {
        out.push(
            "The cover is wider than it is tall. Ebook covers are portrait, about 1.6 times taller than wide."
                .into(),
        );
    } else if w > 0 {
        let ratio = h as f32 / w as f32;
        let low = store.cover_ratio_min.is_some_and(|min| ratio < min);
        let high = store.cover_ratio_max.is_some_and(|max| ratio > max);
        if low || high {
            out.push(format!(
                "The cover is {w} × {h} px, {ratio:.2} times taller than wide. {}.",
                store
                    .cover_ratio_note
                    .as_deref()
                    .unwrap_or("Its shape is unusual for this store")
            ));
        }
    }
    if store.cover_rgb_only && info.colour != ColourMode::Rgb {
        out.push(format!(
            "The cover is saved in {}. {name} needs RGB colour; export it as RGB.",
            match info.colour {
                ColourMode::Cmyk => "CMYK",
                _ => "greyscale",
            }
        ));
    } else if info.colour == ColourMode::Cmyk {
        out.push(
            "The cover is saved in CMYK, which ebook stores and readers show wrongly. Export it as RGB."
                .into(),
        );
    }
    if let Some(max) = store.cover_max_bytes.filter(|max| bytes as u64 > *max) {
        out.push(format!(
            "The cover file is {:.1} MB. {name} accepts up to {} MB.",
            bytes as f64 / 1_000_000.0,
            max / 1_000_000
        ));
    }
    out
}

/// A store's problems with the package's other images and documents.
pub fn package_warnings(store: &StoreProfile, assets: &[Asset], docs: &[Doc]) -> Vec<String> {
    let mut out = Vec::new();
    let name = &store.name;
    for asset in assets.iter().filter(|a| {
        a.media_type.starts_with("image/") && a.properties.as_deref() != Some("cover-image")
    }) {
        if store
            .image_max_bytes
            .is_some_and(|max| asset.bytes.len() as u64 > max)
        {
            out.push(format!(
                "{} is over {} MB; {name} asks for smaller images.",
                asset.href,
                store.image_max_bytes.unwrap_or(0) / 1_000_000
            ));
        }
        if !store.image_types.is_empty() && !store.image_types.contains(&asset.media_type) {
            out.push(format!(
                "{} is {}, which {name} doesn't read.",
                asset.href, asset.media_type
            ));
        }
        if let Some(info) = sniff_image(&asset.bytes) {
            let pixels = info.width as u64 * info.height as u64;
            if let Some(max) = store.image_max_pixels.filter(|max| pixels > *max) {
                out.push(format!(
                    "{} is {} × {} px ({:.1} million pixels). {name} takes at most {:.1} million.",
                    asset.href,
                    info.width,
                    info.height,
                    pixels as f64 / 1e6,
                    max as f64 / 1e6
                ));
            }
        }
    }
    if let Some(max) = store.doc_max_bytes {
        for doc in docs.iter().filter(|d| d.body.len() as u64 > max) {
            out.push(format!(
                "“{}” is {:.1} MB of text. {name} suggests under {} MB per document; split the chapter in the manuscript.",
                doc.title,
                doc.body.len() as f64 / 1e6,
                max / 1_000_000
            ));
        }
    }
    out
}

/// A scene-break glyph that most e-reader fonts lack (fleurons, dingbats)
/// goes in as an image; asterisks and dashes stay text.
pub fn glyph_needs_image(glyph: &str) -> bool {
    glyph.chars().any(|c| {
        let n = c as u32;
        !(n < 0x0250 || (0x2000..=0x206F).contains(&n))
    })
}

// ============================================================================
// Package model
// ============================================================================

/// A file in the package other than an XHTML document.
#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub id: String,
    /// Relative to `OEBPS/`.
    pub href: String,
    pub media_type: String,
    pub properties: Option<String>,
    pub bytes: Vec<u8>,
}

/// One XHTML document in reading order.
#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    pub id: String,
    pub href: String,
    /// Plain-text title for `<title>`, the TOC and the NCX.
    pub title: String,
    /// TOC depth: 0 leaves it out, 1 is top level, 2 sits under a part.
    pub toc_level: u8,
    /// The `<body>` contents.
    pub body: String,
    /// `frontmatter`, `bodymatter` or `backmatter`.
    pub matter: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Landmark {
    pub kind: &'static str,
    pub label: &'static str,
    pub href: String,
}

/// Everything that goes in the `.epub`, built in memory.
#[derive(Debug, Clone)]
pub struct EpubPackage {
    pub title: String,
    pub language: String,
    pub css: String,
    pub docs: Vec<Doc>,
    pub assets: Vec<Asset>,
    pub landmarks: Vec<Landmark>,
    pub opf: String,
    pub nav: String,
    pub ncx: String,
    pub warnings: Vec<String>,
}

/// Files the writer can't make from the database: the cover (read from
/// disk) and the ornament PNG (drawn by Typst). Both optional.
#[derive(Debug, Clone, Default)]
pub struct Extras {
    pub cover: Option<Vec<u8>>,
    pub ornament_png: Option<Vec<u8>>,
    /// Print page numbers from a print edition (`page_list.rs`).
    pub page_breaks: Option<PageBreaks>,
    /// That print edition's ISBN, for `dc:source`.
    pub page_source_isbn: Option<String>,
}

// ============================================================================
// XHTML
// ============================================================================

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            // Control characters are not allowed in XML 1.0.
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

/// A link target the ebook can use: `http(s)` and `mailto` only. A bare
/// domain such as `example.com/news` gets `https://`.
pub fn safe_url(raw: &str) -> Option<String> {
    let url = raw.trim();
    if url.is_empty() || url.chars().any(char::is_whitespace) {
        return None;
    }
    let lower = url.to_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")
    {
        return Some(url.to_string());
    }
    if !lower.contains(':') && lower.contains('.') {
        return Some(format!("https://{url}"));
    }
    None
}

fn runs_html(runs: &[PrintRun]) -> String {
    let mut out = String::new();
    for run in runs {
        if run.br {
            out.push_str("<br/>");
            continue;
        }
        if let Some(note) = &run.note {
            out.push_str(&format!(
                "<sup><a class=\"noteref\" epub:type=\"noteref\" role=\"doc-noteref\" id=\"r{n}\" href=\"#n{n}\">{n}</a></sup>",
                n = note.n
            ));
            continue;
        }
        if run.text.is_empty() {
            continue;
        }
        let mut open = String::new();
        let mut close: Vec<&str> = Vec::new();
        let link = run.link.as_deref().and_then(safe_url);
        if let Some(url) = &link {
            open.push_str(&format!("<a href=\"{}\">", escape(url)));
            close.push("</a>");
        }
        for (on, start, end) in [
            (run.i, "<em>", "</em>"),
            (run.b, "<strong>", "</strong>"),
            (run.u, "<span class=\"u\">", "</span>"),
            (run.s, "<s>", "</s>"),
            (run.sc, "<span class=\"sc\">", "</span>"),
        ] {
            if on {
                open.push_str(start);
                close.push(end);
            }
        }
        // A word space takes the style of the word after it (see
        // `join_words`); keep it outside the tags so a struck-through or
        // linked word doesn't start with a struck or underlined space.
        let text = if open.is_empty() {
            run.text.as_str()
        } else {
            let trimmed = run.text.trim_start_matches(' ');
            out.push_str(&run.text[..run.text.len() - trimmed.len()]);
            trimmed
        };
        if text.is_empty() {
            continue;
        }
        out.push_str(&open);
        out.push_str(&escape(text));
        for end in close.iter().rev() {
            out.push_str(end);
        }
    }
    out
}

const ORNAMENT_HREF: &str = "images/ornament.png";

struct Ctx<'a> {
    glyph: &'a str,
    ornament_image: bool,
    page_breaks: Option<&'a PageBreaks>,
}

impl Ctx<'_> {
    fn scene_break(&self) -> String {
        if self.ornament_image {
            format!(
                "<div class=\"scene-break\"><img class=\"ornament\" src=\"{ORNAMENT_HREF}\" alt=\"Scene break\"/></div>"
            )
        } else if self.glyph.trim().is_empty() {
            "<hr class=\"scene-space\"/>".into()
        } else {
            format!(
                "<p class=\"scene-break\" role=\"separator\" aria-label=\"Scene break\">{}</p>",
                escape(self.glyph.trim())
            )
        }
    }
}

fn blocks_html(blocks: &[PrintBlock], ctx: &Ctx, out: &mut String) {
    for block in blocks {
        match block {
            PrintBlock::P {
                runs,
                indent,
                align,
                drop,
                words,
            } => {
                let mut classes: Vec<&str> = Vec::new();
                if !indent {
                    classes.push("noindent");
                }
                if *align == Align::Center {
                    classes.push("center");
                }
                let inner = match drop {
                    Some(initial) => {
                        classes.push("opener");
                        let rest = join_words(words.clone());
                        format!(
                            "<span class=\"dropcap\">{}</span>{}",
                            escape(initial),
                            runs_html(&rest)
                        )
                    }
                    None => runs_html(runs),
                };
                if inner.is_empty() {
                    continue;
                }
                if classes.is_empty() {
                    out.push_str(&format!("<p>{inner}</p>\n"));
                } else {
                    out.push_str(&format!("<p class=\"{}\">{inner}</p>\n", classes.join(" ")));
                }
            }
            PrintBlock::H { runs, level } => {
                let tag = if *level <= 3 { "h2" } else { "h3" };
                out.push_str(&format!("<{tag}>{}</{tag}>\n", runs_html(runs)));
            }
            PrintBlock::Image {
                file, alt, caption, ..
            } => {
                out.push_str(&format!(
                    "<figure class=\"figure\">\n<img src=\"{}\" alt=\"{}\"/>\n",
                    escape(file),
                    escape(alt)
                ));
                if !caption.is_empty() {
                    out.push_str(&format!(
                        "<figcaption>{}</figcaption>\n",
                        runs_html(caption)
                    ));
                }
                out.push_str("</figure>\n");
            }
            PrintBlock::Notes { notes } => {
                out.push_str("<section class=\"endnotes\" epub:type=\"endnotes\" role=\"doc-endnotes\">\n<h2>Notes</h2>\n<ol>\n");
                for note in notes {
                    out.push_str(&format!("<li id=\"n{}\" epub:type=\"endnote\">", note.n));
                    let last = note.paragraphs.len().saturating_sub(1);
                    for (i, p) in note.paragraphs.iter().enumerate() {
                        out.push_str("<p>");
                        out.push_str(&runs_html(p));
                        if i == last {
                            out.push_str(&format!(
                                " <a class=\"backlink\" href=\"#r{}\" role=\"doc-backlink\" aria-label=\"Back to text\">\u{21A9}\u{FE0E}</a>",
                                note.n
                            ));
                        }
                        out.push_str("</p>");
                    }
                    out.push_str("</li>\n");
                }
                out.push_str("</ol>\n</section>\n");
            }
            PrintBlock::Verse { lines, stanza } => {
                let class = if *stanza { "verse stanza" } else { "verse" };
                let inner: Vec<String> = lines
                    .iter()
                    .map(|line| format!("<span class=\"line\">{}</span>", runs_html(line)))
                    .collect();
                out.push_str(&format!(
                    "<p class=\"{class}\">{}</p>\n",
                    inner.join("<br/>")
                ));
            }
            PrintBlock::Break { ornament, .. } => {
                if *ornament {
                    out.push_str(&ctx.scene_break());
                } else {
                    out.push_str("<hr class=\"scene-space\"/>");
                }
                out.push('\n');
            }
            PrintBlock::Quote { blocks } => {
                out.push_str("<blockquote>\n");
                blocks_html(blocks, ctx, out);
                out.push_str("</blockquote>\n");
            }
            PrintBlock::List { ordered, items } => {
                let tag = if *ordered { "ol" } else { "ul" };
                out.push_str(&format!("<{tag}>\n"));
                for item in items {
                    out.push_str("<li>");
                    blocks_html(item, ctx, out);
                    out.push_str("</li>\n");
                }
                out.push_str(&format!("</{tag}>\n"));
            }
        }
    }
}

/// A complete XHTML content document.
pub fn xhtml_document(title: &str, language: &str, matter: &str, body: &str) -> String {
    let lang = escape(language);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" lang=\"{lang}\" xml:lang=\"{lang}\">\n<head>\n<meta charset=\"UTF-8\"/>\n<title>{}</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"styles/book.css\"/>\n</head>\n<body epub:type=\"{matter}\">\n{body}</body>\n</html>\n",
        escape(title)
    )
}

// ============================================================================
// CSS
// ============================================================================

/// Bundled font files for the preset's families, when the edition embeds
/// fonts. Families that aren't bundled are skipped (and warned about).
fn font_files(preset: &PresetSettings) -> Vec<(&'static str, &'static str, &'static [u8])> {
    let wanted = [
        preset.body_font.trim().to_lowercase(),
        preset.heading_font.trim().to_lowercase(),
    ];
    FONT_ASSETS
        .iter()
        .filter(|(_, family, _)| wanted.contains(&family.to_lowercase()))
        .copied()
        .collect()
}

fn font_face(file: &str, family: &str) -> String {
    let italic = file.contains("Italic");
    let weight = if file.contains("SemiBold") {
        600
    } else if file.contains("Bold") {
        700
    } else {
        400
    };
    format!(
        "@font-face {{\n  font-family: \"{family}\";\n  font-style: {};\n  font-weight: {weight};\n  src: url(\"../fonts/{file}\");\n}}\n",
        if italic { "italic" } else { "normal" }
    )
}

/// The stylesheet. Restrained on purpose: no font is forced unless the
/// edition embeds one, sizes are relative, and every effect (drop caps,
/// small caps) falls back to plain text on readers that ignore it.
pub fn build_css(preset: &PresetSettings, hyphenate: bool, embed_fonts: bool) -> String {
    let mut css = String::new();
    let (body_family, heading_family) = if embed_fonts {
        for (file, family, _) in font_files(preset) {
            css.push_str(&font_face(file, family));
        }
        (
            format!("  font-family: \"{}\", serif;\n", preset.body_font.trim()),
            format!(
                "  font-family: \"{}\", serif;\n",
                preset.heading_font.trim()
            ),
        )
    } else {
        (String::new(), String::new())
    };
    let align = if preset.justify { "justify" } else { "left" };
    let hyphens = if hyphenate { "auto" } else { "manual" };
    let heading_align = match preset.heading_align {
        HeadingAlign::Center => "center",
        HeadingAlign::Left => "left",
    };
    // A sink in ems, roughly following the print sink, kept modest so a
    // small phone screen still shows text under the heading.
    let sink_em = (preset.chapter_sink_in * 1.5).clamp(1.0, 4.0);

    css.push_str(&format!(
        "body {{\n{body_family}  margin: 0;\n  padding: 0;\n}}\n\
p {{\n  margin: 0;\n  text-indent: 1.2em;\n  text-align: {align};\n  -webkit-hyphens: {hyphens};\n  -epub-hyphens: {hyphens};\n  hyphens: {hyphens};\n  orphans: 2;\n  widows: 2;\n}}\n\
p.noindent {{\n  text-indent: 0;\n}}\n\
p.center, .center {{\n  text-indent: 0;\n  text-align: center;\n}}\n\
h1, h2, h3 {{\n{heading_family}  font-weight: normal;\n  line-height: 1.25;\n  text-indent: 0;\n  -webkit-hyphens: none;\n  hyphens: none;\n  page-break-after: avoid;\n  break-after: avoid;\n}}\n\
h1 {{\n  font-size: 1.5em;\n  text-align: {heading_align};\n  margin: {sink_em:.1}em 0 1.5em;\n}}\n\
h2 {{\n  font-size: 1.15em;\n  text-align: {heading_align};\n  margin: 1.5em 0 0.75em;\n}}\n\
h3 {{\n  font-size: 1em;\n  font-style: italic;\n  text-align: {heading_align};\n  margin: 1.2em 0 0.5em;\n}}\n\
.chapter-number {{\n  display: block;\n  font-size: 0.7em;\n  letter-spacing: 0.08em;\n  margin-bottom: 0.4em;\n}}\n\
.chapter-title {{\n  display: block;\n}}\n\
h1 .ornament {{\n  display: block;\n  height: 1em;\n  width: auto;\n  margin: 0 auto 0.5em;\n}}\n\
em {{\n  font-style: italic;\n}}\n\
strong {{\n  font-weight: bold;\n}}\n\
.u {{\n  text-decoration: underline;\n}}\n\
.sc {{\n  font-variant: small-caps;\n  letter-spacing: 0.03em;\n}}\n\
.dropcap {{\n  float: left;\n  font-size: 3.2em;\n  line-height: 0.85;\n  margin: 0.06em 0.08em 0 0;\n}}\n\
p.opener + * {{\n  clear: left;\n}}\n\
.scene-break {{\n  text-indent: 0;\n  text-align: center;\n  margin: 1em 0;\n  page-break-inside: avoid;\n  break-inside: avoid;\n}}\n\
.scene-break img {{\n  height: 1.2em;\n  width: auto;\n}}\n\
hr.scene-space {{\n  border: 0;\n  height: 1.2em;\n  margin: 0;\n}}\n\
p.verse {{\n  text-indent: 0;\n  text-align: left;\n  -webkit-hyphens: none;\n  hyphens: none;\n}}\n\
p.stanza {{\n  margin-top: 1.2em;\n}}\n\
p.verse .line {{\n  display: inline-block;\n  padding-left: 2em;\n  text-indent: -2em;\n}}\n\
blockquote {{\n  margin: 1em 1.5em;\n}}\n\
blockquote p {{\n  text-indent: 0;\n}}\n\
ul, ol {{\n  margin: 1em 0 1em 1.5em;\n  padding: 0;\n}}\n\
a {{\n  color: inherit;\n  text-decoration: underline;\n}}\n\
section.titlepage {{\n  text-align: center;\n  margin-top: 4em;\n}}\n\
section.titlepage h1 {{\n  text-align: center;\n  font-size: 2em;\n  margin: 0 0 0.5em;\n}}\n\
section.titlepage p {{\n  text-indent: 0;\n  text-align: center;\n}}\n\
section.titlepage.picture {{\n  margin-top: 0;\n}}\n\
.subtitle {{\n  font-style: italic;\n}}\n\
.series-line {{\n  font-size: 0.9em;\n  letter-spacing: 0.04em;\n  margin-top: 1em;\n}}\n\
.byline {{\n  margin-top: 2em;\n  font-variant: small-caps;\n  letter-spacing: 0.05em;\n}}\n\
.imprint {{\n  margin-top: 3em;\n  font-size: 0.85em;\n}}\n\
section.copyright p {{\n  text-indent: 0;\n  text-align: left;\n  font-size: 0.85em;\n  margin-bottom: 0.6em;\n}}\n\
section.centered {{\n  margin-top: 4em;\n}}\n\
section.centered p {{\n  text-indent: 0;\n  text-align: center;\n}}\n\
section.list p {{\n  text-indent: 0;\n  text-align: center;\n  margin-bottom: 0.8em;\n}}\n\
section.contents ol {{\n  list-style: none;\n  margin: 0;\n  padding: 0;\n}}\n\
section.contents li {{\n  margin: 0.3em 0;\n}}\n\
section.contents li.part {{\n  margin-top: 1em;\n  font-variant: small-caps;\n}}\n\
section.contents li li {{\n  margin-left: 1.5em;\n}}\n\
section.part h1 {{\n  text-align: center;\n  margin-top: 30%;\n}}\n\
section.cover {{\n  text-align: center;\n  margin: 0;\n  padding: 0;\n}}\n\
section.cover img {{\n  max-width: 100%;\n  max-height: 100%;\n}}\n\
figure.figure {{\n  margin: 1.2em 0;\n  text-align: center;\n  page-break-inside: avoid;\n  break-inside: avoid;\n}}\n\
figure.figure img {{\n  max-width: 100%;\n  max-height: 90vh;\n}}\n\
figcaption {{\n  font-size: 0.85em;\n  font-style: italic;\n  text-align: center;\n  margin-top: 0.4em;\n}}\n\
sup {{\n  font-size: 0.7em;\n  line-height: 0;\n  vertical-align: super;\n}}\n\
a.noteref {{\n  text-decoration: none;\n}}\n\
section.endnotes {{\n  margin-top: 2em;\n  font-size: 0.9em;\n}}\n\
section.endnotes ol {{\n  margin-left: 1.5em;\n}}\n\
section.endnotes p {{\n  text-indent: 0;\n  text-align: left;\n  margin-bottom: 0.4em;\n}}\n\
a.backlink {{\n  text-decoration: none;\n}}\n"
    ));
    css
}

// ============================================================================
// Documents
// ============================================================================

fn semantics(kind: MatterKind) -> Option<(&'static str, &'static str)> {
    // (epub:type, ARIA role)
    match kind {
        MatterKind::Copyright => Some(("copyright-page", "")),
        MatterKind::Dedication => Some(("dedication", "doc-dedication")),
        MatterKind::Epigraph => Some(("epigraph", "doc-epigraph")),
        MatterKind::Acknowledgments => Some(("acknowledgments", "doc-acknowledgments")),
        MatterKind::Contents => Some(("toc", "doc-toc")),
        _ => None,
    }
}

fn section_open(class: &str, kind: Option<(&str, &str)>) -> String {
    match kind {
        Some((ty, role)) if !role.is_empty() => {
            format!("<section class=\"{class}\" epub:type=\"{ty}\" role=\"{role}\">\n")
        }
        Some((ty, _)) => format!("<section class=\"{class}\" epub:type=\"{ty}\">\n"),
        None => format!("<section class=\"{class}\">\n"),
    }
}

/// Placeholder in the contents page body, filled once every document's
/// href is known.
const CONTENTS_SLOT: &str = "<!--contents-->";

fn chapter_heading(
    number_text: &str,
    title: &str,
    show_title: bool,
    style: ChapterNumberStyle,
    ornament_image: bool,
) -> String {
    let mut h = String::from("<h1>");
    if style == ChapterNumberStyle::Ornament && ornament_image {
        h.push_str(&format!(
            "<img class=\"ornament\" src=\"{ORNAMENT_HREF}\" alt=\"\"/>"
        ));
    }
    let number = number_text.trim();
    if !number.is_empty() {
        h.push_str(&format!(
            "<span class=\"chapter-number\">{}</span>",
            escape(number)
        ));
        if show_title {
            h.push_str(&format!(
                "<span class=\"chapter-title\">{}</span>",
                escape(title)
            ));
        }
    } else {
        h.push_str(&format!(
            "<span class=\"chapter-title\">{}</span>",
            escape(title)
        ));
    }
    h.push_str("</h1>\n");
    h
}

/// The documents for a layout model, in reading order.
/// The documents in reading order. `pages` collects the print page list
/// (`href#id`, label) when the context carries page breaks.
fn build_docs(
    doc: &PrintDoc,
    inputs: &PrintInputs,
    ctx: &Ctx,
    pages: &mut Vec<(String, String)>,
) -> Vec<Doc> {
    let preset = &inputs.preset;
    let mut docs: Vec<Doc> = Vec::new();
    let (mut front, mut back, mut parts, mut chapters) = (0, 0, 0, 0);
    let mut seen_body = false;
    let mut in_part = false;

    for section in &doc.sections {
        match section {
            PrintSection::Matter {
                kind,
                layout,
                title,
                heading,
                subtitle,
                imprint,
                series_line,
                blocks,
                ..
            } => {
                let placement = if seen_body {
                    Placement::Back
                } else {
                    Placement::Front
                };
                let mut body = String::new();
                let mut toc_level = 0;
                let mut doc_title = title.clone();
                // A second title page adds nothing on a screen.
                if *layout == MatterLayout::HalfTitle {
                    continue;
                }
                let (id, matter) = match placement {
                    Placement::Front => {
                        front += 1;
                        (format!("front-{front:02}"), "frontmatter")
                    }
                    Placement::Back => {
                        back += 1;
                        (format!("back-{back:02}"), "backmatter")
                    }
                };
                match layout {
                    MatterLayout::HalfTitle => unreachable!("skipped above"),
                    MatterLayout::Title if !blocks.is_empty() => {
                        // The manuscript's own title page picture.
                        doc_title = "Title Page".into();
                        body.push_str(
                            "<section class=\"titlepage picture\" epub:type=\"titlepage\">\n",
                        );
                        blocks_html(blocks, ctx, &mut body);
                        body.push_str("</section>\n");
                    }
                    MatterLayout::Title => {
                        doc_title = "Title Page".into();
                        body.push_str("<section class=\"titlepage\" epub:type=\"titlepage\">\n");
                        body.push_str(&format!("<h1>{}</h1>\n", escape(&doc.title)));
                        if let Some(sub) = subtitle {
                            body.push_str(&format!("<p class=\"subtitle\">{}</p>\n", escape(sub)));
                        }
                        if let Some(line) = series_line {
                            body.push_str(&format!(
                                "<p class=\"series-line\">{}</p>\n",
                                escape(line)
                            ));
                        }
                        if !doc.author.is_empty() {
                            body.push_str(&format!(
                                "<p class=\"byline\">{}</p>\n",
                                escape(&doc.author)
                            ));
                        }
                        if let Some(imprint) = imprint {
                            body.push_str(&format!(
                                "<p class=\"imprint\">{}</p>\n",
                                escape(imprint)
                            ));
                        }
                        body.push_str("</section>\n");
                    }
                    MatterLayout::Contents => {
                        doc_title = heading.clone().unwrap_or_else(|| "Contents".into());
                        body.push_str(&section_open("contents", semantics(*kind)));
                        body.push_str(&format!("<h1>{}</h1>\n", escape(&doc_title)));
                        body.push_str(CONTENTS_SLOT);
                        body.push_str("</section>\n");
                    }
                    _ => {
                        let class = match layout {
                            MatterLayout::Copyright => "copyright",
                            MatterLayout::Centered => "centered",
                            MatterLayout::List => "list",
                            _ => "flow",
                        };
                        if *kind == MatterKind::Copyright {
                            doc_title = "Copyright".into();
                        } else if heading.is_none() {
                            doc_title = match kind {
                                MatterKind::Dedication => "Dedication".into(),
                                MatterKind::Epigraph => "Epigraph".into(),
                                MatterKind::Newsletter => "Newsletter".into(),
                                _ => doc_title,
                            };
                        }
                        body.push_str(&section_open(class, semantics(*kind)));
                        if let Some(h) = heading {
                            body.push_str(&format!("<h1>{}</h1>\n", escape(h)));
                            toc_level = 1;
                        }
                        blocks_html(blocks, ctx, &mut body);
                        body.push_str("</section>\n");
                    }
                }
                docs.push(Doc {
                    href: format!("{id}.xhtml"),
                    id,
                    title: doc_title,
                    toc_level,
                    body,
                    matter,
                });
            }
            PrintSection::Part { title, .. } => {
                seen_body = true;
                in_part = true;
                parts += 1;
                let id = format!("part-{parts:02}");
                let mut markers = String::new();
                for b in ctx
                    .page_breaks
                    .and_then(|b| b.get(&Anchor::Part(parts)))
                    .into_iter()
                    .flatten()
                {
                    markers.push_str(&marker_html(b));
                    pages.push((format!("{id}.xhtml#{}", b.id), b.label.clone()));
                }
                docs.push(Doc {
                    href: format!("{id}.xhtml"),
                    id,
                    title: title.clone(),
                    toc_level: 1,
                    body: format!(
                        "<section class=\"part\" epub:type=\"part\" role=\"doc-part\">\n{markers}<h1>{}</h1>\n</section>\n",
                        escape(title)
                    ),
                    matter: "bodymatter",
                });
            }
            PrintSection::Chapter {
                number_text,
                title,
                show_title,
                blocks,
                ..
            } => {
                seen_body = true;
                chapters += 1;
                let id = format!("chapter-{chapters:03}");
                let mut body = String::from(
                    "<section class=\"chapter\" epub:type=\"chapter\" role=\"doc-chapter\">\n",
                );
                body.push_str(&chapter_heading(
                    number_text,
                    title,
                    *show_title,
                    preset.chapter_number_style,
                    ctx.ornament_image,
                ));
                for (i, block) in blocks.iter().enumerate() {
                    if let Some(breaks) = ctx
                        .page_breaks
                        .and_then(|b| b.get(&Anchor::Block(chapters, i)))
                    {
                        for b in breaks {
                            body.push_str(&marker_html(b));
                            pages.push((format!("{id}.xhtml#{}", b.id), b.label.clone()));
                        }
                    }
                    blocks_html(std::slice::from_ref(block), ctx, &mut body);
                }
                body.push_str("</section>\n");
                let toc_title = if *show_title && !number_text.trim().is_empty() {
                    format!("{}: {title}", number_text.trim())
                } else {
                    title.clone()
                };
                docs.push(Doc {
                    href: format!("{id}.xhtml"),
                    id,
                    title: toc_title,
                    toc_level: if in_part { 2 } else { 1 },
                    body,
                    matter: "bodymatter",
                });
            }
        }
    }
    docs
}

/// A nested `<ol>` of the documents that belong in the table of contents.
fn toc_list(docs: &[Doc], hidden_class: bool) -> String {
    let mut out = String::from("<ol>\n");
    let mut open_part = false;
    for doc in docs.iter().filter(|d| d.toc_level > 0) {
        let link = format!(
            "<a href=\"{}\">{}</a>",
            escape(&doc.href),
            escape(&doc.title)
        );
        match doc.toc_level {
            2 if open_part => out.push_str(&format!("<li>{link}</li>\n")),
            _ => {
                if open_part {
                    out.push_str("</ol>\n</li>\n");
                    open_part = false;
                }
                let is_part = doc.id.starts_with("part-");
                let has_children = is_part
                    && docs
                        .iter()
                        .skip_while(|d| d.id != doc.id)
                        .nth(1)
                        .is_some_and(|d| d.toc_level == 2);
                let class = if is_part && hidden_class {
                    " class=\"part\""
                } else {
                    ""
                };
                if has_children {
                    out.push_str(&format!("<li{class}>{link}\n<ol>\n"));
                    open_part = true;
                } else {
                    out.push_str(&format!("<li{class}>{link}</li>\n"));
                }
            }
        }
    }
    if open_part {
        out.push_str("</ol>\n</li>\n");
    }
    out.push_str("</ol>\n");
    out
}

pub fn build_nav(
    docs: &[Doc],
    landmarks: &[Landmark],
    pages: &[(String, String)],
    language: &str,
) -> String {
    let mut body =
        String::from("<nav epub:type=\"toc\" id=\"toc\" role=\"doc-toc\">\n<h1>Contents</h1>\n");
    body.push_str(&toc_list(docs, false));
    body.push_str("</nav>\n");
    if !landmarks.is_empty() {
        body.push_str(
            "<nav epub:type=\"landmarks\" id=\"landmarks\" hidden=\"\">\n<h2>Guide</h2>\n<ol>\n",
        );
        for l in landmarks {
            body.push_str(&format!(
                "<li><a epub:type=\"{}\" href=\"{}\">{}</a></li>\n",
                l.kind,
                escape(&l.href),
                l.label
            ));
        }
        body.push_str("</ol>\n</nav>\n");
    }
    if !pages.is_empty() {
        body.push_str(
            "<nav epub:type=\"page-list\" id=\"page-list\" role=\"doc-pagelist\" hidden=\"\">\n<h2>Pages</h2>\n<ol>\n",
        );
        for (href, label) in pages {
            body.push_str(&format!(
                "<li><a href=\"{}\">{}</a></li>\n",
                escape(href),
                escape(label)
            ));
        }
        body.push_str("</ol>\n</nav>\n");
    }
    let lang = escape(language);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" lang=\"{lang}\" xml:lang=\"{lang}\">\n<head>\n<meta charset=\"UTF-8\"/>\n<title>Contents</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"styles/book.css\"/>\n</head>\n<body epub:type=\"frontmatter\">\n{body}</body>\n</html>\n"
    )
}

pub fn build_ncx(docs: &[Doc], identifier: &str, title: &str) -> String {
    let mut points = String::new();
    let mut order = 0;
    let mut open_part = false;
    for doc in docs.iter().filter(|d| d.toc_level > 0) {
        if doc.toc_level == 1 && open_part {
            points.push_str("</navPoint>\n");
            open_part = false;
        }
        order += 1;
        points.push_str(&format!(
            "<navPoint id=\"nav-{order}\" playOrder=\"{order}\"><navLabel><text>{}</text></navLabel><content src=\"{}\"/>",
            escape(&doc.title),
            escape(&doc.href)
        ));
        if doc.id.starts_with("part-") {
            points.push('\n');
            open_part = true;
        } else {
            points.push_str("</navPoint>\n");
        }
    }
    if open_part {
        points.push_str("</navPoint>\n");
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\">\n<head>\n<meta name=\"dtb:uid\" content=\"{}\"/>\n<meta name=\"dtb:depth\" content=\"2\"/>\n<meta name=\"dtb:totalPageCount\" content=\"0\"/>\n<meta name=\"dtb:maxPageNumber\" content=\"0\"/>\n</head>\n<docTitle><text>{}</text></docTitle>\n<navMap>\n{points}</navMap>\n</ncx>\n",
        escape(identifier),
        escape(title)
    )
}

// ============================================================================
// Metadata
// ============================================================================

/// The package identifier: the ISBN when there is one, else a UUID that
/// stays the same for the edition across exports.
pub fn identifier(inputs: &PrintInputs) -> String {
    let isbn: String = inputs
        .edition
        .isbn
        .as_deref()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == 'X' || *c == 'x')
        .collect();
    if isbn.len() == 10 || isbn.len() == 13 {
        format!("urn:isbn:{}", isbn.to_uppercase())
    } else {
        format!("urn:uuid:{}", inputs.edition.id)
    }
}

fn accessibility_summary(has_images: bool) -> String {
    let mut s = String::from(
        "This ebook has a table of contents and structured headings for navigation, follows the reading order of the print book, and lets readers change the font, size and colours.",
    );
    if has_images {
        s.push_str(" Images have text alternatives, or are marked as decorative.");
    }
    s
}

pub struct OpfInput<'a> {
    pub inputs: &'a PrintInputs,
    pub title: &'a str,
    pub author: &'a str,
    pub language: &'a str,
    pub identifier: &'a str,
    pub modified: &'a str,
    pub docs: &'a [Doc],
    pub assets: &'a [Asset],
    pub has_images: bool,
    /// Put `nav.xhtml` in the spine (no inline contents page).
    pub nav_in_spine: bool,
    pub store: &'a StoreProfile,
    /// Landmarks, repeated as an EPUB 2 `<guide>` for readers and stores
    /// that still read it (Google Play Books starts its sample at "text").
    pub landmarks: &'a [Landmark],
    /// The EPUB carries print page numbers.
    pub page_list: bool,
    /// The print edition's ISBN those page numbers come from.
    pub page_source_isbn: Option<&'a str>,
}

pub fn build_opf(o: &OpfInput) -> String {
    let edition = &o.inputs.edition;
    let ebook = &edition.settings.ebook;
    let profile = o.inputs.profile.as_ref();
    let mut m = String::new();
    m.push_str(&format!(
        "<dc:identifier id=\"pub-id\">{}</dc:identifier>\n",
        escape(o.identifier)
    ));
    m.push_str(&format!(
        "<dc:title id=\"title\">{}</dc:title>\n<meta refines=\"#title\" property=\"title-type\">main</meta>\n",
        escape(o.title)
    ));
    if let Some(sub) = edition
        .subtitle
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        m.push_str(&format!(
            "<dc:title id=\"subtitle\">{}</dc:title>\n<meta refines=\"#subtitle\" property=\"title-type\">subtitle</meta>\n",
            escape(sub)
        ));
    }
    if !o.author.is_empty() {
        m.push_str(&format!(
            "<dc:creator id=\"creator\">{}</dc:creator>\n<meta refines=\"#creator\" property=\"role\" scheme=\"marc:relators\">aut</meta>\n",
            escape(o.author)
        ));
    }
    m.push_str(&format!(
        "<dc:language>{}</dc:language>\n",
        escape(o.language)
    ));
    if let Some(imprint) = profile
        .and_then(|p| p.imprint.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        m.push_str(&format!(
            "<dc:publisher>{}</dc:publisher>\n",
            escape(imprint)
        ));
    }
    let rights = ebook
        .rights
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if o.author.is_empty() {
                "All rights reserved.".into()
            } else {
                format!(
                    "Copyright \u{00A9} {} {}. All rights reserved.",
                    o.inputs.year, o.author
                )
            }
        });
    m.push_str(&format!("<dc:rights>{}</dc:rights>\n", escape(&rights)));
    if let Some(desc) = ebook
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        m.push_str(&format!(
            "<dc:description>{}</dc:description>\n",
            escape(desc)
        ));
    }
    for subject in ebook
        .subjects
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        m.push_str(&format!("<dc:subject>{}</dc:subject>\n", escape(subject)));
    }
    if let Some(series) = edition
        .series_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        m.push_str(&format!(
            "<meta property=\"belongs-to-collection\" id=\"series\">{}</meta>\n<meta refines=\"#series\" property=\"collection-type\">series</meta>\n",
            escape(series)
        ));
        if let Some(n) = edition
            .series_number
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty() && n.parse::<f64>().is_ok())
        {
            m.push_str(&format!(
                "<meta refines=\"#series\" property=\"group-position\">{}</meta>\n",
                escape(n)
            ));
        }
    }
    if let Some(isbn) = o.page_source_isbn.filter(|_| o.page_list) {
        m.push_str(&format!(
            "<dc:source id=\"src-id\">urn:isbn:{}</dc:source>\n",
            escape(isbn)
        ));
    }
    m.push_str(&format!(
        "<meta property=\"dcterms:modified\">{}</meta>\n",
        escape(o.modified)
    ));

    // Accessibility (EPUB Accessibility 1.1 / schema.org).
    m.push_str("<meta property=\"schema:accessMode\">textual</meta>\n");
    if o.has_images {
        m.push_str("<meta property=\"schema:accessMode\">visual</meta>\n");
    }
    m.push_str("<meta property=\"schema:accessModeSufficient\">textual</meta>\n");
    let mut features = vec![
        "structuralNavigation",
        "tableOfContents",
        "readingOrder",
        "displayTransformability",
    ];
    if o.has_images {
        features.push("alternativeText");
    }
    if o.page_list {
        features.extend(["pageBreakMarkers", "pageNavigation", "printPageNumbers"]);
    }
    for f in features {
        m.push_str(&format!(
            "<meta property=\"schema:accessibilityFeature\">{f}</meta>\n"
        ));
    }
    m.push_str("<meta property=\"schema:accessibilityHazard\">none</meta>\n");
    let summary = ebook
        .accessibility_summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| accessibility_summary(o.has_images));
    m.push_str(&format!(
        "<meta property=\"schema:accessibilitySummary\">{}</meta>\n",
        escape(&summary)
    ));
    // Apple Books: use the embedded fonts and keep the book's alignment.
    let specified_fonts = o.store.specified_fonts && ebook.embed_fonts;
    if specified_fonts {
        m.push_str("<meta property=\"ibooks:specified-fonts\">true</meta>\n");
    }
    if let Some(cover) = o
        .assets
        .iter()
        .find(|a| a.properties.as_deref() == Some("cover-image"))
    {
        // EPUB 2 readers (and older Kindle tooling) look for this.
        m.push_str(&format!(
            "<meta name=\"cover\" content=\"{}\"/>\n",
            escape(&cover.id)
        ));
    }

    let mut manifest = String::from(
        "<item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n<item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/>\n<item id=\"css\" href=\"styles/book.css\" media-type=\"text/css\"/>\n",
    );
    for doc in o.docs {
        manifest.push_str(&format!(
            "<item id=\"{}\" href=\"{}\" media-type=\"application/xhtml+xml\"/>\n",
            doc.id,
            escape(&doc.href)
        ));
    }
    for asset in o.assets {
        let props = asset
            .properties
            .as_deref()
            .map(|p| format!(" properties=\"{p}\""))
            .unwrap_or_default();
        manifest.push_str(&format!(
            "<item id=\"{}\" href=\"{}\" media-type=\"{}\"{props}/>\n",
            asset.id,
            escape(&asset.href),
            asset.media_type
        ));
    }

    let mut spine = String::new();
    let mut nav_placed = !o.nav_in_spine;
    for doc in o.docs {
        // Without an inline contents page, the nav document stands in for
        // one, just before the body.
        if !nav_placed && doc.matter == "bodymatter" {
            spine.push_str("<itemref idref=\"nav\"/>\n");
            nav_placed = true;
        }
        let linear = if doc.id == "cover" && !o.store.cover_in_reading_order {
            " linear=\"no\""
        } else {
            ""
        };
        spine.push_str(&format!("<itemref idref=\"{}\"{linear}/>\n", doc.id));
    }
    if !nav_placed {
        spine.push_str("<itemref idref=\"nav\"/>\n");
    }

    let mut guide = String::new();
    for l in o.landmarks {
        let kind = match l.kind {
            "bodymatter" => "text",
            other => other,
        };
        guide.push_str(&format!(
            "<reference type=\"{kind}\" title=\"{}\" href=\"{}\"/>\n",
            l.label,
            escape(&l.href)
        ));
    }
    let guide = if guide.is_empty() {
        guide
    } else {
        format!("<guide>\n{guide}</guide>\n")
    };

    let prefix = if specified_fonts {
        " prefix=\"ibooks: http://vocabulary.itunes.apple.com/rdf/ibooks/vocabulary-extensions-1.0/\""
    } else {
        ""
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"pub-id\" xml:lang=\"{}\"{prefix}>\n<metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n{m}</metadata>\n<manifest>\n{manifest}</manifest>\n<spine toc=\"ncx\">\n{spine}</spine>\n{guide}</package>\n",
        escape(o.language)
    )
}

// ============================================================================
// Package
// ============================================================================

/// The inputs for an EPUB edition. Fails for print editions.
pub fn gather_inputs(
    conn: &rusqlite::Connection,
    edition_id: &uuid::Uuid,
    year: i32,
) -> Result<PrintInputs, String> {
    let edition = crate::db::publish::get_edition(conn, edition_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Edition not found: {edition_id}"))?;
    if edition.kind.is_print() {
        return Err(format!(
            "\u{201C}{}\u{201D} is a print edition; EPUB export is for ebook editions.",
            edition.name
        ));
    }
    let source = edition.settings.ebook.page_numbers_from;
    let book_id = edition.book_id;
    let mut inputs = super::print_pdf::gather_edition(conn, edition, (0.0, 0.0), year)?;
    if let Some(id) = source {
        // A print edition that can't be gathered just leaves the page list
        // out; `build_epub_export` says so.
        inputs.page_source = super::print_pdf::gather_inputs(conn, &id, year)
            .ok()
            .filter(|p| p.edition.book_id == book_id)
            .map(Box::new);
    }
    Ok(inputs)
}

/// The cover image file named in the edition's settings or, when it names
/// none, the cover picture the manuscript opens with. A file that can't be
/// read is a warning, not a failure.
pub fn read_cover(inputs: &PrintInputs, warnings: &mut Vec<String>) -> Option<Vec<u8>> {
    let Some(path) = inputs
        .edition
        .settings
        .ebook
        .cover_image_path
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    else {
        return inputs
            .cover
            .and_then(|id| inputs.images.get(&id))
            .map(|image| image.bytes.clone());
    };
    match std::fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(e) => {
            warnings.push(format!("The cover image couldn't be read ({e}): {path}"));
            None
        }
    }
}

/// The ornament PNG for the preset's glyph, when it needs one. Drawing it
/// can fail (a glyph the bundled fonts lack); the ebook then uses text.
pub fn ornament_for(preset: &PresetSettings, warnings: &mut Vec<String>) -> Option<Vec<u8>> {
    let glyph = preset.scene_break_glyph.trim();
    if glyph.is_empty() || !glyph_needs_image(glyph) {
        return None;
    }
    match super::print_pdf::render_glyph_png(glyph, &preset.heading_font) {
        Ok(png) => Some(png),
        Err(e) => {
            warnings.push(format!("{e} The ebook shows the glyph as text instead."));
            None
        }
    }
}

/// Build the whole package in memory. `modified` is the `dcterms:modified`
/// timestamp (`YYYY-MM-DDThh:mm:ssZ`).
pub fn build_package(
    inputs: &PrintInputs,
    extras: Extras,
    modified: &str,
) -> Result<EpubPackage, String> {
    let store = store_profile(inputs.edition.settings.ebook.store);
    let mut warnings: Vec<String> = Vec::new();
    let doc = build_doc(inputs, false, Target::Ebook);
    if !doc
        .sections
        .iter()
        .any(|s| matches!(s, PrintSection::Chapter { .. }))
    {
        return Err("The book has no chapters yet, so there's nothing to put in the EPUB.".into());
    }
    let language = inputs.language();
    let preset = &inputs.preset;
    let ebook = &inputs.edition.settings.ebook;
    let mut assets: Vec<Asset> = Vec::new();

    for (i, (file, bytes)) in doc.files.iter().enumerate() {
        let media_type = if file.ends_with(".png") {
            "image/png"
        } else {
            "image/jpeg"
        };
        assets.push(Asset {
            id: format!("img-{}", i + 1),
            href: file.clone(),
            media_type: media_type.into(),
            properties: None,
            bytes: bytes.clone(),
        });
    }
    let ornament_image = extras.ornament_png.is_some();
    if let Some(png) = extras.ornament_png {
        assets.push(Asset {
            id: "ornament".into(),
            href: ORNAMENT_HREF.into(),
            media_type: "image/png".into(),
            properties: None,
            bytes: png,
        });
    }
    let ctx = Ctx {
        glyph: &preset.scene_break_glyph,
        ornament_image,
        page_breaks: extras.page_breaks.as_ref(),
    };
    let mut pages: Vec<(String, String)> = Vec::new();
    let mut docs = build_docs(&doc, inputs, &ctx, &mut pages);

    // Cover
    let mut cover_doc: Option<Doc> = None;
    match extras.cover {
        Some(bytes) => match sniff_image(&bytes) {
            Some(info) => {
                warnings.extend(cover_warnings(&info, bytes.len(), store));
                let href = format!("images/cover.{}", info.extension);
                cover_doc = Some(Doc {
                    id: "cover".into(),
                    href: "cover.xhtml".into(),
                    title: "Cover".into(),
                    toc_level: 0,
                    body: format!(
                        "<section class=\"cover\" epub:type=\"cover\">\n<img src=\"{href}\" alt=\"{}\"/>\n</section>\n",
                        escape(&format!("Cover of {}", doc.title))
                    ),
                    matter: "frontmatter",
                });
                assets.push(Asset {
                    id: "cover-image".into(),
                    href,
                    media_type: info.media_type.into(),
                    properties: Some("cover-image".into()),
                    bytes,
                });
            }
            None => warnings.push(
                "The cover image isn't a JPEG or PNG, so it was left out. Export it as JPEG."
                    .into(),
            ),
        },
        None if ebook.cover_image_path.is_none() && store.cover_expected => {
            warnings.push(if ebook.store == Store::Generic {
                "No cover image. KDP takes the cover separately, but Apple Books, Kobo and Draft2Digital expect one inside the EPUB."
                    .into()
            } else {
                format!("No cover image. {} expects one inside the EPUB.", store.name)
            })
        }
        None => {}
    }
    if let Some(cover) = cover_doc {
        docs.insert(0, cover);
    }

    // Fonts
    if ebook.embed_fonts {
        let files = font_files(preset);
        for name in [preset.body_font.trim(), preset.heading_font.trim()] {
            if !files.iter().any(|(_, f, _)| f.eq_ignore_ascii_case(name)) {
                warnings.push(format!(
                    "{name} isn't a bundled font, so it can't be embedded. Readers will use their own font."
                ));
            }
        }
        for (i, (file, _, bytes)) in files.iter().enumerate() {
            assets.push(Asset {
                id: format!("font-{}", i + 1),
                href: format!("fonts/{file}"),
                media_type: "font/ttf".into(),
                properties: None,
                bytes: bytes.to_vec(),
            });
        }
    }

    if doc.author.is_empty() {
        warnings.push(
            "No author name. Choose a pen-name profile in Book setup so stores show the author."
                .into(),
        );
    }

    // Inline contents page and landmarks
    let contents_href = docs
        .iter()
        .find(|d| d.body.contains(CONTENTS_SLOT))
        .map(|d| d.href.clone());
    let toc_html = toc_list(&docs, true);
    for d in docs.iter_mut() {
        if d.body.contains(CONTENTS_SLOT) {
            d.body = d.body.replace(CONTENTS_SLOT, &toc_html);
        }
    }
    let mut landmarks: Vec<Landmark> = Vec::new();
    if docs.first().is_some_and(|d| d.id == "cover") {
        landmarks.push(Landmark {
            kind: "cover",
            label: "Cover",
            href: "cover.xhtml".into(),
        });
    }
    landmarks.push(Landmark {
        kind: "toc",
        label: "Contents",
        href: contents_href
            .clone()
            .unwrap_or_else(|| "nav.xhtml#toc".into()),
    });
    if let Some(start) = docs.iter().find(|d| d.matter == "bodymatter") {
        landmarks.push(Landmark {
            kind: "bodymatter",
            label: "Start reading",
            href: start.href.clone(),
        });
    }

    warnings.extend(package_warnings(store, &assets, &docs));

    let identifier = identifier(inputs);
    let has_images = assets.iter().any(|a| a.media_type.starts_with("image/"));
    let css = build_css(
        preset,
        inputs
            .edition
            .settings
            .hyphenation
            .unwrap_or(preset.hyphenation),
        ebook.embed_fonts,
    );
    let nav = build_nav(&docs, &landmarks, &pages, &language);
    let ncx = build_ncx(&docs, &identifier, &doc.title);
    let opf = build_opf(&OpfInput {
        inputs,
        title: &doc.title,
        author: &doc.author,
        language: &language,
        identifier: &identifier,
        modified,
        docs: &docs,
        assets: &assets,
        has_images,
        nav_in_spine: contents_href.is_none(),
        store,
        landmarks: &landmarks,
        page_list: !pages.is_empty(),
        page_source_isbn: extras.page_source_isbn.as_deref(),
    });

    Ok(EpubPackage {
        title: doc.title,
        language,
        css,
        docs,
        assets,
        landmarks,
        opf,
        nav,
        ncx,
        warnings,
    })
}

const CONTAINER_XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n<rootfiles>\n<rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>\n</rootfiles>\n</container>\n";

/// The package as `.epub` bytes: `mimetype` first and stored, everything
/// else deflated (images and fonts stored, as they don't compress).
pub fn package_bytes(pkg: &EpubPackage) -> Result<Vec<u8>, String> {
    package_bytes_for(pkg, false)
}

/// The package as bytes; `kobo` makes the Kobo sideload copy (`kepub.rs`).
pub fn package_bytes_for(pkg: &EpubPackage, kobo: bool) -> Result<Vec<u8>, String> {
    use zip::write::SimpleFileOptions;
    use zip::CompressionMethod;
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let mut put = |name: &str, bytes: &[u8], opts: SimpleFileOptions| -> Result<(), String> {
        zip.start_file(name, opts).map_err(|e| e.to_string())?;
        zip.write_all(bytes).map_err(|e| e.to_string())
    };
    put("mimetype", b"application/epub+zip", stored)?;
    put("META-INF/container.xml", CONTAINER_XML.as_bytes(), deflated)?;
    put("OEBPS/content.opf", pkg.opf.as_bytes(), deflated)?;
    put("OEBPS/nav.xhtml", pkg.nav.as_bytes(), deflated)?;
    put("OEBPS/toc.ncx", pkg.ncx.as_bytes(), deflated)?;
    put("OEBPS/styles/book.css", pkg.css.as_bytes(), deflated)?;
    for doc in &pkg.docs {
        let body = if kobo {
            kobo_body(&doc.body)
        } else {
            doc.body.clone()
        };
        let xhtml = xhtml_document(&doc.title, &pkg.language, doc.matter, &body);
        put(&format!("OEBPS/{}", doc.href), xhtml.as_bytes(), deflated)?;
    }
    for asset in &pkg.assets {
        put(&format!("OEBPS/{}", asset.href), &asset.bytes, stored)?;
    }
    let cursor = zip.finish().map_err(|e| e.to_string())?;
    Ok(cursor.into_inner())
}

/// Write the `.epub` to `path`, via a temporary file beside it so a failed
/// export never leaves half a book where the old one was.
pub fn write_epub(pkg: &EpubPackage, path: &str) -> Result<(), String> {
    write_file(&package_bytes(pkg)?, path)
}

/// Write the Kobo sideload copy beside `epub_path` and return its path.
pub fn write_kepub(pkg: &EpubPackage, epub_path: &str) -> Result<String, String> {
    let path = super::kepub::kepub_path(epub_path);
    write_file(&package_bytes_for(pkg, true)?, &path)?;
    Ok(path)
}

fn write_file(bytes: &[u8], path: &str) -> Result<(), String> {
    let target = std::path::Path::new(path);
    let dir = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    tmp.write_all(bytes).map_err(|e| e.to_string())?;
    // Temp files are private (0600); an exported book should be readable
    // like any other document.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tmp.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o644))
            .map_err(|e| e.to_string())?;
    }
    tmp.persist(target).map_err(|e| e.to_string())?;
    Ok(())
}

// ============================================================================
// Preview
// ============================================================================

/// One HTML page for the workspace's preview iframe: the real stylesheet and
/// document bodies, with images inlined as data URLs. Embedded fonts aren't
/// inlined (they're large); the preview falls back to a serif.
pub fn preview_html(pkg: &EpubPackage) -> String {
    use base64::Engine;
    let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let mut body = String::new();
    for doc in &pkg.docs {
        body.push_str(&format!(
            "<article class=\"preview-doc {}\" id=\"{}\">\n{}</article>\n",
            doc.matter, doc.id, doc.body
        ));
    }
    for asset in pkg
        .assets
        .iter()
        .filter(|a| a.media_type.starts_with("image/"))
    {
        let data = format!("data:{};base64,{}", asset.media_type, b64(&asset.bytes));
        body = body.replace(
            &format!("src=\"{}\"", asset.href),
            &format!("src=\"{data}\""),
        );
    }
    // Links inside the book point at other documents; in one page they
    // point at the matching article.
    for doc in &pkg.docs {
        body = body.replace(
            &format!("href=\"{}\"", doc.href),
            &format!("href=\"#{}\"", doc.id),
        );
    }
    let css = pkg
        .css
        .lines()
        .filter(|l| !l.contains("src: url(\"../fonts/"))
        .collect::<Vec<_>>()
        .join("\n");
    let lang = escape(&pkg.language);
    format!(
        "<!DOCTYPE html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"UTF-8\"/>\n<title>{}</title>\n<style>\nhtml {{ font-family: Georgia, \"Times New Roman\", serif; line-height: 1.5; color: #1f1b16; background: #fffdf8; }}\nbody {{ margin: 0 auto !important; padding: 1.5em 1.25em 3em !important; max-width: 36em; }}\n.preview-doc {{ padding-bottom: 2em; margin-bottom: 2em; border-bottom: 1px solid #e4ddd0; }}\n.preview-doc:last-child {{ border-bottom: 0; }}\n.scene-break img, h1 img.ornament {{ max-height: 1.2em; }}\nsection.cover img {{ max-height: 80vh; }}\n{css}\n</style>\n</head>\n<body>\n{body}</body>\n</html>\n",
        escape(&pkg.title)
    )
}

#[cfg(test)]
#[path = "epub_tests.rs"]
mod tests;
