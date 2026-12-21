//! The walk over the document: the body of `content.xml`, and the styles and pictures that it asks for.
//!
//! The methods append to one buffer. A style is asked for before the text that it applies to is written,
//! in the same order as in the TypeScript.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use lettera_model::{MarkType, Node, NodeType, Value};

use crate::export::{
    callout_color, content_width_twips, footnote_paragraphs, image_display_size, image_placeholder, is_object_member,
    parse_css_color, px_to_cm, text_of, twips_to_cm, ExportImage, ExportOptions, FootnotePlan,
};
use crate::js::{self, math_max, math_min};

use super::parts::{cm, esc, odf_text, start_attribute};
use super::styles::{ParaProps, Registry, TextProp, TextProps};
use super::Error;

const LIST_STEP_CM: f64 = 0.635;
const QUOTE_INDENT_CM: f64 = 1.0;
const MAX_LIST_LEVEL: usize = 10;
const BULLETS: [&str; 3] = ["•", "◦", "▪"];
const ORDERED_FORMATS: [&str; 3] = ["1", "a", "i"];
/// Above this many cells a table is refused: the TypeScript runs out of memory long before writing it.
const MAX_TABLE_CELLS: f64 = 4_000_000.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ListKind {
    Bullet,
    Ordered,
    Task,
}

fn list_kind(node: &Node) -> Option<ListKind> {
    match node.kind {
        NodeType::BulletList => Some(ListKind::Bullet),
        NodeType::OrderedList => Some(ListKind::Ordered),
        NodeType::TaskList => Some(ListKind::Task),
        _ => None,
    }
}

/// What the surrounding blocks decide for a block.
#[derive(Clone, Default)]
struct Env {
    margin_left_cm: f64,
    border: Option<String>,
    background: Option<&'static str>,
    bold: bool,
    /// Inside a list item the list style owns the indentation.
    in_list: bool,
    width_cm: f64,
}

/// What the walk gives: the parts of `content.xml` and the pictures of the package.
pub(super) struct Written<'a> {
    pub(super) body: String,
    pub(super) automatic_styles: String,
    /// Path in the package and picture, in the order of first use.
    pub(super) pictures: Vec<(String, &'a ExportImage)>,
}

struct Writer<'a> {
    options: &'a ExportOptions,
    footnotes: FootnotePlan<'a>,
    para_styles: Registry<String>,
    text_styles: Registry<TextProps>,
    table_styles: String,
    list_styles: String,
    list_count: usize,
    pictures: Vec<(String, &'a ExportImage)>,
    picture_paths: HashMap<&'a str, usize>,
    table_count: usize,
    frame_count: usize,
    pending_break: bool,
    out: String,
}

pub(super) fn write<'a>(doc: &'a Node, options: &'a ExportOptions) -> Result<Written<'a>, Error> {
    let mut w = Writer {
        options,
        footnotes: FootnotePlan::new(doc),
        para_styles: Registry::new('P'),
        text_styles: Registry::new('T'),
        table_styles: String::new(),
        list_styles: String::new(),
        list_count: 0,
        pictures: Vec::new(),
        picture_paths: HashMap::new(),
        table_count: 0,
        frame_count: 0,
        pending_break: false,
        out: String::new(),
    };
    let width_cm = twips_to_cm(f64::from(content_width_twips(options.margins)));
    w.blocks(&doc.content, &Env { width_cm, ..Env::default() })?;
    if w.out.is_empty() {
        w.out.push_str("<text:p/>");
    }

    let mut automatic_styles = [w.para_styles.xml(), w.text_styles.xml(), &w.table_styles, &w.list_styles].concat();
    // Writer only applies cell styles found among the automatic ones.
    if w.table_count > 0 {
        automatic_styles.push_str(
            "<style:style style:name=\"Cell\" style:family=\"table-cell\"><style:table-cell-properties \
             fo:padding=\"0.1cm\" fo:border=\"0.5pt solid #000000\"/></style:style>\
             <style:style style:name=\"CellHead\" style:family=\"table-cell\"><style:table-cell-properties \
             fo:padding=\"0.1cm\" fo:border=\"0.5pt solid #000000\" fo:background-color=\"#F2F2F2\"/></style:style>",
        );
    }
    Ok(Written { body: w.out, automatic_styles, pictures: w.pictures })
}

