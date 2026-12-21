//! La lettura del Markdown fino all'HTML (`markdown::html_di_marked`, il porting di marked 17.0.6
//! con le estensioni di Lettera) è uguale, byte per byte, a quella dell'app di oggi.
//!
//! I dati sono congelati, così il test non ha bisogno di bun:
//! - `tests/dati/oracolo-leggi.json`: 226 documenti (46 casi scritti a mano, uno per angolo che il
//!   porting imita; il resto dai tre generatori di `lettera-golden`) con l'HTML che dà
//!   `marked.parse` in `src/lib/markdown.ts`;
//! - `tests/dati/oracolo-leggi-golden.json`: l'HTML dei `.md` del corpus `tests/golden/` (per i
//!   file più grandi di 100 KB, il romanzo, solo lunghezza e impronta FNV-1a).
//!
//! Per rifarli e per provare diecimila documenti per seme: `scripts/oracolo/leggi.sh` (vedi
//! `tests/golden/README.md`).

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;

use lettera_formats::markdown::{html_di_marked, ErroreMarked};
use serde_json::Value;

fn radice() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn carica(nome: &str) -> Vec<Value> {
    let percorso = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/dati").join(nome);
    let v: Value = serde_json::from_str(&fs::read_to_string(percorso).unwrap()).unwrap();
    v.as_array().unwrap().clone()
}

/// L'impronta FNV-1a a 64 bit (la stessa di `oracolo_leggi`).
fn fnv1a(byte: &[u8]) -> u64 {
    byte.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

#[test]
fn i_casi_congelati_danno_lo_stesso_html_del_typescript() {
    let voci = carica("oracolo-leggi.json");
    assert!(voci.len() >= 200, "servono almeno 200 casi, ce ne sono {}", voci.len());
    let mut differenti = Vec::new();
    for (i, v) in voci.iter().enumerate() {
        let md = v["md"].as_str().unwrap();
        let atteso = v["html"].as_str().unwrap();
        match html_di_marked(md) {
            Ok(html) if html == atteso => {}
            _ => differenti.push(i),
        }
    }
    assert!(differenti.is_empty(), "casi con un HTML diverso da quello del TS: {differenti:?}");
}

#[test]
fn i_documenti_del_corpus_golden_danno_lo_stesso_html_del_typescript() {
    let voci = carica("oracolo-leggi-golden.json");
    assert!(voci.len() >= 14, "il corpus ha almeno 14 documenti");
    let mut differenti = Vec::new();
    for v in &voci {
        let nome = v["nome"].as_str().unwrap();
        let md = String::from_utf8_lossy(&fs::read(radice().join(nome)).unwrap()).into_owned();
        let html = html_di_marked(&md).unwrap();
        let uguale = match v.get("html").and_then(Value::as_str) {
            Some(atteso) => html == atteso,
            None => {
                html.len() as u64 == v["byte"].as_u64().unwrap()
                    && format!("{:016x}", fnv1a(html.as_bytes())) == v["fnv"].as_str().unwrap()
            }
        };
        if !uguale {
            differenti.push(nome.to_owned());
        }
    }
    assert!(differenti.is_empty(), "documenti con un HTML diverso da quello del TS: {differenti:?}");
}

/// Esegue `f` in un thread con la pila che il tetto di profondità (100 livelli) richiede: circa
/// 4 KB a livello in release, 40 KB in debug. Una ricorsione senza tetto la farebbe saltare.
fn con_pila_misurata<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let pila = if cfg!(debug_assertions) { 16 * 1024 * 1024 } else { 1024 * 1024 };
    std::thread::Builder::new().stack_size(pila).spawn(f).unwrap().join().unwrap()
}

#[test]
fn un_annidamento_troppo_profondo_da_errore_senza_far_saltare_la_pila() {
    // marked, su questi testi, andrebbe in overflow dello stack di JavaScript (o quasi): qui il
    // tetto di profondità li ferma con un errore tipizzato.
    let elenco: String = (0..300).map(|i| format!("{}- a\n", "  ".repeat(i))).collect();
    let casi = [
        ">".repeat(300) + " x",
        "- ".repeat(300) + "x",
        "> - ".repeat(150) + "x",
        elenco,
        "*a ".repeat(300) + &"*".repeat(300),
        "<div>".repeat(300),
        "::: layout-row\n".repeat(300) + &":::\n".repeat(300),
        "> [!note]\n".to_owned() + &"> > [!note]\n".repeat(300),
        "> ".repeat(120) + "x",
    ];
    let mut errori = 0;
    for (i, md) in casi.into_iter().enumerate() {
        let esito = con_pila_misurata(move || html_di_marked(&md).map(|h| h.len()));
        // Ok va bene (un annidamento che non ricorre), un crash no.
        if let Err(e) = esito {
            assert!(matches!(e, ErroreMarked::TroppoAnnidato), "caso {i}: {e}");
            errori += 1;
        }
    }
    assert!(errori >= 5, "i testi molto annidati dovrebbero dare quasi tutti errore, ne ha dati {errori}");
}

