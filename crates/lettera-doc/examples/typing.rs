//! How long a key takes in a novel: `cargo run --release -p lettera-doc --example typing`.
#![allow(clippy::unwrap_used)]

use std::time::Instant;

use lettera_doc::commands::{self, keys};
use lettera_doc::{History, Node, Recording, Selection, State, Transaction};
use lettera_model::{from_json, MarkType};

const PARAGRAPHS: usize = 8_000;

type Command = fn(&mut Transaction) -> commands::Done;

fn main() {
    let text = "Nel mezzo del cammin di nostra vita mi ritrovai per una selva oscura. ".repeat(2);
    let block = format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}"#);
    let json = format!(
        r#"{{"type":"doc","content":[{}]}}"#,
        vec![block; PARAGRAPHS].join(",")
    );
    let doc = Node::from_model(&from_json(&json).unwrap()).unwrap();
    let middle = (PARAGRAPHS / 2) * doc.child(0).unwrap().size();
    println!(
        "{PARAGRAPHS} paragraphs, {} positions",
        doc.content().size()
    );

    let cases: [(&str, usize, Command); 6] = [
        ("a letter", 20, |tr| tr.insert_text("a").map(|()| true)),
        ("enter", 20, keys::enter),
        ("backspace at the start", 1, keys::backspace),
        ("tab", 20, keys::tab),
        ("bold", 20, |tr| {
            commands::toggle_mark(tr, &MarkType::Bold, &Default::default())
        }),
        ("everything bold", 0, |tr| {
            commands::select_all(tr)?;
            commands::toggle_mark(tr, &MarkType::Bold, &Default::default())
        }),
    ];
    for (name, offset, command) in cases {
        let start = State::new(doc.clone())
            .with_selection(Selection::cursor(middle + offset.max(1)))
            .unwrap();
        let mut times: Vec<_> = (0..21)
            .map(|_| {
                let mut history = History::new();
                let clock = Instant::now();
                let mut tr = start.transaction();
                command(&mut tr).unwrap();
                history
                    .record(&start, &tr, Recording::Normal, 0, None)
                    .unwrap();
                let after = start.apply(&tr);
                let time = clock.elapsed();
                drop(after);
                time
            })
            .collect();
        times.sort();
        println!("{name:>24}: {:?}", times[10]);
    }
}
