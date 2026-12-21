//! What TipTap adds to the parse rules of the schema: the attributes read from the DOM
//! (`parseHTML` of each extension attribute, merged into the result of `getAttrs` by
//! `injectExtensionAttributesToParseRule`), and the `getAttrs` and `getContent` functions of the
//! extensions. Written from the sources of `@tiptap/core`, `extension-link`, `extension-table`,
//! `extension-list`, `extension-text-style`, `extension-text-align`, `extension-code-block` and the
//! extensions of the app, under `src/components/editor/extensions/`.

use std::collections::HashMap;
use std::rc::Rc;

use lettera_model::{Attrs, Node, Value};

use super::content::types;
use crate::html::css::Style;
use crate::html::dom::{Dom, Id};
use crate::html::error::Error;
use crate::js::{is_space, parse_float, parse_int, string_to_number, trim};
use crate::link::is_allowed_uri;

/// `fromString` of `@tiptap/core`: the number or boolean that a string spells.
fn from_string(value: &str) -> Value {
    if is_plain_number(value) {
        return Value::Number(string_to_number(value));
    }
    match value {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ => Value::String(value.to_owned()),
    }
}

/// `/^[+-]?(?:\d*\.)?\d+$/`.
fn is_plain_number(s: &str) -> bool {
    let rest = s.strip_prefix(['+', '-']).unwrap_or(s);
    match rest.split_once('.') {
        Some((int, frac)) => {
            int.bytes().all(|b| b.is_ascii_digit()) && !frac.is_empty() && frac.bytes().all(|b| b.is_ascii_digit())
        }
        None => !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()),
    }
}

fn number(n: f64) -> Value {
    Value::Number(n)
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

/// `getStyleProperty`: the raw value of a property in the `style` attribute, the last one that
/// is declared.
fn get_style_property(dom: &Dom, id: Id, name: &str) -> Option<String> {
    let attr = dom.attr(id, "style").filter(|s| !s.is_empty())?;
    let target = name.to_lowercase();
    for decl in attr.split(';').rev() {
        let Some(colon) = decl.find(':') else { continue };
        if trim(&decl[..colon]).to_lowercase() == target {
            return Some(trim(&decl[colon + 1..]).to_owned());
        }
    }
    None
}

/// `root.querySelector(selector)` for a type selector (`div`) or a class selector (`.name`).
pub(super) fn query_selector(dom: &Dom, root: Id, selector: &str) -> Option<Id> {
    dom.descendants(root).find(|&id| match selector.strip_prefix('.') {
        Some(class) => dom.attr(id, "class").is_some_and(|c| c.split_ascii_whitespace().any(|t| t == class)),
        None => dom.element_name(id) == Some(selector),
    })
}

/// `replace(/\.\s*$/, "").trim()`: the last dot, when only white space follows it, is removed.
fn strip_trailing_dot(s: &str) -> String {
    let end = s.trim_end_matches(is_space);
    trim(end.strip_suffix('.').unwrap_or(s)).to_owned()
}

/// `parseAlign` of `extension-table`.
fn parse_align(dom: &Dom, id: Id, cache: &mut Cache) -> Option<&'static str> {
    let style_align = cache.style(dom, id).get("text-align");
    let attr_align = trim(dom.attr(id, "align").unwrap_or("")).to_lowercase();
    let align = if style_align.is_empty() { attr_align } else { style_align };
    ["left", "right", "center"].into_iter().find(|a| *a == align)
}

/// What the attributes look up again and again.
#[derive(Default)]
pub(super) struct Cache {
    /// The last `style` attribute that was read, parsed: an element has several values to read in it.
    style: Option<(String, Rc<Style>)>,
    /// The `colgroup > col` elements of each table and the position of each cell in its row, so that a
    /// table of n cells is not read n times.
    cols: HashMap<Id, Vec<Id>>,
    row: Option<Id>,
    index: HashMap<Id, usize>,
}

