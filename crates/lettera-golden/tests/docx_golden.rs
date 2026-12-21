//! `docx::write` gives, after normalization, every `attesi/documento-docx/` and `attesi/documento-moderno-docx/`
//! of the golden corpus (`tests/golden/`), pictures included.
//!
//! The input and the comparison are in `common`.

#![allow(clippy::unwrap_used)]

mod common;

use lettera_formats::docx::write;
use lettera_formats::export::Style;

#[test]
fn docx_matches_the_expected_output_on_the_whole_golden_corpus() {
    let folders = [("documento-docx", Style::Classic), ("documento-moderno-docx", Style::Modern)];
    let (compared, pictures) =
        common::compare_with_corpus(folders, "word/media/", |doc, options| write(doc, options).unwrap());
    assert!(compared >= 15, "compared {compared} packages");
    assert!(pictures >= 3, "compared {pictures} pictures");
}
