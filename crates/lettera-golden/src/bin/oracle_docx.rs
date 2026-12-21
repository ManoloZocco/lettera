//! `oracle_docx`: the oracle of DOCX writing on generated documents (task 8 of Phase 1).
//!
//! It generates documents and export options (`generate_docx`), has the TypeScript write them in one go
//! (`bun run oracolo:docx`, the `buildDocx` of the app), writes them with `lettera_formats::docx::write` and
//! compares the packages: the names of the entries and their order, then every part byte for byte. Before
//! that, only two things are made equal: the identifiers of the hyperlinks (random on one side, counted on
//! the other) are numbered in order of appearance, and the drawings of the TypeScript, which counts them over
//! the whole session, are counted again from the first of the document. A case that both sides refuse counts
//! as equal.
//!
//! ```text
//! cargo run --release -p lettera-golden --bin oracle_docx -- [--seed N]... [--documents N] [--reduce K]
//! ```
//!
//! - `--seed N`: the seed (repeatable); default 1;
//! - `--documents N`: how many documents per seed; default 5000;
//! - `--reduce K`: for the first K differences, looks for the minimal case (more rounds of the TS oracle).
//!
//! Exits with 0 if there are no differences, 1 if there are, 2 if something went wrong.

use std::collections::HashMap;
use std::process::ExitCode;

use lettera_formats::docx::write;
use lettera_golden::generate_docx::case;
use lettera_golden::office_oracle::{self, Entry, Format};
use serde_json::Value;

/// Puts `rId-casuale-N` in place of every identifier of 21 characters, counting them in order of appearance.
fn rename_ids(data: &[u8], names: &mut HashMap<Vec<u8>, usize>) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut rest = data;
    while let Some(at) = rest.windows(3).position(|w| w == b"rId") {
        out.extend_from_slice(&rest[..at]);
        rest = &rest[at..];
        let length = rest[3..].iter().take_while(|&&c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-').count();
        if length == 21 {
            let next = names.len() + 1;
            let n = *names.entry(rest[..24].to_vec()).or_insert(next);
            out.extend_from_slice(format!("rId-casuale-{n}").as_bytes());
            rest = &rest[24..];
        } else {
            out.extend_from_slice(b"rId");
            rest = &rest[3..];
        }
    }
    out.extend_from_slice(rest);
    out
}

/// Takes `taken` from the identifier of every drawing.
fn count_drawings_again(data: Vec<u8>, taken: u64) -> Result<Vec<u8>, String> {
    const TAG: &str = "<wp:docPr id=\"";
    if taken == 0 {
        return Ok(data);
    }
    let text = String::from_utf8(data).map_err(|e| e.to_string())?;
    let mut pieces = text.split(TAG);
    let mut out = pieces.next().unwrap_or_default().to_owned();
    for piece in pieces {
        let (id, rest) = piece.split_once('"').ok_or("a drawing without an identifier")?;
        let id: u64 = id.parse().map_err(|_| "a drawing identifier that is not a number")?;
        out.push_str(&format!("{TAG}{}\"{rest}", id.saturating_sub(taken)));
    }
    Ok(out.into_bytes())
}

/// The entries with the identifiers of the hyperlinks renamed and the drawings counted from 1.
fn comparable(entries: Vec<Entry>, answer: &Value) -> Result<Vec<Entry>, String> {
    let taken = match answer {
        Value::Null => 0,
        answer => answer["docPr"].as_u64().ok_or("the TS gave no drawing identifier")?,
    };
    let mut names = HashMap::new();
    entries
        .into_iter()
        .map(|(name, data)| {
            if name.starts_with("word/media/") {
                return Ok((name, data));
            }
            Ok((name, count_drawings_again(rename_ids(&data, &mut names), taken)?))
        })
        .collect()
}

fn main() -> ExitCode {
    office_oracle::main(&Format {
        name: "docx",
        case,
        write: |doc, options| write(doc, options).map_err(|e| e.to_string()),
        comparable,
    })
}
