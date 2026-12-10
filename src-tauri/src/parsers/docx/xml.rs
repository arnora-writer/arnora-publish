//! A small element tree for the WordprocessingML parts the `.docx` importer
//! reads. Names and attribute keys keep only their local part (`w:p` → `p`,
//! `w:val` → `val`), because Word, LibreOffice and Google Docs all bind the
//! same namespaces to the same prefixes but nothing requires them to.
use quick_xml::escape::unescape;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Child>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Child {
    El(Node),
    Text(String),
}

fn local(name: &[u8]) -> String {
    let name = String::from_utf8_lossy(name);
    match name.rsplit_once(':') {
        Some((_, local)) => local.to_string(),
        None => name.into_owned(),
    }
}

fn start_node(e: &BytesStart<'_>) -> Node {
    let attrs = e
        .attributes()
        .flatten()
        .map(|a| {
            let raw = String::from_utf8_lossy(&a.value).into_owned();
            let value = unescape(&raw).map(|v| v.into_owned()).unwrap_or(raw);
            (local(a.key.as_ref()), value)
        })
        .collect();
    Node {
        name: local(e.name().as_ref()),
        attrs,
        children: Vec::new(),
    }
}

impl Node {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn elements(&self) -> impl Iterator<Item = &Node> {
        self.children.iter().filter_map(|c| match c {
            Child::El(n) => Some(n),
            Child::Text(_) => None,
        })
    }

    pub fn child(&self, name: &str) -> Option<&Node> {
        self.elements().find(|n| n.name == name)
    }

    /// The first descendant (depth first) with this name, including `self`.
    pub fn find(&self, name: &str) -> Option<&Node> {
        if self.name == name {
            return Some(self);
        }
        self.elements().find_map(|n| n.find(name))
    }

    /// `w:val` of the named child, e.g. `pStyle` → `Heading1`.
    pub fn child_val(&self, name: &str) -> Option<&str> {
        self.child(name).and_then(|n| n.attr("val"))
    }

    /// All the text directly and indirectly inside this element.
    pub fn text(&self) -> String {
        let mut out = String::new();
        self.collect_text(&mut out);
        out
    }

    fn collect_text(&self, out: &mut String) {
        for child in &self.children {
            match child {
                Child::Text(t) => out.push_str(t),
                Child::El(n) => n.collect_text(out),
            }
        }
    }
}

/// Parse a whole XML part into its root element. Malformed trailing markup
/// ends the parse; whatever was read so far is kept, so a slightly damaged
/// file still imports.
pub(crate) fn parse(xml: &str) -> Node {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().check_end_names = false;
    let mut stack: Vec<Node> = vec![Node::default()];
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => stack.push(start_node(&e)),
            Ok(Event::Empty(e)) => {
                let node = start_node(&e);
                push_child(&mut stack, Child::El(node));
            }
            Ok(Event::End(_)) => {
                if stack.len() > 1 {
                    let node = stack.pop().expect("checked length");
                    push_child(&mut stack, Child::El(node));
                }
            }
            Ok(Event::Text(e)) => {
                let raw = String::from_utf8_lossy(&e).into_owned();
                let text = unescape(&raw).map(|t| t.into_owned()).unwrap_or(raw);
                push_child(&mut stack, Child::Text(text));
            }
            Ok(Event::CData(e)) => {
                let text = String::from_utf8_lossy(&e).into_owned();
                push_child(&mut stack, Child::Text(text));
            }
            Ok(Event::GeneralRef(e)) => {
                let entity = format!("&{};", String::from_utf8_lossy(&e));
                let text = unescape(&entity).map(|t| t.into_owned()).unwrap_or(entity);
                push_child(&mut stack, Child::Text(text));
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }
    while stack.len() > 1 {
        let node = stack.pop().expect("checked length");
        push_child(&mut stack, Child::El(node));
    }
    let root = stack.pop().unwrap_or_default();
    root.children
        .into_iter()
        .find_map(|c| match c {
            Child::El(n) => Some(n),
            Child::Text(_) => None,
        })
        .unwrap_or_default()
}

fn push_child(stack: &mut [Node], child: Child) {
    if let Some(top) = stack.last_mut() {
        top.children.push(child);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_local_names_attributes_and_text() {
        let root = parse(
            r#"<?xml version="1.0"?><w:document xmlns:w="x"><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t xml:space="preserve">Tom &amp; Jerry &#8217;s </w:t></w:r></w:p></w:body></w:document>"#,
        );
        assert_eq!(root.name, "document");
        let p = root.find("p").unwrap();
        assert_eq!(
            p.child("pPr").unwrap().child_val("pStyle"),
            Some("Heading1")
        );
        assert_eq!(p.text(), "Tom & Jerry \u{2019}s ");
        assert_eq!(p.find("t").unwrap().attr("space"), Some("preserve"));
        assert!(root.find("missing").is_none());
    }

    #[test]
    fn tolerates_cdata_bad_entities_and_truncation() {
        let root = parse("<a><b><![CDATA[x<y]]>&bogus;</b><c>unclosed");
        assert_eq!(root.name, "a");
        assert_eq!(root.child("b").unwrap().text(), "x<y&bogus;");
        assert_eq!(root.child("c").unwrap().text(), "unclosed");
        assert_eq!(parse(""), Node::default());
        assert_eq!(parse("<a/>").name, "a");
        // Malformed markup ends the parse.
        assert_eq!(parse("<a><b>x</b></c>").child("b").unwrap().text(), "x");
    }
}