impl Cache {
    /// `element.style`.
    pub(super) fn style(&mut self, dom: &Dom, id: Id) -> Rc<Style> {
        let text = dom.attr(id, "style").unwrap_or_default();
        match &self.style {
            Some((last, style)) if last == text => Rc::clone(style),
            _ => {
                let style = Rc::new(Style::parse(text));
                self.style = Some((text.to_owned(), Rc::clone(&style)));
                style
            }
        }
    }

    /// The position of `cell` among the element children of `row`.
    fn index_in_row(&mut self, dom: &Dom, row: Id, cell: Id) -> Option<usize> {
        if self.row != Some(row) {
            self.row = Some(row);
            self.index.clear();
            for (i, c) in dom.element_children(row).into_iter().enumerate() {
                self.index.insert(c, i);
            }
        }
        self.index.get(&cell).copied()
    }

    /// `table.querySelectorAll("colgroup > col")`.
    fn cols(&mut self, dom: &Dom, table: Id) -> &[Id] {
        self.cols.entry(table).or_insert_with(|| {
            let in_colgroup = |c| dom.parent_element(c).and_then(|p| dom.element_name(p)) == Some("colgroup");
            dom.descendants(table).filter(|&c| dom.element_name(c) == Some("col") && in_colgroup(c)).collect()
        })
    }
}

/// `parseColgroupWidth` of `extension-table`.
fn parse_colgroup_width(dom: &Dom, id: Id, cache: &mut Cache) -> Option<Value> {
    let row = dom.parent_element(id)?;
    let table = dom.closest(id, "table")?;
    let index = cache.index_in_row(dom, row, id)?;
    let col = *cache.cols(dom, table).get(index)?;
    let width = dom.attr(col, "width").filter(|w| !w.is_empty())?;
    Some(Value::Array(vec![number(parse_int(width))]))
}

/// `parseColwidth` of `extension-table`.
fn parse_colwidth(dom: &Dom, id: Id, cache: &mut Cache) -> Option<Value> {
    match dom.attr(id, "colwidth").filter(|c| !c.is_empty()) {
        Some(colwidth) => Some(Value::Array(colwidth.split(',').map(|w| number(parse_int(w))).collect())),
        None => parse_colgroup_width(dom, id, cache),
    }
}

/// `cssListStyleTypeToHtmlType` of `extension-list`.
fn css_list_style_type_to_html_type(style: &str) -> Option<&'static str> {
    // `/list-style-type\s*:\s*([^;]+)/i`
    let lower = style.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find("list-style-type") {
        let after = from + found + "list-style-type".len();
        let rest = lower[after..].trim_start_matches(is_space);
        if let Some(value) = rest.strip_prefix(':') {
            let value = value.trim_start_matches(is_space);
            let end = value.find(';').unwrap_or(value.len());
            if end > 0 {
                return match trim(&value[..end]) {
                    "upper-roman" => Some("I"),
                    "lower-roman" => Some("i"),
                    "upper-alpha" | "upper-latin" => Some("A"),
                    "lower-alpha" | "lower-latin" => Some("a"),
                    _ => None,
                };
            }
        }
        from += found + 1;
    }
    None
}

/// `isEmptyCellElement` of `extension-table`.
fn is_empty_cell_element(dom: &Dom, id: Id) -> bool {
    dom.first_element_child(id).is_none() && dom.text_content(id).chars().all(|c| c.is_ascii_whitespace())
}

/// The merging of nested spans of `extension-text-style` (`mergeNestedSpanStyles`).
pub(super) fn merge_nested_span_styles(dom: &mut Dom, element: Id) {
    if dom.element_children(element).is_empty() {
        return;
    }
    let mut child_spans = Vec::new();
    find_child_spans(dom, element, 0, &mut child_spans);
    for child in child_spans {
        let child_style = dom.attr(child, "style").map(str::to_owned);
        let parent_style = dom
            .parent_element(child)
            .and_then(|p| dom.closest(p, "span"))
            .map(|s| dom.attr(s, "style").map(str::to_owned));
        // Template strings: `undefined` without a span above, `null` for a span without the attribute.
        let parent_text = match parent_style {
            None => "undefined".to_owned(),
            Some(None) => "null".to_owned(),
            Some(Some(s)) => s,
        };
        let child_text = child_style.unwrap_or_else(|| "null".to_owned());
        dom.set_attr(child, "style", &format!("{parent_text};{child_text}"));
    }
}

