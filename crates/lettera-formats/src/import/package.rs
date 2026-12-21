//! The zip package of a word-processor file (ODT, DOCX) and its XML parts, read as hostile input.
//!
//! What is unpacked is counted while it is read, not as the archive declares it. The XML is a flat
//! arena of nodes, so that neither reading it nor dropping it recurses; names are resolved to the URI of
//! their namespace. A part that is cut short or broken gives what could be read, and says so.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::rc::Rc;

use encoding_rs::Encoding;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use zip::result::ZipError;
use zip::ZipArchive;

use super::Error;

/// The bytes that one part can unpack to.
const MAX_PART: u64 = 128 << 20;
/// The bytes that all the parts that are read can unpack to.
const MAX_TOTAL: u64 = 256 << 20;
/// The elements and texts of the XML parts, which are in memory together.
const MAX_NODES: usize = 1_000_000;
/// The attributes of the XML parts.
const MAX_ATTRIBUTES: usize = 2_000_000;

pub(crate) struct Package<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    /// The place of each entry. `ZipArchive` goes through all of them for a name that is not there or that is
    /// in an old encoding.
    names: HashMap<Box<str>, usize>,
    unpacked: u64,
    room: Room,
}

pub(crate) enum Part {
    Missing,
    Encrypted,
    /// The bytes, and false if only a part of them could be read.
    Data(Vec<u8>, bool),
}

impl<'a> Package<'a> {
    pub(crate) fn open(bytes: &'a [u8]) -> Option<Package<'a>> {
        let zip = ZipArchive::new(Cursor::new(bytes)).ok()?;
        let names = zip.file_names().enumerate().filter_map(|(index, name)| Some((name.ok()?.into(), index))).collect();
        Some(Package { zip, names, unpacked: 0, room: Room::default() })
    }

    pub(crate) fn part(&mut self, name: &str) -> Part {
        let Some(&index) = self.names.get(name) else { return Part::Missing };
        let file = match self.zip.by_index(index) {
            Ok(file) => file,
            Err(ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED)) => return Part::Encrypted,
            Err(_) => return Part::Data(Vec::new(), false),
        };
        let allowed = MAX_PART.min(MAX_TOTAL - self.unpacked);
        let mut data = Vec::new();
        // One byte more than allowed tells that there was more. What is read before an error stays.
        let read = file.take(allowed + 1).read_to_end(&mut data);
        let whole = read.is_ok() && data.len() as u64 <= allowed;
        data.truncate(usize::try_from(allowed).unwrap_or(usize::MAX));
        self.unpacked += data.len() as u64;
        Part::Data(data, whole)
    }

    /// An XML part, and false if it is not whole. `None` if it is not there.
    pub(crate) fn xml(&mut self, name: &str) -> Result<Option<(Xml, bool)>, Error> {
        match self.part(name) {
            Part::Data(data, whole) => {
                let (xml, parsed) = parse_within(&data, &mut self.room);
                Ok(Some((xml, whole && parsed)))
            }
            Part::Missing => Ok(None),
            Part::Encrypted => Err(Error::Encrypted),
        }
    }
}

/// How much more XML can be read.
struct Room {
    nodes: usize,
    attributes: usize,
}

impl Default for Room {
    fn default() -> Room {
        Room { nodes: MAX_NODES, attributes: MAX_ATTRIBUTES }
    }
}

/// An XML document.
pub(crate) struct Xml {
    /// The first is a root that holds the document element.
    nodes: Vec<XmlNode>,
}

enum XmlNode {
    Element { ns: Rc<str>, local: Rc<str>, attrs: Vec<Attribute>, children: Vec<u32> },
    Text(String),
}

struct Attribute {
    ns: Rc<str>,
    local: Rc<str>,
    value: String,
}

/// An element of an [`Xml`].
#[derive(Clone, Copy)]
pub(crate) struct Element<'x> {
    xml: &'x Xml,
    id: u32,
}

pub(crate) enum Child<'x> {
    Element(Element<'x>),
    Text(&'x str),
}

impl Xml {
    pub(crate) fn root(&self) -> Element<'_> {
        Element { xml: self, id: 0 }
    }
}

