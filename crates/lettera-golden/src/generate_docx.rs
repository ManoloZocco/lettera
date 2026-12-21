//! Random documents and options for the oracle of DOCX writing (`bin/oracle_docx.rs`). With the same seed it
//! gives the same cases.
//!
//! It starts from the cases of [`generate_odt`](crate::generate_odt), which already have what the two office
//! writers look at, and adds what only the DOCX writer does: the placeholders that the `docx` library fills
//! in after writing, list starts and heading levels that are not whole numbers, long fragments of addresses,
//! values that are not text where text is expected, cells merged down several rows, lists nested past the
//! last level, footnotes with hyperlinks and pictures, and pictures with the same bytes.

use lettera_model::{Mark, MarkType, Node, NodeType, Value};
use serde_json::{json, Value as Json};

use crate::generate_md::Rng;
use crate::generate_odt::{self, text, with};

const PLACEHOLDERS: &[&str] = &[
    "{bullets-0}",
    "{ordered-1-0}",
    "{ordered-2-0}",
    "{default-bullet-numbering-0}",
    "{bullets-1}",
    "{{bullets-0}}",
    "{a{ordered-1-0}b}",
    "{",
    "}",
    "{}",
    "{0}",
];

fn address(r: &mut Rng) -> String {
    let fragment = "f".repeat(r.pick(&[1usize, 254, 255, 256, 300]));
    let emoji = "\u{1F600}".repeat(r.pick(&[127usize, 128]));
    match r.up_to(8) {
        0 => format!("https://a.it/p#{fragment}"),
        1 => format!("https://a.it/p#{emoji}"),
        2 => "https://a.it/#a#b".to_owned(),
        3 => "https://a.it/#".to_owned(),
        4 => "a#\"<&>'".to_owned(),
        5 => "{bullets-0}".to_owned(),
        6 => "https://a.it/{ordered-1-0}#{bullets-0}".to_owned(),
        _ => "https://b.it".to_owned(),
    }
}

fn odd_value(r: &mut Rng) -> Value {
    match r.up_to(6) {
        0 => Value::Number(5.0),
        1 => Value::Number(0.0),
        2 => Value::Bool(true),
        3 => text("a \"<&>' b"),
        4 => text("{bullets-0}"),
        _ => Value::Null,
    }
}

fn decorate(r: &mut Rng, node: &mut Node) {
    match node.kind {
        NodeType::Text => {
            if r.one_in(25) {
                if let Some(t) = node.text.as_mut() {
                    t.push_str(r.pick(PLACEHOLDERS));
                }
            }
            if r.one_in(30) {
                let mut link = Mark::new(MarkType::Link);
                link.attrs.insert("href", text(&address(r)));
                node.marks.retain(|m| m.kind != MarkType::Link);
                node.marks.push(link);
            }
        }
        NodeType::OrderedList => {
            if r.one_in(6) {
                let start = r.pick(&[0.0, -3.0, 2.5, 1.0, 7.0, 1000.0, 1e21]);
                let start = if r.one_in(12) { text("Infinity") } else { Value::Number(start) };
                node.attrs.insert("start", start);
            }
        }
        NodeType::Heading => {
            if r.one_in(10) {
                let level = r.pick(&[0.0, 2.5, 7.0, -1.0, 5.0, 6.0]);
                node.attrs.insert("level", Value::Number(level));
            }
        }
        NodeType::Image => {
            for name in ["alt", "caption"] {
                if r.one_in(4) {
                    node.attrs.insert(name, odd_value(r));
                }
            }
        }
        NodeType::TaskItem => {
            if r.one_in(8) {
                node.attrs.insert("checked", odd_value(r));
            }
        }
        NodeType::TableCell | NodeType::TableHeader if r.one_in(12) => {
            node.attrs.insert("rowspan", Value::Number(r.pick(&[2.0, 3.0, 4.0, 1.5, 2.5, 40.0])));
        }
        _ => {}
    }
    node.content.iter_mut().for_each(|c| decorate(r, c));
}