fn align(value: Option<&Value>) -> Option<&'static str> {
    match value {
        Some(Value::String(v)) => match v.as_str() {
            "center" => Some("center"),
            "right" => Some("end"),
            "justify" => Some("justify"),
            _ => None,
        },
        _ => None,
    }
}

/// What a quotation or a callout decides for its blocks.
#[inline(never)]
fn frame_env(node: &Node, env: &Env) -> Env {
    let (border, background) = if node.kind == NodeType::Callout {
        (format!("0.1cm solid #{}", callout_color(node.attrs.get("type"))), Some("F8F8F8"))
    } else {
        ("0.06cm solid #999999".to_owned(), env.background)
    };
    Env {
        margin_left_cm: env.margin_left_cm + QUOTE_INDENT_CM,
        border: Some(border),
        background,
        width_cm: env.width_cm - QUOTE_INDENT_CM,
        ..*env
    }
}

/// The cells of a row, whatever else is in it.
fn cells_of(row: &Node) -> impl Iterator<Item = &Node> {
    row.content.iter().filter(|c| matches!(c.kind, NodeType::TableCell | NodeType::TableHeader))
}

fn is_header_row(row: &Node) -> bool {
    cells_of(row).next().is_some() && cells_of(row).all(|c| c.kind == NodeType::TableHeader)
}

/// `Math.max(1, Number(value) || 1)`: the span of a cell, which may be any number.
fn span_of(value: Option<&Value>) -> f64 {
    let n = js::to_number(value);
    math_max(1.0, if n == 0.0 || n.is_nan() { 1.0 } else { n })
}

/// A non-empty string value of an attribute that the export writes as text: any other truthy value makes
/// the TypeScript fail.
fn text_attribute<'n>(node: &'n Node, name: &'static str) -> Result<Option<&'n str>, Error> {
    match node.attrs.get(name) {
        Some(Value::String(s)) if !s.is_empty() => Ok(Some(s)),
        Some(v) if js::is_truthy(v) => Err(Error::InvalidAttribute(name)),
        _ => Ok(None),
    }
}

impl<'a> Writer<'a> {
    // ── Styles ────────────────────────────────────────────

    /// The style to put on a body paragraph, consuming a pending page break.
    fn p_style(&mut self, mut props: ParaProps, env: &Env) -> String {
        if !env.in_list {
            if env.margin_left_cm != 0.0 && !env.margin_left_cm.is_nan() {
                props.margin_left_cm = Some(env.margin_left_cm);
            }
            props.border.clone_from(&env.border);
            props.background = env.background;
        }
        if self.pending_break {
            props.break_before = true;
            self.pending_break = false;
        }
        if props.is_plain() {
            return props.parent;
        }
        self.para_styles.name(props.key(), |name, _| props.xml(name))
    }

    fn paragraph_open(&mut self, tag: &str, props: ParaProps, env: &Env) {
        let style = self.p_style(props, env);
        self.out.extend(["<", tag, " text:style-name=\"", &style, "\">"]);
    }

    fn t_style(&mut self, props: TextProps) -> Option<String> {
        if props.is_empty() {
            return None;
        }
        Some(self.text_styles.name(props, |name, p| p.xml(name)))
    }

    /// A run of text in its style.
    fn span(&mut self, text: &str, props: TextProps) {
        match self.t_style(props) {
            Some(style) => {
                self.out.extend(["<text:span text:style-name=\"", &style, "\">"]);
                odf_text(&mut self.out, text, false);
                self.out.push_str("</text:span>");
            }
            None => odf_text(&mut self.out, text, false),
        }
    }

