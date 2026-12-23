//! What the oracle against ProseMirror does not say: errors, sharing, characters outside the BMP,
//! and the places where this crate does better on purpose.
#![allow(clippy::unwrap_used)]

use lettera_doc::{node_def, Bias, Error, Fragment, Mapping, Node, Slice, Transform};
use lettera_model::{from_json, NodeType};
use proptest::prelude::*;

fn doc(blocks: &str) -> Node {
    let json = format!(r#"{{"type":"doc","content":[{blocks}]}}"#);
    Node::from_model(&from_json(&json).unwrap()).unwrap()
}

fn paragraph(text: &str) -> String {
    format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}"#)
}

#[test]
fn positions_count_utf16_units_and_never_split_a_character() {
    let doc = doc(&paragraph("x😀y"));
    assert_eq!(doc.content().size(), 6);
    assert_eq!(
        doc.resolve(3).unwrap_err(),
        Error::InsideCharacter(3),
        "between the two halves of the emoji"
    );
    assert_eq!(doc.text_between(2, 4, ""), "😀");
    assert_eq!(doc.resolve(7).unwrap_err(), Error::OutOfRange(7));
}

#[test]
fn a_failed_change_leaves_the_document_as_it_was() {
    let before = doc(&paragraph("ciao"));
    let mut change = Transform::new(before.clone());
    assert!(change.split(0, 1, &[]).is_err());
    assert!(change.delete(4, 2).is_err());
    assert_eq!(change.doc(), &before);
    assert!(!change.doc_changed());
}

#[test]
fn an_unknown_type_is_an_error() {
    let model = from_json(r#"{"type":"doc","content":[{"type":"poll"}]}"#).unwrap();
    assert_eq!(
        Node::from_model(&model).unwrap_err(),
        Error::UnknownType("poll".to_owned())
    );
}

#[test]
fn a_leaf_does_not_become_an_empty_container() {
    // ProseMirror leaves here a list without items, which its own schema forbids.
    let mut change = Transform::new(doc(r#"{"type":"horizontalRule"}"#));
    let list = node_def(&NodeType::BulletList).unwrap();
    assert_eq!(
        change.set_node_markup(0, Some(list), None).unwrap_err(),
        Error::InvalidContent("bulletList")
    );
}

#[test]
fn an_empty_code_block_that_becomes_an_image_can_be_undone() {
    let before = doc(r#"{"type":"codeBlock"}"#);
    let mut change = Transform::new(before.clone());
    let image = node_def(&NodeType::Image).unwrap();
    change.set_node_markup(0, Some(image), None).unwrap();
    let undo = change.steps()[0].invert(&before).unwrap();
    assert_eq!(undo.apply(change.doc()).unwrap(), before);
}

#[test]
fn a_new_list_gets_its_item_and_paragraph() {
    let list = node_def(&NodeType::BulletList).unwrap();
    let list = Node::create_and_fill(list, None, Fragment::empty()).unwrap();
    assert_eq!(list.size(), 6);
    assert_eq!(
        list.child(0).unwrap().child(0).unwrap().kind(),
        &NodeType::Paragraph
    );
}

#[test]
fn a_crlf_becomes_one_line_break() {
    let mut change = Transform::new(doc(
        r#"{"type":"codeBlock","content":[{"type":"text","text":"a\r\nb"}]}"#,
    ));
    let paragraph = node_def(&NodeType::Paragraph).unwrap();
    change.set_block_type(0, 6, paragraph, None).unwrap();
    let kinds: Vec<_> = change
        .doc()
        .child(0)
        .unwrap()
        .content()
        .iter()
        .map(Node::kind)
        .collect();
    assert_eq!(
        kinds,
        [&NodeType::Text, &NodeType::HardBreak, &NodeType::Text]
    );
}

proptest! {
    /// Any deletion can be undone, and the positions outside it come back to where they were.
    #[test]
    fn deleting_and_undoing(texts in prop::collection::vec("[a-z😀 ]{0,8}", 1..5), a in 0usize..60, b in 0usize..60) {
        let blocks: Vec<_> = texts
            .iter()
            .map(|t| if t.is_empty() { r#"{"type":"paragraph"}"#.to_owned() } else { paragraph(t) })
            .collect();
        let before = doc(&blocks.join(","));
        let size = before.content().size();
        let (from, to) = (a.min(b) % (size + 1), a.max(b) % (size + 1));
        let mut change = Transform::new(before.clone());
        if change.replace(from, to, &Slice::empty()).is_ok() {
            lettera_model::validate(&change.doc().to_model()).unwrap();
            let mut undone = change.doc().clone();
            for (step, old) in change.steps().iter().zip(change.docs()).rev() {
                undone = step.invert(old).unwrap().apply(&undone).unwrap();
            }
            prop_assert_eq!(undone, before);
            prop_assert_eq!(change.maps().map(0, Bias::Before), 0);
            prop_assert_eq!(change.maps().map(size, Bias::After), change.doc().content().size());
        }
    }
}
