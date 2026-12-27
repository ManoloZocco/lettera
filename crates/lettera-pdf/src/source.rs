//! From the document to the source for Typst.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use lettera_model::{Mark, MarkType, Node, NodeType, Value};

use crate::cards::{Background, Card, CardLook, Strip};
use crate::{Look, Options, PageNumbers, math};

const COMMON: &str = include_str!("looks/common.typ");
const CLASSIC: &str = include_str!("looks/classic.typ");
const MODERN: &str = include_str!("looks/modern.typ");
const CARDS: &str = include_str!("looks/cards.typ");

/// The source for Typst of a document. `has_picture` says if there is the file of a picture, and
/// `refused` are the formulas to leave as they are written and the pictures to leave out, by name.
pub(crate) fn source(
    doc: &Node,
    options: &Options,
    has_picture: &dyn Fn(&str) -> bool,
    diagrams: &HashMap<String, String>,
    refused: &HashSet<String>,
) -> String {
    let (look, font) = match options.look {
        Look::Classic => (CLASSIC, "Literata"),
        Look::Modern => (MODERN, "Inter"),
    };
    // After the one that the user wants, for the letters that it does not have.
    let fonts = options.font.iter().map(String::as_str).chain([font]);
    let fonts: String = fonts.map(|font| quoted(font) + ", ").collect();
    let mut out = format!(
        "#let doc-title = {}\n#let doc-lang = {}\n#let doc-size = {}pt\n#let doc-line-height = {}\n\
         #let doc-margin = {}pt\n#let doc-numbers = {}\n#let doc-paper = ({}pt, {}pt)\n\
         #let doc-font = ({fonts})\n",
        quoted(&options.title),
        quoted(&options.language),
        options.size,
        options.line_height,
        options.margin,
        match options.page_numbers {
            None => "none",
            Some(PageNumbers::Center) => "center",
            Some(PageNumbers::Right) => "right",
        },
        options.paper.0,
        options.paper.1,
    );
    out += &look.replace("#include-common\n", COMMON);
    let mut notes = HashMap::new();
    find_notes(doc, &mut notes);
    let mut writer = Writer {
        out,
        options,
        has_picture,
        notes,
        diagrams,
        refused,
        cited: HashSet::new(),
        on_cards: false,
    };
    writer.blocks(&doc.content);
    writer.out
}

/// The source of some cards: a page for each one.
pub(crate) fn cards(
    cards: &[Card],
    look: &CardLook,
    has_picture: &dyn Fn(&str) -> bool,
    diagrams: &HashMap<String, String>,
    refused: &HashSet<String>,
) -> String {
    let paint = |[r, g, b]: [u8; 3]| format!("rgb({r}, {g}, {b})");
    let fill = match look.background {
        Background::Plain(color) => paint(color),
        // For Typst the angle starts from the left.
        Background::Gradient { from, to, angle } => format!(
            "gradient.linear({}, {}, angle: {}deg, space: rgb)",
            paint(from),
            paint(to),
            (angle + 270.) % 360.
        ),
    };
    let mark = look.mark.as_ref().map_or("none".into(), |mark| {
        let place = match mark.place {
            (0, 0) => "center",
            (-1, -1) => "top + left",
            (1, -1) => "top + right",
            (-1, _) => "bottom + left",
            _ => "bottom + right",
        };
        format!("({}, {place}, {})", quoted(&mark.text), mark.opacity)
    });
    let [top, right, bottom, left] = look.margins;
    let mut out = format!(
        "#let doc-title = {}\n#let doc-lang = {}\n#let doc-size = 16pt\n#let doc-line-height = {}\n\
         #let doc-margin = 0pt\n#let doc-numbers = none\n#let doc-paper = ({}pt, {}pt)\n\
         #let doc-font = (\"Inter\",)\n#let doc-dark = {}\n#let doc-color = {}\n#let doc-fill = {fill}\n\
         #let doc-gap = {}pt\n#let doc-strip = ({}pt, {}pt, {}pt)\n#let doc-mark = {mark}\n\
         #let doc-inset = (top: {top}pt, right: {right}pt, bottom: {bottom}pt, left: {left}pt)\n",
        quoted(&look.title),
        quoted(&look.language),
        look.line_height,
        look.size.0,
        look.size.1,
        look.is_dark,
        paint(look.color),
        look.paragraph_gap,
        look.strip.0,
        look.strip.1,
        look.strip.2,
    );
    out += &CARDS.replace("#include-common\n", COMMON);
    let mut notes = HashMap::new();
    cards
        .iter()
        .for_each(|card| find_notes(&card.doc, &mut notes));
    let options = Options::default();
    let mut writer = Writer {
        out,
        options: &options,
        has_picture,
        notes,
        diagrams,
        refused,
        cited: HashSet::new(),
        on_cards: true,
    };
    let strip = |strip: &Option<Strip>| {
        strip.as_ref().map_or("none".into(), |strip| {
            let (number, left) = strip
                .number
                .as_ref()
                .map_or(("none".into(), false), |number| {
                    (quoted(&number.0), number.1)
                });
            let (text, font) = (quoted(&strip.text), quoted(&strip.font));
            format!("({text}, {font}, {number}, {left})")
        })
    };
    for card in cards {
        let start = format!(
            "#card({}pt, {}, {}, {}, {}, {})",
            card.size,
            quoted(&card.font),
            quoted(card.align.unwrap_or("left")),
            strip(&card.header),
            strip(&card.footer),
            card.doc
                .content
                .first()
                .is_some_and(|block| block.kind == NodeType::Heading),
        );
        writer.wrap(&start, &card.doc.content);
        writer.out.push('\n');
    }
    writer.out
}

