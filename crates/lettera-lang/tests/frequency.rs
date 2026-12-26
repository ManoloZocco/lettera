//! `word-frequency.test.ts`.

#![allow(clippy::unwrap_used)] // Tests.

use lettera_lang::frequency::{analyze, plain_text, Frequency};

fn words(result: &Frequency) -> Vec<&str> {
    result.entries.iter().map(|e| e.word.as_str()).collect()
}

#[test]
fn counts_words_and_filters_italian_stop_words() {
    let result = analyze("Il gatto nero è un gatto molto bello. Il gatto dorme.", 2);
    assert!(result.total_words > 0);
    assert_eq!((result.entries[0].word.as_str(), result.entries[0].count), ("gatto", 3));
    for stop in ["il", "è", "un", "molto"] {
        assert!(!words(&result).contains(&stop), "{stop}");
    }
}

#[test]
fn counts_words_and_filters_english_stop_words() {
    let result = analyze("The cat is a very good cat and the dog is also a good dog.", 2);
    assert_eq!((result.entries[0].word.as_str(), result.entries[0].count), ("cat", 2));
    for stop in ["the", "is", "and"] {
        assert!(!words(&result).contains(&stop), "{stop}");
    }
}

#[test]
fn returns_empty_entries_for_empty_text() {
    let result = analyze("", 2);
    assert!(result.entries.is_empty());
    assert_eq!(result.total_words, 0);
}

#[test]
fn handles_typographic_quotes_in_text() {
    let result = analyze("«Ciao» disse il gatto. —Ciao— disse il gatto.", 2);
    for word in ["ciao", "disse", "gatto"] {
        assert!(words(&result).contains(&word), "{word}");
    }
}

#[test]
fn computes_correct_percentages() {
    let result = analyze("alfa beta alfa gamma alfa", 2);
    assert_eq!((result.entries[0].word.as_str(), result.entries[0].count), ("alfa", 3));
    assert!((result.entries[0].percent - 60.0).abs() < 0.5);
}

#[test]
fn the_words_of_two_blocks_are_not_one() {
    let doc = lettera_formats::html::to_document("<p>uno</p><p>due<br>tre</p>").unwrap();
    assert_eq!(plain_text(&doc), "uno due tre");
}

#[test]
fn punctuation_separates_the_words() {
    let result = analyze("C'era l'acqua dell'oceano, nord-est: caffe\u{300} fred\u{ad}do, 12.345 (Don't)", 2);
    assert_eq!(words(&result), ["acqua", "oceano", "nord", "est", "caffe\u{300}", "freddo", "12.345"]);
    assert_eq!(result.total_words, 10);
}
