//! Markdown manuscripts.
//!
//! Reads a Markdown manuscript into the same classified paragraphs as the Word
//! importer, so it gets the same mapping preview, chapter and scene split,
//! prose and word counts.
//!
//! What it reads: ATX headings (`#` to `######`) and `===` underlined titles,
//! paragraphs (soft-wrapped lines join; two trailing spaces, a trailing `\` or
//! `<br>` break the line), `>` quotes, `-`/`*`/`+`/`1.` lists, scene-break
//! lines (`***`, `* * *`, `---`, `___`, `#`, a dinkus), `*italic*`,
//! `_italic_`, `**bold**`, `__bold__`, `~~strike~~`, `<u>underline</u>`,
//! `<em>`/`<i>`/`<strong>`/`<b>`, backslash escapes, `[links](url)` (text
//! kept), YAML front matter (`title`, `author`), images (`![alt](file
//! "caption")`, PNG or JPEG files next to the manuscript) and footnotes
//! (`[^1]` with a `[^1]: …` definition, indented lines continuing it). Web
//! images, other formats and HTML comments are left out and counted.
use std::collections::HashMap;
use std::path::Path;

use super::read::{
    is_break_marker, split_images, Document, Dropped, ImageRef, Marks, ParaKind, Paragraph, Piece,
};
use crate::commands::publish::ir::SOURCE_LINE;
use crate::db::ImportedImage;

/// Upper bound for one image file.
const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;

/// What inline parsing reads besides the text: footnote definitions, where
/// image files are, and the images found so far.
struct Inlines<'a> {
    dropped: Dropped,
    /// Footnote label → its paragraphs' source text.
    notes: HashMap<String, Vec<String>>,
    base: Option<&'a Path>,
    images: Vec<ImportedImage>,
    /// Inside a note: a reference there has nowhere to go.
    in_note: bool,
}

/// `%20` and other percent escapes in a link target.
pub(super) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `file.png "Caption"` → ("file.png", Some("Caption")).
fn link_target(raw: &str) -> (String, Option<String>) {
    let raw = raw.trim();
    let (src, rest) = if let Some(inner) = raw.strip_prefix('<') {
        match inner.split_once('>') {
            Some((src, rest)) => (src.to_string(), rest),
            None => (inner.to_string(), ""),
        }
    } else {
        match raw.split_once(char::is_whitespace) {
            Some((src, rest)) => (src.to_string(), rest),
            None => (raw.to_string(), ""),
        }
    };
    let rest = rest.trim();
    let title = [('"', '"'), ('\'', '\''), ('(', ')')]
        .iter()
        .find_map(|(open, close)| rest.strip_prefix(*open)?.strip_suffix(*close))
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    (src, title)
}

impl Inlines<'_> {
    /// The image a Markdown image points at, read from beside the
    /// manuscript. `None` (counted as left out) for web images, missing
    /// files and formats other than PNG and JPEG.
    fn image(&mut self, alt: &str, target: &str) -> Option<ImageRef> {
        let (src, title) = link_target(target);
        let lower = src.to_ascii_lowercase();
        if src.is_empty() || lower.contains("://") || lower.starts_with("data:") {
            return None;
        }
        let path = self.base?.join(percent_decode(&src));
        let file = std::fs::File::open(&path).ok()?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(
            &mut std::io::Read::take(file, MAX_IMAGE_BYTES + 1),
            &mut bytes,
        )
        .ok()?;
        if bytes.len() as u64 > MAX_IMAGE_BYTES {
            return None;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let image = ImportedImage::new(name, bytes)?;
        let id = image.id;
        if !self.images.iter().any(|i| i.id == id) {
            self.images.push(image);
        }
        Some(ImageRef {
            id,
            alt: alt.split_whitespace().collect::<Vec<_>>().join(" "),
            width_in: None,
            caption: title,
        })
    }
}

