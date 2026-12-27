//! Keys and commands on small documents, and what the editor of the app does wrong or cannot say:
//! the rest is in the oracle.
#![allow(clippy::unwrap_used)]

use lettera_doc::commands::{self, keys};
use lettera_doc::{History, Node, Recording, Selection, State, Transaction};
use lettera_model::{from_json, Attrs, MarkType, NodeType, Value};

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

fn run(state: &State, command: impl FnOnce(&mut Transaction) -> commands::Done) -> Option<State> {
    let mut tr = state.transaction();
    command(&mut tr).unwrap().then(|| state.apply(&tr))
}

#[test]
fn a_menu_shows_what_the_selected_blocks_are() {
    use commands::{BlockType, CurrentBlock};
    let heading = |n: u8, text: &str| {
        paragraph(text).replace(
            r#""type":"paragraph""#,
            &format!(r#""type":"heading","attrs":{{"level":{n}}}"#),
        )
    };
    let current = |state: &State| commands::current_block(&state.transaction());
    let one = CurrentBlock::One;
    let list = block("bulletList", &[item(&[paragraph("uno")])]);
    assert_eq!(
        current(&state(&[paragraph("uno")], "uno")),
        one(BlockType::Paragraph)
    );
    assert_eq!(current(&state(&[list], "uno")), one(BlockType::BulletList));
    assert_eq!(
        current(&state(&[heading(2, "uno")], "uno")),
        one(BlockType::Heading(2))
    );
    assert_eq!(
        current(&state(&[heading(5, "uno")], "uno")),
        CurrentBlock::Unknown
    );
    for other in [paragraph("due"), heading(2, "due")] {
        let both = state(&[heading(1, "uno"), other], "uno");
        let both = both
            .with_selection(Selection::Text { anchor: 1, head: 8 })
            .unwrap();
        assert_eq!(current(&both), CurrentBlock::Mixed);
    }
}

#[test]
fn a_nested_item_stays_where_it_is_if_its_list_is_already_of_that_type() {
    let before = nested(&[]);
    let turn = |to| run(&before, |tr| commands::turn_into(tr, to));
    assert!(turn(commands::BlockType::BulletList).is_none());
    assert!(turn(commands::BlockType::TaskList).is_some());
}

#[test]
fn the_lines_of_a_code_block_stay_lines() {
    let code = block(
        "codeBlock",
        &[r#"{"type":"text","text":"a\nb"}"#.to_owned()],
    );
    let before = state(&[code], "a");
    let turned = run(&before, |tr| {
        commands::turn_into(tr, commands::BlockType::Paragraph)
    });
    assert_eq!(
        shape(turned.unwrap().doc()),
        r#"doc(paragraph("a" hardBreak() "b"))"#
    );
}

#[test]
fn an_abbreviation_is_a_whole_word_and_the_longest_wins() {
    let find = |text: &str, triggers: &[&str]| {
        let state = state(&[paragraph(text)], text);
        let end = Selection::cursor(1 + text.encode_utf16().count());
        let state = state.with_selection(end).unwrap();
        commands::trigger_before_cursor(&state.transaction(), triggers).unwrap()
    };
    assert_eq!(find("ciao ;f", &[";x", ";f"]), Some(1));
    assert_eq!(find(";f", &[";f", ";f"]), Some(0));
    assert_eq!(find("a;f", &[";f"]), None);
    assert_eq!(find("ciao firma", &["ma", "firma"]), Some(1));
    assert_eq!(find("due parole", &["parole", "due parole"]), Some(1));
    assert_eq!(find("ciao", &[""]), None);
}

fn bold(text: &str) -> String {
    format!(
        r#"{{"type":"paragraph","content":[{{"type":"text","marks":[{{"type":"bold"}}],"text":"{text}"}}]}}"#
    )
}

fn select(state: State, anchor: usize, head: usize) -> State {
    state
        .with_selection(Selection::Text { anchor, head })
        .unwrap()
}

#[test]
fn blocks_turn_into_each_other() {
    use commands::BlockType::*;
    let one = select(state(&[bold("uno"), paragraph("due")], "uno"), 1, 4);
    for (target, expected) in [
        (Heading(2), r#"doc(heading("uno") paragraph("due"))"#),
        (
            BulletList,
            r#"doc(bulletList(listItem(paragraph("uno"))) paragraph("due"))"#,
        ),
        (
            TaskList,
            r#"doc(taskList(taskItem(paragraph("uno"))) paragraph("due"))"#,
        ),
        (
            Blockquote,
            r#"doc(blockquote(paragraph("uno")) paragraph("due"))"#,
        ),
        (CodeBlock, r#"doc(codeBlock("uno") paragraph("due"))"#),
    ] {
        let turned = run(&one, |tr| commands::turn_into(tr, target)).unwrap();
        assert_eq!(shape(turned.doc()), expected);
        let marks = turned
            .doc()
            .slice(0, 6)
            .unwrap()
            .content
            .first()
            .cloned()
            .unwrap();
        let mut marked = false;
        marks.descendants(|n, _| {
            marked |= !n.marks().is_empty();
            true
        });
        assert_eq!(marked, target != CodeBlock, "{target:?}");
        // And back, or into something else.
        let back = run(&turned, |tr| commands::turn_into(tr, Paragraph)).unwrap();
        assert_eq!(
            shape(back.doc()),
            r#"doc(paragraph("uno") paragraph("due"))"#
        );
    }
    let list = block(
        "bulletList",
        &[item(&[paragraph("uno")]), item(&[paragraph("due")])],
    );
    let both = select(state(&[list], "uno"), 3, 11);
    let numbers = run(&both, |tr| commands::turn_into(tr, OrderedList)).unwrap();
    assert_eq!(
        shape(numbers.doc()),
        r#"doc(orderedList(listItem(paragraph("uno")) listItem(paragraph("due"))))"#
    );
}

#[test]
fn a_callout_changes_type_and_goes_away_whatever_its_type() {
    let kind = |state: &State| {
        let first = state.doc().content().first().cloned().unwrap();
        (first.def().name, first.attrs().get("type").cloned())
    };
    let before = state(&[paragraph("uno")], "uno");
    let tip = run(&before, |tr| commands::set_callout_type(tr, "tip")).unwrap();
    assert_eq!(kind(&tip), ("callout", Some(Value::String("tip".into()))));
    let warning = run(&tip, |tr| commands::set_callout_type(tr, "warning")).unwrap();
    assert_eq!(
        kind(&warning),
        ("callout", Some(Value::String("warning".into())))
    );
    assert_eq!(shape(warning.doc()), r#"doc(callout(paragraph("uno")))"#);
    let out = run(&warning, |tr| commands::toggle_callout(tr, "info")).unwrap();
    assert_eq!(shape(out.doc()), r#"doc(paragraph("uno"))"#);
}

#[test]
fn plain_text_makes_a_paragraph_of_each_line() {
    let insert = |state: &State, text: &str| {
        let after = run(state, |tr| commands::insert_plain_text(tr, text));
        shape(after.unwrap().doc())
    };
    let word = select(state(&[paragraph("ab")], "ab"), 2, 2);
    assert_eq!(insert(&word, "XY"), r#"doc(paragraph("aXYb"))"#);
    assert_eq!(insert(&word, "<b>x</b>"), r#"doc(paragraph("a<b>x</b>b"))"#);
    assert_eq!(
        insert(&word, "uno\r\ndue\n\ntre"),
        r#"doc(paragraph("auno") paragraph("due") paragraph("treb"))"#
    );
    let code = block(
        "codeBlock",
        &[r#"{"type":"text","text":"let a;"}"#.to_owned()],
    );
    let code = select(state(&[code], "let"), 7, 7);
    assert_eq!(
        insert(&code, "\nlet b;\r\nlet c;"),
        r#"doc(codeBlock("let a;\nlet b;\nlet c;"))"#
    );
}

#[test]
fn a_copy_goes_right_after_the_selection() {
    let duplicate = |state: &State| run(state, commands::duplicate_selection);
    let word = select(state(&[paragraph("xaby")], "xaby"), 2, 4);
    assert_eq!(
        shape(duplicate(&word).unwrap().doc()),
        r#"doc(paragraph("xababy"))"#
    );
    let two = state(&[bold("uno"), paragraph("due")], "uno");
    let all = two.with_selection(Selection::All).unwrap();
    let twice = duplicate(&all).unwrap();
    assert_eq!(
        shape(twice.doc()),
        r#"doc(paragraph("uno") paragraph("due") paragraph("uno") paragraph("due"))"#
    );
    assert!(duplicate(&state(&[paragraph("uno")], "uno")).is_none());
}

#[test]
fn a_line_across_the_page_leaves_the_cursor_after_it() {
    let after = |blocks: &[String], text: &str, at: usize| {
        let before = select(state(blocks, text), at, at);
        let after = run(&before, commands::insert_rule).unwrap();
        let mut tr = after.transaction();
        tr.insert_text("X").unwrap();
        shape(after.apply(&tr).doc())
    };
    let two = [paragraph("ab"), paragraph("cd")];
    assert_eq!(
        after(&two, "ab", 3),
        r#"doc(paragraph("ab") horizontalRule() paragraph("Xcd"))"#
    );
    assert_eq!(
        after(&two, "ab", 2),
        r#"doc(paragraph("a") horizontalRule() paragraph("Xb") paragraph("cd"))"#
    );
    assert_eq!(
        after(&two, "ab", 7),
        r#"doc(paragraph("ab") paragraph("cd") horizontalRule() paragraph("X"))"#
    );
    let empty = [paragraph("ab"), r#"{"type":"paragraph"}"#.to_owned()];
    assert_eq!(
        after(&empty, "ab", 5),
        r#"doc(paragraph("ab") horizontalRule() paragraph("X"))"#
    );
}

#[test]
fn blocks_put_in_a_line_join_it_with_their_paragraphs() {
    let heading = block("heading", &[r#"{"type":"text","text":"T"}"#.to_owned()]);
    let line = select(state(&[paragraph("ciao ;f dopo")], "ciao"), 8, 8);
    let insert = |blocks: &[String], then: &str| {
        let json = block("doc", blocks);
        let blocks = Node::from_model(&from_json(&json).unwrap()).unwrap();
        let after = run(&line, |tr| {
            commands::insert_blocks(tr, 6, 8, blocks.content(), then)
        });
        let after = after.unwrap();
        // Where the cursor went.
        let after = run(&after, |tr| tr.insert_text("^").map(|()| true)).unwrap();
        shape(after.doc())
    };
    assert_eq!(
        insert(&[paragraph("X")], " "),
        r#"doc(paragraph("ciao X ^ dopo"))"#
    );
    assert_eq!(
        insert(&[paragraph("X"), paragraph("Y")], ""),
        r#"doc(paragraph("ciao X") paragraph("Y^ dopo"))"#
    );
    assert_eq!(
        insert(&[heading], ""),
        r#"doc(paragraph("ciao ") heading("T^") paragraph(" dopo"))"#
    );
}

#[test]
fn clearing_the_format_of_the_next_text_leaves_only_the_link() {
    let marks = r#"[{"type":"link","attrs":{"href":"https://x.it"}},{"type":"bold"}]"#;
    let text =
        format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"uno","marks":{marks}}}]}}"#);
    let state = state(&[text], "no");
    let kinds = |state: &State| {
        let marks = state.transaction().active_marks().unwrap();
        marks.iter().map(|mark| mark.kind().clone()).collect::<Vec<_>>()
    };
    assert_eq!(kinds(&state).len(), 2);
    assert_eq!(kinds(&press(&state, commands::clear_formatting)), [MarkType::Link]);
}

#[test]
fn a_link_without_a_text_is_its_address() {
    let state = state(&[paragraph("uno due")], "due");
    let after = press(&state, |tr| commands::set_link(tr, "https://x.it"));
    assert_eq!(shape(after.doc()), r#"doc(paragraph("uno " "https://x.it" "due"))"#);
    assert_eq!(commands::link(&state.transaction()), Ok(None));
    let inside = after.with_selection(Selection::cursor(8)).unwrap();
    assert_eq!(commands::link(&inside.transaction()), Ok(Some("https://x.it".into())));
    // It is all changed from inside, and the cursor does not move.
    let away = press(&inside, |tr| commands::set_link(tr, ""));
    assert_eq!(shape(away.doc()), r#"doc(paragraph("uno https://x.itdue"))"#);
    assert_eq!(away.selection(), Selection::cursor(8));
}

#[test]
fn the_texts_of_a_picture_are_undone_together() {
    let image = r#"{"type":"image","attrs":{"src":"a.png"}}"#.to_owned();
    let mut state = state(&[image, paragraph("x")], "x");
    let (mut history, picture) = (History::default(), Selection::Node(0));
    state = state.with_selection(picture).unwrap();
    let caption = |state: &State| state.doc().node_at(0).unwrap().attrs().get("caption").cloned();
    let before = caption(&state);
    for (ix, text) in ["I", "Il", "Il gatto"].into_iter().enumerate() {
        let mut attrs = Attrs::new();
        attrs.insert("caption", Value::String(text.into()));
        let mut tr = state.transaction();
        assert!(commands::change_picture(&mut tr, 0, &attrs).unwrap());
        history.record(&state, &tr, Recording::Normal, 1_000 + ix as u64 * 100, None).unwrap();
        state = state.apply(&tr);
        assert_eq!(state.selection(), picture);
    }
    assert_eq!(caption(&state), Some(Value::String("Il gatto".into())));
    let tr = history.undo(&state).unwrap().unwrap();
    state = state.apply(&tr);
    assert_eq!((caption(&state), history.undo_depth()), (before, 0));
    assert_eq!(state.selection(), picture);
}
