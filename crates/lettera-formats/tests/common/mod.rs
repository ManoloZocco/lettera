//! What the tests of the importers share: the outline of a document, which their expected files hold.

#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use lettera_formats::import::Imported;
use lettera_model::{js_number, schema, Node, Value};

pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The text of a node and what is under it, one node to a line.
pub fn outline(node: &Node) -> String {
    let mut out = String::new();
    write_outline(node, 0, &mut out);
    out.trim_end().to_owned()
}

fn write_outline(node: &Node, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    if let Some(text) = &node.text {
        out.push_str(&format!("{pad}{text:?}"));
        if !node.marks.is_empty() {
            let marks: Vec<String> = node
                .marks
                .iter()
                .map(|m| match m.attrs.get("href") {
                    Some(Value::String(href)) => format!("{}({href})", m.kind.name()),
                    _ => m.kind.name().to_owned(),
                })
                .collect();
            out.push_str(&format!(" {{{}}}", marks.join(",")));
        }
        out.push('\n');
        return;
    }
    out.push_str(&format!("{pad}{}", node.kind.name()));
    let defaults = schema().node(&node.kind).map(|d| d.default_attrs()).unwrap_or_default();
    for (key, value) in node.attrs.iter() {
        // The level of a heading and the number of a note are always shown: they are what they say.
        if defaults.get(key) == Some(value) && key != "level" && key != "index" {
            continue;
        }
        let shown = match value {
            Value::Number(n) => js_number(*n),
            Value::String(s) => format!("{s:?}"),
            Value::Bool(b) => b.to_string(),
            Value::Null => "null".to_owned(),
            other => format!("{other:?}"),
        };
        out.push_str(&format!(" {key}={shown}"));
    }
    out.push('\n');
    for child in &node.content {
        write_outline(child, depth + 1, out);
    }
}

/// The outline of the body of a document, without the `doc` line.
pub fn body(imported: &Imported) -> String {
    let all = outline(&imported.document);
    all.lines()
        .skip(1)
        .map(|l| l.strip_prefix("  ").unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n")
}