impl<'x> Element<'x> {
    fn parts(self) -> Option<(&'x str, &'x str, &'x [Attribute], &'x [u32])> {
        match self.xml.nodes.get(self.id as usize)? {
            XmlNode::Element { ns, local, attrs, children } => Some((ns, local, attrs, children)),
            XmlNode::Text(_) => None,
        }
    }

    /// A number that tells the element from the others of its document.
    pub(crate) fn id(self) -> u32 {
        self.id
    }

    /// The URI of the namespace (empty if none).
    pub(crate) fn ns(self) -> &'x str {
        self.parts().map_or("", |p| p.0)
    }

    pub(crate) fn local(self) -> &'x str {
        self.parts().map_or("", |p| p.1)
    }

    pub(crate) fn is(self, ns: &str, local: &str) -> bool {
        self.local() == local && self.ns() == ns
    }

    pub(crate) fn attr(self, ns: &str, local: &str) -> Option<&'x str> {
        let attrs = self.parts()?.2;
        attrs.iter().find(|a| &*a.local == local && &*a.ns == ns).map(|a| a.value.as_str())
    }

    pub(crate) fn children(self) -> impl DoubleEndedIterator<Item = Child<'x>> {
        let ids = self.parts().map_or(&[][..], |p| p.3);
        let xml = self.xml;
        ids.iter().filter_map(move |&id| match xml.nodes.get(id as usize)? {
            XmlNode::Element { .. } => Some(Child::Element(Element { xml, id })),
            XmlNode::Text(t) => Some(Child::Text(t)),
        })
    }

    pub(crate) fn elements(self) -> impl DoubleEndedIterator<Item = Element<'x>> {
        self.children().filter_map(|c| match c {
            Child::Element(e) => Some(e),
            Child::Text(_) => None,
        })
    }

    pub(crate) fn find(self, ns: &str, local: &str) -> Option<Element<'x>> {
        self.elements().find(|e| e.is(ns, local))
    }

    /// The element and all those inside it, in the order of the document.
    pub(crate) fn descendants(self) -> impl Iterator<Item = Element<'x>> {
        let mut stack = vec![self];
        std::iter::from_fn(move || {
            let next = stack.pop()?;
            stack.extend(next.elements().rev());
            Some(next)
        })
    }

    /// All the text inside the element.
    pub(crate) fn text(self) -> String {
        let mut out = String::new();
        let mut stack: Vec<Child> = vec![Child::Element(self)];
        while let Some(child) = stack.pop() {
            match child {
                Child::Element(e) => stack.extend(e.children().rev()),
                Child::Text(t) => out.push_str(t),
            }
        }
        out
    }
}

/// The bytes of an XML part as text: UTF-8, or UTF-16 with its byte order mark. False if some of it was
/// not valid.
fn decode(bytes: &[u8]) -> (Cow<'_, str>, bool) {
    let (encoding, mark) = Encoding::for_bom(bytes).unwrap_or((encoding_rs::UTF_8, 0));
    let (text, broken) = encoding.decode_without_bom_handling(bytes.get(mark..).unwrap_or_default());
    (text, !broken)
}

/// The tree being built.
struct Builder<'r> {
    nodes: Vec<XmlNode>,
    /// The elements that are open, the root first, each with the namespace prefixes that it declares.
    open: Vec<(u32, Vec<Box<str>>)>,
    /// The namespaces that each prefix stands for, the innermost last. The default one is the empty prefix.
    namespaces: HashMap<Box<str>, Vec<Rc<str>>>,
    names: HashSet<Rc<str>>,
    room: &'r mut Room,
    whole: bool,
}

