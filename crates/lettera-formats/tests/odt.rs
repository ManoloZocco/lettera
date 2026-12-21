//! `odt::write` on the cases of `src/lib/export-office.test.ts`, one test for each option of the export, the
//! page breaks of the compiled manuscript, and the documents that cannot be written.

#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::io::{Cursor, Read};

use lettera_formats::export::{
    probe_image, ExportImage, ExportOptions, ImageType, Language, LineSpacing, Margins, PageNumbers, Probe, Style,
};
use lettera_formats::odt::{write, Error};
use lettera_model::{from_json, Node};

/// The 40×20 red PNG of the TypeScript test.
const PNG_HEX: &str = "\
89504e470d0a1a0a0000000d49484452000000280000001408020000007024e8ec0000002449444154789cedcd310d00000c\
04a1f76fba95710b093bbb2dd1ac62b1582c168bc589077dfa1d0e7de25a390000000049454e44ae426082";

fn png() -> Vec<u8> {
    (0..PNG_HEX.len()).step_by(2).map(|i| u8::from_str_radix(&PNG_HEX[i..i + 2], 16).unwrap()).collect()
}

fn doc(blocks: &str) -> Node {
    from_json(&format!(r#"{{"type":"doc","content":[{blocks}]}}"#)).unwrap()
}

fn para(text: &str) -> String {
    format!(r#"{{"type":"paragraph","content":[{{"type":"text","text":"{text}"}}]}}"#)
}

fn sample() -> Node {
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

fn options() -> ExportOptions {
    let image = ExportImage { data: png(), kind: ImageType::Png, width: 40, height: 20 };
    ExportOptions {
        title: "Prova".to_owned(),
        language: Some(Language::It),
        images: HashMap::from([("rosso.png".to_owned(), image)]),
        created: "2026-12-21T10:30:00".to_owned(),
        ..ExportOptions::default()
    }
}

fn entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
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

fn part(doc: &Node, options: &ExportOptions, name: &str) -> String {
    let bytes = write(doc, options).unwrap();
    let (_, data) = entries(&bytes).into_iter().find(|(n, _)| n == name).unwrap();
    String::from_utf8(data).unwrap()
}

fn content(doc: &Node) -> String {
    part(doc, &options(), "content.xml")
}

#[test]
fn package_has_stored_mimetype_first_and_a_manifest() {
    let bytes = write(&sample(), &options()).unwrap();
    // A reader sniffs the type from the first local file header.
    assert_eq!(&bytes[30..38], b"mimetype");
    assert_eq!(&bytes[38..77], b"application/vnd.oasis.opendocument.text");
    let names: Vec<String> = entries(&bytes).into_iter().map(|(n, _)| n).collect();
    let expected = ["mimetype", "content.xml", "styles.xml", "meta.xml", "Pictures/", "Pictures/image1.png",
        "META-INF/", "META-INF/manifest.xml"];
    assert_eq!(names, expected);
    let manifest = part(&sample(), &options(), "META-INF/manifest.xml");
    assert!(manifest.contains(r#"manifest:full-path="Pictures/image1.png" manifest:media-type="image/png""#));
}

#[test]
fn writes_footnotes_links_list_numbering_and_code_white_space() {
    let content = content(&sample());
    assert!(content.contains(concat!(
        r#"<text:note text:id="ftn1" text:note-class="footnote"><text:note-citation>1</text:note-citation>"#,
        r#"<text:note-body><text:p text:style-name="Footnote">Testo della nota.</text:p>"#
    )));
    assert!(content.contains(r#"xlink:href="https://example.com/a?b=1&amp;c=2""#));
    assert!(content.contains(r#"<text:list-item text:start-value="3">"#));
    assert!(content.contains(r#"riga uno<text:line-break/><text:s text:c="4"/>riga due"#));
    assert!(content.contains("<svg:desc>Rettangolo</svg:desc>"));
}

#[test]
fn sets_language_and_author_in_the_metadata() {
    let options = ExportOptions { author: "Manolo Zocco".to_owned(), ..options() };
    assert!(part(&sample(), &options, "meta.xml").contains("<dc:creator>Manolo Zocco</dc:creator>"));
    assert!(part(&sample(), &options, "styles.xml").contains(r#"fo:language="it" fo:country="IT""#));
}

#[test]
fn covers_the_cells_swallowed_by_column_and_row_spans() {
    let cell = |kind: &str, attrs: &str, t: &str| {
        format!(r#"{{"type":"{kind}","attrs":{{{attrs}}},"content":[{}]}}"#, para(t))
    };
    let row = |cells: &[String]| format!(r#"{{"type":"tableRow","content":[{}]}}"#, cells.join(","));
    let table = format!(
        r#"{{"type":"table","content":[{},{},{}]}}"#,
        row(&["A", "B", "C"].map(|t| cell("tableHeader", "", t))),
        row(&[cell("tableCell", r#""colspan":2"#, "largo"), cell("tableCell", r#""rowspan":2"#, "alto")]),
        row(&["x", "y"].map(|t| cell("tableCell", "", t))),
    );
    let content = content(&doc(&table));
    let rows: Vec<&str> = content.split("<table:table-row>").skip(1).collect();
    assert_eq!(rows.len(), 3);
    for row in rows {
        let row = row.split("</table:table-row>").next().unwrap();
        let cells = ["<table:table-cell ", "<table:covered-table-cell/>"];
        assert_eq!(cells.iter().map(|c| row.matches(c).count()).sum::<usize>(), 3, "{row}");
    }
    assert!(content.contains("<table:table-header-rows>"));
    assert!(content.contains(r#"table:number-columns-spanned="2""#));
    assert!(content.contains(r#"table:number-rows-spanned="2""#));
}

#[test]
fn probe_reads_png_and_jpeg_dimensions() {
    assert_eq!(probe_image(&png()), Some(Probe { kind: ImageType::Png, width: 40, height: 20 }));
    // SOI, APP0 (length 16), SOF0 with height 30 and width 50
    let jpeg = [
        0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01,
        0x00, 0x00, 0xff, 0xc0, 0x00, 0x11, 0x08, 0x00, 0x1e, 0x00, 0x32, 0x03, 0x01, 0x22, 0x00,
    ];
    assert_eq!(probe_image(&jpeg), Some(Probe { kind: ImageType::Jpg, width: 50, height: 30 }));
}

#[test]
fn probe_rejects_formats_word_cannot_embed_and_truncated_files() {
    assert_eq!(probe_image(b"<svg xmlns='http://www.w3.org/2000/svg'/>"), None);
    // Every prefix of every header: never a panic.
    for head in [&png()[..], b"GIF89a\x01\x00\x02\x00", &[0xff, 0xd8, 0xff, 0xe0, 0xff, 0xff, 0, 0, 0, 0, 0, 0]] {
        (0..head.len()).for_each(|n| {
            probe_image(&head[..n]);
        });
    }
    let mut bmp = b"BM".to_vec();
    bmp.resize(26, 0);
    bmp[18..22].copy_from_slice(&7i32.to_le_bytes());
    bmp[22..26].copy_from_slice(&(-9i32).to_le_bytes());
    assert_eq!(probe_image(&bmp), Some(Probe { kind: ImageType::Bmp, width: 7, height: 9 }));
}

#[test]
fn style_option_changes_the_fonts_and_the_heading_colour() {
    let options = ExportOptions { style: Style::Modern, ..options() };
    let styles = part(&sample(), &options, "styles.xml");
    assert!(styles.contains("'Calibri'") && styles.contains("'Consolas'") && styles.contains("#0075DE"));
}

#[test]
fn title_and_date_go_into_the_metadata_escaped() {
    let options = ExportOptions { title: "A <&> B\u{1}".to_owned(), ..options() };
    let meta = part(&sample(), &options, "meta.xml");
    assert!(meta.contains("<dc:title>A &lt;&amp;&gt; B</dc:title>"), "{meta}");
    assert!(meta.contains("<meta:creation-date>2026-12-21T10:30:00</meta:creation-date>"));
    assert!(!meta.contains("dc:creator"));
}

#[test]
fn without_a_language_none_is_declared() {
    let options = ExportOptions { language: None, ..options() };
    assert!(!part(&sample(), &options, "styles.xml").contains("fo:language"));
    assert!(!part(&sample(), &options, "meta.xml").contains("dc:language"));
}

#[test]
fn variables_are_replaced_and_missing_ones_stay_in_braces() {
    let variable = |key: &str| format!(r#"{{"type":"variable","attrs":{{"key":"{key}"}}}}"#);
    let paragraph = |key: &str| doc(&format!(r#"{{"type":"paragraph","content":[{}]}}"#, variable(key)));
    let with = ExportOptions { variables: Some(HashMap::from([("autore".into(), "Anna".into())])), ..options() };
    assert!(part(&paragraph("autore"), &with, "content.xml").contains(">Anna</text:p>"));
    assert!(part(&paragraph("data"), &with, "content.xml").contains(">{{data}}</text:p>"));
    // A name that every JavaScript object has: the TypeScript fails.
    assert_eq!(write(&paragraph("constructor"), &with), Err(Error::InvalidAttribute("key")));
    assert!(content(&paragraph("constructor")).contains("{{constructor}}"));
}

#[test]
fn body_font_size_and_line_spacing_override_the_preset() {
    let options = ExportOptions {
        body_font: Some("O'Brien".to_owned()),
        font_size_pt: Some(12.5),
        line_spacing: Some(LineSpacing::OnePointFive),
        ..options()
    };
    let styles = part(&sample(), &options, "styles.xml");
    assert!(styles.contains(r#"svg:font-family="'O'Brien'""#));
    assert!(styles.contains(r#"fo:font-size="12.5pt""#) && styles.contains(r#"fo:line-height="150%""#));
    // Code is 90% of the body, to the tenth.
    assert!(styles.contains(r#"fo:font-size="11.3pt""#));
}

#[test]
fn margins_set_the_page_and_the_width_of_tables() {
    for (margins, page, width) in
        [(Margins::Narrow, "1.778cm", "17.445cm"), (Margins::Wide, "3.302cm", "14.397cm")]
    {
        let options = ExportOptions { margins, ..options() };
        let table = doc(&format!(
            r#"{{"type":"table","content":[{{"type":"tableRow","content":[{{"type":"tableCell","content":[{}]}}]}}]}}"#,
            para("a")
        ));
        assert!(part(&table, &options, "styles.xml").contains(&format!(r#"fo:margin-left="{page}""#)));
        assert!(part(&table, &options, "content.xml").contains(&format!(r#"style:width="{width}""#)));
    }
}

#[test]
fn page_numbers_add_a_footer_on_the_chosen_side() {
    let styles = |page_numbers| part(&sample(), &ExportOptions { page_numbers, ..options() }, "styles.xml");
    assert!(!styles(None).contains("<style:footer>"));
    let centred = r#"<style:paragraph-properties fo:text-align="center"/>"#;
    assert!(styles(Some(PageNumbers::BottomCenter)).contains(centred));
    let right = styles(Some(PageNumbers::BottomRight));
    assert!(right.contains("<style:footer>") && right.contains(r#"fo:text-align="end""#));
}

#[test]
fn page_break_goes_to_the_next_paragraph_or_table() {
    let page_break = r#"{"type":"pageBreak"}"#;
    let next = content(&doc(&[&para("uno"), page_break, &para("due"), &para("tre")].join(",")));
    let broken = r#"style:parent-style-name="Text_20_body"><style:paragraph-properties fo:break-before="page"/>"#;
    assert!(next.contains(broken));
    assert_eq!(next.matches("break-before").count(), 1);
    assert!(next.contains(r#"<text:p text:style-name="P1">due</text:p><text:p text:style-name="Text_20_body">tre"#));
    let table = format!(
        r#"{{"type":"table","content":[{{"type":"tableRow","content":[{{"type":"tableCell","content":[{}]}}]}}]}}"#,
        para("a")
    );
    let before_table = content(&doc(&[page_break, &table].join(",")));
    assert!(before_table.contains(r#"fo:margin-bottom="0.2cm" fo:break-before="page"/>"#));
}

#[test]
fn a_missing_image_becomes_its_placeholder() {
    let image = doc(r#"{"type":"image","attrs":{"src":"relativo/manca.png","alt":"Uno schema"}}"#);
    assert!(content(&image).contains(">[Uno schema]</text:span>"));
    let names: Vec<String> = entries(&write(&image, &options()).unwrap()).into_iter().map(|(n, _)| n).collect();
    assert!(!names.iter().any(|n| n.starts_with("Pictures")));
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
    assert_eq!(write(&table("1", "1e9"), &options()), Err(Error::TableTooLarge));
    assert_eq!(write(&table("1e21", "1"), &options()), Err(Error::TableTooLarge));
    assert_eq!(write(&table("1", "2.5"), &options()), Err(Error::InvalidAttribute("colspan")));
    assert!(write(&table("2.5", "1"), &options()).is_ok());
    let caption = doc(r#"{"type":"image","attrs":{"src":"rosso.png","caption":5}}"#);
    assert_eq!(write(&caption, &options()), Err(Error::InvalidAttribute("caption")));
}

/// The HTML reader, like WebKit, does not nest more than 510 elements. The stack is smaller than the 2 MB of
/// a test, so that a writer that takes too much of it fails on every system and not only on Windows.
#[test]
fn deeply_nested_blocks_are_written() {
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
        let written = std::thread::Builder::new().stack_size(1536 << 10).spawn(move || content(&document));
        assert!(written.unwrap().join().unwrap().contains("in fondo"), "{kinds:?}");
    }
}

/// JSZip, which the TypeScript uses, encodes its strings in chunks of 16384 UTF-16 units and breaks a
/// character that straddles two of them: LibreOffice does not open such a file. Not reproduced.
#[test]
fn characters_outside_the_bmp_are_never_split() {
    for padding in 16_000..16_400 {
        let text = format!("{}\u{1F600}b", "a".repeat(padding));
        assert!(content(&doc(&para(&text))).contains("\u{1F600}b"), "{padding}");
    }
}
