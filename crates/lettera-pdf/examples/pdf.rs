//! Lays out a Markdown file: `cargo run --release --example pdf -- file.md file.pdf classic`.
//! The fonts are the files in the folder `LETTERA_FONTS`.
#![allow(clippy::unwrap_used)]

use std::time::Instant;

use lettera_pdf::{Look, Options, Resources, write};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output, look] = &args[..] else {
        panic!("usage: pdf <file.md> <file.pdf> <classic | modern>");
    };
    let text = std::fs::read_to_string(input).unwrap();
    let doc = lettera_formats::markdown::read(&text, None).unwrap();
    let fonts = std::fs::read_dir(std::env::var("LETTERA_FONTS").unwrap()).unwrap();
    let options = Options {
        look: if look == "modern" {
            Look::Modern
        } else {
            Look::Classic
        },
        ..Options::default()
    };
    let resources = Resources {
        fonts: fonts
            .map(|f| std::fs::read(f.unwrap().path()).unwrap())
            .collect(),
        ..Resources::default()
    };
    let start = Instant::now();
    let file = write(&doc, &options, &resources).unwrap_or_else(|e| panic!("{e}"));
    println!(
        "{} ms, {} KB",
        start.elapsed().as_millis(),
        file.len() / 1024
    );
    std::fs::write(output, file).unwrap();
}
