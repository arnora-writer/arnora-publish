//! Tolerant HTML events shared by prose exporters. Imported prose is not always
//! XML: preserve stray delimiters, unknown entities and malformed trailing text.
use quick_xml::{events::Event, Reader};

pub(crate) enum HtmlEvent {
    Start(String),
    End(String),
    Empty(String),
    Text(String),
}

/// HTML named entities beyond XML's five that imported prose actually carries:
/// typographic punctuation, spaces, and the Latin-1 letters and symbols.
/// Anything else stays as literal text, as before.
fn html_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "nbsp" => " ",
        "ensp" => "\u{2002}",
        "emsp" => "\u{2003}",
        "thinsp" => "\u{2009}",
        "zwnj" => "\u{200C}",
        "zwj" => "\u{200D}",
        "shy" => "\u{00AD}",
        "ndash" => "\u{2013}",
        "mdash" => "\u{2014}",
        "lsquo" => "\u{2018}",
        "rsquo" => "\u{2019}",
        "sbquo" => "\u{201A}",
        "ldquo" => "\u{201C}",
        "rdquo" => "\u{201D}",
        "bdquo" => "\u{201E}",
        "lsaquo" => "\u{2039}",
        "rsaquo" => "\u{203A}",
        "laquo" => "\u{00AB}",
        "raquo" => "\u{00BB}",
        "hellip" => "\u{2026}",
        "bull" => "\u{2022}",
        "middot" => "\u{00B7}",
        "dagger" => "\u{2020}",
        "Dagger" => "\u{2021}",
        "prime" => "\u{2032}",
        "Prime" => "\u{2033}",
        "euro" => "\u{20AC}",
        "trade" => "\u{2122}",
        "copy" => "\u{00A9}",
        "reg" => "\u{00AE}",
        "sect" => "\u{00A7}",
        "para" => "\u{00B6}",
        "deg" => "\u{00B0}",
        "plusmn" => "\u{00B1}",
        "times" => "\u{00D7}",
        "divide" => "\u{00F7}",
        "frac14" => "\u{00BC}",
        "frac12" => "\u{00BD}",
        "frac34" => "\u{00BE}",
        "cent" => "\u{00A2}",
        "pound" => "\u{00A3}",
        "yen" => "\u{00A5}",
        "iexcl" => "\u{00A1}",
        "iquest" => "\u{00BF}",
        "ordf" => "\u{00AA}",
        "ordm" => "\u{00BA}",
        "Agrave" => "\u{00C0}",
        "Aacute" => "\u{00C1}",
        "Acirc" => "\u{00C2}",
        "Atilde" => "\u{00C3}",
        "Auml" => "\u{00C4}",
        "Aring" => "\u{00C5}",
        "AElig" => "\u{00C6}",
        "Ccedil" => "\u{00C7}",
        "Egrave" => "\u{00C8}",
        "Eacute" => "\u{00C9}",
        "Ecirc" => "\u{00CA}",
        "Euml" => "\u{00CB}",
        "Igrave" => "\u{00CC}",
        "Iacute" => "\u{00CD}",
        "Icirc" => "\u{00CE}",
        "Iuml" => "\u{00CF}",
        "ETH" => "\u{00D0}",
        "Ntilde" => "\u{00D1}",
        "Ograve" => "\u{00D2}",
        "Oacute" => "\u{00D3}",
        "Ocirc" => "\u{00D4}",
        "Otilde" => "\u{00D5}",
        "Ouml" => "\u{00D6}",
        "Oslash" => "\u{00D8}",
        "Ugrave" => "\u{00D9}",
        "Uacute" => "\u{00DA}",
        "Ucirc" => "\u{00DB}",
        "Uuml" => "\u{00DC}",
        "Yacute" => "\u{00DD}",
        "THORN" => "\u{00DE}",
        "szlig" => "\u{00DF}",
        "agrave" => "\u{00E0}",
        "aacute" => "\u{00E1}",
        "acirc" => "\u{00E2}",
        "atilde" => "\u{00E3}",
        "auml" => "\u{00E4}",
        "aring" => "\u{00E5}",
        "aelig" => "\u{00E6}",
        "ccedil" => "\u{00E7}",
        "egrave" => "\u{00E8}",
        "eacute" => "\u{00E9}",
        "ecirc" => "\u{00EA}",
        "euml" => "\u{00EB}",
        "igrave" => "\u{00EC}",
        "iacute" => "\u{00ED}",
        "icirc" => "\u{00EE}",
        "iuml" => "\u{00EF}",
        "eth" => "\u{00F0}",
        "ntilde" => "\u{00F1}",
        "ograve" => "\u{00F2}",
        "oacute" => "\u{00F3}",
        "ocirc" => "\u{00F4}",
        "otilde" => "\u{00F5}",
        "ouml" => "\u{00F6}",
        "oslash" => "\u{00F8}",
        "ugrave" => "\u{00F9}",
        "uacute" => "\u{00FA}",
        "ucirc" => "\u{00FB}",
        "uuml" => "\u{00FC}",
        "yacute" => "\u{00FD}",
        "thorn" => "\u{00FE}",
        "yuml" => "\u{00FF}",
        "OElig" => "\u{0152}",
        "oelig" => "\u{0153}",
        "Scaron" => "\u{0160}",
        "scaron" => "\u{0161}",
        "Yuml" => "\u{0178}",
        _ => return None,
    })
}