/// `[^label]: text` → (label, text).
fn footnote_definition(line: &str) -> Option<(String, &str)> {
    let t = unindent(line).strip_prefix("[^")?;
    let (label, rest) = t.split_once("]:")?;
    (!label.is_empty() && !label.contains(']')).then(|| (label.to_string(), rest.trim()))
}

/// Take the footnote definitions out of the body: each `[^label]: text`
/// line, with the indented lines (and blank lines between them) that
/// continue it. Returns the body without them and the notes' paragraphs.
fn extract_footnotes(body: &str) -> (String, HashMap<String, Vec<String>>) {
    let mut out = String::with_capacity(body.len());
    let mut notes: HashMap<String, Vec<String>> = HashMap::new();
    let mut current: Option<(String, Vec<String>, String)> = None;
    let mut in_fence = false;
    let finish = |current: &mut Option<(String, Vec<String>, String)>,
                  notes: &mut HashMap<String, Vec<String>>| {
        if let Some((label, mut paragraphs, para)) = current.take() {
            if !para.trim().is_empty() {
                paragraphs.push(para);
            }
            notes.entry(label).or_insert(paragraphs);
        }
    };
    let lines: Vec<&str> = body.split_inclusive('\n').collect();
    let mut i = 0;
    while i < lines.len() {
        let raw = lines[i];
        let line = raw.trim_end_matches(['\n', '\r']);
        i += 1;
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
        }
        if !in_fence {
            if let Some((label, text)) = footnote_definition(line) {
                finish(&mut current, &mut notes);
                current = Some((label, Vec::new(), text.to_string()));
                continue;
            }
            if let Some((_, paragraphs, para)) = current.as_mut() {
                let indented = line.starts_with("    ") || line.starts_with('\t');
                if trimmed.is_empty() {
                    // A blank line ends the note unless an indented line follows.
                    let next_indented = lines[i..]
                        .iter()
                        .map(|l| l.trim_end_matches(['\n', '\r']))
                        .find(|l| !l.trim().is_empty())
                        .is_some_and(|l| l.starts_with("    ") || l.starts_with('\t'));
                    if next_indented {
                        if !para.trim().is_empty() {
                            paragraphs.push(std::mem::take(para));
                        }
                        continue;
                    }
                    finish(&mut current, &mut notes);
                    // The definition's own blank line goes with it.
                    if out.is_empty() || out.ends_with("\n\n") {
                        continue;
                    }
                } else if indented || !para.is_empty() && !line.starts_with(['#', '>']) {
                    // An indented line, or a lazy continuation of the text.
                    if !para.is_empty() {
                        para.push(SOURCE_LINE);
                    }
                    para.push_str(trimmed);
                    continue;
                } else {
                    finish(&mut current, &mut notes);
                }
            }
        }
        out.push_str(raw);
    }
    finish(&mut current, &mut notes);
    (out, notes)
}

#[cfg(test)]
#[path = "markdown_tests.rs"]
mod tests;

/// Front matter fields the importer uses.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct FrontMatter {
    pub title: Option<String>,
    pub author: Option<String>,
}

#[derive(serde::Deserialize, Default)]
struct RawFrontMatter {
    title: Option<String>,
    author: Option<String>,
}

pub(crate) struct MarkdownDocument {
    pub document: Document,
    pub front_matter: FrontMatter,
}

/// Split YAML front matter (`---` … `---` at the very top) from the body.
fn split_front_matter(text: &str) -> (FrontMatter, &str) {
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return (FrontMatter::default(), text);
    };
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" || line.trim_end() == "..." {
            let yaml = &rest[..offset];
            let body = &rest[offset + line.len()..];
            let raw: RawFrontMatter = serde_norway::from_str(yaml).unwrap_or_default();
            let clean =
                |v: Option<String>| v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            return (
                FrontMatter {
                    title: clean(raw.title),
                    author: clean(raw.author),
                },
                body,
            );
        }
        offset += line.len();
    }
    // An opening `---` with no closing one is a scene break, not front matter.
    (FrontMatter::default(), text)
}

fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// Leading spaces of up to three columns, as Markdown allows before a marker.
fn unindent(line: &str) -> &str {
    let spaces = line.len() - line.trim_start_matches(' ').len();
    if spaces <= 3 {
        &line[spaces..]
    } else {
        line
    }
}

/// `## Title ##` → (2, "Title").
fn atx_heading(line: &str) -> Option<(u8, &str)> {
    let line = unindent(line);
    let hashes = line.len() - line.trim_start_matches('#').len();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &line[hashes..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    let title = rest.trim().trim_end_matches('#').trim_end();
    if title.is_empty() {
        return None;
    }
    Some((hashes as u8, title))
}

fn list_item(line: &str) -> Option<(bool, &str)> {
    let line = unindent(line);
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = line.strip_prefix(marker) {
            return Some((false, rest));
        }
    }
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if (1..=9).contains(&digits) {
        let rest = &line[digits..];
        if let Some(rest) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some((true, rest));
        }
    }
    None
}

fn quote_line(line: &str) -> Option<&str> {
    let rest = unindent(line).strip_prefix('>')?;
    Some(rest.strip_prefix(' ').unwrap_or(rest))
}

fn is_rule(line: &str) -> bool {
    let t = line.trim();
    is_break_marker(t)
        || (t.chars().filter(|c| *c == '_').count() >= 3 && t.chars().all(|c| c == '_' || c == ' '))
}

fn is_footnote_definition(line: &str) -> bool {
    let t = unindent(line);
    t.starts_with("[^") && t.contains("]:")
}

/// One block of source lines before inline parsing.
struct Block {
    kind: ParaKind,
    lines: Vec<String>,
    /// Fenced code: kept as typed, one line per line.
    literal: bool,
}

struct Reader {
    blocks: Vec<Block>,
    current: Option<Block>,
    dropped: Dropped,
}

impl Reader {
    fn flush(&mut self) {
        if let Some(block) = self.current.take() {
            self.blocks.push(block);
        }
    }

    fn push_line(&mut self, kind: ParaKind, line: &str) {
        match self.current.as_mut() {
            Some(block) if block.kind == kind => block.lines.push(line.to_string()),
            _ => {
                self.flush();
                self.current = Some(Block {
                    kind,
                    lines: vec![line.to_string()],
                    literal: false,
                });
            }
        }
    }

    /// Start a block that later lines of the same kind may join.
    fn single_open(&mut self, kind: ParaKind, text: &str) {
        self.flush();
        self.current = Some(Block {
            kind,
            lines: vec![text.to_string()],
            literal: false,
        });
    }

    fn single(&mut self, kind: ParaKind, text: &str) {
        self.flush();
        self.blocks.push(Block {
            kind,
            lines: vec![text.to_string()],
            literal: false,
        });
    }
}

