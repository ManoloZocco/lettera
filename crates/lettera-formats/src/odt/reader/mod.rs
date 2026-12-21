//! From ODT to the document.
//!
//! `content.xml` is walked once: its paragraphs go to the shared [`Flow`], with what their styles say
//! (`styles`). Headings come from `text:h` or from the outline level of the style, lists from the list
//! elements, never from how the text looks. Comments, what a tracked change has deleted, hidden text,
//! headers and footers are left out.
//!
//! It follows the ODF reader of `anydoc` 0.2.5 (<https://github.com/firecrawl/anydoc>, MIT license, see
//! `THIRD-PARTY-LICENSES.md`), rewritten to build the nodes of the Lettera schema directly and to read
//! hostile files with a bounded stack.

mod styles;
mod table;
mod text;

use std::collections::HashMap;
use std::rc::Rc;

use lettera_model::Node;

use self::styles::{parse_start, Styles, DRAW, MANIFEST, OFFICE, TABLE, TEXT, XML};
use crate::import::flow::{Align, Flow, Kind, ListKey, Paragraph};
use crate::import::inline::{inlines_are_empty, Inline};
use crate::import::numbering::{Counters, ListDef, ListSource, MarkerKind, LIST_LEVELS};
use crate::import::package::{parse_xml, Element, Package, Part};
use crate::import::{Error, Import, Imported};

/// How many elements inside one another the reader follows. Past that the text is still read, with no
/// structure and no formatting. The document that comes out is not much deeper than this, which what walks
/// it and drops it by recursion can take.
const MAX_DEPTH: usize = 500;
/// The spaces that `text:s` elements can add up to, beyond one for each.
const MAX_SPACES: usize = 1 << 20;
/// What repeated rows, cells and formulas can add to the document, in nodes (long texts count more).
const MAX_COPIES: usize = 200_000;

/// Reads an ODT file.
///
/// The pictures come back with the document: they are named `img001.png`, `img002.jpeg`, ... and the
/// document refers to them as `<assets_dir>/<name>`; writing them is for the caller.
pub fn read(bytes: &[u8], assets_dir: &str) -> Result<Imported, Error> {
    let Some(mut package) = Package::open(bytes) else {
        // A package that is cut short has no directory at its end: nothing of it can be read.
        let ours = bytes.starts_with(b"PK") && bytes.windows(23).any(|w| w == b"oasis.opendocument.text");
        return Err(if ours { Error::Damaged("ODT") } else { Error::WrongFormat("ODT") });
    };
    if let Part::Data(manifest, _) = package.part("META-INF/manifest.xml") {
        let (manifest, _) = parse_xml(&manifest);
        if manifest.root().descendants().any(|e| e.is(MANIFEST, "encryption-data")) {
            return Err(Error::Encrypted);
        }
    }
    let (content, content_whole) = match package.part("content.xml") {
        Part::Data(data, whole) => {
            let (xml, parsed) = parse_xml(&data);
            (xml, whole && parsed)
        }
        Part::Encrypted => return Err(Error::Encrypted),
        Part::Missing => return Err(Error::WrongFormat("ODT")),
    };
    let unreadable = if content_whole { Error::WrongFormat("ODT") } else { Error::Damaged("ODT") };
    let Some(document) = content.root().elements().find(|e| e.ns() == OFFICE && e.local().starts_with("document"))
    else {
        return Err(unreadable);
    };
    let Some(body) = document.find(OFFICE, "body") else { return Err(unreadable) };
    let Some(text) = body.find(OFFICE, "text") else {
        // A spreadsheet or a presentation has another element there.
        return Err(if body.elements().next().is_some() { Error::WrongFormat("ODT") } else { unreadable });
    };

    let mut import = Import::new(assets_dir);
    import.losses.damaged = !content_whole;
    // The styles are optional: without them the text is still there.
    let styles_xml = match package.part("styles.xml") {
        Part::Data(data, whole) => {
            let (xml, parsed) = parse_xml(&data);
            import.losses.damaged |= !(whole && parsed);
            Some(xml)
        }
        Part::Encrypted => return Err(Error::Encrypted),
        Part::Missing => None,
    };
    let mut styles = Styles::default();
    if let Some(document) = styles_xml.as_ref().and_then(|x| x.root().elements().next()) {
        styles.collect(document);
    }
    styles.collect(document);

    let mut walker = Walker {
        styles,
        package,
        import,
        counters: Counters::default(),
        lists: Lists::default(),
        pictures: HashMap::new(),
        formulas: HashMap::new(),
        depth: 0,
        spaces_left: MAX_SPACES,
        copies_left: MAX_COPIES,
        in_note: false,
    };
    let mut flow = Flow::default();
    walker.blocks(text, &mut flow);
    walker.import.finish(flow.into_blocks())
}

