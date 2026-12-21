//! Random documents and options for the oracle of ODT writing (`bin/oracle_odt.rs`). With the same seed it
//! gives the same cases.
//!
//! It starts from the documents of [`generate_md`](crate::generate_md) (every node and mark, nasty text) and
//! adds what only the office writers look at: column widths and merged cells, page breaks, footnotes that
//! point to each other in all ways, colours in every form, nodes out of their place, variables, pictures of
//! many sizes and every option of the export. The documents need not be valid for the schema (`pageBreak` is
//! not in it).

use lettera_model::{Attrs, Mark, MarkType, Node, NodeType, Value};
use serde_json::{json, Map, Value as Json};

use crate::generate_md::{document, nasty_text, Rng};
use crate::odt::to_hex;

pub(crate) fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn number(n: f64) -> Value {
    Value::Number(n)
}

const COLOURS: &[&str] = &[
    "#ff0000",
    "#AbC",
    " #00ff0080 ",
    "#12345",
    "rgb(1, 2, 3)",
    "RGBA(300,0,0,.5)",
    "rgb(12 34\u{a0}56",
    "rgb(,1,2,3)",
    "red",
    "",
    "#gggggg",
    "rgb(999999999999999999999,0,0)",
];

const SOURCES: &[&str] = &[
    "data:image/png;base64,AAAA",
    "localfile://localhost/x/a b.png",
    "https://x.org/a(b).png",
    "img/a.png",
    "b.jpg",
];

const KEYS: &[&str] = &["autore", "titolo", "k", "data", "a b", "a\"b", "a>b", "a&b", " x ", "{{x}}", "a\tb", ""];
const OBJECT_MEMBERS: &[&str] = &["constructor", "toString", "__proto__", "valueOf"];

const RUNS: &[&str] = &[
    "  ",
    "   ",
    "          ",
    " \t ",
    "\t",
    "\n",
    "\n  ",
    " \n ",
    "\r",
    "\u{1}",
    "\u{8}\u{b}\u{c}",
    "\u{e}\u{1f}",
    "\u{fffe}\u{ffff}",
    "&<>\"'",
    "\u{a0}  ",
];

/// Spans of a cell: mostly small, sometimes nonsense (but not huge: the TypeScript would run out of memory).
fn span(r: &mut Rng) -> Value {
    match r.up_to(24) {
        0 => number(0.0),
        1 => number(-1.0),
        2 => Value::Null,
        3 => text("2"),
        4 => text("x"),
        5 => number(1.5),
        6 => number(2.5),
        7..=12 => number(2.0),
        13 | 14 => number(3.0),
        15 => number(7.0),
        _ => number(1.0),
    }
}

fn column_widths(r: &mut Rng) -> Value {
    match r.up_to(8) {
        0 => Value::Null,
        1 => text("100"),
        2 => Value::Array(Vec::new()),
        _ => {
            let count = 1 + r.up_to(3);
            let widths = (0..count)
                .map(|_| match r.up_to(10) {
                    0 => number(0.0),
                    1 => Value::Null,
                    2 => text("120"),
                    3 => number(-5.0),
                    4 => number(1e308),
                    5 => number(0.001),
                    _ => number(25.0 * (1 + r.up_to(30)) as f64 + if r.one_in(3) { 0.3 } else { 0.0 }),
                })
                .collect();
            Value::Array(widths)
        }
    }
}

fn footnote_attrs(r: &mut Rng, attrs: &mut Attrs) {
    let id = match r.up_to(8) {
        0 => Value::Null,
        1 => text(""),
        2 => text("fn-b"),
        3 => text("fn-c"),
        4 => text("fn-d"),
        _ => text("fn-a"),
    };
    attrs.insert("id", id);
    if r.one_in(2) {
        let index = match r.up_to(8) {
            0 => Value::Null,
            1 => number(0.0),
            2 => text("2"),
            3 => text("x"),
            4 => number(2.5),
            _ => number((1 + r.up_to(3)) as f64),
        };
        attrs.insert("index", index);
    }
}

fn colour_mark(r: &mut Rng, kind: MarkType) -> Mark {
    let mut mark = Mark::new(kind);
    let colour = if r.one_in(8) { Value::Null } else { text(r.pick(COLOURS)) };
    mark.attrs.insert("color", colour);
    mark
}

/// Colours and, now and then, the same marks in another order: two styles for the TypeScript.
fn marks(r: &mut Rng, node: &mut Node) {
    for mark in &mut node.marks {
        if matches!(mark.kind, MarkType::Highlight | MarkType::TextStyle) && !r.one_in(3) {
            *mark = colour_mark(r, mark.kind.clone());
        }
        if mark.kind == MarkType::Link && r.one_in(3) {
            mark.attrs.insert("href", text(r.pick(&["https://a.it", "#qui", "x&\"<y>", "a\nb", ""])));
        }
    }
    if node.kind == NodeType::Text && r.one_in(10) {
        let kind = if r.one_in(2) { MarkType::Highlight } else { MarkType::TextStyle };
        node.marks.retain(|m| m.kind != kind);
        node.marks.push(colour_mark(r, kind));
    }
    if r.one_in(5) {
        node.marks.reverse();
    }
}