/// Remove `<!-- … -->` comments, which may span lines.
fn strip_comments(text: &str, dropped: &mut Dropped) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        match rest[start..].find("-->") {
            Some(end) => {
                dropped.comments += 1;
                rest = &rest[start + end + 3..];
                // A comment on lines of its own leaves no empty lines behind.
                if out.ends_with('\n') && rest.starts_with('\n') {
                    rest = &rest[1..];
                }
                if out.ends_with("\n\n") && rest.starts_with('\n') {
                    rest = &rest[1..];
                }
            }
            None => {
                rest = &rest[start..];
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

fn read_blocks(body: &str) -> (Vec<Block>, Dropped) {
    let mut dropped = Dropped::default();
    let body = strip_comments(body, &mut dropped);
    let mut reader = Reader {
        blocks: Vec::new(),
        current: None,
        dropped,
    };
    let mut blank_run = 0u32;
    let mut in_fence = false;
    let lines: Vec<&str> = body.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim_end_matches('\r');
        i += 1;
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            blank_run = 0;
            reader.flush();
            continue;
        }
        if in_fence {
            blank_run = 0;
            match reader.current.as_mut() {
                Some(block) if block.literal => block.lines.push(line.to_string()),
                _ => {
                    reader.flush();
                    reader.current = Some(Block {
                        kind: ParaKind::Body,
                        lines: vec![line.to_string()],
                        literal: true,
                    });
                }
            }
            continue;
        }
        if trimmed.is_empty() {
            reader.flush();
            blank_run += 1;
            continue;
        }
        // One empty line separates paragraphs; each extra one is an empty
        // paragraph, like an empty line in Word, for the blank-line option.
        for _ in 1..blank_run {
            reader.single(ParaKind::Blank, "");
        }
        blank_run = 0;

        if is_footnote_definition(line) {
            reader.flush();
            reader.dropped.notes += 1;
            continue;
        }
        if trimmed.starts_with('|') && trimmed.ends_with('|') && trimmed.len() > 1 {
            let is_divider = trimmed.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '));
            if is_divider {
                reader.dropped.tables += 1;
                continue;
            }
            let cells: Vec<&str> = trimmed
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            reader.single(ParaKind::Body, &cells.join("  "));
            continue;
        }
        if let Some((level, title)) = atx_heading(line) {
            reader.single(ParaKind::Heading(level), title);
            continue;
        }
        // "Title" underlined with "===" is a level-1 heading.
        let underlined = lines
            .get(i)
            .map(|next| next.trim())
            .is_some_and(|next| !next.is_empty() && next.chars().all(|c| c == '='));
        let continuing = matches!(&reader.current, Some(b) if b.kind == ParaKind::Body);
        if underlined && !continuing {
            reader.single(ParaKind::Heading(1), trimmed);
            i += 1;
            continue;
        }
        // A rule under a paragraph is a scene break here, not a setext heading:
        // in a manuscript that is what the writer meant.
        if is_rule(line) {
            reader.single(ParaKind::SceneBreak, trimmed);
            continue;
        }
        if let Some(text) = quote_line(line) {
            let joins_quote = matches!(&reader.current, Some(b) if b.kind == ParaKind::Quote);
            if text.trim().is_empty() {
                // `>` alone separates paragraphs inside one quote.
                reader.flush();
            } else if joins_quote {
                reader.push_line(ParaKind::Quote, text);
            } else {
                reader.single_open(ParaKind::Quote, text);
            }
            continue;
        }
        if let Some((ordered, text)) = list_item(line) {
            reader.single_open(ParaKind::ListItem { ordered }, text);
            continue;
        }
        match reader.current.as_mut() {
            // A wrapped line continues the paragraph, quote or list item.
            Some(block) if block.kind != ParaKind::SceneBreak => block.lines.push(line.to_string()),
            _ => reader.push_line(ParaKind::Body, line),
        }
    }
    reader.flush();
    let blocks = reader
        .blocks
        .into_iter()
        .filter(|b| b.kind == ParaKind::Blank || b.lines.iter().any(|l| !l.trim().is_empty()))
        .collect();
    (blocks, reader.dropped)
}

// ============================================================================
// Inline formatting
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Bold,
    Italic,
    Strike,
    Underline,
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Text(String),
    Break,
    Image(ImageRef),
    /// A footnote reference with its definition's paragraphs.
    Note(Vec<Vec<Piece>>),
    /// A delimiter run: its marks, the literal text, and whether it can open
    /// or close.
    Delim {
        marks: Vec<Mark>,
        literal: String,
        open: bool,
        close: bool,
    },
    /// An HTML tag such as `<em>` (true = opening).
    Tag(Mark, bool),
}

fn tag_mark(name: &str) -> Option<Mark> {
    match name.to_ascii_lowercase().as_str() {
        "em" | "i" => Some(Mark::Italic),
        "strong" | "b" => Some(Mark::Bold),
        "u" | "ins" => Some(Mark::Underline),
        "s" | "del" | "strike" => Some(Mark::Strike),
        _ => None,
    }
}

