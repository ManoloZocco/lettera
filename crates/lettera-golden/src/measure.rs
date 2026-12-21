//! Timing, for the `measure_*` programs.

use std::io::{Cursor, Write};
use std::time::Instant;

use zip::write::SimpleFileOptions;
use zip::ZipWriter;

/// `n` pieces of text, one after the other.
pub fn each(n: usize, one: impl FnMut(usize) -> String) -> String {
    (0..n).map(one).collect()
}

/// A package with these parts.
pub fn package<'p>(parts: impl IntoIterator<Item = (&'p str, &'p [u8])>) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in parts {
        zip.start_file(name, SimpleFileOptions::default()).unwrap_or_else(|e| panic!("{e}"));
        zip.write_all(data).unwrap_or_else(|e| panic!("{e}"));
    }
    zip.finish().unwrap_or_else(|e| panic!("{e}")).into_inner()
}

/// Prints how long each form takes at `n` and at `4n` units: the time grows with the size if the ratio is
/// about 4. `time` makes the form with that many units and gives its milliseconds.
pub fn print_ratios<F>(forms: &[(&str, F, usize)], time: impl Fn(&F, usize) -> f64) {
    println!("{:<28} {:>8} {:>10} {:>10} {:>7}", "form", "n", "n (ms)", "4n (ms)", "ratio");
    for (name, form, n) in forms {
        let (a, b) = (time(form, *n), time(form, 4 * n));
        println!("{name:<28} {n:>8} {a:>10.2} {b:>10.2} {:>7.2}", b / a.max(0.001));
    }
}

/// The median time of `rounds` runs (at least one), in milliseconds.
pub fn median_ms(rounds: usize, mut run: impl FnMut()) -> f64 {
    let mut times: Vec<f64> = (0..rounds.max(1))
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}
