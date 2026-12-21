//! `measure_docx [rounds]`: measures `lettera_formats::docx::write` (see `measure_office`), in release:
//! `cargo run --release -p lettera-golden --bin measure_docx`.

use lettera_formats::docx::write;

fn main() {
    lettera_golden::measure_office::run("DOCX", |doc, options| write(doc, options).unwrap_or_else(|e| panic!("{e}")));
}
