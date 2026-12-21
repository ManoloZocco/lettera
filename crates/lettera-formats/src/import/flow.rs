//! The blocks of the body, of a table cell or of any other container, built from its paragraphs as they come
//! (`Flow`): quotations and code from paragraphs in a row with the same style, lists from paragraphs that say
//! their level.

use lettera_model::{Node, NodeType, Value};

use super::inline::{inline_nodes, inlines_are_empty, plain_text, rebase_emphasis, Inline, Style};
use super::numbering::{ListSource, MarkerKind};

/// How a paragraph is aligned. A left alignment, which is the default, is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Align {
    Center,
    Right,
}

impl Align {
    fn name(self) -> &'static str {
        match self {
            Align::Center => "center",
            Align::Right => "right",
        }
    }
}

/// The paragraph styles whose name says that they are a block, because Word, LibreOffice and Pandoc
/// give quotations and code no other mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BlockStyle {
    Quote,
    Code,
}

impl BlockStyle {
    pub(crate) fn from_style_name(name: &str) -> Option<BlockStyle> {
        match name.trim().to_ascii_lowercase().as_str() {
            "quote" | "intense quote" | "block text" | "quotations" | "block quotation" => Some(BlockStyle::Quote),
            "html preformatted" | "source code" | "preformatted text" => Some(BlockStyle::Code),
            _ => None,
        }
    }
}

/// What a paragraph of the file is.
#[derive(Debug, Clone)]
pub(crate) enum Kind {
    Text,
    Heading {
        /// From 1; the document has no more than 6.
        level: u8,
        /// The emphasis that its style gives, which is not the author's.
        base: Style,
        /// The text of its number, if it has one: it is kept in the text, because the editor does not
        /// number headings.
        number: Option<String>,
    },
    Block(BlockStyle),
    /// An item of a list. A number that the file writes differently (`1.1`, `(a)`) is lost: the editor
    /// numbers the lists.
    Item { level: usize, key: ListKey, number: u64 },
}

/// Which list an item is in, and its kind of marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ListKey {
    pub(crate) source: ListSource,
    pub(crate) marker: MarkerKind,
}

/// A paragraph of the file.
#[derive(Debug)]
pub(crate) struct Paragraph {
    pub(crate) kind: Kind,
    pub(crate) align: Option<Align>,
    pub(crate) inlines: Vec<Inline>,
}

/// The blocks of a container, while its paragraphs come.
#[derive(Default)]
pub(crate) struct Flow {
    blocks: Vec<Node>,
    open: Open,
}

/// The block that the next paragraph can go on with.
#[derive(Default)]
enum Open {
    #[default]
    None,
    Quote(Vec<Node>),
    /// The lines of the code: producers write one to a paragraph.
    Code(Vec<String>),
    List(Vec<ListEntry>),
}

/// An item of a list, with where it stands.
struct ListEntry {
    level: usize,
    key: ListKey,
    /// Its number, if the list is numbered.
    number: u64,
    /// The first is a paragraph.
    blocks: Vec<Node>,
}

impl Flow {
    /// Adds a paragraph. One with nothing in it closes the list or quotation before it and leaves nothing;
    /// in code it is a blank line.
    pub(crate) fn paragraph(&mut self, paragraph: Paragraph) {
        let Paragraph { kind, align, mut inlines } = paragraph;
        let empty = inlines_are_empty(&inlines);
        match kind {
            Kind::Block(BlockStyle::Code) => {
                if !matches!(self.open, Open::Code(_)) {
                    self.close();
                    self.open = Open::Code(Vec::new());
                }
                if let Open::Code(lines) = &mut self.open {
                    // Code is literal: the formatting that the file gives its syntax is not content.
                    lines.push(plain_text(&inlines));
                }
            }
            Kind::Block(BlockStyle::Quote) => {
                if !matches!(self.open, Open::Quote(_)) {
                    self.close();
                    self.open = Open::Quote(Vec::new());
                }
                if let (Open::Quote(blocks), false) = (&mut self.open, empty) {
                    blocks.extend(blocks_from_inlines(inlines, None, align));
                }
            }
            _ if empty => self.close(),
            Kind::Item { level, key, number } => {
                self.entry(ListEntry { level, key, number, blocks: blocks_from_inlines(inlines, None, align) });
            }
            Kind::Heading { level, base, number } => {
                self.close();
                rebase_emphasis(&mut inlines, base);
                if let Some(number) = number {
                    inlines.insert(0, Inline::plain(&format!("{number} ")));
                }
                self.blocks.extend(blocks_from_inlines(inlines, Some(level), align));
            }
            Kind::Text => {
                self.close();
                self.blocks.extend(blocks_from_inlines(inlines, None, align));
            }
        }
    }

