//! A Kobo sideload copy (`.kepub.epub`).
//!
//! The Kobo store takes the ordinary EPUB and converts it itself. People who
//! copy a book straight onto a Kobo reader get Kobo's own reading engine only
//! when the file is a kepub: the same package, with every sentence wrapped in
//! a numbered `koboSpan` (Kobo keeps reading positions, highlights and
//! statistics by these ids) and the body wrapped in `book-columns` /
//! `book-inner` divs. The `.kepub.epub` name tells the reader which engine to
//! use. The text itself is unchanged.

/// Elements that start a new numbered paragraph.
const PARAGRAPHS: [&str; 9] = ["p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "td"];

/// Elements whose text is left alone.
const SKIP: [&str; 3] = ["script", "style", "svg"];

/// The tag name of `<tag ...>`, `</tag>` or `<tag/>`, lower-cased.
fn tag_name(tag: &str) -> String {
    tag.trim_start_matches('<')
        .trim_start_matches('/')
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == ':' || *c == '-')
        .collect::<String>()
        .to_ascii_lowercase()
}

/// Split text into sentences. A sentence ends after `.`, `!`, `?`, `…` or
/// `:` (and any closing quotes or brackets) followed by white space; the
/// white space stays with the sentence before it.
pub fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    let mut after_end = false;
    while let Some((i, c)) = chars.next() {
        if matches!(c, '.' | '!' | '?' | '\u{2026}' | ':') {
            after_end = true;
        } else if after_end
            && matches!(
                c,
                '"' | '\'' | ')' | ']' | '\u{201D}' | '\u{2019}' | '\u{00BB}'
            )
        {
            // Closing marks stay with the sentence.
        } else if after_end && c.is_whitespace() {
            // Take the whole run of white space, then cut.
            let mut end = i + c.len_utf8();
            while let Some(&(j, w)) = chars.peek() {
                if !w.is_whitespace() {
                    break;
                }
                end = j + w.len_utf8();
                chars.next();
            }
            out.push(&text[start..end]);
            start = end;
            after_end = false;
        } else {
            after_end = false;
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// Wrap every sentence of an XHTML body fragment in a numbered `koboSpan`.
/// Ids are `kobo.P.S`: P counts paragraphs in the document from 1, S counts
/// sentences in the paragraph from 1. White space between tags is kept as is.
pub fn add_kobo_spans(body: &str) -> String {
    let mut out = String::with_capacity(body.len() * 2);
    let mut para = 0usize;
    let mut sentence = 0usize;
    let mut skip_depth = 0usize;
    let mut rest = body;
    while !rest.is_empty() {
        if rest.starts_with('<') {
            let end = rest.find('>').map(|i| i + 1).unwrap_or(rest.len());
            let tag = &rest[..end];
            let name = tag_name(tag);
            let closing = tag.starts_with("</");
            let self_closing = tag.ends_with("/>");
            if SKIP.contains(&name.as_str()) && !self_closing {
                if closing {
                    skip_depth = skip_depth.saturating_sub(1);
                } else {
                    skip_depth += 1;
                }
            } else if !closing && PARAGRAPHS.contains(&name.as_str()) {
                para += 1;
                sentence = 0;
            }
            out.push_str(tag);
            rest = &rest[end..];
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            let text = &rest[..end];
            if skip_depth > 0 || text.trim().is_empty() {
                out.push_str(text);
            } else {
                if para == 0 {
                    para = 1;
                }
                for s in sentences(text) {
                    if s.trim().is_empty() {
                        out.push_str(s);
                        continue;
                    }
                    sentence += 1;
                    out.push_str(&format!(
                        "<span class=\"koboSpan\" id=\"kobo.{para}.{sentence}\">{s}</span>"
                    ));
                }
            }
            rest = &rest[end..];
        }
    }
    out
}

/// A document body as Kobo's reader expects it.
pub fn kobo_body(body: &str) -> String {
    format!(
        "<div id=\"book-columns\"><div id=\"book-inner\">\n{}</div></div>\n",
        add_kobo_spans(body)
    )
}

/// The sideload copy's path: `Book.epub` becomes `Book.kepub.epub`.
pub fn kepub_path(epub_path: &str) -> String {
    let lower = epub_path.to_ascii_lowercase();
    if lower.ends_with(".kepub.epub") {
        epub_path.to_string()
    } else if lower.ends_with(".epub") {
        format!("{}.kepub.epub", &epub_path[..epub_path.len() - 5])
    } else {
        format!("{epub_path}.kepub.epub")
    }
}

#[cfg(test)]
#[path = "kepub_tests.rs"]
mod tests;
