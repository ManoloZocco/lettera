//! `misura_leggi [documento] [giri]`: misura `lettera_formats::markdown::html_di_marked` sul romanzo
//! (o su un altro `sorgente.md` del corpus golden), in release:
//! `cargo run --release -p lettera-golden --bin misura_leggi`.
//!
//! Il primo giro, a freddo, compila anche le espressioni regolari (una volta per processo); poi
//! i giri misurati. Il tetto del piano per il task 5a è 50 ms di mediana sul romanzo.

use std::path::PathBuf;
use std::time::Instant;

use lettera_formats::markdown::to_unsanitized_html;

fn main() {
    let nome = std::env::args().nth(1).unwrap_or_else(|| "romanzo-150k".to_owned());
    let giri: usize = std::env::args().nth(2).and_then(|g| g.parse().ok()).unwrap_or(30);
    let percorso = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(&nome)
        .join("sorgente.md");
    let md = std::fs::read_to_string(&percorso).unwrap_or_else(|e| panic!("{}: {e}", percorso.display()));

    let inizio = Instant::now();
    let html = to_unsanitized_html(&md).unwrap_or_else(|e| panic!("{e}"));
    let freddo = inizio.elapsed().as_secs_f64() * 1000.0;

    let mut tempi: Vec<f64> = Vec::with_capacity(giri);
    for _ in 0..giri {
        let inizio = Instant::now();
        let h = to_unsanitized_html(&md).unwrap_or_else(|e| panic!("{e}"));
        tempi.push(inizio.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(h.len(), html.len());
    }
    tempi.sort_by(f64::total_cmp);
    let mediana = if giri % 2 == 1 { tempi[giri / 2] } else { (tempi[giri / 2 - 1] + tempi[giri / 2]) / 2.0 };
    println!(
        "{nome}: {} byte di Markdown, {} di HTML, primo giro a freddo {freddo:.1} ms, {giri} giri: mediana {mediana:.1} ms, minimo {:.1} ms, massimo {:.1} ms",
        md.len(),
        html.len(),
        tempi[0],
        tempi[giri - 1],
    );
}
