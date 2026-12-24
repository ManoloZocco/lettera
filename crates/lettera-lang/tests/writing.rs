//! The cases of `DialogueFocus.test.ts`, `FocusScope.test.ts` and `thesaurus.test.ts`.

#![allow(clippy::unwrap_used)]

use lettera_doc::{Editor, Node, Selection, State};
use lettera_formats::html;
use lettera_lang::language::Language::{self, *};
use lettera_lang::synonym::{self, language_for, match_case, Target};
use lettera_lang::{dialogue, focus};

fn doc(source: &str) -> Node {
    Node::from_model(&html::to_document(source).unwrap()).unwrap()
}

/// The parts of a text in UTF-16 units.
fn cut(text: &str, range: std::ops::Range<usize>) -> String {
    String::from_utf16(&text.encode_utf16().collect::<Vec<_>>()[range]).unwrap()
}

#[track_caller]
fn speaks(language: Language, cases: &[(&str, &[&str])]) {
    for (text, expected) in cases {
        let found: Vec<_> = dialogue::in_text(text, Some(language)).into_iter().map(|r| cut(text, r)).collect();
        assert_eq!(found, *expected, "{text}");
    }
}

#[test]
fn dialogue_in_italian() {
    speaks(
        Italian,
        &[
            ("«Ciao» disse Marco.", &["«Ciao»"]),
            ("“Ciao,” disse. “Come stai?”", &["“Ciao,”", "“Come stai?”"]),
            ("\"Ciao\" disse.", &["\"Ciao\""]),
            ("— Ciao — disse Marco. — Come stai?", &["— Ciao", "Come stai?"]),
            ("– Ciao – disse Marco.", &["– Ciao"]),
            ("- Ciao - disse lui.", &["- Ciao"]),
            ("Giorgio disse: — Vieni qui!", &["— Vieni qui!"]),
            ("Giorgio disse: - È un piacere vederti! - disse Giorgio.", &["- È un piacere vederti!"]),
            ("Marco si voltò. — Ciao — disse.", &["— Ciao"]),
            ("— Sì, rispose lei.", &["— Sì,"]),
            ("Marco — che non dormiva — si alzò.", &[]),
            ("Marco – che non dormiva – si alzò.", &[]),
            ("Era una giornata - forse - strana.", &[]),
            ("Era tardi. — pensò — troppo tardi.", &[]),
            ("‘Dov’è finito?’ chiese.", &["‘Dov’è finito?’"]),
            ("L'altro giorno è arrivato l'ultimo treno.", &[]),
            ("Poi disse: Vieni subito.", &["Vieni subito."]),
            ("Disse «Ciao, come", &["«Ciao, come"]),
            ("😀 «Ciao 😀» disse.", &["«Ciao 😀»"]),
            ("", &[]),
        ],
    );
}

#[test]
fn dialogue_in_the_other_languages() {
    // The attribution is found whatever the language of the spell checker is.
    speaks(English, &[("— Sì, rispose lei.", &["— Sì,"]), ("He muttered: Hello there.", &["Hello there."])]);
    speaks(
        English,
        &[
            ("“Wait,” he said, “don’t go.”", &["“Wait,”", "“don’t go.”"]),
            ("‘I don’t know,’ she said.", &["‘I don’t know,’"]),
            ("'I don't know,' she said.", &["'I don't know,'"]),
            ("It's John's book.", &[]),
        ],
    );
    let french: &[(&str, &[&str])] = &[
        ("«\u{a0}Bonjour\u{a0}», dit-il.", &["«\u{a0}Bonjour\u{a0}»"]),
        ("— Oui, répondit-elle.", &["— Oui,"]),
    ];
    speaks(French, french);
    speaks(
        Spanish,
        &[
            ("—Hola —dijo Juan—. ¿Qué tal?", &["—Hola", "¿Qué tal?"]),
            ("—Hola —dijo Juan.", &["—Hola"]),
            ("—Ehm— no lo sé.", &["—Ehm— no lo sé."]),
            ("Ella suspiró: Hola.", &["Hola."]),
        ],
    );
    speaks(
        German,
        &[
            ("„Hallo“, sagte er. „Wie geht’s?“", &["„Hallo“", "„Wie geht’s?“"]),
            ("»Hallo«, sagte er.", &["»Hallo«"]),
            ("«Grüezi», sagte sie.", &["«Grüezi»"]),
        ],
    );
    speaks(Portuguese, &[("— Olá — disse ele.", &["— Olá"])]);
}

