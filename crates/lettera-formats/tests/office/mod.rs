//! What the tests of the two office writers share: the document of `src/lib/export-office.test.ts` and its options.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use lettera_formats::export::{ExportImage, ExportOptions, ImageType, Language};
use lettera_model::{from_json, Node};

/// The 40×20 red PNG of the TypeScript test.
const PNG_HEX: &str = "\
89504e470d0a1a0a0000000d49484452000000280000001408020000007024e8ec0000002449444154789cedcd310d00000c\
04a1f76fba95710b093bbb2dd1ac62b1582c168bc589077dfa1d0e7de25a390000000049454e44ae426082";

pub fn png() -> Vec<u8> {
    (0..PNG_HEX.len()).step_by(2).map(|i| u8::from_str_radix(&PNG_HEX[i..i + 2], 16).unwrap()).collect()
}

pub fn doc(blocks: &str) -> Node {
    from_json(&format!(r#"{{"type":"doc","content":[{blocks}]}}"#)).unwrap()
}

pub fn para(text: &str) -> String {
    format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}"#)
}

pub fn sample() -> Node {
    let item = |t: &str| format!(r#"{{"type":"listItem","content":[{}]}}"#, para(t));
    doc(&[
        r#"{"type":"paragraph","content":[{"type":"text","text":"Vedi "},{"type":"text","text":"il sito",
            "marks":[{"type":"link","attrs":{"href":"https://example.com/a?b=1&c=2"}}]},
            {"type":"text","text":" e la nota"},{"type":"footnoteRef","attrs":{"id":"fn-1","index":1}},
            {"type":"text","text":"."}]}"#
            .to_owned(),
        format!(r#"{{"type":"orderedList","attrs":{{"start":1}},"content":[{},{}]}}"#, item("primo"), item("secondo")),
        para("In mezzo."),
        format!(
            r#"{{"type":"orderedList","attrs":{{"start":3}},"content":[{{"type":"listItem","content":[{},{}]}},{}]}}"#,
            para("terzo"),
            para("continua la voce"),
            item("quarto")
        ),
        format!(
            r#"{{"type":"blockquote","content":[{},{{"type":"bulletList","content":[{}]}}]}}"#,
            para("Citazione"),
            item("in citazione")
        ),
        r#"{"type":"codeBlock","content":[{"type":"text","text":"riga uno\n    riga due"}]}"#.to_owned(),
        r#"{"type":"image","attrs":{"src":"rosso.png","alt":"Rettangolo","caption":"Didascalia"}}"#.to_owned(),
        r#"{"type":"footnoteContent","attrs":{"id":"fn-1","index":1},
            "content":[{"type":"text","text":"Testo della nota."}]}"#
            .to_owned(),
    ]
    .join(","))
}

pub fn options() -> ExportOptions {
    let image = ExportImage { data: png(), kind: ImageType::Png, width: 40, height: 20 };
    ExportOptions {
        title: "Prova".to_owned(),
        language: Some(Language::It),
        images: HashMap::from([("rosso.png".to_owned(), image)]),
        created: "2026-12-21T10:30:00".to_owned(),
        ..ExportOptions::default()
    }
}

pub fn entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..archive.len())
        .map(|i| {
            let mut file = archive.by_index(i).unwrap();
            let name = file.name().unwrap().into_owned();
            let mut data = Vec::new();
            file.read_to_end(&mut data).unwrap();
            (name, data)
        })
        .collect()
}

/// The text of an entry.
pub fn entry(bytes: &[u8], name: &str) -> String {
    let (_, data) = entries(bytes).into_iter().find(|(n, _)| n == name).unwrap();
    String::from_utf8(data).unwrap()
}

/// Nested blocks are written, down to their text. The HTML reader, like WebKit, does not nest more than 510
/// elements. The stack is smaller than the 2 MB of a test, so that a writer that takes too much of it fails on
/// every system and not only on Windows.
pub fn check_deeply_nested_blocks(body: fn(&Node) -> String) {
    let shapes: [(&[&str], usize); 5] = [
        (&["blockquote"], 510),
        (&["callout"], 510),
        (&["listItem", "bulletList"], 255),
        (&["blockquote", "listItem", "bulletList"], 170),
        (&["tableCell", "tableRow", "table"], 127),
    ];
    let wrap = |kind: &str, inner: Node| {
        let mut n = from_json(&format!(r#"{{"type":"{kind}"}}"#)).unwrap();
        n.content = vec![inner];
        n
    };
    for (kinds, times) in shapes {
        let mut node = wrap("paragraph", Node::text("in fondo"));
        for _ in 0..times {
            node = kinds.iter().fold(node, |inner, kind| wrap(kind, inner));
        }
        let document = wrap("doc", node);
        let written = std::thread::Builder::new().stack_size(1536 << 10).spawn(move || body(&document));
        assert!(written.unwrap().join().unwrap().contains("in fondo"), "{kinds:?}");
    }
}