impl Builder<'_> {
    fn intern(&mut self, s: &str) -> Rc<str> {
        if let Some(known) = self.names.get(s) {
            return Rc::clone(known);
        }
        let new: Rc<str> = Rc::from(s);
        self.names.insert(Rc::clone(&new));
        new
    }

    fn resolve(&mut self, prefix: &str) -> Rc<str> {
        match self.namespaces.get(prefix).and_then(|v| v.last()) {
            Some(uri) => Rc::clone(uri),
            None if prefix == "xml" => self.intern("http://www.w3.org/XML/1998/namespace"),
            None => self.intern(""),
        }
    }

    fn add(&mut self, node: XmlNode) -> Option<u32> {
        self.room.nodes = self.room.nodes.checked_sub(1)?;
        let id = u32::try_from(self.nodes.len()).ok()?;
        self.nodes.push(node);
        if let Some(XmlNode::Element { children, .. }) =
            self.open.last().and_then(|(parent, _)| self.nodes.get_mut(*parent as usize))
        {
            children.push(id);
        }
        Some(id)
    }

    fn text(&mut self, text: &str) -> bool {
        // Joined to the text before it, if that is the last child of the open element.
        let last = self.open.last().and_then(|(parent, _)| match self.nodes.get(*parent as usize)? {
            XmlNode::Element { children, .. } => children.last().copied(),
            XmlNode::Text(_) => None,
        });
        if let Some(XmlNode::Text(t)) = last.and_then(|id| self.nodes.get_mut(id as usize)) {
            t.push_str(text);
            return true;
        }
        self.add(XmlNode::Text(text.to_owned())).is_some()
    }

    fn start(&mut self, tag: &BytesStart, empty: bool) -> bool {
        let mut raw: Vec<(String, String)> = Vec::new();
        // Without the check for repeated names, which compares each attribute with all the others.
        for attribute in tag.attributes().with_checks(false) {
            let Some(left) = self.room.attributes.checked_sub(1) else { return false };
            self.room.attributes = left;
            let Ok(attribute) = attribute else {
                self.whole = false;
                continue;
            };
            let Ok(key) = std::str::from_utf8(attribute.key.as_ref()) else { continue };
            let value = match attribute.normalized_value(XmlVersion::Implicit1_0) {
                Ok(v) => v.into_owned(),
                Err(_) => {
                    self.whole = false;
                    String::from_utf8_lossy(&attribute.value).into_owned()
                }
            };
            raw.push((key.to_owned(), value));
        }
        let mut declared = Vec::new();
        for (key, value) in &raw {
            let prefix = match key.strip_prefix("xmlns") {
                Some("") => "",
                Some(rest) => match rest.strip_prefix(':') {
                    Some(p) => p,
                    None => continue,
                },
                None => continue,
            };
            let uri = self.intern(value);
            self.namespaces.entry(prefix.into()).or_default().push(uri);
            declared.push(Box::<str>::from(prefix));
        }
        let mut attrs = Vec::with_capacity(raw.len());
        for (key, value) in raw {
            if key == "xmlns" || key.starts_with("xmlns:") {
                continue;
            }
            // An attribute without a prefix has no namespace.
            let (ns, local) = match key.split_once(':') {
                Some((prefix, local)) => (self.resolve(prefix), self.intern(local)),
                None => (self.intern(""), self.intern(&key)),
            };
            attrs.push(Attribute { ns, local, value });
        }
        let name = String::from_utf8_lossy(tag.name().as_ref()).into_owned();
        let (prefix, local) = name.split_once(':').unwrap_or(("", &name));
        let (ns, local) = (self.resolve(prefix), self.intern(local));
        let element = XmlNode::Element { ns, local, attrs, children: Vec::new() };
        let Some(id) = self.add(element) else { return false };
        self.open.push((id, declared));
        if empty {
            self.end();
        }
        true
    }

    fn end(&mut self) {
        // The root stays.
        if self.open.len() > 1 {
            for prefix in self.open.pop().map(|(_, d)| d).unwrap_or_default() {
                if let Some(uris) = self.namespaces.get_mut(&prefix) {
                    uris.pop();
                }
            }
        }
    }
}

/// Reads an XML part. False if it is not whole: broken, cut short, too large, or with entities of its own,
/// which are not expanded.
pub(crate) fn parse_xml(bytes: &[u8]) -> (Xml, bool) {
    parse_within(bytes, &mut Room::default())
}

