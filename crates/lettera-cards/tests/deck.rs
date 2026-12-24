#![allow(clippy::unwrap_used)]

use lettera_cards::{fit, is_deck, rgb, Align, Card, Corner, Deck, Error, Fill, Overrides, Ratio, Settings, Spacing, WIDTH};
use lettera_doc::Node;
use lettera_formats::markdown;

const SIMPLE: &str = include_str!("data/semplice.md");
const FULL: &str = include_str!("data/completo.md");

fn document(text: &str) -> Node {
    Node::from_model(&markdown::read(text, None).unwrap()).unwrap()
}

/// Fits as long as it has at most so many letters.
fn at_most(letters: usize) -> impl FnMut(&Node) -> bool {
    move |doc| doc.text_content().chars().count() <= letters
}

fn texts(deck: &Deck) -> Vec<String> {
    deck.cards.iter().map(|card| card.doc.text_between(0, card.doc.content().size(), "|")).collect()
}

fn with(settings: impl FnOnce(&mut Settings)) -> Settings {
    let mut all = Settings::default();
    settings(&mut all);
    all
}

/// The text, with the comments of the cards as data: only the order of what is in them can be another.
fn parts(text: &str) -> Vec<Result<serde_json::Value, String>> {
    text.lines()
        .map(|line| match line.strip_prefix("<!-- card: ").and_then(|line| line.strip_suffix(" -->")) {
            Some(own) => Ok(serde_json::from_str(own).unwrap()),
            None => Err(line.to_owned()),
        })
        .collect()
}

#[test]
fn a_deck_of_the_app_of_today_is_written_as_it_was() {
    for text in [SIMPLE, FULL] {
        assert!(is_deck(text));
        assert_eq!(parts(&Deck::read(text).unwrap().write().unwrap()), parts(text));
        assert_eq!(parts(&Deck::read(&text.replace('\n', "\r\n")).unwrap().write().unwrap()), parts(text));
    }
}

#[test]
fn the_look_of_a_deck_is_read() {
    let deck = Deck::read(FULL).unwrap();
    assert_eq!((deck.settings.ratio, deck.settings.background.fill, deck.settings.font_size), (Ratio::Post, Fill::Gradient, 22.));
    assert_eq!((deck.settings.page_number.position, deck.settings.footer.text.as_str()), (Corner::TopLeft, "12"));
    assert_eq!(deck.settings.export.watermark.text, "true");
    let own = &deck.cards[1].own;
    assert_eq!((own.title.as_deref(), own.align), (Some("Titolo \"suo\""), Some(Align::Right)));
    assert_eq!(deck.cards.iter().map(|card| card.own.font_size).collect::<Vec<_>>(), [Some(14.5), None, None, Some(7.)]);
    assert!(deck.cards[2].is_empty() && !deck.cards[0].is_empty());
    assert_eq!(deck.cards[0].snippet(), "Prima Un testo con stile e «virgolette».");
}

#[test]
fn what_is_not_of_the_cards_is_not_lost() {
    let text = "---\ncardMode: true\ntitle: Il mio diario\ntags:\n  - a\n  - \"2\"\nfontSize: boh\nalignment: 3\n---\n<!-- card: {\"note\":\"--> qui\"} -->\nUno";
    let mut deck = Deck::read(text).unwrap();
    // A value that is not one is the usual one.
    assert_eq!((deck.settings.font_size, deck.settings.align), (18., Align::Left));
    deck.settings.font_size = 20.;
    // The comment ends at its first arrow: that one is a text of the card.
    let written = deck.write().unwrap();
    assert!(written.contains("\ntitle: Il mio diario\ntags:\n  - a\n  - \"2\"\n\n---"), "{written}");
    assert_eq!(deck.frontmatter().unwrap(), "---\ntitle: Il mio diario\ntags:\n  - a\n  - \"2\"\n---");
}

#[test]
fn a_title_with_an_arrow_does_not_end_its_comment() {
    let mut deck = Deck::read(SIMPLE).unwrap();
    deck.cards[0].own.title = Some("a --> b".into());
    let again = Deck::read(&deck.write().unwrap()).unwrap();
    assert_eq!((again.cards[0].own.title.as_deref(), again.cards.len()), (Some("a --> b"), 1));
}

#[test]
fn a_look_that_cannot_be_read_is_an_error_and_not_the_usual_one() {
    let bombs = ["cardMode: true\na: &a [1]\nb: [*a, *a]".to_owned(), format!("cardMode: true\na: {}", "[".repeat(100_000)), "cardMode: true\na: 'x".to_owned()];
    for head in bombs {
        assert_eq!(Deck::read(&format!("---\n{head}\n---\nUno")).unwrap_err(), Error::Settings);
    }
}

#[test]
fn a_line_in_a_card_or_in_its_code_is_not_the_end_of_it() {
    let text = "---\ncardMode: true\n---\n\n```\na\n---\nb\n```\n\n---\n\ndue";
    let mut deck = Deck::read(text).unwrap();
    assert_eq!(deck.cards.len(), 2);
    deck.cards[1].doc = document("sopra\n\n---\n\nsotto");
    let again = Deck::read(&deck.write().unwrap()).unwrap();
    assert_eq!(again.cards.len(), 2);
    assert_eq!(texts(&again)[1], texts(&deck)[1]);
}

#[test]
fn only_a_file_that_says_so_is_a_deck() {
    assert!(!is_deck("cardMode: true") && !is_deck("---\ntitle: a\n---\ncardMode: true") && !is_deck("---\ncardMode: false\n---\n"));
    assert!(is_deck("---\r\ncardMode: true\r\n---"));
}

