//! What the oracle against ProseMirror does not say: errors, sharing, characters outside the BMP,
//! and the places where this crate does better on purpose.
#![allow(clippy::unwrap_used)]

use lettera_doc::{node_def, Bias, Editor, Error, Fragment, Mapping, Node, Selection, Slice, State, Transform};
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

#[test]
fn a_line_starts_with_a_block_and_after_a_line_break() {
    let source = r#"{"type":"doc","content":[
        {"type":"heading","attrs":{"level":1},"content":[{"type":"text","text":"Uno"}]},
        {"type":"paragraph","content":[{"type":"text","text":"due"},{"type":"hardBreak"},{"type":"text","text":"tre "},
            {"type":"variable","attrs":{"key":"k"}},{"type":"text","text":" 😀"}]},
        {"type":"horizontalRule"},
        {"type":"bulletList","content":[{"type":"listItem","content":[{"type":"paragraph"}]}]},
        {"type":"codeBlock","content":[{"type":"text","text":"a\nbb\n\nccc"}]}]}"#;
    let doc = Node::from_model(&lettera_model::from_json(source).unwrap()).unwrap();
    let at = |pos| State::new(doc.clone()).with_selection(Selection::cursor(pos)).unwrap().line_and_column();

    for line in 1..=8 {
        assert_eq!(at(doc.position_of_line(line)), (line, 1));
    }
    assert_eq!(doc.position_of_line(0), doc.position_of_line(1));
    assert_eq!(doc.position_of_line(99), doc.position_of_line(8));

    let second = doc.position_of_line(2);
    assert_eq!(at(second + 3), (2, 4));
    // The variable is part of its line, but has no text.
    assert_eq!(at(second + 4 + 4 + 1 + 3), (3, 8));
    assert_eq!(at(doc.position_of_line(6) + 2), (6, 3));
    // Everywhere, the same as from the text up to the cursor.
    doc.descendants(|block, pos| {
        for cursor in (pos + 1..=pos + 1 + block.content().size()).filter(|_| block.is_textblock()) {
            let Ok(state) = State::new(doc.clone()).with_selection(Selection::cursor(cursor)) else { continue };
            let line_break = |leaf: &Node| if *leaf.kind() == NodeType::HardBreak { "\n" } else { "" }.to_owned();
            // The rule is a block of its own, but not one of text.
            let text = doc.text_with_leaves(0, cursor, "\n", &line_break);
            let lines = text.split('\n').count();
            assert_eq!(state.line_and_column().1, text.rsplit('\n').next().unwrap().encode_utf16().count() + 1, "{cursor}");
            assert_eq!(state.line_and_column().0, lines, "{cursor}");
        }
        true
    });
}

#[test]
fn a_document_follows_another_view_of_it() {
    let list = r#"{"type":"bulletList","content":[{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"uno"}]}]}]}"#;
    let documents = [
        paragraph("aa"),
        paragraph("aaa"),
        paragraph("a😀"),
        paragraph("a😀😀"),
        paragraph("a😁"),
        format!("{},{}", paragraph("uno"), paragraph("due")),
        format!("{list},{}", paragraph("due")),
        // A document that was edited has a paragraph after its last list.
        format!(r#"{},{list},{{"type":"paragraph"}}"#, paragraph("uno")),
        format!(r#"{list},{{"type":"paragraph"}}"#),
        r#"{"type":"paragraph"}"#.to_owned(),
    ];
    for before in &documents {
        for after in &documents {
            let mut editor = Editor::new(State::new(doc(before)));
            assert_eq!(editor.follow(&doc(after)).unwrap(), before != after);
            assert!(editor.state().doc() == &doc(after), "from {before} to {after}");
            assert!(!editor.undo(0).unwrap(), "it is undone where it was written");
        }
    }
}

#[test]
fn what_another_view_writes_moves_the_cursor_and_the_history_of_this_one() {
    let mut editor = Editor::new(State::new(doc(&paragraph("uno due"))));
    editor.select(Selection::cursor(8)).unwrap();
    editor.type_text(" tre", 0).unwrap();
    editor.follow(&doc(&paragraph("zero uno due tre"))).unwrap();
    assert_eq!(editor.state().selection(), Selection::cursor(17));
    assert!(editor.undo(1).unwrap());
    assert_eq!(editor.state().doc(), &doc(&paragraph("zero uno due")));
}

mod plain_text {
    use lettera_doc::{plain, Editor, Key, Selection};

    fn edit(text: &str, from: usize, to: usize) -> Editor {
        let mut editor = Editor::plain(plain::document(text).unwrap(), "  ");
        editor.select(Selection::Text { anchor: from, head: to }).unwrap();
        editor
    }

    fn text(editor: &Editor) -> String {
        plain::text(editor.state().doc().content())
    }

    #[test]
    fn a_text_comes_back_as_it_was() {
        for source in ["", "a", "a\n", "\n\n", "  a\n\tb\n\n😀 *c*"] {
            assert_eq!(text(&edit(source, 1, 1)), source);
        }
    }

    #[test]
    fn nothing_that_is_typed_is_converted() {
        let mut editor = edit("", 1, 1);
        for typed in ["#", " ", "\"", "a", "\"", " ", "-", "-", " ", "esempio.it", " ", "**b**", " "] {
            editor.type_text(typed, 0).unwrap();
        }
        assert_eq!(text(&editor), "# \"a\" -- esempio.it **b** ");
        assert!(editor.state().doc().content().first().unwrap().content().iter().all(|n| n.marks().is_empty()));
    }

    #[test]
    fn a_new_line_starts_where_the_last_did() {
        let mut editor = edit("  uno", 4, 4);
        editor.press(Key::Enter, 0).unwrap();
        assert_eq!(text(&editor), "  u\n  no");
        editor.type_text("x\ny", 0).unwrap();
        assert_eq!(text(&editor), "  u\n  x\nyno");
        while editor.undo(0).unwrap() {}
        assert_eq!(text(&editor), "  uno");
        // Before the spaces there is nothing to repeat.
        let mut editor = edit("  uno", 1, 1);
        editor.press(Key::Enter, 0).unwrap();
        assert_eq!(text(&editor), "\n  uno");
    }

    #[test]
    fn tab_moves_the_selected_lines() {
        let mut editor = edit("a\n\nb\nc", 1, 7);
        editor.press(Key::Tab, 0).unwrap();
        assert_eq!(text(&editor), "  a\n\n  b\nc");
        editor.press(Key::ShiftTab, 0).unwrap();
        assert_eq!(text(&editor), "a\n\nb\nc");
        assert!(!editor.press(Key::ShiftTab, 0).unwrap());
        let mut editor = edit("ab\n   c", 2, 2);
        editor.press(Key::Tab, 0).unwrap();
        assert_eq!(text(&editor), "a  b\n   c");
        editor.select(Selection::cursor(11)).unwrap();
        editor.press(Key::ShiftTab, 0).unwrap();
        assert_eq!(text(&editor), "a  b\n c");
    }
}