/// A list nested past the nine levels of Word, with something after the inner list at every level.
fn deep_list(r: &mut Rng, levels: usize) -> Node {
    let kind = |r: &mut Rng| match r.up_to(3) {
        0 => NodeType::BulletList,
        1 => NodeType::OrderedList,
        _ => NodeType::TaskList,
    };
    let paragraph = || with(NodeType::Paragraph, vec![Node::text("x")]);
    let mut list = with(kind(r), vec![with(NodeType::ListItem, vec![paragraph()])]);
    for _ in 1..levels {
        let mut item = vec![paragraph(), list];
        if r.one_in(4) {
            item.push(with(NodeType::Blockquote, vec![paragraph()]));
        }
        list = with(kind(r), vec![with(NodeType::ListItem, item)]);
    }
    list
}

/// A footnote with what the other writers seldom put together: links, pictures and references.
fn rich_note(r: &mut Rng, id: &str) -> [Node; 2] {
    let mut linked = Node::text("l");
    let mut link = Mark::new(MarkType::Link);
    link.attrs.insert("href", text(&address(r)));
    linked.marks.push(link);
    let mut reference = Node::new(NodeType::FootnoteRef);
    reference.attrs.insert("id", text(id));
    let mut inside = vec![linked];
    if r.one_in(3) {
        inside.push(reference.clone());
    }
    let mut note = with(NodeType::FootnoteContent, vec![with(NodeType::Paragraph, inside)]);
    note.attrs.insert("id", text(id));
    [with(NodeType::Paragraph, vec![reference]), note]
}

/// Gives some pictures the bytes of another one, with the same type or not.
fn repeat_pictures(r: &mut Rng, options: &mut Json) {
    let Some(images) = options["images"].as_object_mut() else { return };
    let Some(first) = images.values().find(|v| !v.is_null()).cloned() else { return };
    for image in images.values_mut().filter(|v| !v.is_null()) {
        if r.one_in(3) {
            image["hex"] = first["hex"].clone();
            if r.one_in(2) {
                image["type"] = first["type"].clone();
            }
        }
    }
}

/// A document and the options of its export (in the JSON form of [`crate::odt`]), from the seed and the
/// sequence number.
pub fn case(seed: u64, index: u64) -> (Node, Json) {
    let (mut doc, mut options) = generate_odt::case(seed, index);
    let mut r = Rng::new(seed ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    r.next_u64();
    decorate(&mut r, &mut doc);
    if r.one_in(20) {
        let levels = 1 + r.up_to(12);
        doc.content.push(deep_list(&mut r, levels));
    }
    for id in ["fn-x", "fn-y"] {
        if r.one_in(10) {
            let [reference, note] = rich_note(&mut r, id);
            let at = r.up_to(doc.content.len() + 1);
            doc.content.insert(at, reference);
            doc.content.push(note);
        }
    }
    repeat_pictures(&mut r, &mut options);
    if r.one_in(10) {
        options["title"] = json!(r.pick(PLACEHOLDERS));
    }
    if r.one_in(12) {
        options["bodyFont"] = json!(r.pick(PLACEHOLDERS));
    }
    (doc, options)
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn cases_touch_what_the_docx_writer_looks_at_and_do_not_change_with_the_same_seed() {
        fn gather(n: &Node, seen: &mut std::collections::BTreeSet<&'static str>) {
            if n.text.as_deref().is_some_and(|t| t.contains("{bullets-0}")) {
                seen.insert("placeholder");
            }
            match n.kind {
                NodeType::TableCell if n.attrs.get("rowspan") == Some(&Value::Number(3.0)) => {
                    seen.insert("merged down");
                }
                NodeType::OrderedList if n.attrs.get("start") == Some(&Value::Number(2.5)) => {
                    seen.insert("fractional start");
                }
                NodeType::Image if n.attrs.get("caption") == Some(&Value::Number(5.0)) => {
                    seen.insert("caption that is not text");
                }
                NodeType::FootnoteContent if n.attrs.get("id") == Some(&text("fn-x")) => {
                    seen.insert("note with a link");
                }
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
        assert_eq!(seen.len(), 5, "{seen:?}");
    }
}
