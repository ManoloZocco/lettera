//! How long a key takes in a novel: `cargo run --release -p lettera-doc --example typing`.
#![allow(clippy::unwrap_used)]

use std::time::Instant;

use lettera_doc::commands;
use lettera_doc::{Editor, Key, Node, Selection, State, Typing};
use lettera_model::{from_json, MarkType};

const PARAGRAPHS: usize = 8_000;

type Action = fn(&mut Editor) -> commands::Done;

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

    let cases: [(&str, usize, Action); 6] = [
        ("a letter", 20, |e| e.type_text("a", 0).map(|()| true)),
        ("enter", 20, |e| e.press(Key::Enter, 0)),
        ("backspace at the start", 1, |e| e.press(Key::Backspace, 0)),
        ("tab", 20, |e| e.press(Key::Tab, 0)),
        ("bold", 20, |e| {
            e.run(0, |tr| {
                commands::toggle_mark(tr, &MarkType::Bold, &Default::default())
            })
        }),
        ("everything bold", 0, |e| {
            e.select(Selection::All)?;
            e.run(0, |tr| {
                commands::toggle_mark(tr, &MarkType::Bold, &Default::default())
            })
        }),
    ];
    for (name, offset, action) in cases {
        let state = State::new(doc.clone())
            .with_selection(Selection::cursor(middle + offset.max(1)))
            .unwrap();
        let mut start = Editor::new(state);
        start.typing = Typing {
            typography: true,
            close_brackets: true,
        };
        let mut times: Vec<_> = (0..21)
            .map(|_| {
                let mut editor = start.clone();
                let clock = Instant::now();
                action(&mut editor).unwrap();
                clock.elapsed()
            })
            .collect();
        times.sort();
        println!("{name:>24}: {:?}", times[10]);
    }
}