fn decorate(r: &mut Rng, node: &mut Node) {
    marks(r, node);
    match node.kind {
        NodeType::Text => {
            if r.one_in(6) {
                if let Some(t) = node.text.as_mut() {
                    let run = r.pick(RUNS);
                    match r.up_to(3) {
                        0 => t.insert_str(0, run),
                        1 => t.push_str(run),
                        _ => *t = run.to_owned(),
                    }
                }
            }
        }
        NodeType::TableCell | NodeType::TableHeader => {
            if r.one_in(3) {
                node.attrs.insert("colspan", span(r));
            }
            if r.one_in(5) {
                node.attrs.insert("rowspan", span(r));
            }
            if r.one_in(3) {
                node.attrs.insert("colwidth", column_widths(r));
            }
        }
        NodeType::FootnoteRef | NodeType::FootnoteContent => footnote_attrs(r, &mut node.attrs),
        NodeType::Heading | NodeType::Paragraph => {
            if r.one_in(6) {
                node.attrs.insert("textAlign", text(r.pick(&["justify", "right", "center", "left"])));
            }
        }
        NodeType::Callout => {
            if r.one_in(12) {
                node.attrs.insert("type", text(r.pick(OBJECT_MEMBERS)));
            } else if r.one_in(3) {
                node.attrs.insert("type", text(r.pick(&["tip", "danger", "warning", "info"])));
            }
        }
        NodeType::Variable => {
            if r.one_in(3) {
                let key = if r.one_in(10) { r.pick(OBJECT_MEMBERS) } else { r.pick(KEYS) };
                node.attrs.insert("key", text(key));
            }
        }
        NodeType::Image => {
            if r.one_in(2) {
                node.attrs.insert("src", text(r.pick(SOURCES)));
            }
            if r.one_in(6) {
                node.attrs.insert("width", text(r.pick(&["50", "x", ""])));
            }
        }
        _ => {}
    }
    node.content.iter_mut().for_each(|c| decorate(r, c));
}

/// What can hold blocks: where page breaks and the other additions go.
fn holds_blocks(kind: &NodeType) -> bool {
    matches!(
        kind,
        NodeType::Doc
            | NodeType::Blockquote
            | NodeType::Callout
            | NodeType::ListItem
            | NodeType::TaskItem
            | NodeType::TableCell
            | NodeType::TableHeader
            | NodeType::LayoutColumn
    )
}

pub(crate) fn with(kind: NodeType, content: Vec<Node>) -> Node {
    let mut node = Node::new(kind);
    node.content = content;
    node
}

/// A small block of another document, to put inside a container.
fn extra_block(r: &mut Rng) -> Node {
    let mut donor = document(r.next_u64(), 0).0;
    let block = if donor.content.is_empty() { Node::new(NodeType::Paragraph) } else { donor.content.swap_remove(0) };
    match r.up_to(16) {
        0 => Node::text(nasty_text(r, 3) + "x"),
        1 => Node::new(NodeType::HardBreak),
        2 => with(NodeType::ListItem, vec![block]),
        3 => with(NodeType::TableRow, vec![with(NodeType::TableCell, vec![block])]),
        4 => Node::new(NodeType::FootnoteRef),
        5 => with(NodeType::Other("sconosciuto".to_owned()), vec![block]),
        6 => with(NodeType::Other("sconosciuto".to_owned()), vec![Node::text("y")]),
        7 => Node::new(NodeType::Table),
        8 => with(NodeType::BulletList, Vec::new()),
        9 => with(NodeType::FootnoteContent, Vec::new()),
        10 => {
            let paragraphs = (0..2).map(|_| with(NodeType::Paragraph, vec![Node::new(NodeType::FootnoteRef)]));
            with(NodeType::FootnoteContent, paragraphs.collect())
        }
        _ => block,
    }
}

fn add_blocks(r: &mut Rng, node: &mut Node, depth: usize) {
    if holds_blocks(&node.kind) && depth < 8 {
        let mut i = 0;
        while i <= node.content.len() {
            if r.one_in(14) {
                node.content.insert(i, with(NodeType::Other("pageBreak".to_owned()), Vec::new()));
                i += 1;
            }
            if r.one_in(if node.kind == NodeType::Doc { 8 } else { 30 }) {
                node.content.insert(i, extra_block(r));
                i += 1;
            }
            i += 1;
        }
    }
    node.content.iter_mut().for_each(|c| add_blocks(r, c, depth + 1));
}

