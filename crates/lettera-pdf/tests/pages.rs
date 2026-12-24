//! The pages of whole documents. The fonts are those that Typst has: `typst-assets`.
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;

use lettera_formats::markdown::read;
use lettera_pdf::{Look, Options, Resources, lay_out, write};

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

#[test]
fn a_page_can_be_seen_as_a_picture() {
    let doc = read("# Uno\n\nParole.", None).unwrap();
    let pages = lay_out(&doc, &Options::default(), &resources()).unwrap();
    assert_eq!(pages.count(), 1);
    let picture = pages.picture(0, 300).unwrap();
    assert_eq!((picture.width, picture.height), (300, 424));
    assert_eq!(picture.pixels.len(), 300 * 424 * 4);
    let is_white = |pixel: &&[u8]| **pixel == [255; 4];
    let white = picture.pixels.chunks(4).filter(is_white).count();
    assert!(white > 300 * 380 && white < 300 * 424, "{white}");
    assert!(pages.picture(1, 300).is_none());
}

#[test]
fn a_diagram_is_drawn_on_the_page_or_leaves_its_source() {
    let page = |diagram: &str| {
        let doc = read(&format!("```mermaid\n{diagram}\n```"), None).unwrap();
        let pages = lay_out(&doc, &Options::default(), &resources()).unwrap();
        pages.picture(0, 600).unwrap().pixels
    };
    // The colour of the boxes in the light theme.
    let has_boxes = |pixels: Vec<u8>| pixels.chunks(4).any(|p| p == [0xec, 0xec, 0xff, 0xff]);
    assert!(has_boxes(page("flowchart TD\n  A[Uno] --> B[Due]")));
    assert!(!has_boxes(page("flowchart TD\n  A[Uno --> B[Due]")));
}

#[test]
fn a_formula_wider_than_the_page_is_made_smaller() {
    let margin_is_white = |formula: &str| {
        let doc = read(&format!("$$\n{formula}\n$$"), None).unwrap();
        let pages = lay_out(&doc, &Options::default(), &resources()).unwrap();
        let page = pages.picture(0, 600).unwrap();
        let mut rows = page.pixels.chunks(600 * 4);
        assert!(
            page.pixels.chunks(4).any(|pixel| pixel[0] < 100),
            "it is drawn"
        );
        rows.all(|row| row[560 * 4..].iter().all(|byte| *byte == 255))
    };
    assert!(margin_is_white("a + b"));
    assert!(margin_is_white(&["x_1 + y^2"; 12].join(" + ")));
}