#[test]
fn a_speech_with_no_marks_needs_the_language() {
    assert!(dialogue::in_text("Giorgio disse: È un piacere vederti.", None).is_empty());
    assert!(dialogue::in_text("Giorgio disse: È un piacere vederti.", Some(English)).is_empty());
}

#[test]
fn dialogue_in_a_document() {
    let doc = doc("<p>Narrazione.</p><ul><li><p>«Hai letto <em>Guerra e pace</em>?» chiese.</p></li></ul>\
        <p>“First part of a long speech.</p><p>“And its end.”</p><p>Sì.<br>— No.</p><pre><code>\"a\"</code></pre>");
    let found: Vec<_> =
        dialogue::in_document(&doc, None).into_iter().map(|r| doc.text_between(r.start, r.end, "|")).collect();
    assert_eq!(found, ["«Hai letto Guerra e pace?»", "“First part of a long speech.", "“And its end.”", "— No."]);
}

/// What stays lit in the first block, with the cursor after `before`.
#[track_caller]
fn lit(scope: fn(&Node, usize) -> Option<std::ops::Range<usize>>, source: &str, at: usize) -> String {
    let doc = doc(source);
    let block = doc.child(0).unwrap();
    scope(block, at).map_or(String::new(), |r| doc.text_with_leaves(r.start + 1, r.end + 1, "", &|_| "_".to_owned()))
}

#[test]
fn the_sentence_with_the_cursor_stays_lit() {
    let source = "<p>Can be the sentence. This is the one I am on, and it is lit.</p>";
    let (first, second) = ("Can be the sentence. ", "This is the one I am on, and it is lit.");
    for (at, expected) in [(5, first), (20, first), (21, second), (first.len() + second.len(), second)] {
        assert_eq!(lit(focus::sentence, source, at), expected, "{at}");
    }
    assert_eq!(lit(focus::sentence, "<p>Vale 3.14, disse «sì!» E poi</p>", 3), "Vale 3.14, disse «sì!» E poi");
    assert_eq!(lit(focus::sentence, "<p></p>", 0), "");
}

#[test]
fn line_breaks_and_variables_do_not_move_the_sentence() {
    let source = "<p>Uno<br>due.<br>Tre <span data-type=\"variable\" data-key=\"k\"></span> qui. Fine.</p>";
    assert_eq!(lit(focus::sentence, source, 2), "Uno_due._");
    assert_eq!(lit(focus::sentence, source, 12), "Tre _ qui. ");
    assert_eq!(lit(focus::sentence, source, 22), "Fine.");
}

#[test]
fn the_line_with_the_cursor_stays_lit() {
    let source = "<p>uno<br>due tre<br></p>";
    for (at, expected) in [(0, "uno"), (3, "uno"), (4, "due tre"), (11, "due tre"), (12, "")] {
        assert_eq!(lit(focus::line, source, at), expected, "{at}");
    }
}

/// An editor with `selected` selected, or with the cursor `shift` characters inside it.
fn editor(source: &str, selected: &str, shift: Option<usize>) -> Editor {
    let doc = doc(source);
    let mut editor = Editor::new(State::new(doc));
    select(&mut editor, selected, shift);
    editor
}

fn select(editor: &mut Editor, selected: &str, shift: Option<usize>) {
    let mut from = None;
    editor.state().doc().descendants(|node, pos| {
        let here = node.text().and_then(|text| Some(text[..text.find(selected)?].encode_utf16().count()));
        from = from.or(here.map(|at| pos + at));
        true
    });
    let from = from.unwrap();
    let selection = match shift {
        Some(shift) => Selection::cursor(from + shift),
        None => Selection::Text { anchor: from, head: from + selected.encode_utf16().count() },
    };
    editor.select(selection).unwrap();
}

fn target(source: &str, selected: &str, shift: Option<usize>, language: Language) -> Option<Target> {
    synonym::target(editor(source, selected, shift).state(), Some(language))
}

/// The word, and the one before.
fn found(source: &str, selected: &str, shift: Option<usize>) -> Option<(String, Option<String>)> {
    target(source, selected, shift, Italian).map(|t| (t.text, t.before))
}

fn some(word: &str, before: Option<&str>) -> Option<(String, Option<String>)> {
    Some((word.to_owned(), before.map(str::to_owned)))
}

