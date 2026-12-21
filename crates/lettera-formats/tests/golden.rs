//! Il Markdown scritto dal Rust è uguale, byte per byte, a `attesi/documento.md` di ogni documento
//! del corpus golden (`tests/golden/`), difetti compresi.
//!
//! L'ingresso è quello da cui nasce `documento.md` in `scripts/golden/congela.ts`: l'editor
//! dopo la prima transazione, cioè `attesi/doc-assestato.json` se esiste (il congela lo scrive solo
//! quando differisce da `doc.json`), altrimenti `attesi/doc.json`. Il frontmatter è quello che
//! `extractFrontmatter` (`src/lib/markdown.ts`) mette da parte all'apertura di un `sorgente.md`.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

use lettera_formats::markdown::scrivi;
use lettera_model::da_json;

fn golden() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

/// `extractFrontmatter`: `^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$`, il YAML con i `---`.
fn frontmatter(testo: &str) -> Option<String> {
    let dopo_apertura = testo
        .strip_prefix("---\r\n")
        .or_else(|| testo.strip_prefix("---\n"))?;
    let fine = dopo_apertura.find("\n---")?;
    let yaml = &dopo_apertura[..fine];
    let yaml = yaml.strip_suffix('\r').unwrap_or(yaml);
    Some(format!("---\n{yaml}\n---"))
}

fn documenti() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(golden())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("attesi/documento.md").is_file())
        .collect();
    v.sort();
    v
}

fn ingresso(cartella: &Path) -> String {
    let attesi = cartella.join("attesi");
    let assestato = attesi.join("doc-assestato.json");
    fs::read_to_string(if assestato.is_file() {
        assestato
    } else {
        attesi.join("doc.json")
    })
    .unwrap()
}

#[test]
fn il_markdown_e_uguale_a_quello_atteso_su_tutto_il_golden() {
    let cartelle = documenti();
    assert!(
        cartelle.len() >= 14,
        "il corpus ha {} documenti",
        cartelle.len()
    );
    for cartella in cartelle {
        let nome = cartella.file_name().unwrap().to_string_lossy().into_owned();
        let doc = da_json(&ingresso(&cartella)).unwrap();
        let sorgente = cartella.join("sorgente.md");
        let fm = if sorgente.is_file() {
            frontmatter(&fs::read_to_string(sorgente).unwrap())
        } else {
            None
        };
        let scritto = scrivi(&doc, fm.as_deref()).unwrap();
        let atteso = fs::read_to_string(cartella.join("attesi/documento.md")).unwrap();
        if scritto != atteso {
            let riga = scritto
                .lines()
                .zip(atteso.lines())
                .position(|(a, b)| a != b);
            panic!(
                "{nome}: diverso (Rust {} byte, atteso {}), prima riga diversa {:?}:\n  Rust:   {:?}\n  atteso: {:?}",
                scritto.len(),
                atteso.len(),
                riga.map(|r| r + 1),
                riga.and_then(|r| scritto.lines().nth(r)),
                riga.and_then(|r| atteso.lines().nth(r)),
            );
        }
    }
}