    fn list_style(&mut self, kinds: &[ListKind], offset_cm: f64) -> String {
        self.list_count += 1;
        let name = format!("L{}", self.list_count);
        let out = &mut self.list_styles;
        out.extend(["<text:list-style style:name=\"", &name, "\">"]);
        for i in 0..MAX_LIST_LEVEL {
            let kind = kinds.get(i).or_else(|| kinds.last()).copied().unwrap_or(ListKind::Bullet);
            let position = cm(offset_cm + LIST_STEP_CM * (i + 2) as f64);
            let level = i + 1;
            let props = format!(
                "<style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\">\
                 <style:list-level-label-alignment text:label-followed-by=\"listtab\" \
                 text:list-tab-stop-position=\"{position}\" fo:text-indent=\"-{}\" fo:margin-left=\"{position}\"/>\
                 </style:list-level-properties>",
                cm(LIST_STEP_CM)
            );
            match kind {
                ListKind::Bullet => out.push_str(&format!(
                    "<text:list-level-style-bullet text:level=\"{level}\" text:bullet-char=\"{}\">{props}\
                     </text:list-level-style-bullet>",
                    BULLETS[i % BULLETS.len()]
                )),
                // No label: the checkbox is part of the text.
                ListKind::Task => out.push_str(&format!(
                    "<text:list-level-style-number text:level=\"{level}\" style:num-format=\"\">{props}\
                     </text:list-level-style-number>"
                )),
                ListKind::Ordered => out.push_str(&format!(
                    "<text:list-level-style-number text:level=\"{level}\" style:num-suffix=\".\" \
                     style:num-format=\"{}\">{props}</text:list-level-style-number>",
                    ORDERED_FORMATS[i % ORDERED_FORMATS.len()]
                )),
            }
        }
        out.push_str("</text:list-style>");
        name
    }

    // ── Blocks ────────────────────────────────────────────

    fn blocks(&mut self, nodes: &'a [Node], env: &Env) -> Result<(), Error> {
        nodes.iter().try_for_each(|n| self.block(n, env))
    }

    /// Only chooses who writes the block. Nested blocks come back here at every level, and the variables of
    /// all the arms would take stack at each of them: what needs any is in a function of its own.
    fn block(&mut self, node: &'a Node, env: &Env) -> Result<(), Error> {
        match &node.kind {
            NodeType::Paragraph => self.body_text(&node.content, align(node.attrs.get("textAlign")), env)?,
            NodeType::Heading => self.heading(node, env)?,
            NodeType::BulletList | NodeType::OrderedList | NodeType::TaskList => self.list(node, env, false)?,
            NodeType::Blockquote | NodeType::Callout => self.framed(node, env)?,
            NodeType::CodeBlock | NodeType::MermaidDiagram | NodeType::MathBlock => self.code(node, env),
            NodeType::Table => {
                // A list item cannot hold a table: keep its text instead of breaking the file.
                if env.in_list {
                    self.table_as_paragraphs(node, env);
                } else {
                    self.table(node, env)?;
                }
            }
            NodeType::Image => self.image(node, env)?,
            NodeType::HorizontalRule => self.rule(env),
            NodeType::FootnoteContent => {
                if !self.footnotes.is_referenced(node) {
                    self.loose_note(node, env)?;
                }
            }
            NodeType::LayoutRow | NodeType::LayoutColumn => self.blocks(&node.content, env)?,
            NodeType::Other(name) if name == "pageBreak" => self.pending_break = true,
            _ => {
                if node.content.iter().any(|c| matches!(c.kind, NodeType::Text | NodeType::HardBreak)) {
                    self.body_text(&node.content, None, env)?;
                } else {
                    self.blocks(&node.content, env)?;
                }
            }
        }
        Ok(())
    }

    #[inline(never)]
    fn body_text(&mut self, nodes: &'a [Node], align: Option<&'static str>, env: &Env) -> Result<(), Error> {
        self.paragraph_open("text:p", ParaProps { align, ..ParaProps::new("Text_20_body") }, env);
        self.inline(nodes, env, false)?;
        self.out.push_str("</text:p>");
        Ok(())
    }

