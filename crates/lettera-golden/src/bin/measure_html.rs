//! `measure_html [rounds] [n]`: times `lettera_formats::html::to_document` and `markdown::read` on
//! document shapes at length n and 4n, in release:
//! `cargo run --release -p lettera-golden --bin measure_html`.
//!
//! Time must grow about 4 times when the length grows 4 times (linear). The last column is the
//! ratio. The novel is the real document the plan caps at 100 ms.

use std::path::PathBuf;
use std::time::Instant;

use lettera_formats::{html, markdown};

fn median_ms(rounds: usize, mut run: impl FnMut()) -> f64 {
    let mut times: Vec<f64> = (0..rounds)
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[rounds / 2]
}

fn shapes(n: usize) -> Vec<(&'static str, bool, String)> {
    // (name, is_markdown, text)
    let mut v: Vec<(&'static str, bool, String)> = Vec::new();
    v.push(("paragraphs", false, "<p>some text <b>bold</b> and <i>italic</i></p>".repeat(n)));
    v.push(("one long paragraph", false, format!("<p>{}</p>", "word <b>b</b> ".repeat(n))));
    v.push(("one long text", false, format!("<p>{}</p>", "word ".repeat(n * 2))));
    v.push(("nested blockquotes (depth n/50)", false, format!("{}x{}", "<blockquote>".repeat(n / 50), "</blockquote>".repeat(n / 50))));
    v.push(("nested lists (depth n/50)", false, format!("{}x{}", "<ul><li>".repeat(n / 50), "</li></ul>".repeat(n / 50))));
    v.push(("nested marks (depth n/50)", false, format!("<p>{}x{}</p>", "<b><i>".repeat(n / 50), "</i></b>".repeat(n / 50))));
    v.push(("unclosed formatting", false, "<p><b>x<i>y<u>z".repeat(n / 3)));
    v.push(("big table", false, format!("<table>{}</table>", "<tr><td>a</td><td>b</td><td>c</td></tr>".repeat(n))));
    v.push(("one wide row", false, format!("<table><tr>{}</tr></table>", "<td>a</td>".repeat(n))));
    v.push(("wide table with colgroup", false, format!("<table><colgroup>{}</colgroup><tr>{}</tr></table>", "<col width=\"10\">".repeat(n), "<td>a</td>".repeat(n))));
    v.push(("table soup", false, "<table><td>a<tr><th>b<caption>c<select><td>d".repeat(n / 4)));
    v.push(("styled spans", false, format!("<p>{}</p>", "<span style=\"color: red; font-size: 12pt\">a</span>".repeat(n))));
    v.push(("many lists", false, "<ul><li>a</li><li>b</li></ul>".repeat(n)));
    v.push(("images with comments", false, "<p><img src=\"a.png\" alt=\"x\"> <!-- img:{\"w\":1} --></p>".repeat(n)));
    v.push(("entities", false, format!("<p>{}</p>", "&amp;&lt;&eacute;&#x41;&nbsp;".repeat(n))));
    v.push(("many headings", false, "<h2>title</h2><p>text</p>".repeat(n)));
    v.push(("code blocks", false, "<pre><code class=\"language-rust\">fn a() {}\n\nlet b;</code></pre>".repeat(n)));
    v.push(("pre with many lines", false, format!("<pre>{}</pre>", "line of code\n".repeat(n * 2))));
    v.push(("many line breaks", false, format!("<p>{}</p>", "a<br>".repeat(n * 2))));
    v.push(("many links", false, "<p><a href=\"http://x.y/a?b=c\" title=\"t\">link</a> </p>".repeat(n)));
    v.push(("many comments", false, "<p>a</p><!-- a comment -->".repeat(n)));
    v.push(("footnotes", false, "<p>a<sup data-footnote-ref data-footnote-id=\"1\">1</sup></p>".repeat(n)));
    v.push(("select soup", false, "<select><option>a<optgroup><option>b".repeat(n / 4)));
    v.push(("many attributes", false, format!("<p {}>x</p>", "data-a=\"1\" ".repeat(n))));
    v.push(("alternating marks", false, format!("<p>{}</p>", "<b>a</b><i>b</i><u>c</u><s>d</s>".repeat(n))));
    v.push(("deep div soup", false, "<div><p>a".repeat(n / 8)));
    v.push(("markdown paragraphs", true, "Some *text* with **bold** and `code` and [a link](http://x.y).\n\n".repeat(n)));
    v.push(("markdown list", true, "- item *a*\n- item **b**\n".repeat(n)));
    v.push(("markdown table", true, format!("| a | b |\n|---|---|\n{}", "| 1 | 2 |\n".repeat(n))));
    v
}

fn main() {
    let rounds: usize = std::env::args().nth(1).and_then(|g| g.parse().ok()).unwrap_or(5);
    let n: usize = std::env::args().nth(2).and_then(|g| g.parse().ok()).unwrap_or(500);
    let small = shapes(n);
    let large = shapes(4 * n);
    println!("{:<34} {:>10} {:>10} {:>10} {:>10} {:>7}", "shape", "bytes n", "ms n", "bytes 4n", "ms 4n", "ratio");
    for ((name, is_md, a), (_, _, b)) in small.iter().zip(large.iter()) {
        let run = |text: &str| {
            if *is_md {
                let _ = markdown::read(text, Some("/c"));
            } else {
                let _ = html::to_document(text);
            }
        };
        let ta = median_ms(rounds, || run(a));
        let tb = median_ms(rounds, || run(b));
        println!("{name:<34} {:>10} {ta:>10.2} {:>10} {tb:>10.2} {:>7.2}", a.len(), b.len(), tb / ta.max(0.001));
    }
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/romanzo-150k/sorgente.md");
    let md = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let start = Instant::now();
    let first = markdown::read(&md, Some("/golden/romanzo-150k")).is_ok();
    let cold = start.elapsed().as_secs_f64() * 1000.0;
    let med = median_ms(rounds.max(9), || {
        let _ = markdown::read(&md, Some("/golden/romanzo-150k"));
    });
    println!("novel: {} bytes, first (cold) {cold:.1} ms (ok: {first}), median {med:.1} ms", md.len());
}
