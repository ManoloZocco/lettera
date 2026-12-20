//! La normalizzazione Rust dei pacchetti grezzi (`tests/dati/<nome>/documento*-{docx,odt}.zip`,
//! prodotti dall'export TS con `bun run oracolo:zip`) deve dare, file per file e byte per byte,
//! le cartelle `tests/golden/<nome>/attesi/documento*-{docx,odt}/` (`_pacchetto.txt` compreso).

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use lettera_golden::normalizza::normalizza_pacchetto;

fn radice() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Tutti i file sotto `cartella`, con il percorso relativo scritto con `/`.
fn file_della_cartella(cartella: &Path) -> BTreeMap<String, Vec<u8>> {
    fn visita(base: &Path, corrente: &Path, fuori: &mut BTreeMap<String, Vec<u8>>) {
        for voce in fs::read_dir(corrente).unwrap() {
            let percorso = voce.unwrap().path();
            if percorso.is_dir() {
                visita(base, &percorso, fuori);
            } else {
                let relativo = percorso
                    .strip_prefix(base)
                    .unwrap()
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                fuori.insert(relativo, fs::read(&percorso).unwrap());
            }
        }
    }
    let mut fuori = BTreeMap::new();
    visita(cartella, cartella, &mut fuori);
    fuori
}

fn confronta(nome: &str, pacchetto: &str, zip: &Path, attesi: &Path) {
    let voci = normalizza_pacchetto(&fs::read(zip).unwrap())
        .unwrap_or_else(|e| panic!("{nome}/{pacchetto}: {e}"));
    let ottenuti: BTreeMap<String, Vec<u8>> =
        voci.into_iter().map(|v| (v.percorso, v.contenuto)).collect();
    let attesi = file_della_cartella(attesi);

    let in_piu: Vec<_> = ottenuti.keys().filter(|k| !attesi.contains_key(*k)).collect();
    let in_meno: Vec<_> = attesi.keys().filter(|k| !ottenuti.contains_key(*k)).collect();
    assert!(
        in_piu.is_empty() && in_meno.is_empty(),
        "{nome}/{pacchetto}: file diversi. In più: {in_piu:?}; mancanti: {in_meno:?}"
    );
    for (percorso, atteso) in &attesi {
        let ottenuto = &ottenuti[percorso];
        if ottenuto != atteso {
            let a = String::from_utf8_lossy(atteso);
            let o = String::from_utf8_lossy(ottenuto);
            let differenza = a.lines().zip(o.lines()).enumerate().find(|(_, (x, y))| x != y);
            let dettaglio = match differenza {
                Some((i, (x, y))) => format!("riga {}: atteso {x:?}, ottenuto {y:?}", i + 1),
                None => format!("lunghezza: attese {} righe, ottenute {}", a.lines().count(), o.lines().count()),
            };
            panic!("{nome}/{pacchetto}/{percorso}: diverso dagli attesi ({dettaglio})");
        }
    }
}

#[test]
fn la_normalizzazione_rust_riproduce_gli_attesi_su_ogni_pacchetto() {
    let dati = radice().join("tests/dati");
    let golden = radice().join("../../tests/golden");
    let mut provati = 0;
    for cartella in fs::read_dir(&dati).unwrap() {
        let cartella = cartella.unwrap().path();
        let nome = cartella.file_name().unwrap().to_string_lossy().into_owned();
        for zip in fs::read_dir(&cartella).unwrap() {
            let zip = zip.unwrap().path();
            let Some(pacchetto) = zip.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            if zip.extension().is_none_or(|e| e != "zip") {
                continue;
            }
            confronta(&nome, &pacchetto, &zip, &golden.join(&nome).join("attesi").join(&pacchetto));
            provati += 1;
        }
    }
    // 14 documenti x (docx + odt), più i due pacchetti «moderno» di testo-italiano.
    assert_eq!(provati, 14 * 2 + 2, "pacchetti provati");
    println!("normalizzazione Rust: {provati} pacchetti identici agli attesi");
}