    #[inline(never)]
    fn heading(&mut self, node: &'a Node, env: &Env) -> Result<(), Error> {
        let level = js::to_number(node.attrs.get("level"));
        let level = if level == 0.0 || level.is_nan() { 1.0 } else { level };
        let level = js::number_to_string(math_min(math_max(level, 1.0), 6.0));
        let parent = format!("Heading_20_{level}");
        let props = ParaProps { align: align(node.attrs.get("textAlign")), ..ParaProps::new(&parent) };
        let style = self.p_style(props, env);
        self.out.extend(["<text:h text:style-name=\"", &style, "\" text:outline-level=\"", &level, "\">"]);
        self.inline(&node.content, env, false)?;
        self.out.push_str("</text:h>");
        Ok(())
    }

    /// A quotation or a callout: its blocks, indented and with a line at their left.
    fn framed(&mut self, node: &'a Node, env: &Env) -> Result<(), Error> {
        let inner = frame_env(node, env);
        self.blocks(&node.content, &inner)
    }

    #[inline(never)]
    fn code(&mut self, node: &Node, env: &Env) {
        self.paragraph_open("text:p", ParaProps::new("Preformatted_20_Text"), env);
        let text = text_of(node);
        odf_text(&mut self.out, text.strip_suffix('\n').unwrap_or(&text), true);
        self.out.push_str("</text:p>");
    }

    #[inline(never)]
    fn rule(&mut self, env: &Env) {
        let style = self.p_style(ParaProps::new("Horizontal_20_Line"), env);
        self.out.extend(["<text:p text:style-name=\"", &style, "\"/>"]);
    }

    /// A note that nothing references stays in the body, with its number in front.
    #[inline(never)]
    fn loose_note(&mut self, node: &'a Node, env: &Env) -> Result<(), Error> {
        let index = js::to_number(node.attrs.get("index"));
        let index = if index == 0.0 || index.is_nan() { 1.0 } else { index };
        for (i, inline) in footnote_paragraphs(node).into_iter().enumerate() {
            self.paragraph_open("text:p", ParaProps::new("Text_20_body"), env);
            if i == 0 {
                let label = format!("{}. ", js::number_to_string(index));
                self.span(&label, TextProps::of([TextProp::Position("super")]));
            }
            self.inline(inline, env, false)?;
            self.out.push_str("</text:p>");
        }
        Ok(())
    }

    /// The kind of list found first at each depth, so one style can describe them all.
    fn list_kinds(node: &Node, depth: usize, kinds: &mut Vec<ListKind>) {
        if let Some(kind) = list_kind(node) {
            // The depth grows by one at each list, so there is never a gap.
            if kinds.len() == depth {
                kinds.push(kind);
            }
            for child in node.content.iter().flat_map(|item| &item.content) {
                Self::list_kinds(child, depth + 1, kinds);
            }
        }
    }

    fn list(&mut self, node: &'a Node, env: &Env, nested: bool) -> Result<(), Error> {
        // Nested lists inherit the outer list's style, which knows every level.
        if nested {
            self.out.push_str("<text:list>");
        } else {
            let mut kinds = Vec::new();
            Self::list_kinds(node, 0, &mut kinds);
            let style = self.list_style(&kinds, env.margin_left_cm);
            self.out.extend(["<text:list text:style-name=\"", &style, "\">"]);
        }
        let item_env = Env { in_list: true, ..env.clone() };
        let start = js::to_number(node.attrs.get("start"));
        for (index, item) in node.content.iter().enumerate() {
            let numbered_from = (index == 0 && node.kind == NodeType::OrderedList).then_some(start);
            self.out.push_str("<text:list-item");
            start_attribute(&mut self.out, numbered_from);
            self.out.push('>');
            let empty = self.out.len();
            let mut first = true;
            for child in &item.content {
                if list_kind(child).is_some() {
                    self.list(child, &item_env, true)?;
                } else if child.kind == NodeType::Paragraph && first && node.kind == NodeType::TaskList {
                    let checked = item.attrs.get("checked") == Some(&Value::Bool(true));
                    let align = align(child.attrs.get("textAlign"));
                    let props = ParaProps { align, ..ParaProps::new("Text_20_body") };
                    self.paragraph_open("text:p", props, &item_env);
                    self.out.push_str(if checked { "☑ " } else { "☐ " });
                    self.inline(&child.content, &item_env, false)?;
                    self.out.push_str("</text:p>");
                } else {
                    self.block(child, &item_env)?;
                }
                first = false;
            }
            if self.out.len() == empty {
                self.out.push_str("<text:p/>");
            }
            self.out.push_str("</text:list-item>");
        }
        self.out.push_str("</text:list>");
        Ok(())
    }

