//! Scrivener's RTF (`content.rtf`) to the small HTML subset the Book IR reads.
//!
//! Ported from Kindling's Scrivener importer (`parsers/scrivener.rs`, MIT); see
//! NOTICE.md. Paragraphs, bold, italic, underline, soft line breaks and indented
//! blocks (as `<blockquote>`) carry over; font tables, headers and other
//! non-prose groups are skipped. Arnora Publish: pictures (`\pict` PNG and
//! JPEG data, and Mac attachments named by `\NeXTGraphic`) are handed to a
//! resolver, which stores them and gives back the figure to write.

use encoding_rs::{
    Encoding, BIG5, EUC_JP, EUC_KR, GB18030, GBK, IBM866, ISO_8859_10, ISO_8859_13, ISO_8859_14,
    ISO_8859_15, ISO_8859_16, ISO_8859_2, ISO_8859_3, ISO_8859_4, ISO_8859_5, ISO_8859_6,
    ISO_8859_7, ISO_8859_8, KOI8_R, KOI8_U, MACINTOSH, SHIFT_JIS, UTF_8, WINDOWS_1250,
    WINDOWS_1251, WINDOWS_1252, WINDOWS_1253, WINDOWS_1254, WINDOWS_1255, WINDOWS_1256,
    WINDOWS_1257, WINDOWS_1258, WINDOWS_874, X_MAC_CYRILLIC,
};

// =============================================================================
// RTF → HTML Converter (for Scrivener import)
// =============================================================================

/// Left indent in twips at or above this threshold is treated as `<blockquote>`
/// (matches `html_to_rtf` which uses `\li720` for blockquotes). Use 720 so normal
/// indented paragraphs (\li360, etc.) are not misclassified.
const BLOCKQUOTE_LI_THRESHOLD: i32 = 720;

/// A document's declared ANSI code page (`\ansicpg`, or the `\mac` charset).
/// Raw 8-bit bytes and `\'hh` escapes are both decoded with it.
#[derive(Clone, Copy)]
enum RtfCodepage {
    /// ISO-8859-1, decoded byte-for-byte: encoding_rs follows WHATWG, which
    /// treats the Latin-1 label as windows-1252.
    Latin1,
    Encoding(&'static Encoding),
}

impl RtfCodepage {
    /// The RTF default, and what Scrivener writes (`\ansicpg1252`).
    const DEFAULT: Self = Self::Encoding(WINDOWS_1252);

    /// Map an `\ansicpg` value to a decoder. Code pages encoding_rs cannot
    /// decode (437, 850, ...) fall back to cp1252.
    fn from_ansicpg(codepage: i32) -> Self {
        let encoding = match codepage {
            28591 => return Self::Latin1,
            866 => IBM866,
            874 => WINDOWS_874,
            932 => SHIFT_JIS,
            936 => GBK,
            949 => EUC_KR,
            950 => BIG5,
            1250 => WINDOWS_1250,
            1251 => WINDOWS_1251,
            1253 => WINDOWS_1253,
            1254 => WINDOWS_1254,
            1255 => WINDOWS_1255,
            1256 => WINDOWS_1256,
            1257 => WINDOWS_1257,
            1258 => WINDOWS_1258,
            10000 => MACINTOSH,
            10007 => X_MAC_CYRILLIC,
            20866 => KOI8_R,
            20932 | 51932 => EUC_JP,
            21866 => KOI8_U,
            28592 => ISO_8859_2,
            28593 => ISO_8859_3,
            28594 => ISO_8859_4,
            28595 => ISO_8859_5,
            28596 => ISO_8859_6,
            28597 => ISO_8859_7,
            28598 => ISO_8859_8,
            28600 => ISO_8859_10,
            28603 => ISO_8859_13,
            28604 => ISO_8859_14,
            28605 => ISO_8859_15,
            28606 => ISO_8859_16,
            54936 => GB18030,
            65001 => UTF_8,
            _ => WINDOWS_1252,
        };
        Self::Encoding(encoding)
    }

    /// The code page an RTF file declares in its header, read from raw bytes.
    fn declared_in(bytes: &[u8]) -> Self {
        let header = &bytes[..bytes.len().min(512)];
        if let Some(at) = find_bytes(header, b"\\ansicpg") {
            let digits: Vec<u8> = header[at + 8..]
                .iter()
                .copied()
                .take_while(u8::is_ascii_digit)
                .collect();
            if let Some(cp) = std::str::from_utf8(&digits)
                .ok()
                .and_then(|d| d.parse().ok())
            {
                return Self::from_ansicpg(cp);
            }
        }
        if let Some(at) = find_bytes(header, b"\\mac") {
            if !header.get(at + 4).is_some_and(|b| b.is_ascii_alphabetic()) {
                return Self::Encoding(MACINTOSH);
            }
        }
        Self::DEFAULT
    }