/// `[text](url)` or `![alt](url)` starting at `chars[i]` (`[` or `!`):
/// the visible text, the index after it, whether it's an image, and the
/// target (url and title) as written.
fn link_at(chars: &[char], i: usize) -> Option<(String, usize, bool, String)> {
    let image = chars[i] == '!';
    let start = if image { i + 1 } else { i };
    if chars.get(start) != Some(&'[') {
        return None;
    }
    let mut depth = 0;
    let mut close = None;
    for (j, c) in chars.iter().enumerate().skip(start) {
        match c {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(j);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    if chars.get(close + 1) != Some(&'(') {
        return None;
    }
    let end = chars[close + 2..].iter().position(|c| *c == ')')? + close + 2;
    let text: String = chars[start + 1..close].iter().collect();
    let target: String = chars[close + 2..end].iter().collect();
    Some((text, end + 1, image, target))
}

fn tokenize(text: &str, ctx: &mut Inlines) -> Vec<Token> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut buf = String::new();
    let flush = |buf: &mut String, tokens: &mut Vec<Token>| {
        if !buf.is_empty() {
            tokens.push(Token::Text(std::mem::take(buf)));
        }
    };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\\' if i + 1 < chars.len() && chars[i + 1].is_ascii_punctuation() => {
                buf.push(chars[i + 1]);
                i += 2;
            }
            '\n' => {
                flush(&mut buf, &mut tokens);
                tokens.push(Token::Break);
                i += 1;
            }
            '`' => {
                // Code spans keep their text literally.
                let run = chars[i..].iter().take_while(|c| **c == '`').count();
                let fence: String = "`".repeat(run);
                let rest: String = chars[i + run..].iter().collect();
                if let Some(end) = rest.find(&fence) {
                    buf.push_str(rest[..end].trim());
                    i += run + rest[..end].chars().count() + run;
                } else {
                    buf.push_str(&fence);
                    i += run;
                }
            }
            '[' | '!' if link_at(&chars, i).is_some() => {
                let (inner, next, image, target) = link_at(&chars, i).expect("checked");
                if image {
                    match ctx.image(&inner, &target) {
                        Some(image) => {
                            flush(&mut buf, &mut tokens);
                            tokens.push(Token::Image(image));
                        }
                        None => ctx.dropped.images += 1,
                    }
                } else if inner.starts_with('^') {
                    ctx.dropped.notes += 1;
                } else {
                    flush(&mut buf, &mut tokens);
                    tokens.extend(tokenize(&inner, ctx));
                }
                i = next;
            }
            '[' if chars.get(i + 1) == Some(&'^') => {
                // A footnote reference: `[^1]`.
                match chars[i..].iter().position(|c| *c == ']') {
                    Some(end) => {
                        let label: String = chars[i + 2..i + end].iter().collect();
                        let note = (!ctx.in_note)
                            .then(|| ctx.notes.get(&label).cloned())
                            .flatten();
                        match note {
                            Some(paragraphs) => {
                                flush(&mut buf, &mut tokens);
                                ctx.in_note = true;
                                let pieces: Vec<Vec<Piece>> = paragraphs
                                    .iter()
                                    .map(|p| inline_pieces(p, ctx))
                                    .filter(|p| !p.is_empty())
                                    .collect();
                                ctx.in_note = false;
                                if pieces.is_empty() {
                                    ctx.dropped.notes += 1;
                                } else {
                                    tokens.push(Token::Note(pieces));
                                }
                            }
                            None => ctx.dropped.notes += 1,
                        }
                        i += end + 1;
                    }
                    None => {
                        buf.push(c);
                        i += 1;
                    }
                }
            }
            '<' => {
                let rest: String = chars[i..].iter().take(12).collect();
                let lower = rest.to_ascii_lowercase();
                if lower.starts_with("<br>")
                    || lower.starts_with("<br/>")
                    || lower.starts_with("<br />")
                {
                    flush(&mut buf, &mut tokens);
                    tokens.push(Token::Break);
                    i += lower.find('>').map_or(1, |e| e + 1);
                    continue;
                }
                let closing = rest.starts_with("</");
                let name_start = if closing { 2 } else { 1 };
                let tag = rest
                    .find('>')
                    .map(|end| &rest[name_start..end])
                    .and_then(tag_mark);
                match tag {
                    Some(mark) => {
                        flush(&mut buf, &mut tokens);
                        tokens.push(Token::Tag(mark, !closing));
                        i += rest.find('>').expect("found") + 1;
                    }
                    None => {
                        buf.push(c);
                        i += 1;
                    }
                }
            }
            '*' | '_' | '~' => {
                let run = chars[i..].iter().take_while(|x| **x == c).count();
                let before = if i == 0 { None } else { Some(chars[i - 1]) };
                let after = chars.get(i + run).copied();
                let space = |x: Option<char>| x.is_none_or(char::is_whitespace);
                let mut open = !space(after);
                let mut close = !space(before);
                if c == '_' {
                    // No emphasis inside words: snake_case stays as typed.
                    open &= !before.is_some_and(char::is_alphanumeric);
                    close &= !after.is_some_and(char::is_alphanumeric);
                }
                let marks = match (c, run) {
                    ('~', 2) => vec![Mark::Strike],
                    ('~', _) => Vec::new(),
                    (_, 1) => vec![Mark::Italic],
                    (_, 2) => vec![Mark::Bold],
                    (_, 3) => vec![Mark::Bold, Mark::Italic],
                    _ => Vec::new(),
                };
                let literal: String = std::iter::repeat_n(c, run).collect();
                if marks.is_empty() || !(open || close) {
                    buf.push_str(&literal);
                } else {
                    flush(&mut buf, &mut tokens);
                    tokens.push(Token::Delim {
                        marks,
                        literal,
                        open,
                        close,
                    });
                }
                i += run;
            }
            _ => {
                buf.push(c);
                i += 1;
            }
        }
    }
    flush(&mut buf, &mut tokens);
    tokens
}

