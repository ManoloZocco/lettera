//! `compare <source> <operation> [--modern]`: runs the TS oracle (`bun run oracolo:ts`) and the
//! Rust side for the same document of the corpus, and shows the first difference.
//!
//! `<source>` is a `tests/golden/<name>/sorgente.*`. The operations are in
//! `lettera_golden::compare::OPERATIONS`. It exits with 0 if they coincide, 1 if they differ,
//! 2 if something is wrong (arguments, bun, files).
//!
//! To use it: `cargo run -p lettera-golden --bin compare -- tests/golden/tabelle/sorgente.md json`

use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

use lettera_golden::compare::{first_difference, operation, File, Input, OPERATIONS};
use lettera_golden::oracle::root;

fn usage() -> String {
    let names: Vec<&str> = OPERATIONS.iter().map(|o| o.name).collect();
    format!(
        "usage: compare <tests/golden/<name>/sorgente.*> <operation> [--modern]\noperations: {}",
        names.join(", ")
    )
}

/// All the files under the folder, with the relative path written with `/`.
fn read_folder(base: &Path, current: &Path, out: &mut Vec<File>) -> std::io::Result<()> {
    for entry in fs::read_dir(current)? {
        let path = entry?.path();
        if path.is_dir() {
            read_folder(base, &path, out)?;
        } else {
            let relative = path
                .strip_prefix(base)
                .map_err(std::io::Error::other)?
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            out.push(File {
                path: relative,
                content: fs::read(&path)?,
            });
        }
    }
    Ok(())
}

fn execute(args: &[String]) -> Result<bool, String> {
    let modern = args.iter().any(|a| a == "--modern");
    let positional: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let [source, operation_name] = positional.as_slice() else {
        return Err(usage());
    };
    let operation = operation(operation_name)
        .ok_or_else(|| format!("unknown operation: {operation_name}\n{}", usage()))?;
    let source = fs::canonicalize(source).map_err(|e| format!("{source}: {e}"))?;
    let golden = fs::canonicalize(root().join("tests/golden")).map_err(|e| e.to_string())?;
    if !source.starts_with(&golden) {
        return Err(format!("the source must be inside {}", golden.display()));
    }

    let output = std::env::temp_dir().join(format!("lettera-oracle-{}", std::process::id()));
    let _ = fs::remove_dir_all(&output);
    let outcome = Command::new("bun")
        .args(["run", "oracolo:ts"])
        .current_dir(root())
        .env("ORACOLO_SORGENTE", &source)
        .env("ORACOLO_OPERAZIONE", operation.ts_oracle)
        .env("ORACOLO_USCITA", &output)
        .env("ORACOLO_STILE", if modern { "modern" } else { "classic" })
        .output()
        .map_err(|e| format!("cannot launch bun: {e}"))?;
    if !outcome.status.success() {
        return Err(format!(
            "the TS oracle failed:\n{}{}",
            String::from_utf8_lossy(&outcome.stdout),
            String::from_utf8_lossy(&outcome.stderr)
        ));
    }

    let mut ts_output = Vec::new();
    read_folder(&output, &output, &mut ts_output).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&output);

    let rust = (operation.rust)(&Input { ts_output: &ts_output })?;
    match first_difference(&rust, &ts_output, operation.prefix) {
        None => {
            println!("{}: no difference ({})", operation.name, source.display());
            Ok(true)
        }
        Some(difference) => {
            println!("{}: difference\n{difference}", operation.name);
            Ok(false)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match execute(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}