const MAX_FIND_CHILD_SPAN_DEPTH: usize = 20;

fn find_child_spans(dom: &Dom, element: Id, depth: usize, out: &mut Vec<Id>) {
    if dom.element_children(element).is_empty() || depth > MAX_FIND_CHILD_SPAN_DEPTH {
        return;
    }
    for child in dom.element_children(element) {
        if dom.is_html(child, "span") {
            out.push(child);
        } else if !dom.element_children(child).is_empty() {
            find_child_spans(dom, child, depth + 1, out);
        }
    }
}

/// The `getAttrs` functions of tag rules that the extensions write by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TagGetAttrs {
    LinkHref,
    BoldTag,
    ItalicTag,
    SpanStyle,
    EmptyCell,
    FootnoteRef,
    FootnoteContent,
}

/// The `getAttrs` functions of style rules, called with the value of the property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StyleGetAttrs {
    Bold,
    Strike,
    Underline,
    Superscript,
    Subscript,
}

/// The result of a `getAttrs` function: `false`, or the attributes (`null` is no attributes).
pub(super) enum Outcome {
    No,
    Attrs(Attrs),
}

impl TagGetAttrs {
    /// Runs a function for a tag rule, with the element.
    pub(super) fn run(self, dom: &mut Dom, id: Id, cache: &mut Cache) -> Outcome {
        let accept = |yes: bool| if yes { Outcome::Attrs(Attrs::new()) } else { Outcome::No };
        let footnote = |dom: &Dom, index: f64| {
            let mut attrs = Attrs::new();
            attrs.insert("id", dom.attr(id, "data-footnote-id").map_or(Value::Null, text));
            attrs.insert("index", number(index));
            Outcome::Attrs(attrs)
        };
        match self {
            TagGetAttrs::LinkHref => accept(dom.attr(id, "href").is_some_and(|href| !href.is_empty() && is_allowed_uri(href))),
            TagGetAttrs::BoldTag => accept(cache.style(dom, id).get("font-weight") != "normal"),
            TagGetAttrs::ItalicTag => accept(cache.style(dom, id).get("font-style") != "normal"),
            TagGetAttrs::SpanStyle => {
                let styled = dom.has_attr(id, "style");
                if styled {
                    merge_nested_span_styles(dom, id);
                }
                accept(styled)
            }
            TagGetAttrs::EmptyCell => accept(is_empty_cell_element(dom, id)),
            TagGetAttrs::FootnoteRef => {
                let content = dom.text_content(id);
                footnote(dom, parse_int(if content.is_empty() { "1" } else { &content }))
            }
            TagGetAttrs::FootnoteContent => {
                let back = query_selector(dom, id, ".lettera-footnote-back");
                let index_text = back.map(|b| strip_trailing_dot(&dom.text_content(b)));
                let index = match index_text {
                    Some(t) if !t.is_empty() => parse_int(&t),
                    _ => 1.0,
                };
                footnote(dom, index)
            }
        }
    }
}

impl StyleGetAttrs {
    /// True if the function gives attributes (none, for all of them) and not `false`.
    pub(super) fn accepts(self, value: &str) -> bool {
        match self {
            StyleGetAttrs::Bold => is_bold_weight(value),
            StyleGetAttrs::Strike => value.contains("line-through"),
            StyleGetAttrs::Underline => value.contains("underline"),
            StyleGetAttrs::Superscript => value == "super",
            StyleGetAttrs::Subscript => value == "sub",
        }
    }
}

/// `/^(bold(er)?|[5-9]\d{2,})$/`.
fn is_bold_weight(v: &str) -> bool {
    if v == "bold" || v == "bolder" {
        return true;
    }
    let b = v.as_bytes();
    b.len() >= 3 && (b'5'..=b'9').contains(&b[0]) && b[1..].iter().all(u8::is_ascii_digit)
}

