//! How the writers read the nodes of a document, where both give the same meaning to what they find.

use lettera_model::{MarkType, Node, NodeType, Value};

use crate::js::{self, math_max, math_min};

use super::{ExportImage, ExportOptions};

/// The kind of a list node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListKind {
    Bullet,
    Ordered,
    Task,
}

pub(crate) fn list_kind(node: &Node) -> Option<ListKind> {
    match node.kind {
        NodeType::BulletList => Some(ListKind::Bullet),
        NodeType::OrderedList => Some(ListKind::Ordered),
        NodeType::TaskList => Some(ListKind::Task),
        _ => None,
    }
}

/// The markers of a bullet list, one for each level, then again from the first.
pub(crate) const BULLETS: [&str; 3] = ["•", "◦", "▪"];

/// What stands for the checkbox of a task.
pub(crate) fn task_checkbox(item: &Node) -> &'static str {
    if item.attrs.get("checked") == Some(&Value::Bool(true)) {
        "☑ "
    } else {
        "☐ "
    }
}

/// The alignment asked for by a `textAlign` attribute; anything else, `left` included, is the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Align {
    Center,
    Right,
    Justify,
}

pub(crate) fn text_align(value: Option<&Value>) -> Option<Align> {
    match value {
        Some(Value::String(v)) => match v.as_str() {
            "center" => Some(Align::Center),
            "right" => Some(Align::Right),
            "justify" => Some(Align::Justify),
            _ => None,
        },
        _ => None,
    }
}

/// `Math.min(Math.max(Number(level) || 1, 1), 6)`: the level of a heading, which may be a fraction.
pub(crate) fn heading_level(node: &Node) -> f64 {
    let level = js::to_number(node.attrs.get("level"));
    let level = if level == 0.0 || level.is_nan() { 1.0 } else { level };
    math_min(math_max(level, 1.0), 6.0)
}

/// The cells of a row, whatever else is in it.
pub(crate) fn cells_of(row: &Node) -> impl Iterator<Item = &Node> {
    row.content.iter().filter(|c| matches!(c.kind, NodeType::TableCell | NodeType::TableHeader))
}

pub(crate) fn is_header_row(row: &Node) -> bool {
    cells_of(row).next().is_some() && cells_of(row).all(|c| c.kind == NodeType::TableHeader)
}

/// `Math.max(1, Number(value) || 1)`: the span of a cell, which may be any number.
pub(crate) fn span_of(value: Option<&Value>) -> f64 {
    let n = js::to_number(value);
    math_max(1.0, if n == 0.0 || n.is_nan() { 1.0 } else { n })
}

/// Above this many cells a table is refused: the TypeScript runs out of memory long before writing it.
pub(crate) const MAX_TABLE_CELLS: f64 = 4_000_000.0;

/// The TipTap pixel widths of the columns that the first row takes, where they are set. Nothing if the columns are
/// too many.
pub(crate) fn column_pixels(first_row: &Node) -> Option<Vec<Option<f64>>> {
    let mut pixels: Vec<Option<f64>> = Vec::new();
    // Every child of the row, not only the cells.
    for cell in &first_row.content {
        let span = span_of(cell.attrs.get("colspan"));
        if pixels.len() as f64 + span > MAX_TABLE_CELLS {
            return None;
        }
        let widths = match cell.attrs.get("colwidth") {
            Some(Value::Array(w)) => w.as_slice(),
            _ => &[],
        };
        let mut i = 0;
        while (i as f64) < span {
            let w = widths.get(i).map_or(f64::NAN, |v| js::to_number(Some(v)));
            pixels.push((w.is_finite() && w > 0.0).then_some(w));
            i += 1;
        }
    }
    Some(pixels)
}

/// The widths of the columns, where one that is not set takes the average of those that are, and their sum.
pub(crate) fn shared_widths(pixels: &[Option<f64>]) -> (Vec<f64>, f64) {
    let known: Vec<f64> = pixels.iter().copied().flatten().collect();
    let fallback = if known.is_empty() { 1.0 } else { js::sum(&known) / known.len() as f64 };
    let widths: Vec<f64> = pixels.iter().map(|w| w.unwrap_or(fallback)).collect();
    let total = js::sum(&widths);
    (widths, total)
}

/// The address of the link mark of a node, if the file has to link to it: links inside the document are not.
pub(crate) fn link_target(node: &Node) -> Option<&str> {
    let href = node.marks.iter().find(|m| m.kind == MarkType::Link).and_then(|m| m.attrs.get("href"));
    match href {
        Some(Value::String(h)) if !h.is_empty() && !h.starts_with('#') => Some(h.as_str()),
        _ => None,
    }
}

/// The picture of an image node with its `src`, if the caller could read it.
pub(crate) fn image_of<'a>(node: &Node, options: &'a ExportOptions) -> Option<(&'a str, &'a ExportImage)> {
    match node.attrs.get("src") {
        Some(Value::String(src)) if !src.is_empty() => options.images.get_key_value(src).map(|(k, v)| (k.as_str(), v)),
        _ => None,
    }
}

/// The key of a `variable` node, `""` if it has none.
pub(crate) fn variable_key(node: &Node) -> String {
    match node.attrs.get("key") {
        Some(v) if js::is_truthy(v) => js::to_js_string(v),
        _ => String::new(),
    }
}

/// What a reference without a note of its own prints: its `index`, as text.
pub(crate) fn reference_label(node: &Node) -> String {
    match node.attrs.get("index") {
        None | Some(Value::Null) => String::new(),
        Some(v) => js::to_js_string(v),
    }
}

/// What goes in front of a note that nothing references, which stays in the body: its number.
pub(crate) fn orphan_note_label(node: &Node) -> String {
    let index = js::to_number(node.attrs.get("index"));
    let index = if index == 0.0 || index.is_nan() { 1.0 } else { index };
    format!("{}. ", js::number_to_string(index))
}
