//! From the document to RTF, for what other programs take with a paste or a service of the system.
//!
//! It is not an export: the pictures are left out and the look is plain. What [`super::read`] reads comes
//! back the same: headings, lists, quotations, code, tables, alignment, notes, links and the marks.

use std::fmt::Write as _;

use lettera_model::{Mark, MarkType, Node, NodeType, Value};

/// The indent of a level of a list or of a quotation, in twentieths of a point.
const INDENT: usize = 360;
/// The width of a table, in twentieths of a point.
const TABLE: usize = 9000;
/// The size of the text in half points.
const SIZE: usize = 24;
/// The styles of the headings are 1 to 6.
const QUOTE: usize = 7;
const CODE: usize = 8;
/// The headings that are not bold, because something in them is.
const LIGHT: usize = 10;

/// Writes a document as RTF. With `inline`, the last paragraph does not end: what is pasted continues the
/// line where it goes.
pub fn write(doc: &Node, inline: bool) -> String {
    let mut writer = Writer { doc, body: String::new(), lists: Vec::new(), seen_notes: Vec::new() };
    writer.blocks(&doc.content, &Place::default());
    let mut body = writer.body;
    if inline {
        if let Some(open) = body.strip_suffix("\\par\n") {
            body.truncate(open.len());
        }
    }
    let mut out = String::from(
        "{\\rtf1\\ansi\\ansicpg1252\\uc0\\deff0\n\
         {\\fonttbl{\\f0\\fswiss\\fcharset0 Helvetica;}{\\f1\\fmodern\\fcharset0 Menlo;}}\n\
         {\\colortbl;\\red255\\green235\\blue120;\\red30\\green90\\blue200;}\n{\\stylesheet{\\s0 Normal;}",
    );
    for level in 1..=6 {
        let outline = level - 1;
        let _ = write!(out, "{{\\s{level}\\outlinelevel{outline}\\b heading {level};}}");
        let _ = write!(out, "{{\\s{}\\outlinelevel{outline} light heading {level};}}", LIGHT + level);
    }
    let _ = writeln!(out, "{{\\s{QUOTE} Quote;}}{{\\s{CODE}\\f1 Source Code;}}}}");
    if !writer.lists.is_empty() {
        out.push_str("{\\*\\listtable");
        for (ix, (kind, start, level)) in writer.lists.iter().enumerate() {
            let id = ix + 1;
            let _ = write!(out, "{{\\list\\listtemplateid{id}");
            for at in 0..=*level {
                let left = INDENT * (at + 1);
                let (nfc, text) = match kind {
                    // A length, the number of the level and a full stop.
                    ListKind::Ordered => (0, format!("{{\\leveltext\\'02\\'{at:02x}.;}}{{\\levelnumbers\\'01;}}")),
                    _ => (23, format!("{{\\leveltext\\'01\\u{} ;}}{{\\levelnumbers;}}", kind.bullet() as u32)),
                };
                let _ = write!(
                    out,
                    "{{\\listlevel\\levelnfc{nfc}\\leveljc0\\levelstartat{start}\\levelfollow0{text}\\fi-{INDENT}\\li{left}}}"
                );
            }
            let _ = write!(out, "\\listid{id}}}");
        }
        out.push_str("}\n{\\*\\listoverridetable");
        for id in 1..=writer.lists.len() {
            let _ = write!(out, "{{\\listoverride\\listid{id}\\listoverridecount0\\ls{id}}}");
        }
        out.push_str("}\n");
    }
    out.push_str(&body);
    out.push('}');
    out
}

#[derive(Clone, Copy, PartialEq)]
enum ListKind {
    Ordered,
    Bullet,
    Todo,
    Done,
}

impl ListKind {
    fn bullet(self) -> char {
        match self {
            ListKind::Todo => '\u{2610}',
            ListKind::Done => '\u{2611}',
            _ => '\u{2022}',
        }
    }
}

