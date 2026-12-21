//! How a Rust program queries the TS oracle: one vitest process per batch, with the input and
//! the output in two JSON files (`scripts/oracolo/*.run.ts`).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, thread};

use serde_json::Value;

/// The root of the repository.
pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Has `run_batch` work on `entries` in groups of `batch_size`, `at_once` groups at a time, and
/// puts the answers back in order. `run_batch` also gets a different label for each running group.
pub fn in_batches<T: Sync, R: Send>(
    entries: &[T],
    batch_size: usize,
    at_once: usize,
    label: &str,
    run_batch: impl Fn(&[T], &str) -> Result<Vec<R>, String> + Sync,
) -> Result<Vec<R>, String> {
    let run_batch = &run_batch;
    let batches: Vec<&[T]> = entries.chunks(batch_size).collect();
    let mut out = Vec::with_capacity(entries.len());
    for group in batches.chunks(at_once) {
        let results: Vec<Result<Vec<R>, String>> = thread::scope(|s| {
            let running: Vec<_> = group
                .iter()
                .enumerate()
                .map(|(k, batch)| s.spawn(move || run_batch(batch, &format!("{label}-l{k}"))))
                .collect();
            running
                .into_iter()
                .map(|t| t.join().unwrap_or_else(|_| Err("thread panicked".to_owned())))
                .collect()
        });
        for r in results {
            out.extend(r?);
        }
    }
    Ok(out)
}

/// Runs `bun run oracolo:<name>` on a JSON file and returns the array it wrote. The paths go in
/// `ORACOLO_<NAME>_INGRESSO` and `ORACOLO_<NAME>_USCITA`, together with the variables in `extra`.
pub fn ask(name: &str, input_json: &str, extra: &[(&str, &str)], label: &str) -> Result<Vec<Value>, String> {
    let dir = std::env::temp_dir().join(format!("lettera-oracle_{name}-{}-{label}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (input, output) = (dir.join("input.json"), dir.join("output.json"));
    fs::write(&input, input_json).map_err(|e| e.to_string())?;
    let upper = name.to_uppercase();
    let outcome = Command::new("bun")
        .args(["run", &format!("oracolo:{name}")])
        .current_dir(root())
        .env(format!("ORACOLO_{upper}_INGRESSO"), &input)
        .env(format!("ORACOLO_{upper}_USCITA"), &output)
        .envs(extra.iter().copied())
        .output()
        .map_err(|e| format!("cannot launch bun: {e}"))?;
    if !outcome.status.success() {
        return Err(format!(
            "the TS oracle failed:\n{}{}",
            String::from_utf8_lossy(&outcome.stdout),
            String::from_utf8_lossy(&outcome.stderr)
        ));
    }
    let text = fs::read_to_string(&output).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&dir);
    match serde_json::from_str(&text).map_err(|e| e.to_string())? {
        Value::Array(entries) => Ok(entries),
        _ => Err("the TS output is not an array".to_owned()),
    }
}

/// All the `.md` files of a folder and its subfolders, in order: path and text.
pub fn md_in_folder(dir: &Path, out: &mut Vec<(String, String)>) -> Result<(), String> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            md_in_folder(&p, out)?;
        } else if p.extension().is_some_and(|e| e == "md") && p.file_name().is_some_and(|n| n != "README.md") {
            // Read like the app does: the bytes as UTF-8, without hidden replacements.
            let text = String::from_utf8_lossy(&fs::read(&p).map_err(|e| e.to_string())?).into_owned();
            out.push((p.display().to_string(), text));
        }
    }
    Ok(())
}
