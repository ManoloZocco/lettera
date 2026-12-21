//! What the tests that read again what the writers write share: the count of the characters.

#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};

use quick_xml::events::BytesRef;

/// How many times each character is in a text.
pub type Characters = BTreeMap<char, usize>;

/// Counts the characters that are text: white space and the invisible ones are not the same on the two sides.
pub fn count(text: &str, into: &mut Characters) {
    for c in text.chars() {
        if !(c.is_whitespace() || c.is_control() || matches!(c, '\u{ad}' | '\u{200b}' | '\u{feff}')) {
            *into.entry(c).or_default() += 1;
        }
    }
}

/// The character of a reference (`&amp;`, `&#10;`).
pub fn referred(reference: &BytesRef) -> char {
    reference.resolve_char_ref().unwrap().unwrap_or_else(|| match reference.decode().unwrap().as_ref() {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        other => panic!("{other}"),
    })
}

/// The first characters that are not as many on the two sides.
pub fn differences(expected: &Characters, got: &Characters) -> Vec<(char, usize, usize)> {
    let of = |side: &Characters, c| side.get(c).copied().unwrap_or(0);
    let all: BTreeSet<&char> = expected.keys().chain(got.keys()).collect();
    all.into_iter().map(|c| (*c, of(expected, c), of(got, c))).filter(|(_, a, b)| a != b).take(8).collect()
}
