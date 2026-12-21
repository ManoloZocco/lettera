//! The Markdown written by the Rust code is identical, byte for byte, to `attesi/documento.md` of
//! every document in the golden corpus (`tests/golden/`), defects included.
//!
//! The input is the one `documento.md` comes from in `scripts/golden/congela.ts`: the editor
//! after the first transaction, that is `attesi/doc-assestato.json` if it exists (the freeze
//! script writes it only when it differs from `doc.json`), otherwise `attesi/doc.json`. The
//! frontmatter is the one that `extractFrontmatter` (`src/lib/markdown.ts`) sets aside when
//! opening a `sorgente.md`.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

use lettera_formats::markdown::write;
use lettera_model::from_json;

fn golden() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

/// `extractFrontmatter`: `^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$`, the YAML with the `---`.
fn frontmatter(text: &str) -> Option<String> {
    let after_opening = text
        .strip_prefix("---\r\n")
        .or_else(|| text.strip_prefix("---\n"))?;
    let end = after_opening.find("\n---")?;
    let yaml = &after_opening[..end];
    let yaml = yaml.strip_suffix('\r').unwrap_or(yaml);
    Some(format!("---\n{yaml}\n---"))
}

fn documents() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(golden())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("attesi/documento.md").is_file())
        .collect();
    v.sort();
    v
}

fn input(dir: &Path) -> String {
    let expected_dir = dir.join("attesi");
    let settled = expected_dir.join("doc-assestato.json");
    fs::read_to_string(if settled.is_file() {
        settled
    } else {
        expected_dir.join("doc.json")
    })
    .unwrap()
}

#[test]
fn markdown_matches_the_expected_output_on_the_whole_golden_corpus() {
    let dirs = documents();
    assert!(dirs.len() >= 14, "the corpus has {} documents", dirs.len());
    for dir in dirs {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let doc = from_json(&input(&dir)).unwrap();
        let source = dir.join("sorgente.md");
        let fm = if source.is_file() {
            frontmatter(&fs::read_to_string(source).unwrap())
        } else {
            None
        };
        let written = write(&doc, fm.as_deref()).unwrap();
        let expected = fs::read_to_string(dir.join("attesi/documento.md")).unwrap();
        if written != expected {
            let line = written
                .lines()
                .zip(expected.lines())
                .position(|(a, b)| a != b);
            panic!(
                "{name}: differs (Rust {} bytes, expected {}), first differing line {:?}:\n  Rust:     {:?}\n  expected: {:?}",
                written.len(),
                expected.len(),
                line.map(|r| r + 1),
                line.and_then(|r| written.lines().nth(r)),
                line.and_then(|r| expected.lines().nth(r)),
            );
        }
    }
}