fn parse_within(bytes: &[u8], room: &mut Room) -> (Xml, bool) {
    let (text, whole) = decode(bytes);
    let empty: Rc<str> = Rc::from("");
    let (ns, local) = (Rc::clone(&empty), Rc::clone(&empty));
    let root = XmlNode::Element { ns, local, attrs: Vec::new(), children: Vec::new() };
    let mut builder = Builder {
        nodes: vec![root],
        open: vec![(0, Vec::new())],
        namespaces: HashMap::new(),
        names: HashSet::from([empty]),
        room,
        whole,
    };
    let mut reader = Reader::from_str(&text);
    loop {
        let fits = match reader.read_event() {
            Ok(Event::Start(tag)) => builder.start(&tag, false),
            Ok(Event::Empty(tag)) => builder.start(&tag, true),
            Ok(Event::End(_)) => {
                builder.end();
                true
            }
            Ok(Event::Text(t)) => t.xml10_content().is_ok_and(|t| builder.text(&t)),
            Ok(Event::CData(t)) => t.xml10_content().is_ok_and(|t| builder.text(&t)),
            Ok(Event::GeneralRef(entity)) => {
                let found = match entity.resolve_char_ref() {
                    Ok(Some(c)) => Some(c),
                    Ok(None) => match entity.decode().as_deref() {
                        Ok("amp") => Some('&'),
                        Ok("lt") => Some('<'),
                        Ok("gt") => Some('>'),
                        Ok("quot") => Some('"'),
                        Ok("apos") => Some('\''),
                        _ => None,
                    },
                    Err(_) => None,
                };
                match found {
                    Some(c) => builder.text(c.encode_utf8(&mut [0; 4])),
                    None => {
                        builder.whole = false;
                        true
                    }
                }
            }
            Ok(Event::Eof) => break,
            Ok(Event::Comment(_) | Event::Decl(_) | Event::PI(_) | Event::DocType(_)) => true,
            Err(_) => false,
        };
        if !fits {
            builder.whole = false;
            break;
        }
    }
    // Elements that are still open at the end mean that the part is cut short.
    let whole = builder.whole && builder.open.len() == 1;
    (Xml { nodes: builder.nodes }, whole)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn names_are_resolved_to_their_namespace_where_they_are_declared() {
        let source = br#"<a:x xmlns:a="u" xmlns="d"><y a:k="1" k="2"/><a:z xmlns:a="v"/><a:w/>t&amp;&#65;</a:x>"#;
        let (xml, whole) = parse_xml(source);
        assert!(whole);
        let x = xml.root().elements().next().unwrap();
        assert!(x.is("u", "x"));
        let names: Vec<_> = x.elements().map(|e| (e.ns(), e.local())).collect();
        assert_eq!(names, [("d", "y"), ("v", "z"), ("u", "w")]);
        let y = x.elements().next().unwrap();
        assert_eq!((y.attr("u", "k"), y.attr("", "k")), (Some("1"), Some("2")));
        assert_eq!(x.text(), "t&A");
    }

    #[test]
    fn an_entry_with_its_name_in_the_old_encoding_is_found() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("cafX.png", zip::write::SimpleFileOptions::default()).unwrap();
        let mut bytes = zip.finish().unwrap().into_inner();
        // In the entry and in the directory; 0x82 is `é` in the code page 437.
        while let Some(at) = bytes.windows(8).position(|w| w == b"cafX.png") {
            bytes[at + 3] = 0x82;
        }
        let mut package = Package::open(&bytes).unwrap();
        assert!(matches!(package.part("caf\u{e9}.png"), Part::Data(_, true)));
        assert!(matches!(package.part("cafe.png"), Part::Missing));
    }

    #[test]
    fn broken_parts_give_what_could_be_read() {
        for source in ["<a><b>text", "<a><b>text</c></a>", "<a>text&unknown;</a>", "<a>text<"] {
            let (xml, whole) = parse_xml(source.as_bytes());
            assert!(!whole, "{source}");
            assert_eq!(xml.root().text(), "text", "{source}");
        }
    }

    #[test]
    fn utf16_with_its_mark_is_read() {
        let source: Vec<u8> = "\u{feff}<a>è</a>".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let (xml, whole) = parse_xml(&source);
        assert!(whole);
        assert_eq!(xml.root().text(), "è");
    }
}
