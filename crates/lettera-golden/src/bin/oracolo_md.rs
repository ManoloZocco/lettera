//! `oracolo_md`: l'oracolo della scrittura del Markdown su documenti generati (task 4 della Fase 1).
//!
//! Genera documenti casuali validi per lo schema (`genera_md`), li scrive in un file, li fa
//! convertire in un colpo solo dal TypeScript (`bun run oracolo:md`: un solo processo vitest, con le
//! stesse funzioni dell'app), li converte con `lettera_formats::markdown::scrivi` e confronta.
//!
//! ```text
//! cargo run --release -p lettera-golden --bin oracolo_md -- [--seme N]... [--documenti N] [--riduci K] [--fixture FILE]
//! ```
//!
//! - `--seme N`: il seme (ripetibile: si fanno girare più semi di fila); predefinito 1;
//! - `--documenti N`: quanti documenti per seme; predefinito 10000;
//! - `--riduci K`: per le prime K differenze cerca il caso minimo (più giri di oracolo TS);
//! - `--fixture FILE`: invece di confrontare, scrive in FILE i documenti con l'uscita del TS
//!   (il test veloce di `lettera-formats` li legge, senza bun);
//! - `--html`: nelle differenze stampa anche l'HTML da cui parte turndown.
//!
//! Esce con 0 se non ci sono differenze, 1 se ce ne sono, 2 se qualcosa non va.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use lettera_formats::markdown::scrivi;
use lettera_golden::genera_md::documento;
use lettera_model::{a_json, valida, Node};
use serde_json::{json, Value};

type Caso = (Node, Option<String>);

fn radice() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// L'uscita dell'oracolo TS per un documento.
enum Uscita {
    Md { md: String, html: Option<String> },
    Errore(String),
}

/// Quanti documenti per processo vitest. jsdom perde circa mezzo megabyte di memoria per documento
/// (ogni `DOMParser` che turndown crea resta vivo), quindi diecimila documenti in un processo solo
/// non stanno nei 2 GB di V8: si va a lotti, ciascuno nel suo processo, qualche lotto alla volta.
const LOTTO: usize = 2000;
const LOTTI_INSIEME: usize = 3;

/// Fa convertire `casi` al TypeScript, a lotti di [`LOTTO`] documenti.
fn oracolo_ts(casi: &[Caso], con_html: bool, etichetta: &str) -> Result<Vec<Uscita>, String> {
    let lotti: Vec<&[Caso]> = casi.chunks(LOTTO).collect();
    let mut fuori = Vec::with_capacity(casi.len());
    for gruppo in lotti.chunks(LOTTI_INSIEME) {
        let risultati: Vec<Result<Vec<Uscita>, String>> = std::thread::scope(|s| {
            let thread: Vec<_> = gruppo
                .iter()
                .enumerate()
                .map(|(k, lotto)| {
                    s.spawn(move || un_lotto(lotto, con_html, &format!("{etichetta}-l{k}")))
                })
                .collect();
            thread
                .into_iter()
                .map(|t| {
                    t.join()
                        .unwrap_or_else(|_| Err("thread in panico".to_owned()))
                })
                .collect()
        });
        for r in risultati {
            fuori.extend(r?);
        }
    }
    Ok(fuori)
}

/// Un lotto: un processo vitest.
fn un_lotto(casi: &[Caso], con_html: bool, etichetta: &str) -> Result<Vec<Uscita>, String> {
    let cartella = std::env::temp_dir().join(format!(
        "lettera-oracolo_md-{}-{etichetta}",
        std::process::id()
    ));
    fs::create_dir_all(&cartella).map_err(|e| e.to_string())?;
    let ingresso = cartella.join("ingresso.json");
    let uscita = cartella.join("uscita.json");
    let mut testo = String::from("[");
    for (i, (doc, fm)) in casi.iter().enumerate() {
        if i > 0 {
            testo.push(',');
        }
        let doc_json: Value = serde_json::from_str(&a_json(doc)).map_err(|e| e.to_string())?;
        let voce = match fm {
            Some(f) => json!({ "doc": doc_json, "frontmatter": f }),
            None => json!({ "doc": doc_json }),
        };
        testo.push_str(&voce.to_string());
    }
    testo.push(']');
    fs::write(&ingresso, testo).map_err(|e| e.to_string())?;

    let stato = Command::new("bun")
        .args(["run", "oracolo:md"])
        .current_dir(radice())
        .env("ORACOLO_MD_INGRESSO", &ingresso)
        .env("ORACOLO_MD_USCITA", &uscita)
        .env("ORACOLO_MD_HTML", if con_html { "1" } else { "0" })
        .output()
        .map_err(|e| format!("non riesco a lanciare bun: {e}"))?;
    if !stato.status.success() {
        return Err(format!(
            "l'oracolo TS è fallito:\n{}{}",
            String::from_utf8_lossy(&stato.stdout),
            String::from_utf8_lossy(&stato.stderr)
        ));
    }
    let letto: Value =
        serde_json::from_str(&fs::read_to_string(&uscita).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&cartella);
    let voci = letto.as_array().ok_or("l'uscita TS non è un array")?;
    Ok(voci
        .iter()
        .map(|v| match v.get("errore").and_then(Value::as_str) {
            Some(e) => Uscita::Errore(e.to_owned()),
            None => Uscita::Md {
                md: v
                    .get("md")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                html: v.get("html").and_then(Value::as_str).map(str::to_owned),
            },
        })
        .collect())
}

