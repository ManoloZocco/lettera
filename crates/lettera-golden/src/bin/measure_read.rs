//! `measure_read [document] [rounds]`: measures `lettera_formats::markdown::to_unsanitized_html`
//! on the novel (or on another `sorgente.md` of the golden corpus), in release:
//! `cargo run --release -p lettera-golden --bin measure_read`.
//!
//! The first round, cold, also compiles the regular expressions (once per process); then the
//! measured rounds. The plan's ceiling for task 5a is a 50 ms median on the novel.

use std::path::PathBuf;
use std::time::Instant;

use lettera_formats::markdown::to_unsanitized_html;

fn main() {
    let name = std::env::args().nth(1).unwrap_or_else(|| "romanzo-150k".to_owned());
    let rounds: usize = std::env::args().nth(2).and_then(|g| g.parse().ok()).unwrap_or(30);
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(&name)
        .join("sorgente.md");
    let md = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));

    let start = Instant::now();
    let html = to_unsanitized_html(&md).unwrap_or_else(|e| panic!("{e}"));
    let cold = start.elapsed().as_secs_f64() * 1000.0;

    let mut times: Vec<f64> = Vec::with_capacity(rounds);
    for _ in 0..rounds {
        let start = Instant::now();
        let h = to_unsanitized_html(&md).unwrap_or_else(|e| panic!("{e}"));
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(h.len(), html.len());
    }
    times.sort_by(f64::total_cmp);
    let median = if rounds % 2 == 1 { times[rounds / 2] } else { (times[rounds / 2 - 1] + times[rounds / 2]) / 2.0 };
    println!(
        "{name}: {} bytes of Markdown, {} of HTML, first cold round {cold:.1} ms, {rounds} rounds: median {median:.1} ms, min {:.1} ms, max {:.1} ms",
        md.len(),
        html.len(),
        times[0],
        times[rounds - 1],
    );
}