fn options(r: &mut Rng) -> Json {
    let mut o = Map::new();
    let mut set = |k: &str, v: Json| o.insert(k.to_owned(), v);
    set("title", json!(nasty_text(r, 4)));
    let (year, month, day) = (r.up_to(40), 1 + r.up_to(12), 1 + r.up_to(28));
    let (hour, minute, second) = (r.up_to(24), r.up_to(60), r.up_to(60));
    set("created", json!(format!("20{year:02}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")));
    if r.one_in(2) {
        set("style", json!(r.pick(&["classic", "modern"])));
    }
    if r.one_in(2) {
        set("author", json!(if r.one_in(3) { r.pick(&["", "\u{1}", "A & <B>"]).to_owned() } else { nasty_text(r, 3) }));
    }
    if r.one_in(2) {
        set("language", json!(r.pick(&["it", "en", "fr", "es", "de", "pt", "disabled"])));
    }
    if r.one_in(5) {
        set("bodyFont", json!(r.pick(&["", "Arial", "O'Brien & <Sons> \"x\"", "Libertinus Serif"])));
    }
    if r.one_in(3) {
        set("fontSizePt", json!(r.pick(&[11.0, 12.0, 12.5, 9.0, 8.333333333, 0.0, -1.0, 72.0, 10.55, 1e21])));
    }
    if r.one_in(3) {
        set("lineSpacing", json!(r.pick(&["single", "onePointFive", "double"])));
    }
    if r.one_in(3) {
        set("margins", json!(r.pick(&["narrow", "normal", "wide"])));
    }
    if r.one_in(3) {
        let position = r.pick(&["bottomCenter", "bottomRight", ""]);
        set("pageNumbers", if position.is_empty() { json!(false) } else { json!(position) });
    }
    if r.one_in(2) {
        let mut variables = Map::new();
        for _ in 0..r.up_to(5) {
            let key = if r.one_in(12) { r.pick(OBJECT_MEMBERS) } else { r.pick(KEYS) };
            let value = if r.one_in(5) { String::new() } else { nasty_text(r, 3) };
            variables.insert(key.to_owned(), json!(value));
        }
        set("variables", Json::Object(variables));
    }
    let mut images = Map::new();
    for src in SOURCES {
        if r.one_in(4) {
            images.insert((*src).to_owned(), Json::Null);
            continue;
        }
        let side = |r: &mut Rng| r.pick(&[0u32, 1, 7, 20, 40, 333, 640, 1000, 3000, 5000, 1_000_000, u32::MAX]);
        let data: Vec<u8> = (0..r.up_to(40)).map(|_| r.next_u64() as u8).collect();
        let image = json!({
            "type": r.pick(&["png", "jpg", "gif", "bmp"]),
            "width": side(r),
            "height": side(r),
            "hex": to_hex(&data),
        });
        images.insert((*src).to_owned(), image);
    }
    set("images", Json::Object(images));
    Json::Object(o)
}

/// A document and the options of its export (in the JSON form of [`crate::odt`]), from the seed and the
/// sequence number.
pub fn case(seed: u64, index: u64) -> (Node, Json) {
    let mut r = Rng::new(seed ^ index.wrapping_mul(0xD6E8_FEB8_6659_FD93));
    r.next_u64();
    let (mut doc, _) = document(r.next_u64(), index);
    // Some documents are longer, so that there are more footnotes, styles and tables together.
    for _ in 0..[0, 0, 0, 1, 3][r.up_to(5)] {
        doc.content.extend(document(r.next_u64(), index).0.content);
    }
    add_blocks(&mut r, &mut doc, 0);
    decorate(&mut r, &mut doc);
    (doc, options(&mut r))
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn cases_touch_what_the_office_writers_look_at_and_do_not_change_with_the_same_seed() {
        fn gather(n: &Node, seen: &mut std::collections::BTreeSet<&'static str>) {
            match &n.kind {
                NodeType::Other(name) if name == "pageBreak" => drop(seen.insert("page break")),
                NodeType::TableCell if n.attrs.get("colspan") == Some(&Value::Number(2.0)) => {
                    seen.insert("merged cell");
                }
                NodeType::TableCell if matches!(n.attrs.get("colwidth"), Some(Value::Array(_))) => {
                    seen.insert("column widths");
                }
                NodeType::TableCell if n.content.iter().any(|c| c.kind == NodeType::Table) => {
                    seen.insert("table in a table");
                }
                NodeType::ListItem if n.content.iter().any(|c| c.kind == NodeType::BulletList) => {
                    seen.insert("list in a list");
                }
                NodeType::FootnoteContent if n.content.is_empty() => drop(seen.insert("note without text")),
                _ => {}
            }
            n.content.iter().for_each(|c| gather(c, seen));
        }
        let mut seen = std::collections::BTreeSet::new();
        for i in 0..1000 {
            let (doc, options) = case(1, i);
            assert_eq!((&doc, &options), (&case(1, i).0, &case(1, i).1));
            assert!(crate::odt::options_from_json(&options).is_ok(), "{options}");
            gather(&doc, &mut seen);
        }
        assert_eq!(seen.len(), 6, "{seen:?}");
    }
}
