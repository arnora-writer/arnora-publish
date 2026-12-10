//! Text controls shared by every writer. From Kindling's `parsers/xml_text.rs`.

/// U+000B (vertical tab) is what Word puts on the clipboard for a manual line
/// break (Shift+Enter) when text is copied as plain text; U+000C (form feed) is a
/// plain-text page break. Both separate text, so silently deleting them would
/// run the words either side together. Prose writers split on these first and
/// emit a real soft break.
pub const LINE_BREAK_CONTROLS: [char; 2] = ['\u{000B}', '\u{000C}'];
