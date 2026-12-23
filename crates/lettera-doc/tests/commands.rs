//! Keys and commands on small documents, and what the editor of the app does wrong or cannot say:
//! the rest is in the oracle.
#![allow(clippy::unwrap_used)]

use lettera_doc::commands::{self, keys};
use lettera_doc::{History, Node, Recording, Selection, State, Transaction};
use lettera_model::{from_json, NodeType};

fn paragraph(text: &str) -> String {
    format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}"#)
}

fn block(kind: &str, content: &[String]) -> String {
    format!(r#"{{"type":"{kind}","content":[{}]}}"#, content.join(","))
}

fn item(content: &[String]) -> String {
    block("listItem", content)
}

/// A document with the cursor right before a text.
fn state(blocks: &[String], text: &str) -> State {
    let json = block("doc", blocks);
    let doc = Node::from_model(&from_json(&json).unwrap()).unwrap();
    let mut at = None;
    doc.nodes_between(0, doc.content().size(), |node, pos, _, _| {
        if let Some(i) = node.text().and_then(|t| t.find(text)) {
            at = at.or(Some(pos + i));
        }
        true
    });
    State::new(doc)
        .with_selection(Selection::cursor(at.unwrap()))
        .unwrap()
}

fn press(state: &State, key: fn(&mut Transaction) -> commands::Done) -> State {
    let mut tr = state.transaction();
    assert!(key(&mut tr).unwrap());
    state.apply(&tr)
}

/// The document as nested names and texts.
fn shape(node: &Node) -> String {
    if let Some(text) = node.text() {
        return format!("{text:?}");
    }
    let content: Vec<_> = node.content().iter().map(shape).collect();
    format!("{}({})", node.def().name, content.join(" "))
}

#[test]
fn backspace_on_the_first_bullet_after_a_task_list_only_lifts_it() {
    let tasks = block("taskList", &[block("taskItem", &[paragraph("fatto")])]);
    let list = block(
        "bulletList",
        &[item(&[paragraph("uno")]), item(&[paragraph("due")])],
    );
    let after = press(&state(&[tasks, list], "uno"), keys::backspace);
    assert_eq!(
        shape(after.doc()),
        r#"doc(taskList(taskItem(paragraph("fatto"))) paragraph("uno") bulletList(listItem(paragraph("due"))))"#
    );
}

#[test]
fn backspace_after_a_task_list_joins_the_line_to_the_last_task() {
    let tasks = block("taskList", &[block("taskItem", &[paragraph("fatto")])]);
    let after = press(&state(&[tasks, paragraph("uno")], "uno"), keys::backspace);
    assert_eq!(
        shape(after.doc()),
        r#"doc(taskList(taskItem(paragraph("fattouno"))))"#
    );
}

fn nested(last: &[String]) -> State {
    let items = ["uno", "due", "tre"].map(|t| item(&[paragraph(t)]));
    let mut outer = vec![paragraph("fuori"), block("bulletList", &items)];
    outer.extend_from_slice(last);
    state(&[block("bulletList", &[item(&outer)])], "due")
}

#[test]
fn an_item_that_cannot_move_out_leaves_the_ones_after_it_alone() {
    let formula = r#"{"type":"mathBlock","content":[{"type":"text","text":"x"}]}"#;
    let before = nested(&[formula.to_owned()]);
    assert_eq!(press(&before, keys::shift_tab).doc(), before.doc());
}

#[test]
fn shift_tab_moves_an_item_out_with_the_ones_after_it_inside() {
    assert_eq!(
        shape(press(&nested(&[]), keys::shift_tab).doc()),
        r#"doc(bulletList(listItem(paragraph("fuori") bulletList(listItem(paragraph("uno")))) listItem(paragraph("due") bulletList(listItem(paragraph("tre"))))))"#
    );
}

#[test]
fn shift_tab_leaves_alone_what_comes_before_a_tab() {
    let line = r#"{"type":"paragraph","content":[{"type":"variable","attrs":{"key":"nome"}},{"type":"text","text":"\tciao"}]}"#;
    let before = state(&[line.to_owned()], "ciao");
    // Right after the tab, it goes away; further on, the line does not start with it.
    assert_eq!(press(&before, keys::shift_tab).doc().content().size(), 7);
    let before = state(&[line.to_owned()], "iao");
    assert_eq!(press(&before, keys::shift_tab).doc(), before.doc());
}

#[test]
fn tab_does_nothing_if_the_selection_goes_past_a_code_block() {
    let code = r#"{"type":"codeBlock","content":[{"type":"text","text":"let a"}]}"#;
    let before = state(&[code.to_owned(), paragraph("dopo")], "a");
    let selection = Selection::Text {
        anchor: 2,
        head: 11,
    };
    let before = before.with_selection(selection).unwrap();
    assert_eq!(press(&before, keys::tab).doc(), before.doc());
    assert_eq!(press(&before, keys::shift_tab).doc(), before.doc());
}

#[test]
fn a_command_that_answers_no_changes_nothing() {
    let before = state(&[paragraph("ciao")], "iao");
    let mut tr = before.transaction();
    assert!(!commands::lift_list_item(&mut tr, &NodeType::ListItem).unwrap());
    assert!(!tr.doc_changed());
    assert_eq!(before.apply(&tr), before);
}

struct Typing {
    state: State,
    history: History,
    time: u64,
}

impl Typing {
    fn apply(&mut self, tr: &Transaction, how: Recording, composition: Option<u32>) {
        self.history
            .record(&self.state, tr, how, self.time, composition)
            .unwrap();
        self.state = self.state.apply(tr);
    }

    fn text(&mut self, text: &str, after: u64, composition: Option<u32>) {
        self.time += after;
        let mut tr = self.state.transaction();
        tr.insert_text(text).unwrap();
        self.apply(&tr, Recording::Normal, composition);
    }

    fn undo(&mut self) -> String {
        let tr = self.history.undo(&self.state).unwrap().unwrap();
        self.state = self.state.apply(&tr);
        shape(self.state.doc())
    }

    fn redo(&mut self) -> String {
        let tr = self.history.redo(&self.state).unwrap().unwrap();
        self.state = self.state.apply(&tr);
        shape(self.state.doc())
    }
}

fn typing() -> Typing {
    Typing {
        state: state(&[paragraph("x")], "x"),
        history: History::new(),
        time: 10_000,
    }
}

#[test]
fn letters_typed_quickly_are_undone_together() {
    let mut t = typing();
    t.text("a", 0, None);
    t.text("b", 100, None);
    t.text("c", 2_000, None);
    assert_eq!(t.undo(), r#"doc(paragraph("abx"))"#);
    assert_eq!(t.undo(), r#"doc(paragraph("x"))"#);
    assert_eq!(t.redo(), r#"doc(paragraph("abx"))"#);
    assert_eq!(t.redo(), r#"doc(paragraph("abcx"))"#);
}

#[test]
fn a_composed_text_is_undone_as_one_thing_however_long_it_takes() {
    let mut t = typing();
    t.text("a", 0, Some(1));
    t.text("b", 3_000, Some(1));
    t.text("c", 3_000, Some(2));
    assert_eq!(t.undo(), r#"doc(paragraph("abx"))"#);
    assert_eq!(t.undo(), r#"doc(paragraph("x"))"#);
}

#[test]
fn a_consequence_is_undone_and_redone_with_its_cause() {
    let mut t = typing();
    t.text("a", 0, None);
    t.time += 5_000;
    let mut tr = t.state.transaction();
    tr.insert_text_at("!", 3, 3).unwrap();
    t.apply(&tr, Recording::Continue, None);
    assert_eq!(shape(t.state.doc()), r#"doc(paragraph("ax!"))"#);
    assert_eq!(t.undo(), r#"doc(paragraph("x"))"#);
    assert_eq!(t.redo(), r#"doc(paragraph("ax!"))"#);
}

#[test]
fn a_change_from_elsewhere_stays_when_the_others_are_undone() {
    let mut t = typing();
    t.text("a", 0, None);
    let mut tr = t.state.transaction();
    tr.insert_text_at("Z", 1, 1).unwrap();
    t.apply(&tr, Recording::Skip, None);
    assert_eq!(shape(t.state.doc()), r#"doc(paragraph("Zax"))"#);
    assert_eq!(t.undo(), r#"doc(paragraph("Zx"))"#);
    assert_eq!(t.redo(), r#"doc(paragraph("Zax"))"#);
    assert_eq!(t.undo(), r#"doc(paragraph("Zx"))"#);
}

#[test]
fn only_the_last_changes_are_kept() {
    let mut t = typing();
    for _ in 0..500 {
        t.text("a", 1_000, None);
    }
    let depth = t.history.undo_depth();
    assert!((100..=120).contains(&depth), "{depth} groups");
    for _ in 0..depth {
        t.undo();
    }
    assert!(t.history.undo(&t.state).unwrap().is_none());
}

/// Presses the keys one after the other from a position, typing the strings in between.
fn after_keys(blocks: &[String], at: usize, strokes: &[Stroke]) -> State {
    let json = block("doc", blocks);
    let doc = Node::from_model(&from_json(&json).unwrap()).unwrap();
    let start = State::new(doc);
    let start = start.with_selection(Selection::cursor(at)).unwrap();
    strokes.iter().fold(start, |state, stroke| match stroke {
        Stroke::Key(key) => press(&state, *key),
        Stroke::Text(text) => press_text(&state, text),
    })
}

enum Stroke {
    Key(fn(&mut Transaction) -> commands::Done),
    Text(&'static str),
}

fn press_text(state: &State, text: &str) -> State {
    let mut tr = state.transaction();
    tr.insert_text(text).unwrap();
    state.apply(&tr)
}

const ENTER: Stroke = Stroke::Key(keys::enter);
const MOD_ENTER: Stroke = Stroke::Key(keys::mod_enter);
const EMPTY: &str = r#"{"type":"paragraph"}"#;

fn callout() -> String {
    block("callout", &[paragraph("Errore!")])
}

#[test]
fn enter_on_the_empty_last_line_leaves_a_callout_or_a_quote() {
    let after = after_keys(&[callout()], 9, &[ENTER]);
    assert_eq!(
        shape(after.doc()),
        r#"doc(callout(paragraph("Errore!") paragraph()))"#
    );
    let after = after_keys(&[callout()], 9, &[ENTER, ENTER, Stroke::Text("dopo")]);
    assert_eq!(
        shape(after.doc()),
        r#"doc(callout(paragraph("Errore!")) paragraph("dopo"))"#
    );
    let quote = block("blockquote", &[paragraph("Così parlò.")]);
    let after = after_keys(&[quote], 13, &[ENTER, ENTER, Stroke::Text("dopo")]);
    assert_eq!(
        shape(after.doc()),
        r#"doc(blockquote(paragraph("Così parlò.")) paragraph("dopo"))"#
    );
}

#[test]
fn enter_on_an_empty_line_in_the_middle_stays_in_the_callout() {
    let lines = [paragraph("Uno"), EMPTY.to_owned(), paragraph("Due")];
    let after = after_keys(&[block("callout", &lines)], 7, &[ENTER]);
    let (cursor, _) = after.selection().ends(after.doc()).unwrap();
    assert_eq!(cursor.node(1).kind(), &NodeType::Callout);
}

#[test]
fn backspace_on_the_empty_last_line_goes_back_to_the_text() {
    let after = after_keys(&[callout()], 9, &[ENTER, Stroke::Key(keys::backspace)]);
    assert_eq!(shape(after.doc()), r#"doc(callout(paragraph("Errore!")))"#);
    assert_eq!(after.selection(), Selection::cursor(9));
}

#[test]
fn mod_enter_goes_below_a_callout_or_a_quote_from_any_line() {
    let typed = [MOD_ENTER, Stroke::Text("nuovo")];
    let after = after_keys(&[callout(), paragraph("Già scritto")], 4, &typed);
    assert_eq!(
        shape(after.doc()),
        r#"doc(callout(paragraph("Errore!")) paragraph("nuovo") paragraph("Già scritto"))"#
    );
    // The empty line that is already there is enough.
    let after = after_keys(&[callout(), EMPTY.to_owned()], 4, &typed);
    assert_eq!(
        shape(after.doc()),
        r#"doc(callout(paragraph("Errore!")) paragraph("nuovo"))"#
    );
    let quote = block("blockquote", &[paragraph("Dentro")]);
    let after = after_keys(&[quote.clone(), paragraph("Già scritto")], 4, &typed);
    assert_eq!(
        shape(after.doc()),
        r#"doc(blockquote(paragraph("Dentro")) paragraph("nuovo") paragraph("Già scritto"))"#
    );
    // Of a quote in a callout, only the quote.
    let after = after_keys(&[block("callout", &[quote])], 4, &typed);
    assert_eq!(
        shape(after.doc()),
        r#"doc(callout(blockquote(paragraph("Dentro")) paragraph("nuovo")))"#
    );
}

#[test]
fn mod_enter_elsewhere_is_a_line_break() {
    let after = after_keys(&[paragraph("Riga")], 3, &[MOD_ENTER]);
    assert_eq!(
        shape(after.doc()),
        r#"doc(paragraph("Ri" hardBreak() "ga"))"#
    );
}

#[test]
fn tab_writes_a_tab_in_paragraphs_and_headings() {
    let after = press(&state(&[paragraph("ciao mondo")], " mondo"), keys::tab);
    assert_eq!(shape(after.doc()), r#"doc(paragraph("ciao\t mondo"))"#);
    let heading =
        r#"{"type":"heading","attrs":{"level":2},"content":[{"type":"text","text":"Titolo"}]}"#;
    let after = press(&state(&[heading.to_owned()], "olo"), keys::tab);
    assert_eq!(shape(after.doc()), r#"doc(heading("Tit\tolo"))"#);
    let selected = state(&[paragraph("uno due tre")], "due");
    let selected = selected
        .with_selection(Selection::Text { anchor: 5, head: 8 })
        .unwrap();
    assert_eq!(
        shape(press(&selected, keys::tab).doc()),
        r#"doc(paragraph("uno \t tre"))"#
    );
}

#[test]
fn shift_tab_takes_a_tab_away() {
    let before = state(&[paragraph("ciao\\t mondo")], " mondo");
    let after = press(&before, keys::shift_tab);
    assert_eq!(shape(after.doc()), r#"doc(paragraph("ciao mondo"))"#);
    let before = state(&[paragraph("\\tciao mondo")], "mondo");
    let after = press(&before, keys::shift_tab);
    assert_eq!(shape(after.doc()), r#"doc(paragraph("ciao mondo"))"#);
    assert_eq!(press(&after, keys::shift_tab).doc(), after.doc());
}

#[test]
fn tab_nests_an_item_and_indents_code() {
    let list = block(
        "bulletList",
        &[item(&[paragraph("uno")]), item(&[paragraph("due")])],
    );
    let after = press(&state(std::slice::from_ref(&list), "due"), keys::tab);
    assert_eq!(
        shape(after.doc()),
        r#"doc(bulletList(listItem(paragraph("uno") bulletList(listItem(paragraph("due"))))))"#
    );
    // The first item cannot be nested: nothing happens, but the key is taken.
    let first = state(&[list], "uno");
    assert_eq!(press(&first, keys::tab).doc(), first.doc());
    let code = r#"{"type":"codeBlock","content":[{"type":"text","text":"let a"}]}"#;
    let after = press(&state(&[code.to_owned()], "let"), keys::tab);
    assert_eq!(shape(after.doc()), r#"doc(codeBlock("    let a"))"#);
}