#[test]
fn a_text_goes_in_as_many_cards_as_it_needs() {
    let doc = document("# Titolo\n\nuno due\n\ntre quattro\n\n---\n\ncinque\n\n\n");
    let deck = Deck::of(&doc, Settings::default(), at_most(15));
    assert_eq!(texts(&deck), ["Titolo|uno due", "tre quattro", "cinque"]);
    assert_eq!(texts(&Deck::of(&document(""), Settings::default(), at_most(15))), [""]);
}

#[test]
fn a_paragraph_that_is_too_long_is_divided_between_sentences() {
    let doc = document("ciao\n\nPrima **frase. Seconda** frase! Una terza troppo lunga per una scheda? Fine 3.14 e.\n\nultimo");
    let mut deck = Deck::of(&doc, Settings::default(), at_most(20));
    assert_eq!(texts(&deck), ["ciao", "Prima frase.", "Seconda frase!", "Una terza troppo lunga per una scheda?", "Fine 3.14 e.|ultimo"]);
    assert!(deck.write().unwrap().contains("**Seconda** frase!"));
    // With more room there are fewer cards.
    deck.repaginate(at_most(1000));
    assert_eq!(deck.cards.len(), 1);
}

#[test]
fn a_deck_is_a_document_again() {
    let doc = document("# Uno\n\ndue\n\n---\n\ntre");
    let deck = Deck::of(&doc, Settings::default(), at_most(100));
    assert_eq!((deck.document(), deck.frontmatter()), (doc, None));
}

#[test]
fn a_look_is_kept_as_json() {
    let settings = with(|s| {
        s.header.text = "\"Diario\": sì, \u{1f600}\n- #uno".into();
        s.background.gradient = Some(Default::default());
        s.export.jpeg_quality = 0.85;
    });
    let text = settings.to_json();
    assert_eq!(Settings::from_json(&text), Some(settings));
    assert!(text.contains("\"fontSize\":18,") && !text.contains("cardMode"), "{text}");
    assert_eq!(Settings::from_json("[1]"), None);
    assert_eq!(Settings::from_json("{"), None);
}

#[test]
fn a_document_keeps_its_frontmatter_as_a_deck() {
    let deck = Deck::of(&document("uno"), Settings::default(), at_most(9)).with_frontmatter("---\ntitle: Diario\ncardMode: false\n---").unwrap();
    let text = deck.write().unwrap();
    assert!(is_deck(&text) && text.contains("title: Diario"));
}

#[test]
fn the_text_is_in_the_safe_area() {
    let settings = Settings::default();
    let height = Ratio::Story.height();
    assert_eq!(settings.room(&Overrides::default()), (WIDTH - 48., height - 148.));
}

#[test]
fn a_strip_takes_room_only_if_there_is_something_in_it() {
    let own = Overrides::default();
    let room = |settings: &Settings, own: &Overrides| settings.room(own).1;
    let bare = room(&Settings::default(), &own);
    assert_eq!(room(&with(|s| s.page_number.enabled = true), &own), bare - 26.);
    assert_eq!(room(&with(|s| s.header.enabled = true), &own), bare);
    let titled = with(|s| (s.header.enabled, s.header.text) = (true, "Titolo".into()));
    assert_eq!(room(&titled, &own), bare - 26.);
    let mut hidden = own;
    hidden.hide_header = true;
    assert_eq!(room(&titled, &hidden), bare);
}

#[test]
fn there_is_always_some_room_for_the_text() {
    let settings = with(|s| (s.margins.top, s.margins.bottom, s.margins.left, s.margins.right) = (900., 900., 400., 400.));
    let (width, height) = settings.room(&Overrides::default());
    assert!(width > 0. && height > 0.);
}

#[test]
fn letters_are_as_large_as_they_can_be() {
    let settings = with(|s| s.font_size_min = 7.);
    let size = |limit: f64| fit(&settings, 100., |size| 100. * size / limit);
    assert_eq!([size(18.).size, size(14.76).size, size(7.05).size], [18., 14., 7.]);
    assert!(!size(7.05).overflows);
    // Not even the smallest fit.
    assert_eq!((size(3.).size, size(3.).overflows), (7., true));
    // A smallest size that is larger than the usual one.
    let odd = with(|s| (s.font_size, s.font_size_min) = (12., 20.));
    assert_eq!(fit(&odd, 1., |size| size).size, 12.);
}

#[test]
fn margins_follow_the_shape_of_the_card() {
    let mut settings = with(|s| s.margins = Ratio::Story.margins_of(Spacing::Compact));
    settings.set_ratio(Ratio::Square);
    assert_eq!((settings.margins_level(), settings.margins.top), (Some(Spacing::Compact), 25.));
    // Those of the user are scaled.
    settings.margins.top = 10.;
    settings.set_ratio(Ratio::Story);
    assert_eq!((settings.margins_level(), settings.margins.top), (None, 18.));
    assert_eq!(settings.margin_limit(true), 128.);
}

#[test]
fn the_text_is_seen_on_its_background() {
    assert_eq!([rgb("#fff"), rgb("#1a2B3c"), rgb("red"), rgb("#12345")], [Some([255; 3]), Some([0x1a, 0x2b, 0x3c]), None, None]);
    let on = |color: &str| with(|s| s.background.color = color.into()).text_color();
    assert_eq!([on("#ffffff"), on("#000000"), on("boh")], [[0x1a; 3], [255; 3], [0x1a; 3]]);
    assert!(Card::empty().is_empty());
}
