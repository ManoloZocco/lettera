//! Normalization of the zip packages (DOCX, ODT) of the golden corpus: a 1:1 port of
//! `scripts/golden/normalizza.ts`. The rules are the same, in the same order:
//!
//! 1. unpacks the zip and lists the entries in the order they appear (`_pacchetto.txt`);
//! 2. rewrites the XML parts (`.xml`, `.rels`) with one node per line, no indentation, and the
//!    attributes in alphabetical order (the `xmlns` declarations included);
//! 3. removes the whitespace between tags: the whitespace-only nodes that contain a newline,
//!    inside an element that has other elements as children;
//! 4. replaces with `[data]` the content of the elements in [`DATE_ELEMENTS`] and the value of
//!    the attributes in [`DATE_ATTRIBUTES`];
//! 5. renames the random identifiers of the relationships (`rId` and 21 characters) to
//!    `rId-casuale-N`, with N in the order they appear in the package;
//! 6. leaves everything else as it is, binary files included.
//!
//! The TS works on the jsdom DOM; here the XML is read with quick-xml and a minimal tree is
//! built with the same rules (text and CDATA are text nodes, entity references are resolved,
//! line endings are normalized). The comparison with the expected output is byte for byte.

use std::collections::HashMap;
use std::fmt;
use std::io::{Cursor, Read};

use quick_xml::events::Event;
use quick_xml::Reader;

/// Elements whose content is a time or a date, different at every export.
pub const DATE_ELEMENTS: [&str; 7] = [
    "dc:date",
    "dcterms:created",
    "dcterms:modified",
    "cp:lastPrinted",
    "meta:creation-date",
    "meta:date",
    "meta:print-date",
];

/// Attributes that contain a date.
pub const DATE_ATTRIBUTES: [&str; 1] = ["w:date"];

pub const DATE_PLACEHOLDER: &str = "[data]";

/// Name of the file that lists the entries of the zip.
pub const PACKAGE_FILE: &str = "_pacchetto.txt";

/// What can go wrong when reading a package.
#[derive(Debug)]
pub enum Error {
    /// The zip cannot be read.
    Zip(String),
    /// An XML part is not well formed (or is not UTF-8).
    Xml(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Zip(m) => write!(f, "invalid zip: {m}"),
            Error::Xml(m) => write!(f, "malformed XML: {m}"),
        }
    }
}

impl std::error::Error for Error {}

/// An entry of the normalized package: path with `/` and content in bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub content: Vec<u8>,
}

/// The names that replace the random identifiers, in the order they appear.
/// It must be shared among the parts of the same package: a link is declared in one file
/// (`.rels`) and used in another.
#[derive(Debug, Default)]
pub struct RenamedIds(HashMap<String, String>);

impl RenamedIds {
    pub fn new() -> Self {
        Self::default()
    }

    fn name_for(&mut self, id: &str) -> String {
        let next = self.0.len() + 1;
        self.0
            .entry(id.to_owned())
            .or_insert_with(|| format!("rId-casuale-{next}"))
            .clone()
    }
}

/// A randomly generated relationship identifier: `rId` and 21 characters (nanoid).
pub fn is_random_id(value: &str) -> bool {
    match value.strip_prefix("rId") {
        Some(rest) => {
            rest.len() == 21
                && rest
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        }
        None => false,
    }
}

#[derive(Debug)]
enum Node {
    Element(Element),
    /// Plain text or CDATA.
    Text(String),
    Comment(String),
    /// Processing instruction inside the element: it counts as a child, but is not written.
    Instruction,
}

#[derive(Debug)]
struct Element {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<Node>,
}

fn xml_error(m: impl fmt::Display) -> Error {
    Error::Xml(m.to_string())
}

/// The whitespace of `\s` in JavaScript (not that of `char::is_whitespace`: U+0085 and U+FEFF
/// differ).
fn js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n'
            | '\u{000B}'
            | '\u{000C}'
            | '\r'
            | ' '
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

fn reference(name: &str) -> Result<char, Error> {
    if let Some(num) = name.strip_prefix('#') {
        let code_point = match num.strip_prefix('x') {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => num.parse::<u32>(),
        }
        .map_err(|_| xml_error(format!("character reference &{name};")))?;
        return char::from_u32(code_point)
            .ok_or_else(|| xml_error(format!("invalid character &{name};")));
    }
    match name {
        "lt" => Ok('<'),
        "gt" => Ok('>'),
        "amp" => Ok('&'),
        "apos" => Ok('\''),
        "quot" => Ok('"'),
        other => Err(xml_error(format!("unknown entity &{other};"))),
    }
}