    fn decode(self, bytes: &[u8]) -> String {
        match self {
            Self::Latin1 => bytes.iter().copied().map(char::from).collect(),
            Self::Encoding(encoding) => encoding.decode_without_bom_handling(bytes).0.into_owned(),
        }
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Whether a decoded character is document text. Control characters (C0
/// except tab, DEL, C1) and U+FFFD from undecodable bytes carry no text.
fn is_rtf_text_char(ch: char) -> bool {
    ch == '\t' || !(ch.is_control() || ch == '\u{FFFD}')
}

/// Decode an RTF file's bytes to text.
///
/// RTF is nominally 7-bit, but some writers emit raw 8-bit bytes in the
/// document code page. Those files are not valid UTF-8, so decode them with
/// the code page the file declares, as `\'hh` escapes are, instead of
/// discarding the whole document.
pub fn decode_rtf_bytes(bytes: Vec<u8>) -> String {
    match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => {
            let bytes = err.into_bytes();
            RtfCodepage::declared_in(&bytes)
                .decode(&bytes)
                .chars()
                .filter(|&ch| ch == '\r' || ch == '\n' || is_rtf_text_char(ch))
                .collect()
        }
    }
}

/// Destination groups whose content is never document prose. Their text
/// (font names, image hex, header text, list numbering templates) must not
/// leak into scenes. Groups introduced by `\*` are skipped regardless of name.
const RTF_SKIPPED_DESTINATIONS: &[&str] = &[
    "fonttbl",
    "colortbl",
    "stylesheet",
    "info",
    "pict",
    "shppict",
    "nonshppict",
    "object",
    "objdata",
    "NeXTGraphic",
    "fldinst",
    "header",
    "headerl",
    "headerr",
    "headerf",
    "footer",
    "footerl",
    "footerr",
    "footerf",
    "listtable",
    "listoverridetable",
    "revtbl",
    "rsidtbl",
    "filetbl",
    "xmlnstbl",
    "themedata",
    "colorschememapping",
    "latentstyles",
    "datastore",
    "generator",
    "pgdsctbl",
    "pn",
    "pntxta",
    "pntxtb",
];

type RtfChars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

/// One RTF control sequence, read after its leading backslash.
enum RtfControl {
    /// Control word with its optional numeric parameter.
    Word(String, Option<i32>),
    /// `\'hh` hex-escaped byte (`None` if the hex digits are malformed).
    Hex(Option<u8>),
    /// Control symbol: backslash followed by one non-letter character.
    Symbol(char),
}

/// Read a control sequence; `chars` is positioned just after the backslash.
fn read_rtf_control(chars: &mut RtfChars<'_>) -> Option<RtfControl> {
    let first = *chars.peek()?;
    if first == '\'' {
        chars.next();
        let mut hex = String::new();
        for _ in 0..2 {
            match chars.peek() {
                Some(hc) if hc.is_ascii_hexdigit() => {
                    hex.push(*hc);
                    chars.next();
                }
                _ => break,
            }
        }
        return Some(RtfControl::Hex(u8::from_str_radix(&hex, 16).ok()));
    }
    if !first.is_ascii_alphabetic() {
        chars.next();
        return Some(RtfControl::Symbol(first));
    }

    let mut word = String::new();
    while let Some(&wc) = chars.peek() {
        if !wc.is_ascii_alphabetic() {
            break;
        }
        word.push(wc);
        chars.next();
    }
    let mut digits = String::new();
    if let Some(&pc) = chars.peek() {
        if pc == '-' || pc.is_ascii_digit() {
            digits.push(pc);
            chars.next();
            while let Some(&dc) = chars.peek() {
                if !dc.is_ascii_digit() {
                    break;
                }
                digits.push(dc);
                chars.next();
            }
        }
    }
    // A single space delimits the control word and is not document text.
    if chars.peek() == Some(&' ') {
        chars.next();
    }
    let param = digits
        .parse::<i64>()
        .ok()
        .and_then(|p| i32::try_from(p.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).ok());
    Some(RtfControl::Word(word, param))
}

/// Skip the payload of `\binN`: N raw characters that may contain braces.
fn skip_rtf_binary(chars: &mut RtfChars<'_>, param: Option<i32>) {
    for _ in 0..param.unwrap_or(0).max(0) {
        if chars.next().is_none() {
            break;
        }
    }
}

/// A destination group whose content is skipped.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RtfSkippedGroup {
    /// Cocoa's `\NeXTGraphic` image/file attachment. The outer group then
    /// holds a U+00AC placeholder character that is not prose either.
    Attachment,
    /// `\pict`, or the `\shppict` group around one.
    Picture,
    /// `\nonshppict`: the same picture again, for older readers.
    Other,
}

/// A picture found in the RTF.
#[derive(Debug, Clone, PartialEq)]
pub enum RtfPicture {
    /// Image data written into the RTF, with the width it's shown at.
    Data {
        bytes: Vec<u8>,
        width_in: Option<f32>,
    },
    /// A file beside `content.rtf` (Scrivener for Mac).
    File { name: String, width_in: Option<f32> },
}

/// The figure HTML for a picture: `<figure><img src="asset:…" …></figure>`,
/// or `None` to leave it out.
pub type PictureResolver<'a> = dyn FnMut(RtfPicture) -> Option<String> + 'a;

/// The numeric parameter of the first `\word` in `text`.
fn control_param(text: &str, word: &str) -> Option<i64> {
    let needle = format!("\\{word}");
    let mut rest = text;
    while let Some(at) = rest.find(&needle) {
        let after = &rest[at + needle.len()..];
        let digits: String = after
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '-')
            .collect();
        if !digits.is_empty() {
            return digits.parse().ok();
        }
        rest = after;
    }
    None
}

/// A captured picture group as a picture: PNG or JPEG `\pict` data, or a
/// `\NeXTGraphic` file name. `None` for anything else.
fn parse_picture(group: RtfSkippedGroup, text: &str) -> Option<RtfPicture> {
    match group {
        RtfSkippedGroup::Attachment => {
            let rest = text.split_once("\\NeXTGraphic")?.1.trim_start();
            let name = rest.split(" \\").next()?.split('\\').next()?.trim();
            let width_in = control_param(rest, "width")
                .filter(|w| *w > 0)
                .map(|w| w as f32 / 1440.0);
            (!name.is_empty()).then(|| RtfPicture::File {
                name: name.to_string(),
                width_in,
            })
        }
        RtfSkippedGroup::Picture => {
            let at = text.find("\\pict")?;
            let pict = &text[at..];
            if !pict.contains("\\pngblip") && !pict.contains("\\jpegblip") {
                return None;
            }
            // Hex digits outside control words are the picture's bytes.
            let mut hex = Vec::new();
            let mut chars = pict.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => {
                        while chars.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                            chars.next();
                        }
                        while chars
                            .peek()
                            .is_some_and(|c| c.is_ascii_digit() || *c == '-')
                        {
                            chars.next();
                        }
                    }
                    c if c.is_ascii_hexdigit() => hex.push(c as u8),
                    _ => {}
                }
            }
            // Word puts a `\\blipuid` (more hex) before the data: start at
            // the PNG or JPEG signature.
            let hex = String::from_utf8_lossy(&hex).to_ascii_lowercase();
            let start = hex
                .find("89504e470d0a1a0a")
                .or_else(|| hex.find("ffd8ff"))?;
            let bytes: Vec<u8> = hex.as_bytes()[start..]
                .as_chunks::<2>()
                .0
                .iter()
                .filter_map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
                .collect();
            let scale = control_param(pict, "picscalex").unwrap_or(100) as f32 / 100.0;
            let width_in = control_param(pict, "picwgoal")
                .filter(|w| *w > 0)
                .map(|w| w as f32 * scale / 1440.0);
            (!bytes.is_empty()).then_some(RtfPicture::Data { bytes, width_in })
        }
        RtfSkippedGroup::Other => None,
    }
}

