//! `measure_odt [rounds]`: measures `lettera_formats::odt::write` (see `measure_office`), in release:
//! `cargo run --release -p lettera-golden --bin measure_odt`.

use lettera_formats::odt::write;

fn main() {
    lettera_golden::measure_office::run("ODT", |doc, options| write(doc, options).unwrap_or_else(|e| panic!("{e}")));
}
