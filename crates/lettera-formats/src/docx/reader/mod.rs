//! From DOCX to the document.
//!
//! The body of the main part is walked once: its paragraphs go to the shared [`Flow`], with what their styles
//! (`styles`) and their list (`numbering`) say. Headings come from the outline level or the name of the style,
//! never from how the text looks. Comments, what a tracked change has deleted, hidden text, the instructions
//! of the fields, headers and footers are left out.
//!
//! It follows the DOCX reader of `anydoc` 0.2.5 (<https://github.com/firecrawl/anydoc>, MIT license, see
//! `THIRD-PARTY-LICENSES.md`), rewritten to build the nodes of the Lettera schema directly and to read
//! hostile files with a bounded stack.

mod names;
mod numbering;
mod rels;
mod styles;
mod symbols;
mod table;
mod text;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use lettera_model::Node;

use self::names::{attr, branch, child, child_val, is_word, ns, Ns};
use self::numbering::Numbering;
use self::rels::{resolve, Relationships};
use self::styles::{alignment, outline_level, Delta, Styles, MAX_BOUND_NAME};
use self::text::{unclosed_fields, Content, Field};
use crate::import::flow::{Flow, Kind, ListKey, Paragraph};
use crate::import::inline::{inlines_are_empty, Inline};
use crate::import::numbering::{Counters, ListSource, MarkerKind, LIST_LEVELS};
use crate::import::package::{Element, Package, Xml};
use crate::import::{Error, Import, Imported};

/// How many elements inside one another the reader follows. Past that the text is still read, with no
/// structure and no formatting. The document that comes out is not much deeper than this, which what walks
/// it and drops it by recursion can take.
const MAX_DEPTH: usize = 500;

/// The parts that have relationships of their own.
const BODY: usize = 0;
const FOOTNOTES: usize = 1;
const ENDNOTES: usize = 2;

#[derive(Default)]
struct Context {
    name: String,
    relationships: Relationships,
}