/// Whether the group opened just before `chars` is a destination whose
/// content should be skipped (see `RTF_SKIPPED_DESTINATIONS`).
fn skipped_rtf_destination(chars: &RtfChars<'_>) -> Option<RtfSkippedGroup> {
    let mut peek = chars.clone();
    if peek.next() != Some('\\') {
        return None;
    }
    if peek.peek() == Some(&'*') {
        peek.next();
        if peek.next() == Some('\\') {
            if let Some(RtfControl::Word(word, _)) = read_rtf_control(&mut peek) {
                if word == "shppict" {
                    return Some(RtfSkippedGroup::Picture);
                }
            }
        }
        return Some(RtfSkippedGroup::Other);
    }
    match read_rtf_control(&mut peek) {
        Some(RtfControl::Word(word, _)) if word == "NeXTGraphic" => {
            Some(RtfSkippedGroup::Attachment)
        }
        Some(RtfControl::Word(word, _)) if word == "pict" || word == "shppict" => {
            Some(RtfSkippedGroup::Picture)
        }
        Some(RtfControl::Word(word, _)) if RTF_SKIPPED_DESTINATIONS.contains(&word.as_str()) => {
            Some(RtfSkippedGroup::Other)
        }
        _ => None,
    }
}

/// Character formatting, which RTF scopes to the enclosing `{...}` group.
#[derive(Clone, Copy)]
struct RtfCharFormat {
    bold: bool,
    italic: bool,
    underline: bool,
    /// `\ucN`: how many fallback characters follow each `\uN`.
    unicode_skip: usize,
}

