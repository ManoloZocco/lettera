//! What typing changes by itself, as someone who writes sees it.
#![allow(clippy::unwrap_used)]

use lettera_doc::{commands, Editor, Key, Node, Selection, State, Typing};
use lettera_model::from_json;

fn editor(typing: Typing) -> Editor {
    let doc = from_json(r#"{"type":"doc","content":[{"type":"paragraph"}]}"#).unwrap();
    let mut editor = Editor::new(State::new(Node::from_model(&doc).unwrap()));
    editor.typing = typing;
    editor
}

const TYPOGRAPHY: Typing = Typing {
    typography: true,
    close_brackets: false,
};
const BRACKETS: Typing = Typing {
    typography: true,
    close_brackets: true,
};

/// Types a text one character at a time. ⏎ is Enter, ↵ with shift, ⌫ Backspace, ↶ undo.
fn write(editor: &mut Editor, text: &str) {
    for (i, c) in text.chars().enumerate() {
        let time = i as u64 * 100;
        match c {
            '⏎' => editor.press(Key::Enter, time).map(drop),
            '↵' => editor.press(Key::ShiftEnter, time).map(drop),
            '⌫' => editor.press(Key::Backspace, time).map(drop),
            '↶' => editor.undo(time).map(drop),
            c => editor.type_text(&c.to_string(), time),
        }
        .unwrap();
        lettera_model::validate(&editor.state().doc().to_model()).unwrap();
    }
}

/// The document in short: `heading(text)`, `bold[text]`.
fn outline(node: &Node) -> String {
    let children: Vec<_> = node.content().iter().map(outline).collect();
    let children = children.join(if node.is_textblock() { "" } else { " " });
    if let Some(text) = node.text() {
        let marks = node.marks().iter().rev();
        return marks.fold(text.to_owned(), |t, m| format!("{}[{t}]", m.kind().name()));
    }
    match node.kind().name() {
        "doc" => children,
        "paragraph" => format!("({children})"),
        "hardBreak" => "↵".to_owned(),
        name => format!("{name}({children})"),
    }
}

fn typed_with(typing: Typing, text: &str) -> String {
    let mut editor = editor(typing);
    write(&mut editor, text);
    outline(editor.state().doc())
}

fn typed(text: &str) -> String {
    typed_with(TYPOGRAPHY, text)
}

#[test]
fn quotes_open_and_close() {
    let cases = [
        ("l'\"arco\"", "(l’“arco”)"),
        ("\"'ciao'\"", "(“‘ciao’”)"),
        ("—\"ciao\"", "(—“ciao”)"),
        ("\"no—\"", "(“no—”)"),
        ("«'a'»", "(«‘a’»)"),
        ("a↵\"ciao\"", "(a↵“ciao”)"),
        ("**\"a\"**", "(bold[“a”])"),
    ];
    for (text, expected) in cases {
        assert_eq!(typed(text), expected, "{text}");
    }
}

#[test]
fn signs_and_fractions() {
    assert_eq!(typed("a -- b... 1/2 l 3x4 (c)"), "(a — b… ½ l 3×4 ©)");
    assert_eq!(typed("1/2⏎x"), "(1/2) (x)");
    assert_eq!(typed_with(Typing::default(), "a -- \"b\""), "(a -- \"b\")");
}

#[test]
fn markdown_makes_marks() {
    assert_eq!(
        typed("**a** _b_ ~~c~~ ==d== `e`f"),
        "(bold[a] italic[b] strike[c] highlight[d] code[e]f)"
    );
    assert_eq!(typed("a↵**b**"), "(a↵bold[b])");
    assert_eq!(typed("**a↵b**"), "(**a↵b**)");
    assert_eq!(typed("2**3** ** **"), "(2**3** ** **)");
    assert_eq!(typed("`a` **b"), "(code[a] **b)");
}

#[test]
fn markdown_makes_blocks() {
    let cases = [
        ("## a", "heading(a) ()"),
        ("> a", "blockquote((a)) ()"),
        ("- a⏎b", "bulletList(listItem((a)) listItem((b))) ()"),
        ("3. a", "orderedList(listItem((a))) ()"),
        ("[x] a", "taskList(taskItem((a))) ()"),
        ("- [ ] a⏎b", "taskList(taskItem((a)) taskItem((b))) ()"),
        (
            "- a⏎[ ] b",
            "bulletList(listItem((a)) listItem(([ ] b))) ()",
        ),
        ("```js⏎a", "codeBlock(a) ()"),
        ("---a", "horizontalRule() (a)"),
        ("##⏎a", "heading(a) ()"),
        ("a↵# b", "(a↵# b)"),
    ];
    for (text, expected) in cases {
        assert_eq!(typed(text), expected, "{text}");
    }
}

#[test]
fn a_shortcut_that_was_not_wanted_goes_back() {
    assert_eq!(typed("# ⌫"), "(# )");
    assert_eq!(typed("**a**⌫"), "(**a**)");
    assert_eq!(typed("**a**⌫⏎b"), "(**a**) (b)");
    assert_eq!(typed("a -- ↶"), "(a --)");
    // Only right after.
    assert_eq!(typed("# a⌫"), "heading(a) ()");
}

#[test]
fn brackets_come_in_pairs() {
    assert_eq!(typed_with(BRACKETS, "f(x)"), "(f(x))");
    assert_eq!(typed_with(BRACKETS, "([⌫"), "(())");
    let mut editor = editor(BRACKETS);
    write(&mut editor, "parola");
    editor.select(Selection::cursor(1)).unwrap();
    write(&mut editor, "(");
    assert_eq!(outline(editor.state().doc()), "((parola)");
    let word = Selection::Text { anchor: 2, head: 8 };
    editor.select(word).unwrap();
    write(&mut editor, "[");
    assert_eq!(outline(editor.state().doc()), "(([parola])");
    let word = Selection::Text { anchor: 3, head: 9 };
    assert_eq!(editor.state().selection(), word);
}

#[test]
fn the_document_ends_with_a_paragraph() {
    let mut editor = editor(TYPOGRAPHY);
    write(&mut editor, "``` a");
    assert_eq!(outline(editor.state().doc()), "codeBlock(a) ()");
    // The paragraph goes away with the shortcut that caused it.
    write(&mut editor, "↶");
    assert_eq!(outline(editor.state().doc()), "(``` )");
}

#[test]
fn a_composed_text_completes_a_shortcut() {
    let mut editor = editor(TYPOGRAPHY);
    let mut tr = editor.state().transaction();
    tr.insert_text("**è**").unwrap();
    let how = lettera_doc::Recording::Normal;
    editor.apply_composed(&tr, how, 0, Some(1)).unwrap();
    assert!(editor.end_composition(10).unwrap());
    assert_eq!(outline(editor.state().doc()), "(bold[è])");
}

/// The numbers of the references and of the notes.
fn notes(editor: &Editor) -> (Vec<String>, Vec<String>) {
    let (mut refs, mut notes) = (Vec::new(), Vec::new());
    editor.state().doc().descendants(|node, _| {
        let of = |name| match node.attrs().get(name) {
            Some(lettera_model::Value::Number(n)) => n.to_string(),
            Some(lettera_model::Value::String(id)) => id.clone(),
            _ => String::new(),
        };
        let text = format!("{}{}", of("id"), of("index"));
        match node.kind().name() {
            "footnoteRef" => refs.push(text),
            "footnoteContent" => notes.push(text),
            _ => {}
        }
        true
    });
    (refs, notes)
}

fn add_note(editor: &mut Editor, id: &str) {
    let done = editor.run(0, |tr| commands::add_footnote(tr, id, "Nota"));
    assert!(done.unwrap());
}

#[test]
fn notes_are_numbered_in_the_order_of_their_references() {
    let mut editor = editor(TYPOGRAPHY);
    write(&mut editor, "uno due");
    add_note(&mut editor, "a");
    assert_eq!(
        outline(editor.state().doc()),
        "(uno duefootnoteRef()) footnoteContent(Nota) ()"
    );
    write(&mut editor, "Testo");
    editor.select(Selection::cursor(4)).unwrap();
    add_note(&mut editor, "b");
    let (refs, contents) = notes(&editor);
    assert_eq!(refs, ["b1", "a2"]);
    assert_eq!(contents, ["a2", "b1"]);

    // Citing a note again keeps its number, and the next new one follows.
    let again = editor.state().doc().node_at(4).unwrap().clone();
    editor.select(Selection::cursor(10)).unwrap();
    let done = editor.run(0, |tr| {
        tr.replace_selection_with(again, false)?;
        Ok(true)
    });
    assert!(done.unwrap());
    add_note(&mut editor, "c");
    let (refs, contents) = notes(&editor);
    assert_eq!(refs, ["b1", "a2", "b1", "c3"]);
    assert_eq!(contents, ["a2", "b1", "c3"]);
}

#[test]
fn an_abbreviation_becomes_what_it_stands_for() {
    let short = [("omw", "on my way"), ("w", "with"), ("(c)", "©"), ("cmq", "comunque")];
    let expanded = |text: &str| {
        let mut editor = editor(BRACKETS);
        editor.typing.close_brackets = false;
        editor.abbreviations = short.map(|(a, b)| (a.to_owned(), b.to_owned())).into();
        write(&mut editor, text);
        outline(editor.state().doc())
    };
    let cases = [
        ("omw", "(omw)"),
        ("omw ", "(on my way )"),
        ("Cmq, omw.", "(Comunque, on my way.)"),
        ("tomw omws w-w ", "(tomw omws w-w )"),
        ("cmq⏎omw⏎", "(comunque) (on my way) ()"),
        // Whoever does not want it goes back, and goes on.
        ("cmq ⌫e", "(cmq e)"),
        ("cmq ↶e", "(cmq e)"),
        ("`cmq` e", "(code[cmq] e)"),
        ("```⏎cmq a", "codeBlock(cmq a) ()"),
    ];
    for (text, expected) in cases {
        assert_eq!(expanded(text), expected, "{text}");
    }
}