/// Il documento in una riga (le chiavi non nell'ordine di TipTap: serve a leggerlo).
fn compatto(doc: &Node) -> String {
    serde_json::from_str::<Value>(&a_json(doc))
        .map(|v| v.to_string())
        .unwrap_or_default()
}

fn mostra(s: &str) -> String {
    format!("{s:?}")
}

// --- riduzione al caso minimo ---

fn per_ogni_nodo(doc: &Node, percorso: &mut Vec<usize>, f: &mut dyn FnMut(&[usize], &Node)) {
    f(percorso, doc);
    for (i, figlio) in doc.content.iter().enumerate() {
        percorso.push(i);
        per_ogni_nodo(figlio, percorso, f);
        percorso.pop();
    }
}

fn nodo_mut<'a>(doc: &'a mut Node, percorso: &[usize]) -> &'a mut Node {
    let mut n = doc;
    for &i in percorso {
        n = &mut n.content[i];
    }
    n
}

/// Le versioni più semplici di un documento: un figlio in meno, un mark in meno, un testo più
/// corto, un attributo al valore di default, un nodo sostituito dai suoi figli.
fn candidati(doc: &Node) -> Vec<Node> {
    let mut v: Vec<Node> = Vec::new();
    let mut percorsi: Vec<(Vec<usize>, Node)> = Vec::new();
    per_ogni_nodo(doc, &mut Vec::new(), &mut |p, n| {
        percorsi.push((p.to_vec(), n.clone()))
    });
    for (p, n) in &percorsi {
        for (i, figlio) in n.content.iter().enumerate() {
            let mut c = doc.clone();
            nodo_mut(&mut c, p).content.remove(i);
            v.push(c);
            if !figlio.content.is_empty() && figlio.text.is_none() {
                // Il nodo sostituito dai suoi figli.
                let mut c = doc.clone();
                let figli = figlio.content.clone();
                let genitore = nodo_mut(&mut c, p);
                genitore.content.splice(i..=i, figli);
                v.push(c);
            }
        }
        for i in 0..n.marks.len() {
            let mut c = doc.clone();
            nodo_mut(&mut c, p).marks.remove(i);
            v.push(c);
        }
        if let Some(testo) = &n.text {
            let car: Vec<char> = testo.chars().collect();
            let mut prove: Vec<String> = Vec::new();
            if car.len() > 1 {
                prove.push(car[..car.len() / 2].iter().collect());
                prove.push(car[car.len() / 2..].iter().collect());
                prove.push(car[1..].iter().collect());
                prove.push(car[..car.len() - 1].iter().collect());
            }
            prove.push("a".to_owned());
            for nuovo in prove {
                if nuovo != *testo && !nuovo.is_empty() {
                    let mut c = doc.clone();
                    nodo_mut(&mut c, p).text = Some(nuovo);
                    v.push(c);
                }
            }
        }
        let predefiniti = lettera_model::schema()
            .nodo(&n.kind)
            .map(|d| d.attrs_predefiniti());
        if let Some(pre) = predefiniti {
            for (k, val) in n.attrs.iter() {
                if pre.get(k) != Some(val) {
                    if let Some(def) = pre.get(k) {
                        let mut c = doc.clone();
                        nodo_mut(&mut c, p).attrs.insert(k.to_owned(), def.clone());
                        v.push(c);
                    }
                }
            }
        }
    }
    v.retain(|c| valida(c).is_ok());
    v
}

fn dimensione(doc: &Node) -> usize {
    compatto(doc).len()
}

/// Riduce un documento che dà una differenza, finché ogni versione più semplice non la dà più.
fn riduci(mut doc: Node, fm: Option<String>, etichetta: &str) -> Result<Node, String> {
    for giro in 0..60 {
        let mut prove = candidati(&doc);
        prove.sort_by_key(dimensione);
        prove.dedup_by_key(|c| compatto(c));
        if prove.is_empty() {
            break;
        }
        let casi: Vec<Caso> = prove.iter().map(|d| (d.clone(), fm.clone())).collect();
        let ts = oracolo_ts(&casi, false, &format!("{etichetta}-r{giro}"))?;
        let mut trovato = None;
        for (d, u) in prove.iter().zip(&ts) {
            if let Uscita::Md { md, .. } = u {
                if scrivi(d, fm.as_deref()).map_or(true, |r| r != *md) {
                    trovato = Some(d.clone());
                    break;
                }
            }
        }
        match trovato {
            Some(d) => doc = d,
            None => break,
        }
    }
    Ok(doc)
}

