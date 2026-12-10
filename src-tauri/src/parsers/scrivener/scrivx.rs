//! The `.scrivx` binder index of a Scrivener 3 project: the tree of folders and
//! text documents, with each item's title and "Include in Compile" setting.
//!
//! Ported from Kindling's Scrivener importer (`parsers/scrivener.rs`, MIT); see
//! NOTICE.md.

use quick_xml::escape::unescape;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use super::ScrivenerError;

/// A node in the Scrivener binder tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinderItem {
    pub uuid: String,
    /// `DraftFolder`, `Folder`, `Text`, `ResearchFolder`, `TrashFolder`, ...
    pub item_type: String,
    pub title: String,
    /// The item's "Include in Compile" tag: `Some(true)` for `Yes`,
    /// `Some(false)` for any other value, `None` when the item has no tag.
    pub include_in_compile: Option<bool>,
    pub children: Vec<BinderItem>,
}

/// Parse a `.scrivx` XML string into its binder tree.
pub fn parse_scrivx(xml: &str) -> Result<Vec<BinderItem>, ScrivenerError> {
    // Text is not trimmed here: an entity splits the text around it into separate events,
    // and trimming each one would join "Rock &amp; Roll" into "RockRoll".
    let mut reader = Reader::from_str(xml);
    let mut binder = Vec::new();
    let mut in_binder = false;
    loop {
        match reader.read_event()? {
            Event::Start(ref e) => match e.name().as_ref() {
                b"Binder" => in_binder = true,
                b"BinderItem" if in_binder => binder.push(parse_binder_item(&mut reader, e)?),
                _ => {}
            },
            Event::End(ref e) if e.name().as_ref() == b"Binder" => in_binder = false,
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(binder)
}

fn parse_binder_item(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart,
) -> Result<BinderItem, ScrivenerError> {
    let mut item = BinderItem {
        uuid: String::new(),
        item_type: String::new(),
        title: String::new(),
        include_in_compile: None,
        children: Vec::new(),
    };
    for attr in start.attributes().flatten() {
        match attr.key.as_ref() {
            b"UUID" | b"ID" => item.uuid = String::from_utf8_lossy(&attr.value).to_string(),
            b"Type" => item.item_type = String::from_utf8_lossy(&attr.value).to_string(),
            _ => {}
        }
    }

    let mut current = String::new();
    let mut compile_buf = String::new();
    let push_text =
        |current: &str, text: &str, item: &mut BinderItem, buf: &mut String| match current {
            "Title" => item.title.push_str(text),
            "IncludeInCompile" => buf.push_str(text),
            _ => {}
        };
    loop {
        match reader.read_event()? {
            Event::Start(ref e) => {
                if e.name().as_ref() == b"BinderItem" {
                    item.children.push(parse_binder_item(reader, e)?);
                } else {
                    current = String::from_utf8_lossy(e.name().as_ref()).to_string();
                }
            }
            Event::Text(ref e) => {
                let raw = String::from_utf8_lossy(e);
                let text = unescape(&raw)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|_| raw.to_string());
                push_text(&current, &text, &mut item, &mut compile_buf);
            }
            // `&amp;`, `&#233;` and the like arrive as their own events between text.
            Event::GeneralRef(ref e) => {
                let entity = format!("&{};", String::from_utf8_lossy(e));
                let text = unescape(&entity).map(|c| c.to_string()).unwrap_or(entity);
                push_text(&current, &text, &mut item, &mut compile_buf);
            }
            Event::End(ref e) => {
                match e.name().as_ref() {
                    b"BinderItem" => break,
                    b"Title" => item.title = item.title.trim().to_string(),
                    b"IncludeInCompile" => {
                        item.include_in_compile = Some(compile_buf.trim() == "Yes");
                        compile_buf.clear();
                    }
                    _ => {}
                }
                current.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(item)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binder_titles_keep_entities_and_the_spaces_around_them() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<ScrivenerProject Identifier="ABC-123" Version="2.0">
  <Binder>
    <BinderItem UUID="SC-1" Type="Text" Created="2024-01-01" Modified="2024-01-01">
      <Title>Rock &amp; Roll &#233;</Title>
      <MetaData><IncludeInCompile>Yes</IncludeInCompile></MetaData>
    </BinderItem>
    <BinderItem UUID="SC-2" Type="Text" Created="2024-01-01" Modified="2024-01-01">
      <Title>
        Plain title
      </Title>
    </BinderItem>
  </Binder>
</ScrivenerProject>"#;

        let binder = parse_scrivx(xml).unwrap();
        assert_eq!(binder[0].title, "Rock & Roll \u{e9}");
        assert_eq!(binder[0].include_in_compile, Some(true));
        assert_eq!(binder[1].title, "Plain title");
        assert_eq!(binder[1].include_in_compile, None);
    }

    #[test]
    fn nested_binder_items_form_a_tree() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<ScrivenerProject Identifier="ABC-123" Version="2.0">
  <Binder>
    <BinderItem UUID="DRAFT-1" Type="DraftFolder">
      <Title>Draft</Title>
      <Children>
        <BinderItem UUID="CH-1" Type="Folder">
          <Title>Chapter 1</Title>
          <MetaData><IncludeInCompile>No</IncludeInCompile></MetaData>
          <Children>
            <BinderItem UUID="SC-1" Type="Text">
              <Title>Scene 1</Title>
            </BinderItem>
          </Children>
        </BinderItem>
      </Children>
    </BinderItem>
    <BinderItem UUID="RES" Type="ResearchFolder"><Title>Research</Title></BinderItem>
  </Binder>
  <Collections><BinderItem UUID="X" Type="Text"><Title>Not in the binder</Title></BinderItem></Collections>
</ScrivenerProject>"#;

        let binder = parse_scrivx(xml).unwrap();
        assert_eq!(binder.len(), 2);
        assert_eq!(binder[0].item_type, "DraftFolder");
        let chapter = &binder[0].children[0];
        assert_eq!(chapter.title, "Chapter 1");
        assert_eq!(chapter.include_in_compile, Some(false));
        assert_eq!(chapter.children[0].uuid, "SC-1");
        assert_eq!(binder[1].item_type, "ResearchFolder");
    }

    #[test]
    fn malformed_xml_is_an_error() {
        assert!(parse_scrivx("<ScrivenerProject><Binder><BinderItem></Binder>").is_err());
    }
}