/// The name that the file of a picture has for Typst, which knows the kind of the file from what
/// is in it.
pub(crate) fn picture_name(src: &str) -> String {
    let mut name = String::from("/picture-");
    for byte in src.bytes() {
        let _ = write!(name, "{byte:02x}");
    }
    name
}

pub(crate) fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            // They would end the string, or are not in any font.
            c if c.is_control() && c != '\t' && c != '\n' => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn string<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    match node.attrs.get(name)? {
        Value::String(value) if !value.is_empty() => Some(value),
        _ => None,
    }
}

fn number(node: &Node, name: &str) -> Option<f64> {
    match node.attrs.get(name)? {
        Value::Number(value) if value.is_finite() => Some(*value),
        Value::String(value) => value.trim_end_matches(['%', 'p', 'x']).parse().ok(),
        _ => None,
    }
}

/// A color of the web, for Typst. Only the forms that Lettera writes.
fn color(text: &str) -> Option<String> {
    if let Some(hex) = text.strip_prefix('#') {
        let good = matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit());
        return good.then(|| format!("rgb(\"#{hex}\")"));
    }
    let numbers = text.strip_prefix("rgb(")?.strip_suffix(')')?;
    let numbers: Vec<u8> = numbers
        .split(',')
        .map(|n| n.trim().parse().ok())
        .collect::<Option<_>>()?;
    match numbers[..] {
        [r, g, b] => Some(format!("rgb({r}, {g}, {b})")),
        _ => None,
    }
}

fn align(name: &str) -> Option<&'static str> {
    match name {
        "left" => Some("left"),
        "center" => Some("center"),
        "right" => Some("right"),
        "top" => Some("top"),
        "middle" => Some("horizon"),
        "bottom" => Some("bottom"),
        _ => None,
    }
}

fn span(cell: &Node, name: &str) -> usize {
    number(cell, name).unwrap_or(1.).clamp(1., 1000.) as usize
}

/// The widths of the columns of a table as wide as the page: the more text, the wider.
fn column_shares(rows: &[Node]) -> String {
    let mut shares: Vec<usize> = Vec::new();
    // The rows that the cells above still take, by column.
    let mut taken: Vec<usize> = Vec::new();
    for row in rows {
        let mut column = 0;
        for cell in &row.content {
            while taken.get(column).is_some_and(|rows| *rows > 0) {
                column += 1;
            }
            let end = column + span(cell, "colspan");
            if taken.len() < end {
                taken.resize(end, 0);
                shares.resize(end, SHORT);
            }
            let share = text_of(cell).chars().count() / (end - column);
            for i in column..end {
                taken[i] = span(cell, "rowspan");
                shares[i] = shares[i].max(share.min(LONG));
            }
            column = end;
        }
        taken
            .iter_mut()
            .for_each(|rows| *rows = rows.saturating_sub(1));
    }
    shares.iter().map(|share| format!("{share}fr, ")).collect()
}

/// Between these numbers of characters, a column with more text is wider.
const SHORT: usize = 8;
const LONG: usize = 40;