struct Walker<'x, 'a> {
    styles: Styles<'x>,
    package: Package<'a>,
    import: Import,
    counters: Counters,
    lists: Lists<'x>,
    /// The `image` node of each picture of the package already read, `None` for one that cannot be kept:
    /// a file that shows one a thousand times has it, and reads it, once.
    pictures: HashMap<&'x str, Option<Node>>,
    /// The same, for the text of the formulas.
    formulas: HashMap<&'x str, Option<String>>,
    /// How many elements the reader is inside of.
    depth: usize,
    spaces_left: usize,
    copies_left: usize,
    in_note: bool,
}

/// Which lists a list can go on from.
#[derive(Default)]
struct Lists<'x> {
    next: i32,
    by_id: HashMap<&'x str, ListSource>,
    by_style: HashMap<&'x str, ListSource>,
}

/// The list that is being read.
struct ListContext {
    source: ListSource,
    def: Option<Rc<ListDef>>,
    /// From 0.
    level: usize,
}

/// True if nothing of the element is text of the document.
fn left_out(element: Element) -> bool {
    let local = element.local();
    match element.ns() {
        OFFICE => matches!(local, "annotation" | "annotation-end" | "forms" | "binary-data" | "event-listeners"),
        TEXT => {
            matches!(local, "tracked-changes" | "note-citation" | "number" | "hidden-text" | "script")
                || local.ends_with("-decls")
                || local.ends_with("-source")
                || hidden(element)
        }
        DRAW => matches!(local, "image" | "object" | "object-ole" | "control"),
        TABLE => !matches!(
            local,
            "table" | "table-row" | "table-cell" | "table-rows" | "table-row-group" | "table-header-rows"
        ),
        styles::SVG | styles::MATHML => true,
        _ => hidden(element),
    }
}

fn hidden(element: Element) -> bool {
    match element.attr(TEXT, "display") {
        Some("none") => true,
        Some("condition") => element.attr(TEXT, "is-hidden") == Some("true"),
        _ => false,
    }
}

fn is_paragraph(element: Element) -> bool {
    element.ns() == TEXT && matches!(element.local(), "p" | "h")
}

