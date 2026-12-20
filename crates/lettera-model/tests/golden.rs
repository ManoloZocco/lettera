//! Andata e ritorno sul corpus golden: ogni `tests/golden/*/attesi/doc.json` (il JSON che l'app
//! di oggi scrive) deve tornare identico byte per byte, e rispettare lo schema.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use lettera_model::{a_json, da_json, schema, valida, Attrs, Node, NodeType};

fn radice_golden() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

/// Tutti i `doc.json` del corpus, con il nome del documento.
fn doc_json() -> Vec<(String, String)> {
    let mut trovati = Vec::new();
    for voce in fs::read_dir(radice_golden()).unwrap() {
        let cartella = voce.unwrap().path();
        let nome = cartella.file_name().unwrap().to_string_lossy().into_owned();
        // `doc-assestato.json` c'è solo quando la prima transazione dell'editor cambia il
        // documento (il paragrafo finale di TrailingNode): vedi tests/golden/README.md.
        for (file, etichetta) in [
            ("attesi/doc.json", nome.clone()),
            ("attesi/doc-assestato.json", format!("{nome} (assestato)")),
        ] {
            let file = cartella.join(file);
            if file.is_file() {
                trovati.push((etichetta, fs::read_to_string(&file).unwrap()));
            }
        }
    }
    trovati.sort();
    trovati
}

#[test]
fn il_corpus_golden_c_e_tutto() {
    let docs = doc_json();
    assert!(
        docs.len() >= 14,
        "attesi almeno 14 doc.json, trovati {}",
        docs.len()
    );
    assert!(docs.iter().any(|(nome, _)| nome == "romanzo-150k"));
}

#[test]
fn andata_e_ritorno_byte_per_byte_su_ogni_doc_json() {
    let docs = doc_json();
    for (nome, originale) in &docs {
        let albero = da_json(originale).unwrap_or_else(|e| panic!("{nome}: {e}"));
        // doc.json è `JSON.stringify(editor.getJSON(), null, 2) + "\n"`.
        let riscritto = a_json(&albero) + "\n";
        assert!(
            riscritto == *originale,
            "{nome}: il JSON riscritto differisce dall'originale"
        );
    }
    println!("andata e ritorno byte per byte: {} doc.json", docs.len());
}

#[test]
fn ogni_doc_json_rispetta_lo_schema() {
    for (nome, originale) in doc_json() {
        let albero = da_json(&originale).unwrap();
        assert_eq!(albero.kind, NodeType::Doc, "{nome}");
        valida(&albero).unwrap_or_else(|e| panic!("{nome}: {e}"));
    }
}

/// Quanto tempo ci mette il romanzo (1,76 MB): lettura, scrittura, validazione. Il tempo vero
/// è quello di `cargo test --release`; qui lo si stampa soltanto.
#[test]
fn romanzo_tempi() {
    let originale =
        fs::read_to_string(radice_golden().join("romanzo-150k/attesi/doc.json")).unwrap();
    let t0 = Instant::now();
    let albero = da_json(&originale).unwrap();
    let lettura = t0.elapsed();
    let t1 = Instant::now();
    let riscritto = a_json(&albero);
    let scrittura = t1.elapsed();
    let t2 = Instant::now();
    valida(&albero).unwrap();
    let validazione = t2.elapsed();
    assert_eq!(riscritto.len() + 1, originale.len());
    println!(
        "romanzo ({} byte): da_json {lettura:?}, a_json {scrittura:?}, andata e ritorno {:?}, valida {validazione:?}",
        originale.len(),
        lettura + scrittura
    );
}

/// Tutti i nodi di un albero, in ordine.
fn visita<'a>(nodo: &'a Node, fuori: &mut Vec<&'a Node>) {
    fuori.push(nodo);
    for figlio in &nodo.content {
        visita(figlio, fuori);
    }
}

#[test]
fn lo_schema_non_ha_tipi_che_il_corpus_non_conosce_e_viceversa() {
    // Ogni tipo che compare nel corpus è nello schema (lo dice già `valida`); qui si elencano
    // i tipi dello schema che il corpus non usa mai, per non dimenticarli.
    let mut visti = BTreeSet::new();
    for (_, originale) in doc_json() {
        let albero = da_json(&originale).unwrap();
        let mut nodi = Vec::new();
        visita(&albero, &mut nodi);
        visti.extend(nodi.iter().map(|n| n.kind.nome().to_owned()));
    }
    let mancanti: Vec<&str> = schema()
        .nodi()
        .iter()
        .map(|d| d.nome)
        .filter(|n| !visti.contains(*n))
        .collect();
    assert_eq!(
        mancanti,
        ["footnoteRenumber"],
        "nodi dello schema che nessun doc.json usa"
    );
}

fn chiavi(attrs: &Attrs) -> Vec<String> {
    attrs.chiavi().map(str::to_owned).collect()
}

#[test]
fn un_nodo_nuovo_ha_gli_attributi_nell_ordine_di_tiptap() {
    // L'ordine che TipTap scrive, preso a mano dagli attributi del corpus.
    let attesi: [(NodeType, &[&str]); 4] = [
        (NodeType::Heading, &["textAlign", "level"]),
        (
            NodeType::Image,
            &[
                "src",
                "alt",
                "title",
                "width",
                "height",
                "relativeSrc",
                "widthPreset",
                "caption",
                "placeholder",
                "phWidth",
                "phHeight",
            ],
        ),
        (
            NodeType::Table,
            &[
                "padding",
                "lineHeight",
                "borderStyle",
                "borderColor",
                "borderWidth",
                "align",
                "valign",
            ],
        ),
        (
            NodeType::TableCell,
            &["colspan", "rowspan", "colwidth", "align", "backgroundColor"],
        ),
    ];
    // Un nodo vero del corpus, per ciascun tipo: le sue chiavi sono quelle di un nodo nuovo.
    let mut veri: Vec<(NodeType, Vec<String>)> = Vec::new();
    for (_, originale) in doc_json() {
        let albero = da_json(&originale).unwrap();
        let mut nodi = Vec::new();
        visita(&albero, &mut nodi);
        for n in nodi {
            if attesi.iter().any(|(t, _)| *t == n.kind) && !veri.iter().any(|(t, _)| *t == n.kind) {
                veri.push((n.kind.clone(), chiavi(&n.attrs)));
            }
        }
    }
    assert_eq!(
        veri.len(),
        attesi.len(),
        "il corpus ha almeno un nodo per tipo"
    );

    for (tipo, ordine) in attesi {
        let nuovo = Node::nuovo(tipo.clone());
        assert_eq!(
            chiavi(&nuovo.attrs),
            ordine,
            "{}: ordine dello schema",
            tipo.nome()
        );
        let vero = veri
            .iter()
            .find(|(t, _)| *t == tipo)
            .map(|(_, k)| k)
            .unwrap();
        assert_eq!(
            &chiavi(&nuovo.attrs),
            vero,
            "{}: ordine dei nodi veri del corpus",
            tipo.nome()
        );
    }
}