impl Default for RtfCharFormat {
    fn default() -> Self {
        Self {
            bold: false,
            italic: false,
            underline: false,
            unicode_skip: 1,
        }
    }
}

/// Accumulates decoded RTF text into HTML.
#[derive(Default)]
struct RtfHtmlWriter {
    html: String,
    text_buf: String,
    in_paragraph: bool,
    blockquote_active: bool,
    li_twips: i32,
    /// Formatting of the text currently in `text_buf`.
    fmt: RtfCharFormat,
    /// A Cocoa attachment group just ended; its U+00AC placeholder follows.
    after_attachment: bool,
}

impl RtfHtmlWriter {
    fn open_paragraph(&mut self) {
        if self.in_paragraph {
            return;
        }
        if self.blockquote_active && self.li_twips < BLOCKQUOTE_LI_THRESHOLD {
            self.html.push_str("</blockquote>");
            self.blockquote_active = false;
        }
        if !self.blockquote_active && self.li_twips >= BLOCKQUOTE_LI_THRESHOLD {
            self.html.push_str("<blockquote>");
            self.blockquote_active = true;
        }
        self.html.push_str("<p>");
        self.in_paragraph = true;
    }

    /// Flush accumulated text as a self-contained formatted run.
    fn flush(&mut self) {
        if self.text_buf.is_empty() {
            return;
        }
        self.open_paragraph();
        let fmt = self.fmt;
        if fmt.bold {
            self.html.push_str("<strong>");
        }
        if fmt.italic {
            self.html.push_str("<em>");
        }
        if fmt.underline {
            self.html.push_str("<u>");
        }
        self.html.push_str(&html_escape(&self.text_buf));
        self.text_buf.clear();
        if fmt.underline {
            self.html.push_str("</u>");
        }
        if fmt.italic {
            self.html.push_str("</em>");
        }
        if fmt.bold {
            self.html.push_str("</strong>");
        }
    }

    /// Change character formatting, closing the current run if it differs.
    fn set_format(&mut self, fmt: RtfCharFormat) {
        if fmt.bold != self.fmt.bold
            || fmt.italic != self.fmt.italic
            || fmt.underline != self.fmt.underline
        {
            self.flush();
        }
        self.fmt = fmt;
    }

    fn set_left_indent(&mut self, twips: i32) {
        self.flush();
        self.li_twips = twips.max(0);
    }

    fn end_paragraph(&mut self) {
        self.flush();
        if self.in_paragraph {
            self.html.push_str("</p>");
            self.in_paragraph = false;
        }
    }

    fn line_break(&mut self) {
        self.flush();
        self.open_paragraph();
        self.html.push_str("<br>");
    }

    fn push_char(&mut self, ch: char) {
        if std::mem::take(&mut self.after_attachment) && ch == '\u{AC}' {
            return;
        }
        match ch {
            // U+FFFC OBJECT REPLACEMENT CHARACTER stands in for an embedded
            // object and is never prose.
            '\u{FFFC}' => {}
            // Cocoa writes Shift-Return as U+2028 LINE SEPARATOR.
            '\u{2028}' => self.line_break(),
            '\u{2029}' => self.end_paragraph(),
            _ if is_rtf_text_char(ch) => self.text_buf.push(ch),
            _ => {}
        }
    }

    /// A figure between paragraphs (outside any quote).
    fn figure(&mut self, html: &str) {
        self.end_paragraph();
        if self.blockquote_active {
            self.html.push_str("</blockquote>");
            self.blockquote_active = false;
        }
        self.html.push_str(html);
    }

