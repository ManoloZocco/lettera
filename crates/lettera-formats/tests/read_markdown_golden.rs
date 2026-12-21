//! `markdown::read` gives the document that the app opens, on every `sorgente.md` of the golden
//! corpus (`tests/golden/`): the same JSON as `attesi/doc.json`, which the app wrote from
//! `markdownToRichTab` and an `Editor` with the extensions of the document.
//!
//! The folder of the source in the app was `/golden/<name>` (`RADICE_VIRTUALE` in
//! `scripts/golden/finti.ts`), which shows in the address of the images.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;

use lettera_formats::markdown::read;
use lettera_model::{to_json, from_json, validate};

fn golden() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

#[test]
fn every_golden_markdown_opens_as_the_app_opens_it() {
    let mut folders: Vec<PathBuf> =
        fs::read_dir(golden()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.join("sorgente.md").is_file()).collect();
    folders.sort();
    assert!(folders.len() >= 10, "expected at least 10 documents, found {}", folders.len());
    let mut failures = Vec::new();
    for folder in &folders {
        let name = folder.file_name().unwrap().to_string_lossy().into_owned();
        let source = fs::read_to_string(folder.join("sorgente.md")).unwrap();
        let expected = from_json(&fs::read_to_string(folder.join("attesi/doc.json")).unwrap()).unwrap();
        let doc = read(&source, Some(&format!("/golden/{name}"))).unwrap();
        if let Err(e) = validate(&doc) {
            failures.push(format!("{name}: the document is not valid: {e}"));
        } else if to_json(&doc) != to_json(&expected) {
            failures.push(format!("{name}: the document differs from attesi/doc.json"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
