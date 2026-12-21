//! Il confronto fra la strada Rust e l'oracolo TypeScript.
//!
//! Il punto di estensione è [`OPERAZIONI`]: un elenco di operazioni. Ogni operazione dice quale
//! operazione dell'oracolo TS lanciare (`scripts/oracolo/oracolo.ts`), quale funzione Rust
//! produce lo stesso risultato a partire da quell'uscita, e quali file dell'uscita TS si
//! confrontano (per prefisso del percorso). Quando arriva una strada Rust per un formato
//! (task 4-9 della Fase 1) si aggiunge una riga qui, senza toccare il resto.

use lettera_formats::markdown::write;
use lettera_model::{from_json, to_json};

use crate::normalizza::normalizza_pacchetto;

/// Un file dell'uscita, TS o Rust: percorso relativo con `/` e contenuto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub percorso: String,
    pub contenuto: Vec<u8>,
}

/// Cosa riceve la strada Rust: l'uscita dell'oracolo TS (anche il pacchetto grezzo, per le
/// operazioni che partono da quello).
pub struct Ingresso<'a> {
    pub uscita_ts: &'a [File],
}

impl Ingresso<'_> {
    fn file(&self, percorso: &str) -> Result<&File, String> {
        self.uscita_ts
            .iter()
            .find(|f| f.percorso == percorso)
            .ok_or_else(|| format!("l'oracolo TS non ha prodotto {percorso}"))
    }
}

pub struct Operazione {
    /// Il nome da riga di comando.
    pub nome: &'static str,
    /// L'operazione dell'oracolo TS da lanciare (`OPERAZIONI` in `scripts/oracolo/oracolo.ts`).
    pub oracolo_ts: &'static str,
    /// Si confrontano i file dell'uscita TS il cui percorso comincia così.
    pub prefisso: &'static str,
    /// La strada Rust: restituisce i file con gli stessi percorsi dell'uscita TS.
    pub rust: fn(&Ingresso) -> Result<Vec<File>, String>,
}

/// Le operazioni che oggi hanno una strada Rust.
pub const OPERAZIONI: &[Operazione] = &[
    Operazione {
        nome: "json",
        oracolo_ts: "apri",
        // `doc.json` e, se c'è, `doc-assestato.json`
        prefisso: "doc",
        rust: json,
    },
    Operazione {
        nome: "scrivi-md",
        oracolo_ts: "salva-md",
        prefisso: "documento.md",
        rust: scrivi_md,
    },
    Operazione {
        nome: "normalizza-docx",
        oracolo_ts: "esporta-docx",
        prefisso: "normalizzato/",
        rust: normalizza,
    },
    Operazione {
        nome: "normalizza-odt",
        oracolo_ts: "esporta-odt",
        prefisso: "normalizzato/",
        rust: normalizza,
    },
];

pub fn operazione(nome: &str) -> Option<&'static Operazione> {
    OPERAZIONI.iter().find(|o| o.nome == nome)
}

/// Andata e ritorno con `lettera-model` sul `doc.json` dell'oracolo, e sul
/// `doc-assestato.json` quando l'oracolo lo produce.
fn json(ingresso: &Ingresso) -> Result<Vec<File>, String> {
    let mut uscita = vec![andata_e_ritorno(ingresso.file("doc.json")?)?];
    if let Ok(assestato) = ingresso.file("doc-assestato.json") {
        uscita.push(andata_e_ritorno(assestato)?);
    }
    Ok(uscita)
}

fn andata_e_ritorno(originale: &File) -> Result<File, String> {
    let testo = std::str::from_utf8(&originale.contenuto).map_err(|e| e.to_string())?;
    let albero = from_json(testo).map_err(|e| e.to_string())?;
    Ok(File {
        percorso: originale.percorso.clone(),
        contenuto: (to_json(&albero) + "\n").into_bytes(),
    })
}

/// Scrive in Rust il Markdown dal JSON dell'editor assestato (`ingresso.json`) e dal frontmatter.
fn scrivi_md(ingresso: &Ingresso) -> Result<Vec<File>, String> {
    let json = ingresso.file("ingresso.json")?;
    let testo = std::str::from_utf8(&json.contenuto).map_err(|e| e.to_string())?;
    let albero = from_json(testo).map_err(|e| e.to_string())?;
    let frontmatter = match ingresso.file("frontmatter.txt") {
        Ok(f) => Some(String::from_utf8(f.contenuto.clone()).map_err(|e| e.to_string())?),
        Err(_) => None,
    };
    let md = write(&albero, frontmatter.as_deref()).map_err(|e| e.to_string())?;
    Ok(vec![File {
        percorso: "documento.md".to_owned(),
        contenuto: md.into_bytes(),
    }])
}

