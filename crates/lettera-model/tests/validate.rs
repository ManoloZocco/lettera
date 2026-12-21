//! `from_json` and `validate` against wrong JSON and wrong trees.

#![allow(clippy::unwrap_used)]

use lettera_model::{
    from_json, validate, Attrs, Error, Mark, MarkType, Node, NodeType, Reason, Value,
};

fn invalid(node: &Node) -> (String, Reason) {
    match validate(node) {
        Err(Error::Invalid { path, reason }) => (path, reason),
        other => panic!("expected an invalid document, found {other:?}"),
    }
}

fn with_children(kind: NodeType, children: Vec<Node>) -> Node {
    Node {
        content: children,
        ..Node::new(kind)
    }
}

fn paragraph(text: &str) -> Node {
    with_children(NodeType::Paragraph, vec![Node::text(text)])
}

fn with_marks(mut node: Node, marks: &[MarkType]) -> Node {
    node.marks = marks.iter().cloned().map(Mark::new).collect();
    node
}

#[test]
fn a_simple_document_is_valid() {
    let doc = with_children(NodeType::Doc, vec![paragraph("Ciao")]);
    assert_eq!(validate(&doc), Ok(()));
}

#[test]
fn the_empty_document_is_not_valid() {
    // `doc` wants at least one block (`block+`), as in ProseMirror.
    let (path, reason) = invalid(&Node::new(NodeType::Doc));
    assert_eq!(path, "");
    assert_eq!(
        reason,
        Reason::IncompleteContent {
            expression: "block+".into()
        }
    );
}

