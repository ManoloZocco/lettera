//! `odt::write` gives, after normalization, every `attesi/documento-odt/` and `attesi/documento-moderno-odt/`
//! of the golden corpus (`tests/golden/`), pictures included.
//!
//! The input and the comparison are in `common`.

#![allow(clippy::unwrap_used)]

mod common;

use lettera_formats::export::Style;
use lettera_formats::odt::write;

#[test]
fn odt_matches_the_expected_output_on_the_whole_golden_corpus() {
    let folders = [("documento-odt", Style::Classic), ("documento-moderno-odt", Style::Modern)];
    let (compared, pictures) =
        common::compare_with_corpus(folders, "Pictures/", |doc, options| write(doc, options).unwrap());
    assert!(compared >= 15, "compared {compared} packages");
    assert!(pictures >= 4, "compared {pictures} pictures");
}