    fn finish(mut self) -> String {
        self.end_paragraph();
        if self.blockquote_active {
            self.html.push_str("</blockquote>");
        }
        self.html
    }
}

/// Decode a `\uN` parameter, pairing UTF-16 surrogates written as two words.
fn decode_rtf_unicode(param: i32, high_surrogate: &mut Option<u32>) -> Option<char> {
    // Code points above 32767 are written as negative 16-bit values.
    let code = u32::try_from(if param < 0 { param + 65536 } else { param }).ok()?;
    match (high_surrogate.take(), code) {
        (_, 0xD800..=0xDBFF) => {
            *high_surrogate = Some(code);
            None
        }
        (Some(high), 0xDC00..=0xDFFF) => {
            char::from_u32(0x10000 + ((high - 0xD800) << 10) + (code - 0xDC00))
        }
        _ => char::from_u32(code),
    }
}

/// Convert Scrivener RTF content to the HTML subset the Book IR reads.
///
/// Each text run is self-contained with its own formatting tags, so changes
/// to bold/italic/underline mid-paragraph produce correct HTML.
pub fn rtf_to_html(rtf: &str) -> String {
    rtf_to_html_with_pictures(rtf, &mut |_| None)
}

/// [`rtf_to_html`], with each picture handed to `resolve`, which stores it
/// and returns the figure HTML to write in its place.
pub fn rtf_to_html_with_pictures(rtf: &str, resolve: &mut PictureResolver) -> String {
    let mut out = RtfHtmlWriter::default();
    // The raw text of a picture group being skipped.
    let mut captured = String::new();
    let mut fmt = RtfCharFormat::default();
    let mut group_stack: Vec<RtfCharFormat> = Vec::new();
    let mut skip_depth: u32 = 0;
    let mut skipped_group = RtfSkippedGroup::Other;
    let mut codepage = RtfCodepage::DEFAULT;
    // Consecutive `\'hh` bytes, decoded together so double-byte code pages
    // (932, 936, ...) see whole characters.
    let mut ansi_bytes: Vec<u8> = Vec::new();
    // ANSI fallback characters still to discard after a `\uN` (per `\ucN`).
    let mut unicode_fallback: usize = 0;
    let mut high_surrogate: Option<u32> = None;
    let mut chars = rtf.chars().peekable();

    while let Some(c) = chars.next() {
        if skip_depth > 0 {
            let capture = skipped_group != RtfSkippedGroup::Other;
            match c {
                '{' => skip_depth += 1,
                '}' => {
                    skip_depth -= 1;
                    if skip_depth == 0 {
                        if skipped_group == RtfSkippedGroup::Attachment {
                            out.after_attachment = true;
                        }
                        if let Some(picture) =
                            parse_picture(skipped_group, &std::mem::take(&mut captured))
                        {
                            if let Some(html) = resolve(picture) {
                                out.figure(&html);
                            }
                        }
                    }
                }
                // Consume escapes whole so `\{`, `\}` and `\bin` data cannot
                // unbalance the brace count.
                '\\' => match read_rtf_control(&mut chars) {
                    Some(RtfControl::Word(word, param)) => {
                        if word == "bin" {
                            skip_rtf_binary(&mut chars, param);
                        } else if capture {
                            captured.push('\\');
                            captured.push_str(&word);
                            if let Some(p) = param {
                                captured.push_str(&p.to_string());
                            }
                            captured.push(' ');
                        }
                    }
                    Some(RtfControl::Symbol(sym)) if capture => {
                        captured.push('\\');
                        captured.push(sym);
                    }
                    _ => {}
                },
                '\r' | '\n' => {}
                _ if capture => captured.push(c),
                _ => {}
            }
            continue;
        }

        if !matches!(c, '\\' | '\r' | '\n') {
            flush_ansi_bytes(&mut ansi_bytes, codepage, &mut out);
        }
        match c {
            '{' => {
                unicode_fallback = 0;
                if let Some(group) = skipped_rtf_destination(&chars) {
                    skip_depth = 1;
                    skipped_group = group;
                    captured.clear();
                } else {
                    group_stack.push(fmt);
                }
                continue;
            }
            '}' => {
                unicode_fallback = 0;
                out.after_attachment = false;
                if let Some(outer) = group_stack.pop() {
                    fmt = outer;
                    out.set_format(fmt);
                }
                continue;
            }
            // Literal line breaks in RTF source are layout, not text.
            '\r' | '\n' => continue,
            '\\' => {}
            _ => {
                if unicode_fallback > 0 {
                    unicode_fallback -= 1;
                } else {
                    out.push_char(c);
                }
                continue;
            }
        }

        let Some(control) = read_rtf_control(&mut chars) else {
            continue;
        };
        if !matches!(control, RtfControl::Hex(_)) {
            flush_ansi_bytes(&mut ansi_bytes, codepage, &mut out);
        }
        if unicode_fallback > 0 {
            // Part of the ANSI fallback for the preceding `\uN`; each control
            // sequence counts as one character.
            unicode_fallback -= 1;
            if let RtfControl::Word(word, param) = &control {
                if word == "bin" {
                    skip_rtf_binary(&mut chars, *param);
                }
            }
            continue;
        }

        match control {
            RtfControl::Hex(byte) => ansi_bytes.extend(byte),
            RtfControl::Symbol(sym) => match sym {
                '\\' | '{' | '}' => out.push_char(sym),
                // Cocoa (macOS, so Mac Scrivener) writes each paragraph break
                // as a backslash followed by a newline.
                '\n' | '\r' => out.end_paragraph(),
                '~' => out.push_char('\u{00A0}'),
                '_' => out.push_char('\u{2011}'),
                // `\-` optional hyphen, stray `\*`, `\:` and friends.
                _ => {}
            },
            RtfControl::Word(word, param) => {
                let on = param != Some(0);
                match word.as_str() {
                    "par" | "sect" | "page" => out.end_paragraph(),
                    "line" => out.line_break(),
                    "tab" => out.push_char('\t'),
                    "emdash" => out.push_char('\u{2014}'),
                    "endash" => out.push_char('\u{2013}'),
                    "lquote" => out.push_char('\u{2018}'),
                    "rquote" => out.push_char('\u{2019}'),
                    "ldblquote" => out.push_char('\u{201C}'),
                    "rdblquote" => out.push_char('\u{201D}'),
                    "bullet" => out.push_char('\u{2022}'),
                    "emspace" => out.push_char('\u{2003}'),
                    "enspace" => out.push_char('\u{2002}'),
                    "b" => {
                        fmt.bold = on;
                        out.set_format(fmt);
                    }
                    "i" => {
                        fmt.italic = on;
                        out.set_format(fmt);
                    }
                    "ul" | "uld" | "uldb" | "ulw" | "ulth" => {
                        fmt.underline = on;
                        out.set_format(fmt);
                    }
                    "ulnone" => {
                        fmt.underline = false;
                        out.set_format(fmt);
                    }
                    "li" => out.set_left_indent(param.unwrap_or(0)),
                    "uc" => {
                        fmt.unicode_skip = usize::try_from(param.unwrap_or(1)).unwrap_or(0);
                        out.set_format(fmt);
                    }
                    "u" => {
                        if let Some(ch) =
                            param.and_then(|p| decode_rtf_unicode(p, &mut high_surrogate))
                        {
                            out.push_char(ch);
                        }
                        unicode_fallback = fmt.unicode_skip;
                    }
                    "pard" | "plain" => {
                        // Unlike the RTF spec, `\pard` also resets character
                        // formatting here. Long-standing behaviour, pinned by
                        // test_rtf_to_html_pard_resets_formatting.
                        fmt.bold = false;
                        fmt.italic = false;
                        fmt.underline = false;
                        out.set_format(fmt);
                        out.set_left_indent(0);
                    }
                    "ansicpg" => {
                        if let Some(cp) = param {
                            codepage = RtfCodepage::from_ansicpg(cp);
                        }
                    }
                    "mac" => codepage = RtfCodepage::Encoding(MACINTOSH),
                    "bin" => skip_rtf_binary(&mut chars, param),
                    _ => {}
                }
            }
        }
    }

    flush_ansi_bytes(&mut ansi_bytes, codepage, &mut out);
    out.finish()
}

/// Decode buffered `\'hh` bytes with the document code page.
fn flush_ansi_bytes(bytes: &mut Vec<u8>, codepage: RtfCodepage, out: &mut RtfHtmlWriter) {
    if bytes.is_empty() {
        return;
    }
    for ch in codepage.decode(bytes).chars() {
        out.push_char(ch);
    }
    bytes.clear();
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

// =============================================================================

#[cfg(test)]
#[path = "rtf_tests.rs"]
mod tests;
