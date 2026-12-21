//! Il Markdown scritto dal Rust è uguale a quello che il TypeScript scrive per documenti generati.
//!
//! `tests/dati/oracolo-md.json` ha 150 documenti casuali (validi per lo schema, con testo
//! «cattivo»: caratteri speciali, spazi di ogni tipo, tabulazioni, a capo, emoji, HTML) e, per
//! ciascuno, il Markdown che l'app di oggi ne ricava (`htmlToMarkdown` e `composeMarkdownFile`).
//! Il test non ha bisogno di bun. Per rifare il file e per lanciare l'oracolo su diecimila
//! documenti: `scripts/oracolo/md.sh` (vedi `tests/golden/README.md`).

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;

use lettera_formats::markdown::scrivi;
use lettera_model::da_json;
use serde_json::Value;

#[test]
fn il_markdown_dei_documenti_generati_e_uguale_a_quello_del_typescript() {
    let percorso = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/dati/oracolo-md.json");
    let voci: Value = serde_json::from_str(&fs::read_to_string(percorso).unwrap()).unwrap();
    let voci = voci.as_array().unwrap();
    assert!(
        voci.len() >= 150,
        "il file dovrebbe avere almeno 150 documenti"
    );

    let mut differenti = Vec::new();
    for (i, voce) in voci.iter().enumerate() {
        let doc = da_json(voce["doc"].as_str().unwrap()).unwrap();
        let frontmatter = voce.get("frontmatter").and_then(Value::as_str);
        let atteso = voce["md"].as_str().unwrap();
        match scrivi(&doc, frontmatter) {
            Ok(md) if md == atteso => {}
            _ => differenti.push(i),
        }
    }
    assert!(
        differenti.is_empty(),
        "documenti con un Markdown diverso da quello del TS: {differenti:?}"
    );
}
