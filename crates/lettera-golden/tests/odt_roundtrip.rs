//! `odt::read(odt::write(doc))` on the random documents of the writer's oracle: never an error, always a
//! valid document, and every character that `content.xml` shows is in it, no more and no less.
//!
//! `ODT_CASES` and `ODT_SEED` change how many documents are tried (2,000 of seed 1).

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use lettera_formats::export::text_of;
use lettera_formats::odt;
use lettera_golden::generate_odt::case;
use lettera_golden::odt::options_from_json;
use lettera_model::validate;
use quick_xml::events::Event;
use quick_xml::Reader;

type Characters = BTreeMap<char, usize>;

/// The characters that are text: white space and the invisible ones are not the same on the two sides.
fn count(text: &str, into: &mut Characters) {
    for c in text.chars() {
        if !(c.is_whitespace() || c.is_control() || matches!(c, '\u{ad}' | '\u{200b}' | '\u{feff}')) {
            *into.entry(c).or_default() += 1;
        }
    }
}

/// What `content.xml` shows, read without the reader under test: the text of the body but for the citations
/// of the notes and the descriptions of the pictures. And true if it has a heading in a list: that one is
/// numbered, and the reader writes its number in its text.
fn shown(bytes: &[u8]) -> (Characters, bool) {
    let mut xml = String::new();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    zip.by_name("content.xml").unwrap().read_to_string(&mut xml).unwrap();
    let mut reader = Reader::from_str(&xml);
    let (mut out, mut body, mut skipped) = (Characters::new(), false, 0usize);
    let left_out = |name: &[u8]| matches!(name, b"text:note-citation" | b"svg:title" | b"svg:desc");
    let (mut lists, mut numbered) = (0usize, false);
    loop {
        match reader.read_event().unwrap() {
            Event::Start(e) => {
                body |= e.name().as_ref() == b"office:text";
                skipped += usize::from(left_out(e.name().as_ref()));
                lists += usize::from(e.name().as_ref() == b"text:list");
                numbered |= lists > 0 && e.name().as_ref() == b"text:h";
            }
            Event::End(e) => {
                skipped -= usize::from(left_out(e.name().as_ref()));
                lists -= usize::from(e.name().as_ref() == b"text:list");
            }
            Event::Text(t) if body && skipped == 0 => count(&t.xml10_content().unwrap(), &mut out),
            Event::GeneralRef(r) if body && skipped == 0 => {
                let c = r.resolve_char_ref().unwrap().unwrap_or_else(|| match r.decode().unwrap().as_ref() {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    other => panic!("{other}"),
                });
                count(c.encode_utf8(&mut [0; 4]), &mut out);
            }
            Event::Eof => return (out, numbered),
            _ => {}
        }
    }
}

#[test]
fn what_the_writer_writes_is_read_again_with_all_its_text() {
    let number = |name: &str, default| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default);
    let (cases, seed): (u64, u64) = (number("ODT_CASES", 2_000), number("ODT_SEED", 1));
    let (mut written, mut failures) = (0u64, Vec::new());
    for index in 0..cases {
        let (document, options) = case(seed, index);
        // Some documents cannot be written, as by the TypeScript.
        let Ok(bytes) = odt::write(&document, &options_from_json(&options).unwrap()) else { continue };
        written += 1;
        let imported = odt::read(&bytes, "assets").unwrap_or_else(|e| panic!("seed {seed} case {index}: {e}"));
        validate(&imported.document).unwrap_or_else(|e| panic!("seed {seed} case {index}: {e}"));
        let ((expected, numbered), mut got) = (shown(&bytes), Characters::new());
        count(&text_of(&imported.document), &mut got);
        let lost = expected.iter().any(|(c, n)| got.get(c).unwrap_or(&0) < n);
        if lost || (!numbered && expected != got) {
            let diff: Vec<_> = expected
                .keys()
                .chain(got.keys())
                .filter(|c| expected.get(c) != got.get(c))
                .map(|c| (*c, expected.get(c).copied().unwrap_or(0), got.get(c).copied().unwrap_or(0)))
                .take(8)
                .collect();
            failures.push((index, diff));
        }
    }
    println!("{written} of {cases} documents written and read again");
    assert!(written > cases / 2, "{written}");
    assert!(failures.is_empty(), "{} differ, the first: {:?}", failures.len(), &failures[..failures.len().min(5)]);
}
