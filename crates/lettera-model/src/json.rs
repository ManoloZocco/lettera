//! Reading and writing TipTap JSON (`editor.getJSON()`).

use std::fmt;

use serde::de::{Deserialize, Deserializer, Error as _, MapAccess, Visitor};

use crate::error::Error;
use crate::types::{Mark, MarkType, Node, NodeType};
use crate::value::{Attrs, Value};

/// Reads the JSON of a node (usually the whole document, `{"type": "doc", ...}`).
///
/// The order of the attribute keys is preserved. It does not check the schema: an unknown type
/// becomes `NodeType::Other` and is read all the same (see [`validate`](crate::validate())).
/// To lose nothing, a key of the node other than `type`, `attrs`, `content`, `marks` and
/// `text` is an error, like a repeated key.
///
/// It stops at 128 levels of JSON nesting, like `serde_json`: a real document uses fewer than
/// 40. A string with half of a surrogate pair (`"\ud800"`) cannot be represented in Rust and
/// is an error.
pub fn from_json(text: &str) -> Result<Node, Error> {
    serde_json::from_str(text).map_err(|e| Error::Json {
        message: e.to_string(),
        line: e.line(),
        column: e.column(),
    })
}

/// Writes a node as `JSON.stringify(node, null, 2)`, byte for byte: two spaces of indent,
/// the keys of the node in the order `type`, `attrs`, `content`, `marks`, `text`, with `attrs`,
/// `content` and `marks` omitted when empty, numbers and strings as JavaScript writes them. It
/// does not add the final newline (`doc.json` has `+ "\n"`).
///
/// `from_json` followed by `to_json` returns the starting text if it is already in the
/// `JSON.stringify` form (TipTap's always is). Otherwise it brings it to that form: an explicit
/// `"attrs": {}` or `"content": []` disappears, `1.0` becomes `1`.
pub fn to_json(node: &Node) -> String {
    let mut out = String::new();
    write_node(&mut out, node, 0);
    out
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(NodeVisitor)
    }
}

impl<'de> Deserialize<'de> for Mark {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(MarkVisitor)
    }
}

/// Sets a field if it is not there yet, otherwise reports the repetition.
fn set_once<T, E: serde::de::Error>(
    field: &mut Option<T>,
    name: &'static str,
    value: T,
) -> Result<(), E> {
    if field.replace(value).is_some() {
        return Err(E::duplicate_field(name));
    }
    Ok(())
}

struct NodeVisitor;

const NODE_FIELDS: &[&str] = &["type", "attrs", "content", "marks", "text"];

impl<'de> Visitor<'de> for NodeVisitor {
    type Value = Node;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a node: an object with at least \"type\"")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Node, A::Error> {
        let (mut kind, mut attrs, mut content, mut marks, mut text) =
            (None, None, None, None, None);
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "type" => set_once(
                    &mut kind,
                    "type",
                    NodeType::from_name(&map.next_value::<String>()?),
                )?,
                "attrs" => set_once(&mut attrs, "attrs", map.next_value::<Attrs>()?)?,
                "content" => set_once(&mut content, "content", map.next_value::<Vec<Node>>()?)?,
                "marks" => set_once(&mut marks, "marks", map.next_value::<Vec<Mark>>()?)?,
                "text" => set_once(&mut text, "text", map.next_value::<String>()?)?,
                other => return Err(A::Error::unknown_field(other, NODE_FIELDS)),
            }
        }
        Ok(Node {
            kind: kind.ok_or_else(|| A::Error::missing_field("type"))?,
            attrs: attrs.unwrap_or_default(),
            content: content.unwrap_or_default(),
            marks: marks.unwrap_or_default(),
            text,
        })
    }
}

struct MarkVisitor;

const MARK_FIELDS: &[&str] = &["type", "attrs"];

impl<'de> Visitor<'de> for MarkVisitor {
    type Value = Mark;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a mark: an object with at least \"type\"")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Mark, A::Error> {
        let (mut kind, mut attrs) = (None, None);
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "type" => set_once(
                    &mut kind,
                    "type",
                    MarkType::from_name(&map.next_value::<String>()?),
                )?,
                "attrs" => set_once(&mut attrs, "attrs", map.next_value::<Attrs>()?)?,
                other => return Err(A::Error::unknown_field(other, MARK_FIELDS)),
            }
        }
        Ok(Mark {
            kind: kind.ok_or_else(|| A::Error::missing_field("type"))?,
            attrs: attrs.unwrap_or_default(),
        })
    }
}

// --- Writing, in the form of JSON.stringify(x, null, 2) ---

fn indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("  ");
    }
}

