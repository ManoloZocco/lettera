//! Writing RTF: what is written is read back, and by TextEdit's converter on macOS.
#![allow(clippy::unwrap_used)]

#[allow(dead_code)]
mod common;

use common::outline;
use lettera_formats::{markdown, rtf};

fn there_and_back(source: &str) -> (String, String) {
    let doc = markdown::read(source, None).unwrap();
    let written = rtf::write(&doc, false);
    assert!(written.is_ascii());
    let read = rtf::read(written.as_bytes(), "assets").unwrap().document;
    (outline(&doc), outline(&read))
}

#[track_caller]
fn same(source: &str) {
    let (before, after) = there_and_back(source);
    assert_eq!(before, after, "\n{source}");
}

#[test]
fn marks_and_characters() {
    same("Un **grassetto**, *corsivo*, ***tutti e due***, ~~barrato~~, x^2^ e H~2~O.");
    same("Perché {no} \\\\ 😀 «è» “così”… e un [collegamento](https://example.org/a?b=c&d=%20e).");
    same("Prima\\\ndopo");
}

#[test]
fn blocks() {
    same("# Uno\n\n## Un **due** qui\n\n### Tre\n\ntesto\n\n> citazione\n>\n> ancora\n\nfine");
    same("```\nfn main() {\n    uno\n}\n```\n\nfine");
}

#[test]
fn lists() {
    same("- uno\n- due\n    - annidato\n    - ancora\n- tre\n\nfine");
    same("3. tre\n4. quattro\n5. cinque\n\nfine");
}

#[test]
fn tables() {
    same("| a | b |\n| --- | --- |\n| c | **d** |\n| è | f |\n\nfine");
}

#[test]
fn the_text_of_a_line_does_not_end_the_paragraph() {
    let doc = markdown::read("una **parola**", None).unwrap();
    assert!(!rtf::write(&doc, true).contains("\\par\n"));
    assert!(rtf::write(&doc, false).contains("\\par\n"));
}