fn find_notes<'a>(node: &'a Node, notes: &mut HashMap<&'a str, &'a Node>) {
    if node.kind == NodeType::FootnoteContent
        && let Some(id) = string(node, "id")
    {
        notes.entry(id).or_insert(node);
    }
    for child in &node.content {
        find_notes(child, notes);
    }
}

/// What Typst could refuse, by name: the formulas (their LaTeX) and the pictures (their `src`).
pub(crate) fn find_doubtful<'a>(node: &'a Node, found: &mut HashMap<String, &'a Node>) {
    match node.kind {
        NodeType::MathInline | NodeType::MathBlock | NodeType::MermaidDiagram => {
            found.insert(text_of(node), node);
        }
        NodeType::Image => {
            found.insert(string(node, "src").unwrap_or("").into(), node);
        }
        _ => {}
    }
    for child in &node.content {
        find_doubtful(child, found);
    }
}

struct Writer<'a> {
    out: String,
    options: &'a Options,
    has_picture: &'a dyn Fn(&str) -> bool,
    /// The text of the notes, by their name.
    notes: HashMap<&'a str, &'a Node>,
    /// The formulas and the pictures that Typst does not take.
    refused: &'a HashSet<String>,
    /// The files of the diagrams, by their source.
    diagrams: &'a HashMap<String, String>,
    /// The notes that already have a number.
    cited: HashSet<&'a str>,
    /// The notes stay where they are in the text: a card has no bottom of the page for them.
    on_cards: bool,
}

impl<'a> Writer<'a> {
    fn blocks(&mut self, nodes: &'a [Node]) {
        for node in nodes {
            self.block(node);
            self.out.push('\n');
        }
    }

    /// `#name(arguments)[blocks]`
    fn wrap(&mut self, start: &str, nodes: &'a [Node]) {
        self.out += start;
        self.out.push('[');
        self.blocks(nodes);
        self.out.push(']');
    }

    fn block(&mut self, node: &'a Node) {
        match &node.kind {
            NodeType::Paragraph => self.paragraph(node),
            NodeType::Heading => {
                let level = number(node, "level").unwrap_or(1.).clamp(1., 6.);
                let start = format!("#heading(level: {level})");
                self.aligned(node, &start);
            }
            NodeType::Blockquote => self.wrap("#quotation", &node.content),
            NodeType::BulletList => self.list("#list", node),
            NodeType::OrderedList => {
                let start = number(node, "start").unwrap_or(1.).clamp(0., 1e9);
                self.list(&format!("#enum(start: {start})"), node);
            }
            NodeType::TaskList => {
                for item in &node.content {
                    let done = item.attrs.get("checked") == Some(&Value::Bool(true));
                    self.wrap(&format!("#task({done})"), &item.content);
                }
            }
            NodeType::Table => self.table(node),
            NodeType::CodeBlock => {
                let language = string(node, "language").map_or("none".into(), quoted);
                let text = quoted(&text_of(node));
                let _ = write!(self.out, "#raw(block: true, lang: {language}, {text})");
            }
            NodeType::MathBlock => {
                let formula = self.math(node, true);
                let fitted = if formula.starts_with("raw(") {
                    "formula"
                } else {
                    "equation"
                };
                let _ = write!(self.out, "#{fitted}({formula})");
            }
            NodeType::MermaidDiagram => {
                let source = text_of(node);
                let drawn = self.diagrams.get(&source);
                let _ = match drawn.filter(|_| !self.refused.contains(&source)) {
                    Some(name) => write!(self.out, "#picture({}, auto, none)", quoted(name)),
                    None => write!(self.out, "#formula(raw({}))", quoted(&source)),
                };
            }
            NodeType::Callout => {
                let color = match string(node, "type").unwrap_or("info") {
                    "tip" | "success" => "#22c55e",
                    "warning" | "caution" => "#f59e0b",
                    "error" | "danger" => "#ef4444",
                    "important" => "#8b5cf6",
                    _ => "#3b82f6",
                };
                self.wrap(&format!("#callout(rgb(\"{color}\"))"), &node.content);
            }
            NodeType::Image => self.image(node),
            NodeType::HorizontalRule => self.out += "#divider",
            NodeType::Other(name) if name == "pageBreak" => self.out += "#pagebreak(weak: true)",
            NodeType::LayoutRow => {
                let columns = node.content.iter().map(|column| {
                    let share = number(column, "width").unwrap_or(50.).clamp(1., 100.);
                    format!("{share}fr, ")
                });
                let columns: String = columns.collect();
                let _ = write!(self.out, "#columns-row(({columns}))");
                for column in &node.content {
                    self.wrap("", &column.content);
                }
            }
            NodeType::FootnoteContent if self.on_cards => {
                let _ = write!(self.out, "#note({})[", number(node, "index").unwrap_or(1.));
                self.inline(&node.content);
                self.out.push(']');
            }
            // They are at the bottom of the page where they are cited.
            NodeType::FootnoteContent => {}
            _ => self.blocks(&node.content),
        }
    }