/// `\r\n` and `\r` become `\n`, as an XML parser does.
fn line_ending(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn read_name(bytes: &[u8]) -> Result<String, Error> {
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(xml_error)
}

fn open_element(e: &quick_xml::events::BytesStart<'_>) -> Result<Element, Error> {
    let mut attributes = Vec::new();
    for a in e.attributes() {
        let a = a.map_err(xml_error)?;
        let value = a
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(xml_error)?;
        attributes.push((read_name(a.key.as_ref())?, value.into_owned()));
    }
    Ok(Element {
        name: read_name(e.name().as_ref())?,
        attributes,
        children: Vec::new(),
    })
}

/// Adds text to the last text node of the parent, if it really is the last child
/// (text, entity references and more text form a single node, as in the DOM).
fn add_text(parent: &mut Element, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(Node::Text(existing)) = parent.children.last_mut() {
        existing.push_str(text);
    } else {
        parent.children.push(Node::Text(text.to_owned()));
    }
}

fn read_tree(xml: &str) -> Result<Element, Error> {
    let mut reader = Reader::from_str(xml);
    // Stack of the open elements: the last one is the one being written to.
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;
    // After a CDATA the text that follows is a new node (in the DOM they are distinct nodes).
    let mut after_cdata = false;

    loop {
        match reader.read_event().map_err(xml_error)? {
            Event::Start(e) => stack.push(open_element(&e)?),
            Event::Empty(e) => {
                close(open_element(&e)?, &mut stack, &mut root)?;
            }
            Event::End(_) => {
                let finished = stack
                    .pop()
                    .ok_or_else(|| xml_error("closing tag without an opening tag"))?;
                close(finished, &mut stack, &mut root)?;
            }
            Event::Text(t) => {
                if let Some(parent) = stack.last_mut() {
                    let text = t.xml10_content().map_err(xml_error)?;
                    if after_cdata {
                        parent.children.push(Node::Text(String::new()));
                        after_cdata = false;
                    }
                    add_text(parent, &text);
                }
            }
            Event::GeneralRef(r) => {
                if let Some(parent) = stack.last_mut() {
                    let name = r.decode().map_err(xml_error)?;
                    let c = reference(&name)?;
                    if after_cdata {
                        parent.children.push(Node::Text(String::new()));
                        after_cdata = false;
                    }
                    add_text(parent, c.encode_utf8(&mut [0; 4]));
                }
            }
            Event::CData(c) => {
                if let Some(parent) = stack.last_mut() {
                    let text = c.xml10_content().map_err(xml_error)?;
                    if !text.is_empty() {
                        parent.children.push(Node::Text(text.into_owned()));
                        after_cdata = true;
                    }
                }
            }
            Event::Comment(c) => {
                if let Some(parent) = stack.last_mut() {
                    let text = c.xml10_content().map_err(xml_error)?;
                    parent.children.push(Node::Comment(line_ending(&text)));
                    after_cdata = false;
                }
            }
            Event::PI(_) => {
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(Node::Instruction);
                    after_cdata = false;
                }
            }
            Event::Decl(_) | Event::DocType(_) => {}
            Event::Eof => break,
        }
    }
    if !stack.is_empty() {
        return Err(xml_error("unclosed element"));
    }
    root.ok_or_else(|| xml_error("document without a root element"))
}

fn close(
    finished: Element,
    stack: &mut [Element],
    root: &mut Option<Element>,
) -> Result<(), Error> {
    match stack.last_mut() {
        Some(parent) => parent.children.push(Node::Element(finished)),
        None if root.is_none() => *root = Some(finished),
        None => return Err(xml_error("more than one root element")),
    }
    Ok(())
}

fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            '\n' => out.push_str("&#10;"),
            other => out.push(other),
        }
    }
    out
}

fn escape_attribute(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in escape_text(value).chars() {
        match c {
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#9;"),
            other => out.push(other),
        }
    }
    out
}

/// The children that get written: without the whitespace nodes containing a newline, if the
/// element has other elements.
fn child_nodes(element: &Element) -> Vec<&Node> {
    let has_elements = element
        .children
        .iter()
        .any(|n| matches!(n, Node::Element(_)));
    element
        .children
        .iter()
        .filter(|n| match n {
            Node::Text(t) => {
                !(has_elements
                    && t.chars().all(js_space)
                    && t.chars().any(|c| c == '\r' || c == '\n'))
            }
            _ => true,
        })
        .collect()
}