fn write_node(out: &mut String, node: &Node, level: usize) {
    out.push_str("{\n");
    let inner = level + 1;
    indent(out, inner);
    out.push_str("\"type\": ");
    write_string(out, node.kind.name());
    if !node.attrs.is_empty() {
        out.push_str(",\n");
        indent(out, inner);
        out.push_str("\"attrs\": ");
        write_attrs(out, &node.attrs, inner);
    }
    if !node.content.is_empty() {
        out.push_str(",\n");
        indent(out, inner);
        out.push_str("\"content\": [\n");
        for (i, child) in node.content.iter().enumerate() {
            if i > 0 {
                out.push_str(",\n");
            }
            indent(out, inner + 1);
            write_node(out, child, inner + 1);
        }
        out.push('\n');
        indent(out, inner);
        out.push(']');
    }
    if !node.marks.is_empty() {
        out.push_str(",\n");
        indent(out, inner);
        out.push_str("\"marks\": [\n");
        for (i, mark) in node.marks.iter().enumerate() {
            if i > 0 {
                out.push_str(",\n");
            }
            indent(out, inner + 1);
            out.push_str("{\n");
            indent(out, inner + 2);
            out.push_str("\"type\": ");
            write_string(out, mark.kind.name());
            if !mark.attrs.is_empty() {
                out.push_str(",\n");
                indent(out, inner + 2);
                out.push_str("\"attrs\": ");
                write_attrs(out, &mark.attrs, inner + 2);
            }
            out.push('\n');
            indent(out, inner + 1);
            out.push('}');
        }
        out.push('\n');
        indent(out, inner);
        out.push(']');
    }
    if let Some(text) = &node.text {
        out.push_str(",\n");
        indent(out, inner);
        out.push_str("\"text\": ");
        write_string(out, text);
    }
    out.push('\n');
    indent(out, level);
    out.push('}');
}

fn write_attrs(out: &mut String, attrs: &Attrs, level: usize) {
    if attrs.is_empty() {
        out.push_str("{}");
        return;
    }
    out.push_str("{\n");
    for (i, (key, value)) in attrs.iter().enumerate() {
        if i > 0 {
            out.push_str(",\n");
        }
        indent(out, level + 1);
        write_string(out, key);
        out.push_str(": ");
        write_value(out, value, level + 1);
    }
    out.push('\n');
    indent(out, level);
    out.push('}');
}

fn write_value(out: &mut String, value: &Value, level: usize) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => write_number(out, *n),
        Value::String(t) => write_string(out, t),
        Value::Object(attrs) => write_attrs(out, attrs, level),
        Value::Array(items) if items.is_empty() => out.push_str("[]"),
        Value::Array(items) => {
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                indent(out, level + 1);
                write_value(out, item, level + 1);
            }
            out.push('\n');
            indent(out, level);
            out.push(']');
        }
    }
}

/// A finite number as `JSON.stringify` writes it and as `String(x)` gives it in JavaScript
/// (the ECMAScript `Number::toString` algorithm). For a non-finite value it gives `null`, like
/// `JSON.stringify`.
pub fn js_number(x: f64) -> String {
    let mut out = String::new();
    write_number(&mut out, x);
    out
}

/// A string as `JSON.stringify` writes it, quotes included.
pub fn json_string(text: &str) -> String {
    let mut out = String::new();
    write_string(&mut out, text);
    out
}

/// A string as `JSON.stringify` writes it: in quotes, with `\"`, `\\`, `\b`, `\f`,
/// `\n`, `\r`, `\t`, the other control characters as `\u00xx` (lowercase) and everything
/// else (U+007F, U+2028 and U+2029 too) as it is.
fn write_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// A number as `JSON.stringify` writes it (the ECMAScript `Number::toString` algorithm):
/// no `.0` on integers, `-0` is `0`, exponential notation (`1e+21`, `1e-7`) only outside
/// [1e-6, 1e21), `null` for non-finite values.
fn write_number(out: &mut String, x: f64) {
    if !x.is_finite() {
        out.push_str("null");
        return;
    }
    if x == 0.0 {
        out.push('0');
        return;
    }
    if x < 0.0 {
        out.push('-');
    }
    // Rust writes the shortest digits that round-trip to the same number, `d.ddde<exp>`: the
    // same digits as JavaScript. What changes is where it puts the decimal point.
    let scientific = format!("{:e}", x.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    // The value is 0.<digits> × 10^n.
    let n = exponent + 1;
    if k <= n && n <= 21 {
        out.push_str(&digits);
        out.extend(std::iter::repeat('0').take((n - k) as usize));
    } else if 0 < n && n <= 21 {
        out.push_str(&digits[..n as usize]);
        out.push('.');
        out.push_str(&digits[n as usize..]);
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        out.extend(std::iter::repeat('0').take((-n) as usize));
        out.push_str(&digits);
    } else {
        out.push_str(&digits[..1]);
        if k > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        out.push(if n - 1 < 0 { '-' } else { '+' });
        out.push_str(&(n - 1).abs().to_string());
    }
}