#[test]
fn un_annidamento_modesto_non_da_errore() {
    // Il tetto non tocca i documenti veri: 40 citazioni, 40 elenchi, 40 enfasi annidate.
    let citazioni = "> ".repeat(40) + "x";
    let elenchi: String = (0..40).map(|i| format!("{}- a\n", "  ".repeat(i))).collect();
    let enfasi = "*a ".repeat(40) + &"*".repeat(40);
    for md in [citazioni, elenchi, enfasi] {
        con_pila_misurata(move || html_di_marked(&md).unwrap());
    }
}

#[test]
fn i_dati_non_validi_unicode_diventano_il_carattere_di_sostituzione_senza_errori() {
    // Un `&str` non ha mezzi surrogati, ma il porting li produce dentro (tagliando un'emoji a
    // metà): l'uscita è sempre testo valido.
    for md in ["\\😀", "a\\😀b", "😀*a*😀", "[😀](😀)", "`😀`", "<😀>", "http://😀.it"] {
        assert!(html_di_marked(md).is_ok(), "{md:?}");
    }
}

#[test]
fn il_romanzo_si_converte_in_un_tempo_ragionevole() {
    // Il tetto vero (50 ms, in release) lo misura `misura_leggi`; qui basta che un giro non sia
    // quadratico, anche in debug: ampio margine, solo per accorgersene.
    let md = fs::read_to_string(radice().join("tests/golden/romanzo-150k/sorgente.md")).unwrap();
    let inizio = std::time::Instant::now();
    let html = html_di_marked(&md).unwrap();
    assert!(html.len() > md.len() / 2);
    assert!(inizio.elapsed().as_secs() < 20, "troppo lento: {:?}", inizio.elapsed());
}

#[test]
fn il_tempo_cresce_come_il_testo() {
    // Un elenco e un paragrafo molto lunghi, e titoli senza righe vuote in mezzo: finché una regola
    // fallita, o la ricerca della prossima riga vuota, costava quanto il testo che resta, in debug ci
    // volevano minuti (in release fino a 3,5 s; ora circa 30 ms).
    let elenco: String = (0..6000).map(|i| format!("- voce {i} con un po' di testo e *enfasi*\n")).collect();
    let paragrafo: String = (0..3000).map(|i| format!("parola{i} *enfasi{i}* e [link](https://a.it/{i}) ")).collect();
    let titoli: String = (0..6000).map(|i| format!("## Titolo {i}\nTesto {i} con qualche parola.\n")).collect();
    let inizio = std::time::Instant::now();
    assert_eq!(html_di_marked(&titoli).unwrap().matches("<h2>").count(), 6000);
    assert_eq!(html_di_marked(&elenco).unwrap().matches("<li>").count(), 6000);
    assert_eq!(html_di_marked(&paragrafo).unwrap().matches("<a ").count(), 3000);
    assert!(inizio.elapsed().as_secs() < 20, "troppo lento: {:?}", inizio.elapsed());
}

// I casi di `src/lib/markdown.test.ts` (`describe('markdownToHtml')`) che riguardano solo la
// conversione di marked, con gli stessi testi e le stesse asserzioni (`toContain`) sull'HTML di
// `html_di_marked`. La sanificazione (DOMPurify) e l'andata e ritorno con `htmlToMarkdown` sono
// altri passi, e le voci della matrice che li riguardano restano aperte.

fn html(md: &str) -> String {
    html_di_marked(md).unwrap()
}

#[test]
fn vitest_rende_il_markdown_di_base() {
    let h = html("# Title\n\n**Bold** and *italics*.");
    assert!(h.contains("<h1>Title</h1>") && h.contains("<strong>Bold</strong>") && h.contains("<em>italics</em>"));
}

#[test]
fn vitest_le_caselle_diventano_voci_di_task() {
    let h = html("- [x] Fatto\n- [ ] Da fare");
    for s in ["data-type=\"taskList\"", "data-type=\"taskItem\"", "data-checked=\"true\"", "data-checked=\"false\"", "Fatto", "Da fare"] {
        assert!(h.contains(s), "manca {s}");
    }
}

