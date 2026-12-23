//! `oracle_doc`: does again the operations of `scripts/oracolo/doc.sh` with `lettera-doc` and
//! compares the results with those of ProseMirror.
//!
//! Exits with 0 if there are no differences, 1 if there are, 2 if something went wrong.

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let check = match args.next().as_deref() {
        Some("doc") => lettera_golden::doc_oracle::check,
        Some("stato") => lettera_golden::state_oracle::check,
        _ => return usage(),
    };
    let Some(text) = args.next().and_then(|p| std::fs::read_to_string(p).ok()) else {
        return usage();
    };
    let (mut done, mut failed) = (0, 0);
    // How many of the differences to print.
    let shown = args.next().and_then(|n| n.parse().ok()).unwrap_or(5);
    for (i, line) in text.lines().enumerate() {
        let result = serde_json::from_str(line)
            .map_err(|e| e.to_string())
            .and_then(|case| check(&case));
        match result {
            Ok(count) => done += count,
            Err(e) => {
                failed += 1;
                if failed <= shown {
                    let short: String = e.chars().take(20_000).collect();
                    println!("--- case {i}, {short}\n");
                }
            }
        }
    }
    println!("{done} operations, {failed} cases with differences");
    ExitCode::from(u8::from(failed > 0))
}

fn usage() -> ExitCode {
    eprintln!("usage: oracle_doc <doc | stato> <cases.jsonl>");
    ExitCode::from(2)
}
