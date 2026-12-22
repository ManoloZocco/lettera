//! The cases of `language-detect.test.ts`, and what the app gets wrong.

#![allow(clippy::unwrap_used)]

use lettera_formats::{html, markdown};
use lettera_lang::language::{detect, document_sample, manual_override_active, Language};

const ITALIAN: &str = "Il vecchio pescatore guardava il mare ogni mattina, prima che il paese si svegliasse, e contava le \
    barche che tornavano verso il porto.";
const GERMAN: &str = "Der alte Fischer schaute jeden Morgen auf das Meer, bevor das Dorf erwachte, und zählte die Boote, \
    die in den Hafen zurückkehrten.";
const TEXTS: [(Language, &str, &str); 6] = [
    (Language::Italian, "it", ITALIAN),
    (
        Language::English,
        "en",
        "The old fisherman looked at the sea every morning, before the village woke up, and counted the boats that were \
         coming back to the harbour.",
    ),
    (
        Language::French,
        "fr",
        "Le vieux pêcheur regardait la mer chaque matin, avant que le village ne se réveille, et comptait les bateaux \
         qui revenaient vers le port.",
    ),
    (
        Language::Spanish,
        "es",
        "El viejo pescador miraba el mar todas las mañanas, antes de que el pueblo se despertara, y contaba los barcos \
         que volvían hacia el puerto.",
    ),
    (Language::German, "de", GERMAN),
    (
        Language::Portuguese,
        "pt",
        "O velho pescador olhava para o mar todas as manhãs, antes de a aldeia acordar, e contava os barcos que voltavam \
         para o porto.",
    ),
];

#[test]
fn recognises_a_sentence_in_each_language() {
    for (language, code, text) in TEXTS {
        assert_eq!(detect(text), Some(language), "{text}");
        assert_eq!(language.code(), code);
    }
}

#[test]
fn says_nothing_of_a_text_under_100_characters_spaces_around_it_apart() {
    assert_eq!(detect(&ITALIAN[..99]), None);
    assert_eq!(detect(&format!("{:300}", &ITALIAN[..99])), None);
    assert_eq!(detect(&format!("\u{feff}\u{a0}{}\n", &ITALIAN[..99])), None);
    assert_eq!(detect(&ITALIAN[..100]), Some(Language::Italian));
    // 99 characters, 100 code units.
    assert_eq!(detect(&format!("{}🙂", &ITALIAN[..98])), Some(Language::Italian));
}

#[test]
fn reads_only_the_first_600_characters() {
    let start = format!("{ITALIAN} ").repeat(5);
    assert_eq!(detect(&(start[..600].to_owned() + &format!("{GERMAN} ").repeat(50))), Some(Language::Italian));
}

/// The app answers German, Italian and so on.
#[test]
fn a_language_that_the_spell_checker_does_not_have_gives_nothing() {
    for text in [
        "De oude visser keek elke ochtend naar de zee, voordat het dorp wakker werd, en telde de boten die terugkwamen \
         naar de haven.",
        "Bătrânul pescar privea marea în fiecare dimineață, înainte ca satul să se trezească, și număra bărcile care se \
         întorceau în port.",
        "Старый рыбак каждое утро смотрел на море, прежде чем просыпалась деревня, и считал лодки, которые возвращались \
         в гавань.",
        &"1234567890 ".repeat(20),
    ] {
        assert_eq!(detect(text), None, "{text}");
    }
}

#[test]
fn the_sample_of_a_document_is_its_text_with_an_empty_line_between_blocks() {
    let sample = |source: &str| document_sample(&markdown::read(source, None).unwrap());
    assert_eq!(sample("# Titolo\n\nUno **due**.\n\n---\n\n- tre\n- quattro\n"), "Titolo\n\nUno due.\n\ntre\n\nquattro");
    assert_eq!(sample(""), "");
    assert_eq!(detect(&sample(&format!("# Mare\n\n{ITALIAN}\n"))), Some(Language::Italian));
}

#[test]
fn the_sample_stops_after_2400_positions() {
    // The paragraph opens at position 0: its text goes from 1 to 2399.
    let long = html::to_document(&format!("<p>{}</p><p>dopo</p>", "è".repeat(10_000))).unwrap();
    assert_eq!(document_sample(&long), "è".repeat(2399));
    // An emoji that would be cut in half is left out.
    let emoji = html::to_document(&format!("<p>{}</p>", "🙂".repeat(5_000))).unwrap();
    assert_eq!(document_sample(&emoji), "🙂".repeat(1199));
}

#[test]
fn a_language_picked_by_hand_is_left_alone_for_30_minutes() {
    assert!(!manual_override_active(None, 0));
    assert!(manual_override_active(Some(1_000), 1_000 + 30 * 60 * 1000 - 1));
    assert!(!manual_override_active(Some(1_000), 1_000 + 30 * 60 * 1000));
}