    fn table_as_paragraphs(&mut self, node: &Node, env: &Env) {
        for row in &node.content {
            let text: Vec<String> = row.content.iter().map(|cell| esc(&text_of(cell)).into_owned()).collect();
            self.paragraph_open("text:p", ParaProps::new("Text_20_body"), env);
            self.out.push_str(&text.join(" | "));
            self.out.push_str("</text:p>");
        }
    }

    fn table(&mut self, node: &'a Node, env: &Env) -> Result<(), Error> {
        let rows: Vec<&'a Node> = node.content.iter().filter(|r| r.kind == NodeType::TableRow).collect();
        let Some(first_row) = rows.first() else { return Ok(()) };
        self.table_count += 1;
        let name = format!("Table{}", self.table_count);

        // Column widths, as in the DOCX writer: TipTap pixel widths scaled to the column.
        let mut pixel_widths: Vec<Option<f64>> = Vec::new();
        for cell in &first_row.content {
            let span = span_of(cell.attrs.get("colspan"));
            if pixel_widths.len() as f64 + span > MAX_TABLE_CELLS {
                return Err(Error::TableTooLarge);
            }
            let widths = match cell.attrs.get("colwidth") {
                Some(Value::Array(w)) => w.as_slice(),
                _ => &[],
            };
            let mut i = 0;
            while (i as f64) < span {
                let w = widths.get(i).map_or(f64::NAN, |v| js::to_number(Some(v)));
                pixel_widths.push((w.is_finite() && w > 0.0).then_some(w));
                i += 1;
            }
        }
        // Rows may be wider than the first one; the grid must fit the widest.
        let mut columns = pixel_widths.len() as f64;
        for row in &rows {
            let width = row.content.iter().fold(0.0, |sum, c| sum + span_of(c.attrs.get("colspan")));
            columns = math_max(columns, width);
        }
        let columns = math_max(1.0, columns);
        if columns * rows.len() as f64 > MAX_TABLE_CELLS {
            return Err(Error::TableTooLarge);
        }
        // A fractional `colspan` can give a fractional number of columns.
        if columns.fract() != 0.0 {
            return Err(Error::InvalidAttribute("colspan"));
        }
        pixel_widths.resize(columns as usize, None);
        let known: Vec<f64> = pixel_widths.iter().copied().flatten().collect();
        let fallback = if known.is_empty() { 1.0 } else { sum(&known) / known.len() as f64 };
        let raw: Vec<f64> = pixel_widths.iter().map(|w| w.unwrap_or(fallback)).collect();
        let total = sum(&raw);
        let table_width = math_max(2.5, env.width_cm);
        let widths: Vec<f64> = raw.iter().map(|w| (w / total) * table_width).collect();

        self.table_style(&name, table_width, &widths, env);
        self.out.extend(["<table:table table:name=\"", &name, "\" table:style-name=\"", &name, "\">"]);
        for i in 1..=widths.len() {
            self.out.push_str(&format!("<table:table-column table:style-name=\"{name}.C{i}\"/>"));
        }
        self.table_rows(&rows, columns, &widths)?;
        self.out.push_str("</table:table>");
        Ok(())
    }