    /// Adds an item whose content is already made of blocks, its nested lists among them. An item with no
    /// number of its own only holds deeper lists: they go in the item before it, or if there is none in an
    /// item with nothing else, which does not count among the numbered ones.
    pub(crate) fn item(&mut self, key: ListKey, number: Option<u64>, blocks: Vec<Node>) {
        match (number, &mut self.open) {
            (Some(number), _) => self.entry(ListEntry { level: 0, key, number, blocks }),
            (None, Open::List(entries)) if !entries.is_empty() => {
                if let Some(entry) = entries.last_mut() {
                    entry.blocks.extend(blocks);
                }
            }
            (None, _) => {
                let key = ListKey { marker: MarkerKind::Bullet, ..key };
                self.entry(ListEntry { level: 0, key, number: 0, blocks });
            }
        }
    }

    /// Adds an entry to the list that is open, or opens one.
    fn entry(&mut self, entry: ListEntry) {
        if let Open::List(entries) = &mut self.open {
            entries.push(entry);
        } else {
            self.close();
            self.open = Open::List(vec![entry]);
        }
    }

    /// Adds a block that is already built (a table).
    pub(crate) fn block(&mut self, block: Node) {
        self.close();
        self.blocks.push(block);
    }

    /// True if there is nothing to show. It ends the open block.
    pub(crate) fn is_empty(&mut self) -> bool {
        self.close();
        self.blocks.is_empty()
    }

    pub(crate) fn into_blocks(mut self) -> Vec<Node> {
        self.close();
        self.blocks
    }

    fn close(&mut self) {
        match std::mem::take(&mut self.open) {
            Open::None => {}
            Open::Quote(blocks) => {
                if !blocks.is_empty() {
                    self.blocks.push(node(NodeType::Blockquote, blocks));
                }
            }
            Open::Code(lines) => {
                // Blank lines count only between the lines of the code.
                let first = lines.iter().position(|l| !l.trim().is_empty());
                let last = lines.iter().rposition(|l| !l.trim().is_empty());
                if let Some(lines) = first.zip(last).and_then(|(f, l)| lines.get(f..=l)) {
                    self.blocks.push(node(NodeType::CodeBlock, vec![Node::text(lines.join("\n"))]));
                }
            }
            Open::List(entries) => self.blocks.extend(build_lists(entries)),
        }
    }
}

/// A node with its content.
pub(crate) fn node(kind: NodeType, content: Vec<Node>) -> Node {
    let mut n = Node::new(kind);
    n.content = content;
    n
}

pub(crate) fn empty_paragraph() -> Node {
    node(NodeType::Paragraph, Vec::new())
}

/// The blocks of some content: one paragraph, or heading of a level, for each run of text, and the pictures
/// between them as blocks of their own (a picture cannot be inside a paragraph here). A run that has
/// nothing visible is left out.
fn blocks_from_inlines(inlines: Vec<Inline>, level: Option<u8>, align: Option<Align>) -> Vec<Node> {
    let text_block = |run: &mut Vec<Inline>| {
        let content = inline_nodes(std::mem::take(run));
        if content.is_empty() {
            return None;
        }
        let mut block = match level {
            Some(level) => {
                let mut heading = node(NodeType::Heading, content);
                heading.attrs.insert("level", Value::Number(f64::from(level.clamp(1, 6))));
                heading
            }
            None => node(NodeType::Paragraph, content),
        };
        if let Some(align) = align {
            block.attrs.insert("textAlign", Value::String(align.name().to_owned()));
        }
        Some(block)
    };
    let mut blocks = Vec::new();
    let mut run: Vec<Inline> = Vec::new();
    for inline in inlines {
        match inline {
            Inline::Image(image) => {
                blocks.extend(text_block(&mut run));
                blocks.push(image);
            }
            other => run.push(other),
        }
    }
    blocks.extend(text_block(&mut run));
    blocks
}

/// Makes the first block a paragraph, as a list item needs: an empty one goes in front
/// of a picture.
fn paragraph_first(mut blocks: Vec<Node>) -> Vec<Node> {
    if blocks.first().is_none_or(|b| b.kind != NodeType::Paragraph) {
        blocks.insert(0, empty_paragraph());
    }
    blocks
}

/// A list being built.
struct OpenList {
    /// `None` for the list that only holds deeper items with none before them.
    key: Option<ListKey>,
    start: u64,
    last: u64,
    items: Vec<Node>,
}