#[test]
fn vitest_le_caselle_in_un_elenco_annidato_restano_al_loro_livello() {
    let h = html("1. Passo\n   - [x] Sotto-task fatto\n   - [ ] Sotto-task da fare");
    assert_eq!(h.matches("data-type=\"taskItem\"").count(), 2);
    assert!(h.contains("data-checked=\"true\"") && h.contains("data-checked=\"false\""));
}

#[test]
fn vitest_i_callout() {
    let h = html("> [!info]\n> This is a callout");
    assert!(h.contains("data-type=\"callout\"") && h.contains("data-callout-type=\"info\"") && h.contains("This is a callout"));
    let h = html("> [!warning] Attenzione\n> Rischio di overflow.");
    for s in ["data-type=\"callout\"", "data-callout-type=\"warning\"", "Attenzione", "Rischio di overflow."] {
        assert!(h.contains(s), "manca {s}");
    }
    assert!(!h.contains("[!warning]"));
    let h = html("> [!info]\n> Testo **grassetto**, *corsivo*, `codice` e $E = mc^2$.");
    for s in ["<strong>grassetto</strong>", "<em>corsivo</em>", "<code>codice</code>", "data-type=\"math-inline\""] {
        assert!(h.contains(s), "manca {s}");
    }
}

#[test]
fn vitest_la_matematica() {
    let h = html("$$\nE = mc^2\n$$");
    assert!(h.contains("data-type=\"math-block\"") && h.contains("E = mc^2"));
}

#[test]
fn vitest_apice_pedice_e_barrato() {
    assert!(html("E = mc^2^").contains("<sup>2</sup>"));
    assert!(html("H~2~O").contains("<sub>2</sub>"));
    let h = html("~~barrato~~");
    assert!(h.contains("<del>barrato</del>") && !h.contains("<sub>"));
}

#[test]
fn vitest_le_note_a_piede_di_pagina() {
    let h = html("Testo[^1].\n\n[^1]: Questa è la nota.");
    assert!(h.contains("data-footnote-content") && !h.contains("<ol>") && !h.contains("<li>"));

    let h = html("Testo di rischio[^rischio].\n\n[^rischio]: Nota di rischio alto.");
    for s in ["data-footnote-ref", "data-footnote-content", "Nota di rischio alto.", "lettera-footnote-ref\">1<", "lettera-footnote-back\">1. <"] {
        assert!(h.contains(s), "manca {s}");
    }
    assert!(!h.contains("[^rischio]") && !h.contains("NaN"));

    let h = html("Testo[^1].\n\n[^1]: Nota con **grassetto**, `codice` e [link](https://example.com).");
    for s in ["<strong>grassetto</strong>", "<code>codice</code>", "<a href=\"https://example.com\">link</a>"] {
        assert!(h.contains(s), "manca {s}");
    }
    assert!(!h.contains("**grassetto**"));

    let h = html("A[^1] e B[^2].\n\n[^1]: Prima nota.\n[^2]: Seconda nota.");
    assert!(h.contains("data-footnote-id=\"fn-loaded-1\"") && h.contains("data-footnote-id=\"fn-loaded-2\""));
    assert!(h.matches("data-footnote-content").count() >= 2);
}

#[test]
fn vitest_l_evidenziatore_con_formattazione_dentro() {
    let h = html("==testo con **grassetto** e *corsivo*==");
    assert!(h.contains("<mark>") && h.contains("<strong>grassetto</strong>") && h.contains("<em>corsivo</em>"));
}

#[test]
fn vitest_le_tabelle() {
    let h = html("| A | B |\n|---|---|\n| 1 | 2 |");
    assert!(h.contains("<table>") && h.contains("<th>") && h.contains("<td>"));
}

#[test]
fn vitest_le_variabili() {
    assert!(html("Ciao {{nome}}, come stai?").contains("<span data-type=\"variable\" data-key=\"nome\"></span>"));
}

#[test]
fn vitest_i_blocchi_di_layout() {
    let h = html("::: layout-row\n::: layout-column {width=\"50%\"}\nLeft\n:::\n::: layout-column {width=\"50%\"}\nRight\n:::\n:::");
    for s in ["data-type=\"layout-row\"", "data-type=\"layout-column\"", "data-width=\"50%\"", "Left", "Right"] {
        assert!(h.contains(s), "manca {s}");
    }
}

#[test]
fn vitest_il_mermaid() {
    let h = html("```mermaid\ngraph TD\n  A --> B\n```");
    assert!(h.contains("data-type=\"mermaid-diagram\"") && h.contains("graph TD"));
}