#[test]
fn an_unknown_type_is_read_but_does_not_validate() {
    let doc = from_json(r#"{"type":"doc","content":[{"type":"sezione"}]}"#).unwrap();
    assert_eq!(doc.content[0].kind, NodeType::Other("sezione".into()));
    let (path, reason) = invalid(&doc);
    assert_eq!(path, "/content/0");
    assert_eq!(reason, Reason::UnknownNodeType("sezione".into()));
}

#[test]
fn children_that_cannot_be_there() {
    let doc = with_children(
        NodeType::Doc,
        vec![with_children(NodeType::BulletList, vec![paragraph("x")])],
    );
    let (path, reason) = invalid(&doc);
    assert_eq!(path, "/content/0");
    assert_eq!(
        reason,
        Reason::ChildNotAllowed {
            index: 0,
            kind: "paragraph".into()
        }
    );
}

#[test]
fn a_list_item_starts_with_a_paragraph() {
    let heading = with_children(NodeType::Heading, vec![Node::text("T")]);
    let item = with_children(NodeType::ListItem, vec![heading]);
    let doc = with_children(
        NodeType::Doc,
        vec![with_children(NodeType::BulletList, vec![item])],
    );
    let (path, reason) = invalid(&doc);
    assert_eq!(path, "/content/0/content/0");
    assert_eq!(
        reason,
        Reason::ChildNotAllowed {
            index: 0,
            kind: "heading".into()
        }
    );
}

#[test]
fn a_table_without_rows_is_incomplete() {
    let doc = with_children(NodeType::Doc, vec![Node::new(NodeType::Table)]);
    let (path, reason) = invalid(&doc);
    assert_eq!(path, "/content/0");
    assert_eq!(
        reason,
        Reason::IncompleteContent {
            expression: "tableRow+".into()
        }
    );
}

#[test]
fn empty_or_misplaced_text() {
    let empty = with_children(
        NodeType::Doc,
        vec![with_children(NodeType::Paragraph, vec![Node::text("")])],
    );
    assert_eq!(
        invalid(&empty),
        ("/content/0/content/0".into(), Reason::EmptyText)
    );

    let mut without_text = Node::new(NodeType::Text);
    without_text.text = None;
    let doc = with_children(
        NodeType::Doc,
        vec![with_children(NodeType::Paragraph, vec![without_text])],
    );
    assert_eq!(invalid(&doc).1, Reason::InconsistentText);

    let mut with_text = Node::new(NodeType::Paragraph);
    with_text.text = Some("x".into());
    let doc = with_children(NodeType::Doc, vec![with_text]);
    assert_eq!(invalid(&doc).1, Reason::InconsistentText);
}

#[test]
fn unknown_attributes() {
    let mut p = paragraph("x");
    p.attrs.insert("colore", Value::Null);
    let doc = with_children(NodeType::Doc, vec![p]);
    assert_eq!(
        invalid(&doc).1,
        Reason::UnknownAttribute {
            owner: "paragraph".into(),
            attribute: "colore".into()
        }
    );
}

#[test]
fn a_missing_attribute_is_fine() {
    // No made-up default: a missing attribute stays missing, and ProseMirror fills it in.
    let mut p = with_children(NodeType::Paragraph, vec![Node::text("x")]);
    p.attrs = Attrs::new();
    assert_eq!(validate(&with_children(NodeType::Doc, vec![p])), Ok(()));
}

#[test]
fn allowed_incompatible_and_ordered_marks() {
    let in_paragraph = |marks: &[MarkType]| {
        let t = with_marks(Node::text("x"), marks);
        with_children(
            NodeType::Doc,
            vec![with_children(NodeType::Paragraph, vec![t])],
        )
    };
    // The order of the schema: link, highlight, textStyle, bold, code, italic, ...
    assert_eq!(
        validate(&in_paragraph(&[
            MarkType::Link,
            MarkType::Bold,
            MarkType::Italic
        ])),
        Ok(())
    );

    assert_eq!(
        invalid(&in_paragraph(&[MarkType::Italic, MarkType::Bold])).1,
        Reason::MarksOutOfOrder("italic".into(), "bold".into())
    );
    assert_eq!(
        invalid(&in_paragraph(&[MarkType::Bold, MarkType::Bold])).1,
        Reason::IncompatibleMarks("bold".into(), "bold".into())
    );
    // Code excludes the other formatting marks.
    assert_eq!(
        invalid(&in_paragraph(&[MarkType::Bold, MarkType::Code])).1,
        Reason::IncompatibleMarks("bold".into(), "code".into())
    );
    assert_eq!(
        invalid(&in_paragraph(&[MarkType::Other("sfondo".into())])).1,
        Reason::UnknownMarkType("sfondo".into())
    );
}

#[test]
fn marks_only_go_where_the_parent_allows_them() {
    // There are no marks in a code block.
    let code = with_children(
        NodeType::CodeBlock,
        vec![with_marks(Node::text("x = 1"), &[MarkType::Bold])],
    );
    let doc = with_children(NodeType::Doc, vec![code]);
    let (path, reason) = invalid(&doc);
    assert_eq!(path, "/content/0/content/0");
    assert_eq!(reason, Reason::MarkNotAllowed("bold".into()));

    // And there are none on a block inside another block.
    let blockquote = with_children(
        NodeType::Blockquote,
        vec![with_marks(paragraph("x"), &[MarkType::Bold])],
    );
    let doc = with_children(NodeType::Doc, vec![blockquote]);
    assert_eq!(invalid(&doc).1, Reason::MarkNotAllowed("bold".into()));
}

#[test]
fn wrong_json() {
    let error = |text: &str| match from_json(text) {
        Err(Error::Json { message, .. }) => message,
        other => panic!("expected a JSON error for {text:?}, found {other:?}"),
    };
    assert!(error("").contains("EOF"));
    assert!(error("[]").contains("a node"));
    assert!(error(r#"{"attrs":{}}"#).contains("type"));
    assert!(error(r#"{"type":"doc","extra":1}"#).contains("extra"));
    assert!(error(r#"{"type":"doc","type":"doc"}"#).contains("type"));
    assert!(error(r#"{"type":"doc","attrs":{"a":1,"a":2}}"#).contains("duplicate key"));
    assert!(error(r#"{"type":"doc"} x"#).contains("trailing"));
    assert!(error(r#"{"type":"doc","content":[{"type":1}]}"#).contains("string"));
}

#[test]
fn non_canonical_json_becomes_canonical() {
    // Empty `attrs` and `content`, or a number written "1.0", do not survive: JSON.stringify
    // would not write them.
    let doc = from_json(r#"{"type":"doc","attrs":{},"content":[],"marks":[]}"#).unwrap();
    assert_eq!(lettera_model::to_json(&doc), "{\n  \"type\": \"doc\"\n}");
}

#[test]
fn errors_are_readable() {
    let doc = with_children(
        NodeType::Doc,
        vec![with_children(NodeType::BulletList, vec![paragraph("x")])],
    );
    let message = validate(&doc).unwrap_err().to_string();
    assert_eq!(
        message,
        "invalid document at /content/0: child 0 (\"paragraph\") cannot be here"
    );
}

#[test]
fn the_order_of_attribute_keys_survives() {
    let text = r#"{"type":"x","attrs":{"z":1,"a":2,"m":{"y":true,"b":[null,"s"]}}}"#;
    let doc = from_json(text).unwrap();
    let keys: Vec<&str> = doc.attrs.keys().collect();
    assert_eq!(keys, ["z", "a", "m"]);
    let written = lettera_model::to_json(&doc);
    let positions: Vec<usize> = ["\"z\"", "\"a\"", "\"m\"", "\"y\"", "\"b\""]
        .iter()
        .map(|k| written.find(k).unwrap())
        .collect();
    assert!(positions.windows(2).all(|w| w[0] < w[1]), "{written}");
}