/// Where a block is.
#[derive(Clone, Default)]
struct Place {
    /// How many lists and quotations it is in.
    depth: usize,
    lists: usize,
    quote: bool,
    /// The number of the list and what goes before the first paragraph of an item.
    item: Option<(usize, String)>,
    in_table: bool,
    bold: bool,
    align: Option<String>,
}

struct Writer<'a> {
    doc: &'a Node,
    body: String,
    /// The kind of each list, where it starts, its level.
    lists: Vec<(ListKind, usize, usize)>,
    seen_notes: Vec<&'a str>,
}

fn string<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    match node.attrs.get(name) {
        Some(Value::String(text)) if !text.is_empty() => Some(text),
        _ => None,
    }
}

fn number(node: &Node, name: &str) -> Option<usize> {
    match node.attrs.get(name) {
        Some(Value::Number(n)) if *n >= 1. => Some(*n as usize),
        _ => None,
    }
}

fn plain_text(node: &Node, out: &mut String) {
    if let Some(text) = &node.text {
        out.push_str(text);
    }
    for child in &node.content {
        plain_text(child, out);
    }
}

impl<'a> Writer<'a> {
    fn blocks(&mut self, nodes: &'a [Node], place: &Place) {
        let mut place = place.clone();
        for node in nodes {
            self.block(node, &place);
            // Only the first paragraph of an item has its number.
            place.item = None;
        }
    }

    /// The start of a paragraph, up to its text.
    fn open(&mut self, place: &Place, style: usize, size: usize) {
        let _ = write!(self.body, "\\pard\\plain\\s{style}");
        if place.in_table {
            self.body.push_str("\\intbl");
        }
        if let Some(level) = (1..=6).find(|level| style == *level || style == LIGHT + level) {
            let _ = write!(self.body, "\\outlinelevel{}\\keepn", level - 1);
        }
        let align = match place.align.as_deref() {
            Some("center") => "\\qc",
            Some("right") => "\\qr",
            Some("justify") => "\\qj",
            _ => "",
        };
        self.body.push_str(align);
        if place.depth > 0 {
            let _ = write!(self.body, "\\li{}", INDENT * place.depth);
        }
        if let Some((list, _)) = &place.item {
            let _ = write!(self.body, "\\fi-{INDENT}\\ls{list}\\ilvl{}", (place.lists - 1).min(8));
        }
        let _ = write!(self.body, "\\sa120\\f{}\\fs{size}", usize::from(style == CODE));
        if place.bold || (1..=6).contains(&style) {
            self.body.push_str("\\b");
        }
        self.body.push(' ');
        if let Some((_, label)) = &place.item {
            self.body.push_str("{\\listtext\\tab ");
            escape(label, &mut self.body);
            self.body.push_str("\\tab }");
        }
    }

    fn close(&mut self) {
        self.body.push_str("\\par\n");
    }

    fn block(&mut self, node: &'a Node, place: &Place) {
        match &node.kind {
            NodeType::Paragraph | NodeType::Heading => {
                let level = number(node, "level").filter(|_| node.kind == NodeType::Heading);
                let mut place = place.clone();
                place.align = string(node, "textAlign").map(str::to_owned).or(place.align);
                let bold = |n: &Node| n.marks.iter().any(|m| m.kind == MarkType::Bold);
                let light = if node.content.iter().any(bold) { LIGHT } else { 0 };
                let style = level.map_or(if place.quote { QUOTE } else { 0 }, |l| l.min(6) + light);
                let size = [SIZE, 48, 36, 30, 26, 24, 22][level.unwrap_or(0).min(6)];
                self.open(&place, style, size);
                self.inlines(&node.content);
                self.close();
            }
            NodeType::CodeBlock | NodeType::MathBlock => {
                let mut text = String::new();
                plain_text(node, &mut text);
                for line in text.split('\n') {
                    self.open(place, CODE, 20);
                    escape(line, &mut self.body);
                    self.close();
                }
            }
            NodeType::Blockquote | NodeType::Callout => {
                let place = Place { depth: place.depth + 1, quote: true, ..place.clone() };
                self.blocks(&node.content, &place);
            }
            NodeType::BulletList | NodeType::OrderedList | NodeType::TaskList => self.list(node, place),
            NodeType::HorizontalRule => {
                self.body.push_str("\\pard\\plain\\brdrb\\brdrs\\brdrw10\\sa120\\fs8 ");
                self.close();
            }
            NodeType::Table => self.table(node),
            // Written where they are called.
            NodeType::FootnoteContent => {}
            // What has other blocks inside, such as the columns.
            _ if !node.content.is_empty() => self.blocks(&node.content, place),
            _ => {
                if let Some(alt) = string(node, "alt") {
                    self.open(place, 0, SIZE);
                    escape(alt, &mut self.body);
                    self.close();
                }
            }
        }
    }

