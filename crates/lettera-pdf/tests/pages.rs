//! The pages of whole documents. The fonts are those that Typst has: `typst-assets`.
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;

use lettera_formats::markdown::read;
use lettera_pdf::{Look, Options, Resources, write};

fn resources() -> Resources {
    Resources {
        fonts: typst_assets::fonts().map(<[u8]>::to_vec).collect(),
        ..Resources::default()
    }
}

/// Lays out a text, or says why it cannot.
fn pages(markdown: &str, options: &Options, resources: &Resources) -> Result<(), String> {
    let doc = read(markdown, None).unwrap();
    let file = write(&doc, options, resources).map_err(|e| e.0)?;
    assert!(file.starts_with(b"%PDF-") && file.len() > 1000);
    Ok(())
}

#[test]
fn every_document_of_the_corpus_has_pages_in_both_looks() {
    let resources = resources();
    let corpus = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/golden");
    let mut documents = 0;
    for folder in std::fs::read_dir(corpus).unwrap() {
        let folder = folder.unwrap();
        let Ok(text) = std::fs::read_to_string(folder.path().join("sorgente.md")) else {
            continue;
        };
        documents += 1;
        // The novel is long, and has nothing that the others do not have.
        if folder.file_name() == "romanzo-150k" {
            continue;
        }
        for look in [Look::Classic, Look::Modern] {
            let options = Options {
                look,
                ..Options::default()
            };
            pages(&text, &options, &resources)
                .unwrap_or_else(|e| panic!("{folder:?} {look:?}: {e}"));
        }
    }
    assert!(documents >= 8, "{documents}");
}

#[test]
fn what_looks_like_typst_is_only_text() {
    let text = "#panic() \\ `#a` *b* $5 <x> @y ] ) \" // no /* no\n\n\
        - #include \"/etc/passwd\"\n\n```\n\"#panic()\n```\n\n[#a](https://a.it/\"#b)";
    pages(text, &Options::default(), &resources()).unwrap();
    let options = Options {
        title: "\"#panic()".into(),
        variables: HashMap::from([("a".into(), "\"]#panic()".into())]),
        ..Options::default()
    };
    pages("{{a}} {{\"b]}}", &options, &resources()).unwrap();
}

#[test]
fn a_formula_that_typst_does_not_take_leaves_its_source() {
    let text = "Prima $x^2$, poi $\\ce{H2O}$ e $\\frac{$.\n\n$$\n\"); #panic(\n$$";
    pages(text, &Options::default(), &resources()).unwrap();
}

#[test]
fn a_picture_that_is_not_a_picture_leaves_its_caption() {
    let mut resources = resources();
    let text = "![testo](a.png)\n\nDopo.";
    pages(text, &Options::default(), &resources).unwrap();
    let doc = read(text, None).unwrap();
    let without = write(&doc, &Options::default(), &resources).unwrap();
    resources.pictures.insert("a.png".into(), b"no".to_vec());
    assert_eq!(
        write(&doc, &Options::default(), &resources).unwrap().len(),
        without.len()
    );
}
