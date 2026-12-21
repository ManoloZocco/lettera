//! Come si interroga l'oracolo TS da un programma Rust: un processo vitest per lotto, con
//! l'ingresso e l'uscita in due file JSON (`scripts/oracolo/*.run.ts`).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, thread};

use serde_json::Value;

/// La radice del repository.
pub fn radice() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Fa lavorare `un_lotto` su `voci` a gruppi di `lotto`, `insieme` gruppi alla volta, e rimette le
/// risposte in fila. A `un_lotto` va anche un'etichetta diversa per ogni gruppo in corso.
pub fn a_lotti<T: Sync, R: Send>(
    voci: &[T],
    lotto: usize,
    insieme: usize,
    etichetta: &str,
    un_lotto: impl Fn(&[T], &str) -> Result<Vec<R>, String> + Sync,
) -> Result<Vec<R>, String> {
    let un_lotto = &un_lotto;
    let lotti: Vec<&[T]> = voci.chunks(lotto).collect();
    let mut fuori = Vec::with_capacity(voci.len());
    for gruppo in lotti.chunks(insieme) {
        let risultati: Vec<Result<Vec<R>, String>> = thread::scope(|s| {
            let in_corso: Vec<_> = gruppo
                .iter()
                .enumerate()
                .map(|(k, lotto)| s.spawn(move || un_lotto(lotto, &format!("{etichetta}-l{k}"))))
                .collect();
            in_corso
                .into_iter()
                .map(|t| t.join().unwrap_or_else(|_| Err("thread in panico".to_owned())))
                .collect()
        });
        for r in risultati {
            fuori.extend(r?);
        }
    }
    Ok(fuori)
}

/// Lancia `bun run oracolo:<nome>` su un file JSON e restituisce l'array che ha scritto. I percorsi
/// passano in `ORACOLO_<NOME>_INGRESSO` e `ORACOLO_<NOME>_USCITA`, insieme alle variabili in `altre`.
pub fn chiedi(nome: &str, ingresso_json: &str, altre: &[(&str, &str)], etichetta: &str) -> Result<Vec<Value>, String> {
    let cartella = std::env::temp_dir().join(format!("lettera-oracolo_{nome}-{}-{etichetta}", std::process::id()));
    fs::create_dir_all(&cartella).map_err(|e| e.to_string())?;
    let (ingresso, uscita) = (cartella.join("ingresso.json"), cartella.join("uscita.json"));
    fs::write(&ingresso, ingresso_json).map_err(|e| e.to_string())?;
    let maiuscolo = nome.to_uppercase();
    let esito = Command::new("bun")
        .args(["run", &format!("oracolo:{nome}")])
        .current_dir(radice())
        .env(format!("ORACOLO_{maiuscolo}_INGRESSO"), &ingresso)
        .env(format!("ORACOLO_{maiuscolo}_USCITA"), &uscita)
        .envs(altre.iter().copied())
        .output()
        .map_err(|e| format!("non riesco a lanciare bun: {e}"))?;
    if !esito.status.success() {
        return Err(format!(
            "l'oracolo TS è fallito:\n{}{}",
            String::from_utf8_lossy(&esito.stdout),
            String::from_utf8_lossy(&esito.stderr)
        ));
    }
    let letto = fs::read_to_string(&uscita).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&cartella);
    match serde_json::from_str(&letto).map_err(|e| e.to_string())? {
        Value::Array(voci) => Ok(voci),
        _ => Err("l'uscita TS non è un array".to_owned()),
    }
}

/// Tutti i `.md` di una cartella e delle sue sottocartelle, in ordine: percorso e testo.
pub fn md_di_cartella(cartella: &Path, fuori: &mut Vec<(String, String)>) -> Result<(), String> {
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
