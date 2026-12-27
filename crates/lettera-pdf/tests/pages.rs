//! The pages of whole documents. The fonts are those that Typst has: `typst-assets`.
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;

use lettera_formats::markdown::read;
use lettera_pdf::{
    Background, Card, CardLook, Look, Mark, Options, Resources, Strip, lay_out, lay_out_cards,
    write,
};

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

fn card(markdown: &str) -> Card {
    Card {
        doc: read(markdown, None).unwrap(),
        size: 18.,
        font: "Libertinus Serif".into(),
        align: None,
        header: None,
        footer: None,
    }
}

fn card_look() -> CardLook {
    CardLook {
        title: "Carte".into(),
        language: "it".into(),
        size: (320., 320. * 16. / 9.),
        margins: [74., 24., 74., 24.],
        background: Background::Plain([255, 255, 255]),
        is_dark: false,
        color: [26, 26, 26],
        line_height: 1.6,
        paragraph_gap: 12.,
        strip: (16., 12., 10.),
        mark: None,
    }
}

/// If a pixel of a row of a card is not of the background.
fn is_written(picture: &lettera_pdf::Picture, rows: std::ops::Range<u32>) -> bool {
    let row = |y: u32| (y * picture.width * 4) as usize..((y + 1) * picture.width * 4) as usize;
    let first = &picture.pixels[..4];
    rows.into_iter()
        .any(|y| picture.pixels[row(y)].chunks(4).any(|pixel| pixel != first))
}

#[test]
fn every_card_is_a_page_of_the_size_that_was_asked_for() {
    let cards = [
        card("# Uno\n\ndue[^1] $x^2$\n\n- tre\n\n[^1]: nota"),
        card(""),
        card(&"Una frase lunga. ".repeat(500)),
    ];
    let pages = lay_out_cards(&cards, &card_look(), &resources()).unwrap();
    assert_eq!(pages.count(), 3);
    let picture = pages.picture(0, 1080).unwrap();
    assert_eq!((picture.width, picture.height), (1080, 1920));
    assert!(is_written(&picture, 250..960) && !is_written(&picture, 0..240));
    assert!(!is_written(&pages.picture(1, 1080).unwrap(), 0..1920));
    // Too long: it is cut before the margin.
    let long = pages.picture(2, 1080).unwrap();
    assert!(is_written(&long, 1500..1660) && !is_written(&long, 1680..1920));
}

/// The first and the last row that something is written in.
fn written_rows(picture: &lettera_pdf::Picture) -> (u32, u32) {
    let mut rows = (0..picture.height).filter(|y| is_written(picture, *y..*y + 1));
    let first = rows.next().unwrap();
    (first, rows.next_back().unwrap_or(first))
}

#[test]
fn a_heading_on_a_card_is_as_large_and_as_low_as_on_the_screen() {
    let rows = |text: &str| {
        let pages = lay_out_cards(&[card(text)], &card_look(), &resources()).unwrap();
        // A pixel is a tenth of one of the card.
        written_rows(&pages.picture(0, 3200).unwrap())
    };
    let (top, bottom) = rows("I");
    let text = bottom - top;
    for (sign, size, above, line_height) in [
        ("#", 32., 40., 1.3),
        ("##", 24., 32., 1.35),
        ("###", 20., 24., 1.4),
    ] {
        let (first, last) = rows(&format!("{sign} I"));
        let share = f64::from(last - first) / f64::from(text);
        assert!((share - size / 18.).abs() < 0.04, "{sign}: {share}");
        // From the top of the first line of a text to that of a heading: half of the space of a line is above it.
        let half = |size: f64, line: f64| size * (line - 1.) / 2.;
        let letters = (size - 18.) * (f64::from(top) / 10. - 74. - half(18., 1.6)) / 18.;
        let lower = above + half(size, line_height) - half(18., 1.6) + letters;
        let now = (f64::from(first) - f64::from(top)) / 10.;
        assert!((now - lower).abs() < 0.6, "{sign}: {now} and not {lower}");
    }
}

#[test]
fn a_card_has_its_strips_its_mark_and_its_colours() {
    let strip = |number: bool| {
        Some(Strip {
            text: "\"#panic()".into(),
            font: "Libertinus Serif".into(),
            number: number.then(|| ("1/1".into(), true)),
        })
    };
    for place in [(0, 0), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
        let look = CardLook {
            background: Background::Gradient {
                from: [0, 0, 0],
                to: [255, 0, 0],
                angle: 180.,
            },
            is_dark: true,
            color: [255, 255, 255],
            mark: Some(Mark {
                text: "Lettera".into(),
                place,
                opacity: 0.8,
            }),
            ..card_look()
        };
        let one = Card {
            header: strip(true),
            footer: strip(false),
            align: Some("center"),
            ..card("testo")
        };
        let pages = lay_out_cards(&[one], &look, &resources()).unwrap();
        let picture = pages.picture(0, 320).unwrap();
        let red = |y: u32| picture.pixels[(y * picture.width * 4) as usize];
        assert!(red(0) < 10 && red(picture.height - 1) > 245);
        let row = |y: u32| (0..320).any(|x| picture.pixels[((y * 320 + x) * 4 + 2) as usize] > 100);
        assert!((74..90).any(row) && (478..495).any(row));
        assert_eq!((12..30).any(row), place.1 == -1);
    }
}
