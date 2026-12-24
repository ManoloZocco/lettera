//! Finding and replacing.
#![allow(clippy::unwrap_used)]

use lettera_doc::find::{replace, Query};
use lettera_doc::{plain, Node, State};

/// Two paragraphs for each text, with what is between stars in bold.
fn doc(paragraphs: &[&str]) -> Node {
    let content: Vec<_> = paragraphs
        .iter()
        .map(|text| {
            let runs = text.split('*').enumerate().filter(|(_, run)| !run.is_empty());
            let runs = runs.map(|(ix, run)| {
                let marks = if ix % 2 == 1 { r#","marks":[{"type":"bold"}]"# } else { "" };
                match run {
                    "|" => r#"{"type":"hardBreak"}"#.to_owned(),
                    _ => format!(r#"{{"type":"text","text":"{run}"{marks}}}"#),
                }
            });
            format!(r#"{{"type":"paragraph","content":[{}]}}"#, runs.collect::<Vec<_>>().join(","))
        })
        .collect();
    let json = format!(r#"{{"type":"doc","content":[{}]}}"#, content.join(","));
    Node::from_model(&serde_json::from_str(&json).unwrap()).unwrap()
}

fn query(text: &str) -> Query {
    Query { text: text.into(), ..Query::default() }
}

fn replaced(doc: &Node, query: &Query, with: &str) -> Node {
    let mut tr = State::new(doc.clone()).transaction();
    replace(&mut tr, &query.find(doc), with).unwrap();
    tr.doc().clone()
}

#[test]
fn a_paragraph_never_joins_the_one_before() {
    let text = doc(&["uno", "due", "tre", "due"]);
    assert_eq!(replaced(&text, &query("DUE"), "2"), doc(&["uno", "2", "tre", "2"]));
    assert_eq!(query("nod").find(&text), []);
}

#[test]
fn the_new_text_has_the_style_of_the_old_one() {
    let text = doc(&["il *primo* e il primo"]);
    assert_eq!(replaced(&text, &query("primo"), "<i>"), doc(&["il *<i>* e il <i>"]));
    assert_eq!(replaced(&text, &query("primo"), ""), doc(&["il  e il "]));
}

#[test]
fn a_whole_word_can_have_accents() {
    let whole = |text: &str| Query { whole_word: true, ..query(text) };
    let text = doc(&["perché è (così): perch", "È"]);
    assert_eq!(whole("perch").find(&text).len(), 1);
    assert_eq!(whole("è").find(&text).len(), 2);
    assert_eq!(whole("(così)").find(&text).len(), 1);
    assert_eq!(Query { case_sensitive: true, ..whole("è") }.find(&text).len(), 1);
}

#[test]
fn an_expression_may_find_nothing_or_not_be_one() {
    let regex = |text: &str| Query { regex: true, ..query(text) }.find(&doc(&["aab", "", "ba"]));
    assert_eq!(regex("a*"), [(1, 3), (9, 10)]);
    assert_eq!(regex("^.*$"), [(1, 4), (8, 10)]);
    assert_eq!(regex("("), []);
    let accents = Query { regex: true, ..query(r"\w+") };
    assert_eq!(accents.find(&doc(&["perché no 😀!"])), [(1, 7), (8, 10)]);
    assert_eq!(query("  ").find(&doc(&["a  b"])), []);
}

#[test]
fn positions_count_what_is_not_a_letter() {
    let text = doc(&["😀 a*|*", "b *c*"]);
    assert_eq!(query("a").find(&text), [(4, 5)]);
    assert_eq!(query("b c").find(&text).len(), 1);
    assert_eq!(query("c").find(&plain::document("a\nbc").unwrap()), [(5, 6)]);
}

#[test]
fn a_hit_of_the_file_is_found_in_the_document() {
    let doc = doc(&["Il lago era fermo.", "Un *lago* di notte", "Il lago era fermo.", "sul lago"]);
    let near = |before: &str, after: &str, skip: usize| {
        let (from, to) = query("lago").find_near(&doc, before, after, skip).unwrap();
        let place = doc.resolve(from).unwrap();
        (place.index(0), doc.text_between(from, to, ""))
    };
    // In the file there are the stars of the bold.
    assert_eq!(near("Un **", "** di notte", 0), (1, "lago".to_owned()));
    assert_eq!(near("…sul ", "", 0).0, 3);
    // Two lines that are the same: the second is after another.
    assert_eq!(near("Il ", " era fermo.", 0).0, 0);
    assert_eq!(near("Il ", " era fermo.", 1).0, 2);
    assert_eq!(near("Il ", " era fermo.", 9).0, 2);
    assert_eq!(query("mare").find_near(&doc, "", "", 0), None);
}