    fn list(&mut self, node: &'a Node, place: &Place) {
        let start = number(node, "start").unwrap_or(1);
        let level = place.lists.min(8);
        // A list for each kind of item: the tasks that are done have another sign.
        let mut lists: Vec<(ListKind, usize)> = Vec::new();
        for (ix, item) in node.content.iter().enumerate() {
            let kind = match (&node.kind, item.attrs.get("checked")) {
                (NodeType::OrderedList, _) => ListKind::Ordered,
                (NodeType::TaskList, Some(Value::Bool(true))) => ListKind::Done,
                (NodeType::TaskList, _) => ListKind::Todo,
                _ => ListKind::Bullet,
            };
            let list = match lists.iter().find(|(k, _)| *k == kind) {
                Some((_, list)) => *list,
                None => {
                    self.lists.push((kind, start, level));
                    lists.push((kind, self.lists.len()));
                    self.lists.len()
                }
            };
            let label = match kind {
                ListKind::Ordered => format!("{}.", start + ix),
                _ => kind.bullet().to_string(),
            };
            let inside = Place {
                depth: place.depth + 1,
                lists: place.lists + 1,
                item: Some((list, label)),
                ..place.clone()
            };
            self.blocks(&item.content, &inside);
        }
    }

    fn table(&mut self, table: &'a Node) {
        let span = |cell: &Node, name| number(cell, name).unwrap_or(1);
        let width = table.content.iter().map(|row| row.content.iter().map(|c| span(c, "colspan")).sum::<usize>());
        let width = width.max().unwrap_or(0).max(1);
        // For each column, the cell of a row above that comes down here: how many rows, how many columns.
        let mut open: Vec<Option<(usize, usize)>> = vec![None; width];
        for row in &table.content {
            let mut cells: Vec<(usize, usize, Option<&'a Node>)> = Vec::new();
            let mut own = row.content.iter().peekable();
            let mut column = 0;
            while column < width {
                if let Some((rows, columns)) = open[column].take() {
                    cells.push((column, columns, None));
                    if rows > 1 {
                        open[column] = Some((rows - 1, columns));
                    }
                    column += columns;
                    continue;
                }
                let Some(cell) = own.next() else { break };
                let columns = span(cell, "colspan").min(width - column);
                if span(cell, "rowspan") > 1 {
                    open[column] = Some((span(cell, "rowspan") - 1, columns));
                }
                cells.push((column, columns, Some(cell)));
                column += columns;
            }
            self.body.push_str("\\trowd\\trgaph100");
            if row.content.iter().all(|c| c.kind == NodeType::TableHeader) {
                self.body.push_str("\\trhdr");
            }
            for (column, columns, cell) in &cells {
                match cell {
                    Some(cell) if span(cell, "rowspan") > 1 => self.body.push_str("\\clvmgf"),
                    None => self.body.push_str("\\clvmrg"),
                    _ => {}
                }
                for side in ["t", "l", "b", "r"] {
                    let _ = write!(self.body, "\\clbrdr{side}\\brdrs\\brdrw10");
                }
                let _ = write!(self.body, "\\cellx{}", TABLE * (column + columns) / width);
            }
            self.body.push('\n');
            for (.., cell) in &cells {
                let inside = Place {
                    in_table: true,
                    bold: cell.is_some_and(|c| c.kind == NodeType::TableHeader),
                    align: cell.and_then(|c| string(c, "align")).map(str::to_owned),
                    ..Place::default()
                };
                let from = self.body.len();
                match cell {
                    Some(cell) => self.blocks(&cell.content, &inside),
                    None => self.open(&inside, 0, SIZE),
                }
                // The end of the cell is the end of its last paragraph.
                if self.body[from..].ends_with("\\par\n") {
                    self.body.truncate(self.body.len() - "\\par\n".len());
                }
                self.body.push_str("\\cell\n");
            }
            self.body.push_str("\\row\n");
        }
    }

    fn inlines(&mut self, nodes: &'a [Node]) {
        for node in nodes {
            match &node.kind {
                NodeType::Text => {
                    let text = node.text.as_deref().unwrap_or_default();
                    self.marked(&node.marks, |out| escape(text, out));
                }
                NodeType::HardBreak => self.body.push_str("\\line "),
                NodeType::FootnoteRef => self.note(node),
                NodeType::Variable => {
                    let key = string(node, "key").unwrap_or_default();
                    self.marked(&node.marks, |out| escape(&format!("{{{{{key}}}}}"), out));
                }
                _ => {
                    let mut text = String::new();
                    plain_text(node, &mut text);
                    self.marked(&node.marks, |out| escape(&text, out));
                }
            }
        }
    }

    fn note(&mut self, reference: &'a Node) {
        let id = string(reference, "id").unwrap_or_default();
        let note = self.doc.content.iter().find(|n| n.kind == NodeType::FootnoteContent && string(n, "id") == Some(id));
        let Some(note) = note.filter(|_| !self.seen_notes.contains(&id)) else { return };
        self.seen_notes.push(id);
        self.body.push_str("{\\super\\chftn}{\\footnote ");
        let from = self.body.len();
        if note.content.iter().all(|n| n.kind != NodeType::Paragraph) {
            self.inlines(&note.content);
        } else {
            self.blocks(&note.content, &Place::default());
        }
        if self.body[from..].ends_with("\\par\n") {
            self.body.truncate(self.body.len() - "\\par\n".len());
        }
        self.body.push('}');
    }

    fn marked(&mut self, marks: &[Mark], text: impl FnOnce(&mut String)) {
        let mut link = None;
        let mut words = String::new();
        for mark in marks {
            match mark.kind {
                MarkType::Bold => words.push_str("\\b"),
                MarkType::Italic => words.push_str("\\i"),
                MarkType::Underline => words.push_str("\\ul"),
                MarkType::Strike => words.push_str("\\strike"),
                MarkType::Code => words.push_str("\\f1"),
                MarkType::Highlight => words.push_str("\\highlight1\\cb1"),
                MarkType::Superscript => words.push_str("\\super"),
                MarkType::Subscript => words.push_str("\\sub"),
                MarkType::Link => {
                    link = match mark.attrs.get("href") {
                        Some(Value::String(href)) => Some(href.as_str()),
                        _ => None,
                    };
                }
                _ => {}
            }
        }
        if let Some(href) = link {
            self.body.push_str("{\\field{\\*\\fldinst HYPERLINK \"");
            escape(&href.replace('"', "%22"), &mut self.body);
            self.body.push_str("\"}{\\fldrslt ");
        }
        if words.is_empty() {
            text(&mut self.body);
        } else {
            self.body.push('{');
            self.body.push_str(&words);
            self.body.push(' ');
            text(&mut self.body);
            self.body.push('}');
        }
        if link.is_some() {
            self.body.push_str("}}");
        }
    }
}

/// Text in RTF, which is ASCII.
fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '\\' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\line "),
            '\t' => out.push_str("\\tab "),
            '\u{a0}' => out.push_str("\\~"),
            ' '..='~' => out.push(c),
            c if c.is_control() => {}
            c => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    let _ = write!(out, "\\u{} ", *unit as i16);
                }
            }
        }
    }
}
