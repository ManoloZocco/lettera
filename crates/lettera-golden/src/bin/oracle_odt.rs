//! `oracle_odt`: the oracle of ODT writing on generated documents (task 7a of Phase 1).
//!
//! It generates documents and export options (`generate_odt`), has the TypeScript write them in one go
//! (`bun run oracolo:odt`, the `buildOdt` of the app), writes them with `lettera_formats::odt::write` and
//! compares the packages: the names of the entries and their order, then every part byte for byte. That is
//! stricter than comparing the normalized packages. A case that both sides refuse counts as equal.
//!
//! ```text
//! cargo run --release -p lettera-golden --bin oracle_odt -- [--seed N]... [--documents N] [--reduce K]
//! ```
//!
//! - `--seed N`: the seed (repeatable); default 1;
//! - `--documents N`: how many documents per seed; default 5000;
//! - `--reduce K`: for the first K differences, looks for the minimal case (more rounds of the TS oracle).
//!
//! Exits with 0 if there are no differences, 1 if there are, 2 if something went wrong.

use std::process::ExitCode;

use lettera_formats::odt::write;
use lettera_golden::generate_odt::case;
use lettera_golden::office_oracle::{self, Format};

fn main() -> ExitCode {
    office_oracle::main(&Format {
        name: "odt",
        case,
        write: |doc, options| write(doc, options).map_err(|e| e.to_string()),
        comparable: |entries, _| Ok(entries),
    })
}