    fn table_style(&mut self, name: &str, table_width: f64, widths: &[f64], env: &Env) {
        let out = &mut self.table_styles;
        out.push_str(&format!(
            "<style:style style:name=\"{name}\" style:family=\"table\"><style:table-properties style:width=\"{}\" \
             table:align=\"left\"",
            cm(table_width)
        ));
        if env.margin_left_cm != 0.0 && !env.margin_left_cm.is_nan() {
            out.push_str(&format!(" fo:margin-left=\"{}\"", cm(env.margin_left_cm)));
        }
        out.push_str(" fo:margin-bottom=\"0.2cm\"");
        if self.pending_break {
            out.push_str(" fo:break-before=\"page\"");
        }
        self.pending_break = false;
        out.push_str("/></style:style>");
        for (i, w) in widths.iter().enumerate() {
            out.push_str(&format!(
                "<style:style style:name=\"{name}.C{}\" style:family=\"table-column\">\
                 <style:table-column-properties style:column-width=\"{}\"/></style:style>",
                i + 1,
                cm(*w)
            ));
        }
    }

    /// The rows. Column positions are numbers, not indices: a fractional `colspan` moves them off the grid,
    /// as in the TypeScript.
    fn table_rows(&mut self, rows: &[&'a Node], columns: f64, widths: &[f64]) -> Result<(), Error> {
        // Positions already taken by row spans from rows above.
        let mut covered: HashSet<(usize, u64)> = HashSet::new();
        let header_rows = rows.iter().take_while(|row| is_header_row(row)).count();
        if header_rows > 0 {
            self.out.push_str("<table:table-header-rows>");
        }
        for (r, row) in rows.iter().enumerate() {
            let is_covered = |covered: &HashSet<(usize, u64)>, col: f64| covered.contains(&(r, col.to_bits()));
            let mut col = 0.0_f64;
            self.out.push_str("<table:table-row>");
            for cell in cells_of(row) {
                while col < columns && is_covered(&covered, col) {
                    self.out.push_str("<table:covered-table-cell/>");
                    col += 1.0;
                }
                if col >= columns {
                    break;
                }
                let colspan = math_min(span_of(cell.attrs.get("colspan")), columns - col);
                let rowspan = math_min(span_of(cell.attrs.get("rowspan")), (rows.len() - r) as f64);
                // The row itself needs no marks: the column only moves forward.
                let mut dr = 1;
                while (dr as f64) < rowspan {
                    let mut dc = 0;
                    while (dc as f64) < colspan {
                        covered.insert((r + dr, (col + dc as f64).to_bits()));
                        dc += 1;
                    }
                    dr += 1;
                }
                let is_head = cell.kind == NodeType::TableHeader;
                let from = (col as usize).min(widths.len());
                let to = ((col + colspan) as usize).clamp(from, widths.len());
                let cell_width = sum(&widths[from..to]);
                let env = Env { width_cm: math_max(1.0, cell_width - 0.2), bold: is_head, ..Env::default() };
                let style = if is_head { "CellHead" } else { "Cell" };
                self.out.extend([
                    "<table:table-cell table:style-name=\"",
                    style,
                    "\" office:value-type=\"string\"",
                ]);
                for (what, span) in [("columns", colspan), ("rows", rowspan)] {
                    if span > 1.0 {
                        let span = js::number_to_string(span);
                        self.out.extend([" table:number-", what, "-spanned=\"", &span, "\""]);
                    }
                }
                self.out.push('>');
                let empty = self.out.len();
                self.blocks(&cell.content, &env)?;
                if self.out.len() == empty {
                    self.out.push_str("<text:p/>");
                }
                self.out.push_str("</table:table-cell>");
                // The cells a column span swallows follow it as covered cells.
                let mut dc = 1;
                while (dc as f64) < colspan {
                    self.out.push_str("<table:covered-table-cell/>");
                    dc += 1;
                }
                col += colspan;
            }
            while col < columns {
                self.out.push_str(if is_covered(&covered, col) {
                    "<table:covered-table-cell/>"
                } else {
                    "<table:table-cell table:style-name=\"Cell\" office:value-type=\"string\"><text:p/>\
                     </table:table-cell>"
                });
                col += 1.0;
            }
            self.out.push_str("</table:table-row>");
            if r + 1 == header_rows {
                self.out.push_str("</table:table-header-rows>");
            }
        }
        Ok(())
    }

    #[inline(never)]
    fn image(&mut self, node: &'a Node, env: &Env) -> Result<(), Error> {
        let found = match node.attrs.get("src") {
            Some(Value::String(src)) if !src.is_empty() => {
                self.options.images.get_key_value(src).map(|(k, v)| (k.as_str(), v))
            }
            _ => None,
        };
        let centred = |parent| ParaProps { align: Some("center"), ..ParaProps::new(parent) };
        let Some((src, image)) = found else {
            self.paragraph_open("text:p", centred("Text_20_body"), env);
            let props = TextProps::of([TextProp::Italic, TextProp::Color("888888".to_owned())]);
            self.span(&image_placeholder(node), props);
            self.out.push_str("</text:p>");
            return Ok(());
        };
        let caption = text_attribute(node, "caption")?;
        let path = match self.picture_paths.get(src) {
            Some(&i) => self.pictures[i].0.clone(),
            None => {
                let path = format!("Pictures/image{}.{}", self.pictures.len() + 1, image.kind.extension());
                self.picture_paths.insert(src, self.pictures.len());
                self.pictures.push((path.clone(), image));
                path
            }
        };
        let (width, height) = image_display_size(node, image, (env.width_cm / 2.54) * 96.0);
        let alt: Cow<str> = match text_attribute(node, "alt")? {
            Some(alt) => alt.into(),
            None => caption.unwrap_or_default().into(),
        };
        self.frame_count += 1;
        let mut frame = format!(
            "<draw:frame draw:style-name=\"Frame\" draw:name=\"Image{}\" text:anchor-type=\"as-char\" \
             svg:width=\"{}\" svg:height=\"{}\" draw:z-index=\"0\"><draw:image xlink:href=\"{path}\" \
             xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>",
            self.frame_count,
            cm(px_to_cm(width)),
            cm(px_to_cm(height)),
        );
        if !alt.is_empty() {
            let alt = esc(&alt);
            frame.extend(["<svg:title>", &alt, "</svg:title><svg:desc>", &alt, "</svg:desc>"]);
        }
        frame.push_str("</draw:frame>");
        let props = ParaProps { keep_next: caption.is_some(), ..centred("Text_20_body") };
        self.paragraph_open("text:p", props, env);
        self.out.push_str(&frame);
        self.out.push_str("</text:p>");
        if let Some(caption) = caption {
            self.paragraph_open("text:p", ParaProps::new("Caption"), env);
            odf_text(&mut self.out, caption, false);
            self.out.push_str("</text:p>");
        }
        Ok(())
    }

    // ── Inline ────────────────────────────────────────────

    /// Inline content; neighbours with the same link go in one `text:a`.
    fn inline(&mut self, nodes: &'a [Node], env: &Env, in_note: bool) -> Result<(), Error> {
        let mut link: Option<&str> = None;
        for node in nodes {
            let href = node.marks.iter().find(|m| m.kind == MarkType::Link).and_then(|m| m.attrs.get("href"));
            let target = match href {
                Some(Value::String(h)) if !h.is_empty() && !h.starts_with('#') => Some(h.as_str()),
                _ => None,
            };
            if link.is_some() && target != link {
                self.out.push_str("</text:a>");
                link = None;
            }
            if let (Some(target), None) = (target, link) {
                self.out.extend([
                    "<text:a xlink:type=\"simple\" xlink:href=\"",
                    &esc(target),
                    "\" text:style-name=\"Internet_20_link\" text:visited-style-name=\"Internet_20_link\">",
                ]);
                link = Some(target);
            }
            self.inline_node(node, env, in_note)?;
        }
        if link.is_some() {
            self.out.push_str("</text:a>");
        }
        Ok(())
    }

    fn inline_node(&mut self, node: &'a Node, env: &Env, in_note: bool) -> Result<(), Error> {
        match node.kind {
            NodeType::Text => {
                if let Some(text) = node.text.as_deref().filter(|t| !t.is_empty()) {
                    let props = Self::text_props(node, env);
                    self.span(text, props);
                }
            }
            NodeType::HardBreak => self.out.push_str("<text:line-break/>"),
            NodeType::Variable => {
                let key = match node.attrs.get("key") {
                    Some(v) if js::is_truthy(v) => js::to_js_string(v),
                    _ => String::new(),
                };
                let variables = self.options.variables.as_ref();
                let value = match variables.and_then(|v| v.get(&key)) {
                    Some(value) => Cow::Borrowed(value.as_str()),
                    // The TypeScript finds a member of the empty object here, which is not a text, and fails.
                    None if variables.is_some() && is_object_member(&key) => return Err(Error::InvalidAttribute("key")),
                    None => Cow::Owned(format!("{{{{{key}}}}}")),
                };
                let props = Self::text_props(node, env);
                self.span(&value, props);
            }
            NodeType::MathInline => self.span(&text_of(node), TextProps::of([TextProp::Mono])),
            NodeType::FootnoteRef => self.footnote_ref(node, env, in_note)?,
            _ => self.inline(&node.content, env, in_note)?,
        }
        Ok(())
    }

    fn footnote_ref(&mut self, node: &'a Node, env: &Env, in_note: bool) -> Result<(), Error> {
        let superscript = || TextProps::of([TextProp::Position("super")]);
        let note = if in_note { None } else { self.footnotes.take(node) };
        let Some(note) = note else {
            let index = match node.attrs.get("index") {
                None | Some(Value::Null) => String::new(),
                Some(v) => js::to_js_string(v),
            };
            self.span(&index, superscript());
            return Ok(());
        };
        let number = note.number.map_or_else(|| "undefined".to_owned(), |n| n.to_string());
        if !note.first {
            self.span(&number, superscript());
            return Ok(());
        }
        self.out.extend([
            "<text:note text:id=\"ftn",
            &number,
            "\" text:note-class=\"footnote\"><text:note-citation>",
            &number,
            "</text:note-citation><text:note-body>",
        ]);
        let env = Env { bold: false, ..env.clone() };
        for inline in footnote_paragraphs(note.content) {
            self.out.push_str("<text:p text:style-name=\"Footnote\">");
            self.inline(inline, &env, true)?;
            self.out.push_str("</text:p>");
        }
        self.out.push_str("</text:note-body></text:note>");
        Ok(())
    }

    fn text_props(node: &Node, env: &Env) -> TextProps {
        let mut t = TextProps::of(env.bold.then_some(TextProp::Bold));
        for mark in &node.marks {
            let color = || parse_css_color(mark.attrs.get("color"));
            let prop = match mark.kind {
                MarkType::Bold => Some(TextProp::Bold),
                MarkType::Italic => Some(TextProp::Italic),
                MarkType::Underline => Some(TextProp::Underline),
                MarkType::Strike => Some(TextProp::Strike),
                MarkType::Code => Some(TextProp::Mono),
                MarkType::Superscript => Some(TextProp::Position("super")),
                MarkType::Subscript => Some(TextProp::Position("sub")),
                MarkType::Highlight => Some(TextProp::Background(color().unwrap_or_else(|| "FFFF00".to_owned()))),
                MarkType::TextStyle => color().map(TextProp::Color),
                _ => None,
            };
            if let Some(prop) = prop {
                t.set(prop);
            }
        }
        t
    }
}

/// `values.reduce((a, b) => a + b, 0)`: added one at a time, from zero.
fn sum(values: &[f64]) -> f64 {
    values.iter().fold(0.0, |a, b| a + b)
}