/// The `getContent` functions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GetContent {
    /// `fillEmptyCellContent(schema.nodes[name])` for a cell or a header.
    EmptyCell(&'static str),
    /// The text of a Mermaid diagram.
    Mermaid,
}

impl GetContent {
    pub(super) fn run(self, dom: &Dom, id: Id) -> Result<Vec<Node>, Error> {
        let types = types();
        match self {
            GetContent::EmptyCell(name) => {
                let ty = types.index_of_name(name).ok_or_else(|| Error::Parse(format!("no node type {name}")))?;
                let filled = types.create_and_fill(ty).ok_or_else(|| Error::Parse(format!("\"{name}\" has no default content to backfill.")))?;
                Ok(filled.content)
            }
            GetContent::Mermaid => {
                let source = query_selector(dom, id, "code").unwrap_or(id);
                let raw = dom.text_content(source);
                if trim(&raw).is_empty() {
                    let ty = types.index_of_name("mermaidDiagram").ok_or_else(|| Error::Parse("no mermaidDiagram".to_owned()))?;
                    Ok(types.create_and_fill(ty).map(|n| n.content).unwrap_or_default())
                } else {
                    Ok(vec![Node::text(raw)])
                }
            }
        }
    }
}

/// The attribute `name` of a node or a mark type, as its extension reads it from the element:
/// `attribute.parseHTML(element)` if it has one, else `fromString(getAttribute(name))`. `None`
/// stands for `null` and `undefined`, which `injectExtensionAttributesToParseRule` leaves out.
pub(super) fn parse_html(dom: &Dom, id: Id, type_name: &str, name: &str, cache: &mut Cache) -> Option<Value> {
    let attr = |n: &str| dom.attr(id, n);
    let non_empty = |n: &str| dom.attr(id, n).filter(|v| !v.is_empty());
    match (type_name, name) {
        ("paragraph" | "heading", "textAlign") => {
            let alignment = cache.style(dom, id).get("text-align");
            if matches!(alignment.as_str(), "left" | "center" | "right" | "justify") {
                Some(Value::String(alignment))
            } else {
                None
            }
        }
        ("textStyle", "color") => {
            let raw = match get_style_property(dom, id, "color") {
                Some(v) => v,
                None => cache.style(dom, id).get("color"),
            };
            Some(Value::String(raw.chars().filter(|&c| c != '\'' && c != '"').collect()))
        }
        ("orderedList", "start") => Some(if dom.has_attr(id, "start") { number(parse_int(attr("start").unwrap_or(""))) } else { number(1.0) }),
        ("orderedList", "type") => ordered_list_type(dom, id).map(|t| text(&t)),
        ("image", "width") => non_empty("data-width").map(|v| number(string_to_number(v))),
        ("image", "relativeSrc") => attr("data-relative-src").map(text),
        ("image", "widthPreset") => attr("data-width-preset").map(text),
        ("image", "caption") => attr("data-caption").map(text),
        ("image", "placeholder") => Some(Value::Bool(attr("data-placeholder") == Some("true"))),
        ("image", "phWidth") => non_empty("data-ph-width").map(|v| number(string_to_number(v))),
        ("image", "phHeight") => non_empty("data-ph-height").map(|v| number(string_to_number(v))),
        ("taskItem", "checked") => Some(Value::Bool(matches!(attr("data-checked"), Some("") | Some("true")))),
        ("table", "padding") => Some(table_number(dom, id, cache, "--table-padding", 8.0, parse_int)),
        ("table", "lineHeight") => Some(table_number(dom, id, cache, "--table-line-height", 1.4, parse_float)),
        ("table", "borderStyle") => Some(text(non_empty("data-border-style").unwrap_or("all"))),
        ("table", "borderColor") => Some(table_text(dom, id, cache, "--table-border-color", "#d0d0d0")),
        ("table", "borderWidth") => Some(table_number(dom, id, cache, "--table-border-width", 1.0, parse_int)),
        ("table", "align") => Some(table_text(dom, id, cache, "--table-align", "left")),
        ("table", "valign") => Some(table_text(dom, id, cache, "--table-valign", "top")),
        ("tableCell" | "tableHeader", "colwidth") => parse_colwidth(dom, id, cache),
        ("tableCell" | "tableHeader", "align") => parse_align(dom, id, cache).map(text),
        ("tableCell" | "tableHeader", "backgroundColor") => {
            let color = cache.style(dom, id).get("background-color");
            if color.is_empty() {
                None
            } else {
                Some(Value::String(color))
            }
        }
        ("codeBlock", "language") => code_language(dom, id).map(Value::String),
        ("callout", "type") => Some(text(non_empty("data-callout-type").unwrap_or("info"))),
        ("variable", "key") => attr("data-key").map(text),
        ("layoutColumn", "width") => Some(text(non_empty("data-width").unwrap_or("50%"))),
        ("link", "href") => attr("href").map(text),
        ("highlight", "color") => {
            let chosen = match non_empty("data-color") {
                Some(c) => c.to_owned(),
                None => match get_style_property(dom, id, "background-color").filter(|v| !v.is_empty()) {
                    Some(c) => c,
                    None => cache.style(dom, id).get("background-color"),
                },
            };
            Some(Value::String(chosen))
        }
        _ => attr(name).map(from_string),
    }
}