/// Normalizza in Rust il pacchetto grezzo (`documento.zip`) dell'oracolo.
fn normalizza(ingresso: &Ingresso) -> Result<Vec<File>, String> {
    let zip = ingresso.file("documento.zip")?;
    let voci = normalizza_pacchetto(&zip.contenuto).map_err(|e| e.to_string())?;
    Ok(voci
        .into_iter()
        .map(|v| File {
            percorso: format!("normalizzato/{}", v.percorso),
            contenuto: v.contenuto,
        })
        .collect())
}

/// La prima differenza fra due uscite, limitata ai file con il `prefisso`: un file che manca da
/// una parte, o la prima riga diversa di un file (con il percorso). `None` se coincidono.
pub fn prima_differenza(rust: &[File], ts: &[File], prefisso: &str) -> Option<String> {
    let scelti = |fs: &'_ [File]| -> Vec<File> {
        let mut v: Vec<File> = fs
            .iter()
            .filter(|f| f.percorso.starts_with(prefisso))
            .cloned()
            .collect();
        v.sort_by(|a, b| a.percorso.cmp(&b.percorso));
        v
    };
    let (rust, ts) = (scelti(rust), scelti(ts));
    for f in &ts {
        if !rust.iter().any(|r| r.percorso == f.percorso) {
            return Some(format!("{}: c'è nell'oracolo TS, manca in Rust", f.percorso));
        }
    }
    for r in &rust {
        let Some(t) = ts.iter().find(|t| t.percorso == r.percorso) else {
            return Some(format!("{}: c'è in Rust, manca nell'oracolo TS", r.percorso));
        };
        if r.contenuto != t.contenuto {
            return Some(differenza_file(&r.percorso, &r.contenuto, &t.contenuto));
        }
    }
    None
}

fn differenza_file(percorso: &str, rust: &[u8], ts: &[u8]) -> String {
    let (Ok(r), Ok(t)) = (std::str::from_utf8(rust), std::str::from_utf8(ts)) else {
        let primo = rust.iter().zip(ts).position(|(a, b)| a != b);
        return match primo {
            Some(i) => format!("{percorso}: byte diverso alla posizione {i}"),
            None => format!("{percorso}: lunghezze diverse ({} contro {} byte)", rust.len(), ts.len()),
        };
    };
    let (mut ri, mut ti) = (r.lines(), t.lines());
    let mut riga = 1;
    loop {
        match (ri.next(), ti.next()) {
            (Some(a), Some(b)) if a == b => riga += 1,
            (None, None) => return format!("{percorso}: stesse righe, ma il fine file è diverso"),
            (a, b) => {
                return format!(
                    "{percorso}, riga {riga}:\n  Rust: {}\n  TS:   {}",
                    a.unwrap_or("(finito)"),
                    b.unwrap_or("(finito)")
                )
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod prove {
    use super::*;

    fn f(percorso: &str, testo: &str) -> File {
        File {
            percorso: percorso.to_owned(),
            contenuto: testo.as_bytes().to_vec(),
        }
    }

    #[test]
    fn uguali_non_hanno_differenze() {
        let a = [f("normalizzato/a.xml", "x\ny\n")];
        assert_eq!(prima_differenza(&a, &a, "normalizzato/"), None);
    }

    #[test]
    fn mostra_la_prima_riga_diversa_con_il_percorso() {
        let rust = [f("normalizzato/a.xml", "x\ny\nz\n")];
        let ts = [f("normalizzato/a.xml", "x\nQ\nz\n")];
        let d = prima_differenza(&rust, &ts, "normalizzato/").unwrap();
        assert!(d.starts_with("normalizzato/a.xml, riga 2"), "{d}");
    }

    #[test]
    fn segnala_i_file_mancanti_e_ignora_i_file_fuori_prefisso() {
        let rust = [f("normalizzato/a.xml", "x\n")];
        let ts = [f("normalizzato/a.xml", "x\n"), f("normalizzato/b.xml", "y\n"), f("documento.zip", "zip")];
        let d = prima_differenza(&rust, &ts, "normalizzato/").unwrap();
        assert!(d.contains("b.xml") && d.contains("manca in Rust"), "{d}");
        assert_eq!(prima_differenza(&rust, &ts[..1], "normalizzato/"), None);
    }

    #[test]
    fn le_operazioni_hanno_nomi_unici() {
        for (i, a) in OPERAZIONI.iter().enumerate() {
            assert!(OPERAZIONI[i + 1..].iter().all(|b| b.nome != a.nome));
        }
        assert!(operazione("json").is_some() && operazione("nessuna").is_none());
    }
}
