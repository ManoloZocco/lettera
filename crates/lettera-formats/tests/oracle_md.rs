//! The Markdown written by the Rust code is the same as the TypeScript writes for generated documents.
//!
//! `tests/dati/oracolo-md.json` has 150 random documents (valid for the schema, with "nasty" text:
//! special characters, whitespace of every kind, tabs, newlines, emoji, HTML) and, for each one,
//! the Markdown that today's app gets from it (`htmlToMarkdown` and `composeMarkdownFile`). The
//! test does not need bun. To regenerate the file and to run the oracle on ten thousand documents:
//! `scripts/oracolo/md.sh` (see `tests/golden/README.md`).

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;

use lettera_formats::markdown::write;
use lettera_model::from_json;
use serde_json::Value;

#[test]
fn markdown_of_generated_documents_matches_typescript() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/dati/oracolo-md.json");
    let entries: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    let entries = entries.as_array().unwrap();
    assert!(
        entries.len() >= 150,
        "the file should have at least 150 documents"
    );

    let mut different = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        let doc = from_json(entry["doc"].as_str().unwrap()).unwrap();
        let frontmatter = entry.get("frontmatter").and_then(Value::as_str);
        let expected = entry["md"].as_str().unwrap();
        match write(&doc, frontmatter) {
            Ok(md) if md == expected => {}
            _ => different.push(i),
        }
    }
    assert!(
        different.is_empty(),
        "documents with Markdown different from the TS one: {different:?}"
    );
}
