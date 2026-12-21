//! Round trip on the golden corpus: every `tests/golden/*/attesi/doc.json` (the JSON that today's
//! app writes) must come back identical byte for byte, and follow the schema.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use lettera_model::{from_json, schema, to_json, validate, Attrs, Node, NodeType};

fn golden_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

/// All the `doc.json` files of the corpus, with the name of the document.
fn doc_json() -> Vec<(String, String)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(golden_root()).unwrap() {
        let dir = entry.unwrap().path();
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        // `doc-assestato.json` is there only when the editor's first transaction changes the
        // document (the trailing paragraph of TrailingNode): see tests/golden/README.md.
        for (file, label) in [
            ("attesi/doc.json", name.clone()),
            ("attesi/doc-assestato.json", format!("{name} (settled)")),
        ] {
            let file = dir.join(file);
            if file.is_file() {
                found.push((label, fs::read_to_string(&file).unwrap()));
            }
        }
    }
    found.sort();
    found
}

#[test]
fn the_golden_corpus_is_complete() {
    let docs = doc_json();
    assert!(
        docs.len() >= 14,
        "expected at least 14 doc.json files, found {}",
        docs.len()
    );
    assert!(docs.iter().any(|(name, _)| name == "romanzo-150k"));
}

#[test]
fn every_doc_json_round_trips_byte_for_byte() {
    let docs = doc_json();
    for (name, original) in &docs {
        let tree = from_json(original).unwrap_or_else(|e| panic!("{name}: {e}"));
        // doc.json is `JSON.stringify(editor.getJSON(), null, 2) + "\n"`.
        let rewritten = to_json(&tree) + "\n";
        assert!(
            rewritten == *original,
            "{name}: the rewritten JSON differs from the original"
        );
    }
    println!("byte for byte round trip: {} doc.json files", docs.len());
}

#[test]
fn every_doc_json_follows_the_schema() {
    for (name, original) in doc_json() {
        let tree = from_json(&original).unwrap();
        assert_eq!(tree.kind, NodeType::Doc, "{name}");
        validate(&tree).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

/// How long the novel (1.76 MB) takes: reading, writing, validation. The real timing is that of
/// `cargo test --release`; here it is only printed.
#[test]
fn novel_timings() {
    let original = fs::read_to_string(golden_root().join("romanzo-150k/attesi/doc.json")).unwrap();
    let t0 = Instant::now();
    let tree = from_json(&original).unwrap();
    let read_time = t0.elapsed();
    let t1 = Instant::now();
    let rewritten = to_json(&tree);
    let write_time = t1.elapsed();
    let t2 = Instant::now();
    validate(&tree).unwrap();
    let validate_time = t2.elapsed();
    assert_eq!(rewritten.len() + 1, original.len());
    println!(
        "novel ({} bytes): from_json {read_time:?}, to_json {write_time:?}, round trip {:?}, validate {validate_time:?}",
        original.len(),
        read_time + write_time
    );
}

/// All the nodes of a tree, in order.
fn visit<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    out.push(node);
    for child in &node.content {
        visit(child, out);
    }
}

#[test]
fn the_schema_has_no_types_unknown_to_the_corpus_and_vice_versa() {
    // Every type that appears in the corpus is in the schema (`validate` already says so); here we
    // list the schema types that the corpus never uses, so that we do not forget them.
    let mut seen = BTreeSet::new();
    for (_, original) in doc_json() {
        let tree = from_json(&original).unwrap();
        let mut nodes = Vec::new();
        visit(&tree, &mut nodes);
        seen.extend(nodes.iter().map(|n| n.kind.name().to_owned()));
    }
    let missing: Vec<&str> = schema()
        .nodes()
        .iter()
        .map(|d| d.name)
        .filter(|n| !seen.contains(*n))
        .collect();
    assert_eq!(
        missing,
        ["footnoteRenumber"],
        "schema nodes that no doc.json uses"
    );
}

fn keys(attrs: &Attrs) -> Vec<String> {
    attrs.keys().map(str::to_owned).collect()
}

#[test]
fn a_new_node_has_its_attributes_in_tiptap_order() {
    // The order that TipTap writes, taken by hand from the attributes in the corpus.
    let expected: [(NodeType, &[&str]); 4] = [
        (NodeType::Heading, &["textAlign", "level"]),
        (
            NodeType::Image,
            &[
                "src",
                "alt",
                "title",
                "width",
                "height",
                "relativeSrc",
                "widthPreset",
                "caption",
                "placeholder",
                "phWidth",
                "phHeight",
            ],
        ),
        (
            NodeType::Table,
            &[
                "padding",
                "lineHeight",
                "borderStyle",
                "borderColor",
                "borderWidth",
                "align",
                "valign",
            ],
        ),
        (
            NodeType::TableCell,
            &["colspan", "rowspan", "colwidth", "align", "backgroundColor"],
        ),
    ];
    // A real node from the corpus, for each type: its keys are those of a new node.
    let mut real: Vec<(NodeType, Vec<String>)> = Vec::new();
    for (_, original) in doc_json() {
        let tree = from_json(&original).unwrap();
        let mut nodes = Vec::new();
        visit(&tree, &mut nodes);
        for n in nodes {
            if expected.iter().any(|(t, _)| *t == n.kind) && !real.iter().any(|(t, _)| *t == n.kind)
            {
                real.push((n.kind.clone(), keys(&n.attrs)));
            }
        }
    }
    assert_eq!(
        real.len(),
        expected.len(),
        "the corpus has at least one node of each type"
    );

    for (kind, order) in expected {
        let fresh = Node::new(kind.clone());
        assert_eq!(keys(&fresh.attrs), order, "{}: schema order", kind.name());
        let real_keys = real
            .iter()
            .find(|(t, _)| *t == kind)
            .map(|(_, k)| k)
            .unwrap();
        assert_eq!(
            &keys(&fresh.attrs),
            real_keys,
            "{}: order of the real nodes in the corpus",
            kind.name()
        );
    }
}
