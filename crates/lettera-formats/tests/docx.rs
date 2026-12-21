//! `docx::write` on the cases of `src/lib/export-office.test.ts` and of `exportDocx` in `src/lib/export.test.ts`,
//! the options of the export, what the `docx` library does that the writer repeats, and the documents that
//! cannot be written.

#![allow(clippy::unwrap_used)]

mod office;

use lettera_formats::docx::{write, Error};
use lettera_formats::export::{ExportOptions, PageNumbers};
use lettera_model::Node;

use office::{doc, entries, entry, options, para, png, sample};

fn part(doc: &Node, options: &ExportOptions, name: &str) -> String {
    entry(&write(doc, options).unwrap(), name)
}

fn body(doc: &Node) -> String {
    part(doc, &options(), "word/document.xml")
}

#[test]
fn footnotes_are_real_word_footnotes_and_keep_their_text() {
    let body = body(&sample());
    assert!(body.contains("<w:footnoteReference"));
    assert!(part(&sample(), &options(), "word/footnotes.xml").contains("Testo della nota."));
    assert!(!body.contains("Testo della nota."));
}

#[test]
fn links_are_clickable_hyperlinks() {
    let body = body(&sample());
    assert!(body.contains(r#"<w:hyperlink w:history="1" r:id="rIdlettera-link-00000001">"#));
    let relationships = part(&sample(), &options(), "word/_rels/document.xml.rels");
    assert!(relationships.contains(r#"Target="https://example.com/a?b=1&amp;c=2" TargetMode="External"/>"#));
}

#[test]
fn every_ordered_list_restarts_and_honours_its_start_number() {
    let body = body(&sample());
    let numbering = part(&sample(), &options(), "word/numbering.xml");
    let mut used: Vec<&str> =
        body.split(r#"<w:numId w:val=""#).skip(1).map(|p| p.split('"').next().unwrap()).collect();
    used.sort_unstable();
    used.dedup();
    // primo/secondo share one list, terzo/quarto another, the bullet in the quote a third.
    assert_eq!(used, ["2", "3", "4"]);
    assert!(numbering.contains(r#"<w:start w:val="3"/>"#));
}

#[test]
fn a_continuation_paragraph_has_no_second_marker() {
    let body = body(&sample());
    let paragraph = body.split("<w:p>").find(|p| p.contains("continua la voce")).unwrap();
    assert!(!paragraph.contains("<w:numPr>"));
}

#[test]
fn lists_inside_quotes_and_the_lines_of_code_blocks_are_kept() {
    let body = body(&sample());
    assert!(body.contains("in citazione"));
    let lines = body.split("riga uno</w:t></w:r><w:r>").nth(1).unwrap();
    assert!(lines.split("</w:rPr>").nth(1).unwrap().starts_with("<w:br/>"));
    assert!(body.contains(r#"<w:t xml:space="preserve">    riga due</w:t>"#));
}

#[test]
fn pictures_are_embedded_at_their_proportions_with_alt_text_and_caption() {
    let bytes = write(&sample(), &options()).unwrap();
    assert!(entries(&bytes).iter().any(|(n, d)| n == "word/media/image1.png" && *d == png()));
    let body = body(&sample());
    assert!(body.contains(r#"<wp:extent cx="381000" cy="190500"/>"#));
    assert!(body.contains(r#"descr="Rettangolo""#));
    assert!(body.contains("Didascalia"));
}

#[test]
fn the_document_language_is_set_and_an_empty_author_is_not_written() {
    assert!(part(&sample(), &options(), "word/styles.xml").contains(r#"w:val="it-IT""#));
    assert!(!part(&sample(), &options(), "docProps/core.xml").contains("creator"));
}

#[test]
fn a_missing_image_becomes_its_placeholder() {
    let image = doc(r#"{"type":"image","attrs":{"src":"relativo/manca.png","alt":"Uno schema"}}"#);
    assert!(body(&image).contains(">[Uno schema]</w:t>"));
}

#[test]
fn an_ordered_list_inside_another_has_its_own_numbering() {
    let list = |inside: &str| {
        format!(r#"{{"type":"orderedList","content":[{{"type":"listItem","content":[{inside}]}}]}}"#)
    };
    let document = doc(&list(&format!("{},{}", para("secondo"), list(&para("annidato")))));
    let body = body(&document);
    assert!(body.contains(r#"<w:ilvl w:val="0"/><w:numId w:val="2"/>"#));
    assert!(body.contains(r#"<w:ilvl w:val="1"/><w:numId w:val="3"/>"#));
}

#[test]
fn headings_task_lists_callouts_tables_and_variables() {
    let item = |checked: bool, t: &str| {
        format!(r#"{{"type":"taskItem","attrs":{{"checked":{checked}}},"content":[{}]}}"#, para(t))
    };
    let document = doc(&[
        r#"{"type":"heading","attrs":{"level":5},"content":[{"type":"text","text":"Titolo"}]}"#.to_owned(),
        format!(r#"{{"type":"taskList","content":[{},{}]}}"#, item(true, "fatto"), item(false, "da fare")),
        format!(r#"{{"type":"callout","attrs":{{"type":"tip"}},"content":[{}]}}"#, para("Suggerimento")),
        format!(
            r#"{{"type":"table","content":[{{"type":"tableRow",
                "content":[{{"type":"tableHeader","content":[{}]}}]}}]}}"#,
            para("Testa")
        ),
        r#"{"type":"paragraph","content":[{"type":"variable","attrs":{"key":"autore"}}]}"#.to_owned(),
    ]
    .join(","));
    let options = ExportOptions { variables: Some([("autore".to_owned(), "Ada".to_owned())].into()), ..options() };
    let body = part(&document, &options, "word/document.xml");
    let heading = r#"<w:pStyle w:val="Heading5"/>"#;
    for expected in [heading, ">☑ </w:t>", ">☐ </w:t>", "<w:pBdr>", "<w:tblHeader/>", ">Ada<"] {
        assert!(body.contains(expected), "{expected}");
    }
}

#[test]
fn page_numbers_add_a_footer() {
    let options = ExportOptions { page_numbers: Some(PageNumbers::BottomCenter), ..options() };
    assert!(part(&sample(), &options, "word/footer1.xml").contains(r#"<w:jc w:val="center"/>"#));
    let reference = r#"<w:footerReference w:type="default" r:id="rId6"/>"#;
    assert!(part(&sample(), &options, "word/document.xml").contains(reference));
    assert!(part(&sample(), &options, "[Content_Types].xml").contains("/word/footer1.xml"));
}

#[test]
fn a_page_break_goes_to_the_paragraph_that_follows() {
    let document = doc(&[para("uno"), r#"{"type":"pageBreak"}"#.to_owned(), para("due")].join(","));
    assert!(body(&document).contains(r#"<w:p><w:pPr><w:pageBreakBefore/></w:pPr><w:r><w:t xml:space="preserve">due"#));
}

/// The library fills in the numbers of the lists in the whole XML, text included. Reproduced.
#[test]
fn a_placeholder_of_the_library_in_the_text_is_replaced() {
    assert!(body(&doc(&para("a {default-bullet-numbering-0} b {bullets-0}"))).contains(">a 1 b {bullets-0}<"));
}

#[test]
fn pictures_with_the_same_bytes_are_one_file() {
    let image = |src: &str| format!(r#"{{"type":"image","attrs":{{"src":"{src}"}}}}"#);
    let document = doc(&[image("rosso.png"), image("copia.png")].join(","));
    let mut options = options();
    let picture = options.images["rosso.png"].clone();
    options.images.insert("copia.png".to_owned(), picture);
    let bytes = write(&document, &options).unwrap();
    let media = entries(&bytes).iter().filter(|(n, _)| n.starts_with("word/media/")).count();
    assert_eq!(media, 1);
    let body = part(&document, &options, "word/document.xml");
    assert!(body.contains(r#"<wp:docPr id="2""#));
    assert_eq!(body.matches(r#"r:embed="rId7""#).count(), 2);
}

#[test]
fn the_same_document_gives_the_same_bytes() {
    assert_eq!(write(&sample(), &options()), write(&sample(), &options()));
}

#[test]
fn documents_that_the_typescript_cannot_write_give_an_error() {
    let table = |first: &str, second: &str| {
        let row = |span: &str| {
            let cell = format!(r#"{{"type":"tableCell","attrs":{{"colspan":{span}}},"content":[{}]}}"#, para("a"));
            format!(r#"{{"type":"tableRow","content":[{cell}]}}"#)
        };
        doc(&format!(r#"{{"type":"table","content":[{},{}]}}"#, row(first), row(second)))
    };
    assert_eq!(write(&table("1e9", "1"), &options()), Err(Error::TableTooLarge));
    assert_eq!(write(&table("1", r#""Infinity""#), &options()), Err(Error::InvalidAttribute("colspan")));
    let list = doc(&format!(
        r#"{{"type":"orderedList","attrs":{{"start":"Infinity"}},"content":[{{"type":"listItem","content":[{}]}}]}}"#,
        para("a")
    ));
    assert_eq!(write(&list, &options()), Err(Error::InvalidAttribute("start")));
    let callout = doc(&format!(r#"{{"type":"callout","attrs":{{"type":"constructor"}},"content":[{}]}}"#, para("a")));
    assert_eq!(write(&callout, &options()), Err(Error::InvalidAttribute("type")));
    let small = ExportOptions { font_size_pt: Some(-1.0), ..options() };
    assert_eq!(write(&sample(), &small), Err(Error::InvalidAttribute("fontSizePt")));
    let mut huge = options();
    huge.images.get_mut("rosso.png").unwrap().height = 4_000_000_000;
    assert_eq!(write(&sample(), &huge), Err(Error::ImageTooLarge));
}

/// Cells merged down many rows add cells that the document does not have: there is a limit to them.
#[test]
fn a_table_that_grows_too_much_with_merged_cells_is_refused() {
    let cell = r#"{"type":"tableCell","attrs":{"rowspan":1e9}}"#;
    let row = format!(r#"{{"type":"tableRow","content":[{}]}}"#, vec![cell; 100].join(","));
    let rows = vec![row; 400].join(",");
    let document = doc(&format!(r#"{{"type":"table","content":[{rows}]}}"#));
    assert_eq!(write(&document, &options()), Err(Error::TableTooLarge));
}

#[test]
fn deeply_nested_blocks_are_written() {
    office::check_deeply_nested_blocks(body);
}