#[test]
fn the_word_to_look_up() {
    let house = "<p>Una casa bella.</p>";
    for shift in [0, 2, 4] {
        assert_eq!(found(house, "casa", Some(shift)), some("casa", Some("Una")));
    }
    assert_eq!(found(house, "bella", Some(5)), some("bella", Some("casa")));
    assert_eq!(found(house, "Una", Some(3)), some("Una", None));
    assert_eq!(found("<p>Era «bellissima», disse.</p>", "«bellissima», ", None), some("bellissima", None));
    assert_eq!(found("<p>😀 una <b>ca</b>sa</p>", "sa", Some(1)), some("casa", Some("una")));

    let elided = "<p>Vide l’amico e dell'altro.</p>";
    assert_eq!(found(elided, "amico", Some(1)), some("amico", Some("l’")));
    assert_eq!(found(elided, "altro", Some(1)), some("altro", Some("dell'")));
    let friend = target(elided, "amico", Some(1), Italian).unwrap();
    assert_eq!(doc(elided).text_between(friend.from, friend.to, ""), "amico");
    // Not `ispose'`: an article is a whole word.
    assert_eq!(found("<p>rispose'amico</p>", "amico", None), some("amico", None));
    assert_eq!(target("<p>A well-known place.</p>", "known", Some(1), English).unwrap().text, "well-known");
}

#[test]
fn what_cannot_be_looked_up() {
    assert_eq!(found("<pre><code>let casa = 1</code></pre>", "casa", Some(1)), None);
    assert_eq!(found("<p>Usa <code>casa</code> qui.</p>", "casa", Some(2)), None);
    assert_eq!(found("<p>uno due tre quattro cinque sei</p>", "uno due tre quattro cinque", None), None);
    assert_eq!(found("<p>a , b</p>", ",", None), None);
    assert_eq!(found("<p>a , b</p>", ",", Some(1)), None);
    assert_eq!(found("<p>a \u{301} b</p>", "\u{301}", Some(1)), None);
    let mut two = Editor::new(State::new(doc("<p>Una casa.</p><p>Altro.</p>")));
    two.select(Selection::Text { anchor: 2, head: 13 }).unwrap();
    assert_eq!(synonym::target(two.state(), Some(Italian)), None);
}

#[test]
fn the_language_of_the_thesaurus() {
    for (document, interface, expected) in [
        (Some(Italian), "en", Some(Italian)),
        (Some(English), "it", Some(English)),
        (None, "it-IT", Some(Italian)),
        (Some(French), "it", None),
        (None, "de", None),
    ] {
        assert_eq!(language_for(document, interface), expected);
    }
}

#[test]
fn a_synonym_takes_the_capitals_of_the_word() {
    for (word, synonym, expected) in [
        ("bello", "carino", "carino"),
        ("Bello", "carino", "Carino"),
        ("BELLO", "carino", "CARINO"),
        ("È", "sta", "Sta"),
        ("Città", "à pieno", "À pieno"),
        ("iPhone", "telefono", "telefono"),
    ] {
        assert_eq!(match_case(word, synonym), expected);
    }
}

#[test]
fn a_synonym_takes_the_place_of_the_word_and_is_undone_alone() {
    let mut e = editor("<p>Una <strong>casa</strong> qui</p>", "qui", Some(3));
    e.type_text(" bella", 0).unwrap();
    select(&mut e, "casa", Some(1));
    let house = synonym::target(e.state(), Some(Italian)).unwrap();
    assert!(synonym::replace(&mut e, &house, "dimora", 1).unwrap());
    assert_eq!(e.state().selection(), Selection::cursor(house.from + 6));
    e.type_text("!", 2).unwrap();
    let text = |e: &Editor| e.state().doc().text_content();
    assert_eq!(text(&e), "Una dimora! qui bella");
    let bold = e.state().doc().child(0).unwrap().child(1).unwrap().clone();
    assert!(bold.text().unwrap().starts_with("dimora") && bold.marks().len() == 1);

    e.undo(3).unwrap();
    assert_eq!(text(&e), "Una dimora qui bella");
    e.undo(4).unwrap();
    assert_eq!(text(&e), "Una casa qui bella");
    e.undo(5).unwrap();
    assert_eq!(text(&e), "Una casa qui");

    // The text has changed since the word was looked up.
    let late = Target { from: 5, to: 9, text: "cosa".into(), before: None };
    assert!(!synonym::replace(&mut e, &late, "dimora", 6).unwrap());
    assert_eq!(text(&e), "Una casa qui");
}