/// Reads a DOCX file.
///
/// The pictures come back with the document: they are named `img001.png`, `img002.jpeg`, ... and the
/// document refers to them as `<assets_dir>/<name>`; writing them is for the caller.
pub fn read(bytes: &[u8], assets_dir: &str) -> Result<Imported, Error> {
    // A container of the old Office: an old `.doc`, or a `.docx` with a password, which is put in one.
    if bytes.starts_with(b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1") {
        let name: Vec<u8> = "EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let encrypted = bytes.windows(name.len()).any(|w| w == name);
        return Err(if encrypted { Error::Encrypted } else { Error::WrongFormat("DOCX") });
    }
    let Some(mut package) = Package::open(bytes) else {
        // A package that is cut short has no directory at its end: nothing of it can be read.
        let ours = bytes.starts_with(b"PK") && bytes.windows(17).any(|w| w == b"word/document.xml");
        return Err(if ours { Error::Damaged("DOCX") } else { Error::WrongFormat("DOCX") });
    };
    let (root, root_whole) = Relationships::of(&mut package, "")?;
    let main = root.part_of_kind("", "officeDocument").unwrap_or_else(|| "word/document.xml".to_owned());
    let (document, document_whole) = package.xml(&main)?.ok_or(Error::WrongFormat("DOCX"))?;
    let unreadable = if document_whole { Error::WrongFormat("DOCX") } else { Error::Damaged("DOCX") };
    let Some(element) = document.root().elements().find(|&e| is_word(e, "document")) else { return Err(unreadable) };
    // There is one body; a file that has more, which only a faulty producer writes, is read whole.
    let bodies: Vec<Element> = element.elements().filter(|&e| is_word(e, "body")).collect();
    if bodies.is_empty() {
        return Err(unreadable);
    }

    let mut import = Import::new(assets_dir);
    let (relationships, whole) = Relationships::of(&mut package, &main)?;
    import.losses.damaged = !(root_whole && document_whole && whole);
    // The other parts are optional: without them the text is still there.
    let mut optional = |kind: &str| -> Result<(String, Option<Xml>), Error> {
        let file = format!("{kind}.xml");
        let name = relationships.part_of_kind(&main, kind).or_else(|| resolve(&main, &file)).unwrap_or(file);
        let xml = package.xml(&name)?;
        import.losses.damaged |= xml.as_ref().is_some_and(|(_, whole)| !whole);
        Ok((name, xml.map(|(xml, _)| xml)))
    };
    let (_, styles_xml) = optional("styles")?;
    let (_, numbering_xml) = optional("numbering")?;
    let (footnotes_name, footnotes_xml) = optional("footnotes")?;
    let (endnotes_name, endnotes_xml) = optional("endnotes")?;

    let mut styles = Styles::default();
    if let Some(root) = styles_xml.as_ref().and_then(|x| x.root().elements().next()) {
        styles.collect(root);
    }
    let mut numbering = Numbering::default();
    if let Some(root) = numbering_xml.as_ref().and_then(|x| x.root().elements().next()) {
        numbering.collect(root);
    }

    let mut parts = [Context { name: main, relationships }, Context::default(), Context::default()];
    let mut notes = HashMap::new();
    let mut ignored = HashSet::new();
    unclosed_fields(element, BODY, &mut ignored);
    for (part, name, xml, local) in [
        (FOOTNOTES, footnotes_name, &footnotes_xml, "footnote"),
        (ENDNOTES, endnotes_name, &endnotes_xml, "endnote"),
    ] {
        let Some(root) = xml.as_ref().and_then(|x| x.root().elements().next()) else { continue };
        let (relationships, whole) = Relationships::of(&mut package, &name)?;
        import.losses.damaged |= !whole;
        parts[part] = Context { name, relationships };
        for note in root.elements().filter(|&e| is_word(e, local)) {
            // The lines above the notes are written as notes too.
            if matches!(attr(note, "type"), Some("separator" | "continuationSeparator" | "continuationNotice")) {
                continue;
            }
            if let Some(id) = attr(note, "id") {
                notes.insert((part, id), note);
            }
        }
        unclosed_fields(root, part, &mut ignored);
    }

    let mut walker = Walker {
        styles,
        numbering,
        package,
        import,
        parts,
        part: BODY,
        notes,
        cited: HashMap::new(),
        counters: Counters::default(),
        started: HashSet::new(),
        fields: Vec::new(),
        instructions: 0,
        ignored,
        links: HashMap::new(),
        pictures: HashMap::new(),
        files: HashMap::new(),
        depth: 0,
        filled: 0,
    };
    let mut sink = Sink::default();
    bodies.into_iter().for_each(|body| walker.blocks(body, &mut sink));
    walker.flush(&mut sink);
    walker.import.finish(sink.flow.into_blocks())
}

