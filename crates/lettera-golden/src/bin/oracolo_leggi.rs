//! `oracolo_leggi`: l'oracolo della lettura del Markdown fino all'HTML (task 5a della Fase 1).
//!
//! Genera Markdown (`genera_leggi`), lo scrive in un file, lo fa convertire in un colpo solo dal
//! TypeScript (`bun run oracolo:leggi`: `marked.parse` con le estensioni di Lettera), lo converte
//! con `lettera_formats::markdown::html_di_marked` e confronta, byte per byte.
//!
//! ```text
//! cargo run --release -p lettera-golden --bin oracolo_leggi -- [--seme N]... [--documenti N]
//!     [--generatore scrivi|frammenti|righe]... [--cartella DIR]... [--json FILE]...
//!     [--riduci K] [--fixture FILE] [--mostra K]
//! ```
//!
//! - `--seme N`: il seme (ripetibile: si fanno girare più semi di fila); predefinito 1;
//! - `--documenti N`: quanti documenti per seme e per generatore; predefinito 10000;
//! - `--generatore G`: quale generatore (ripetibile): `scrivi` (il Markdown che scrive `scrivi`
//!   sui documenti di `genera_md`), `frammenti` (frammenti di ogni costrutto, annidati e
//!   storpiati), `righe` (righe a caso da un vocabolario), `speciali` (i casi scritti a mano, uno
//!   solo per ogni angolo, senza seme). Predefinito: i primi tre;
//! - `--cartella DIR`: invece di generare, prova ogni `.md` di una cartella (anche nelle
//!   sottocartelle, tranne i `README.md`: per esempio `test/specs` di marked, o `tests/golden`);
//! - `--json FILE`: invece di generare, prova il campo `markdown` di ogni voce di un file JSON di
//!   esempi (come `commonmark.0.31.2.json` e `gfm.0.29.json` di marked);
//! - `--riduci K`: per le prime K differenze cerca il caso minimo (più giri di oracolo TS);
//! - `--mostra K`: quante differenze mostrare per intero; predefinito 3;
//! - `--fixture FILE`: invece di confrontare, scrive in FILE i documenti con l'HTML del TS
//!   (il test veloce di `lettera-formats` li legge, senza bun).
//!
//! Esce con 0 se non ci sono differenze, 1 se ce ne sono, 2 se qualcosa non va.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lettera_formats::markdown::to_unsanitized_html;
use lettera_golden::genera_leggi::{da_frammenti, da_righe, da_scrivi, da_speciali, SPECIALI};
use lettera_golden::oracolo::{a_lotti, chiedi};
use serde_json::{json, Value};

/// L'uscita dell'oracolo TS per un Markdown.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Uscita {
    Html(String),
    Errore(String),
}

/// Quanti Markdown per processo vitest, e quanti processi insieme.
const LOTTO: usize = 5000;
const LOTTI_INSIEME: usize = 2;

fn oracolo_ts(docs: &[String], etichetta: &str) -> Result<Vec<Uscita>, String> {
    a_lotti(docs, LOTTO, LOTTI_INSIEME, etichetta, |lotto, etichetta| {
        let ingresso = serde_json::to_string(lotto).map_err(|e| e.to_string())?;
        let voci = chiedi("leggi", &ingresso, &[], etichetta)?;
        Ok(voci
            .iter()
            .map(|v| match v.get("errore").and_then(Value::as_str) {
                Some(e) => Uscita::Errore(e.to_owned()),
                None => Uscita::Html(v.get("html").and_then(Value::as_str).unwrap_or_default().to_owned()),
            })
            .collect())
    })
}

/// Il confronto fra le due strade. «Uguale» vale anche quando tutte e due vanno in errore.
fn uguali(ts: &Uscita, rust: &Result<String, String>) -> bool {
    match (ts, rust) {
        (Uscita::Html(a), Ok(b)) => a == b,
        (Uscita::Errore(_), Err(_)) => true,
        _ => false,
    }
}

fn rust(md: &str) -> Result<String, String> {
    to_unsanitized_html(md).map_err(|e| e.to_string())
}