impl OpenList {
    fn into_node(self) -> Node {
        let marker = self.key.map_or(MarkerKind::Bullet, |k| k.marker);
        let ordered = marker.ordered();
        let mut list = node(if ordered { NodeType::OrderedList } else { NodeType::BulletList }, self.items);
        if ordered {
            list.attrs.insert("start", Value::Number(self.start as f64));
            let kind = match marker {
                MarkerKind::LowerAlpha => Some("a"),
                MarkerKind::UpperAlpha => Some("A"),
                MarkerKind::LowerRoman => Some("i"),
                MarkerKind::UpperRoman => Some("I"),
                MarkerKind::Decimal | MarkerKind::Bullet => None,
            };
            if let Some(kind) = kind {
                list.attrs.insert("type", Value::String(kind.to_owned()));
            }
        }
        list
    }
}

/// Nests a flat run of entries. A list ends where the list of the file or the kind of marker changes
/// at a level, or where the numbers are not in sequence (a restart), so that a list that starts at
/// its own number keeps it.
fn build_lists(entries: Vec<ListEntry>) -> Vec<Node> {
    let Some(min_level) = entries.iter().map(|e| e.level).min() else {
        return Vec::new();
    };
    let mut out: Vec<Node> = Vec::new();
    let mut current: Option<OpenList> = None;
    let mut iter = entries.into_iter().peekable();
    while let Some(level) = iter.peek().map(|e| e.level) {
        if level <= min_level {
            let Some(entry) = iter.next() else { break };
            let split = match &current {
                Some(open) => {
                    open.key != Some(entry.key) || (entry.key.marker.ordered() && open.last.checked_add(1) != Some(entry.number))
                }
                None => true,
            };
            if split {
                if let Some(open) = current.take() {
                    out.push(open.into_node());
                }
                let start = if entry.key.marker.ordered() { entry.number } else { 1 };
                current = Some(OpenList { key: Some(entry.key), start, last: entry.number, items: Vec::new() });
            }
            if let Some(open) = current.as_mut() {
                open.items.push(node(NodeType::ListItem, paragraph_first(entry.blocks)));
                open.last = entry.number;
            }
        } else {
            let mut deeper = Vec::new();
            while iter.peek().is_some_and(|e| e.level > min_level) {
                deeper.extend(iter.next());
            }
            let sublists = build_lists(deeper);
            if sublists.is_empty() {
                continue;
            }
            // Deeper entries with no item before them are put in an item with nothing of its own.
            let open = current.get_or_insert_with(|| OpenList { key: None, start: 1, last: 0, items: Vec::new() });
            if open.items.is_empty() {
                open.items.push(node(NodeType::ListItem, vec![empty_paragraph()]));
            }
            if let Some(item) = open.items.last_mut() {
                item.content.extend(sublists);
            }
        }
    }
    if let Some(open) = current.take() {
        out.push(open.into_node());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paragraph(kind: Kind, text: &str) -> Paragraph {
        Paragraph { kind, align: None, inlines: vec![Inline::plain(text)] }
    }

    fn item(text: &str) -> Paragraph {
        let key = ListKey { source: ListSource::Numbered(1), marker: MarkerKind::Bullet };
        paragraph(Kind::Item { level: 0, key, number: 0 }, text)
    }

    fn kinds(blocks: &[Node]) -> Vec<&str> {
        blocks.iter().map(|b| b.kind.name()).collect()
    }

    #[test]
    fn blocks_come_in_the_order_of_their_paragraphs() {
        let mut flow = Flow::default();
        for block in [BlockStyle::Quote, BlockStyle::Code] {
            flow.paragraph(paragraph(Kind::Block(block), "a"));
            flow.paragraph(item("b"));
            flow.paragraph(paragraph(Kind::Block(block), "c"));
        }
        flow.paragraph(paragraph(Kind::Heading { level: 1, base: Style::default(), number: None }, "d"));
        flow.paragraph(item("e"));
        flow.block(Node::new(NodeType::HorizontalRule));
        flow.paragraph(item("f"));
        flow.paragraph(paragraph(Kind::Text, " "));
        flow.paragraph(item("g"));
        assert_eq!(
            kinds(&flow.into_blocks()),
            [
                "blockquote", "bulletList", "blockquote", "codeBlock", "bulletList", "codeBlock", "heading",
                "bulletList", "horizontalRule", "bulletList", "bulletList"
            ]
        );
    }

    #[test]
    fn a_picture_splits_a_paragraph() {
        let blocks = blocks_from_inlines(
            vec![Inline::plain("before "), Inline::Image(Node::new(NodeType::Image)), Inline::plain(" after")],
            None,
            None,
        );
        assert_eq!(kinds(&blocks), ["paragraph", "image", "paragraph"]);
    }

    #[test]
    fn code_keeps_its_blank_lines_only_between_its_lines() {
        let mut flow = Flow::default();
        for line in ["", "a", "", "b", ""] {
            flow.paragraph(paragraph(Kind::Block(BlockStyle::Code), line));
        }
        let blocks = flow.into_blocks();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].content[0].text.as_deref(), Some("a\n\nb"));
    }

    fn entry(level: usize, list: i32, marker: MarkerKind, number: u64, t: &str) -> ListEntry {
        let paragraph = node(NodeType::Paragraph, vec![Node::text(t)]);
        ListEntry { level, key: ListKey { source: ListSource::Numbered(list), marker }, number, blocks: vec![paragraph] }
    }

    fn outline(nodes: &[Node]) -> String {
        let mut out = String::new();
        for n in nodes {
            match n.kind {
                NodeType::Paragraph => out.push_str(&n.content[0].text.clone().unwrap_or_default()),
                _ => {
                    let start = n.attrs.get("start").map(|v| format!("{v:?}")).unwrap_or_default();
                    out.push_str(&format!("{}{}[{}]", n.kind.name(), if start.is_empty() { String::new() } else { format!("@{start}") }, outline(&n.content)));
                }
            }
            out.push(' ');
        }
        out.trim_end().to_owned()
    }

    #[test]
    fn numbers_in_sequence_are_one_list() {
        let out = build_lists(vec![
            entry(0, 1, MarkerKind::Decimal, 1, "a"),
            entry(0, 1, MarkerKind::Decimal, 2, "b"),
        ]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].kind, NodeType::OrderedList);
        assert_eq!(out[0].content.len(), 2);
    }

    #[test]
    fn a_restart_starts_a_new_list_with_its_own_number() {
        let out = build_lists(vec![
            entry(0, 1, MarkerKind::Decimal, 1, "a"),
            entry(0, 1, MarkerKind::Decimal, 10, "b"),
        ]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[1].attrs.get("start"), Some(&Value::Number(10.0)));
    }

    #[test]
    fn another_list_or_another_marker_is_another_list() {
        assert_eq!(
            build_lists(vec![entry(0, 1, MarkerKind::Decimal, 1, "a"), entry(0, 2, MarkerKind::Decimal, 1, "b")]).len(),
            2
        );
        assert_eq!(
            build_lists(vec![entry(0, 1, MarkerKind::Decimal, 1, "a"), entry(0, 1, MarkerKind::Bullet, 0, "b")]).len(),
            2
        );
    }

    #[test]
    fn deeper_entries_go_inside_the_item_before_them() {
        let out = build_lists(vec![
            entry(0, 1, MarkerKind::Bullet, 0, "outer"),
            entry(1, 1, MarkerKind::LowerRoman, 1, "inner"),
            entry(0, 1, MarkerKind::Bullet, 0, "outer2"),
        ]);
        assert_eq!(
            outline(&out),
            "bulletList[listItem[outer orderedList@Number(1.0)[listItem[inner]]] listItem[outer2]]"
        );
        let nested = &out[0].content[0].content[1];
        assert_eq!(nested.attrs.get("type"), Some(&Value::String("i".into())));
    }

    #[test]
    fn deeper_entries_with_nothing_before_them_get_an_empty_item() {
        let out = build_lists(vec![entry(1, 1, MarkerKind::Bullet, 0, "inner"), entry(0, 1, MarkerKind::Bullet, 0, "outer")]);
        // The empty item is in a list of its own, and the entry after it starts another.
        assert_eq!(out.len(), 2);
        let first_item = &out[0].content[0];
        assert_eq!(first_item.content[0], empty_paragraph());
        assert_eq!(first_item.content[1].kind, NodeType::BulletList);
        assert_eq!(out[1].content.len(), 1);
    }

    #[test]
    fn the_names_of_block_styles() {
        for name in ["Quote", "Intense Quote", "Block Text", "Quotations", "QUOTATIONS", "Block Quotation"] {
            assert_eq!(BlockStyle::from_style_name(name), Some(BlockStyle::Quote), "{name}");
        }
        for name in ["HTML Preformatted", "Source Code", "Preformatted Text"] {
            assert_eq!(BlockStyle::from_style_name(name), Some(BlockStyle::Code), "{name}");
        }
        for name in ["Normal", "Body Text", "heading 1", ""] {
            assert_eq!(BlockStyle::from_style_name(name), None, "{name}");
        }
    }
}