/// Pair delimiters: a closer matches the nearest earlier opener with the
/// same marks. Unpaired delimiters stay as literal text.
fn pair(tokens: &mut [Token]) -> Vec<bool> {
    let mut paired = vec![false; tokens.len()];
    let mut openers: Vec<usize> = Vec::new();
    for idx in 0..tokens.len() {
        let Token::Delim {
            marks, open, close, ..
        } = &tokens[idx]
        else {
            continue;
        };
        if *close {
            if let Some(pos) = openers.iter().rposition(|o| match &tokens[*o] {
                Token::Delim { marks: m, .. } => m == marks,
                _ => false,
            }) {
                let opener = openers[pos];
                paired[opener] = true;
                paired[idx] = true;
                openers.truncate(pos);
                continue;
            }
        }
        if *open {
            openers.push(idx);
        }
    }
    paired
}

fn inline_pieces(text: &str, ctx: &mut Inlines) -> Vec<Piece> {
    let mut tokens = tokenize(text, ctx);
    let paired = pair(&mut tokens);
    let mut pieces: Vec<Piece> = Vec::new();
    let mut active: Vec<Mark> = Vec::new();
    let push_text = |pieces: &mut Vec<Piece>, text: &str, active: &[Mark]| {
        let marks = Marks {
            bold: active.contains(&Mark::Bold),
            italic: active.contains(&Mark::Italic),
            underline: active.contains(&Mark::Underline),
            strike: active.contains(&Mark::Strike),
            small_caps: false,
        };
        if let Some(Piece::Text(last, last_marks)) = pieces.last_mut() {
            if *last_marks == marks {
                last.push_str(text);
                return;
            }
        }
        pieces.push(Piece::Text(text.to_string(), marks));
    };
    for (idx, token) in tokens.iter().enumerate() {
        match token {
            Token::Text(t) => push_text(&mut pieces, t, &active),
            Token::Break => pieces.push(Piece::Break),
            Token::Image(image) => pieces.push(Piece::Image(image.clone())),
            Token::Note(paragraphs) => pieces.push(Piece::Note(paragraphs.clone())),
            Token::Tag(mark, true) => active.push(*mark),
            Token::Tag(mark, false) => {
                if let Some(pos) = active.iter().rposition(|m| m == mark) {
                    active.remove(pos);
                }
            }
            Token::Delim { marks, literal, .. } => {
                if !paired[idx] {
                    push_text(&mut pieces, literal, &active);
                } else {
                    for mark in marks {
                        match active.iter().rposition(|m| m == mark) {
                            Some(pos) => {
                                active.remove(pos);
                            }
                            None => active.push(*mark),
                        }
                    }
                }
            }
        }
    }
    pieces
}