/// L'impronta FNV-1a a 64 bit (la stessa nel test di `lettera-formats`).
fn fnv1a(byte: &[u8]) -> u64 {
    byte.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

fn mostra(s: &str) -> String {
    format!("{s:?}")
}

/// Riduce un Markdown che dà una differenza, togliendone pezzi finché ne dà ancora una.
fn riduci(md: &str, etichetta: &str) -> Result<String, String> {
    let mut corrente: Vec<char> = md.chars().collect();
    for giro in 0..80 {
        let mut candidati: Vec<Vec<char>> = Vec::new();
        let mut dimensione = corrente.len() / 2;
        while dimensione >= 1 {
            let mut inizio = 0;
            while inizio < corrente.len() {
                let fine = (inizio + dimensione).min(corrente.len());
                let mut c = corrente[..inizio].to_vec();
                c.extend_from_slice(&corrente[fine..]);
                candidati.push(c);
                inizio += dimensione;
            }
            dimensione /= 2;
        }
        // Anche per righe intere.
        let testo: String = corrente.iter().collect();
        let righe: Vec<&str> = testo.split('\n').collect();
        if righe.len() > 1 {
            for i in 0..righe.len() {
                let mut v = righe.clone();
                v.remove(i);
                candidati.push(v.join("\n").chars().collect());
            }
        }
        candidati.sort();
        candidati.dedup();
        candidati.retain(|c| c.len() < corrente.len());
        candidati.sort_by_key(Vec::len);
        candidati.truncate(4000);
        if candidati.is_empty() {
            break;
        }
        let stringhe: Vec<String> = candidati.iter().map(|c| c.iter().collect()).collect();
        let ts = oracolo_ts(&stringhe, &format!("{etichetta}-r{giro}"))?;
        match stringhe.iter().zip(&ts).find(|(s, u)| !uguali(u, &rust(s))) {
            Some((s, _)) => corrente = s.chars().collect(),
            None => break,
        }
    }
    Ok(corrente.iter().collect())
}

fn md_di_cartella(cartella: &Path, fuori: &mut Vec<(String, String)>) -> Result<(), String> {
    let mut voci: Vec<PathBuf> = fs::read_dir(cartella)
        .map_err(|e| format!("{}: {e}", cartella.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    voci.sort();
    for p in voci {
        if p.is_dir() {
            md_di_cartella(&p, fuori)?;
        } else if p.extension().is_some_and(|e| e == "md") && p.file_name().is_some_and(|n| n != "README.md") {
            // Si legge come l'app: i byte come UTF-8, senza sostituzioni nascoste.
            let testo = String::from_utf8_lossy(&fs::read(&p).map_err(|e| e.to_string())?).into_owned();
            fuori.push((p.display().to_string(), testo));
        }
    }
    Ok(())
}

struct Opzioni {
    semi: Vec<u64>,
    documenti: u64,
    generatori: Vec<String>,
    cartelle: Vec<String>,
    json: Vec<String>,
    da_ridurre: usize,
    da_mostrare: usize,
    fixture: Option<String>,
}

fn leggi_opzioni(args: &[String]) -> Result<Opzioni, String> {
    let mut o = Opzioni {
        semi: Vec::new(),
        documenti: 10_000,
        generatori: Vec::new(),
        cartelle: Vec::new(),
        json: Vec::new(),
        da_ridurre: 0,
        da_mostrare: 3,
        fixture: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut valore = |nome: &str| it.next().cloned().ok_or_else(|| format!("{nome} vuole un valore"));
        match a.as_str() {
            "--seme" => o.semi.push(valore("--seme")?.parse().map_err(|_| "seme non valido")?),
            "--documenti" => o.documenti = valore("--documenti")?.parse().map_err(|_| "numero non valido")?,
            "--generatore" => {
                let g = valore("--generatore")?;
                if !["scrivi", "frammenti", "righe", "speciali"].contains(&g.as_str()) {
                    return Err(format!("generatore sconosciuto: {g}"));
                }
                o.generatori.push(g);
            }
            "--cartella" => o.cartelle.push(valore("--cartella")?),
            "--json" => o.json.push(valore("--json")?),
            "--riduci" => o.da_ridurre = valore("--riduci")?.parse().map_err(|_| "numero non valido")?,
            "--mostra" => o.da_mostrare = valore("--mostra")?.parse().map_err(|_| "numero non valido")?,
            "--fixture" => o.fixture = Some(valore("--fixture")?),
            altro => return Err(format!("argomento sconosciuto: {altro}")),
        }
    }
    if o.semi.is_empty() {
        o.semi.push(1);
    }
    if o.generatori.is_empty() {
        o.generatori = ["scrivi", "frammenti", "righe"].map(str::to_owned).to_vec();
    }
    Ok(o)
}

/// Confronta un insieme di Markdown con il TS; `nomi` dice da dove viene ciascuno. Vero se uguali.
fn confronta(nome: &str, docs: &[String], nomi: &[String], o: &Opzioni, etichetta: &str) -> Result<bool, String> {
    let inizio = std::time::Instant::now();
    let ts = oracolo_ts(docs, etichetta)?;
    let tempo_ts = inizio.elapsed();
    if ts.len() != docs.len() {
        return Err(format!("il TS ha risposto per {} documenti su {}", ts.len(), docs.len()));
    }
    let inizio = std::time::Instant::now();
    let rs: Vec<Result<String, String>> = docs.iter().map(|d| rust(d)).collect();
    let tempo_rust = inizio.elapsed();

    let differenze: Vec<usize> = (0..docs.len()).filter(|&i| !uguali(&ts[i], &rs[i])).collect();
    let errori_ts = ts.iter().filter(|u| matches!(u, Uscita::Errore(_))).count();
    let errori_rust = rs.iter().filter(|r| r.is_err()).count();
    println!(
        "{nome}: {} documenti, {} differenze, errori in tutte e due {} (TS {errori_ts}, Rust {errori_rust}) (TS {tempo_ts:.1?}, Rust {tempo_rust:.1?})",
        docs.len(),
        differenze.len(),
        ts.iter().zip(&rs).filter(|(u, r)| matches!(u, Uscita::Errore(_)) && r.is_err()).count(),
    );
    for (k, &i) in differenze.iter().enumerate().take(o.da_mostrare.max(o.da_ridurre)) {
        let ridotto = k < o.da_ridurre;
        let (md, ts_u, rs_u) = if ridotto {
            let minimo = riduci(&docs[i], &format!("{etichetta}-d{i}"))?;
            let u = oracolo_ts(std::slice::from_ref(&minimo), &format!("{etichetta}-m{i}"))?;
            let r = rust(&minimo);
            (minimo, u.into_iter().next().unwrap_or(Uscita::Errore("nessuna risposta".into())), r)
        } else {
            (docs[i].clone(), ts[i].clone(), rs[i].clone())
        };
        println!("--- {} ({}){}", i, nomi.get(i).map_or("", String::as_str), if ridotto { " ridotto" } else { "" });
        println!("md:   {}", mostra(&md));
        match &ts_u {
            Uscita::Html(h) => println!("TS:   {}", mostra(h)),
            Uscita::Errore(e) => println!("TS:   errore: {e}"),
        }
        match &rs_u {
            Ok(h) => println!("Rust: {}", mostra(h)),
            Err(e) => println!("Rust: errore: {e}"),
        }
    }
    Ok(differenze.is_empty())
}

fn esegui(args: &[String]) -> Result<bool, String> {
    let o = leggi_opzioni(args)?;
    let mut tutto_uguale = true;

    if !o.cartelle.is_empty() || !o.json.is_empty() {
        let mut voci: Vec<(String, String)> = Vec::new();
        for c in &o.cartelle {
            md_di_cartella(Path::new(c), &mut voci)?;
        }
        for f in &o.json {
            let letto: Value = serde_json::from_str(&fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?).map_err(|e| e.to_string())?;
            for (i, v) in letto.as_array().ok_or("il JSON non è un array")?.iter().enumerate() {
                if let Some(md) = v.get("markdown").and_then(Value::as_str) {
                    voci.push((format!("{f}#{i}"), md.to_owned()));
                }
            }
        }
        let (nomi, docs): (Vec<String>, Vec<String>) = voci.into_iter().unzip();
        if let Some(file) = &o.fixture {
            // I file grandi (il romanzo) non si congelano interi: lunghezza e impronta FNV-1a.
            let ts = oracolo_ts(&docs, "fixture-file")?;
            let mut voci = Vec::new();
            for (nome, u) in nomi.iter().zip(&ts) {
                let Uscita::Html(html) = u else { return Err(format!("{nome}: errore del TS")) };
                let nome = nome.strip_prefix("./").unwrap_or(nome);
                voci.push(if html.len() > 100_000 {
                    json!({ "nome": nome, "byte": html.len(), "fnv": format!("{:016x}", fnv1a(html.as_bytes())) })
                } else {
                    json!({ "nome": nome, "html": html })
                });
            }
            fs::write(file, serde_json::to_string(&voci).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            println!("nel file {file} ci sono {} documenti", voci.len());
            return Ok(true);
        }
        return confronta("file", &docs, &nomi, &o, "file");
    }

    for seme in &o.semi {
        for g in &o.generatori {
            let docs: Vec<String> = (0..o.documenti)
                .map(|i| match g.as_str() {
                    "scrivi" => da_scrivi(*seme, i),
                    "frammenti" => da_frammenti(*seme, i),
                    "speciali" => da_speciali(i),
                    _ => da_righe(*seme, i),
                })
                .take(if g == "speciali" { SPECIALI.len() } else { usize::MAX })
                .collect();
            if let Some(file) = &o.fixture {
                let ts = oracolo_ts(&docs, &format!("s{seme}{g}"))?;
                let voci: Vec<Value> = docs
                    .iter()
                    .zip(&ts)
                    .filter_map(|(md, u)| match u {
                        Uscita::Html(h) => Some(json!({ "md": md, "html": h })),
                        Uscita::Errore(_) => None,
                    })
                    .collect();
                let esistenti: Vec<Value> = fs::read_to_string(file)
                    .ok()
                    .and_then(|t| serde_json::from_str(&t).ok())
                    .unwrap_or_default();
                let tutte: Vec<Value> = if g == &o.generatori[0] && seme == &o.semi[0] { voci } else { [esistenti, voci].concat() };
                fs::write(file, serde_json::to_string(&tutte).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
                println!("seme {seme} {g}: nel file {file} ci sono ora {} documenti", tutte.len());
                continue;
            }
            let nomi: Vec<String> = (0..docs.len()).map(|i| format!("{g} {seme}/{i}")).collect();
            if !confronta(&format!("seme {seme} {g}"), &docs, &nomi, &o, &format!("s{seme}{g}"))? {
                tutto_uguale = false;
            }
        }
    }
    Ok(tutto_uguale)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match esegui(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(m) => {
            eprintln!("{m}");
            ExitCode::from(2)
        }
    }
}