fn table_text(dom: &Dom, id: Id, cache: &mut Cache, property: &str, default: &str) -> Value {
    let raw = cache.style(dom, id).get(property);
    Value::String(if raw.is_empty() { default.to_owned() } else { raw })
}

fn table_number(dom: &Dom, id: Id, cache: &mut Cache, property: &str, default: f64, parse: fn(&str) -> f64) -> Value {
    let raw = cache.style(dom, id).get(property);
    number(if raw.is_empty() { default } else { parse(&raw) })
}

/// The `type` attribute of an ordered list.
fn ordered_list_type(dom: &Dom, id: Id) -> Option<String> {
    if let Some(t) = dom.attr(id, "type").filter(|t| !t.is_empty()) {
        return Some(t.to_owned());
    }
    if let Some(mapped) = dom.attr(id, "style").filter(|s| !s.is_empty()).and_then(css_list_style_type_to_html_type) {
        return Some(mapped.to_owned());
    }
    let first_li = query_selector(dom, id, "li")?;
    dom.attr(first_li, "style").filter(|s| !s.is_empty()).and_then(css_list_style_type_to_html_type).map(str::to_owned)
}

/// The language of a code block: the first class of its first child that starts with `language-`.
fn code_language(dom: &Dom, id: Id) -> Option<String> {
    const PREFIX: &str = "language-";
    let first = dom.first_element_child(id)?;
    let class = dom.attr(first, "class")?;
    let language = class.split_ascii_whitespace().find_map(|c| c.strip_prefix(PREFIX))?;
    (!language.is_empty()).then(|| language.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_string_reads_numbers_and_booleans() {
        assert_eq!(from_string("12"), Value::Number(12.0));
        assert_eq!(from_string("-.5"), Value::Number(-0.5));
        assert_eq!(from_string("true"), Value::Bool(true));
        assert_eq!(from_string("1e3"), Value::String("1e3".to_owned()));
        assert_eq!(from_string("5."), Value::String("5.".to_owned()));
    }

    #[test]
    fn bold_weights() {
        assert!(is_bold_weight("bold") && is_bold_weight("700") && is_bold_weight("900"));
        assert!(!is_bold_weight("400") && !is_bold_weight("50") && !is_bold_weight("normal"));
    }

    #[test]
    fn list_style_types() {
        assert_eq!(css_list_style_type_to_html_type("List-Style-Type : Upper-Roman; x:y"), Some("I"));
        assert_eq!(css_list_style_type_to_html_type("list-style-type: disc"), None);
    }
}
