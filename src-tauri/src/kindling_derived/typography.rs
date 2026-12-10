//! Smart quotes and dash cleanup, from Kindling's `commands/export.rs`
//! (MIT, Josh Smith). Applied once while building the Book IR.

/// Convert straight quotes to typographic (curly/smart) quotes
///
/// Handles:
/// - Double quotes: " -> " or " depending on context
/// - Single quotes/apostrophes: ' -> ' or ' depending on context
#[cfg(test)]
fn smartify_quotes(text: &str) -> String {
    smartify_quotes_in_context(None, text, None)
}

/// [`smartify_quotes`] for one chunk of a paragraph: `before` is the last
/// character already output in the paragraph and `after` the first character
/// that follows the chunk, so a quote next to inline markup
/// (`"I <em>hate</em>"`) is judged by the text around it, not the chunk edge.
fn smartify_quotes_in_context(before: Option<char>, text: &str, after: Option<char>) -> String {
    let mut result = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();

    let mut i = 0;
    while i < len {
        let c = chars[i];
        let prev = if i > 0 { Some(chars[i - 1]) } else { before };

        match c {
            '"' => {
                // Opening quote: after whitespace, start of string, or after opening punctuation
                let is_opening = prev.is_none()
                    || prev.is_some_and(|p| {
                        p.is_whitespace() || p == '(' || p == '[' || p == '{' || p == '\n'
                    });
                if is_opening {
                    result.push('\u{201C}'); // U+201C LEFT DOUBLE QUOTATION MARK
                } else {
                    result.push('\u{201D}'); // U+201D RIGHT DOUBLE QUOTATION MARK
                }
            }
            '\'' => {
                // Check for common contractions where ' is an apostrophe
                // Look at surrounding characters to determine if it's an apostrophe or quote
                let next = chars.get(i + 1).copied().or(after);
                let is_apostrophe = prev.is_some_and(|p| p.is_alphabetic())
                    && next.is_some_and(|n| n.is_alphabetic() || n == 's' || n == 't');

                if is_apostrophe {
                    result.push('\u{2019}'); // U+2019 RIGHT SINGLE QUOTATION MARK (apostrophe)
                } else {
                    // Opening or closing single quote
                    let is_opening = prev.is_none()
                        || prev.is_some_and(|p| {
                            p.is_whitespace() || p == '(' || p == '[' || p == '{' || p == '\n'
                        });
                    if is_opening {
                        result.push('\u{2018}'); // U+2018 LEFT SINGLE QUOTATION MARK
                    } else {
                        result.push('\u{2019}'); // U+2019 RIGHT SINGLE QUOTATION MARK
                    }
                }
            }
            _ => result.push(c),
        }
        i += 1;
    }

    result
}

/// Normalize punctuation for Standard Manuscript Format
///
/// Handles:
/// - Double/triple hyphens -> em dash (—)
/// - Remove spaces around em dashes
/// - Double spaces after periods -> single space
fn normalize_punctuation(text: &str) -> String {
    let mut result = text.to_string();

    // Convert -- or --- to em dash
    result = result.replace("---", "—");
    result = result.replace("--", "—");

    // Normalize multiple spaces to single space (including after periods).
    // Done before the dash rule so "word  --then" loses both spaces.
    let mut prev_was_space = false;
    let mut normalized: String = result
        .chars()
        .filter(|&c| {
            if c == ' ' {
                if prev_was_space {
                    return false;
                }
                prev_was_space = true;
            } else {
                prev_was_space = false;
            }
            true
        })
        .collect();

    // Remove spaces around em dashes: " — " or "— " or " —" -> "—"
    normalized = normalized.replace(" — ", "—");
    normalized = normalized.replace("— ", "—");
    normalized = normalized.replace(" —", "—");

    normalized
}

/// [`normalize_punctuation`] for one chunk of a paragraph, applying the space
/// rules across the chunk's edges too: no second space after a space, no
/// space after an em dash, and no space before one that starts the next chunk.
fn normalize_punctuation_in_context(before: Option<char>, text: &str, after: &str) -> String {
    let mut result = normalize_punctuation(text);
    if matches!(before, Some(' ' | '—')) {
        result = result.trim_start_matches(' ').to_string();
    }
    // Judge the next chunk in its normalised form: `--` and `---` become an em
    // dash there and spaces before a dash are dropped, so `word <em>--then`
    // loses its space just as `word --then` in a single chunk does.
    let next = after.trim_start_matches(' ');
    if next.starts_with('—') || next.starts_with("--") {
        result = result.trim_end_matches(' ').to_string();
    }
    result
}

/// Apply all text transformations: smart quotes and punctuation normalization
#[cfg(test)]
fn transform_text(text: &str) -> String {
    transform_text_in_context(None, text, "")
}

/// [`transform_text`] for one chunk of a paragraph (see
/// `html_paragraphs_in_context`).
pub fn transform_text_in_context(before: Option<char>, text: &str, after: &str) -> String {
    let smart = smartify_quotes_in_context(before, text, after.chars().next());
    normalize_punctuation_in_context(before, &smart, after)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_double_quotes() {
        assert_eq!(smartify_quotes("\"Hello\""), "\u{201C}Hello\u{201D}");
        assert_eq!(
            smartify_quotes("\"Hello,\" she said."),
            "\u{201C}Hello,\u{201D} she said."
        );
        assert_eq!(
            smartify_quotes("She said \"hello\" and \"goodbye\"."),
            "She said \u{201C}hello\u{201D} and \u{201C}goodbye\u{201D}."
        );
    }

    #[test]
    fn apostrophes() {
        assert_eq!(smartify_quotes("don't"), "don\u{2019}t");
        assert_eq!(smartify_quotes("it's"), "it\u{2019}s");
        assert_eq!(smartify_quotes("John's book"), "John\u{2019}s book");
    }

    #[test]
    fn smart_single_quotes() {
        assert_eq!(smartify_quotes("'Hello'"), "\u{2018}Hello\u{2019}");
    }

    #[test]
    fn em_dashes() {
        assert_eq!(normalize_punctuation("hello--world"), "hello\u{2014}world");
        assert_eq!(normalize_punctuation("hello---world"), "hello\u{2014}world");
        assert_eq!(
            normalize_punctuation("hello \u{2014} world"),
            "hello\u{2014}world"
        );
    }

    #[test]
    fn collapses_spaces() {
        assert_eq!(normalize_punctuation("hello  world"), "hello world");
        assert_eq!(normalize_punctuation("a   b    c"), "a b c");
    }

    #[test]
    fn quotes_and_dashes_together() {
        let output = transform_text("\"Hello,\" she said--\"I don't know.\"");
        for c in ['\u{201C}', '\u{201D}', '\u{2014}', '\u{2019}'] {
            assert!(output.contains(c), "{output}");
        }
    }
}
