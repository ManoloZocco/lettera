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

/// The smallest piece of `text` that still makes the two sides differ, found by removing slices and
/// whole lines for as long as it works. `first_different` receives the candidates of a round, the
/// shortest first, with a label, and gives the index of the first one on which the sides differ.
pub fn reduce_text(
    text: &str,
    label: &str,
    first_different: impl Fn(&[String], &str) -> Result<Option<usize>, String>,
) -> Result<String, String> {
    let mut current: Vec<char> = text.chars().collect();
    for round in 0..80 {
        let mut candidates: Vec<Vec<char>> = Vec::new();
        let mut size = current.len() / 2;
        while size >= 1 {
            for start in (0..current.len()).step_by(size) {
                let end = (start + size).min(current.len());
                candidates.push([&current[..start], &current[end..]].concat());
            }
            size /= 2;
        }
        let lines: Vec<&[char]> = current.split(|&c| c == '\n').collect();
        for i in 0..lines.len() {
            candidates.push([&lines[..i], &lines[i + 1..]].concat().join(&'\n'));
        }
        candidates.sort();
        candidates.dedup();
        candidates.retain(|c| c.len() < current.len());
        candidates.sort_by_key(Vec::len);
        candidates.truncate(4000);
        let texts: Vec<String> = candidates.iter().map(|c| c.iter().collect()).collect();
        if texts.is_empty() {
            break;
        }
        match first_different(&texts, &format!("{label}-r{round}"))? {
            Some(i) => current.clone_from(&candidates[i]),
            None => break,
        }
    }
    Ok(current.iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_reduced_to_the_part_that_makes_the_difference() {
        let reduced = reduce_text("uno\ndue <b> tre\n\nquattro </b> è", "t", |texts, _| {
            Ok(texts.iter().position(|t| t.contains("<b>") && t.contains('è')))
        });
        assert_eq!(reduced.as_deref(), Ok("<b>è"));
        assert_eq!(reduce_text("abc", "t", |_, _| Ok(None)).as_deref(), Ok("abc"));
    }
}