impl<'x> Walker<'x, '_> {
    /// The blocks inside an element, into `flow`.
    fn blocks(&mut self, parent: Element<'x>, flow: &mut Flow) {
        for element in parent.elements() {
            self.block(element, flow, None);
        }
    }

    /// One block; `list` is the list that it is in. It only chooses who reads it: nested blocks come back
    /// here at every level, so what needs variables is in a function of its own.
    fn block(&mut self, element: Element<'x>, flow: &mut Flow, list: Option<&ListContext>) {
        if left_out(element) {
            return;
        }
        if self.depth >= MAX_DEPTH {
            return self.flat_blocks(element, flow);
        }
        self.depth += 1;
        match (element.ns(), element.local()) {
            (TEXT, "p" | "h") => self.paragraph(element, flow, None),
            (TEXT, "list") => self.list(element, flow, list),
            (TABLE, "table") => self.table(element, flow),
            (DRAW, "text-box") => self.blocks(element, flow),
            (DRAW, _) => self.anchored(element, flow),
            _ => {
                // Sections, indexes and what is not known: transparent.
                for child in element.elements() {
                    self.block(child, flow, list);
                }
            }
        }
        self.depth -= 1;
    }

    /// A frame or a shape that is anchored to the page and not to a paragraph.
    #[inline(never)]
    fn anchored(&mut self, element: Element<'x>, flow: &mut Flow) {
        let mut content = text::Content::new();
        self.frame(element, &mut content);
        self.emit(flow, Kind::Text, None, content);
    }

    /// Adds a paragraph to the flow, and after it the content of the boxes anchored in it.
    fn emit(&mut self, flow: &mut Flow, kind: Kind, align: Option<Align>, content: text::Content<'x>) {
        flow.paragraph(Paragraph { kind, align, inlines: content.out });
        for element in content.boxes {
            self.block(element, flow, None);
        }
    }

    /// A `text:p` or `text:h`. `list` is given for a heading that is in a list, which takes its number.
    #[inline(never)]
    fn paragraph(&mut self, element: Element<'x>, flow: &mut Flow, list: Option<&ListContext>) {
        let hidden_by_field =
            element.elements().any(|e| e.is(TEXT, "hidden-paragraph") && e.attr(TEXT, "is-hidden") == Some("true"));
        if hidden_by_field {
            return;
        }
        let style = self.styles.paragraph(element.attr(TEXT, "style-name"));
        let content = self.content(element, style.text);
        let level = if element.local() == "h" {
            Some(element.attr(TEXT, "outline-level").and_then(|v| v.parse::<u8>().ok()).unwrap_or(1).max(1))
        } else {
            style.outline()
        };
        let kind = match (style.block, level) {
            (Some(block), _) if element.local() == "p" => Kind::Block(block),
            (_, Some(level)) => {
                let empty = inlines_are_empty(&content.out);
                let number = if empty { None } else { self.heading_number(element, level, list) };
                Kind::Heading { level, base: style.named.style(), number }
            }
            _ => Kind::Text,
        };
        self.emit(flow, kind, style.align(), content);
    }

    /// The text of the number of a heading, from the list that it is in or else from the numbering of the
    /// headings.
    fn heading_number(&mut self, element: Element<'x>, level: u8, list: Option<&ListContext>) -> Option<String> {
        if element.attr(TEXT, "is-list-header") == Some("true") {
            return None;
        }
        let (source, def, level) = match list {
            Some(list) => (list.source, list.def.clone()?, list.level),
            None if element.local() == "h" => (ListSource::Outline, self.styles.outline()?, usize::from(level) - 1),
            None => return None,
        };
        let level = level.min(LIST_LEVELS - 1);
        let marker = def.levels.get(level)?.marker.filter(|m| m.ordered())?;
        let explicit = element.attr(TEXT, "start-value").and_then(parse_start);
        let restart = element.attr(TEXT, "restart-numbering") == Some("true");
        if let Some(start) = explicit.or(restart.then(|| def.levels[level].start)) {
            self.counters.set(source, level, start.saturating_sub(1));
        }
        let (number, text) = self.counters.next_labeled(source, level, &def)?;
        Some(text.unwrap_or_else(|| marker.label(number)))
    }

    fn list_context(&mut self, element: Element<'x>, parent: Option<&ListContext>) -> ListContext {
        let style = element.attr(TEXT, "style-name");
        let def = style.and_then(|name| self.styles.list(name));
        let context = match parent {
            Some(parent) => ListContext {
                source: parent.source,
                def: def.or_else(|| parent.def.clone()),
                level: parent.level + 1,
            },
            None => {
                let target = element.attr(TEXT, "continue-list").and_then(|id| self.lists.by_id.get(id));
                let same_style = (element.attr(TEXT, "continue-numbering") == Some("true"))
                    .then(|| self.lists.by_style.get(style.unwrap_or("")))
                    .flatten();
                let source = target.or(same_style).copied().unwrap_or_else(|| {
                    self.lists.next = self.lists.next.saturating_add(1);
                    ListSource::Numbered(self.lists.next)
                });
                self.lists.by_style.insert(style.unwrap_or(""), source);
                ListContext { source, def, level: 0 }
            }
        };
        if let Some(id) = element.attr(XML, "id").or_else(|| element.attr(TEXT, "id")) {
            self.lists.by_id.insert(id, context.source);
        }
        context
    }

    #[inline(never)]
    fn list(&mut self, element: Element<'x>, flow: &mut Flow, parent: Option<&ListContext>) {
        let context = self.list_context(element, parent);
        self.depth += 1;
        for item in element.elements() {
            if item.is(TEXT, "list-item") {
                self.item(item, flow, &context);
            } else if item.is(TEXT, "list-header") {
                // No marker: its blocks are not of the list.
                for child in item.elements() {
                    self.block(child, flow, Some(&context));
                }
            }
        }
        self.depth -= 1;
    }

    /// An item: what it holds, nested lists included, is read on its own and goes in as one entry.
    #[inline(never)]
    fn item(&mut self, item: Element<'x>, flow: &mut Flow, list: &ListContext) {
        let level = list.level.min(LIST_LEVELS - 1);
        let own = list.def.as_ref().and_then(|d| d.levels.get(level));
        let marker = own.and_then(|l| l.marker).unwrap_or(MarkerKind::Bullet);
        let start = own.map_or(1, |l| l.start);
        let key = ListKey { source: list.source, marker };
        if let Some(value) = item.attr(TEXT, "start-value").and_then(parse_start) {
            self.counters.set(list.source, level, value.saturating_sub(1));
        }
        // An item with no paragraph of its own only holds a deeper list: it has no number.
        let numbered = item.elements().any(is_paragraph);
        let mut number = None;
        let mut content = Flow::default();
        let mut empty = true;
        for child in item.elements() {
            // A heading is read here and not by `block`, which would leave it out.
            if left_out(child) {
                continue;
            }
            let heading = is_paragraph(child)
                && (child.local() == "h" || self.styles.paragraph(child.attr(TEXT, "style-name")).outline().is_some());
            if heading {
                // A numbered heading is a heading, not an item.
                self.end_item(flow, std::mem::take(&mut content), key, number, start, level, numbered);
                self.paragraph(child, flow, Some(list));
                empty = false;
                continue;
            }
            if child.is(TEXT, "list") && numbered && number.is_none() && marker.ordered() {
                // Before the nested list, which starts again after each number above it.
                number = Some(self.counters.next(list.source, level, start));
            }
            self.block(child, &mut content, Some(list));
        }
        let added = self.end_item(flow, content, key, number, start, level, numbered);
        if !added && empty {
            // As any empty paragraph, it ends the list.
            flow.paragraph(Paragraph { kind: Kind::Text, align: None, inlines: Vec::new() });
        }
    }

    /// Puts what has been read of an item into the list. False if there was nothing.
    #[allow(clippy::too_many_arguments)]
    fn end_item(
        &mut self,
        flow: &mut Flow,
        content: Flow,
        key: ListKey,
        number: Option<u64>,
        start: u64,
        level: usize,
        numbered: bool,
    ) -> bool {
        let blocks = content.into_blocks();
        if blocks.is_empty() {
            return false;
        }
        let number = numbered.then(|| match number {
            Some(n) => n,
            None if key.marker.ordered() => self.counters.next(key.source, level, start),
            None => 0,
        });
        flow.item(key, number, blocks);
        true
    }

    /// What is too deep: its paragraphs, one after the other, as plain text.
    #[inline(never)]
    fn flat_blocks(&mut self, element: Element<'x>, flow: &mut Flow) {
        for inlines in self.flat_text(element) {
            flow.paragraph(Paragraph { kind: Kind::Text, align: None, inlines });
        }
    }

    /// The text under an element, a piece for each paragraph, read without recursion.
    fn flat_text(&mut self, element: Element<'x>) -> Vec<Vec<Inline>> {
        self.import.losses.damaged = true;
        text::flat(element)
    }
}
