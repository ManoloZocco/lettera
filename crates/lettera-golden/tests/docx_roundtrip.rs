//! `docx::read(docx::write(doc))` on the random documents of the writer's oracle: never an error, always a
//! valid document, and every character that the text of the body and of its notes shows is in it, no more
//! and no less.
//!
//! `DOCX_CASES` and `DOCX_SEED` change how many documents are tried (2,000 of seed 1).

#![allow(clippy::unwrap_used)]

mod roundtrip;

use std::collections::HashSet;
use std::io::{Cursor, Read};

use lettera_formats::docx;
use lettera_formats::export::text_of;
use lettera_golden::generate_docx::case;
use lettera_golden::odt::options_from_json;
use lettera_model::validate;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use roundtrip::{count, differences, referred, Characters};

fn id_of(element: &BytesStart) -> String {
    let attribute = element.try_get_attribute("w:id").unwrap();
    attribute.map(|a| a.normalized_value(XmlVersion::Implicit1_0).unwrap().into_owned()).unwrap_or_default()
}

/// The text of the `w:t` elements of a part; only those of the notes in `cited`, if it is given. The notes
/// that the part cites are added to `references`.
fn shown(xml: &str, cited: Option<&HashSet<String>>, references: &mut HashSet<String>, out: &mut Characters) {
    let mut reader = Reader::from_str(xml);
    let (mut text, mut left_out) = (false, false);
    loop {
        match reader.read_event().unwrap() {
            Event::Start(e) => {
                text = e.name().as_ref() == b"w:t" && !left_out;
                if e.name().as_ref() == b"w:footnote" {
                    left_out = cited.is_some_and(|cited| !cited.contains(&id_of(&e)));
                }
            }
            Event::Empty(e) if e.name().as_ref() == b"w:footnoteReference" => {
                references.insert(id_of(&e));
            }
            Event::End(_) => text = false,
            Event::Text(t) if text => count(&t.xml10_content().unwrap(), out),
            Event::GeneralRef(r) if text => {
                count(referred(&r).encode_utf8(&mut [0; 4]), out);
            }
            Event::Eof => return,
            _ => {}
        }
    }
}

fn expected(bytes: &[u8]) -> Characters {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut part = |name: &str| {
        let mut xml = String::new();
        zip.by_name(name).unwrap().read_to_string(&mut xml).unwrap();
        xml
    };
    let (mut out, mut cited) = (Characters::new(), HashSet::new());
    shown(&part("word/document.xml"), None, &mut cited, &mut out);
    shown(&part("word/footnotes.xml"), Some(&cited), &mut HashSet::new(), &mut out);
    out
}

#[test]
fn what_the_writer_writes_is_read_again_with_all_its_text() {
    let number = |name: &str, default| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default);
    let (cases, seed): (u64, u64) = (number("DOCX_CASES", 2_000), number("DOCX_SEED", 1));
    let (mut written, mut failures) = (0u64, Vec::new());
    for index in 0..cases {
        let (document, options) = case(seed, index);
        // Some documents cannot be written, as by the TypeScript.
        let Ok(bytes) = docx::write(&document, &options_from_json(&options).unwrap()) else { continue };
        written += 1;
        let imported = docx::read(&bytes, "assets").unwrap_or_else(|e| panic!("seed {seed} case {index}: {e}"));
        validate(&imported.document).unwrap_or_else(|e| panic!("seed {seed} case {index}: {e}"));
        let (expected, mut got) = (expected(&bytes), Characters::new());
        count(&text_of(&imported.document), &mut got);
        if expected != got {
            failures.push((index, differences(&expected, &got)));
        }
    }
    println!("{written} of {cases} documents written and read again");
    assert!(written > cases / 2, "{written}");
    assert!(failures.is_empty(), "{} differ, the first: {:?}", failures.len(), &failures[..failures.len().min(5)]);
}
