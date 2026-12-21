//! `misura_md [documento] [giri]`: misura `lettera_formats::markdown::scrivi` sul romanzo (o su un
//! altro documento del corpus golden), in release: `cargo run --release -p lettera-golden --bin misura_md`.
//! Il tempo è solo quello di `scrivi`: il documento è già in memoria. Il tetto del piano è 15 ms di mediana.

use std::path::PathBuf;
use std::time::Instant;

use lettera_formats::markdown::write;
use lettera_model::from_json;

fn main() {
    let nome = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "romanzo-150k".to_owned());
    let giri: usize = std::env::args()
        .nth(2)
        .and_then(|g| g.parse().ok())
        .unwrap_or(50);
    let attesi = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(&nome)
        .join("attesi");
    let json = ["doc-assestato.json", "doc.json"]
        .iter()
        .find_map(|f| std::fs::read_to_string(attesi.join(f)).ok())
        .unwrap_or_else(|| panic!("nessun doc.json in {}", attesi.display()));
    let doc = from_json(&json).unwrap_or_else(|e| panic!("{e}"));
    let atteso = std::fs::read_to_string(attesi.join("documento.md")).unwrap_or_default();

    // Un giro a vuoto, poi i giri misurati.
    let mut md = write(&doc, None).unwrap_or_else(|e| panic!("{e}"));
    let mut tempi: Vec<f64> = Vec::with_capacity(giri);
    for _ in 0..giri {
        let inizio = Instant::now();
        md = write(&doc, None).unwrap_or_else(|e| panic!("{e}"));
        tempi.push(inizio.elapsed().as_secs_f64() * 1000.0);
    }
    tempi.sort_by(f64::total_cmp);
    let mediana = if giri % 2 == 1 {
        tempi[giri / 2]
    } else {
        (tempi[giri / 2 - 1] + tempi[giri / 2]) / 2.0
    };
    println!(
        "{nome}: {} byte di Markdown, {giri} giri: mediana {mediana:.2} ms, minimo {:.2} ms, massimo {:.2} ms (uguale all'atteso: {})",
        md.len(),
        tempi[0],
        tempi[giri - 1],
        md == atteso
    );
}