/// Join a block's source lines: a soft wrap is U+2028 (prose reads it as a
/// space, poetry as a line end); two trailing spaces or a trailing backslash
/// is a line break (`\n`, a Break piece later).
fn join_lines(lines: &[String]) -> String {
    let mut out = String::new();
    for (n, line) in lines.iter().enumerate() {
        let last = n + 1 == lines.len();
        let hard = line.ends_with("  ") || (line.ends_with('\\') && !line.ends_with("\\\\"));
        let text = line.trim();
        let text = if hard {
            text.trim_end_matches('\\')
        } else {
            text
        };
        out.push_str(text.trim_end());
        if !last {
            out.push(if hard { '\n' } else { SOURCE_LINE });
        }
    }
    out
}

/// Read Markdown text into classified paragraphs. Images aren't read (there
/// is no folder to find them in); see [`read_markdown_in`].
#[cfg(test)]
pub(crate) fn read_markdown(text: &str) -> MarkdownDocument {
    read_markdown_in(text, None)
}

/// Read Markdown text into classified paragraphs, with image files found
/// relative to `base` (the manuscript's folder).
pub(crate) fn read_markdown_in(text: &str, base: Option<&Path>) -> MarkdownDocument {
    let (front_matter, body) = split_front_matter(strip_bom(text));
    let (body, notes) = extract_footnotes(body);
    let (blocks, dropped) = read_blocks(&body);
    let mut ctx = Inlines {
        dropped,
        notes,
        base,
        images: Vec::new(),
        in_note: false,
    };
    let mut paragraphs = Vec::new();
    for block in blocks {
        let pieces = match block.kind {
            ParaKind::Blank | ParaKind::SceneBreak => Vec::new(),
            _ if block.literal => {
                let mut pieces = Vec::new();
                for (n, line) in block.lines.iter().enumerate() {
                    if n > 0 {
                        pieces.push(Piece::Break);
                    }
                    pieces.push(Piece::Text(line.clone(), Marks::default()));
                }
                pieces
            }
            _ => inline_pieces(&join_lines(&block.lines), &mut ctx),
        };
        if matches!(block.kind, ParaKind::Blank | ParaKind::SceneBreak) {
            paragraphs.push(Paragraph {
                kind: block.kind,
                pieces,
            });
            continue;
        }
        // A line of only a web image, say, leaves nothing to keep.
        paragraphs.extend(
            split_images(block.kind, pieces)
                .into_iter()
                .filter(|p| p.kind == ParaKind::Figure || !p.text().is_empty()),
        );
    }
    let Inlines {
        dropped, images, ..
    } = ctx;
    // A single `#` heading that comes before any other heading is the book's
    // title, like Word's Title style: it names the book.
    let h1s = paragraphs
        .iter()
        .filter(|p| p.kind == ParaKind::Heading(1))
        .count();
    let first_heading = paragraphs
        .iter()
        .position(|p| matches!(p.kind, ParaKind::Heading(_)));
    if h1s == 1 {
        if let Some(first) = first_heading {
            if paragraphs[first].kind == ParaKind::Heading(1)
                && paragraphs
                    .iter()
                    .any(|p| matches!(p.kind, ParaKind::Heading(l) if l > 1))
            {
                paragraphs[first].kind = ParaKind::Heading(0);
            }
        }
    }
    MarkdownDocument {
        document: Document {
            paragraphs,
            dropped,
            title: front_matter.title.clone(),
            images,
            cover: None,
        },
        front_matter,
    }
}
