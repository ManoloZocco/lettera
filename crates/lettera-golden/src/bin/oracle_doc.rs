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
        Some("link") => check_addresses,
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

/// The addresses and the formulas without dollars in a text, with the positions in UTF-16 units.
fn check_addresses(case: &serde_json::Value) -> Result<usize, String> {
    let text = case["text"].as_str().ok_or("no text")?;
    let units = |end: usize| text[..end].encode_utf16().count();
    let found: Vec<_> = lettera_doc::find_addresses(text)
        .into_iter()
        .map(|a| serde_json::json!([units(a.range.start), units(a.range.end), a.href]))
        .collect();
    let found = serde_json::Value::from(found);
    let latex: Vec<_> =
        lettera_doc::find_bare_latex(text).into_iter().map(|r| serde_json::json!([units(r.start), units(r.end)])).collect();
    let latex = serde_json::Value::from(latex);
    if found == case["found"] && latex == case["latex"] {
        Ok(1)
    } else {
        Err(format!("{text:?}\n rust {found} {latex}\n   ts {} {}", case["found"], case["latex"]))
    }
}

fn usage() -> ExitCode {
    eprintln!("usage: oracle_doc <doc | stato | link> <cases.jsonl>");
    ExitCode::from(2)
}