fn esegui(args: &[String]) -> Result<bool, String> {
    let mut semi: Vec<u64> = Vec::new();
    let mut documenti = 10_000u64;
    let mut da_ridurre = 0usize;
    let mut fixture: Option<String> = None;
    let mut con_html = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut valore = |nome: &str| it.next().ok_or_else(|| format!("{nome} vuole un valore"));
        match a.as_str() {
            "--seme" => semi.push(valore("--seme")?.parse().map_err(|_| "seme non valido")?),
            "--documenti" => {
                documenti = valore("--documenti")?
                    .parse()
                    .map_err(|_| "numero non valido")?
            }
            "--riduci" => {
                da_ridurre = valore("--riduci")?
                    .parse()
                    .map_err(|_| "numero non valido")?
            }
            "--fixture" => fixture = Some(valore("--fixture")?.clone()),
            "--html" => con_html = true,
            altro => return Err(format!("argomento sconosciuto: {altro}")),
        }
    }
    if semi.is_empty() {
        semi.push(1);
    }

    let mut tutto_uguale = true;
    for seme in semi {
        let casi: Vec<Caso> = (0..documenti).map(|i| documento(seme, i)).collect();
        for (i, (doc, _)) in casi.iter().enumerate() {
            valida(doc).map_err(|e| format!("seme {seme}, documento {i}: il generatore ha prodotto un documento non valido: {e}"))?;
        }
        let inizio = std::time::Instant::now();
        let ts = oracolo_ts(&casi, con_html, &format!("s{seme}"))?;
        let tempo_ts = inizio.elapsed();
        if ts.len() != casi.len() {
            return Err(format!(
                "il TS ha risposto per {} documenti su {}",
                ts.len(),
                casi.len()
            ));
        }

        if let Some(file) = &fixture {
            let mut voci = Vec::new();
            for ((doc, fm), u) in casi.iter().zip(&ts) {
                if let Uscita::Md { md, .. } = u {
                    let mut voce = json!({ "doc": compatto(doc), "md": md });
                    if let Some(f) = fm {
                        voce["frontmatter"] = json!(f);
                    }
                    voci.push(voce);
                }
            }
            fs::write(
                file,
                serde_json::to_string(&Value::Array(voci)).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            println!("scritti {} documenti in {file}", casi.len());
            return Ok(true);
        }

        let mut differenze = Vec::new();
        let mut errori_ts = 0;
        let inizio = std::time::Instant::now();
        let rust: Vec<Result<String, String>> = casi
            .iter()
            .map(|(d, fm)| scrivi(d, fm.as_deref()).map_err(|e| e.to_string()))
            .collect();
        let tempo_rust = inizio.elapsed();
        for (i, (u, r)) in ts.iter().zip(&rust).enumerate() {
            match (u, r) {
                (Uscita::Md { md, .. }, Ok(r)) if md == r => {}
                (Uscita::Errore(_), _) => errori_ts += 1,
                _ => differenze.push(i),
            }
        }
        println!(
            "seme {seme}: {} documenti, {} differenze, {errori_ts} rifiutati dal TS (TS {:.1?}, Rust {:.1?})",
            casi.len(),
            differenze.len(),
            tempo_ts,
            tempo_rust
        );
        if errori_ts > 0 {
            tutto_uguale = false;
            for (i, u) in ts
                .iter()
                .enumerate()
                .filter(|(_, u)| matches!(u, Uscita::Errore(_)))
                .take(3)
            {
                if let Uscita::Errore(e) = u {
                    println!(
                        "  documento {i} non valido per ProseMirror: {e}\n  {}",
                        compatto(&casi[i].0)
                    );
                }
            }
        }
        if !differenze.is_empty() {
            tutto_uguale = false;
        }
        for (k, &i) in
            differenze
                .iter()
                .enumerate()
                .take(if da_ridurre > 0 { da_ridurre } else { 3 })
        {
            let (doc, fm) = &casi[i];
            let (doc, ts_md, html) = if k < da_ridurre {
                let minimo = riduci(doc.clone(), fm.clone(), &format!("s{seme}-d{i}"))?;
                let u = oracolo_ts(
                    &[(minimo.clone(), fm.clone())],
                    true,
                    &format!("s{seme}-m{i}"),
                )?;
                match u.into_iter().next() {
                    Some(Uscita::Md { md, html }) => (minimo, md, html),
                    _ => return Err("il TS non ha risposto sul caso minimo".into()),
                }
            } else {
                let Uscita::Md { md, html } = &ts[i] else {
                    continue;
                };
                (doc.clone(), md.clone(), html.clone())
            };
            println!(
                "--- documento {i}{}",
                if k < da_ridurre { " (ridotto)" } else { "" }
            );
            println!("doc:  {}", compatto(&doc));
            if let Some(f) = fm {
                println!("fm:   {}", mostra(f));
            }
            if let Some(h) = html {
                println!("html: {h}");
            }
            println!("TS:   {}", mostra(&ts_md));
            println!(
                "Rust: {}",
                mostra(&scrivi(&doc, fm.as_deref()).unwrap_or_else(|e| format!("errore: {e}")))
            );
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