fn decode(entity: &str) -> String {
    quick_xml::escape::unescape_with(entity, |name| {
        quick_xml::escape::resolve_predefined_entity(name).or_else(|| html_entity(name))
    })
    .map(|s| s.into_owned())
    .unwrap_or_else(|_| entity.into())
}

pub(crate) fn html_events(html: &str) -> Vec<HtmlEvent> {
    html_events_with_attrs(html)
        .into_iter()
        .map(|(event, _)| event)
        .collect()
}

/// A tag's attributes as (lowercase name, decoded value) pairs.
pub(crate) type Attrs = Vec<(String, String)>;

fn attrs_of(e: &quick_xml::events::BytesStart) -> Attrs {
    e.attributes()
        .flatten()
        .map(|a| {
            let value = a
                .normalized_value_with(quick_xml::XmlVersion::Implicit1_0, 1, |name| {
                    quick_xml::escape::resolve_predefined_entity(name).or_else(|| html_entity(name))
                })
                .map(|v| v.into_owned())
                .unwrap_or_else(|_| String::from_utf8_lossy(&a.value).into_owned());
            (
                String::from_utf8_lossy(a.key.as_ref()).to_ascii_lowercase(),
                value,
            )
        })
        .collect()
}

/// [`html_events`] with each start or empty tag's attributes (Arnora
/// Publish: images carry their asset and alt text this way).
pub(crate) fn html_events_with_attrs(html: &str) -> Vec<(HtmlEvent, Attrs)> {
    // Protect text delimiters before quick-xml sees them. Keep complete tags and
    // entity tokens intact so marks and text events retain their original order.
    let mut safe = String::with_capacity(html.len());
    let mut protected_end = 0;
    for (i, c) in html.char_indices() {
        if i < protected_end {
            continue;
        }
        for (open, close) in [("<![CDATA[", "]]>"), ("<!--", "-->")] {
            if html[i..].starts_with(open) {
                if let Some(end) = html[i + open.len()..].find(close) {
                    protected_end = i + open.len() + end + close.len();
                    safe.push_str(&html[i..protected_end]);
                    break;
                }
            }
        }
        if i < protected_end {
            continue;
        }
        let tail = &html[i + c.len_utf8()..];
        match c {
            '&' if !tail.find(';').is_some_and(|end| {
                end > 0
                    && tail[..end]
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '#')
            }) =>
            {
                safe.push_str("&amp;")
            }
            '<' if !((tail.starts_with("!--")
                || tail
                    .trim_start_matches('/')
                    .starts_with(|c: char| c.is_ascii_alphabetic()))
                && tail.find('>').is_some_and(|end| !tail[..end].contains('<'))) =>
            {
                safe.push_str("&lt;")
            }
            _ => safe.push(c),
        }
    }
    let mut reader = Reader::from_str(&safe);
    reader.config_mut().check_end_names = false;
    let mut events = Vec::new();
    loop {
        let offset = reader.buffer_position() as usize;
        match reader.read_event() {
            Ok(Event::Start(e)) => events.push((
                HtmlEvent::Start(String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase()),
                attrs_of(&e),
            )),
            Ok(Event::End(e)) => events.push((
                HtmlEvent::End(String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase()),
                Vec::new(),
            )),
            Ok(Event::Empty(e)) => events.push((
                HtmlEvent::Empty(String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase()),
                attrs_of(&e),
            )),
            Ok(Event::Text(e)) => events.push((
                HtmlEvent::Text(String::from_utf8_lossy(&e).into_owned()),
                Vec::new(),
            )),
            Ok(Event::CData(e)) => events.push((
                HtmlEvent::Text(String::from_utf8_lossy(&e).into_owned()),
                Vec::new(),
            )),
            Ok(Event::GeneralRef(e)) => events.push((
                HtmlEvent::Text(decode(&format!("&{};", String::from_utf8_lossy(&e)))),
                Vec::new(),
            )),
            Ok(Event::Eof) => break,
            Err(_) => {
                // Never interpret an XML error as EOF. Preserve all remaining
                // text, even if malformed markup must become literal prose.
                events.push((HtmlEvent::Text(decode(&safe[offset..])), Vec::new()));
                break;
            }
            _ => (),
        }
    }
    events
}