    fn paragraph(&mut self, node: &'a Node) {
        if node.content.is_empty() {
            // An empty line that someone left stays.
            self.out += "#par[#sym.zws]";
        } else {
            self.aligned(node, "#par");
        }
    }

    /// A block of text, with its alignment.
    fn aligned(&mut self, node: &'a Node, start: &str) {
        let align = match string(node, "textAlign") {
            Some("justify") => {
                self.out += "#[#set par(justify: true)\n";
                Some("")
            }
            Some(name) => align(name).inspect(|align| {
                let _ = writeln!(
                    self.out,
                    "#align({align})[#set par(first-line-indent: 0pt, justify: false)"
                );
            }),
            None => None,
        };
        self.out += start;
        self.out.push('[');
        self.inline(&node.content);
        self.out.push(']');
        if align.is_some() {
            self.out.push(']');
        }
    }

    fn list(&mut self, start: &str, node: &'a Node) {
        self.out += "#plain[";
        self.out += start;
        for item in &node.content {
            self.wrap("", &item.content);
        }
        self.out.push(']');
    }

    fn table(&mut self, node: &'a Node) {
        let rows = &node.content;
        let columns = column_shares(rows);
        let line = string(node, "borderColor").and_then(color);
        let borders = match string(node, "borderStyle") {
            Some("none") => "none",
            Some("horizontal") => "horizontal",
            _ => "all",
        };
        let _ = writeln!(
            self.out,
            "#cells({}, {}pt, \"{borders}\", {}pt, ({columns}), align: {} + {},",
            line.as_deref().unwrap_or("rule"),
            number(node, "borderWidth").unwrap_or(1.).clamp(0., 20.) * 0.6,
            number(node, "padding").unwrap_or(8.).clamp(0., 60.) * 0.75,
            string(node, "align").and_then(align).unwrap_or("left"),
            string(node, "valign").and_then(align).unwrap_or("top"),
        );
        let is_header = |row: &Node| {
            let mut cells = row.content.iter();
            cells.all(|cell| cell.kind == NodeType::TableHeader && span(cell, "rowspan") == 1)
        };
        for (i, row) in rows.iter().enumerate() {
            // The first row comes back at the top of every page.
            let repeated = i == 0 && rows.len() > 1 && is_header(row);
            if repeated {
                self.out += "table.header(";
            }
            for cell in &row.content {
                let _ = write!(
                    self.out,
                    "table.cell(colspan: {}, rowspan: {}",
                    span(cell, "colspan"),
                    span(cell, "rowspan")
                );
                let header = cell.kind == NodeType::TableHeader;
                let fill = string(cell, "backgroundColor").and_then(color);
                if let Some(fill) = fill.or(header.then(|| "surface".into())) {
                    let _ = write!(self.out, ", fill: {fill}");
                }
                if let Some(align) = string(cell, "align").and_then(align) {
                    let _ = write!(self.out, ", align: {align}");
                }
                self.out += ")[";
                if header {
                    self.out += "#set text(weight: \"semibold\")\n";
                }
                self.blocks(&cell.content);
                self.out += "],\n";
            }
            if repeated {
                self.out += "),\n";
            }
        }
        self.out.push(')');
    }

    fn image(&mut self, node: &Node) {
        let src = string(node, "src")
            .filter(|src| (self.has_picture)(src) && !self.refused.contains(*src));
        let name = src.map_or("none".into(), |src| quoted(&picture_name(src)));
        let width = match (string(node, "widthPreset"), number(node, "width")) {
            (Some("full" | "wide"), _) => "100%".into(),
            (_, Some(share)) => format!("{}%", share.clamp(1., 100.)),
            _ => "auto".into(),
        };
        let alt = string(node, "alt").filter(|_| src.is_none());
        let caption = string(node, "caption").or(alt);
        let caption = caption.map_or("none".into(), quoted);
        let _ = write!(self.out, "#picture({name}, {width}, {caption})");
    }

