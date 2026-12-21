//! Round trip properties on randomly generated trees.

#![allow(clippy::unwrap_used)]

use lettera_model::{from_json, to_json, Attrs, Mark, MarkType, Node, NodeType, Value};
use proptest::collection::vec;
use proptest::prelude::*;

/// A finite number: integers (large ones too), decimals and any f64.
fn number() -> impl Strategy<Value = f64> {
    prop_oneof![
        (-1_000_000i64..1_000_000).prop_map(|n| n as f64),
        (-1_000_000i64..1_000_000, 0u32..8).prop_map(|(n, e)| n as f64 / 10f64.powi(e as i32)),
        any::<f64>().prop_filter("finite", |x| x.is_finite()),
    ]
}

/// A map with all different keys, also with unusual characters.
fn map(values: impl Strategy<Value = Value>) -> impl Strategy<Value = Attrs> {
    vec((".{0,8}", values), 0..5).prop_map(|entries| {
        let mut attrs = Attrs::new();
        for (k, v) in entries {
            attrs.insert(k, v);
        }
        attrs
    })
}

fn value() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        number().prop_map(Value::Number),
        ".{0,12}".prop_map(Value::String),
    ];
    leaf.prop_recursive(3, 16, 4, |inner| {
        prop_oneof![
            vec(inner.clone(), 0..4).prop_map(Value::Array),
            map(inner).prop_map(Value::Object),
        ]
    })
}

fn node_type() -> impl Strategy<Value = NodeType> {
    prop_oneof![
        Just(NodeType::Doc),
        Just(NodeType::Paragraph),
        Just(NodeType::Text),
        Just(NodeType::Heading),
        Just(NodeType::Table),
        Just(NodeType::Image),
        "[a-zA-Z]{1,10}".prop_map(|s| NodeType::from_name(&s)),
    ]
}

fn mark_type() -> impl Strategy<Value = MarkType> {
    prop_oneof![
        Just(MarkType::Bold),
        Just(MarkType::Link),
        Just(MarkType::Highlight),
        "[a-zA-Z]{1,10}".prop_map(|s| MarkType::from_name(&s)),
    ]
}

fn mark() -> impl Strategy<Value = Mark> {
    (mark_type(), map(value())).prop_map(|(kind, attrs)| Mark { kind, attrs })
}

fn node() -> impl Strategy<Value = Node> {
    let leaf = (
        node_type(),
        map(value()),
        vec(mark(), 0..3),
        proptest::option::of(".{0,20}"),
    )
        .prop_map(|(kind, attrs, marks, text)| Node {
            kind,
            attrs,
            content: Vec::new(),
            marks,
            text,
        });
    leaf.prop_recursive(4, 64, 6, |inner| {
        (
            node_type(),
            map(value()),
            vec(inner, 0..6),
            vec(mark(), 0..2),
            proptest::option::of(".{0,20}"),
        )
            .prop_map(|(kind, attrs, content, marks, text)| Node {
                kind,
                attrs,
                content,
                marks,
                text,
            })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn from_json_and_to_json_are_inverses(tree in node()) {
        let text = to_json(&tree);
        prop_assert_eq!(from_json(&text), Ok(tree));
    }

    #[test]
    fn to_json_is_a_fixed_point(tree in node()) {
        let text = to_json(&tree);
        prop_assert_eq!(to_json(&from_json(&text).unwrap()), text);
    }

    #[test]
    fn the_written_text_is_valid_json_with_the_same_keys(tree in node()) {
        // An independent parser reads what we write, and an object always has `type`.
        let parsed: serde_json::Value = serde_json::from_str(&to_json(&tree)).unwrap();
        prop_assert_eq!(parsed["type"].as_str(), Some(tree.kind.name()));
    }
}
