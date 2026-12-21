//! `measure_md [document] [rounds]`: measures `lettera_formats::markdown::write` on the novel (or
//! on another document of the golden corpus), in release:
//! `cargo run --release -p lettera-golden --bin measure_md`.
//! The time is only that of `write`: the document is already in memory. The plan's ceiling is a
//! 15 ms median.

use std::path::PathBuf;
use std::time::Instant;

use lettera_formats::markdown::write;
use lettera_model::from_json;

fn main() {
    let name = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "romanzo-150k".to_owned());
    let rounds: usize = std::env::args()
        .nth(2)
        .and_then(|g| g.parse().ok())
        .unwrap_or(50);
    let expected_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(&name)
        .join("attesi");
    let json = ["doc-assestato.json", "doc.json"]
        .iter()
        .find_map(|f| std::fs::read_to_string(expected_dir.join(f)).ok())
        .unwrap_or_else(|| panic!("no doc.json in {}", expected_dir.display()));
    let doc = from_json(&json).unwrap_or_else(|e| panic!("{e}"));
    let expected = std::fs::read_to_string(expected_dir.join("documento.md")).unwrap_or_default();

    // One warm-up round, then the measured rounds.
    let mut md = write(&doc, None).unwrap_or_else(|e| panic!("{e}"));
    let mut times: Vec<f64> = Vec::with_capacity(rounds);
    for _ in 0..rounds {
        let start = Instant::now();
        md = write(&doc, None).unwrap_or_else(|e| panic!("{e}"));
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);
    let median = if rounds % 2 == 1 {
        times[rounds / 2]
    } else {
        (times[rounds / 2 - 1] + times[rounds / 2]) / 2.0
    };
    println!(
        "{name}: {} bytes of Markdown, {rounds} rounds: median {median:.2} ms, min {:.2} ms, max {:.2} ms (equal to expected: {})",
        md.len(),
        times[0],
        times[rounds - 1],
        md == expected
    );
}