    fn inline(&mut self, nodes: &'a [Node]) {
        for node in nodes {
            match &node.kind {
                NodeType::Text => self.text(node.text.as_deref().unwrap_or(""), &node.marks),
                NodeType::HardBreak => self.out += "#linebreak()",
                NodeType::Variable => {
                    let key = string(node, "key").unwrap_or("");
                    let value = self.options.variables.get(key);
                    let value = value.cloned().unwrap_or_else(|| format!("{{{{{key}}}}}"));
                    self.text(&value, &node.marks);
                }
                NodeType::FootnoteRef => self.note(node),
                NodeType::MathInline => {
                    let formula = self.math(node, false);
                    let _ = write!(self.out, "#{formula};");
                }
                _ => self.inline(&node.content),
            }
        }
    }

    fn math(&self, node: &Node, block: bool) -> String {
        let latex = text_of(node);
        if self.refused.contains(&latex) || latex.trim().is_empty() {
            format!("raw({})", quoted(&latex))
        } else {
            math::expression(&latex, block)
        }
    }

    fn note(&mut self, node: &'a Node) {
        let id = string(node, "id").unwrap_or("");
        let Some(content) = self.notes.get(id).copied() else {
            return;
        };
        if self.on_cards {
            let index = number(content, "index").unwrap_or(1.);
            let _ = write!(self.out, "#super[{index}]");
            return;
        }
        let label = quoted(&picture_name(id));
        if self.cited.insert(id) {
            self.out += "#[#footnote[";
            self.inline(&content.content);
            let _ = write!(self.out, "]#label({label})]");
        } else {
            let _ = write!(self.out, "#footnote(label({label}))");
        }
    }

    fn text(&mut self, text: &str, marks: &[Mark]) {
        let mut open = 0;
        let mut code = false;
        for mark in marks {
            let attr = |name: &str| match mark.attrs.get(name) {
                Some(Value::String(value)) => Some(value.as_str()),
                _ => None,
            };
            let start = match mark.kind {
                MarkType::Bold => "#strong".into(),
                MarkType::Italic => "#emph".into(),
                MarkType::Underline => "#underline".into(),
                MarkType::Strike => "#strike".into(),
                MarkType::Superscript => "#super".into(),
                MarkType::Subscript => "#sub".into(),
                MarkType::Highlight => match attr("color").and_then(color) {
                    Some(color) => format!("#highlight(fill: {color})"),
                    None => "#highlight".into(),
                },
                MarkType::TextStyle => match attr("color").and_then(color) {
                    Some(color) => format!("#text(fill: {color})"),
                    None => continue,
                },
                MarkType::Link => match attr("href").filter(|href| !href.is_empty()) {
                    Some(href) => format!("#link({})", quoted(href)),
                    None => continue,
                },
                MarkType::Code => {
                    code = true;
                    continue;
                }
                _ => continue,
            };
            self.out += &start;
            self.out.push('[');
            open += 1;
        }
        if code {
            let _ = write!(self.out, "#raw({})", quoted(text));
        } else {
            self.out.push('#');
            self.out += &quoted(text);
        }
        // Without the semicolon, a bracket after it would be its argument.
        self.out.push(';');
        self.out.extend(std::iter::repeat_n(']', open));
    }
}

pub(crate) fn text_of(node: &Node) -> String {
    let own = node.text.clone().unwrap_or_default();
    node.content.iter().fold(own, |all, n| all + &text_of(n))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_list_starts_from_its_number() {
        let doc = lettera_formats::markdown::read("7. a\n8. b\n", None).unwrap();
        let source = source(
            &doc,
            &Options::default(),
            &|_| false,
            &HashMap::new(),
            &HashSet::new(),
        );
        assert!(source.contains("#enum(start: 7)"), "{source}");
    }

    #[test]
    fn a_note_can_be_only_a_formula() {
        let doc =
            lettera_formats::markdown::read("Uno[^1] e due.\n\n[^1]: $E=mc^2$\n", None).unwrap();
        let source = source(
            &doc,
            &Options::default(),
            &|_| false,
            &HashMap::new(),
            &HashSet::new(),
        );
        assert!(
            source.contains("#footnote[") && !source.contains("#footnote[]"),
            "{source}"
        );
    }
}
