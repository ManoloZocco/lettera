//! From the document to HTML, as the editor writes it (`editor.getHTML()`): what [`super::to_document`]
//! reads back as the same document.

use std::collections::HashMap;

use lettera_model::{Attrs, Mark, MarkType, Node, NodeType, Value};

use super::serialize::{escape_attribute, escape_text};
use crate::link::is_allowed_uri;
use crate::js::{is_truthy, number_to_string, to_js_string, to_number};

/// The least width of a column of a table, in pixels.
const COLUMN: f64 = 80.;

/// The attributes of an element, in the order in which they were given.
#[derive(Default)]
struct Written(Vec<(&'static str, String)>);

impl Written {
    fn of(attrs: &[(&'static str, &str)]) -> Self {
        Self(attrs.iter().map(|&(name, value)| (name, value.to_owned())).collect())
    }

    fn set(&mut self, name: &'static str, value: impl Into<String>) {
        let value = value.into();
        match self.0.iter_mut().find(|(other, _)| *other == name) {
            Some((_, old)) if name == "style" && !old.is_empty() => {
                old.push_str("; ");
                old.push_str(&value);
            }
            Some((_, old)) if name == "class" => {
                for class in value.split(' ') {
                    if !old.split(' ').any(|other| other == class) {
                        old.push(' ');
                        old.push_str(class);
                    }
                }
            }
            Some((_, old)) => *old = value,
            None => self.0.push((name, value)),
        }
    }

    /// An attribute of the node with the same name, unless it is `null`.
    fn copy(&mut self, attrs: &Attrs, name: &'static str) {
        if let Some(value) = attrs.get(name).filter(|value| **value != Value::Null) {
            self.set(name, to_js_string(value));
        }
    }

    /// An attribute with another name, if there is something in it.
    fn copy_as(&mut self, attrs: &Attrs, from: &str, name: &'static str) {
        if let Some(value) = attrs.get(from).filter(|value| is_truthy(value)) {
            self.set(name, to_js_string(value));
        }
    }
}

/// A citation or a note of a page, with its place there.
#[derive(Default)]
struct Link {
    /// The number of the note in the page.
    note: usize,
    /// How many times it was cited until now.
    cited: usize,
    is_cited: bool,
}

/// A page to read on its own, and not to be read back by the editor: the number of each footnote leads
/// to the note, and the note back to where it is cited first. The editor gives a citation and its
/// note the same `id`, that no page can have twice.
pub struct Linked {
    links: HashMap<String, Link>,
    /// The notes that were written.
    written: usize,
}

impl Linked {
    /// `doc` is the whole page.
    pub fn new(doc: &Node) -> Self {
        let (mut links, mut notes) = (HashMap::new(), 0);
        find_notes(doc, &mut links, &mut notes);
        find_citations(doc, &mut links);
        Self { links, written: 0 }
    }

    /// The HTML of the next part of the page.
    pub fn write(&mut self, part: &Node) -> String {
        let mut writer = Writer { html: String::new(), page: Some(self) };
        writer.children(&part.content);
        writer.html
    }
}

/// The name that a citation shares with its note.
fn footnote_id(node: &Node) -> String {
    node.attrs.get("id").filter(|id| is_truthy(id)).map(to_js_string).unwrap_or_default()
}

fn find_notes(node: &Node, links: &mut HashMap<String, Link>, notes: &mut usize) {
    if node.kind == NodeType::FootnoteContent {
        *notes += 1;
        links.entry(footnote_id(node)).or_insert(Link { note: *notes, ..Link::default() });
    }
    node.content.iter().for_each(|child| find_notes(child, links, notes));
}

fn find_citations(node: &Node, links: &mut HashMap<String, Link>) {
    if node.kind == NodeType::FootnoteRef {
        if let Some(link) = links.get_mut(&footnote_id(node)) {
            link.is_cited = true;
        }
    }
    node.content.iter().for_each(|child| find_citations(child, links));
}

struct Writer<'a> {
    html: String,
    page: Option<&'a mut Linked>,
}

/// The HTML of a document.
pub fn write(doc: &Node) -> String {
    let mut writer = Writer { html: String::new(), page: None };
    writer.children(&doc.content);
    writer.html
}

/// A value that can be in a declaration of CSS, and does not end it.
fn css(value: Option<&Value>) -> Option<&str> {
    match value {
        Some(Value::String(value)) if !value.trim().is_empty() && !value.contains([';', '{', '}']) => Some(value),
        _ => None,
    }
}

impl Writer<'_> {
    fn open(&mut self, name: &str, attrs: &Written) {
        self.html.push('<');
        self.html.push_str(name);
        for (name, value) in &attrs.0 {
            self.html.push(' ');
            self.html.push_str(name);
            self.html.push_str("=\"");
            escape_attribute(value, &mut self.html);
            self.html.push('"');
        }
        self.html.push('>');
    }

    fn close(&mut self, name: &str) {
        self.html.push_str("</");
        self.html.push_str(name);
        self.html.push('>');
    }

    /// The number of a footnote, that can lead somewhere.
    fn number(&mut self, number: &str, link: Option<String>, role: &str) {
        let is_link = link.is_some();
        if let Some(link) = link {
            self.open("a", &Written::of(&[("href", &link), ("role", role)]));
        }
        escape_text(number, &mut self.html);
        if is_link {
            self.close("a");
        }
    }

    fn element(&mut self, name: &str, attrs: &Written, content: &[Node]) {
        self.open(name, attrs);
        self.children(content);
        self.close(name);
    }

    /// The marks that two neighbors share stay open between them (`DOMSerializer.serializeFragment`).
    fn children(&mut self, nodes: &[Node]) {
        let mut open: Vec<(&Mark, &'static str)> = Vec::new();
        for node in nodes {
            let marks: Vec<(&Mark, &'static str)> = node.marks.iter().filter_map(|m| Some((m, tag(&m.kind)?))).collect();
            let same = open.iter().zip(&marks).take_while(|(a, b)| a.0 == b.0).count();
            for (_, tag) in open.drain(same..).rev() {
                self.close(tag);
            }
            for &(mark, tag) in &marks[same..] {
                self.open(tag, &mark_attributes(mark));
                open.push((mark, tag));
            }
            self.node(node);
        }
        for (_, tag) in open.into_iter().rev() {
            self.close(tag);
        }
    }

    fn node(&mut self, node: &Node) {
        let (attrs, content) = (&node.attrs, &node.content);
        let mut out = Written::default();
        match &node.kind {
            NodeType::Text => escape_text(node.text.as_deref().unwrap_or_default(), &mut self.html),
            NodeType::Doc => self.children(content),
            NodeType::Paragraph | NodeType::Heading => {
                if let Some(align @ ("left" | "center" | "right" | "justify")) = css(attrs.get("textAlign")) {
                    out.set("style", format!("text-align: {align}"));
                }
                if has_tab(node) {
                    out.set("style", "white-space: pre-wrap");
                }
                let level = to_number(attrs.get("level"));
                match &node.kind {
                    NodeType::Heading if (1. ..=6.).contains(&level) => {
                        self.element(&format!("h{}", number_to_string(level)), &out, content);
                    }
                    NodeType::Heading => self.element("h1", &out, content),
                    _ => self.element("p", &out, content),
                }
            }
            NodeType::Blockquote => self.element("blockquote", &out, content),
            NodeType::BulletList => self.element("ul", &out, content),
            NodeType::OrderedList => {
                if attrs.get("start") != Some(&Value::Number(1.)) {
                    out.copy(attrs, "start");
                }
                if css(attrs.get("type")) != Some("1") {
                    out.copy_as(attrs, "type", "type");
                }
                self.element("ol", &out, content);
            }
            NodeType::ListItem => self.element("li", &out, content),
            NodeType::TaskList => self.element("ul", &Written::of(&[("data-type", "taskList")]), content),
            NodeType::TaskItem => {
                let checked = attrs.get("checked").is_some_and(is_truthy);
                out.set("data-checked", checked.to_string());
                out.set("data-type", "taskItem");
                self.open("li", &out);
                self.html.push_str(r#"<label><input type="checkbox""#);
                if checked {
                    self.html.push_str(r#" checked="checked""#);
                }
                self.html.push_str("><span></span></label>");
                self.element("div", &Written::default(), content);
                self.close("li");
            }
            NodeType::HardBreak => self.open("br", &out),
            NodeType::HorizontalRule => self.open("hr", &Written::of(&[("class", "lettera-hr")])),
            NodeType::Image => {
                for name in ["src", "alt", "title"] {
                    out.copy(attrs, name);
                }
                let number = |name: &str| attrs.get(name).filter(|value| **value != Value::Null).map(to_js_string);
                if let Some(width) = number("width") {
                    out.set("data-width", width);
                }
                out.copy(attrs, "height");
                out.copy_as(attrs, "relativeSrc", "data-relative-src");
                out.copy_as(attrs, "widthPreset", "data-width-preset");
                out.copy_as(attrs, "caption", "data-caption");
                out.copy_as(attrs, "placeholder", "data-placeholder");
                for (from, to) in [("phWidth", "data-ph-width"), ("phHeight", "data-ph-height")] {
                    if let Some(size) = number(from) {
                        out.set(to, size);
                    }
                }
                self.open("img", &out);
            }
            NodeType::Table => self.table(node),
            NodeType::TableRow => self.element("tr", &out, content),
            NodeType::TableCell | NodeType::TableHeader => {
                for name in ["colspan", "rowspan"] {
                    if attrs.get(name) != Some(&Value::Number(1.)) {
                        out.copy(attrs, name);
                    }
                }
                out.copy(attrs, "colwidth");
                if let Some(align) = attrs.get("align").filter(|align| is_truthy(align)) {
                    out.set("style", format!("text-align: {}", to_js_string(align)));
                }
                if let Some(color) = attrs.get("backgroundColor").filter(|color| is_truthy(color)) {
                    out.set("style", format!("background-color: {}", to_js_string(color)));
                }
                self.element(if node.kind == NodeType::TableCell { "td" } else { "th" }, &out, content);
            }
            NodeType::CodeBlock => {
                self.html.push_str(r#"<pre class="lettera-code-block">"#);
                if let Some(language) = attrs.get("language").filter(|language| is_truthy(language)) {
                    out.set("class", format!("language-{}", to_js_string(language)));
                }
                self.element("code", &out, content);
                self.html.push_str("</pre>");
            }
            NodeType::MathBlock => {
                self.element("div", &Written::of(&[("class", "lettera-math-block"), ("data-type", "math-block")]), content);
            }
            NodeType::MathInline => {
                self.element("span", &Written::of(&[("class", "lettera-math-inline"), ("data-type", "math-inline")]), content);
            }
            NodeType::MermaidDiagram => {
                self.open("div", &Written::of(&[("class", "lettera-mermaid-diagram"), ("data-type", "mermaid-diagram")]));
                self.html.push_str("<pre>");
                self.element("code", &out, content);
                self.html.push_str("</pre></div>");
            }
            NodeType::Callout => {
                out.set("class", "lettera-callout");
                if let Some(kind) = attrs.get("type").filter(|kind| **kind != Value::Null) {
                    out.set("data-callout-type", to_js_string(kind));
                }
                out.set("data-type", "callout");
                self.element("div", &out, content);
            }
            NodeType::FootnoteRef => {
                let index = attrs.get("index").map(to_js_string).unwrap_or_default();
                out.copy(attrs, "id");
                out.copy(attrs, "index");
                out.set("data-footnote-ref", "");
                out.copy_as(attrs, "id", "data-footnote-id");
                out.set("class", "lettera-footnote-ref");
                out.set("title", format!("Go to footnote {index}"));
                let mut link = None;
                if let Some(page) = &mut self.page {
                    out.0.retain(|(name, _)| *name != "id");
                    link = page.links.get_mut(&footnote_id(node)).map(|link| {
                        link.cited += 1;
                        let again = if link.cited > 1 { format!("-{}", link.cited) } else { String::new() };
                        out.set("id", format!("cite-{}{again}", link.note));
                        format!("#note-{}", link.note)
                    });
                }
                self.open("sup", &out);
                self.number(&index, link, "doc-noteref");
                self.close("sup");
            }
            NodeType::FootnoteContent => {
                let index = attrs.get("index").map(to_js_string).unwrap_or_default();
                out.copy(attrs, "id");
                out.copy(attrs, "index");
                out.set("data-footnote-content", "");
                if let Some(id) = attrs.get("id").filter(|id| **id != Value::Null) {
                    out.set("data-footnote-id", to_js_string(id));
                }
                out.set("class", "lettera-footnote-content");
                let mut link = None;
                if let Some(page) = &mut self.page {
                    page.written += 1;
                    out.set("id", format!("note-{}", page.written));
                    let first = page.links.get(&footnote_id(node)).filter(|link| link.is_cited && link.note == page.written);
                    link = first.map(|link| format!("#cite-{}", link.note));
                }
                self.open("div", &out);
                self.html.push_str(r#"<span class="lettera-footnote-back" data-footnote-back="">"#);
                self.number(&format!("{index}. "), link, "doc-backlink");
                self.html.push_str("</span>");
                self.element("span", &Written::of(&[("class", "lettera-footnote-text")]), content);
                self.close("div");
            }
            NodeType::Variable => {
                out.set("data-type", "variable");
                if let Some(key) = attrs.get("key").filter(|key| **key != Value::Null) {
                    out.set("data-key", to_js_string(key));
                }
                self.element("span", &out, &[]);
            }
            NodeType::LayoutRow => {
                self.element("div", &Written::of(&[("class", "lettera-layout-row"), ("data-type", "layout-row")]), content);
            }
            NodeType::LayoutColumn => {
                out.set("class", "lettera-layout-column");
                if let Some(width) = attrs.get("width").filter(|width| is_truthy(width)).map(to_js_string) {
                    out.set("style", format!("width: {width}"));
                    out.set("data-width", width);
                    out.0.swap(1, 2);
                }
                out.set("data-type", "layout-column");
                self.element("div", &out, content);
            }
            // What the schema does not know has at least its text.
            _ => self.children(content),
        }
    }

    fn table(&mut self, node: &Node) {
        let mut out = Written::of(&[("class", "lettera-table")]);
        let attr = |name: &str| node.attrs.get(name);
        let defaults = lettera_model::schema().node(&NodeType::Table).map(|def| def.default_attrs()).unwrap_or_default();
        let changed = |name: &str| attr(name).filter(|value| Some(*value) != defaults.get(name)).map(to_js_string);
        for (name, property, unit) in [
            ("padding", "--table-padding", "px"),
            ("lineHeight", "--table-line-height", ""),
            ("borderStyle", "", ""),
            ("borderColor", "--table-border-color", ""),
            ("borderWidth", "--table-border-width", "px"),
            ("align", "--table-align", ""),
            ("valign", "--table-valign", ""),
        ] {
            match changed(name) {
                Some(value) if property.is_empty() => out.set("data-border-style", value),
                Some(value) => out.set("style", format!("{property}: {value}{unit}")),
                None => {}
            }
        }
        let (mut columns, mut total, mut fixed) = (String::new(), 0., true);
        for cell in node.content.first().map(|row| row.content.as_slice()).unwrap_or_default() {
            let widths = match cell.attrs.get("colwidth") {
                Some(Value::Array(widths)) => widths.as_slice(),
                _ => &[],
            };
            for at in 0..to_number(cell.attrs.get("colspan")).clamp(0., 1000.) as usize {
                let width = Some(to_number(widths.get(at))).filter(|width| *width > 0.);
                total += width.unwrap_or(COLUMN);
                fixed &= width.is_some();
                let property = if width.is_some() { "width" } else { "min-width" };
                let width = number_to_string(width.unwrap_or(COLUMN).max(COLUMN));
                columns.push_str(&format!(r#"<col style="{property}: {width}px">"#));
            }
        }
        if !out.0.iter().any(|(name, _)| *name == "style") {
            out.set("style", format!("{}: {}px", if fixed { "width" } else { "min-width" }, number_to_string(total)));
        }
        self.open("table", &out);
        self.html.push_str("<colgroup>");
        self.html.push_str(&columns);
        self.html.push_str("</colgroup>");
        self.element("tbody", &Written::default(), &node.content);
        self.close("table");
    }
}

fn has_tab(node: &Node) -> bool {
    node.text.as_ref().is_some_and(|text| text.contains('\t')) || node.content.iter().any(has_tab)
}

fn tag(mark: &MarkType) -> Option<&'static str> {
    Some(match mark {
        MarkType::Link => "a",
        MarkType::Highlight => "mark",
        MarkType::TextStyle => "span",
        MarkType::Bold => "strong",
        MarkType::Code => "code",
        MarkType::Italic => "em",
        MarkType::Strike => "s",
        MarkType::Underline => "u",
        MarkType::Superscript => "sup",
        MarkType::Subscript => "sub",
        _ => return None,
    })
}

fn mark_attributes(mark: &Mark) -> Written {
    let (attrs, mut out) = (&mark.attrs, Written::default());
    match mark.kind {
        MarkType::Link => {
            out = Written::of(&[("target", "_blank"), ("rel", "noopener noreferrer nofollow"), ("class", "lettera-link")]);
            if let Some(href) = attrs.get("href").filter(|href| **href != Value::Null).map(to_js_string) {
                // An address that could run something is left out.
                out.set("href", if is_allowed_uri(&href) { href } else { String::new() });
            }
            for name in ["target", "rel", "class", "title"] {
                out.copy(attrs, name);
            }
        }
        MarkType::Highlight => {
            if let Some(color) = css(attrs.get("color")) {
                out.set("data-color", color);
                out.set("style", format!("background-color: {color}; color: inherit"));
            }
        }
        MarkType::TextStyle => {
            if let Some(color) = css(attrs.get("color")) {
                out.set("style", format!("color: {color}"));
            }
        }
        _ => {}
    }
    out
}
