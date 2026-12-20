//! `confronta <sorgente> <operazione> [--moderno]`: lancia l'oracolo TS (`bun run oracolo:ts`) e
//! la strada Rust per lo stesso documento del corpus, e mostra la prima differenza.
//!
//! `<sorgente>` è un `tests/golden/<nome>/sorgente.*`. Le operazioni sono in
//! `lettera_golden::confronto::OPERAZIONI`. Esce con 0 se coincidono, 1 se differiscono,
//! 2 se qualcosa non va (argomenti, bun, file).
//!
//! Per usarlo: `cargo run -p lettera-golden --bin confronta -- tests/golden/tabelle/sorgente.md json`

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use lettera_golden::confronto::{operazione, prima_differenza, File, Ingresso, OPERAZIONI};

fn radice() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn uso() -> String {
    let nomi: Vec<&str> = OPERAZIONI.iter().map(|o| o.nome).collect();
    format!(
        "uso: confronta <tests/golden/<nome>/sorgente.*> <operazione> [--moderno]\noperazioni: {}",
        nomi.join(", ")
    )
}

/// Tutti i file sotto `cartella`, con il percorso relativo scritto con `/`.
fn leggi_cartella(base: &Path, corrente: &Path, fuori: &mut Vec<File>) -> std::io::Result<()> {
    for voce in fs::read_dir(corrente)? {
        let percorso = voce?.path();
        if percorso.is_dir() {
            leggi_cartella(base, &percorso, fuori)?;
        } else {
            let relativo = percorso
                .strip_prefix(base)
                .map_err(std::io::Error::other)?
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            fuori.push(File {
                percorso: relativo,
                contenuto: fs::read(&percorso)?,
            });
        }
    }
    Ok(())
}

fn esegui(args: &[String]) -> Result<bool, String> {
    let moderno = args.iter().any(|a| a == "--moderno");
    let posizionali: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let [sorgente, nome_operazione] = posizionali.as_slice() else {
        return Err(uso());
    };
    let operazione = operazione(nome_operazione)
        .ok_or_else(|| format!("operazione sconosciuta: {nome_operazione}\n{}", uso()))?;
    let sorgente = fs::canonicalize(sorgente).map_err(|e| format!("{sorgente}: {e}"))?;
    let golden = fs::canonicalize(radice().join("tests/golden")).map_err(|e| e.to_string())?;
    if !sorgente.starts_with(&golden) {
        return Err(format!("il sorgente deve stare in {}", golden.display()));
    }

    let uscita = std::env::temp_dir().join(format!("lettera-oracolo-{}", std::process::id()));
    let _ = fs::remove_dir_all(&uscita);
    let stato = Command::new("bun")
        .args(["run", "oracolo:ts"])
        .current_dir(radice())
        .env("ORACOLO_SORGENTE", &sorgente)
        .env("ORACOLO_OPERAZIONE", operazione.oracolo_ts)
        .env("ORACOLO_USCITA", &uscita)
        .env("ORACOLO_STILE", if moderno { "modern" } else { "classic" })
        .output()
        .map_err(|e| format!("non riesco a lanciare bun: {e}"))?;
    if !stato.status.success() {
        return Err(format!(
            "l'oracolo TS è fallito:\n{}{}",
            String::from_utf8_lossy(&stato.stdout),
            String::from_utf8_lossy(&stato.stderr)
        ));
    }

    let mut uscita_ts = Vec::new();
    leggi_cartella(&uscita, &uscita, &mut uscita_ts).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&uscita);

    let rust = (operazione.rust)(&Ingresso { uscita_ts: &uscita_ts })?;
    match prima_differenza(&rust, &uscita_ts, operazione.prefisso) {
        None => {
            println!("{}: nessuna differenza ({})", operazione.nome, sorgente.display());
            Ok(true)
        }
        Some(differenza) => {
            println!("{}: differenza\n{differenza}", operazione.nome);
            Ok(false)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match esegui(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(messaggio) => {
            eprintln!("{messaggio}");
            ExitCode::from(2)
        }
    }
}