struct Walker<'x, 'a> {
    styles: Styles<'x>,
    numbering: Numbering<'x>,
    package: Package<'a>,
    import: Import,
    parts: [Context; 3],
    /// The part being walked, whose relationships count: past `BODY`, the reader is in a note.
    part: usize,
    /// The notes of the file, by part and identifier.
    notes: HashMap<(usize, &'x str), Element<'x>>,
    /// The number of each note already cited, `None` for one with nothing in it.
    cited: HashMap<(usize, &'x str), Option<usize>>,
    counters: Counters,
    /// The lists that have had their first item.
    started: HashSet<i32>,
    /// The fields that are open, the innermost last.
    fields: Vec<Field>,
    /// How many of them are still in their instruction: nothing is shown there.
    instructions: usize,
    /// The marks of fields that are never closed, by part: they are not followed.
    ignored: HashSet<(usize, u32)>,
    /// The address of each relationship already used as a link.
    links: HashMap<(usize, &'x str), Option<Rc<str>>>,
    /// The `image` node of each relationship already used as a picture, `None` for one that cannot be kept:
    /// a file that shows one a thousand times has it, and reads it, once.
    pictures: HashMap<(usize, &'x str), Option<Node>>,
    /// The same by the name of the part, for relationships that point to the same one.
    files: HashMap<String, Option<Node>>,
    /// How many elements the reader is inside of.
    depth: usize,
    /// The empty cells added to the tables so far.
    filled: usize,
}

/// Where the paragraphs of a container go.
#[derive(Default)]
struct Sink<'x> {
    flow: Flow,
    /// The content of the paragraphs whose mark a tracked change has deleted, which goes on in the next one,
    /// and the last of them.
    pending: Option<(Element<'x>, Content<'x>)>,
}

/// What the mark at the end of a paragraph says of it.
fn mark_of(paragraph: Element) -> (bool, Option<Element>) {
    let properties = child(paragraph, "pPr").and_then(|p| child(p, "rPr"));
    let deleted = properties.is_some_and(|p| child(p, "del").is_some() || child(p, "moveFrom").is_some());
    (deleted, properties)
}

impl<'x> Walker<'x, '_> {
    /// The blocks inside an element.
    fn blocks(&mut self, parent: Element<'x>, sink: &mut Sink<'x>) {
        for element in parent.elements() {
            self.block(element, sink);
        }
    }

    /// One block. It only chooses who reads it: nested blocks come back here at every level, so what needs
    /// variables is in a function of its own.
    fn block(&mut self, element: Element<'x>, sink: &mut Sink<'x>) {
        if self.depth >= MAX_DEPTH {
            return self.flat_blocks(element, sink);
        }
        self.depth += 1;
        match (ns(element), element.local()) {
            (Ns::Word, "p") => self.paragraph(element, sink),
            (Ns::Word, "tbl") => self.table(element, sink),
            (Ns::Word, "sdt") => self.structured(element, sink),
            (Ns::Word, "customXml" | "ins" | "moveTo" | "smartTag") => self.blocks(element, sink),
            (Ns::Compat, "AlternateContent") => self.alternate(element, sink),
            (Ns::Math, "oMath" | "oMathPara") => self.formula_block(element, sink),
            _ => {}
        }
        self.depth -= 1;
    }

    #[inline(never)]
    fn structured(&mut self, element: Element<'x>, sink: &mut Sink<'x>) {
        if let Some(content) = child(element, "sdtContent") {
            self.blocks(content, sink);
        }
    }

    #[inline(never)]
    fn alternate(&mut self, element: Element<'x>, sink: &mut Sink<'x>) {
        if let Some(branch) = branch(element) {
            self.blocks(branch, sink);
        }
    }

    /// A formula that is a block of its own.
    #[inline(never)]
    fn formula_block(&mut self, element: Element<'x>, sink: &mut Sink<'x>) {
        self.flush(sink);
        let mut content = Content::default();
        self.formula(element, Delta::default(), None, &mut content);
        sink.flow.paragraph(Paragraph { kind: Kind::Text, align: None, inlines: content.out });
    }

    #[inline(never)]
    fn paragraph(&mut self, element: Element<'x>, sink: &mut Sink<'x>) {
        let properties = child(element, "pPr");
        let style = self.styles.paragraph(properties.and_then(|p| child_val(p, "pStyle")));
        let mut content = sink.pending.take().map(|(_, content)| content).unwrap_or_default();
        self.paragraph_content(element, style.run, &mut content);
        let (deleted, mark) = mark_of(element);
        if deleted {
            sink.pending = Some((element, content));
            return;
        }
        // A paragraph that is all hidden is not there: it does not even end a list.
        if inlines_are_empty(&content.out) && content.boxes.is_empty() {
            let (direct, character) = mark.map_or((Delta::default(), None), Delta::of);
            let character = self.styles.character(character);
            if Delta::styled(self.styles.defaults, style.run, character).with(direct).hidden() {
                return;
            }
        }
        self.emit(element, content, sink);
    }

    /// The last paragraph of a container can have lost its mark: what it holds is a paragraph all the same.
    fn flush(&mut self, sink: &mut Sink<'x>) {
        if let Some((element, content)) = sink.pending.take() {
            if !content.out.is_empty() || !content.boxes.is_empty() {
                self.emit(element, content, sink);
            }
        }
    }

    /// Adds a paragraph to the flow, with what `element` says of it, and after it the content of the boxes
    /// anchored in it.
    #[inline(never)]
    fn emit(&mut self, element: Element<'x>, content: Content<'x>, sink: &mut Sink<'x>) {
        let (kind, align) = self.kind(element, inlines_are_empty(&content.out));
        sink.flow.paragraph(Paragraph { kind, align, inlines: content.out });
        for element in content.boxes {
            self.text_box(element, sink);
        }
    }

    /// The content of a text box, which has its own fields.
    fn text_box(&mut self, element: Element<'x>, sink: &mut Sink<'x>) {
        let fields = std::mem::take(&mut self.fields);
        let instructions = std::mem::take(&mut self.instructions);
        if self.depth >= MAX_DEPTH {
            self.flat_blocks(element, sink);
        } else {
            self.depth += 1;
            self.blocks(element, sink);
            self.flush(sink);
            self.depth -= 1;
        }
        self.fields = fields;
        self.instructions = instructions;
    }

    /// What a paragraph is, and how it is aligned.
    #[inline(never)]
    fn kind(&mut self, element: Element<'x>, empty: bool) -> (Kind, Option<crate::import::flow::Align>) {
        let properties = child(element, "pPr");
        let name = properties.and_then(|p| child_val(p, "pStyle"));
        let style = self.styles.paragraph(name);
        let align = properties.and_then(alignment).or(style.align_setting()).flatten();
        if let Some(block) = style.block {
            return (Kind::Block(block), align);
        }
        if empty {
            return (Kind::Text, align);
        }
        let heading = properties.and_then(outline_level).unwrap_or_else(|| style.outline());
        let item = self.item(properties, name, style);
        let kind = match (heading, item) {
            (0, None) => Kind::Text,
            (0, Some((key, level, number, _))) => Kind::Item { level, key, number },
            (heading, item) => {
                let base = Delta::styled(self.styles.defaults, style.run, Delta::default()).style();
                let number = item.filter(|i| i.0.marker.ordered()).map(|(key, _, number, text)| {
                    text.unwrap_or_else(|| key.marker.label(number))
                });
                Kind::Heading { level: heading, base, number }
            }
        };
        (kind, align)
    }

    /// The place of a paragraph in a list, if it is in one: the list, the level, the number and its text where
    /// that is not the plain `1.`.
    fn item(
        &mut self,
        properties: Option<Element<'x>>,
        name: Option<&str>,
        style: styles::Resolved<'x>,
    ) -> Option<(ListKey, usize, u64, Option<String>)> {
        let (list, level) = properties.map_or((None, None), styles::numbering);
        // `numId` 0 takes the list of the style away.
        let id = list.or(style.list).filter(|&id| id != 0)?;
        let instance = self.numbering.instance(id, &self.styles)?;
        // The level that a style of the list is bound to counts more than the one that the style writes.
        let name = name.filter(|n| n.len() <= MAX_BOUND_NAME).or(self.styles.unnamed_id);
        let level = level
            .or_else(|| name.and_then(|n| instance.level_of(n)))
            .or_else(|| style.list_style.and_then(|n| instance.level_of(n)))
            .or(style.level)
            .unwrap_or(0)
            .min(LIST_LEVELS - 1);
        let marker = instance.def.levels.get(level)?.marker?;
        let source = ListSource::Numbered(instance.counter);
        if self.started.insert(id) {
            for &level in &instance.restarts {
                self.counters.restart(source, level);
            }
        }
        let (number, text) = self.counters.next_labeled(source, level, &instance.def)?;
        let number = if marker == MarkerKind::Bullet { 0 } else { number };
        Some((ListKey { source, marker }, level, number, text))
    }

    /// What is too deep: its paragraphs, one after the other, as plain text.
    #[inline(never)]
    fn flat_blocks(&mut self, element: Element<'x>, sink: &mut Sink<'x>) {
        self.flush(sink);
        for inlines in self.flat_text(element) {
            sink.flow.paragraph(Paragraph { kind: Kind::Text, align: None, inlines });
        }
    }

    /// The text under an element, a piece for each paragraph, read without recursion.
    fn flat_text(&mut self, element: Element<'x>) -> Vec<Vec<Inline>> {
        self.import.losses.damaged = true;
        text::flat(element)
    }
}