/// String comparison as in JavaScript: by UTF-16 code unit.
fn js_order(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

fn attribute_value(name: &str, value: &str, ids: &mut RenamedIds) -> String {
    if DATE_ATTRIBUTES.contains(&name) {
        return DATE_PLACEHOLDER.to_owned();
    }
    if !is_random_id(value) {
        return value.to_owned();
    }
    ids.name_for(value)
}

fn sorted_attributes(element: &Element, ids: &mut RenamedIds) -> String {
    let mut attributes: Vec<&(String, String)> = element.attributes.iter().collect();
    // `sort_by` is stable, like `Array.prototype.sort`.
    attributes.sort_by(|a, b| js_order(&a.0, &b.0));
    let mut out = String::new();
    for (name, value) in attributes {
        let value = attribute_value(name, value, ids);
        out.push_str(&format!(" {name}=\"{}\"", escape_attribute(&value)));
    }
    out
}

fn write_element(element: &Element, lines: &mut Vec<String>, ids: &mut RenamedIds) {
    let name = element.name.as_str();
    let opening = format!("<{name}{}", sorted_attributes(element, ids));
    let children = child_nodes(element);

    if children.is_empty() {
        lines.push(format!("{opening}/>"));
        return;
    }
    if children.iter().all(|n| matches!(n, Node::Text(_))) {
        let text = if DATE_ELEMENTS.contains(&name) {
            DATE_PLACEHOLDER.to_owned()
        } else {
            children
                .iter()
                .filter_map(|n| match n {
                    Node::Text(t) => Some(t.as_str()),
                    _ => None,
                })
                .collect::<String>()
        };
        lines.push(format!("{opening}>{}</{name}>", escape_text(&text)));
        return;
    }
    lines.push(format!("{opening}>"));
    for child in children {
        match child {
            Node::Element(e) => write_element(e, lines, ids),
            Node::Text(t) => lines.push(escape_text(t)),
            Node::Comment(c) => lines.push(format!("<!--{}-->", escape_text(c))),
            Node::Instruction => {}
        }
    }
    lines.push(format!("</{name}>"));
}

/// Rewrites an XML document in the canonical form described above. `ids` must be shared among
/// the parts of the same package.
pub fn normalize_xml(xml: &str, ids: &mut RenamedIds) -> Result<String, Error> {
    let xml = xml.strip_prefix('\u{FEFF}').unwrap_or(xml);
    let root = read_tree(xml)?;
    let mut lines = Vec::new();
    write_element(&root, &mut lines, ids);
    Ok(lines.join("\n") + "\n")
}

const XML_EXTENSIONS: [&str; 2] = [".xml", ".rels"];

/// Unpacks a zip package and returns its normalized entries, with `_pacchetto.txt` at the end.
pub fn normalize_package(zip_bytes: &[u8]) -> Result<Vec<Entry>, Error> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(zip_bytes)).map_err(|e| Error::Zip(e.to_string()))?;
    let mut entries = Vec::new();
    let mut listing = Vec::new();
    let mut ids = RenamedIds::new();
    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|e| Error::Zip(e.to_string()))?;
        let path = file
            .name()
            .map_err(|e| Error::Zip(e.to_string()))?
            .into_owned();
        listing.push(path.clone());
        if file.is_dir() {
            continue;
        }
        let mut data = Vec::new();
        file.read_to_end(&mut data)
            .map_err(|e| Error::Zip(format!("{path}: {e}")))?;
        let content = if XML_EXTENSIONS.iter().any(|e| path.ends_with(e)) {
            let text = std::str::from_utf8(&data)
                .map_err(|e| Error::Xml(format!("{path}: {e}")))?;
            normalize_xml(text, &mut ids)
                .map_err(|e| Error::Xml(format!("{path}: {e}")))?
                .into_bytes()
        } else {
            data
        };
        entries.push(Entry { path, content });
    }
    entries.push(Entry {
        path: PACKAGE_FILE.to_owned(),
        content: (listing.join("\n") + "\n").into_bytes(),
    });
    Ok(entries)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn norm(xml: &str) -> String {
        normalize_xml(xml, &mut RenamedIds::new()).unwrap()
    }

    // The cases follow `scripts/golden/normalizza.test.ts`.

    #[test]
    fn sorts_attributes_one_per_line_including_xmlns_declarations() {
        let xml = r#"<?xml version="1.0"?><a:r xmlns:b="B" z="1" xmlns:a="A" b:y="2"><a:t>ciao</a:t><a:br/></a:r>"#;
        assert_eq!(
            norm(xml),
            "<a:r b:y=\"2\" xmlns:a=\"A\" xmlns:b=\"B\" z=\"1\">\n<a:t>ciao</a:t>\n<a:br/>\n</a:r>\n"
        );
    }

    #[test]
    fn strips_whitespace_between_tags_but_not_mixed_text() {
        let xml = "<p>\n  <s> </s>\n  <s>a</s> <s>b</s>\n</p>";
        assert_eq!(norm(xml), "<p>\n<s> </s>\n<s>a</s>\n \n<s>b</s>\n</p>\n");
    }

    #[test]
    fn writes_newlines_and_references_as_references() {
        assert_eq!(norm("<t>a\nb &amp; c &lt; d</t>"), "<t>a&#10;b &amp; c &lt; d</t>\n");
        assert_eq!(norm("<t>a&#13;b&#x41;</t>"), "<t>a&#13;bA</t>\n");
    }

    #[test]
    fn document_line_endings_are_normalized() {
        assert_eq!(norm("<t>a\r\nb\rc</t>"), "<t>a&#10;b&#10;c</t>\n");
    }

    #[test]
    fn attributes_lose_literal_tabs_and_newlines() {
        assert_eq!(norm("<t a=\"x\ty\nz\"/>"), "<t a=\"x y z\"/>\n");
        assert_eq!(norm("<t a=\"x&#9;y&#10;z\"/>"), "<t a=\"x&#9;y&#10;z\"/>\n");
    }

    #[test]
    fn replaces_dates_and_only_dates() {
        let xml = r#"<m xmlns:dc="D" xmlns:dcterms="T" xmlns:w="W"><dcterms:created>2026-12-14T10:00:00Z</dcterms:created><dc:title>2026</dc:title><w:ins w:author="x" w:date="2026-01-01"/></m>"#;
        assert_eq!(
            norm(xml),
            "<m xmlns:dc=\"D\" xmlns:dcterms=\"T\" xmlns:w=\"W\">\n<dcterms:created>[data]</dcterms:created>\n<dc:title>2026</dc:title>\n<w:ins w:author=\"x\" w:date=\"[data]\"/>\n</m>\n"
        );
    }

    #[test]
    fn renames_random_ids_in_order_of_appearance_equal_across_parts() {
        let mut ids = RenamedIds::new();
        let a = "rIdxv2fnnj8bd1mcg9ji2qkv";
        let b = "rIdjewycwi3rurdf9-vzw3qb";
        let rels = normalize_xml(
            &format!(r#"<R><Relationship Id="rId6"/><Relationship Id="{a}"/><Relationship Id="{b}"/></R>"#),
            &mut ids,
        )
        .unwrap();
        let body = normalize_xml(
            &format!(r#"<d><h r:id="{b}" xmlns:r="R"/><h r:id="{a}" xmlns:r="R"/><h r:id="rId9" xmlns:r="R"/></d>"#),
            &mut ids,
        )
        .unwrap();
        assert_eq!(
            rels,
            "<R>\n<Relationship Id=\"rId6\"/>\n<Relationship Id=\"rId-casuale-1\"/>\n<Relationship Id=\"rId-casuale-2\"/>\n</R>\n"
        );
        assert_eq!(
            body,
            "<d>\n<h r:id=\"rId-casuale-2\" xmlns:r=\"R\"/>\n<h r:id=\"rId-casuale-1\" xmlns:r=\"R\"/>\n<h r:id=\"rId9\" xmlns:r=\"R\"/>\n</d>\n"
        );
    }

    #[test]
    fn cdata_and_comments_as_in_the_dom() {
        assert_eq!(norm("<t><![CDATA[a<b]]></t>"), "<t>a&lt;b</t>\n");
        assert_eq!(norm("<t>x<!--c-->y</t>"), "<t>\nx\n<!--c-->\ny\n</t>\n");
    }

    #[test]
    fn rejects_malformed_xml() {
        assert!(normalize_xml("<a><b></a>", &mut RenamedIds::new()).is_err());
    }

    #[test]
    fn random_id_recognition() {
        assert!(is_random_id("rIdxv2fnnj8bd1mcg9ji2qkv"));
        assert!(!is_random_id("rId6"));
        assert!(!is_random_id("rIdxv2fnnj8bd1mcg9ji2qkv1"));
    }
}