/// Words in a scene's HTML, counting block boundaries as spaces. From
/// Kindling's `db/writing.rs`. Arnora Publish: footnote text
/// (`<arnora-note>`) isn't counted.
pub fn count_words(html: &str) -> usize {
    let mut text = String::new();
    let mut in_note = 0u32;
    for event in html_events(html) {
        match event {
            HtmlEvent::Start(tag) if tag == "arnora-note" => in_note += 1,
            HtmlEvent::End(tag) if tag == "arnora-note" => in_note = in_note.saturating_sub(1),
            HtmlEvent::Text(_) if in_note > 0 => {}
            HtmlEvent::Text(value) => text.push_str(&value),
            HtmlEvent::Start(tag) | HtmlEvent::End(tag) | HtmlEvent::Empty(tag)
                if matches!(
                    tag.as_str(),
                    "p" | "div"
                        | "br"
                        | "hr"
                        | "li"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "blockquote"
                        | "figcaption"
                        | "arnora-note"
                ) =>
            {
                text.push(' ');
            }
            _ => (),
        }
    }
    text.split_whitespace().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attributes_come_with_their_tags() {
        let events = html_events_with_attrs(
            "<img src=\"asset:1\" alt=\"A &amp; B &mdash; C\"/><p class=x>t</p>",
        );
        let (HtmlEvent::Empty(tag), attrs) = &events[0] else {
            panic!("expected an empty tag");
        };
        assert_eq!(tag, "img");
        assert_eq!(
            attrs,
            &vec![
                ("src".to_string(), "asset:1".to_string()),
                ("alt".to_string(), "A & B \u{2014} C".to_string())
            ]
        );
        assert!(matches!(&events[1], (HtmlEvent::Start(t), _) if t == "p"));
    }

    #[test]
    fn events_decode_entities_and_keep_text_after_bad_markup() {
        let events = html_events("<p>Tom &amp; Jerry&rsquo;s</p><p>broken <b");
        let text: String = events
            .iter()
            .filter_map(|e| match e {
                HtmlEvent::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect();
        assert!(text.contains("Tom & Jerry\u{2019}s"), "{text}");
        assert!(text.contains("broken"), "{text}");
    }

    #[test]
    fn counts_words_across_blocks() {
        assert_eq!(count_words("<p>one two</p><p>three</p>"), 3);
        assert_eq!(count_words("<p>one<br>two</p>"), 2);
        assert_eq!(count_words(""), 0);
        assert_eq!(
            count_words("<p>one<arnora-note>not counted</arnora-note> two</p>"),
            2
        );
    }
}
